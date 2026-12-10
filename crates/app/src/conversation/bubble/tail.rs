//! The tail of the bubble paint pass: the label strip,
//! the meta row (star, time, ticks), the reaction strip
//! and the hover chevron, split out of message_bubble
//! at step 8b. The blocks are verbatim; returns the
//! number of reaction rows the strip wrapped into.

use super::*;

/// The channel post view counter's label: the compact
/// count WhatsApp paints beside the eye glyph in the
/// bubble's meta row. Only a post whose history entry
/// carried the counter has one (the server reports it to
/// the channel's admins alone), so `None` paints nothing
/// rather than a fabricated zero.
/// Whether a known channel role hides archived view
/// counters: the server reports them to admins and the
/// owner alone, so a follower or guest role means any
/// counter on hand is stale from before a downgrade. An
/// unknown role (metadata not landed yet, demo data)
/// hides nothing.
pub(crate) fn views_hidden(role: Option<backend::LiveChannelRole>) -> bool {
    matches!(role, Some(backend::LiveChannelRole::Follower | backend::LiveChannelRole::Guest))
}

/// The clone a bubble paints when the stream overrides the
/// stored message: a mention-resolved display body, a view
/// counter stripped after an admin downgrade, or both.
/// None paints the stored message as it stands, so the
/// common row pays no clone.
pub(crate) fn display_message(
    msg: &Message,
    display_body: Option<&String>,
    hide_views: bool,
) -> Option<Message> {
    if display_body.is_none() && !(hide_views && msg.views_count.is_some()) {
        return None;
    }
    let mut cloned = msg.clone();
    if let Some(body) = display_body {
        cloned.body = body.clone();
    }
    if hide_views {
        cloned.views_count = None;
    }
    Some(cloned)
}

pub(crate) fn views_label(msg: &Message) -> Option<String> {
    msg.views_count.map(core::filter::format_count)
}

/// The meta-row width the view counter reserves: the eye
/// glyph, its gap to the count, the count itself, and the
/// gap before the time. Zero when the post carries no
/// counter, so ordinary bubbles measure exactly as before.
pub(crate) fn views_meta_w(ui: &egui::Ui, msg: &Message, font: FontId) -> f32 {
    views_label(msg).map_or(0.0, |label| 12.0 + 3.0 + measure_text(ui, &label, font) + 8.0)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_tail(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    frame: &BubbleFrame,
    response: &egui::Response,
    rect: Rect,
    bubble_color: Color32,
    pill_color: Color32,
    msg_tags: Vec<crate::labels::ChatTag>,
    meta_text: &str,
    meta_w: f32,
    ticks: usize,
    sending: bool,
    failed: bool,
    kind_h: f32,
) -> usize {
    let msg = frame.msg;
    let t = frame.t;
    let text_color = frame.text_color;
    let small_font = frame.small_font.clone();
    let pad_x = frame.pad_x;
    let pad_top = frame.pad_top;
    let pad_bottom = frame.pad_bottom;
    let sender_h = frame.sender_h;
    let quote_h = frame.quote_h;
    let fwd_h = frame.fwd_h;
    let mut reaction_rows = 1usize;
    // The label strip: the message's tags as chips on
    // their own line under the content (the measure pass
    // reserved the height whenever tags exist).
    if !msg_tags.is_empty() {
        let strip_y = rect.top() + pad_top + sender_h + fwd_h + quote_h + kind_h + 15.0;
        let mut tx = rect.left() + pad_x;
        for tag in &msg_tags {
            tx = crate::labels::paint_label_tag(painter, ui, tx, strip_y, tag, t) + 6.0;
        }
    }

    // Bare sticker: the timestamp pill stands separate below
    // the artwork, right-aligned, 18 pt tall; the meta line
    // centres in it. Other bubbles keep the in-bubble row.
    let bare = frame.bare_sticker;
    let meta_y = if bare { rect.bottom() - 18.0 + 3.0 } else { rect.bottom() - pad_bottom - 12.0 };
    if bare {
        let pill = Rect::from_min_size(
            Pos2::new(rect.right() - meta_w - 14.0, rect.bottom() - 18.0),
            Vec2::new(meta_w + 14.0, 18.0),
        );
        painter.rect_filled(
            pill.translate(Vec2::new(0.0, 1.0)),
            CornerRadius::same(9),
            Color32::from_black_alpha(40),
        );
        // Direction colour: outgoing wears the outgoing
        // bubble tone, incoming the panel tone.
        painter.rect_filled(pill, CornerRadius::same(9), pill_color);
    }
    // The bare sticker pill carries the direction tone
    // (outgoing bubble green, incoming panel), and the
    // faint ink that reads on a bubble interior all but
    // vanishes on the dark outgoing pill: the pill's meta
    // steps up to the secondary ink in both directions.
    let meta_ink = if bare { t.text_secondary } else { t.text_faint };
    let tick_color =
        if msg.delivery == Some(Delivery::Read) { rgb(t.tick_read) } else { rgb(meta_ink) };
    let meta_color = if failed { rgb(t.danger) } else { rgb(meta_ink) };
    let mut mx = rect.right() - if bare { 7.0 } else { pad_x } - meta_w;
    if let Some(label) = views_label(msg) {
        // The channel admin's view counter: eye glyph and
        // compact count ahead of the time, in the meta
        // row's faint colour like the rest of the row.
        crate::icons::draw(
            painter,
            crate::icons::Icon::Eye,
            Pos2::new(mx + 6.0, meta_y + 6.0),
            crate::icons::SIZE_BADGE,
            rgb(meta_ink),
            bubble_color,
        );
        let g = layout_text(ui, &label, small_font.clone(), meta_color, meta_w + 4.0);
        painter.galley(Pos2::new(mx + 15.0, meta_y), g, meta_color);
        mx += views_meta_w(ui, msg, small_font.clone());
    }
    if msg.starred {
        crate::icons::draw(
            painter,
            crate::icons::Icon::Star,
            Pos2::new(mx + 5.5, meta_y + 6.0),
            crate::icons::SIZE_BADGE,
            rgb(meta_ink),
            bubble_color,
        );
        mx += 15.0;
    }
    let g = layout_text(ui, meta_text, small_font.clone(), meta_color, meta_w + 4.0);
    painter.galley(Pos2::new(mx, meta_y), g, meta_color);
    mx += frame.derived.meta_text_w + 4.0;
    if ticks > 0 {
        paint_ticks(painter, mx, meta_y + 3.0, ticks, tick_color);
    } else if sending {
        paint_clock(painter, Pos2::new(mx + clock_span() / 2.0, meta_y + 6.0), rgb(meta_ink));
    }

    if !msg.reactions.is_empty() {
        // The strip wraps at the bubble's width: a pill
        // that no longer fits starts a new row below, so
        // the strip never runs past the bubble's edge.
        let pills: Vec<(String, f32)> = msg
            .reactions
            .iter()
            .map(|(emoji, count)| {
                let label = reaction_pill_label(emoji, *count);
                let w = reaction_pill_width(measure_text(ui, &label, small_font.clone()));
                (label, w)
            })
            .collect();
        let widths: Vec<f32> = pills.iter().map(|(_, w)| *w).collect();
        let max_w = (rect.width() - REACTION_STRIP_INSET * 2.0).max(0.0);
        let strip = reaction_strip_layout(&widths, max_w);
        // Bare sticker: the pill floats over the artwork's
        // bottom edge, above the timestamp pill's row.
        let first_y = if bare { rect.bottom() - 22.0 - 9.0 } else { rect.bottom() - 9.0 };
        for ((label, w), &(row, x_off)) in pills.iter().zip(&strip) {
            let pill = Rect::from_min_size(
                Pos2::new(
                    rect.left() + REACTION_STRIP_INSET + x_off,
                    first_y + row as f32 * REACTION_ROW_PITCH,
                ),
                Vec2::new(*w, REACTION_PILL_H),
            );
            // Floating pill: panel surface over a soft offset
            // shadow, so it reads lifted off the bubble (or
            // the bare sticker artwork) it straddles.
            painter.rect_filled(
                pill.translate(Vec2::new(0.0, 1.0)),
                CornerRadius::same((pill.height() / 2.0).round() as u8),
                Color32::from_black_alpha(40),
            );
            painter.rect_filled(
                pill,
                CornerRadius::same((pill.height() / 2.0).round() as u8),
                rgb(t.bg_panel),
            );
            // The label centres on the pill by its own
            // galley size: a fixed top offset left the emoji
            // (whose line box outgrows the 10 px count font)
            // riding high or low by whichever glyph led.
            let g = layout_text(ui, label, small_font.clone(), text_color, *w);
            let origin = pill.center() - g.size() / 2.0;
            painter.galley(origin, g, text_color);
        }
        reaction_rows = strip.last().map_or(1, |last| last.0 + 1);
    }

    // Hover chevron: the glyph fades in at the bubble's
    // top-right corner while the pointer is over the
    // bubble; clicking it opens the context menu (the
    // dispatch sits with the click handling above). The
    // chevron is the icon font's glyph, the same one the
    // scroll-to-bottom button draws. It carries no disc:
    // the corner fade in the bubble's own fill dissolves
    // whatever sits at the corner under it, and the glyph
    // itself paints in the primary text colour, so it
    // stays legible over text, cards and photos alike.
    let chev = crate::anim::hover_factor(ui, ("bubble_chevron", msg.id), response.hovered());
    if chev > 0.01 {
        let cr = chevron_rect(rect);
        paint_chevron_fade(painter, rect, bubble_color, f32::from(BUBBLE_RADIUS), chev);
        crate::icons::draw(
            painter,
            crate::icons::Icon::ChevronDown,
            cr.center(),
            crate::icons::SIZE_ROW,
            faded(rgb(t.text_primary), chev),
            bubble_color,
        );
        if response.interact_pointer_pos().is_some_and(|p| cr.contains(p)) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
    reaction_rows
}

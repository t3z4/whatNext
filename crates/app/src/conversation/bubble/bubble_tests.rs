//! Tests for message bubbles (split from bubble/mod.rs).
use super::{
    album_caption, album_grid, album_meta_message, card_display_name, carousel_block_h,
    chevron_fade_alpha, chevron_rect, clock_span, cover_uv, doc_card_h, doc_dl_rect,
    failed_disc_rect, human_size, is_placeholder_time, meta_display_text, meta_glyph_reserve,
    photo_tile_size, poll_option_row_h, preview_site, reaction_pill_label, reaction_pill_width,
    reaction_strip_layout, tick_span,
    video_tile_controls, view_once_special_size, voice_dl_rect, voice_pill_rect, ALBUM_GAP,
    ALBUM_TILE_H, ALBUM_TILE_W, BUBBLE_RADIUS, BUBBLE_SHARE, CHEVRON_FADE_H, CHEVRON_FADE_W,
    DOC_CARD_PAD_X, DOC_CARD_PAD_Y, DOC_ROW_H, DOC_THUMB_H, FAILED_DISC_D, MAX_BUBBLE_W,
    META_GLYPH_SIZE,
};
use eframe::egui::{Pos2, Rect, Vec2};

/// The sealed view-once special row wraps its sentence
/// to two lines at the widest bubble width (never the
/// old fixed 222 px media card, never taller), and to
/// one line when the bubble is wide enough to hold it.
#[test]
fn view_once_special_row_wraps_to_two_lines_at_bubble_width() {
    let ctx = eframe::egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let sentence = "View once photo. For your privacy, it opens only on your phone.";
    let mut at_cap = None;
    let mut wide = None;
    let mut out = ctx.run_ui(eframe::egui::RawInput::default(), |ui| {
        eframe::egui::CentralPanel::default().show(ui, |ui| {
            at_cap = Some(view_once_special_size(ui, sentence, 340.0));
            wide = Some(view_once_special_size(ui, sentence, 900.0));
        });
    });
    out.textures_delta.clear();
    let (cap_w, cap_h) = at_cap.expect("measured at the cap");
    assert!(cap_w <= 340.0, "the row fits the bubble cap, got {cap_w}");
    // Two lines of 15 px text plus the row's breathing
    // room: clearly more than one line, never three.
    assert!(cap_h > 30.0 && cap_h < 52.0, "two lines at the cap, got {cap_h}");
    let (wide_w, wide_h) = wide.expect("measured wide");
    assert!(wide_h < cap_h, "one line when wide ({wide_h} < {cap_h})");
    assert!(wide_w > cap_w, "the wide row is the sentence's natural width");
}

#[test]
fn album_grid_keeps_its_full_size_at_desktop_widths() {
    // At any stream width where the bubble cap does not
    // bite (the two-pane chat column is never narrower
    // than 550), the grid is exactly the full-size grid:
    // the desktop framing is unchanged.
    let full_w = ALBUM_TILE_W * 2.0 + ALBUM_GAP;
    for avail in [490.0, 620.0, 900.0, 1600.0] {
        let (tile, grid_w) = album_grid(avail);
        assert_eq!(grid_w, full_w, "avail {avail}");
        assert_eq!(tile.x, ALBUM_TILE_W, "avail {avail}");
        assert!((tile.y - ALBUM_TILE_H).abs() < 0.01, "avail {avail}: tile {tile:?}");
    }
}

#[test]
fn album_grid_shrinks_with_a_narrow_stream() {
    // A portrait phone-width stream (a 405-wide window
    // minus the stream's side margins): the grid takes
    // the bubble share of the stream, not its fixed full
    // width, and the tiles keep their aspect as they
    // shrink.
    let (tile, grid_w) = album_grid(385.0);
    assert_eq!(grid_w, 385.0 * BUBBLE_SHARE);
    assert!(grid_w < ALBUM_TILE_W * 2.0 + ALBUM_GAP);
    assert_eq!(tile.x, (grid_w - ALBUM_GAP) / 2.0);
    assert!((tile.y / tile.x - ALBUM_TILE_H / ALBUM_TILE_W).abs() < 0.001);
}

#[test]
fn album_grid_never_spans_the_stream() {
    // Across the whole supported range, from below the
    // minimum window to very wide: the grid never exceeds
    // the bubble cap for the stream it sits in, and never
    // exceeds the stream itself.
    for avail in (120..=2000).step_by(20).map(|w| w as f32) {
        let (_, grid_w) = album_grid(avail);
        assert!(grid_w <= avail * BUBBLE_SHARE + 0.01, "avail {avail}: grid {grid_w}");
        assert!(grid_w <= MAX_BUBBLE_W, "avail {avail}: grid {grid_w}");
        assert!(grid_w <= avail, "avail {avail}: grid {grid_w}");
    }
}

#[test]
fn photo_tile_keeps_its_aspect() {
    // the tile the bubble paints must keep the
    // photo's own aspect. A portrait photo squashed into
    // the height cap reads as a flattened image, not the
    // photo; a panorama lifted by a height floor stretches
    // the other way. The tile fits its aspect inside 300 px
    // wide and 340 tall: a portrait narrows, a panorama is
    // a short strip, and the rendered aspect always matches
    // the source.
    for aspect in [0.5625, 0.75, 1.0, 1.5, 1.78, 4.0] {
        let tile = photo_tile_size(Some(aspect), 300.0);
        let rendered = tile.x / tile.y;
        assert!(
            (rendered - aspect).abs() < 0.01,
            "aspect {aspect}: tile {}x{} renders {rendered}",
            tile.x,
            tile.y
        );
        assert!(tile.x <= 300.01, "aspect {aspect}: tile {} wide", tile.x);
        assert!(tile.y <= 340.01, "aspect {aspect}: tile {} tall", tile.y);
    }
    // The portrait case narrows instead of squashing: a 9:16
    // photo at 300 px wide stands 191 px wide and 340 tall.
    let portrait = photo_tile_size(Some(0.5625), 300.0);
    assert!((portrait.x - 191.25).abs() < 0.01);
    assert_eq!(portrait.y, 340.0);
    // With no known aspect the tile keeps the long-standing
    // 300 by 200 card until the bytes land.
    assert_eq!(photo_tile_size(None, 300.0), Vec2::new(300.0, 200.0));
}

#[test]
fn ultra_wide_video_tile_controls_stay_inside_the_tile() {
    // critic regression: a 15:1 frame paints a
    // 300 by 20 strip, and the full-size 44 px play disc
    // plus the duration chip anchored 22 px above the
    // tile's bottom spilled over the caption under it.
    // The controls shrink and clamp inside the strip; the
    // tile keeps its honest 20 px height, with no floor
    // restored.
    for aspect in [15.0, 19.9] {
        let tile = photo_tile_size(Some(aspect), 300.0);
        assert_eq!(tile.x, 300.0);
        assert!(tile.y < 21.0, "aspect {aspect}: tile {} tall", tile.y);
        let rect = Rect::from_min_size(Pos2::new(10.0, 10.0), tile);
        let controls = video_tile_controls(rect, 34.0);
        let c = rect.center();
        assert!(c.y - controls.disc_r >= rect.top(), "aspect {aspect}: disc top");
        assert!(c.y + controls.disc_r <= rect.bottom(), "aspect {aspect}: disc bottom");
        assert!(controls.glyph < crate::icons::SIZE_CONTROL);
        assert!(controls.chip.top() >= rect.top(), "aspect {aspect}: chip top");
        assert!(
            controls.chip.bottom() <= rect.bottom(),
            "aspect {aspect}: chip bottom {} past tile bottom {}",
            controls.chip.bottom(),
            rect.bottom()
        );
        assert!(controls.chip.left() >= rect.left());
        assert!(controls.chip.right() <= rect.right());
    }
    // Ordinary heights keep the long-standing geometry:
    // 22 px disc, control-size glyph, 16 px chip 6 px
    // above the tile's bottom.
    let rect = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(300.0, 200.0));
    let controls = video_tile_controls(rect, 34.0);
    assert_eq!(controls.disc_r, 22.0);
    assert_eq!(controls.glyph, crate::icons::SIZE_CONTROL);
    assert_eq!(controls.chip.height(), 16.0);
    assert_eq!(rect.bottom() - controls.chip.bottom(), 6.0);
    assert_eq!(controls.chip.left(), rect.left() + 6.0);
}

#[test]
fn square_thumb_crops_a_portrait_instead_of_stretching_it() {
    // the view-once row's 52 px square paints a
    // portrait thumbnail through its centered crop, never
    // stretched into the square.
    let uv = cover_uv(Vec2::splat(52.0), Vec2::new(0.5625, 1.0));
    assert_eq!(uv.width(), 1.0);
    assert!(uv.height() < 1.0);
    assert!((uv.center().y - 0.5).abs() < 0.001);
}

#[test]
fn bubble_radius_sits_on_the_small_step_of_the_radius_scale() {
    // The WhatsApp shape's modest radius: the canonical
    // scale's small step, not the retired 15 px exception.
    assert_eq!(BUBBLE_RADIUS, crate::theme::RADIUS_SMALL);
    assert_eq!(BUBBLE_RADIUS, 12);
}

#[test]
fn file_card_insets_its_row_on_every_side() {
    // The plain card is the row plus the card's vertical
    // padding above and below; the preview card adds the
    // banner and one padding step under it.
    assert_eq!(doc_card_h(false), DOC_CARD_PAD_Y + DOC_ROW_H + DOC_CARD_PAD_Y);
    assert_eq!(doc_card_h(true), DOC_THUMB_H + DOC_CARD_PAD_Y + DOC_ROW_H + DOC_CARD_PAD_Y);
    // The download chip lands inside the card's padded row
    // area, never on the card's edge: with the row inset by
    // DOC_CARD_PAD_X the chip's right edge stops the same
    // distance short of the card's right edge.
    let row = doc_dl_rect(DOC_CARD_PAD_X, DOC_CARD_PAD_Y, 300.0 - 2.0 * DOC_CARD_PAD_X);
    assert_eq!(row.right(), 300.0 - DOC_CARD_PAD_X);
    assert!(row.top() >= DOC_CARD_PAD_Y && row.bottom() <= DOC_CARD_PAD_Y + DOC_ROW_H);
}

#[test]
fn failed_disc_sits_left_of_the_bubble_centred_on_it() {
    // the error disc hangs off the bubble's
    // speaker-opposite side, never inside it and never
    // touching it: one disc gap of clear space, centred
    // on the bubble's height, at the control icon size.
    let bubble = Rect::from_min_size(Pos2::new(500.0, 100.0), Vec2::new(300.0, 60.0));
    let disc = failed_disc_rect(bubble);
    assert_eq!(FAILED_DISC_D, 20.0);
    assert_eq!(disc.width(), FAILED_DISC_D);
    assert_eq!(disc.height(), FAILED_DISC_D);
    assert_eq!(disc.right(), bubble.left() - 8.0);
    assert_eq!(disc.center().y, bubble.center().y);
    assert!(disc.left() >= 0.0, "the disc stays inside the stream column");
}

#[test]
fn meta_glyphs_sit_at_the_row_size_with_matching_reserves() {
    assert_eq!(META_GLYPH_SIZE, 16.0);
    assert_eq!(tick_span(1), 18.0);
    assert_eq!(tick_span(2), 20.0);
    assert_eq!(clock_span(), 20.0);
    // The reserve is the span plus the same gap and slack
    // for every glyph state, so the painted glyph always
    // lands inside the measured meta width.
    assert_eq!(meta_glyph_reserve(true, 0), clock_span() + 7.5);
    assert_eq!(meta_glyph_reserve(false, 2), tick_span(2) + 7.5);
    assert_eq!(meta_glyph_reserve(false, 1), tick_span(1) + 7.5);
    assert_eq!(meta_glyph_reserve(false, 0), 0.0);
}

#[test]
fn placeholder_time_never_reaches_the_meta_row() {
    assert!(is_placeholder_time("\u{2026}"));
    assert!(!is_placeholder_time("10:24"));
    // Sending: no text, the clock paints alone. Settled:
    // no text, the ticks paint alone.
    assert_eq!(meta_display_text(false, false, "\u{2026}"), "");
    // The prefixes survive on their own.
    assert_eq!(meta_display_text(true, false, "\u{2026}"), "Not sent");
    assert_eq!(meta_display_text(false, true, "\u{2026}"), "edited");
    // Real times pass through with their prefixes.
    assert_eq!(meta_display_text(false, false, "10:24"), "10:24");
    assert_eq!(meta_display_text(true, false, "10:24"), "Not sent  10:24");
    assert_eq!(meta_display_text(false, true, "10:24"), "edited  10:24");
}

#[test]
fn poll_rows_grow_with_the_label_wrap() {
    // A one-line label keeps the historical 36 px row;
    // each wrapped line adds its full height so the vote
    // bar always clears the label's last line.
    assert_eq!(poll_option_row_h(17.0), 36.0);
    assert_eq!(poll_option_row_h(20.0), 36.0);
    assert_eq!(poll_option_row_h(34.0), 50.0);
    assert_eq!(poll_option_row_h(51.0), 67.0);
}

#[test]
fn carousel_block_heights_match_the_paint_stack() {
    assert_eq!(carousel_block_h(0), 0.0);
    assert_eq!(carousel_block_h(1), 15.0);
    assert_eq!(carousel_block_h(2), 32.0);
}

#[test]
fn chevron_sits_fully_inside_the_bubble() {
    let bubble = Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(220.0, 64.0));
    let chev = chevron_rect(bubble);
    assert!(chev.left() >= bubble.left());
    assert!(chev.top() >= bubble.top());
    assert!(chev.right() <= bubble.right());
    assert!(chev.bottom() <= bubble.bottom());
    // The zone also keeps its margins to the bubble's
    // right and top edges, so the glyph never crowds the
    // corner arc.
    assert!(bubble.right() - chev.right() >= 6.0);
    assert!(chev.top() - bubble.top() >= 4.0);
}

#[test]
fn voice_controls_clear_the_chevron_zone() {
    // A plain voice bubble: content origin 9 px in from the
    // bubble's left edge and 8 px below its top, inner width
    // the bubble's width less both side paddings. The speed
    // pill and the download chip must end at or left of the
    // chevron zone's left edge, so neither control ever sits
    // under the chevron whose click opens the menu.
    let bubble = Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(282.0, 88.0));
    let inner_w = bubble.width() - 18.0;
    let zone = chevron_rect(bubble);
    let pill = voice_pill_rect(bubble.left() + 9.0, bubble.top() + 8.0, inner_w);
    assert!(pill.right() <= zone.left(), "pill {pill:?} vs zone {zone:?}");
    let chip = voice_dl_rect(bubble.left() + 9.0, bubble.top() + 8.0, inner_w);
    assert!(chip.right() <= zone.left(), "chip {chip:?} vs zone {zone:?}");
}

#[test]
fn chevron_fade_is_solid_at_the_corner_and_clear_at_its_reaches() {
    assert_eq!(chevron_fade_alpha(0.0, 0.0), 1.0);
    assert_eq!(chevron_fade_alpha(CHEVRON_FADE_W, 0.0), 0.0);
    assert_eq!(chevron_fade_alpha(0.0, CHEVRON_FADE_H), 0.0);
    assert_eq!(chevron_fade_alpha(CHEVRON_FADE_W, CHEVRON_FADE_H), 0.0);
    // Halfway along both ramps the two halves multiply.
    assert!((chevron_fade_alpha(CHEVRON_FADE_W / 2.0, CHEVRON_FADE_H / 2.0) - 0.25).abs() < 1e-6);
    // The ramp only ever falls as either distance grows.
    assert!(chevron_fade_alpha(10.0, 8.0) > chevron_fade_alpha(20.0, 8.0));
    assert!(chevron_fade_alpha(10.0, 8.0) > chevron_fade_alpha(10.0, 16.0));
}

#[test]
fn preview_site_takes_the_host_and_drops_www() {
    assert_eq!(preview_site("https://blog.example.com/travel-guide"), "blog.example.com");
    assert_eq!(preview_site("https://www.example.com/a/b"), "example.com");
    assert_eq!(preview_site("example.com/page"), "example.com");
    assert_eq!(preview_site(""), "");
}

#[test]
fn human_size_reads_like_the_reference() {
    assert_eq!(human_size(400), "400 B");
    assert_eq!(human_size(1023), "1023 B");
    assert_eq!(human_size(470 * 1024), "470 KB");
    assert_eq!(human_size(1024 * 1024), "1.0 MB");
    assert_eq!(human_size(1_258_291), "1.2 MB");
    assert_eq!(human_size(2 * 1024 * 1024 * 1024), "2.0 GB");
}

#[test]
fn reaction_strip_wraps_at_the_row_limit() {
    // The owner's case: several distinct reactions with
    // two-digit counts under a narrow bubble. The widths
    // are what the strip's 10 px font produces for an
    // emoji plus a two-digit count.
    let widths = [44.0, 44.0, 44.0];
    let layout = reaction_strip_layout(&widths, 100.0);
    assert_eq!(layout.len(), 3);
    // Every pill's painted extent stays inside the limit,
    // and rows only ever move down, never back up.
    for (i, &(row, x)) in layout.iter().enumerate() {
        assert!(x + widths[i] <= 100.0, "pill {i} overflows its row");
        if i > 0 {
            assert!(row >= layout[i - 1].0, "pill {i} moved back up");
        }
    }
    // The third pill cannot share the first row.
    assert!(layout[2].0 > layout[0].0);
}

#[test]
fn reaction_strip_single_row_is_the_old_march() {
    // When everything fits, positions are exactly the old
    // marching offsets: no visual change.
    let layout = reaction_strip_layout(&[40.0, 40.0, 30.0], 400.0);
    assert_eq!(layout, vec![(0, 0.0), (0, 45.0), (0, 90.0)]);
}

#[test]
fn reaction_strip_many_reactions_stack_rows() {
    let widths = [44.0; 6];
    let layout = reaction_strip_layout(&widths, 132.0);
    let rows = layout.iter().map(|(r, _)| *r).max().unwrap() + 1;
    assert_eq!(rows, 3);
    for (i, &(_, x)) in layout.iter().enumerate() {
        assert!(x + widths[i] <= 132.0, "pill {i} overflows its row");
    }
}

#[test]
fn reaction_pill_label_suppresses_a_single_count() {
    assert_eq!(reaction_pill_label("👍", 1), "👍");
    assert_eq!(reaction_pill_label("👍", 4), "👍 4");
    // The width is the label plus both pads, so a centred
    // label keeps the same pad on either side.
    assert_eq!(reaction_pill_width(20.0), 33.0);
}

#[test]
fn reaction_strip_wide_pill_keeps_its_own_row() {
    // A pill wider than the limit is never split; the next
    // pill starts a fresh row under it.
    let layout = reaction_strip_layout(&[150.0, 40.0], 100.0);
    assert_eq!(layout, vec![(0, 0.0), (1, 0.0)]);
}

#[test]
fn album_caption_and_meta_follow_the_items() {
    // A caption riding only a video still shows under the
    // grid, the first non-empty caption wins, and the meta
    // row is the last item's.
    let mut first = core::model::Message::mine(1, "", "10:00");
    first.kind = core::model::MessageKind::Image { caption: String::new(), view_once: false };
    let mut second = core::model::Message::mine(2, "", "10:01");
    second.kind = core::model::MessageKind::Video {
        caption: "from the trip".to_owned(),
        view_once: false,
        secs: 4,
    };
    let items = vec![first, second];
    assert_eq!(album_caption(&items), Some((2, "from the trip".to_owned())));
    assert_eq!(album_meta_message(&items).map(|m| m.id), Some(2));
    assert_eq!(album_caption(&[]), None);
    assert!(album_meta_message(&[]).is_none());
}

#[test]
fn card_display_name_falls_back_to_the_localized_label() {
    assert_eq!(card_display_name("", "message.document"), "Document");
    assert_eq!(card_display_name("", "message.audio_file"), "Audio file");
    assert_eq!(card_display_name("report.pdf", "message.document"), "report.pdf");
}

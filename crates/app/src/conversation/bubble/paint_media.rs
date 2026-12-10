//! Per-kind paint for the text and media bubbles of
//! message_bubble: the undecryptable placeholder, text
//! with its link embed, photos, stickers, videos and
//! voice notes, split out of the entry at step 8b. The
//! arms are verbatim; the shared locals arrive through
//! the frame and the parameter list. Returns the action
//! the voice waveform's drag-to-seek asked for, if any
//! (the one paint arm that produces one).

use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_media(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    frame: &BubbleFrame,
    media: MediaCtx,
    x: f32,
    mut y: f32,
    inner_w: f32,
) -> Option<BubbleAction> {
    let msg = frame.msg;
    let t = frame.t;
    let mine = frame.mine;
    let small_font = frame.small_font.clone();
    let text_color = frame.text_color;
    let secondary = frame.secondary;
    let mention_color = frame.mention_color;
    let body_text = frame.body_text;
    let embed = &frame.embed;
    let layout = frame.layout;
    let mut action = None;
    match &msg.kind {
        MessageKind::Unavailable => {
            // The undecryptable placeholder paints its
            // sentence directly: no markdown, no selection
            // registration, no highlights, so the stream's
            // text machinery never treats it as content.
            let g = layout_text(
                ui,
                &crate::i18n::t("message.undecryptable"),
                crate::theme::oblique(crate::theme::TEXT_BODY),
                secondary,
                inner_w,
            );
            painter.galley(Pos2::new(x, y), g, secondary);
        }
        MessageKind::Text | MessageKind::System | MessageKind::Notice(_)
            if msg.deleted && !msg.deleted_by_sender =>
        {
            // A deleted message paints as the native tombstone:
            // the no-entry glyph and the placeholder in the
            // oblique face, never the sender's own styling.
            crate::icons::draw(
                painter,
                crate::icons::Icon::Block,
                Pos2::new(x + 8.0, y + 10.0),
                crate::icons::SIZE_ROW,
                secondary,
                rgb(t.bg_panel),
            );
            let g = layout_text(
                ui,
                body_text,
                crate::theme::oblique(crate::theme::TEXT_BODY),
                secondary,
                inner_w - 24.0,
            );
            painter.galley(Pos2::new(x + 24.0, y), g, secondary);
        }
        MessageKind::Text | MessageKind::System | MessageKind::Notice(_) => {
            // The link embed rides above the body text, the
            // way Telegram stacks it: the card is the
            // message's headline, the text its caption.
            if let Some(e) = &embed {
                paint_embed(ui, painter, e, media, x, y, inner_w, t, mine);
                y += e.card_h + 6.0;
            }
            // A Meta AI body carrying formulas paints its
            // math layout instead of the galley: words and
            // typeset formula images on shared baselines. It
            // registers no selection (the flow is not one
            // galley; see crate::latex), and the raw body
            // stays copyable through the context menu.
            let math_layout = if frame.meta_ai && crate::latex::has_math(body_text) {
                crate::latex::body_layout(
                    ui,
                    msg.id,
                    body_text,
                    crate::theme::TEXT_BODY,
                    text_color,
                    rgb(t.bg_panel_alt),
                    mention_color,
                    inner_w,
                    Some(crate::theme::TEXT_BODY * BODY_LEADING),
                    &layout.mention_spans,
                )
            } else {
                None
            };
            if let Some(math) = &math_layout {
                math.paint(painter, Pos2::new(x, y));
            } else {
                let g = crate::markdown::galley_leading_for_mentions(
                    ui,
                    msg.id,
                    body_text,
                    crate::theme::TEXT_BODY,
                    text_color,
                    rgb(t.bg_panel_alt),
                    mention_color,
                    inner_w,
                    Some(crate::theme::TEXT_BODY * BODY_LEADING),
                    &layout.mention_spans,
                );
                // Cross-message selection: the
                // highlight paints under the text, and the
                // galley registers for the stream's hit tests.
                crate::conversation::search_panel::paint_search_highlights(
                    ui,
                    painter,
                    &g,
                    Pos2::new(x, y),
                    t,
                );
                let highlights = crate::conversation::selection::highlights_for(ui, msg.id);
                if !highlights.is_empty() {
                    crate::conversation::selection::paint_highlight(
                        painter,
                        &g,
                        Pos2::new(x, y),
                        &highlights,
                        rgb(t.accent).gamma_multiply(0.35),
                    );
                }
                crate::conversation::selection::register(
                    ui,
                    msg.id,
                    &g,
                    Pos2::new(x, y),
                    body_text,
                );
                painter.galley(Pos2::new(x, y), g.clone(), text_color);
                // Links take the pointing hand: hovering a
                // URL span shows the click affordance the
                // native client gives its links. The span
                // test mirrors the click dispatch exactly
                // (same guards, same span walk).
                if !frame.meta_ai && !crate::markdown::has_block_structure(body_text) {
                    if let Some(pos) = ui.input(|i| i.pointer.hover_pos()) {
                        let spans =
                            crate::markdown::link_segments(body_text, &layout.mention_spans);
                        if !spans.is_empty() {
                            let idx = g.cursor_from_pos(pos - Pos2::new(x, y)).index.0;
                            if spans.iter().any(|(s, e, _)| idx >= *s && idx <= *e) {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                        }
                    }
                }
            }
        }
        MessageKind::Image { caption: _, view_once: true }
            if media.view_once_unavailable && !media.view_once_opened =>
        {
            // Sealed on this device: the special-message
            // row (icon and standard sentence), no
            // thumbnail block, no open action.
            paint_view_once_special_row(
                ui,
                painter,
                x,
                y,
                inner_w,
                t,
                &crate::i18n::t("view_once.photo"),
            );
        }
        MessageKind::Image { caption: _, view_once: true } => {
            // View-once: a blurred thumbnail, an icon and a
            // label until opened; after that only the greyed
            // "Opened" receipt remains. An unavailable row
            // (reached here once it is opened elsewhere)
            // never paints a thumbnail: its bytes never
            // resolved on this device, so the row is the
            // icon and the label only.
            let opened = media.view_once_opened;
            let tex =
                if media.view_once_unavailable { None } else { media.photo_thumb.or(media.photo) };
            paint_view_once_row(
                ui,
                painter,
                x,
                y,
                inner_w,
                t,
                mine,
                tex,
                // The thumbnail's own aspect, or the demo
                // fixture's when the row paints that .
                media.photo_aspect.or_else(|| media.photo.map(|_| crate::media::DEMO_PHOTO_ASPECT)),
                &crate::i18n::t(if opened { "message.opened" } else { "message.photo" }),
                opened,
            );
        }
        MessageKind::Image { caption, view_once: false } => {
            let tile = photo_tile_size(media.photo_aspect, inner_w);
            let img_rect = Rect::from_min_size(Pos2::new(x, y), tile);
            // The tile paints the photo itself when its bytes
            // are here (or the demo fixture, where that is the
            // disclosed content). Until then it paints the
            // wire thumbnail the sender's client embedded:
            // the same photo at preview fidelity, never a
            // substitute image. With neither, it paints a
            // neutral placeholder that is plainly not a photo.
            let tex = match media.photo_tile {
                crate::media::PhotoTile::Real => media.own_photo,
                crate::media::PhotoTile::Demo => media.own_photo.or(media.photo),
                _ => None,
            }
            .or(media.photo_thumb);
            if let Some(tex) = tex {
                crate::widgets::paint_rounded_image(
                    painter,
                    tex,
                    img_rect,
                    Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                    CornerRadius::same(INNER_CARD_RADIUS),
                    Color32::WHITE,
                );
            } else if media.photo_tile == crate::media::PhotoTile::Failed {
                painter.rect_filled(
                    img_rect,
                    CornerRadius::same(INNER_CARD_RADIUS),
                    rgb(t.bg_panel_alt),
                );
                let center = img_rect.center();
                crate::icons::draw(
                    painter,
                    crate::icons::Icon::Image,
                    Pos2::new(center.x, center.y - 8.0),
                    crate::icons::SIZE_LARGE,
                    rgb(t.text_faint),
                    rgb(t.bg_panel_alt),
                );
                let g = layout_text(
                    ui,
                    &crate::i18n::t("photo.unavailable"),
                    FontId::proportional(10.0),
                    rgb(t.text_faint),
                    inner_w - 16.0,
                );
                painter.galley(
                    Pos2::new(center.x - g.size().x / 2.0, center.y + 10.0),
                    g,
                    rgb(t.text_faint),
                );
            } else {
                // Loading (or not yet requested): the tile is
                // a loading block in the photo's own shape,
                // never a glyph or spinner standing in for
                // the picture. Only a failed fetch, above,
                // wears the unavailable glyph and label.
                crate::widgets::paint_loading_block(
                    painter,
                    img_rect,
                    INNER_CARD_RADIUS,
                    t,
                    (msg.id % 10) as usize,
                );
            }
            if !caption.is_empty() {
                let caption_display = core::bidi::display(caption);
                let g = crate::markdown::galley_leading_for(
                    ui,
                    msg.id,
                    &caption_display,
                    crate::theme::TEXT_BODY,
                    text_color,
                    rgb(t.bg_panel_alt),
                    mention_color,
                    inner_w,
                    Some(crate::theme::TEXT_BODY * BODY_LEADING),
                );
                paint_caption_galley(
                    ui,
                    painter,
                    msg.id,
                    &g,
                    Pos2::new(x, y + tile.y + 4.0),
                    &caption_display,
                    text_color,
                    &t,
                );
            }
        }
        MessageKind::Sticker if media.view_once && media.view_once_opened => {
            paint_opened_receipt(ui, painter, x, y, inner_w, t);
        }
        MessageKind::Sticker => {
            // A sticker paints at sticker size (its longest
            // side capped, its own aspect kept), never as a
            // photo card: no frame, no caption, no label.
            let (w, h) = sticker_dims_capped(media.photo_aspect, frame.inner_max.max(0.0));
            let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
            if media.sticker_tile == crate::media::PhotoTile::Real {
                if let Some(tex) = media.own_photo {
                    painter.image(
                        tex,
                        rect,
                        Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
            } else if media.sticker_tile != crate::media::PhotoTile::Failed {
                // Loading (owner reference, 9 Dec 2026): a
                // rounded-square soft gray tile with the
                // circular spinner centred, the native wait
                // treatment, not a glimmer skeleton.
                painter.rect_filled(
                    rect,
                    CornerRadius::same(16),
                    rgb(core::theme::mix(t.bg_panel_alt, t.border, 0.35)),
                );
                let spin = Rect::from_center_size(rect.center(), Vec2::splat(28.0));
                let mut slot = ui.new_child(egui::UiBuilder::new().max_rect(spin));
                crate::widgets::spinner(&mut slot, 24.0);
            } else {
                painter.rect_filled(rect, CornerRadius::same(16), rgb(t.bg_panel_alt));
                // A failed fetch paints the Info glyph, not
                // the generic image glyph: it is a state,
                // not a picture, and clicking the tile
                // retries (the voice note's failure glyph
                // swap is the same signal).
                let glyph = if media.sticker_tile == crate::media::PhotoTile::Failed {
                    crate::icons::Icon::Info
                } else {
                    crate::icons::Icon::Image
                };
                crate::icons::draw(
                    painter,
                    glyph,
                    rect.center(),
                    crate::icons::SIZE_LARGE,
                    rgb(t.text_faint),
                    rgb(t.bg_panel_alt),
                );
            }
        }
        MessageKind::Video { caption, view_once, secs } => {
            if *view_once && media.view_once_unavailable && !media.view_once_opened {
                // Sealed on this device: the special-message
                // row, no thumbnail block, no open action.
                paint_view_once_special_row(
                    ui,
                    painter,
                    x,
                    y,
                    inner_w,
                    t,
                    &crate::i18n::t("view_once.video"),
                );
            } else if *view_once {
                let opened = media.view_once_opened;
                // As with photos: an unavailable row paints
                // no thumbnail, opened or not.
                let tex = if media.view_once_unavailable { None } else { media.video_thumb };
                paint_view_once_row(
                    ui,
                    painter,
                    x,
                    y,
                    inner_w,
                    t,
                    mine,
                    tex,
                    media.video_aspect,
                    &crate::i18n::t(if opened { "message.opened" } else { "message.video" }),
                    opened,
                );
            } else {
                let tile = photo_tile_size(media.video_aspect, inner_w);
                let img_rect = Rect::from_min_size(Pos2::new(x, y), tile);
                if media.video_tile == crate::media::VideoTile::Thumb && media.video_thumb.is_some()
                {
                    painter.rect_filled(
                        img_rect,
                        CornerRadius::same(INNER_CARD_RADIUS),
                        rgb(t.bg_panel_alt),
                    );
                } else {
                    // No poster frame yet: the tile is a
                    // loading block under the play control,
                    // never a flat placeholder panel.
                    crate::widgets::paint_loading_block(
                        painter,
                        img_rect,
                        INNER_CARD_RADIUS,
                        t,
                        (msg.id % 10) as usize,
                    );
                }
                // The video's own thumbnail paints when its
                // bytes are here: a real frame of the video,
                // never a generated picture. Without one the
                // neutral panel above is the presentation.
                if media.video_tile == crate::media::VideoTile::Thumb {
                    if let Some(tex) = media.video_thumb {
                        crate::widgets::paint_rounded_image(
                            painter,
                            tex,
                            img_rect,
                            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                            CornerRadius::same(INNER_CARD_RADIUS),
                            Color32::WHITE,
                        );
                    }
                }
                // Play glyph + duration chip, WhatsApp-style:
                // the centre disc is a dark translucent circle
                // with a white glyph, and the duration rides on
                // a dark scrim chip so it survives bright frames.
                // On an ultra-wide frame's short strip both
                // controls shrink and clamp inside the tile
                // instead of spilling over the caption
                // ; the tile keeps its source aspect.
                let dur = format!("{}:{:02}", secs / 60, secs % 60);
                let g = layout_text(ui, &dur, FontId::proportional(10.0), Color32::WHITE, 60.0);
                let controls = video_tile_controls(img_rect, g.size().x + 10.0);
                let c = img_rect.center();
                let disc_fill = crate::tokens::media::DISC_SCRIM;
                painter.circle_filled(c, controls.disc_r, disc_fill);
                crate::icons::draw(
                    painter,
                    crate::icons::Icon::Play,
                    c,
                    controls.glyph,
                    Color32::WHITE,
                    disc_fill,
                );
                let chip = controls.chip;
                painter.rect_filled(
                    chip,
                    CornerRadius::same(crate::theme::RADIUS_TINY),
                    crate::tokens::media::DISC_SCRIM_STRONG,
                );
                painter.galley(
                    Pos2::new(chip.left() + 5.0, chip.top() + (chip.height() - g.size().y) / 2.0),
                    g,
                    Color32::WHITE,
                );
                if media.video_gif {
                    // A GIF animates in place: the live frame
                    // texture paints over the poster and no play
                    // disc is offered (the click still opens the
                    // viewer, where the same loop runs with its
                    // transport rules).
                    if let Some(frame_tex) = media.gif_frame {
                        crate::widgets::paint_rounded_image(
                            painter,
                            frame_tex,
                            img_rect,
                            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                            CornerRadius::same(INNER_CARD_RADIUS),
                            Color32::WHITE,
                        );
                    }
                }
                if media.video_gif {
                    // The badge rides the tile's top-left
                    // (the duration owns the bottom-left): a
                    // short strip rect at the top makes the
                    // shared badge painter land there.
                    let strip =
                        Rect::from_min_size(Pos2::new(x, y), Vec2::new(tile.x, tile.y.min(26.0)));
                    paint_tile_badge(ui, painter, strip, "GIF", t);
                }
                if !caption.is_empty() {
                    let caption_display = core::bidi::display(caption);
                    let g = crate::markdown::galley_leading_for(
                        ui,
                        msg.id,
                        &caption_display,
                        crate::theme::TEXT_BODY,
                        text_color,
                        rgb(t.bg_panel_alt),
                        mention_color,
                        inner_w,
                        Some(crate::theme::TEXT_BODY * BODY_LEADING),
                    );
                    paint_caption_galley(
                        ui,
                        painter,
                        msg.id,
                        &g,
                        Pos2::new(x, y + tile.y + 4.0),
                        &caption_display,
                        text_color,
                        &t,
                    );
                }
            }
        }
        MessageKind::Voice { .. } if media.view_once && media.view_once_opened => {
            paint_opened_receipt(ui, painter, x, y, inner_w, t);
        }
        MessageKind::Voice { .. }
            if media.view_once && media.view_once_unavailable && !media.view_once_opened =>
        {
            paint_view_once_special_row(
                ui,
                painter,
                x,
                y,
                inner_w,
                t,
                &crate::i18n::t("view_once.voice"),
            );
        }
        MessageKind::Voice { secs, waveform } => {
            // WhatsApp layout: a round play button on the left,
            // the bar waveform beside it with the played portion
            // in the accent and the rest faint, the duration
            // under the waveform, and a speed pill at the right
            // while a playback session is active.
            let snap = media.voice;
            // Progress and the unplayed dot derive from the
            // persisted played record, not from the session's
            // existence: a session is ephemeral (it ends, is
            // replaced by another note, and is gone after a
            // restart), while the record is what a played note
            // keeps. A live session's own progress wins while
            // it runs; a recorded note with no session paints
            // its full heard fill.
            let progress = voice_paint_progress(media.voice_played, snap.map(|s| s.progress));
            let playing = snap.is_some_and(|s| s.playing);
            // An incoming note carries the sender's avatar at
            // the left with the mic badge on it, the native
            // voice-note head; the play disc shifts right to
            // make room for it.
            if !mine {
                if let Some(sender) = msg.sender.as_deref() {
                    let center = Pos2::new(x + 17.0, y + 24.0);
                    avatar::paint_sender_avatar(painter, center, Some(sender), media.sender_photo);
                    let badge = Pos2::new(center.x + 12.0, center.y + 12.0);
                    painter.circle_filled(badge, 7.5, rgb(t.accent));
                    crate::icons::draw(
                        painter,
                        crate::icons::Icon::Mic,
                        badge,
                        10.0,
                        Color32::WHITE,
                        rgb(t.accent),
                    );
                }
            }
            let disc = Pos2::new(x + if mine { 20.0 } else { 62.0 }, y + 24.0);
            // A note whose bytes were requested but produced
            // no session (still fetching, or failed) wears a
            // muted disc instead of the accent one: it is not
            // playable right now, and the button must not
            // promise otherwise. Clicking it retries.
            let unavailable = if snap.is_none() { media.voice_fetch } else { None };
            match unavailable {
                Some(state) => {
                    let fill = inner_card_fill(t, mine);
                    painter.circle_filled(disc, 19.0, fill);
                    if state == crate::state::VoiceFetchState::Loading {
                        // Bytes in flight: the play disc is a
                        // loading disc, never a spinner or a
                        // muted placeholder disc.
                        crate::widgets::paint_loading_disc(painter, disc, 19.0);
                    } else {
                        // Failed is the only other fetch state:
                        // the glyph swap to Info is its signal,
                        // and clicking the disc retries.
                        crate::icons::draw(
                            painter,
                            crate::icons::Icon::Info,
                            disc,
                            crate::icons::SIZE_CONTROL,
                            rgb(t.text_faint),
                            fill,
                        );
                    }
                }
                None => {
                    // The play disc is the native filled disc:
                    // a solid accent disc with a white glyph.
                    let fill = rgb(t.accent);
                    painter.circle_filled(disc, 19.0, fill);
                    crate::icons::draw(
                        painter,
                        if playing { crate::icons::Icon::Pause } else { crate::icons::Icon::Play },
                        disc,
                        crate::icons::SIZE_CONTROL,
                        Color32::WHITE,
                        fill,
                    );
                }
            }
            let wave =
                voice_wave_rect(x, y, inner_w, snap.is_some(), !mine && snap.is_none(), !mine);
            let bar_x0 = wave.left();
            let bar_x1 = wave.right();
            let bar_cy = wave.center().y;
            let n = waveform.len().max(1);
            let pitch = ((bar_x1 - bar_x0) / n as f32).max(1.0);
            // Block bars: every bar is a 4 px block with a
            // near-square corner, whatever the pitch. Where
            // the pitch is tighter than the block, adjacent
            // blocks merge into one run, which is the block
            // look the waveform was picked for.
            let bar_w = 4.0;
            for (i, h) in waveform.iter().enumerate() {
                let bx = bar_x0 + (i as f32 + 0.5) * pitch;
                let bh = (h * 22.0).max(3.0);
                let played = (i as f32 + 0.5) / n as f32 <= progress;
                let color = if played { rgb(t.accent) } else { rgb(t.text_faint) };
                painter.rect_filled(
                    Rect::from_min_size(
                        Pos2::new(bx - bar_w / 2.0, bar_cy - bh / 2.0),
                        Vec2::new(bar_w, bh),
                    ),
                    CornerRadius::same(1),
                    color,
                );
            }
            // The waveform is the scrubber: clicks on it are
            // dispatched by position with the bubble's click
            // handling above, and this strip adds drag-to-seek
            // plus a hover playhead line. It senses only the
            // strip, so drags starting anywhere else on the
            // bubble still scroll the stream.
            let wave_resp = ui
                .interact(
                    wave,
                    egui::Id::unique(("whatNext_voice_wave", msg.id)),
                    egui::Sense::click_and_drag(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if wave_resp.hovered() || wave_resp.dragged() {
                if let Some(p) = wave_resp.interact_pointer_pos() {
                    let lx = p.x.clamp(wave.left(), wave.right());
                    painter.line_segment(
                        [Pos2::new(lx, wave.top() + 1.0), Pos2::new(lx, wave.bottom() - 1.0)],
                        Stroke::new(1.0_f32, rgb(t.text_primary)),
                    );
                }
            }
            if wave_resp.clicked() || wave_resp.dragged() {
                if let Some(p) = wave_resp.interact_pointer_pos() {
                    action = Some(BubbleAction::SeekVoice(msg.id, voice_seek_fraction(wave, p.x)));
                }
            }
            // Elapsed time while a session is active (the
            // engine's own consumed position), the total
            // duration otherwise; both as m:ss. Received notes
            // wear a small download chip in the top-right corner
            // while no playback session occupies it (the speed
            // pill parks there when one is).
            let shown_secs = match snap {
                Some(s) => voice_shown_secs(s.elapsed_secs, *secs),
                None => *secs,
            };
            let dur = format!("{}:{:02}", shown_secs / 60, shown_secs % 60);
            let g = layout_text(ui, &dur, small_font.clone(), secondary, 48.0);
            let dur_w = g.size().x;
            painter.galley(Pos2::new(bar_x0, y + 33.0), g, secondary);
            if voice_show_unplayed_dot(mine, media.voice_played, snap.is_some()) {
                // The unplayed dot: an incoming note nobody has
                // played in this client yet wears the accent dot
                // beside its duration, the native unplayed mark.
                painter.circle_filled(
                    Pos2::new(bar_x0 + dur_w + 9.0, y + 38.5),
                    4.0,
                    rgb(t.accent),
                );
            }
            if !mine && snap.is_none() {
                let dl = voice_dl_rect(x, y, inner_w);
                let resp = ui
                    .interact(dl, egui::Id::unique(("voice_dl", msg.id)), egui::Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                // The disc fill derives from the bubble fill
                // (the inner-card step), not the panel alt:
                // on an incoming bubble the panel alt is the
                // bubble's own color, which made the disc
                // invisible and the glyph read as clipped
                // against the bubble's right edge.
                let dl_base = core::theme::pressed_step(t.bubble_in);
                // The disc's hover and pressed steps crossfade
                // through the shared factors like every other
                // control, instead of snapping between fills.
                let hov = crate::anim::hover_factor(ui, ("voice_dl", msg.id), resp.hovered());
                let press = crate::anim::press_factor(
                    ui,
                    ("voice_dl", msg.id),
                    resp.is_pointer_button_down_on(),
                );
                let fill = rgb(core::theme::mix(
                    core::theme::mix(dl_base, core::theme::hover_step(dl_base), hov),
                    core::theme::pressed_step(dl_base),
                    press,
                ));
                painter.circle_filled(dl.center(), VOICE_DL / 2.0, fill);
                if media.downloading {
                    // The download is in flight: the chip
                    // spins (the shared spinner at the voice
                    // disc size) instead of offering the same
                    // download again.
                    let slot_rect = Rect::from_center_size(dl.center(), Vec2::splat(VOICE_DL));
                    let mut slot = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(slot_rect)
                            .layout(Layout::centered_and_justified(egui::Direction::TopDown)),
                    );
                    crate::widgets::spinner(&mut slot, 17.0);
                } else {
                    crate::icons::draw(
                        painter,
                        crate::icons::Icon::Download,
                        dl.center(),
                        crate::icons::SIZE_ROW,
                        rgb(t.accent),
                        fill,
                    );
                }
            }
            if let Some(s) = snap {
                let prect = voice_pill_rect(x, y, inner_w);
                // The pill is a button (a click cycles the
                // rate), so it answers the pointer like the
                // download chip beside it: hover and pressed
                // fills crossfade through the shared factors
                // and the cursor says it is pressable. Hover
                // sense only: the click itself stays with
                // the bubble's dispatch above.
                let resp = ui
                    .interact(
                        prect,
                        egui::Id::unique(("voice_speed", msg.id)),
                        egui::Sense::hover(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let pill_base =
                    core::theme::pressed_step(if mine { t.bubble_out } else { t.bubble_in });
                let hov = crate::anim::hover_factor(ui, ("voice_speed", msg.id), resp.hovered());
                let press = crate::anim::press_factor(
                    ui,
                    ("voice_speed", msg.id),
                    resp.is_pointer_button_down_on(),
                );
                let fill = rgb(core::theme::mix(
                    core::theme::mix(pill_base, core::theme::hover_step(pill_base), hov),
                    core::theme::pressed_step(pill_base),
                    press,
                ));
                painter.rect_filled(
                    prect,
                    CornerRadius::same((prect.height() / 2.0).round() as u8),
                    fill,
                );
                let speed_name =
                    format!("{}: {}", crate::i18n::t("voice.speed_label"), speed_label(s.speed));
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, speed_name.clone())
                });
                let label = speed_label(s.speed);
                let g =
                    layout_text(ui, label, FontId::proportional(12.0), text_color, VOICE_PILL_W);
                painter.galley(
                    Pos2::new(
                        prect.center().x - g.size().x / 2.0,
                        prect.center().y - g.size().y / 2.0,
                    ),
                    g,
                    text_color,
                );
            }
        }
        _ => {}
    }
    action
}

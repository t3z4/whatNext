//! The click dispatch of message_bubble: which
//! BubbleAction a primary click on the bubble asks for,
//! split out of the entry at step 8b. The match arms are
//! verbatim; the shared locals arrive through the frame
//! and the parameter list.

use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn click_action(
    ui: &mut egui::Ui,
    frame: &BubbleFrame,
    media: &MediaCtx,
    response: &egui::Response,
    body_galley: &std::sync::Arc<egui::Galley>,
    rect: Rect,
    inner_w: f32,
) -> Option<BubbleAction> {
    let msg = frame.msg;
    let mine = frame.mine;
    let text_color = frame.text_color;
    let pad_x = frame.pad_x;
    let pad_top = frame.pad_top;
    let sender_h = frame.sender_h;
    let quote_h = frame.quote_h;
    let fwd_h = frame.fwd_h;
    // The quote block is a navigation target before it is
    // content: a click inside it jumps to the quoted message,
    // whatever kind of bubble carries the quote (a photo
    // bubble's own click still opens the photo, but only
    // outside the block).
    if frame.quote.is_some() {
        if let Some(pos) = response.interact_pointer_pos() {
            if quote_block_rect(rect, pad_x, pad_top, sender_h, fwd_h, inner_w, quote_h)
                .contains(pos)
            {
                return Some(BubbleAction::JumpToQuote(msg.id));
            }
        }
    }
    match msg.kind {
        MessageKind::Voice { .. }
            if media.view_once && media.view_once_unavailable && !media.view_once_opened =>
        {
            // The unavailable placeholder is not a
            // player: no playback, seek, or save on
            // the live path.
            None
        }
        MessageKind::Voice { .. } => {
            // A click on the speed pill cycles the rate; a
            // click on the waveform seeks; a click on the
            // download chip (received notes, no active
            // session) saves the audio; a click anywhere
            // else toggles playback.
            let vx = rect.left() + pad_x;
            let vy = rect.top() + pad_top + sender_h + fwd_h + quote_h;
            let pos = response.interact_pointer_pos();
            let on_pill = media.voice.is_some()
                && pos.is_some_and(|p| voice_pill_rect(vx, vy, inner_w).contains(p));
            let on_dl = !mine
                && media.voice.is_none()
                && pos.is_some_and(|p| voice_dl_rect(vx, vy, inner_w).contains(p));
            let wave = voice_wave_rect(
                vx,
                vy,
                inner_w,
                media.voice.is_some(),
                !mine && media.voice.is_none(),
                !mine,
            );
            if on_pill {
                Some(BubbleAction::CycleVoiceSpeed(msg.id))
            } else if on_dl {
                Some(BubbleAction::Download(msg.id))
            } else if let Some(p) = pos.filter(|p| wave.contains(*p)) {
                Some(BubbleAction::SeekVoice(msg.id, voice_seek_fraction(wave, p.x)))
            } else {
                Some(BubbleAction::ToggleVoice(msg.id))
            }
        }
        MessageKind::Document { .. } if !mine && !media.view_once => {
            response.interact_pointer_pos().and_then(|pos| {
                let dx = rect.left() + pad_x + DOC_CARD_PAD_X;
                let dy = rect.top()
                    + pad_top
                    + sender_h
                    + quote_h
                    + if media.document_thumb.is_some() {
                        DOC_THUMB_H + DOC_CARD_PAD_Y
                    } else {
                        DOC_CARD_PAD_Y
                    };
                doc_dl_rect(dx, dy, inner_w - 2.0 * DOC_CARD_PAD_X)
                    .contains(pos)
                    .then_some(BubbleAction::Download(msg.id))
            })
        }
        MessageKind::Audio { .. } if !mine && !media.view_once => {
            response.interact_pointer_pos().and_then(|pos| {
                let dx = rect.left() + pad_x + DOC_CARD_PAD_X;
                let dy = rect.top() + pad_top + sender_h + fwd_h + quote_h + DOC_CARD_PAD_Y;
                doc_dl_rect(dx, dy, inner_w - 2.0 * DOC_CARD_PAD_X)
                    .contains(pos)
                    .then_some(BubbleAction::Download(msg.id))
            })
        }
        MessageKind::Sticker => sticker_click_action(
            media.sticker_tile,
            media.view_once,
            media.view_once_opened,
            msg.id,
        ),
        MessageKind::Location { latitude, longitude, .. } => {
            Some(BubbleAction::OpenLocation(latitude, longitude))
        }
        MessageKind::Image { view_once: true, .. } | MessageKind::Video { view_once: true, .. }
            if !media.view_once_opened && !media.view_once_unavailable =>
        {
            Some(BubbleAction::OpenViewOnce(msg.id))
        }
        MessageKind::Image { view_once: false, .. } => Some(BubbleAction::OpenPhoto(msg.id)),
        MessageKind::Video { view_once: false, .. } => Some(BubbleAction::OpenPhoto(msg.id)),
        MessageKind::Contact { ref name, ref phone } => {
            // Zones follow the paint pass: the head and the
            // first action row message the contact, the second
            // row saves them.
            response.interact_pointer_pos().and_then(|pos| {
                let top = rect.top() + pad_top + sender_h + quote_h;
                let head_h = body_galley.size().y + 22.0;
                let rel = pos.y - top;
                if rel < head_h + CONTACT_ACTION_H {
                    Some(BubbleAction::ContactMessage(name.clone(), phone.clone()))
                } else if rel < head_h + 2.0 * CONTACT_ACTION_H {
                    Some(BubbleAction::ContactAdd(name.clone(), phone.clone()))
                } else {
                    None
                }
            })
        }
        MessageKind::Order { .. } => Some(BubbleAction::OpenOrder(msg.id)),
        MessageKind::Poll { ref options, multiple, .. } => {
            // Rows start below the question galley;
            // each row is as tall as its label's
            // wrap (the measure and paint passes'
            // shared heights), so a tap lands on
            // the option it visually hit. Below the options
            // sits the View votes row, which toggles the
            // voter list instead of voting.
            response.interact_pointer_pos().and_then(|pos| {
                let hint_h = layout_text(
                    ui,
                    &poll_select_hint(*multiple),
                    FontId::proportional(13.0),
                    text_color,
                    inner_w,
                )
                .size()
                .y;
                let mut row_top = rect.top()
                    + pad_top
                    + sender_h
                    + fwd_h
                    + quote_h
                    + body_galley.size().y
                    + POLL_HINT_GAP_TOP
                    + hint_h
                    + POLL_HINT_GAP_BOTTOM;
                let mut hit = None;
                if pos.y >= row_top {
                    for (idx, (label, _)) in options.iter().enumerate() {
                        let lh = layout_text(
                            ui,
                            label,
                            FontId::proportional(INNER_BODY_SIZE),
                            text_color,
                            inner_w - 60.0,
                        )
                        .size()
                        .y;
                        let rh = poll_option_row_h(lh);
                        if pos.y < row_top + rh {
                            hit = Some(BubbleAction::Vote(msg.id, idx));
                            break;
                        }
                        row_top += rh;
                    }
                    if hit.is_none()
                        && options.iter().any(|o| o.1 > 0)
                        && pos.y >= row_top
                        && pos.y < row_top + POLL_VOTES_ROW_H
                    {
                        hit = Some(BubbleAction::TogglePollVotes(msg.id));
                    }
                }
                hit
            })
        }
        MessageKind::Unsupported { .. } => {
            // Nothing in an unsupported bubble is
            // actionable: its payload is precisely
            // the content no handler exists for.
            None
        }
        MessageKind::Buttons { ref buttons, ref footer, .. } if !mine => {
            // A tap on an action row answers the
            // message; the rows span the bubble's full
            // width under the body and footer, at the
            // shared action-row pitch.
            response.interact_pointer_pos().and_then(|pos| {
                if pos.x < rect.left() || pos.x > rect.right() {
                    return None;
                }
                let footer_h = if footer.is_empty() {
                    0.0
                } else {
                    interactive_line_h(
                        layout_text(ui, footer, FontId::proportional(12.0), text_color, inner_w)
                            .size()
                            .y,
                    )
                };
                let top = rect.top()
                    + pad_top
                    + sender_h
                    + quote_h
                    + body_galley.size().y
                    + 6.0
                    + footer_h;
                if pos.y < top {
                    return None;
                }
                let idx = ((pos.y - top) / BUTTON_ROW_PITCH) as usize;
                if idx < buttons.len() {
                    let button = &buttons[idx];
                    // A button carrying an action
                    // payload does that action; a
                    // plain button is a quick reply,
                    // answered by its wire id.
                    match &button.action {
                        Some(core::model::ButtonAction::Url(url)) => {
                            // A URL button opens web schemes
                            // only. The shared opener also
                            // admits tel:, but that allowance
                            // exists for the call button's own
                            // construction below; a sender's
                            // URL value carrying tel: (or any
                            // other scheme) must not reach a
                            // local handler through this arm.
                            let web = url.split_once(':').is_some_and(|(scheme, _)| {
                                matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https")
                            });
                            web.then(|| BubbleAction::OpenExternal(url.clone()))
                        }
                        Some(core::model::ButtonAction::Call(number)) => {
                            Some(BubbleAction::OpenExternal(format!("tel:{number}")))
                        }
                        Some(core::model::ButtonAction::CopyCode(code)) => {
                            Some(BubbleAction::CopyText(code.clone()))
                        }
                        None => Some(BubbleAction::InteractiveChoice(
                            msg.id,
                            false,
                            button.id.clone(),
                            button.text.clone(),
                        )),
                    }
                } else {
                    None
                }
            })
        }
        MessageKind::ListMsg { ref description, ref footer, .. } if !mine => {
            // A tap on the opener row opens the
            // selection sheet; the rows themselves live
            // in the sheet, not in the bubble. The walk
            // mirrors the paint pass's stack: title,
            // description, footer, opener row.
            response.interact_pointer_pos().and_then(|pos| {
                if pos.x < rect.left() || pos.x > rect.right() {
                    return None;
                }
                let desc_h = if description.is_empty() {
                    0.0
                } else {
                    crate::markdown::galley_leading_for(
                        ui,
                        msg.id,
                        &core::bidi::display(description),
                        12.0,
                        frame.secondary,
                        rgb(frame.t.bg_panel_alt),
                        frame.mention_color,
                        inner_w,
                        None,
                    )
                    .size()
                    .y + 4.0
                };
                let footer_h = if footer.is_empty() {
                    0.0
                } else {
                    interactive_line_h(
                        layout_text(ui, footer, FontId::proportional(12.0), text_color, inner_w)
                            .size()
                            .y,
                    )
                };
                let top = rect.top()
                    + pad_top
                    + sender_h
                    + quote_h
                    + body_galley.size().y
                    + desc_h
                    + 6.0
                    + footer_h;
                (pos.y >= top && pos.y < top + BUTTON_ROW_PITCH)
                    .then_some(BubbleAction::OpenListSheet(msg.id))
            })
        }
        MessageKind::Event {
            ref description,
            ref location,
            ref join_link,
            scheduled_call,
            canceled,
            extra_guests,
            my_rsvp,
            ..
        } => {
            // The card's zones, in paint order (the
            // shared layout formula): the join link
            // row opens the link, the three RSVP
            // buttons answer, and the guest stepper
            // adjusts my extra guests.
            response.interact_pointer_pos().and_then(|pos| {
                let content_top = rect.top() + pad_top + sender_h + fwd_h + quote_h;
                let content_x = rect.left() + pad_x;
                let desc_h = event_desc_h(ui, description, inner_w, text_color);
                let show_guests = event_show_guests(extra_guests, my_rsvp, canceled);
                let when = frame.derived.event_when.as_deref().unwrap_or("");
                let when_h = event_row_h(ui, when, inner_w - EVENT_TILE - 8.0, text_color);
                let mut y = content_top + event_head_h(body_galley.size().y, when_h);
                if !location.is_empty() {
                    y += 6.0 + event_row_h(ui, location, inner_w - 20.0, text_color);
                }
                if desc_h > 0.0 {
                    y += 6.0 + desc_h;
                }
                if !join_link.is_empty() {
                    let label = if scheduled_call {
                        crate::i18n::t("event.join_call")
                    } else {
                        join_link.clone()
                    };
                    let link_h = event_row_h(ui, &label, inner_w - 20.0, text_color);
                    let link_top = y + 2.0;
                    if pos.y >= link_top && pos.y < link_top + link_h && pos.x >= content_x {
                        return Some(BubbleAction::OpenJoinLink(join_link.clone()));
                    }
                    y += 2.0 + link_h;
                }
                if canceled {
                    return None;
                }
                let btn_top = y + 8.0 + EVENT_LINE_H + 8.0;
                if pos.y >= btn_top && pos.y < btn_top + EVENT_RSVP_H {
                    let bw = inner_w / 3.0;
                    let rel = pos.x - content_x;
                    if rel >= 0.0 {
                        let idx = (rel / bw) as i32;
                        if (0..3).contains(&idx) {
                            return Some(BubbleAction::Rsvp(
                                msg.id,
                                [
                                    core::model::EventRsvp::Going,
                                    core::model::EventRsvp::Maybe,
                                    core::model::EventRsvp::NotGoing,
                                ][idx as usize],
                            ));
                        }
                    }
                    return None;
                }
                if show_guests {
                    let g_top = btn_top + EVENT_RSVP_H + 6.0;
                    if pos.y >= g_top && pos.y < g_top + EVENT_GUESTS_H {
                        if pos.x >= content_x && pos.x < content_x + 26.0 {
                            return Some(BubbleAction::EventGuests(msg.id, -1));
                        }
                        if pos.x >= content_x + inner_w - 26.0 && pos.x < content_x + inner_w {
                            return Some(BubbleAction::EventGuests(msg.id, 1));
                        }
                    }
                }
                None
            })
        }
        MessageKind::Text | MessageKind::System => {
            let pos = response.interact_pointer_pos()?;
            // The link embed card rides above the body text;
            // a click on the card opens its URL, the action
            // the card's button-like paint promises. The
            // target still passes the shared scheme allowlist
            // when the action lands.
            if let (Some(embed), Some(preview)) = (frame.embed.as_ref(), msg.link_preview.as_ref())
            {
                let card = Rect::from_min_size(
                    Pos2::new(
                        rect.left() + pad_x,
                        rect.top() + pad_top + sender_h + fwd_h + quote_h,
                    ),
                    Vec2::new(inner_w, embed.card_h),
                );
                if card.contains(pos) {
                    return Some(BubbleAction::OpenExternal(preview.url.clone()));
                }
            }
            // A click on a link in the body opens it; clicks
            // elsewhere in the text stay with the text
            // (selection). The hit-test rebuilds the galley
            // at the painted wrap width (the measure galley
            // wraps at the pre-clamp cap, so its cursor math
            // would land on the wrong characters), maps the
            // click to a rendered byte index, and checks it
            // against the body's link spans. Math bodies and
            // block-structured bodies render through job text
            // whose offsets diverge from the spans, so they
            // keep selection-only clicks.
            if frame.meta_ai || crate::markdown::has_block_structure(frame.body_text) {
                return None;
            }
            let spans =
                crate::markdown::link_segments(frame.body_text, &frame.layout.mention_spans);
            if spans.is_empty() {
                return None;
            }
            let card_h = frame.embed.as_ref().map_or(0.0, |e| e.card_h + 6.0);
            let origin = Pos2::new(
                rect.left() + pad_x,
                rect.top() + pad_top + sender_h + fwd_h + quote_h + card_h,
            );
            if pos.x < origin.x || pos.y < origin.y {
                return None;
            }
            let galley = crate::markdown::galley_leading_for_mentions(
                ui,
                msg.id,
                frame.body_text,
                crate::theme::TEXT_BODY,
                text_color,
                rgb(frame.t.bg_panel_alt),
                frame.mention_color,
                inner_w,
                Some(crate::theme::TEXT_BODY * BODY_LEADING),
                &frame.layout.mention_spans,
            );
            let idx = galley.cursor_from_pos(pos - origin).index.0;
            spans
                .iter()
                .find(|(start, end, _)| idx >= *start && idx <= *end)
                .map(|(_, _, url)| BubbleAction::OpenExternal(url.clone()))
        }
        _ => None,
    }
}

/// The quote block's rect inside a bubble, in the head
/// stack's own coordinates: below the pad, the sender name
/// and the forwarded line, spanning the inner width, as
/// tall as the block paints (the quote height less its
/// trailing gap). Shared by the click dispatch and its
/// tests so the hit area is exactly the painted card.
pub(super) fn quote_block_rect(
    rect: Rect,
    pad_x: f32,
    pad_top: f32,
    sender_h: f32,
    fwd_h: f32,
    inner_w: f32,
    quote_h: f32,
) -> Rect {
    Rect::from_min_size(
        Pos2::new(rect.left() + pad_x, rect.top() + pad_top + sender_h + fwd_h),
        Vec2::new(inner_w, (quote_h - 6.0).max(0.0)),
    )
}

/// What a primary click on a sticker bubble asks for, decided
/// from the tile state alone so the dispatch is testable
/// without a window: a failed tile retries its fetch (the
/// retry gesture the tile has always had), an opened
/// view-once sticker is a receipt rather than artwork and
/// opens nothing, and every other sticker opens its pack
/// view, the native tap on a sticker.
pub(super) fn sticker_click_action(
    tile: crate::media::PhotoTile,
    view_once: bool,
    view_once_opened: bool,
    id: u64,
) -> Option<BubbleAction> {
    if tile == crate::media::PhotoTile::Failed {
        return Some(BubbleAction::RetrySticker(id));
    }
    if view_once && view_once_opened {
        return None;
    }
    Some(BubbleAction::OpenStickerPack(id))
}

/// Opens a sender-controlled external target (an event's
/// join link, a template button's link or call target) in
/// the system opener, on the user's own click only, when
/// its scheme is allowed: only the web schemes and `tel:`
/// (the template call button's own construction). A target
/// with no scheme, or any other scheme, is refused here
/// rather than handed to whatever local handler claims it.
pub(crate) fn open_external_target(target: &str) {
    if external_target_allowed(target) {
        let _ = open::that(target);
    }
}

/// Whether a sender-controlled target may be handed to the
/// system opener: an explicit http, https or tel scheme and
/// no whitespace or control characters anywhere, so a value
/// padded or split with controls cannot be reinterpreted by
/// the OS handler as a different target than the one checked.
pub(crate) fn external_target_allowed(target: &str) -> bool {
    if target.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some((scheme, rest)) = target.split_once(':') else {
        return false;
    };
    !rest.is_empty() && matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https" | "tel")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_targets_are_limited_to_web_and_tel_schemes() {
        for ok in [
            "https://example.com/x",
            "http://example.com",
            "tel:+15550134472",
            "HTTPS://example.com",
        ] {
            assert!(external_target_allowed(ok), "{ok} should open");
        }
        for bad in [
            "file:///etc/passwd",
            "smb://host/share",
            "custom-scheme://run",
            "example.com/no-scheme",
            "https:",
            " https://example.com",
            "https://example.com/a b",
            "https://example.com/\nfile:///etc/passwd",
            "",
        ] {
            assert!(!external_target_allowed(bad), "{bad:?} must not reach the OS opener");
        }
    }

    #[test]
    fn quote_block_rect_covers_the_painted_card_only() {
        // A bubble at (100, 200) with the standard pad, a
        // sender line and a forwarded line above the quote:
        // the block starts under both and ends before its
        // trailing gap, so a click on the card lands inside
        // and a click in the gap below it does not.
        let rect = Rect::from_min_size(Pos2::new(100.0, 200.0), Vec2::new(300.0, 120.0));
        let block = quote_block_rect(rect, 8.0, 6.0, 20.0, 18.0, 284.0, 47.0);
        assert_eq!(block.min, Pos2::new(108.0, 244.0));
        assert_eq!(block.size(), Vec2::new(284.0, 41.0));
        assert!(block.contains(Pos2::new(200.0, 260.0)), "the card's middle is a jump click");
        assert!(!block.contains(Pos2::new(200.0, 243.0)), "the forwarded line above is not");
        assert!(!block.contains(Pos2::new(200.0, 288.0)), "the gap below the card is not");
        assert!(!block.contains(Pos2::new(104.0, 260.0)), "the bubble's pad is not");
    }

    #[test]
    fn quote_block_rect_without_a_head_stack_starts_at_the_pad() {
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(200.0, 80.0));
        let block = quote_block_rect(rect, 8.0, 6.0, 0.0, 0.0, 184.0, 47.0);
        assert_eq!(block.min, Pos2::new(8.0, 6.0));
        assert_eq!(block.height(), 41.0);
    }

    #[test]
    fn sticker_click_opens_the_pack_view_for_a_loaded_sticker() {
        // Real, Loading and Idle tiles are all the sticker
        // itself (loaded, or on its way): the tap opens the
        // pack view instead of falling through to nothing, the
        // dead click the audit seeded.
        for tile in [
            crate::media::PhotoTile::Real,
            crate::media::PhotoTile::Loading,
            crate::media::PhotoTile::Idle,
        ] {
            assert_eq!(
                sticker_click_action(tile, false, false, 7),
                Some(BubbleAction::OpenStickerPack(7)),
                "tile {tile:?} opens the pack view"
            );
        }
    }

    #[test]
    fn sticker_click_keeps_the_failed_tile_retry_exactly() {
        assert_eq!(
            sticker_click_action(crate::media::PhotoTile::Failed, false, false, 7),
            Some(BubbleAction::RetrySticker(7))
        );
        // The retry wins even on a view-once sticker: a failed
        // fetch is the tile's state, not its receipt.
        assert_eq!(
            sticker_click_action(crate::media::PhotoTile::Failed, true, true, 7),
            Some(BubbleAction::RetrySticker(7))
        );
    }

    #[test]
    fn sticker_click_opens_nothing_for_an_opened_view_once_receipt() {
        assert_eq!(sticker_click_action(crate::media::PhotoTile::Real, true, true, 7), None);
        // An unopened view-once sticker still opens the view:
        // only the spent receipt is inert.
        assert_eq!(
            sticker_click_action(crate::media::PhotoTile::Real, true, false, 7),
            Some(BubbleAction::OpenStickerPack(7))
        );
    }
}

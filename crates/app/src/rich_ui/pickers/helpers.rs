//! Media echo and sticker fetch helpers (split from pickers.rs).

use super::super::*;

/// The archive kind a live media echo is filed under: the
/// persisted form of the echo's bubble kind, so a restart
/// restores the same bubble the mirror showed.
pub(super) fn live_kind_for_media_echo(kind: &MessageKind) -> backend::LiveMessageKind {
    use backend::{LiveMessageKind, MediaKind};
    match kind {
        MessageKind::Image { caption, .. } => LiveMessageKind::Media {
            media: MediaKind::Photo,
            caption: caption.clone(),
            seconds: 0,
            size_bytes: 0,
        },
        MessageKind::Video { caption, secs, .. } => LiveMessageKind::Media {
            media: MediaKind::Video,
            caption: caption.clone(),
            seconds: *secs,
            size_bytes: 0,
        },
        MessageKind::Document { name, size_bytes, .. } => LiveMessageKind::Media {
            media: MediaKind::Document,
            caption: name.clone(),
            seconds: 0,
            size_bytes: *size_bytes,
        },
        MessageKind::Voice { secs, .. } => LiveMessageKind::Media {
            media: MediaKind::Voice,
            caption: String::new(),
            seconds: *secs,
            size_bytes: 0,
        },
        MessageKind::Audio { name, secs, size_bytes } => LiveMessageKind::Media {
            media: MediaKind::Audio,
            caption: name.clone(),
            seconds: *secs,
            size_bytes: *size_bytes,
        },
        MessageKind::Sticker => LiveMessageKind::Media {
            media: MediaKind::Sticker,
            caption: String::new(),
            seconds: 0,
            size_bytes: 0,
        },
        MessageKind::Location { name, latitude, longitude } => LiveMessageKind::Location {
            name: name.clone(),
            latitude: *latitude,
            longitude: *longitude,
        },
        MessageKind::Contact { name, phone } => {
            LiveMessageKind::Contact { name: name.clone(), phone: phone.clone() }
        }
        _ => LiveMessageKind::Other(String::new()),
    }
}

/// The most recents the picker's synced Recents section
/// shows: the section is a strip above the local packs, not
/// a second archive browser.
pub(super) const SYNCED_RECENTS_CAP: usize = 40;

/// How many by-reference sticker fetches may be in
/// flight at once across the synced sections. Opening
/// the tab used to queue one fetch per unresolved tile
/// in a single burst (46 within milliseconds in one
/// reported session, most of them dead references the
/// CDN rejected at once); the rows refill this budget
/// as fetches settle.
pub(super) const SYNCED_STICKER_FETCH_BUDGET: usize = 6;

/// Plans one draw's by-reference sticker fetches: the
/// hashes that still need their bytes, in row order,
/// limited to the in-flight budget that is still free.
/// Pure, so the burst shape is testable without a UI.
pub(super) fn synced_sticker_fetch_plan(
    hashes: &[String],
    scan: &[(String, backend::StickerRef, i64)],
    mut needs_fetch: impl FnMut(&str) -> bool,
    in_flight: usize,
) -> Vec<(String, backend::StickerRef)> {
    let mut budget = SYNCED_STICKER_FETCH_BUDGET.saturating_sub(in_flight);
    let mut plan = Vec::new();
    for hash in hashes {
        if budget == 0 {
            break;
        }
        if !needs_fetch(hash) {
            continue;
        }
        if let Some((_, reference, _)) = scan.iter().find(|(h, _, _)| h == hash) {
            plan.push((hash.clone(), reference.clone()));
            budget -= 1;
        }
    }
    plan
}

/// Converts a sticker image (the packs render PNG) into the WebP
/// form WhatsApp stickers use: square 512x512, transparent
/// background preserved, image fitted inside without distortion.
pub(crate) fn sticker_webp(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("not a readable image: {e}"))?;
    let fitted = img.resize(512, 512, image::imageops::FilterType::Lanczos3);
    let mut canvas = image::RgbaImage::new(512, 512);
    let x = (512u32.saturating_sub(fitted.width())) / 2;
    let y = (512u32.saturating_sub(fitted.height())) / 2;
    image::imageops::overlay(&mut canvas, &fitted.to_rgba8(), i64::from(x), i64::from(y));
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(canvas)
        .write_to(&mut out, image::ImageFormat::WebP)
        .map_err(|e| format!("WebP encode failed: {e}"))?;
    Ok(out.into_inner())
}

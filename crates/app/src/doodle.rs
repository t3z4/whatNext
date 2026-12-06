//! The chat wallpaper doodle: the original WhatsApp chat
//! tile, vendored unmodified from WhatsApp Web's static
//! assets (sourcing record in the program evidence,
//! doodle-asset/AUDIT.md). WhatsApp Web serves one tile
//! per scheme: the dark tile (540x981, white ink) and the
//! light tile (550x999, black ink). It displays them
//! attenuated to the WDS chat foreground wallpaper token
//! (`--WDS-systems-chat-foreground-wallpaper`: white at
//! 10% alpha on the dark scheme, #EAE0D3 on the light
//! scheme), far under the files' own ink strength (peak
//! alpha 230 and 247), so the textures are prepared the
//! same way here: each genuine file's alpha is the ink
//! mask, filled with the scheme's token ink and
//! peak-normalized so the strongest line lands on the
//! token's alpha. Every glyph shape and its anti-aliased
//! falloff is the shipped file's, unmodified; only the
//! ink follows WhatsApp's own theme tokens, the treatment
//! the vendored WhatsApp logo already gets in
//! `connect_shell`. Decoded and tinted once, then cached
//! for the life of the app (the brand texture's caching
//! pattern). Painted by the message stream under the
//! bubbles when the Appearance setting is on; tiling
//! itself lives in `ui_kit::doodle`.

use egui::{Painter, Rect, Vec2};

/// The dark scheme's tile, as served by WhatsApp Web
/// (`/img/bg-chat-tile-dark_a4be512e7195b6b733d9110b408f075d.png`).
const DOODLE_DARK_PNG: &[u8] = include_bytes!("../assets/doodle-dark.png");

/// The light scheme's tile, as served by WhatsApp Web
/// (`/img/bg-chat-tile_9e8a2898faedb7db9bf5638405cf81ae.png`).
const DOODLE_LIGHT_PNG: &[u8] = include_bytes!("../assets/doodle-light.png");

/// The WDS chat foreground wallpaper ink for the dark
/// scheme: white, displayed at 10% alpha.
const DARK_INK: [u8; 3] = [255, 255, 255];
const DARK_PEAK_ALPHA: f32 = 0.10;

/// The WDS chat foreground wallpaper ink for the light
/// scheme: #EAE0D3, displayed opaque.
const LIGHT_INK: [u8; 3] = [0xEA, 0xE0, 0xD3];
const LIGHT_PEAK_ALPHA: f32 = 1.0;

/// Builds one scheme's texture image: the genuine tile's
/// alpha as the ink mask, filled with `ink`, with the
/// alpha peak-normalized so the file's strongest line
/// lands on `peak_alpha`. A decode failure yields no
/// texture rather than an imitation.
fn tinted_tile(png: &[u8], ink: [u8; 3], peak_alpha: f32) -> Option<egui::ColorImage> {
    let rgba = image::load_from_memory(png).ok()?.to_rgba8();
    let peak = rgba.pixels().map(|p| p[3]).max().unwrap_or(0) as f32 / 255.0;
    if peak <= 0.0 {
        return None;
    }
    let scale = peak_alpha / peak;
    let mut out = Vec::with_capacity(rgba.as_raw().len());
    for p in rgba.pixels() {
        let a = (p[3] as f32 * scale).round().clamp(0.0, 255.0) as u8;
        out.extend_from_slice(&[ink[0], ink[1], ink[2], a]);
    }
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, &out))
}

/// One scheme's prepared texture: its handle and its
/// natural size in points (the size it tiles at).
struct Tile {
    handle: egui::TextureHandle,
    size: Vec2,
}

fn tile(ctx: &egui::Context, dark: bool) -> Option<(egui::TextureId, Vec2)> {
    thread_local! {
        static CACHE: std::cell::RefCell<Option<(Option<Tile>, Option<Tile>)>> =
            const { std::cell::RefCell::new(None) };
    }
    CACHE.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            let build = |png, ink, peak_alpha, name| {
                tinted_tile(png, ink, peak_alpha).map(|image| {
                    let size = Vec2::new(image.size[0] as f32, image.size[1] as f32);
                    Tile {
                        handle: ctx.load_texture(name, image, egui::TextureOptions::LINEAR),
                        size,
                    }
                })
            };
            *slot = Some((
                build(DOODLE_DARK_PNG, DARK_INK, DARK_PEAK_ALPHA, "chat-doodle-dark"),
                build(DOODLE_LIGHT_PNG, LIGHT_INK, LIGHT_PEAK_ALPHA, "chat-doodle-light"),
            ));
        }
        let (dark_tile, light_tile) = slot.as_ref().unwrap();
        let tile = if dark { dark_tile } else { light_tile };
        tile.as_ref().map(|t| (t.handle.id(), t.size))
    })
}

/// Paints the original WhatsApp doodle over `rect` at its
/// natural size, in the scheme's ink: the dark tile when
/// `dark` is the resolved scheme, the light tile otherwise.
pub(crate) fn paint(painter: &Painter, rect: Rect, dark: bool) {
    if let Some((texture, size)) = tile(painter.ctx(), dark) {
        ui_kit::doodle::paint(painter, rect, texture, size);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dark_tile_tints_to_white_at_the_wds_peak() {
        let image = tinted_tile(DOODLE_DARK_PNG, DARK_INK, DARK_PEAK_ALPHA).unwrap();
        assert_eq!(image.size, [540, 981]);
        let peak = image.pixels.iter().map(|p| p.a()).max().unwrap();
        // 10% of 255, peak-normalized from the file's own peak.
        assert!((peak as i32 - 26).abs() <= 1, "peak alpha {peak}");
        // Color32 stores premultiplied ink: white ink reads
        // back as r == g == b == a on every pixel.
        assert!(image
            .pixels
            .iter()
            .all(|p| p.r() == p.a() && p.g() == p.a() && p.b() == p.a()));
    }

    #[test]
    fn the_light_tile_tints_to_the_wds_beige_at_full_peak() {
        let image = tinted_tile(DOODLE_LIGHT_PNG, LIGHT_INK, LIGHT_PEAK_ALPHA).unwrap();
        assert_eq!(image.size, [550, 999]);
        let peak = image.pixels.iter().map(|p| p.a()).max().unwrap();
        assert_eq!(peak, 255);
        // Premultiplied #EAE0D3: each channel reads back as
        // the ink channel scaled by the pixel's own alpha.
        assert!(image.pixels.iter().all(|p| {
            let a = p.a() as i32;
            (p.r() as i32 - (0xEA * a + 127) / 255).abs() <= 1
                && (p.g() as i32 - (0xE0 * a + 127) / 255).abs() <= 1
                && (p.b() as i32 - (0xD3 * a + 127) / 255).abs() <= 1
        }));
    }
}

//! The chat doodle background painter: tiles a prepared
//! doodle texture over the chat area at the texture's
//! natural size, anchored at the area's top-left, the way
//! WhatsApp Web tiles its chat wallpaper pattern. The
//! artwork itself is the original WhatsApp tile, vendored
//! in this crate's `assets/` so both shells paint the
//! same files; each shell prepares its own texture from
//! the bytes below. Painted by the message stream under
//! the bubbles when the Appearance setting is on.

use egui::{Color32, Painter, Pos2, Rect, TextureId, Vec2};

/// The dark scheme's tile (540x981, white ink), as
/// served by WhatsApp Web
/// (`/img/bg-chat-tile-dark_a4be512e7195b6b733d9110b408f075d.png`).
pub const DOODLE_DARK_PNG: &[u8] = include_bytes!("../assets/doodle-dark.png");

/// The light scheme's tile (550x999, black ink), as
/// served by WhatsApp Web
/// (`/img/bg-chat-tile_9e8a2898faedb7db9bf5638405cf81ae.png`).
pub const DOODLE_LIGHT_PNG: &[u8] = include_bytes!("../assets/doodle-light.png");

/// The origins of the natural-size tiles covering `rect`,
/// anchored at the rect's top-left and stepping by the
/// tile size until the rect's bottom-right is covered. A
/// degenerate tile size covers nothing.
pub fn tile_origins(rect: Rect, tile: Vec2) -> Vec<Pos2> {
    if tile.x <= 0.0 || tile.y <= 0.0 || !tile.is_finite() || !rect.is_positive() {
        return Vec::new();
    }
    // A tile far smaller than the rect (a texture whose size
    // was read before it loaded) would otherwise allocate an
    // origin per pixel and stall the frame painting them;
    // past a generous tile count the background covers
    // nothing rather than hanging the stream.
    let columns = (rect.width() / tile.x).ceil();
    let rows = (rect.height() / tile.y).ceil();
    if !columns.is_finite() || !rows.is_finite() || columns * rows > 10_000.0 {
        return Vec::new();
    }
    let mut origins = Vec::new();
    let mut y = rect.top();
    while y < rect.bottom() {
        let mut x = rect.left();
        while x < rect.right() {
            origins.push(Pos2::new(x, y));
            x += tile.x;
        }
        y += tile.y;
    }
    origins
}

/// Paints `texture` tiled over `rect` at its natural size
/// (`tile` is the texture's size in points), clipped to
/// the rect.
pub fn paint(painter: &Painter, rect: Rect, texture: TextureId, tile: Vec2) {
    let painter = painter.with_clip_rect(rect);
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    for origin in tile_origins(rect, tile) {
        painter.image(texture, Rect::from_min_size(origin, tile), uv, Color32::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> Rect {
        Rect::from_min_max(Pos2::new(10.0, 20.0), Pos2::new(1010.0, 620.0))
    }

    #[test]
    fn origins_anchor_at_the_rects_top_left() {
        let origins = tile_origins(rect(), Vec2::new(540.0, 981.0));
        assert_eq!(origins.first(), Some(&Pos2::new(10.0, 20.0)));
    }

    #[test]
    fn origins_cover_the_whole_rect() {
        let tile = Vec2::new(200.0, 150.0);
        let origins = tile_origins(rect(), tile);
        // 1000 wide / 200 = 5 columns, 600 high / 150 = 4 rows.
        assert_eq!(origins.len(), 20);
        let last = *origins.last().unwrap();
        assert!(last.x + tile.x >= rect().right());
        assert!(last.y + tile.y >= rect().bottom());
    }

    #[test]
    fn a_tile_larger_than_the_rect_paints_once() {
        let origins = tile_origins(rect(), Vec2::new(2000.0, 2000.0));
        assert_eq!(origins, vec![Pos2::new(10.0, 20.0)]);
    }

    #[test]
    fn a_degenerate_tile_covers_nothing() {
        assert!(tile_origins(rect(), Vec2::ZERO).is_empty());
        assert!(tile_origins(rect(), Vec2::new(-5.0, 100.0)).is_empty());
    }

    #[test]
    fn a_non_finite_or_pixel_sized_tile_covers_nothing() {
        assert!(tile_origins(rect(), Vec2::new(f32::NAN, 100.0)).is_empty());
        assert!(tile_origins(rect(), Vec2::new(100.0, f32::INFINITY)).is_empty());
        // One origin per pixel of a 1000x600 rect is a hang,
        // not a background.
        assert!(tile_origins(rect(), Vec2::new(1.0, 1.0)).is_empty());
        // A small but sane tile still tiles.
        assert_eq!(tile_origins(rect(), Vec2::new(100.0, 100.0)).len(), 60);
        // An inverted or empty rect covers nothing either.
        let inverted = Rect::from_min_max(Pos2::new(100.0, 100.0), Pos2::new(0.0, 0.0));
        assert!(tile_origins(inverted, Vec2::new(50.0, 50.0)).is_empty());
    }
}

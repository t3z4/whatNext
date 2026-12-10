//! Headless parity screenshots on a worker box with no GPU.
//!
//! Why this module exists, from the pinned sources (gpui-ce
//! 0.2.2, gpui_ce_platform 0.1.0, gpui_ce_linux 0.1.0,
//! gpui_ce_wgpu 0.1.0, read in the registry sources on the
//! gate box, 10 Dec 2026):
//!
//! * `gpui::HeadlessAppContext` (behind the non-default
//!   `test-support` feature) opens hidden windows on a
//!   deterministic test platform and captures pixels through
//!   `capture_screenshot`, but only when the caller supplies
//!   a renderer factory that returns a
//!   `gpui::PlatformHeadlessRenderer`. Its own doc example
//!   wires `gpui_platform::current_headless_renderer()` as
//!   that factory and `gpui_wgpu::CosmicTextSystem` as the
//!   text system.
//! * In gpui_ce_platform 0.1.0, `current_headless_renderer`
//!   returns a Metal renderer on macOS and `None` on every
//!   other platform. There is no Linux headless renderer in
//!   the pinned stack: gpui_ce_wgpu 0.1.0 exports only the
//!   surface-bound `WgpuRenderer` (no offscreen target, no
//!   readback), and the Linux headless platform window's
//!   `draw` is a no-op. That is also why the release binary
//!   under Xvfb painted black on the worker box: nothing in
//!   the pinned Linux stack paints without a real surface,
//!   and the box has no GPU device.
//! * The seam is public, though: `PlatformHeadlessRenderer`
//!   is three methods over the public `Scene` primitive
//!   lists, and `PlatformAtlas` hands the renderer the exact
//!   glyph, SVG and image tile bytes the paint pass produced.
//!
//! So this module implements that seam on the CPU:
//! [`CpuHeadlessRenderer`] rasterizes the same scene the GPU
//! renderer would consume (shadows, quads, paths, underlines,
//! monochrome, subpixel and polychrome sprites, in
//! `Scene::batches` draw order, clipped by each primitive's
//! content mask) into an `RgbaImage`, and [`CpuAtlas`] keeps
//! the tile bytes in memory. Text is shaped and rasterized by
//! the real `CosmicTextSystem`, the same text system the
//! Linux platform uses, so glyph pixels are real; layout,
//! colors and geometry come from the real element tree. What
//! is approximated, and named here so nobody overclaims:
//! shadow blur is an SDF falloff instead of the GPU blur,
//! gradient and pattern backgrounds are skipped and counted
//! (the surfaces paint flat WDS tokens, so the count is
//! expected to stay zero), backdrop filters and paint
//! surfaces are counted and skipped, dashed borders paint
//! solid, wavy underlines paint straight, and sprite
//! transforms other than identity are inverse-mapped without
//! filtering. A screenshot from this renderer proves layout,
//! token colors, text and icon placement; it does not prove
//! GPU compositing, which still needs a real GPU window.
//!
//! The capture driver (feature `headless-shots`, Linux) opens
//! the core surfaces in a `HeadlessAppContext` at fixed sizes
//! in light and dark and writes PNG files plus a structured
//! report. Run it through the ignored test:
//!
//! ```sh
//! WHATNEXT_SHOTS_DIR=evidence/gpui cargo test -p gpui-app \
//!   --features headless-shots capture_core_surface_shots \
//!   -- --ignored --nocapture
//! ```

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use gpui::{
    AtlasKey, AtlasTextureId, AtlasTile, Background, Bounds, ContentMask, Corners, DevicePixels,
    Hsla, PlatformAtlas, PlatformHeadlessRenderer, PrimitiveBatch, Quad, Scene, SceneHsla, Size,
    TileId,
};
use image::RgbaImage;

// ---------------------------------------------------------------------------
// Scene statistics
// ---------------------------------------------------------------------------

/// Primitive counts from the last rasterized scene, plus the
/// honest skip counters. A parity report prints these next to
/// every PNG so a blank or degraded capture cannot pass as a
/// screenshot: zero quads or zero glyphs on a text surface is
/// a failed capture, and a nonzero skip count names exactly
/// what the CPU renderer did not paint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SceneStats {
    pub shadows: usize,
    pub quads: usize,
    pub paths: usize,
    pub underlines: usize,
    pub monochrome_sprites: usize,
    pub subpixel_sprites: usize,
    pub polychrome_sprites: usize,
    /// Paint surfaces (video frames), counted, not painted.
    pub surfaces: usize,
    /// Backdrop filters, counted, not painted.
    pub backdrop_filters: usize,
    /// Gradient or pattern backgrounds skipped because only
    /// solid fills rasterize here.
    pub skipped_backgrounds: usize,
    /// Sprites whose atlas tile was missing at paint time.
    pub missing_tiles: usize,
}

impl SceneStats {
    /// Total primitives the scene carried.
    #[must_use]
    pub const fn total(self) -> usize {
        self.shadows
            + self.quads
            + self.paths
            + self.underlines
            + self.monochrome_sprites
            + self.subpixel_sprites
            + self.polychrome_sprites
            + self.surfaces
            + self.backdrop_filters
    }

    /// One-line structured form for reports and logs:
    /// `quads=812 glyphs=1930 paths=4 skipped=0`.
    #[must_use]
    pub fn summary(self) -> String {
        format!(
            "shadows={} quads={} paths={} underlines={} glyphs={} subpixel={} images={} \
             surfaces={} backdrop={} skipped_bg={} missing_tiles={}",
            self.shadows,
            self.quads,
            self.paths,
            self.underlines,
            self.monochrome_sprites,
            self.subpixel_sprites,
            self.polychrome_sprites,
            self.surfaces,
            self.backdrop_filters,
            self.skipped_backgrounds,
            self.missing_tiles,
        )
    }
}

// ---------------------------------------------------------------------------
// CPU atlas
// ---------------------------------------------------------------------------

struct TileData {
    tile: AtlasTile,
    width: u32,
    height: u32,
    /// Tile bytes exactly as the paint pass built them:
    /// one alpha byte per pixel for monochrome tiles, four
    /// BGRA bytes per pixel for subpixel and polychrome
    /// tiles (the upload format gpui_ce_wgpu documents in
    /// its atlas: R8 for monochrome, the color format with
    /// BGRA source bytes otherwise).
    bytes: Vec<u8>,
}

#[derive(Default)]
struct AtlasState {
    by_key: HashMap<AtlasKey, u32>,
    tiles: HashMap<u32, TileData>,
    next_id: u32,
}

/// In-memory sprite atlas: the tile bytes stay on the CPU so
/// the renderer can sample them during rasterization. Tiles
/// are deduplicated by key exactly like the GPU atlas, so a
/// glyph rasterizes once per capture.
#[derive(Default)]
pub struct CpuAtlas {
    state: Mutex<AtlasState>,
}

impl CpuAtlas {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn tile(&self, tile_id: TileId) -> Option<(u32, u32, Vec<u8>)> {
        let state = self.state.lock().ok()?;
        let data = state.tiles.get(&tile_id.0)?;
        Some((data.width, data.height, data.bytes.clone()))
    }
}

impl PlatformAtlas for CpuAtlas {
    fn get_or_insert_with<'a>(
        &self,
        key: &AtlasKey,
        build: &mut dyn FnMut() -> gpui::Result<Option<(Size<DevicePixels>, Cow<'a, [u8]>)>>,
    ) -> gpui::Result<Option<AtlasTile>> {
        let mut state = self.state.lock().expect("cpu atlas lock");
        if let Some(id) = state.by_key.get(key) {
            return Ok(state.tiles.get(id).map(|data| data.tile));
        }
        let Some((size, bytes)) = build()? else {
            return Ok(None);
        };
        state.next_id += 1;
        let id = state.next_id;
        let tile = AtlasTile {
            texture_id: AtlasTextureId { index: 0, kind: key.texture_kind() },
            tile_id: TileId(id),
            padding: 0,
            bounds: Bounds {
                origin: gpui::Point { x: DevicePixels(0), y: DevicePixels(0) },
                size,
            },
        };
        state.by_key.insert(key.clone(), id);
        state.tiles.insert(
            id,
            TileData {
                tile,
                width: size.width.0.max(0) as u32,
                height: size.height.0.max(0) as u32,
                bytes: bytes.into_owned(),
            },
        );
        Ok(Some(tile))
    }

    fn remove(&self, key: &AtlasKey) {
        let mut state = self.state.lock().expect("cpu atlas lock");
        if let Some(id) = state.by_key.remove(key) {
            state.tiles.remove(&id);
        }
    }

    #[cfg(feature = "headless-shots")]
    fn contains(&self, key: &AtlasKey) -> bool {
        self.state.lock().is_ok_and(|state| state.by_key.contains_key(key))
    }
}

// ---------------------------------------------------------------------------
// CPU renderer
// ---------------------------------------------------------------------------

/// A `PlatformHeadlessRenderer` that rasterizes on the CPU.
/// One renderer serves one headless window; the factory in
/// the capture driver builds a fresh one per shot and keeps
/// the shared [`SceneStats`] handle for the report.
pub struct CpuHeadlessRenderer {
    atlas: Arc<CpuAtlas>,
    stats: Arc<Mutex<SceneStats>>,
}

impl Default for CpuHeadlessRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl CpuHeadlessRenderer {
    #[must_use]
    pub fn new() -> Self {
        Self { atlas: Arc::new(CpuAtlas::new()), stats: Arc::new(Mutex::new(SceneStats::default())) }
    }

    /// Shared handle to the last scene's statistics, for the
    /// caller that built this renderer through a factory.
    #[must_use]
    pub fn stats_handle(&self) -> Arc<Mutex<SceneStats>> {
        Arc::clone(&self.stats)
    }

    fn rasterize(&self, scene: &Scene, size: Size<DevicePixels>) -> RgbaImage {
        let width = size.width.0.max(0) as u32;
        let height = size.height.0.max(0) as u32;
        let mut canvas = Canvas::new(width, height);
        let mut stats = SceneStats {
            shadows: scene.shadows.len(),
            quads: scene.quads.len(),
            paths: scene.paths.len(),
            underlines: scene.underlines.len(),
            monochrome_sprites: scene.monochrome_sprites.len(),
            subpixel_sprites: scene.subpixel_sprites.len(),
            polychrome_sprites: scene.polychrome_sprites.len(),
            surfaces: scene.surfaces.len(),
            backdrop_filters: scene.backdrop_filters.len(),
            skipped_backgrounds: 0,
            missing_tiles: 0,
        };
        for batch in scene.batches() {
            match batch {
                PrimitiveBatch::Shadows(range) => {
                    for shadow in &scene.shadows[range] {
                        canvas.shadow(shadow);
                    }
                }
                PrimitiveBatch::Quads(range) => {
                    for quad in &scene.quads[range] {
                        canvas.quad(quad, &mut stats);
                    }
                }
                PrimitiveBatch::Paths(range) => {
                    for path in &scene.paths[range] {
                        canvas.path(path, &mut stats);
                    }
                }
                PrimitiveBatch::Underlines(range) => {
                    for underline in &scene.underlines[range] {
                        canvas.underline(underline);
                    }
                }
                PrimitiveBatch::MonochromeSprites { range, .. } => {
                    for sprite in &scene.monochrome_sprites[range] {
                        canvas.monochrome_sprite(sprite, &self.atlas, &mut stats);
                    }
                }
                PrimitiveBatch::SubpixelSprites { range, .. } => {
                    for sprite in &scene.subpixel_sprites[range] {
                        canvas.subpixel_sprite(sprite, &self.atlas, &mut stats);
                    }
                }
                PrimitiveBatch::PolychromeSprites { range, .. } => {
                    for sprite in &scene.polychrome_sprites[range] {
                        canvas.polychrome_sprite(sprite, &self.atlas, &mut stats);
                    }
                }
                PrimitiveBatch::Surfaces(_) | PrimitiveBatch::BackdropFilters(_) => {}
                PrimitiveBatch::FilterBoundary(_) => {}
            }
        }
        if let Ok(mut slot) = self.stats.lock() {
            *slot = stats;
        }
        canvas.into_image()
    }
}

impl PlatformHeadlessRenderer for CpuHeadlessRenderer {
    fn render_scene_to_image(
        &mut self,
        scene: &Scene,
        size: Size<DevicePixels>,
    ) -> gpui::Result<RgbaImage> {
        Ok(self.rasterize(scene, size))
    }

    fn render_scene(&mut self, scene: &Scene, size: Size<DevicePixels>) -> gpui::Result<()> {
        // The paint pass calls this for every frame; the
        // capture call rasterizes again from the same scene,
        // so counting here keeps the stats honest without
        // paying for pixels nobody reads.
        let _ = size;
        if let Ok(mut slot) = self.stats.lock() {
            *slot = SceneStats {
                shadows: scene.shadows.len(),
                quads: scene.quads.len(),
                paths: scene.paths.len(),
                underlines: scene.underlines.len(),
                monochrome_sprites: scene.monochrome_sprites.len(),
                subpixel_sprites: scene.subpixel_sprites.len(),
                polychrome_sprites: scene.polychrome_sprites.len(),
                surfaces: scene.surfaces.len(),
                backdrop_filters: scene.backdrop_filters.len(),
                skipped_backgrounds: slot.skipped_backgrounds,
                missing_tiles: slot.missing_tiles,
            };
        }
        Ok(())
    }

    fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        Arc::clone(&self.atlas) as Arc<dyn PlatformAtlas>
    }
}

// ---------------------------------------------------------------------------
// Rasterizer
// ---------------------------------------------------------------------------

/// Premultiplied RGBA canvas, components in 0.0..=1.0.
struct Canvas {
    width: u32,
    height: u32,
    pixels: Vec<[f32; 4]>,
}

type Rgba = [f32; 4];

fn hsla_rgba(color: Hsla) -> Rgba {
    let rgba = gpui::hsla_to_rgba(color);
    [rgba.red, rgba.green, rgba.blue, rgba.alpha]
}

fn scene_rgba(color: SceneHsla) -> Rgba {
    let hsla: Hsla = color.into();
    hsla_rgba(hsla)
}

fn background_rgba(background: Background, stats: &mut SceneStats) -> Option<Rgba> {
    match background.as_solid() {
        Some(color) => Some(hsla_rgba(color)),
        None => {
            stats.skipped_backgrounds += 1;
            None
        }
    }
}

/// Signed distance to a rounded rectangle with per-corner
/// radii, negative inside. Bounds are x, y, width, height in
/// device pixels.
fn rounded_rect_sdf(x: f32, y: f32, bounds: [f32; 4], radii: [f32; 4]) -> f32 {
    let [bx, by, bw, bh] = bounds;
    let cx = bx + bw / 2.0;
    let cy = by + bh / 2.0;
    let radius = if x < cx && y < cy {
        radii[0]
    } else if x >= cx && y < cy {
        radii[1]
    } else if x >= cx && y >= cy {
        radii[2]
    } else {
        radii[3]
    }
    .min(bw / 2.0)
    .min(bh / 2.0)
    .max(0.0);
    let qx = (x - cx).abs() - (bw / 2.0 - radius);
    let qy = (y - cy).abs() - (bh / 2.0 - radius);
    let outside = qx.max(0.0).hypot(qy.max(0.0));
    let inside = qx.max(qy).min(0.0);
    outside + inside - radius
}

fn bounds_array<T: Copy>(bounds: Bounds<T>, read: impl Fn(T) -> f32) -> [f32; 4] {
    [
        read(bounds.origin.x),
        read(bounds.origin.y),
        read(bounds.size.width),
        read(bounds.size.height),
    ]
}

fn radii_array(corners: Corners<gpui::ScaledPixels>) -> [f32; 4] {
    [
        corners.top_left.0,
        corners.top_right.0,
        corners.bottom_right.0,
        corners.bottom_left.0,
    ]
}

impl Canvas {
    fn new(width: u32, height: u32) -> Self {
        Self { width, height, pixels: vec![[0.0; 4]; (width * height) as usize] }
    }

    fn into_image(self) -> RgbaImage {
        let mut bytes = Vec::with_capacity(self.pixels.len() * 4);
        for [r, g, b, a] in self.pixels {
            let unpremultiply = |channel: f32| {
                if a > 0.0 { (channel / a).clamp(0.0, 1.0) } else { 0.0 }
            };
            bytes.push((unpremultiply(r) * 255.0).round() as u8);
            bytes.push((unpremultiply(g) * 255.0).round() as u8);
            bytes.push((unpremultiply(b) * 255.0).round() as u8);
            bytes.push((a.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
        RgbaImage::from_raw(self.width, self.height, bytes)
            .expect("canvas byte count matches its dimensions")
    }

    /// Source-over blend of a straight-alpha color at the
    /// given coverage over the premultiplied destination.
    fn blend(&mut self, x: u32, y: u32, color: Rgba, coverage: f32) {
        let alpha = (color[3] * coverage).clamp(0.0, 1.0);
        if alpha <= 0.0 || x >= self.width || y >= self.height {
            return;
        }
        let index = (y * self.width + x) as usize;
        let dst = &mut self.pixels[index];
        let keep = 1.0 - alpha;
        dst[0] = color[0] * alpha + dst[0] * keep;
        dst[1] = color[1] * alpha + dst[1] * keep;
        dst[2] = color[2] * alpha + dst[2] * keep;
        dst[3] = alpha + dst[3] * keep;
    }

    /// Pixel range a primitive can touch: its bounds grown
    /// by `pad`, clipped to the content mask and the canvas.
    fn span(
        &self,
        bounds: [f32; 4],
        mask: ContentMask<gpui::ScaledPixels>,
        pad: f32,
    ) -> Option<(u32, u32, u32, u32)> {
        let mask = bounds_array(mask.bounds, |value| value.0);
        let x0 = (bounds[0] - pad).max(mask[0]).max(0.0).floor();
        let y0 = (bounds[1] - pad).max(mask[1]).max(0.0).floor();
        let x1 = (bounds[0] + bounds[2] + pad).min(mask[0] + mask[2]).min(self.width as f32).ceil();
        let y1 =
            (bounds[1] + bounds[3] + pad).min(mask[1] + mask[3]).min(self.height as f32).ceil();
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        Some((x0 as u32, y0 as u32, x1 as u32, y1 as u32))
    }

    fn quad(&mut self, quad: &Quad, stats: &mut SceneStats) {
        let bounds = bounds_array(quad.bounds, |value| value.0);
        let radii = radii_array(quad.corner_radii);
        let Some((x0, y0, x1, y1)) = self.span(bounds, quad.content_mask, 1.0) else {
            return;
        };
        let background = background_rgba(quad.background, stats);
        let border = scene_rgba(quad.border_color);
        let widths = [
            quad.border_widths.top.0,
            quad.border_widths.right.0,
            quad.border_widths.bottom.0,
            quad.border_widths.left.0,
        ];
        let has_border = widths.iter().any(|width| *width > 0.0) && border[3] > 0.0;
        let inner = [
            bounds[0] + widths[3],
            bounds[1] + widths[0],
            (bounds[2] - widths[3] - widths[1]).max(0.0),
            (bounds[3] - widths[0] - widths[2]).max(0.0),
        ];
        let inner_radii = [
            (radii[0] - widths[3].max(widths[0])).max(0.0),
            (radii[1] - widths[1].max(widths[0])).max(0.0),
            (radii[2] - widths[1].max(widths[2])).max(0.0),
            (radii[3] - widths[3].max(widths[2])).max(0.0),
        ];
        for y in y0..y1 {
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let coverage = (0.5 - rounded_rect_sdf(px, py, bounds, radii)).clamp(0.0, 1.0);
                if coverage <= 0.0 {
                    continue;
                }
                if has_border {
                    let inner_coverage =
                        (0.5 - rounded_rect_sdf(px, py, inner, inner_radii)).clamp(0.0, 1.0);
                    if let Some(color) = background {
                        self.blend(x, y, color, inner_coverage);
                    }
                    self.blend(x, y, border, coverage * (1.0 - inner_coverage));
                } else if let Some(color) = background {
                    self.blend(x, y, color, coverage);
                }
            }
        }
    }

    fn shadow(&mut self, shadow: &gpui::Shadow) {
        let bounds = bounds_array(shadow.bounds, |value| value.0);
        let element = bounds_array(shadow.element_bounds, |value| value.0);
        let radii = radii_array(shadow.element_corner_radii);
        let blur = shadow.blur_radius.0.max(0.0);
        let Some((x0, y0, x1, y1)) = self.span(bounds, shadow.content_mask, 0.0) else {
            return;
        };
        let color = scene_rgba(shadow.color);
        if color[3] <= 0.0 {
            return;
        }
        for y in y0..y1 {
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let sdf = rounded_rect_sdf(px, py, element, radii);
                // SDF falloff standing in for the GPU blur:
                // full strength a blur radius inside the edge,
                // none a blur radius outside it. Drop shadows
                // keep only the outside part; the element
                // paints over the inside anyway, but clipping
                // here keeps translucent elements honest.
                let falloff = (0.5 - sdf / (2.0 * blur + 1.0)).clamp(0.0, 1.0);
                let coverage = if shadow.inset == 0 {
                    falloff * (sdf > 0.0) as u8 as f32
                } else {
                    falloff * (sdf < 0.0) as u8 as f32
                };
                self.blend(x, y, color, coverage);
            }
        }
    }

    fn path(&mut self, path: &gpui::Path<gpui::ScaledPixels>, stats: &mut SceneStats) {
        let Some(color) = background_rgba(path.color, stats) else {
            return;
        };
        if color[3] <= 0.0 {
            return;
        }
        for triangle in path.vertices.chunks_exact(3) {
            let points = [
                [triangle[0].xy_position.x.0, triangle[0].xy_position.y.0],
                [triangle[1].xy_position.x.0, triangle[1].xy_position.y.0],
                [triangle[2].xy_position.x.0, triangle[2].xy_position.y.0],
            ];
            let bounds = [
                points.iter().map(|point| point[0]).fold(f32::INFINITY, f32::min),
                points.iter().map(|point| point[1]).fold(f32::INFINITY, f32::min),
                0.0,
                0.0,
            ];
            let max_x = points.iter().map(|point| point[0]).fold(f32::NEG_INFINITY, f32::max);
            let max_y = points.iter().map(|point| point[1]).fold(f32::NEG_INFINITY, f32::max);
            let bounds = [bounds[0], bounds[1], max_x - bounds[0], max_y - bounds[1]];
            let Some((x0, y0, x1, y1)) = self.span(bounds, path.content_mask, 1.0) else {
                continue;
            };
            let area = edge(points[0], points[1], points[2]);
            if area.abs() < f32::EPSILON {
                continue;
            }
            let curve = triangle.iter().any(|vertex| vertex.st_position.y != 1.0);
            for y in y0..y1 {
                for x in x0..x1 {
                    let point = [x as f32 + 0.5, y as f32 + 0.5];
                    let weights = [
                        edge(points[1], points[2], point) / area,
                        edge(points[2], points[0], point) / area,
                        edge(points[0], points[1], point) / area,
                    ];
                    if weights.iter().any(|weight| *weight < -0.05) {
                        continue;
                    }
                    // Antialiasing from the closest edge
                    // distance, the CPU analogue of the GPU
                    // derivative-based coverage.
                    let distance = (0..3)
                        .map(|index| {
                            let a = points[index];
                            let b = points[(index + 1) % 3];
                            let length = (b[0] - a[0]).hypot(b[1] - a[1]).max(f32::EPSILON);
                            edge(a, b, point).abs() / length
                                * if weights[(index + 2) % 3] >= 0.0 { 1.0 } else { -1.0 }
                        })
                        .fold(f32::INFINITY, f32::min);
                    let mut coverage = (0.5 + distance).clamp(0.0, 1.0);
                    if curve {
                        // Quadratic curve triangles carry the
                        // implicit curve in st space: inside
                        // where st.y exceeds st.x squared.
                        let st = [
                            weights[0] * triangle[0].st_position.x
                                + weights[1] * triangle[1].st_position.x
                                + weights[2] * triangle[2].st_position.x,
                            weights[0] * triangle[0].st_position.y
                                + weights[1] * triangle[1].st_position.y
                                + weights[2] * triangle[2].st_position.y,
                        ];
                        coverage *= ((st[1] - st[0] * st[0]) * 8.0 + 0.5).clamp(0.0, 1.0);
                    }
                    self.blend(x, y, color, coverage);
                }
            }
        }
    }

    fn underline(&mut self, underline: &gpui::Underline) {
        let bounds = bounds_array(underline.bounds, |value| value.0);
        let Some((x0, y0, x1, y1)) = self.span(bounds, underline.content_mask, 0.0) else {
            return;
        };
        let color = scene_rgba(underline.color);
        for y in y0..y1 {
            for x in x0..x1 {
                self.blend(x, y, color, 1.0);
            }
        }
    }

    fn monochrome_sprite(
        &mut self,
        sprite: &gpui::MonochromeSprite,
        atlas: &CpuAtlas,
        stats: &mut SceneStats,
    ) {
        let bounds = bounds_array(sprite.bounds, |value| value.0);
        let Some((x0, y0, x1, y1)) = self.span(bounds, sprite.content_mask, 0.0) else {
            return;
        };
        let color = scene_rgba(sprite.color);
        // The tile lookup clones its bytes once per sprite;
        // glyph tiles are a few hundred bytes, so this stays
        // cheap next to the per-pixel work.
        let Some((tile_width, tile_height, bytes)) = atlas.tile(sprite.tile.tile_id) else {
            stats.missing_tiles += 1;
            return;
        };
        for y in y0..y1 {
            for x in x0..x1 {
                let Some(alpha) =
                    texel(&bytes, tile_width, tile_height, bounds, x, y).map(|index| bytes[index])
                else {
                    continue;
                };
                self.blend(x, y, color, f32::from(alpha) / 255.0);
            }
        }
    }

    fn subpixel_sprite(
        &mut self,
        sprite: &gpui::SubpixelSprite,
        atlas: &CpuAtlas,
        stats: &mut SceneStats,
    ) {
        let bounds = bounds_array(sprite.bounds, |value| value.0);
        let Some((x0, y0, x1, y1)) = self.span(bounds, sprite.content_mask, 0.0) else {
            return;
        };
        let color = scene_rgba(sprite.color);
        let Some((tile_width, tile_height, bytes)) = atlas.tile(sprite.tile.tile_id) else {
            stats.missing_tiles += 1;
            return;
        };
        for y in y0..y1 {
            for x in x0..x1 {
                let Some(index) = texel(&bytes, tile_width, tile_height, bounds, x, y) else {
                    continue;
                };
                let Some(bgra) = bytes.get(index * 4..index * 4 + 4) else {
                    continue;
                };
                // Per-channel coverage from the BGRA tile,
                // blended straight because premultiplied
                // storage cannot carry three alphas.
                let coverage = [
                    f32::from(bgra[2]) / 255.0,
                    f32::from(bgra[1]) / 255.0,
                    f32::from(bgra[0]) / 255.0,
                ];
                if x >= self.width || y >= self.height {
                    continue;
                }
                let pixel = &mut self.pixels[(y * self.width + x) as usize];
                for channel in 0..3 {
                    let alpha = (color[3] * coverage[channel]).clamp(0.0, 1.0);
                    pixel[channel] =
                        color[channel] * alpha + pixel[channel] * (1.0 - alpha);
                }
                let alpha = (color[3] * coverage.iter().copied().fold(0.0, f32::max))
                    .clamp(0.0, 1.0);
                pixel[3] = alpha + pixel[3] * (1.0 - alpha);
            }
        }
    }

    fn polychrome_sprite(
        &mut self,
        sprite: &gpui::PolychromeSprite,
        atlas: &CpuAtlas,
        stats: &mut SceneStats,
    ) {
        let bounds = bounds_array(sprite.bounds, |value| value.0);
        let radii = radii_array(sprite.corner_radii);
        let Some((x0, y0, x1, y1)) = self.span(bounds, sprite.content_mask, 0.0) else {
            return;
        };
        let Some((tile_width, tile_height, bytes)) = atlas.tile(sprite.tile.tile_id) else {
            stats.missing_tiles += 1;
            return;
        };
        for y in y0..y1 {
            for x in x0..x1 {
                let coverage =
                    (0.5 - rounded_rect_sdf(x as f32 + 0.5, y as f32 + 0.5, bounds, radii))
                        .clamp(0.0, 1.0);
                if coverage <= 0.0 {
                    continue;
                }
                let Some(index) = texel(&bytes, tile_width, tile_height, bounds, x, y) else {
                    continue;
                };
                let Some(bgra) = bytes.get(index * 4..index * 4 + 4) else {
                    continue;
                };
                let mut color = [
                    f32::from(bgra[2]) / 255.0,
                    f32::from(bgra[1]) / 255.0,
                    f32::from(bgra[0]) / 255.0,
                    f32::from(bgra[3]) / 255.0 * sprite.opacity,
                ];
                if sprite.grayscale != gpui::PaddedBool32::default() {
                    let gray = 0.2126 * color[0] + 0.7152 * color[1] + 0.0722 * color[2];
                    color[0] = gray;
                    color[1] = gray;
                    color[2] = gray;
                }
                self.blend(x, y, color, coverage);
            }
        }
    }
}

/// Texel index for a destination pixel, or `None` when the
/// tile is empty. Bounds map linearly onto the tile.
fn texel(
    bytes: &[u8],
    tile_width: u32,
    tile_height: u32,
    bounds: [f32; 4],
    x: u32,
    y: u32,
) -> Option<usize> {
    if tile_width == 0 || tile_height == 0 || bounds[2] <= 0.0 || bounds[3] <= 0.0 {
        return None;
    }
    let u = ((x as f32 + 0.5 - bounds[0]) / bounds[2] * tile_width as f32)
        .floor()
        .clamp(0.0, (tile_width - 1) as f32) as u32;
    let v = ((y as f32 + 0.5 - bounds[1]) / bounds[3] * tile_height as f32)
        .floor()
        .clamp(0.0, (tile_height - 1) as f32) as u32;
    let index = (v * tile_width + u) as usize;
    (index < bytes.len()).then_some(index)
}

fn edge(a: [f32; 2], b: [f32; 2], point: [f32; 2]) -> f32 {
    (point[0] - a[0]) * (b[1] - a[1]) - (point[1] - a[1]) * (b[0] - a[0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{px, size, Bounds as GpuiBounds, Pixels, Point};

    fn device_size(width: i32, height: i32) -> Size<DevicePixels> {
        size(DevicePixels(width), DevicePixels(height))
    }

    #[test]
    fn empty_scene_rasterizes_transparent_at_the_asked_size() {
        let mut renderer = CpuHeadlessRenderer::new();
        let image = renderer
            .render_scene_to_image(&Scene::default(), device_size(8, 4))
            .expect("empty scene renders");
        assert_eq!(image.dimensions(), (8, 4));
        assert!(image.pixels().all(|pixel| pixel.0 == [0, 0, 0, 0]));
        assert_eq!(renderer.stats_handle().lock().unwrap().total(), 0);
    }

    #[test]
    fn atlas_deduplicates_by_key_and_removes() {
        let atlas = CpuAtlas::new();
        let key = AtlasKey::Svg(gpui::RenderSvgParams {
            path: "icon.svg".into(),
            size: size(DevicePixels(2), DevicePixels(2)),
        });
        let mut build = || {
            Ok(Some((
                size(DevicePixels(2), DevicePixels(2)),
                Cow::Borrowed(&[255_u8, 0, 0, 255][..]),
            )))
        };
        let first = atlas.get_or_insert_with(&key, &mut build).unwrap().expect("tile");
        let second = atlas.get_or_insert_with(&key, &mut build).unwrap().expect("tile");
        assert_eq!(first.tile_id, second.tile_id);
        atlas.remove(&key);
        assert!(atlas.tile(first.tile_id).is_none());
    }

    #[test]
    fn rounded_rect_sdf_is_negative_inside_and_positive_outside() {
        let bounds = [0.0, 0.0, 100.0, 50.0];
        assert!(rounded_rect_sdf(50.0, 25.0, bounds, [0.0; 4]) < 0.0);
        assert!(rounded_rect_sdf(150.0, 25.0, bounds, [0.0; 4]) > 0.0);
        // A fully rounded corner cuts the corner pixel away.
        assert!(rounded_rect_sdf(1.0, 1.0, bounds, [25.0; 4]) > 0.0);
        assert!(rounded_rect_sdf(50.0, 25.0, bounds, [25.0; 4]) < 0.0);
    }

    #[test]
    fn bounds_array_reads_origin_and_size() {
        let bounds = GpuiBounds {
            origin: Point { x: px(1.0), y: px(2.0) },
            size: size(px(3.0), px(4.0)),
        };
        let read = |value: Pixels| f32::from(value);
        assert_eq!(bounds_array(bounds, read), [1.0, 2.0, 3.0, 4.0]);
    }
}

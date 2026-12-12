//! The app-wide bound on GPUI's image asset cache.
//!
//! Encoded-byte and file-path image sources decode through
//! GPUI's asset system (`loading_assets` in gpui-ce 0.2.2),
//! which caches one decoded `RenderImage` per distinct
//! image for the whole session and never evicts: the atlas
//! lane (batch 25) bounded replaced video frames, which
//! bypass that cache, and left this one open. The egui
//! shell caps the same surfaces by least-recently-used
//! entry counts (`crates/app/src/extras.rs`:
//! `MAX_MEDIA_TEXTURES` 128, `MAX_AVATAR_TEXTURES` 256,
//! `MAX_STICKER_TEXTURES` 256), and this module ports
//! those caps exactly. The egui decoded-byte budgets do
//! not port: GPUI exposes no decoded size before a decode
//! finishes, so the entry caps are the bound here.
//!
//! Eviction takes both calls the locked crate source
//! offers, in this order, because neither suffices alone:
//! `ImageSource::remove_asset` drops only the cached
//! decode task and leaves the sprite atlas tile behind,
//! while `App::drop_image` removes the tile but needs the
//! decoded `Arc<RenderImage>` the asset cache holds. That
//! handle is reachable in public API for both source
//! shapes (`Arc<Image>::get_render_image` for bytes,
//! `Window::get_asset::<ImgResourceLoader>` for paths),
//! so an eviction reads it first, removes the asset
//! entry, then drops the image from every window's atlas.
//! The read goes through `fetch_asset`, which creates the
//! entry when it is absent (a source built but never
//! painted); the removal right after it in the same
//! synchronous drain takes that entry back out, so no
//! stub decode is ever left cached. A decode still in
//! flight reads as `None`, its task is removed, and no
//! tile exists yet because tiles are inserted only when
//! a paint finds finished data.
//!
//! Recency is stamped where a source is built
//! ([`crate::avatar::photo_source`],
//! [`crate::avatar::media_source`], and
//! [`resource_source`]) and again where a stored source
//! is painted through a touch site (the media
//! `sized_image` helper under the caller's class, the
//! seeded avatar, the staged status composer, the
//! conversation wallpaper, and the call frame), so a
//! stored source the viewer keeps painting stays recent
//! even though it was built once. The remaining
//! `img(..)` sites do not touch at paint; they rebuild
//! their source on every render, so the build stamp is
//! already fresh each frame. Evictions run
//! only from [`drain_evictions`] at the top of the shell
//! render, before the new tree is built, and an entry
//! touched in the frame that just finished is never
//! eligible: a painted image cannot be evicted mid-frame
//! or on the frame right after it painted. The bound is
//! therefore the cap plus at most the distinct images
//! one frame paints, and it settles to the cap once
//! those stop painting. An evicted image that paints
//! again re-decodes through the same asset path and
//! re-registers on touch, the egui re-decode behaviour
//! with GPUI's asynchronous decode.
//!
//! Gallery `retain_all` caches are separate: path
//! sources painted inside one load through that cache
//! instead of the asset system and evict when the
//! gallery unmounts (batch 25). A path source registered
//! here that also painted inside a gallery evicts its
//! asset entry and atlas tile on the LRU schedule; the
//! gallery cache re-uploads the tile on its next paint,
//! so the visual result is unchanged.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Arc, Weak};

use gpui::{App, Image, ImageFormat, ImageSource, ImgResourceLoader, Resource, Window};

/// Entry caps, the egui texture-cache caps verbatim
/// (`crates/app/src/extras.rs`).
pub const MAX_MEDIA_IMAGES: usize = 128;
pub const MAX_AVATAR_IMAGES: usize = 256;
pub const MAX_STICKER_IMAGES: usize = 256;

/// Which egui cache a source belongs to, named by the
/// caller that knows the surface, never guessed from
/// the bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageClass {
    Avatar,
    Media,
    Sticker,
}

impl ImageClass {
    fn cap(self) -> usize {
        match self {
            Self::Avatar => MAX_AVATAR_IMAGES,
            Self::Media => MAX_MEDIA_IMAGES,
            Self::Sticker => MAX_STICKER_IMAGES,
        }
    }
}

/// The asset-cache identity of one source: the content
/// hash GPUI itself keys on (`Image::id` is the byte
/// hash; a resource hashes the same way `fetch_asset`
/// hashes it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Key {
    Bytes(u64),
    Resource(u64),
}

/// What an eviction needs to name the asset entry again
/// without keeping the encoded bytes alive in the
/// registry: a weak handle while some surface still
/// holds the source, and the format plus id to rebuild
/// the identity stub after it drops. The stub hashes
/// identically because `Image` hashes only its id
/// (gpui-ce 0.2.2, `platform.rs`), which is all
/// `remove_asset` and the render-image read key on.
enum Held {
    Bytes { format: ImageFormat, weak: Weak<Image> },
    Resource(Resource),
}

struct Entry {
    key: Key,
    class: ImageClass,
    stamp: u64,
    /// The render generation that last touched the entry.
    generation: u64,
    held: Held,
}

/// The LRU registry itself, kept free of `App` and
/// `Window` so the bound is measurable in unit tests:
/// [`drain_evictions`] executes what `drain` selects.
struct Registry {
    entries: Vec<Entry>,
    clock: u64,
    generation: u64,
    evicted: u64,
    caps: [usize; 3],
}

impl Registry {
    fn new() -> Self {
        Self::with_caps([MAX_AVATAR_IMAGES, MAX_MEDIA_IMAGES, MAX_STICKER_IMAGES])
    }

    fn with_caps(caps: [usize; 3]) -> Self {
        Self { entries: Vec::new(), clock: 0, generation: 0, evicted: 0, caps }
    }

    fn cap(&self, class: ImageClass) -> usize {
        match class {
            ImageClass::Avatar => self.caps[0],
            ImageClass::Media => self.caps[1],
            ImageClass::Sticker => self.caps[2],
        }
    }

    /// Records a use: a known entry becomes the most
    /// recently used one, a new entry joins its class.
    /// The same bytes can paint as an avatar and as
    /// media; GPUI dedups them into one asset entry, so
    /// the registry keeps one entry too and the stricter
    /// (smaller) cap wins.
    fn touch(&mut self, key: Key, class: ImageClass, held: Held) {
        self.clock = self.clock.wrapping_add(1);
        let stamp = self.clock;
        let generation = self.generation;
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.key == key) {
            entry.stamp = stamp;
            entry.generation = generation;
            if class.cap() < entry.class.cap() {
                entry.class = class;
            }
            return;
        }
        self.entries.push(Entry { key, class, stamp, generation, held });
    }

    fn count(&self, class: ImageClass) -> usize {
        self.entries.iter().filter(|entry| entry.class == class).count()
    }

    /// Selects the entries past each class cap, oldest
    /// stamp first, skipping anything touched in the
    /// generation that just finished, then advances the
    /// generation for the frame about to build. When a
    /// whole frame paints more distinct images of a
    /// class than the cap, the excess stays until a
    /// later drain finds it untouched; it is never
    /// evicted under the frame painting it.
    fn drain(&mut self) -> Vec<Entry> {
        let mut evicted = Vec::new();
        for class in [ImageClass::Avatar, ImageClass::Media, ImageClass::Sticker] {
            while self.count(class) > self.cap(class) {
                let Some(lru) = self
                    .entries
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| entry.class == class && entry.generation < self.generation)
                    .min_by_key(|(_, entry)| entry.stamp)
                    .map(|(index, _)| index)
                else {
                    break;
                };
                evicted.push(self.entries.remove(lru));
                self.evicted += 1;
            }
        }
        self.generation = self.generation.wrapping_add(1);
        evicted
    }
}

/// One capped re-encode: its key, format and bytes.
type CappedEntry = ((u64, u32), ImageFormat, Vec<u8>);

thread_local! {
    /// The one registry, on the UI thread every source is
    /// built and painted on. A touch from any other
    /// thread lands in that thread's own registry and
    /// simply never drains; no source is built off the
    /// UI thread today.
    static REGISTRY: RefCell<Registry> = RefCell::new(Registry::new());
}

/// Scales every class cap by the Advanced cache-size
/// percent (50, 100, 200 or 400), the egui
/// `advanced_cache_scale` applied to its texture
/// caches. Eviction itself still runs on the frame
/// drain, so a shrink lands on the next frame.
pub fn set_cache_scale(percent: u32) {
    REGISTRY.with(|registry| {
        let mut registry = registry.borrow_mut();
        registry.caps = [
            MAX_AVATAR_IMAGES * percent as usize / 100,
            MAX_MEDIA_IMAGES * percent as usize / 100,
            MAX_STICKER_IMAGES * percent as usize / 100,
        ];
    });
}

/// The live display-photo cap (Advanced media
/// quality), the egui `DISPLAY_PHOTO_CAP_LIVE` rule:
/// a process-wide atomic because the source builders
/// are free functions without shell access; the shell
/// writes it at launch and on every settings sync,
/// the media source builder reads it. Only the three
/// offered sizes are accepted.
static DISPLAY_PHOTO_CAP: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1024);

/// Sets the display-photo cap; a size the Advanced
/// page never offers settles nothing.
pub fn set_display_photo_cap(cap: u32) {
    if matches!(cap, 512 | 1024 | 2048) {
        DISPLAY_PHOTO_CAP.store(cap, std::sync::atomic::Ordering::Relaxed);
    }
}

/// The standing display-photo cap in pixels.
#[must_use]
pub fn display_photo_cap() -> u32 {
    DISPLAY_PHOTO_CAP.load(std::sync::atomic::Ordering::Relaxed)
}

thread_local! {
    /// Capped re-encodes, keyed by the egui byte
    /// fingerprint and the cap they were made under,
    /// most recently used last. The media source
    /// builder runs per paint, so without this the
    /// downscale would decode on every frame; the
    /// bound keeps the scratch beside the registry it
    /// feeds, and a cap change keys fresh entries
    /// instead of painting a stale size.
    static CAPPED: RefCell<Vec<CappedEntry>> =
        const { RefCell::new(Vec::new()) };
}

/// How many capped re-encodes stand cached.
const MAX_CAPPED: usize = 32;

/// The egui byte fingerprint (FNV-1a seeded with the
/// length), so identical bytes never downscale twice.
fn byte_fingerprint(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64 ^ (bytes.len() as u64);
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Media bytes re-encoded under the standing
/// display-photo cap, or `None` when the original
/// paints as it stands: already inside the cap, a
/// GIF (capping would flatten the animation the tile
/// plays), or bytes no decoder claims (the asset
/// loader's own failure paint stands). The egui
/// `decode_photo` rule carried to the source seam:
/// GPUI decodes what it is handed, so the cap lands
/// on the handed bytes. JPEG re-encodes as JPEG,
/// everything else as PNG so alpha survives.
#[must_use]
pub fn capped_media_bytes(bytes: &[u8], format: ImageFormat) -> Option<(ImageFormat, Vec<u8>)> {
    if matches!(format, ImageFormat::Gif) {
        return None;
    }
    let cap = display_photo_cap();
    let dimensions = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()?;
    if dimensions.0.max(dimensions.1) <= cap {
        return None;
    }
    let key = (byte_fingerprint(bytes), cap);
    let cached = CAPPED.with(|cache| {
        let mut cache = cache.borrow_mut();
        let index = cache.iter().position(|(candidate, _, _)| *candidate == key)?;
        let entry = cache.remove(index);
        let hit = (entry.1, entry.2.clone());
        cache.push(entry);
        Some(hit)
    });
    if let Some(hit) = cached {
        return Some(hit);
    }
    let decoded = crate::photo_editor::decode_pasted_image(bytes).ok()?;
    let resized = decoded.resize(cap, cap, image::imageops::FilterType::Triangle);
    let mut out: Vec<u8> = Vec::new();
    let encoded = if matches!(format, ImageFormat::Jpeg) {
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85);
        encoder.encode_image(&resized).ok()?;
        (ImageFormat::Jpeg, out)
    } else {
        resized.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).ok()?;
        (ImageFormat::Png, out)
    };
    CAPPED.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.push((key, encoded.0, encoded.1.clone()));
        while cache.len() > MAX_CAPPED {
            cache.remove(0);
        }
    });
    Some(encoded)
}

/// Stamps a source as used now, registering it under
/// `class` when the registry does not know it yet (a
/// repaint after eviction, or a stored source whose
/// construction predates its first paint). Render
/// sources are the video stage's own eviction domain
/// and custom loaders cache nothing here, so both pass
/// through untouched.
pub fn touch(source: &ImageSource, class: ImageClass) {
    let (key, held) = match source {
        ImageSource::Image(image) => (
            Key::Bytes(image.id),
            Held::Bytes { format: image.format, weak: Arc::downgrade(image) },
        ),
        ImageSource::Resource(resource) => {
            (Key::Resource(gpui::hash(resource)), Held::Resource(resource.clone()))
        }
        ImageSource::Render(_) | ImageSource::Custom(_) => return,
    };
    REGISTRY.with(|registry| registry.borrow_mut().touch(key, class, held));
}

/// Live registry entries under `class`, for tests that
/// paint through a helper and assert the class held.
#[cfg(test)]
pub(crate) fn registered_count(class: ImageClass) -> usize {
    REGISTRY.with(|registry| registry.borrow().count(class))
}

/// A file-path image source registered under `class`:
/// the sticker and GIF pickers and the staged-attachment
/// previews, whose paths decode through the same asset
/// cache as the byte sources.
#[must_use]
pub fn resource_source(path: PathBuf, class: ImageClass) -> ImageSource {
    let source = ImageSource::from(path);
    touch(&source, class);
    source
}

/// Executes one eviction against the asset cache and
/// the sprite atlases, in the order the module docs
/// derive from the crate source.
fn evict(entry: Entry, window: &mut Window, cx: &mut App) {
    let (source, render) = match entry.held {
        Held::Bytes { format, weak } => {
            let image = weak.upgrade().unwrap_or_else(|| {
                Arc::new(Image {
                    format,
                    bytes: Vec::new(),
                    id: match entry.key {
                        Key::Bytes(id) => id,
                        Key::Resource(_) => 0,
                    },
                })
            });
            let render = image.clone().get_render_image(window, cx);
            (ImageSource::Image(image), render)
        }
        Held::Resource(resource) => {
            let render =
                window.get_asset::<ImgResourceLoader>(&resource, cx).and_then(|result| result.ok());
            (ImageSource::Resource(resource), render)
        }
    };
    source.remove_asset(cx);
    if let Some(render) = render {
        cx.drop_image(render, Some(window));
    }
}

/// Runs the evictions the caps now require. The shell
/// calls this at the top of its render, window in hand
/// and before the new tree builds, so nothing evicted
/// here is painting in the frame that follows unless it
/// scrolled back after a full frame away, where it
/// re-decodes like the egui cache. Returns how many
/// entries evicted.
pub fn drain_evictions(window: &mut Window, cx: &mut App) -> usize {
    let evicted = REGISTRY.with(|registry| registry.borrow_mut().drain());
    let count = evicted.len();
    for entry in evicted {
        evict(entry, window, cx);
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(id: u64) -> Held {
        Held::Bytes {
            format: ImageFormat::Png,
            weak: Arc::downgrade(&Arc::new(Image {
                format: ImageFormat::Png,
                bytes: Vec::new(),
                id,
            })),
        }
    }

    fn touch_id(registry: &mut Registry, id: u64, class: ImageClass) {
        registry.touch(Key::Bytes(id), class, held(id));
    }

    #[test]
    fn media_cap_downscales_over_cap_and_leaves_the_rest() {
        let mut png: Vec<u8> = Vec::new();
        image::DynamicImage::new_rgb8(600, 20)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        set_display_photo_cap(512);
        let (format, capped) =
            capped_media_bytes(&png, ImageFormat::Png).expect("over the cap re-encodes");
        assert_eq!(format, ImageFormat::Png);
        let dimensions = image::ImageReader::new(std::io::Cursor::new(&capped))
            .with_guessed_format()
            .unwrap()
            .into_dimensions()
            .unwrap();
        assert!(dimensions.0.max(dimensions.1) <= 512, "capped: {dimensions:?}");
        // The second paint answers from the cache, byte
        // for byte.
        assert_eq!(capped_media_bytes(&png, ImageFormat::Png).unwrap().1, capped);
        // A size the page never offers settles nothing.
        set_display_photo_cap(777);
        assert_eq!(display_photo_cap(), 512);
        set_display_photo_cap(1024);
        // Inside the cap, and GIF at any size, paint the
        // original bytes.
        assert!(capped_media_bytes(&png, ImageFormat::Png).is_none());
        assert!(capped_media_bytes(&png, ImageFormat::Gif).is_none());
    }

    #[test]
    fn caps_are_the_egui_texture_caps() {
        assert_eq!(MAX_MEDIA_IMAGES, 128);
        assert_eq!(MAX_AVATAR_IMAGES, 256);
        assert_eq!(MAX_STICKER_IMAGES, 256);
    }

    #[test]
    fn distinct_images_past_the_cap_evict_down_to_it() {
        // The production caps: 400 distinct avatars and
        // 200 distinct media in one session settle at
        // 256 and 128 live entries, the rest evicted.
        let mut registry = Registry::new();
        for id in 0..400 {
            touch_id(&mut registry, id, ImageClass::Avatar);
        }
        for id in 1000..1200 {
            touch_id(&mut registry, id, ImageClass::Media);
        }
        // The frame that painted them all evicts nothing
        // under itself; the next drain enforces the caps.
        assert!(registry.drain().is_empty());
        let evicted = registry.drain();
        assert_eq!(registry.count(ImageClass::Avatar), MAX_AVATAR_IMAGES);
        assert_eq!(registry.count(ImageClass::Media), MAX_MEDIA_IMAGES);
        assert_eq!(evicted.len(), 144 + 72);
        assert_eq!(registry.evicted, 216);
    }

    #[test]
    fn a_recently_touched_image_survives_the_eviction() {
        // Real LRU, not insertion order: re-touching the
        // oldest entry before the drain makes the second
        // oldest the eviction instead.
        let mut registry = Registry::with_caps([3, 3, 3]);
        for id in 0..4 {
            touch_id(&mut registry, id, ImageClass::Avatar);
        }
        assert!(registry.drain().is_empty());
        touch_id(&mut registry, 0, ImageClass::Avatar);
        let evicted = registry.drain();
        assert_eq!(evicted.len(), 1);
        assert_eq!(evicted[0].key, Key::Bytes(1));
        assert!(registry.entries.iter().any(|entry| entry.key == Key::Bytes(0)));
        assert_eq!(registry.count(ImageClass::Avatar), 3);
    }

    #[test]
    fn an_image_painted_last_frame_is_never_evicted() {
        // More distinct media than the cap in one frame:
        // the excess rides one frame of grace and only
        // evicts once a frame passes without painting it.
        let mut registry = Registry::with_caps([2, 2, 2]);
        for id in 0..5 {
            touch_id(&mut registry, id, ImageClass::Media);
        }
        assert!(registry.drain().is_empty());
        // Still painting three of them next frame.
        for id in 2..5 {
            touch_id(&mut registry, id, ImageClass::Media);
        }
        let evicted = registry.drain();
        assert_eq!(evicted.len(), 2);
        assert_eq!(registry.count(ImageClass::Media), 3);
        // A frame painting none of them settles the cap.
        assert_eq!(registry.drain().len(), 1);
        assert_eq!(registry.count(ImageClass::Media), 2);
    }

    #[test]
    fn the_same_bytes_under_two_classes_keep_the_stricter_cap() {
        let mut registry = Registry::with_caps([3, 1, 3]);
        touch_id(&mut registry, 7, ImageClass::Avatar);
        touch_id(&mut registry, 7, ImageClass::Media);
        assert_eq!(registry.entries.len(), 1);
        assert_eq!(registry.count(ImageClass::Media), 1);
        // An avatar repaint does not loosen it back.
        touch_id(&mut registry, 7, ImageClass::Avatar);
        assert_eq!(registry.count(ImageClass::Media), 1);
    }

    #[test]
    fn painted_stickers_settle_at_the_sticker_cap_not_media() {
        // 300 stickers registered and repainted under
        // Sticker (the picker scan, then the paint touch)
        // settle at the 256 sticker cap and never count
        // as media, whose 128 cap used to swallow them.
        let mut registry = Registry::new();
        for id in 0..300 {
            touch_id(&mut registry, id, ImageClass::Sticker);
            touch_id(&mut registry, id, ImageClass::Sticker);
        }
        assert!(registry.drain().is_empty());
        let evicted = registry.drain();
        assert_eq!(registry.count(ImageClass::Sticker), MAX_STICKER_IMAGES);
        assert_eq!(registry.count(ImageClass::Media), 0);
        assert_eq!(evicted.len(), 44);
    }

    #[test]
    fn an_evicted_image_repainting_registers_again() {
        let mut registry = Registry::with_caps([1, 1, 1]);
        touch_id(&mut registry, 1, ImageClass::Avatar);
        touch_id(&mut registry, 2, ImageClass::Avatar);
        assert!(registry.drain().is_empty());
        assert_eq!(registry.drain().len(), 1);
        touch_id(&mut registry, 1, ImageClass::Avatar);
        assert_eq!(registry.count(ImageClass::Avatar), 2);
        let evicted = registry.drain();
        assert_eq!(evicted.len(), 1);
        assert_eq!(evicted[0].key, Key::Bytes(2));
    }
}

//! Tests for the extras helpers (split from extras.rs).
#[test]
fn guarded_clock_throttles_a_forward_jump() {
    // Anchor at 1_000_000, ten real seconds pass, and the
    // wall jumps a day ahead: effective time advances by
    // the elapsed time plus at most the slack, so nothing
    // expiring inside the jump is deleted by it.
    let eff = guarded_expiry_now(1_000_000, 10, 1_000_000 + 86_400);
    assert_eq!(eff, 1_000_000 + 10 + 300);
    // A sane wall (elapsed matches) is followed exactly.
    assert_eq!(guarded_expiry_now(1_000_000, 60, 1_000_060), 1_000_060);
    // A wall behind the anchor never runs time backwards.
    assert_eq!(guarded_expiry_now(1_000_000, 5, 999_000), 1_000_005);
}

use super::*;

fn test_texture(ctx: &egui::Context, name: &str) -> egui::TextureHandle {
    ctx.load_texture(
        name,
        egui::ColorImage::new([1, 1], vec![egui::Color32::RED]),
        egui::TextureOptions::NEAREST,
    )
}

#[test]
fn texture_cache_evicts_the_oldest_entries_past_the_cap() {
    // The texture caches must stay
    // bounded. With no reads in between, the least recently
    // used entry is the earliest insert.
    let ctx = egui::Context::default();
    let mut cache = TextureCache::new(2);
    cache.insert(1u64, test_texture(&ctx, "a"));
    cache.insert(2u64, test_texture(&ctx, "b"));
    cache.insert(3u64, test_texture(&ctx, "c"));
    assert!(cache.get(&1).is_none(), "the oldest entry is evicted");
    assert!(cache.get(&2).is_some());
    assert!(cache.get(&3).is_some());
}

#[test]
fn texture_cache_read_makes_an_entry_the_most_recently_used() {
    // A read must protect its entry from the next
    // eviction, so the avatars actually on screen survive a
    // full cache while untouched ones cycle out.
    let ctx = egui::Context::default();
    let mut cache = TextureCache::new(2);
    cache.insert(1u64, test_texture(&ctx, "a"));
    cache.insert(2u64, test_texture(&ctx, "b"));
    assert!(cache.get(&1).is_some(), "the read that touches entry 1");
    cache.insert(3u64, test_texture(&ctx, "c"));
    assert!(cache.get(&2).is_none(), "the untouched entry is evicted");
    assert!(cache.get(&1).is_some(), "the read entry survives");
    assert!(cache.get(&3).is_some());
}

#[test]
fn texture_cache_reinsert_refreshes_recency() {
    // A replaced texture counts as used: it must not be
    // the next eviction just because its first insert was
    // the oldest.
    let ctx = egui::Context::default();
    let mut cache = TextureCache::new(2);
    cache.insert(1u64, test_texture(&ctx, "a"));
    cache.insert(2u64, test_texture(&ctx, "b"));
    cache.insert(1u64, test_texture(&ctx, "a2"));
    cache.insert(3u64, test_texture(&ctx, "c"));
    assert!(cache.get(&2).is_none(), "the stale entry is evicted");
    assert!(cache.get(&1).is_some(), "the refreshed entry survives");
    assert!(cache.get(&3).is_some());
}

#[test]
fn texture_cache_reinsert_replaces() {
    let ctx = egui::Context::default();
    let mut cache = TextureCache::new(2);
    cache.insert("key".to_owned(), test_texture(&ctx, "a"));
    let second = test_texture(&ctx, "b");
    let second_id = second.id();
    cache.insert("key".to_owned(), second);
    assert_eq!(cache.get("key").map(|h| h.id()), Some(second_id));
    assert!(cache.contains_key("key"));
}

#[test]
fn clamp_choice_holds_stored_values_to_the_offered_set() {
    assert_eq!(clamp_choice(Some(125), &[75, 100, 125], 100), 125);
    assert_eq!(clamp_choice(Some(999), &[75, 100, 125], 100), 100);
    assert_eq!(clamp_choice(None, &[75, 100, 125], 100), 100);
}

#[test]
fn texture_cache_set_cap_evicts_past_the_new_cap() {
    let ctx = egui::Context::default();
    let mut cache = TextureCache::new(4);
    for i in 1..=4u64 {
        cache.insert(i, test_texture(&ctx, "t"));
    }
    cache.set_budgets(2, usize::MAX);
    assert!(cache.get(&1).is_none());
    assert!(cache.get(&2).is_none());
    assert!(cache.get(&3).is_some());
    assert!(cache.get(&4).is_some());
}

fn sized_texture(ctx: &egui::Context, name: &str, side: usize) -> egui::TextureHandle {
    ctx.load_texture(
        name,
        egui::ColorImage::new([side, side], vec![egui::Color32::RED; side * side]),
        egui::TextureOptions::NEAREST,
    )
}

#[test]
fn texture_cache_byte_budget_evicts_least_recently_used() {
    // Entry caps alone do not bound decoded memory: with
    // room for 128 entries but only two 64x64 textures of
    // bytes, the third insert evicts the oldest.
    let ctx = egui::Context::default();
    let one = 64 * 64 * 4;
    let mut cache = TextureCache::with_budgets(128, one * 2);
    cache.insert(1u64, sized_texture(&ctx, "a", 64));
    cache.insert(2u64, sized_texture(&ctx, "b", 64));
    assert!(cache.get(&1).is_some(), "the read protects entry 1");
    cache.insert(3u64, sized_texture(&ctx, "c", 64));
    assert!(cache.get(&2).is_none(), "the untouched entry is evicted");
    assert!(cache.get(&1).is_some());
    assert!(cache.get(&3).is_some());
    assert_eq!(cache.bytes, one * 2);
}

#[test]
fn texture_cache_keeps_a_single_texture_past_the_byte_budget() {
    // One texture larger than the whole budget stays: the
    // surface that decoded it would otherwise re-decode it
    // every frame.
    let ctx = egui::Context::default();
    let mut cache = TextureCache::with_budgets(128, 16);
    cache.insert(1u64, sized_texture(&ctx, "big", 64));
    assert!(cache.get(&1).is_some());
    // Replacing it with a small texture releases the bytes.
    cache.insert(1u64, sized_texture(&ctx, "small", 2));
    assert_eq!(cache.bytes, 2 * 2 * 4);
    assert!(cache.remove(&1));
    assert_eq!(cache.bytes, 0);
}

#[test]
fn sticker_preview_decode_downscales_to_the_tile_bound() {
    // A source far larger than the 52 px tile: the preview
    // request must come back bounded, not at source size.
    let img = image::RgbaImage::from_pixel(512, 300, image::Rgba([30, 200, 30, 255]));
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut png, image::ImageFormat::Png)
        .expect("png encode");
    let (rgba, size) = decode_sticker_preview(&png.into_inner()).expect("preview decodes");
    assert_eq!(size[0], STICKER_PREVIEW_PX as usize);
    assert!(size[1] <= STICKER_PREVIEW_PX as usize, "height {} over the bound", size[1]);
    assert!(size[1] < size[0], "aspect ratio preserved");
    assert_eq!(rgba.len(), size[0] * size[1] * 4);
}

#[test]
fn sticker_preview_decode_rejects_non_image_bytes() {
    assert!(decode_sticker_preview(b"not an image").is_none());
}

/// A fresh temp path for one failure-cache test (parallel
/// tests use distinct names).
fn sticker_test_path(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("whatNext-sticker-failure-test");
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join(name);
    let _ = std::fs::remove_file(&path);
    path
}

#[test]
fn sticker_failure_cache_does_not_retry_an_unchanged_file() {
    let path = sticker_test_path("unchanged.png");
    std::fs::write(&path, b"corrupt").expect("write bad sticker");
    let mut cache = StickerFailureCache::default();
    assert!(!cache.still_failed(&path), "nothing recorded yet");
    cache.record(&path, StickerFileStamp::of(&path));
    // The picker queues a decode only when this is false, so
    // staying true across draws is what stops the per-frame
    // retry.
    assert!(cache.still_failed(&path));
    assert!(cache.still_failed(&path));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn sticker_failure_cache_retries_once_the_file_changes() {
    let path = sticker_test_path("replaced.png");
    std::fs::write(&path, b"corrupt").expect("write bad sticker");
    let mut cache = StickerFailureCache::default();
    cache.record(&path, StickerFileStamp::of(&path));
    assert!(cache.still_failed(&path));
    // Replacing the file (different length, new mtime) moves
    // its stamp: the failure no longer applies and a fresh
    // decode is due without an app restart.
    std::fs::write(&path, b"a longer, still not valid, sticker body").expect("replace sticker");
    assert!(!cache.still_failed(&path));
    assert!(!cache.still_failed(&path), "the stale entry stays dropped");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn sticker_failure_cache_forget_clears_the_entry() {
    let path = sticker_test_path("forgotten.png");
    std::fs::write(&path, b"corrupt").expect("write bad sticker");
    let mut cache = StickerFailureCache::default();
    cache.record(&path, StickerFileStamp::of(&path));
    assert!(cache.still_failed(&path));
    cache.forget(&path);
    assert!(!cache.still_failed(&path));
    let _ = std::fs::remove_file(&path);
}

/// The atomic save reports its error instead of dropping
/// it: a plain path lands on disk as before, and writing
/// over a directory fails the rename, with the error
/// reaching the caller and the temp file cleaned up.
#[test]
fn write_file_atomic_reports_a_failed_save() {
    let dir = std::env::temp_dir().join(format!("whatNext-atomic-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let target = dir.join("settings.json");
    write_file_atomic(&target, b"{\"a\":1}").expect("a plain save lands");
    assert_eq!(std::fs::read(&target).expect("read back"), b"{\"a\":1}");
    let _ = std::fs::remove_file(&target);
    std::fs::create_dir(&target).expect("block the target with a directory");
    assert!(write_file_atomic(&target, b"{\"a\":2}").is_err(), "a blocked save reports its error");
    assert!(!dir.join("settings.tmp").exists(), "the temp file is cleaned up");
    let _ = std::fs::remove_dir_all(&dir);
}

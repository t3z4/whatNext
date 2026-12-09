//! Stickers, a native whatNext feature.
//!
//! Provides the **Stickers** tab of the composer's media picker:
//! the synced Favorites and Recents sections (wired by the app)
//! above the sticker packs stored on this device. The picker is
//! browse-and-send only, like WhatsApp's: packs are read from
//! disk, never created, edited or deleted from the picker, and
//! there is no text-sticker maker. A bundled pack of procedural
//! faces is seeded on first run so the tab is never empty.
//!
//! Clicking a sticker in the picker sends it as a sticker
//! message. In demo mode the host files a sticker bubble in
//! the demo conversation; in live mode the host converts the
//! sticker to its 512x512 WebP form and sends it through the
//! backend's media send as a sticker, echoing a sticker
//! bubble the backend's own upsert then replaces (see the app
//! integration).
#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::path::{Path, PathBuf};

/// The picker tab id this feature registers.
pub const TAB_ID: &str = "stickers";

/// One sticker pack on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pack {
    /// Display name.
    pub name: String,
    /// Directory holding the pack's PNG files.
    pub dir: PathBuf,
    /// Sticker image files, sorted by name.
    pub stickers: Vec<PathBuf>,
}

/// Slugifies a pack or sticker name for filesystem use.
#[must_use]
pub(crate) fn slugify(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "pack".to_string()
    } else {
        trimmed
    }
}

/// Lists packs under `root` (each subdirectory is a pack).
///
/// # Errors
/// I/O errors other than a missing root (which reads as no packs).
pub fn list_packs(root: &Path) -> Result<Vec<Pack>, String> {
    if !root.exists() {
        return Ok(Vec::new());
    }
    let mut packs = Vec::new();
    let entries = std::fs::read_dir(root).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        // A missing, unreadable, or blank name file falls back
        // to the directory name: a pack never lists nameless.
        let declared = std::fs::read_to_string(dir.join("name.txt")).unwrap_or_default();
        let declared = declared.trim();
        let name = if declared.is_empty() {
            entry.file_name().to_string_lossy().to_string()
        } else {
            declared.to_string()
        };
        let mut stickers: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.is_file()
                            && p.extension()
                                .is_some_and(|x| x.eq_ignore_ascii_case("png"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        stickers.sort();
        packs.push(Pack { name, dir, stickers });
    }
    packs.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(packs)
}

/// Creates a pack directory under `root` (the bundled pack's
/// seeding; the picker offers no pack creation).
fn create_pack(root: &Path, name: &str) -> Result<PathBuf, String> {
    let dir = root.join(slugify(name));
    if dir.exists() {
        return Err(format!("pack {name:?} already exists"));
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("name.txt"), name).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// Renders one bundled procedural sticker face by index (0..=5):
/// a filled circle with two eyes and a smile/frown/neutral mouth.
#[must_use]
pub(crate) fn render_bundled_sticker(index: usize) -> Vec<u8> {
    const FACES: [(u8, u8, u8); 6] = [
        (0xFF, 0xD9, 0x3D),
        (0xFF, 0x9F, 0x43),
        (0x54, 0xA0, 0xFF),
        (0x5F, 0x27, 0xCD),
        (0x1D, 0xD1, 0xA1),
        (0xFF, 0x6B, 0x81),
    ];
    let (r, g, b) = FACES[index % FACES.len()];
    let size = 240u32;
    let mut img = image::RgbaImage::new(size, size);
    let center = size as f32 / 2.0;
    let radius = center - 8.0;
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            if dx * dx + dy * dy <= radius * radius {
                img.put_pixel(x, y, image::Rgba([r, g, b, 255]));
            }
        }
    }
    let dark = image::Rgba([30, 30, 40, 255]);
    let mut blob = |cx: u32, cy: u32, rad: u32| {
        for y in cy.saturating_sub(rad)..(cy + rad).min(size) {
            for x in cx.saturating_sub(rad)..(cx + rad).min(size) {
                let dx = i64::from(x) - i64::from(cx);
                let dy = i64::from(y) - i64::from(cy);
                if dx * dx + dy * dy <= i64::from(rad) * i64::from(rad) {
                    img.put_pixel(x, y, dark);
                }
            }
        }
    };
    blob(85, 95, 13);
    blob(155, 95, 13);
    // Mouth: smile arc (indices 0-2), flat (3), frown (4-5).
    let smile = index % 3 != 2;
    for x in 70..170u32 {
        let t = (x as f32 - 70.0) / 100.0;
        let arc = (t - 0.5) * (t - 0.5) * 4.0;
        let y = if index == 3 {
            160
        } else if smile {
            (150.0 + arc * 26.0) as u32
        } else {
            (176.0 - arc * 26.0) as u32
        };
        for dy in 0..6u32 {
            if y + dy < size {
                img.put_pixel(x, y + dy, dark);
            }
        }
    }
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut out, image::ImageFormat::Png)
        .expect("PNG encoding of an in-memory image cannot fail");
    out.into_inner()
}

/// Ensures the default pack exists with the bundled stickers in it
/// (first run). Returns the pack dir.
pub fn ensure_default_pack(root: &Path) -> Result<PathBuf, String> {
    let packs = list_packs(root)?;
    let dir = if let Some(existing) = packs.iter().find(|p| p.name == "whatNext Faces") {
        existing.dir.clone()
    } else {
        create_pack(root, "whatNext Faces")?
    };
    // Seed any missing faces: an interrupted first run can
    // leave the pack named but incomplete, and the tab should
    // still open with the full bundled set.
    for i in 0..6 {
        let face = dir.join(format!("face-{i}.png"));
        if !face.exists() {
            std::fs::write(&face, render_bundled_sticker(i)).map_err(|e| e.to_string())?;
        }
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("whatNext-stickers-{}-{}", std::process::id(), tag));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    #[test]
    fn packs_on_disk_are_listed_with_their_stickers() {
        let root = temp_root("list");
        let dir = root.join("my-pack");
        std::fs::create_dir_all(&dir).expect("mkdir pack");
        std::fs::write(dir.join("name.txt"), "My Pack").expect("name");
        std::fs::write(dir.join("a.png"), b"png").expect("sticker");
        std::fs::write(dir.join("notes.txt"), b"not a sticker").expect("notes");
        let packs = list_packs(&root).expect("list");
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].name, "My Pack");
        assert_eq!(packs[0].stickers.len(), 1);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn rendered_stickers_are_real_pngs() {
        let face_png = render_bundled_sticker(0);
        assert_eq!(&face_png[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn default_pack_is_created_once_with_faces() {
        let root = temp_root("default");
        let dir = ensure_default_pack(&root).expect("ensure");
        let again = ensure_default_pack(&root).expect("ensure again");
        assert_eq!(dir, again);
        let packs = list_packs(&root).expect("list");
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].stickers.len(), 6);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn slugify_is_filesystem_safe() {
        assert_eq!(slugify("Halo Dunia!"), "halo-dunia");
        assert_eq!(slugify("  --  "), "pack");
        assert_eq!(slugify("Café"), "caf");
    }
}

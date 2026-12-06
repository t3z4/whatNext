//! The fake's generated PNG fixture: a deterministic
//! per-seed picture the app's decoder accepts, served as
//! sticker and thumbnail bytes; avatars in the demo world
//! come from [`default_avatar_png`] instead, the same disc
//! carrying the person silhouette, so no demo identity ever
//! shows a bare colored disc.

/// One seed's hue, so the fixture and the default avatar
/// agree: an identity keeps its color wherever its
/// generated picture appears.
fn seed_hue(seed: &str) -> f32 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in seed.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (hash % 360) as f32
}

pub(super) fn fixture_png(seed: &str) -> Vec<u8> {
    const SIZE: usize = 96;
    let hue = seed_hue(seed);
    let (br, bg, bb) = hsv_to_rgb(hue, 0.45, 0.55);
    let (fr, fg, fb) = hsv_to_rgb(hue, 0.30, 0.85);
    // Raw scanlines, one filter byte per row.
    let mut raw = Vec::with_capacity(SIZE * (1 + SIZE * 3));
    for y in 0..SIZE {
        raw.push(0u8);
        for x in 0..SIZE {
            let dx = x as i32 - 48;
            let dy = y as i32 - 42;
            let in_disc = dx * dx + dy * dy <= 26 * 26;
            let shade = 1.0 - (y as f32 / SIZE as f32) * 0.25;
            let (r, g, b) =
                if in_disc { (fr, fg, fb) } else { (br * shade, bg * shade, bb * shade) };
            raw.push((r * 255.0) as u8);
            raw.push((g * 255.0) as u8);
            raw.push((b * 255.0) as u8);
        }
    }
    encode_png(raw)
}

/// The default avatar for a demo identity with no photo:
/// the fixture's deterministic disc, but carrying the
/// person silhouette inside it, WhatsApp's native no-photo
/// avatar (a disc with the person glyph, never a bare
/// solid-color disc). The silhouette is the field color on
/// the light disc: a head circle over shoulders that read
/// as a bust, clipped to the disc.
pub(super) fn default_avatar_png(seed: &str) -> Vec<u8> {
    const SIZE: usize = 96;
    let hue = seed_hue(seed);
    let (br, bg, bb) = hsv_to_rgb(hue, 0.45, 0.55);
    let (fr, fg, fb) = hsv_to_rgb(hue, 0.30, 0.85);
    // Raw scanlines, one filter byte per row.
    let mut raw = Vec::with_capacity(SIZE * (1 + SIZE * 3));
    for y in 0..SIZE {
        raw.push(0u8);
        for x in 0..SIZE {
            let dx = x as i32 - 48;
            let dy = y as i32 - 42;
            let in_disc = dx * dx + dy * dy <= 26 * 26;
            let shade = 1.0 - (y as f32 / SIZE as f32) * 0.25;
            let hx = x as i32 - 48;
            let hy = y as i32 - 35;
            let head = hx * hx + hy * hy <= 9 * 9;
            let sx = (x as i32 - 48) as f32 / 16.0;
            let sy = (y as i32 - 60) as f32 / 12.0;
            let shoulders = y >= 50 && sx * sx + sy * sy <= 1.0;
            let (r, g, b) = if in_disc && (head || shoulders) {
                (br, bg, bb)
            } else if in_disc {
                (fr, fg, fb)
            } else {
                (br * shade, bg * shade, bb * shade)
            };
            raw.push((r * 255.0) as u8);
            raw.push((g * 255.0) as u8);
            raw.push((b * 255.0) as u8);
        }
    }
    encode_png(raw)
}

/// Raw RGB scanlines (one filter byte per row) as a PNG:
/// the stored-block zlib stream the fixture has always
/// used, unchanged, so every picture the fake served
/// before keeps its exact bytes.
fn encode_png(raw: Vec<u8>) -> Vec<u8> {
    const SIZE: usize = 96;
    // zlib stream of stored (uncompressed) blocks.
    let mut idat = vec![0x78, 0x01];
    let chunks = raw.chunks(65_535);
    let total = chunks.len();
    for (i, block) in chunks.enumerate() {
        let last = i + 1 == total;
        idat.push(u8::from(last));
        let len = block.len() as u16;
        idat.extend_from_slice(&len.to_le_bytes());
        idat.extend_from_slice(&(!len).to_le_bytes());
        idat.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for byte in &raw {
        a = (a + u32::from(*byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    idat.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut png = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(SIZE as u32).to_be_bytes());
    ihdr.extend_from_slice(&(SIZE as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    png_chunk(&mut png, b"IHDR", &ihdr);
    png_chunk(&mut png, b"IDAT", &idat);
    png_chunk(&mut png, b"IEND", &[]);
    png
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (r + v - c, g + v - c, b + v - c)
}

fn png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc: u32 = 0xffff_ffff;
    for byte in kind.iter().chain(data.iter()) {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    out.extend_from_slice(&(crc ^ 0xffff_ffff).to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::default_avatar_png;

    /// One pixel of a generated PNG: the IDAT holds a zlib
    /// stream of stored blocks, so the scanlines come out by
    /// skipping the two-byte zlib header and concatenating
    /// each block's bytes.
    fn generated_png_pixel(bytes: &[u8], x: usize, y: usize) -> (u8, u8, u8) {
        let mut at = 8;
        let mut idat = Vec::new();
        while at + 8 <= bytes.len() {
            let len = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
            let kind = &bytes[at + 4..at + 8];
            if kind == b"IDAT" {
                idat.extend_from_slice(&bytes[at + 8..at + 8 + len]);
            }
            at += 8 + len + 4;
        }
        assert_eq!(&idat[..2], &[0x78, 0x01], "stored zlib stream");
        let mut raw = Vec::new();
        let mut p = 2;
        loop {
            let last = idat[p] & 1 == 1;
            let len = u16::from_le_bytes(idat[p + 1..p + 3].try_into().unwrap()) as usize;
            raw.extend_from_slice(&idat[p + 5..p + 5 + len]);
            p += 5 + len;
            if last {
                break;
            }
        }
        let row = y * (1 + 96 * 3);
        let off = row + 1 + x * 3;
        (raw[off], raw[off + 1], raw[off + 2])
    }

    fn pixel_luminance(pixel: (u8, u8, u8)) -> u32 {
        u32::from(pixel.0) * 299 + u32::from(pixel.1) * 587 + u32::from(pixel.2) * 114
    }

    /// The default avatar is a real PNG like the fixture
    /// (the app's decoder must accept it): signature, IHDR
    /// dimensions, and per-seed variety.
    #[test]
    fn default_avatar_png_is_a_valid_deterministic_png() {
        let bytes = default_avatar_png("628123@s.whatsapp.net");
        assert_eq!(&bytes[..8], &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]);
        assert_eq!(u32::from_be_bytes(bytes[16..20].try_into().unwrap()), 96);
        assert_eq!(u32::from_be_bytes(bytes[20..24].try_into().unwrap()), 96);
        assert_eq!(
            bytes,
            default_avatar_png("628123@s.whatsapp.net"),
            "same seed, same picture"
        );
        assert_ne!(
            bytes,
            default_avatar_png("628999@s.whatsapp.net"),
            "another seed, another hue"
        );
    }

    /// The default avatar carries the person silhouette
    /// inside its disc: the head's centre is the darker field
    /// color on the light disc, the disc's own top is the
    /// light disc color, and the corner is the field, so a
    /// no-photo identity never renders as a bare disc.
    #[test]
    fn default_avatar_png_carries_the_person_silhouette() {
        let bytes = default_avatar_png("628123@s.whatsapp.net");
        let head = generated_png_pixel(&bytes, 48, 35);
        let disc = generated_png_pixel(&bytes, 48, 20);
        let field = generated_png_pixel(&bytes, 90, 90);
        assert!(
            pixel_luminance(head) < pixel_luminance(disc),
            "the head reads on the disc: {head:?} vs {disc:?}"
        );
        assert!(
            pixel_luminance(disc) > pixel_luminance(field),
            "the disc reads on the field: {disc:?} vs {field:?}"
        );
        assert_ne!(head, disc, "the silhouette is not the bare disc color");
    }
}

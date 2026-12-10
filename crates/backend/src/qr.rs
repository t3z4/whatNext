//! QR payload → module matrix.
//!
//! The backend owns QR encoding so the app needs no image/QR
//! dependencies: it receives a [`QrMatrix`] and paints squares.

/// A QR code as a square matrix of modules, row-major.
/// `true` = dark module. The matrix has **no** quiet zone; painters
/// should add a margin (the app's connect screen does).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrMatrix {
    /// Width and height in modules.
    pub size: usize,
    /// Row-major modules, `size * size` entries.
    pub modules: Vec<bool>,
}

impl QrMatrix {
    /// Whether the module at `(x, y)` is dark. Out-of-range
    /// coordinates read as light.
    #[must_use]
    pub fn dark(&self, x: usize, y: usize) -> bool {
        if x >= self.size || y >= self.size {
            return false;
        }
        // A hand-built matrix whose modules fall short of
        // size * size reads light past its end, never panics
        // a painter mid-frame.
        y.checked_mul(self.size)
            .and_then(|row| row.checked_add(x))
            .and_then(|idx| self.modules.get(idx).copied())
            .unwrap_or(false)
    }
}

/// Encodes a QR payload into a module matrix.
///
/// # Errors
/// Returns the `qrcode` crate's error text when the payload does not
/// fit a QR code (unreachable for real pairing payloads).
pub fn qr_matrix(payload: &str) -> Result<QrMatrix, String> {
    let code = qrcode::QrCode::new(payload.as_bytes()).map_err(|e| e.to_string())?;
    let size = code.width();
    let modules = code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect();
    Ok(QrMatrix { size, modules })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_has_finder_patterns() {
        let m = qr_matrix("whatNext-test-payload").unwrap();
        assert!(m.size >= 21, "smallest QR version is 21x21, got {}", m.size);
        assert_eq!(m.modules.len(), m.size * m.size);
        // The three finder patterns start with a dark module and a
        // dark 3x3 core.
        assert!(m.dark(0, 0));
        assert!(m.dark(m.size - 1, 0));
        assert!(m.dark(0, m.size - 1));
        assert!(m.dark(3, 3), "finder core must be dark");
        assert!(!m.dark(m.size, 0), "out of range reads light");
    }

    #[test]
    fn encoding_is_deterministic() {
        assert_eq!(qr_matrix("abc").unwrap(), qr_matrix("abc").unwrap());
        assert_ne!(qr_matrix("abc").unwrap(), qr_matrix("abd").unwrap());
    }
    #[test]
    fn a_short_or_empty_matrix_reads_light_instead_of_panicking() {
        let empty = QrMatrix { size: 0, modules: Vec::new() };
        assert!(!empty.dark(0, 0));
        let short = QrMatrix { size: 21, modules: vec![true; 10] };
        assert!(short.dark(9, 0));
        assert!(!short.dark(10, 0), "past the stored modules");
        assert!(!short.dark(20, 20));
        assert!(!short.dark(usize::MAX, usize::MAX));
    }

    #[test]
    fn payload_size_grows_the_matrix_in_version_steps() {
        let small = qr_matrix("a").unwrap();
        let medium = qr_matrix(&"a".repeat(200)).unwrap();
        let large = qr_matrix(&"a".repeat(1000)).unwrap();
        assert!(small.size < medium.size);
        assert!(medium.size < large.size);
        for matrix in [&small, &medium, &large] {
            assert_eq!(matrix.modules.len(), matrix.size * matrix.size);
            assert_eq!((matrix.size - 21) % 4, 0, "QR versions step by 4 modules");
        }
        // Unicode payloads encode by their UTF-8 bytes.
        let unicode = qr_matrix("halo dunia 🔑").unwrap();
        assert!(unicode.size >= 21);
        assert_ne!(unicode, qr_matrix("halo dunia").unwrap());
    }

    #[test]
    fn an_oversized_payload_is_an_error_not_a_panic() {
        let payload = "x".repeat(100_000);
        assert!(qr_matrix(&payload).is_err());
    }

    #[test]
    fn finder_and_timing_patterns_are_exact() {
        let m = qr_matrix("whatNext-test-payload").unwrap();
        // Each finder is a dark 7x7 ring around a light ring
        // around a dark 3x3 core.
        for (ox, oy) in [(0usize, 0usize), (m.size - 7, 0), (0, m.size - 7)] {
            for dy in 0..7 {
                for dx in 0..7 {
                    let ring = dx == 0 || dx == 6 || dy == 0 || dy == 6;
                    let core = (2..=4).contains(&dx) && (2..=4).contains(&dy);
                    assert_eq!(
                        m.dark(ox + dx, oy + dy),
                        ring || core,
                        "finder at {ox},{oy} +{dx},{dy}"
                    );
                }
            }
        }
        // The timing row between the finders alternates,
        // starting and ending dark.
        for x in 8..m.size - 8 {
            assert_eq!(m.dark(x, 6), x % 2 == 0, "timing module {x}");
        }
    }

    #[test]
    fn a_huge_hand_built_matrix_reads_light_instead_of_overflowing() {
        // size * size overflows usize for a hand-built matrix;
        // the painter must read light, not panic mid-frame.
        let huge = QrMatrix { size: usize::MAX, modules: vec![true; 4] };
        assert!(huge.dark(3, 0));
        assert!(!huge.dark(usize::MAX - 1, usize::MAX - 1));
        assert!(!huge.dark(0, usize::MAX - 1));
    }
}

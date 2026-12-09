//! The local lock code: the code that gates the locked-chats
//! folder.
//!
//! The code itself is never stored. What persists (in the
//! app's settings document) is a random salt and an iterated
//! SHA-256 digest of salt + code; verification recomputes
//! the digest. The iteration count makes a casual offline
//! guess against the settings file slow without making an
//! interactive unlock measurably wait.
//!
//! Honesty bounds, stated wherever the code is offered: this
//! is a folder gate, not encryption. It stops a person with
//! casual access to this machine from reading locked chats.
//! It does not encrypt the chat
//! archive (the archive carries its own key), it does not
//! sync to the phone or to other devices (the chat-lock
//! protocol state syncs; no key ever leaves the phone), and
//! anyone who can delete the settings file from the data
//! directory can remove the gate along with it.

use sha2::{Digest, Sha256};

/// The shortest code the app accepts when one is created.
pub const MIN_CODE_LEN: usize = 4;

/// Digest iterations for a stored code. Twenty thousand
/// SHA-256 rounds over a short input cost a few milliseconds
/// interactively and roughly that per guess offline.
const ITERATIONS: u32 = 20_000;

/// Salt length in bytes (stored hex-encoded, 32 chars).
const SALT_BYTES: usize = 16;

/// A stored lock code: the salt and the iterated digest,
/// both hex strings, exactly as the settings document
/// carries them.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LockCode {
    /// Hex-encoded random salt, unique per code.
    salt: String,
    /// Hex-encoded iterated SHA-256 digest of the code.
    digest: String,
}

impl std::fmt::Debug for LockCode {
    /// Redacted: the salt and digest together are exactly
    /// what an offline guesser needs, so they never ride
    /// along in a debug log or a crash report. The persisted
    /// settings document is their only home.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LockCode(redacted)")
    }
}

/// Computes the iterated digest of `code` under `salt`.
fn digest_of(salt: &[u8], code: &str) -> [u8; 32] {
    let mut state = Sha256::new();
    state.update(salt);
    state.update(code.as_bytes());
    let mut out: [u8; 32] = state.finalize().into();
    // The remaining rounds chain the digest alone: cheap to
    // compute in bulk only one guess at a time, which is the
    // point.
    for _ in 1..ITERATIONS {
        let mut next = Sha256::new();
        next.update(out);
        next.update(salt);
        out = next.finalize().into();
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}

impl LockCode {
    /// Creates a stored code for `code` with a fresh random
    /// salt, or `None` when the OS randomness source fails.
    /// The caller surfaces that as an inline error and keeps
    /// the previous code (or no code): a weak or predictable
    /// salt is never substituted, and the failure never
    /// panics the app.
    #[must_use]
    pub fn try_new(code: &str) -> Option<Self> {
        let mut salt = [0u8; SALT_BYTES];
        getrandom::fill(&mut salt).ok()?;
        Some(Self::with_salt(code, &salt))
    }

    /// Creates a stored code under a caller-supplied salt
    /// (the deterministic half, split out for tests).
    #[must_use]
    pub fn with_salt(code: &str, salt: &[u8]) -> Self {
        Self { salt: hex(salt), digest: hex(&digest_of(salt, code)) }
    }

    /// Rebuilds a stored code from its persisted parts.
    /// Returns `None` on malformed input (a hand-edited
    /// settings file then simply has no code, the state the
    /// app treats as "no code set" everywhere).
    #[must_use]
    pub fn from_parts(salt: &str, digest: &str) -> Option<Self> {
        let salt_bytes = unhex(salt)?;
        let digest_bytes = unhex(digest)?;
        if salt_bytes.len() != SALT_BYTES || digest_bytes.len() != 32 {
            return None;
        }
        Some(Self { salt: salt.to_owned(), digest: digest.to_owned() })
    }

    /// The persisted salt (hex), for the settings document.
    #[must_use]
    pub fn salt(&self) -> &str {
        &self.salt
    }

    /// The persisted digest (hex), for the settings document.
    #[must_use]
    pub fn digest(&self) -> &str {
        &self.digest
    }

    /// Whether `code` is the code this stored value was made
    /// from. An empty candidate never verifies: an unset code
    /// field must not open the gate by accident.
    #[must_use]
    pub fn verify(&self, code: &str) -> bool {
        if code.is_empty() {
            return false;
        }
        let Some(salt) = unhex(&self.salt) else {
            return false;
        };
        // Constant-time over the digest bytes: both sides are
        // always 32 bytes here, and a length difference is a
        // malformed stored value, not a timing signal.
        let candidate = digest_of(&salt, code);
        let Some(stored) = unhex(&self.digest) else {
            return false;
        };
        if stored.len() != candidate.len() {
            return false;
        }
        let mut diff = 0u8;
        for (a, b) in candidate.iter().zip(stored.iter()) {
            diff |= a ^ b;
        }
        diff == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A persisted part that is not ASCII hex is malformed
    /// input (no code), never a char-boundary panic at load.
    #[test]
    fn from_parts_with_non_ascii_even_length_parts_is_no_code() {
        let valid = LockCode::try_new("9999").expect("OS randomness in tests");
        assert!(LockCode::from_parts("\u{20ac}a", valid.digest()).is_none());
        assert!(LockCode::from_parts(valid.salt(), "\u{20ac}a").is_none());
    }

    #[test]
    fn a_code_verifies_and_a_wrong_one_does_not() {
        let stored = LockCode::with_salt("481516", &[7u8; SALT_BYTES]);
        assert!(stored.verify("481516"));
        assert!(!stored.verify("481517"));
        assert!(!stored.verify(""));
        assert!(!stored.verify("4815162342"));
    }

    #[test]
    fn the_salt_changes_the_digest() {
        let a = LockCode::with_salt("1234", &[1u8; SALT_BYTES]);
        let b = LockCode::with_salt("1234", &[2u8; SALT_BYTES]);
        assert_ne!(a.digest(), b.digest(), "same code, different salt, different digest");
        assert!(a.verify("1234") && b.verify("1234"));
    }

    #[test]
    fn parts_round_trip_and_garbage_is_no_code() {
        let stored = LockCode::try_new("9999").expect("OS randomness in tests");
        let rebuilt = LockCode::from_parts(stored.salt(), stored.digest()).unwrap();
        assert_eq!(rebuilt, stored);
        assert!(rebuilt.verify("9999"));
        assert!(LockCode::from_parts("zz", stored.digest()).is_none());
        assert!(LockCode::from_parts(stored.salt(), "abcd").is_none());
        assert!(LockCode::from_parts("", "").is_none());
    }

    #[test]
    fn a_tampered_stored_value_never_verifies() {
        let stored = LockCode::with_salt("481516", &[7u8; SALT_BYTES]);
        // One flipped hex digit in the digest.
        let mut digest = stored.digest().to_owned();
        let first = digest.remove(0);
        digest.insert(0, if first == '0' { '1' } else { '0' });
        let tampered = LockCode::from_parts(stored.salt(), &digest).unwrap();
        assert!(!tampered.verify("481516"));
        // The salt and digest swapped, and a foreign salt.
        assert!(LockCode::from_parts(stored.digest(), stored.salt()).is_none());
        let foreign = LockCode::from_parts(&"00".repeat(SALT_BYTES), stored.digest()).unwrap();
        assert!(!foreign.verify("481516"));
        // Whitespace and odd lengths are malformed, not trimmed.
        assert!(LockCode::from_parts(&format!(" {}", stored.salt()), stored.digest()).is_none());
        assert!(LockCode::from_parts(&stored.salt()[1..], stored.digest()).is_none());
        assert!(LockCode::from_parts(stored.salt(), &stored.digest()[..63]).is_none());
    }

    #[test]
    fn codes_are_exact_text_and_uppercase_hex_still_loads() {
        // Spaces and unicode are part of the code, never
        // trimmed or folded.
        let stored = LockCode::with_salt(" 12 34 ", &[3u8; SALT_BYTES]);
        assert!(stored.verify(" 12 34 "));
        assert!(!stored.verify("12 34"));
        assert!(!stored.verify(" 1234 "));
        let unicode = LockCode::with_salt("kunci-🔑", &[4u8; SALT_BYTES]);
        assert!(unicode.verify("kunci-🔑"));
        assert!(!unicode.verify("kunci-"));
        // A hand-edited settings file in uppercase hex is the
        // same stored value.
        let upper =
            LockCode::from_parts(&stored.salt().to_uppercase(), &stored.digest().to_uppercase())
                .unwrap();
        assert!(upper.verify(" 12 34 "));
    }

    #[test]
    fn the_stored_value_serializes_and_debug_redacts() {
        let stored = LockCode::with_salt("481516", &[7u8; SALT_BYTES]);
        let json = serde_json::to_string(&stored).unwrap();
        let back: LockCode = serde_json::from_str(&json).unwrap();
        assert_eq!(back, stored);
        assert!(back.verify("481516"));
        // A settings document missing either part is no code.
        assert!(serde_json::from_str::<LockCode>(r#"{"salt":"00"}"#).is_err());
        assert!(serde_json::from_str::<LockCode>(r#"{"digest":"00"}"#).is_err());
        // Debug output carries neither part.
        let debug = format!("{stored:?}");
        assert_eq!(debug, "LockCode(redacted)");
        assert!(!debug.contains(stored.salt()));
        assert!(!debug.contains(stored.digest()));
    }

    #[test]
    fn fresh_codes_get_fresh_salts() {
        let a = LockCode::try_new("1234").expect("OS randomness in tests");
        let b = LockCode::try_new("1234").expect("OS randomness in tests");
        assert_ne!(a.salt(), b.salt());
        assert_ne!(a.digest(), b.digest());
    }

    #[test]
    fn from_parts_requires_the_full_salt() {
        // A shortened salt is a weakened stored value, not a
        // code the app wrote: it loads as no code instead of
        // verifying against a guessable salt.
        let stored = LockCode::with_salt("481516", &[7u8; SALT_BYTES]);
        for salt in ["07", &"07".repeat(SALT_BYTES - 1), &"07".repeat(SALT_BYTES + 1)] {
            assert!(LockCode::from_parts(salt, stored.digest()).is_none(), "salt {salt}");
        }
        assert!(LockCode::from_parts(stored.salt(), stored.digest()).is_some());
    }
}

//! Self-update logic: version comparison, GitHub release parsing,
//! per-platform asset selection, checksum verification, install
//! location classification, and the binary swap.
//!
//! This module is pure logic plus small file operations. It knows
//! nothing about HTTP: the app crate downloads the release JSON and
//! the binary, and hands the bytes and paths to the functions here.
//! Everything is unit-tested, including a captured release payload.

use std::cmp::Ordering;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use sha2::{Digest, Sha256};

/// A parsed semantic version, from a release tag like `v0.2.0` or a
/// plain `0.2.0`. Build metadata (`+...`) is accepted and ignored,
/// per SemVer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    /// Major version number.
    pub major: u64,
    /// Minor version number.
    pub minor: u64,
    /// Patch version number.
    pub patch: u64,
    /// Dot-separated prerelease identifiers, empty for a release.
    pub pre: Vec<String>,
}

impl Version {
    /// Parses a version from a tag or plain string. A leading `v` is
    /// optional. Returns `None` for anything that is not SemVer.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let s = raw.trim();
        let s = s.strip_prefix('v').unwrap_or(s);
        // Build metadata is accepted and ignored, per SemVer, but
        // a `+` followed by nothing (or by an empty identifier) is
        // malformed, not a release with empty metadata.
        let s = match s.split_once('+') {
            Some((head, build)) => {
                let bad_build = build.split('.').any(|id| {
                    id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                });
                if bad_build {
                    return None;
                }
                head
            }
            None => s,
        };
        // Likewise a `-` must introduce a non-empty prerelease:
        // `0.3.0-` is malformed, not the release `0.3.0` itself.
        let (core, pre) = match s.split_once('-') {
            Some((core, pre)) => {
                if pre.is_empty() {
                    return None;
                }
                (core, pre)
            }
            None => (s, ""),
        };
        let mut parts = core.split('.');
        let major = parse_core_part(parts.next()?)?;
        let minor = parse_core_part(parts.next()?)?;
        let patch = parse_core_part(parts.next()?)?;
        if parts.next().is_some() {
            return None;
        }
        let pre: Vec<String> = if pre.is_empty() {
            Vec::new()
        } else {
            let ids: Vec<String> = pre.split('.').map(str::to_owned).collect();
            if ids.iter().any(std::string::String::is_empty) {
                return None;
            }
            // SemVer forbids leading zeros in numeric prerelease
            // identifiers: `01` is not a valid spelling of `1`.
            // Accepting it would also break the Ord contract,
            // because `cmp` compares numeric identifiers by value
            // while derived `Eq` compares the raw strings, so
            // `1.0.0-01` and `1.0.0-1` would compare equal without
            // being equal. A single `0` is a valid identifier.
            if ids.iter().any(|id| is_numeric_id(id) && id.len() > 1 && id.starts_with('0')) {
                return None;
            }
            // Prerelease identifiers are ASCII alphanumerics and
            // hyphens only. Anything else (an underscore, a
            // space, a second `+`) is not a SemVer tag, and
            // accepting it would let a malformed release tag
            // compare as a real version.
            if ids.iter().any(|id| !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')) {
                return None;
            }
            ids
        };
        Some(Self { major, minor, patch, pre })
    }

    /// True when `self` is strictly newer than `other`.
    #[must_use]
    pub fn is_newer_than(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Greater
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.pre.is_empty() {
            write!(f, "-{}", self.pre.join("."))?;
        }
        Ok(())
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        let core =
            (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch));
        if core != Ordering::Equal {
            return core;
        }
        // A release is newer than any of its prereleases.
        match (self.pre.is_empty(), other.pre.is_empty()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => cmp_prerelease(&self.pre, &other.pre),
        }
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// One numeric core component (`major`, `minor`, `patch`):
/// ASCII digits with no leading zero unless the value is zero
/// itself. A plain `u64` parse would also accept a leading
/// `+`, which SemVer does not allow in the core.
fn parse_core_part(part: &str) -> Option<u64> {
    if part.is_empty()
        || !part.bytes().all(|b| b.is_ascii_digit())
        || (part.len() > 1 && part.starts_with('0'))
    {
        return None;
    }
    part.parse().ok()
}

/// SemVer prerelease comparison: numeric identifiers compare
/// numerically and rank below alphanumeric ones; a shorter list that
/// is a prefix of a longer one ranks lower.
fn cmp_prerelease(a: &[String], b: &[String]) -> Ordering {
    for (x, y) in a.iter().zip(b.iter()) {
        let ord = match (is_numeric_id(x), is_numeric_id(y)) {
            (true, true) => cmp_numeric_id(x, y),
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (false, false) => x.cmp(y),
        };
        if ord != Ordering::Equal {
            return ord;
        }
    }
    a.len().cmp(&b.len())
}

/// True when a prerelease identifier is numeric in the SemVer
/// sense: ASCII digits only. A `u64` parse is not the test: it
/// accepts a leading `+`, and it overflows on long digit strings,
/// which used to make a huge numeric identifier fall back to
/// lexicographic comparison against other numeric identifiers
/// and order wrong (a 23-digit string of 9s ranked above 10^23).
fn is_numeric_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())
}

/// Numeric comparison of two digit strings of any length: strip
/// leading zeros, then the longer string is the larger number,
/// and equal lengths compare lexicographically.
fn cmp_numeric_id(a: &str, b: &str) -> Ordering {
    let a = a.trim_start_matches('0');
    let b = b.trim_start_matches('0');
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

/// One downloadable file attached to a GitHub release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAsset {
    /// File name, exactly as published, e.g. `whatNext-linux-x86_64`.
    pub name: String,
    /// Direct download URL.
    pub url: String,
    /// Size in bytes.
    pub size: u64,
}

/// A parsed GitHub release (the `releases/latest` payload, reduced
/// to what the updater needs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    /// The release tag, e.g. `v0.2.0`.
    pub tag: String,
    /// The parsed version from the tag.
    pub version: Version,
    /// Release title (may be empty).
    pub name: String,
    /// Release notes body, Markdown (may be empty).
    pub notes: String,
    /// All assets attached to the release.
    pub assets: Vec<ReleaseAsset>,
}

impl ReleaseInfo {
    /// Parses the JSON body of the GitHub `releases/latest` API.
    ///
    /// # Errors
    /// Returns [`UpdateError::BadReleaseData`] when the payload is not
    /// valid JSON, has no usable tag, or misses required fields.
    pub fn parse(json: &str) -> Result<Self, UpdateError> {
        let raw: RawRelease =
            serde_json::from_str(json).map_err(|_| UpdateError::BadReleaseData)?;
        let version = Version::parse(&raw.tag_name).ok_or(UpdateError::BadReleaseData)?;
        let mut assets = Vec::with_capacity(raw.assets.len());
        for a in raw.assets {
            // Never trust `browser_download_url` verbatim.
            // The updater downloads and executes whatever an asset
            // URL points at, so every URL must be HTTPS and hosted
            // by GitHub itself before it is stored at all.
            if !is_trusted_download_url(&a.browser_download_url) {
                return Err(UpdateError::UntrustedAssetUrl);
            }
            assets.push(ReleaseAsset { name: a.name, url: a.browser_download_url, size: a.size });
        }
        Ok(Self {
            tag: raw.tag_name,
            version,
            name: raw.name.unwrap_or_default(),
            notes: raw.body.unwrap_or_default(),
            assets,
        })
    }

    /// Looks up one asset by its exact published file name.
    #[must_use]
    pub fn asset(&self, name: &str) -> Option<&ReleaseAsset> {
        self.assets.iter().find(|a| a.name == name)
    }

    /// The asset a one-click update should download on this platform,
    /// or `None` when no binary is published for it.
    #[must_use]
    pub fn asset_for(&self, os: &str, arch: &str) -> Option<&ReleaseAsset> {
        self.asset(asset_name_for(os, arch)?)
    }
}

/// True when a release asset download URL is safe for the updater
/// to fetch: HTTPS only, and the host is `github.com`,
/// `api.github.com`, or a subdomain of `githubusercontent.com`
/// (release assets redirect to hosts such as
/// `objects.githubusercontent.com`). Lookalike hosts such as
/// `github.com.evil.example` or `evilgithubusercontent.com` are
/// rejected: the suffix check requires a dot boundary. A backslash
/// anywhere before the fragment is also rejected, with the shared
/// check from `crate::net`: WHATWG-style parsers treat '\' as an
/// authority delimiter and would name a different host than this
/// validator does, so the two validators refuse the same URLs.
#[must_use]
pub(crate) fn is_trusted_download_url(url: &str) -> bool {
    if crate::net::has_backslash_before_fragment(url) {
        return false;
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    // Authority runs to the first path/query/fragment delimiter.
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    // Drop any userinfo, then any port.
    let host_port = authority.rsplit('@').next().unwrap_or("");
    if host_port.starts_with('[') {
        return false; // No IP-literal hosts for release assets.
    }
    let host = host_port.split(':').next().unwrap_or("").to_lowercase();
    host == "github.com"
        || host == "api.github.com"
        || host == "githubusercontent.com"
        || host.ends_with(".githubusercontent.com")
}

#[derive(Deserialize)]
struct RawRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    assets: Vec<RawAsset>,
}

#[derive(Deserialize)]
struct RawAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

/// The Windows installer asset: the only Windows file a release
/// publishes. It is an installer, not the app binary, so the
/// updater launches it after verification instead of swapping it
/// in place of the running executable.
pub const WINDOWS_INSTALLER_ASSET: &str = "whatNext-Setup.exe";

/// True when a release asset is an installer to launch after
/// verification, rather than a binary to swap into place.
#[must_use]
pub fn is_installer_asset(name: &str) -> bool {
    name == WINDOWS_INSTALLER_ASSET
}

/// The release asset file name for an OS and CPU architecture pair,
/// exactly as the Release workflow publishes it. Windows ships
/// only the per-user installer, and only for x86_64; Linux and
/// macOS ship raw binaries. Returns `None` for platforms with no
/// published download (for example macOS on Intel or Windows on
/// ARM, which the project does not ship).
#[must_use]
pub(crate) fn asset_name_for(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("linux", "x86_64") => Some("whatNext-linux-x86_64"),
        ("linux", "aarch64") => Some("whatNext-linux-arm64"),
        ("windows", "x86_64") => Some(WINDOWS_INSTALLER_ASSET),
        ("macos", "aarch64") => Some("whatNext-macos-arm64"),
        _ => None,
    }
}

/// The name of the combined checksum asset on every release.
pub const SHA256SUMS_ASSET: &str = "SHA256SUMS";

/// The name of the checksum signature asset on every release: the
/// base64 Ed25519 signature over the exact bytes of `SHA256SUMS`,
/// made with the offline release key. A release without
/// this asset, or with a signature that does not verify, is
/// refused by the updater: the checksums alone only prove the
/// download was not corrupted, not that the publisher made it.
pub const SHA256SUMS_SIG_ASSET: &str = "SHA256SUMS.sig";

/// The release signing public key (Ed25519), embedded so the
/// updater can verify `SHA256SUMS.sig` without trusting anything
/// fetched from the release origin. The matching private key is
/// held offline by the maintainer and never ships; see
/// `packaging/RELEASE-SIGNING.md`.
pub const RELEASE_SIGNING_PUBKEY: [u8; 32] = [
    7, 191, 230, 122, 70, 69, 118, 105, 183, 248, 176, 216, 119, 102, 114, 174, 72, 63, 43, 119,
    14, 148, 58, 182, 231, 163, 122, 13, 113, 249, 115, 25,
];

/// Verifies a `SHA256SUMS.sig` payload (base64 Ed25519 signature)
/// over the exact bytes of the release's `SHA256SUMS` against the
/// embedded release key.
#[must_use]
pub fn verify_sums_signature(sums: &[u8], signature_text: &str) -> bool {
    verify_sums_signature_with_key(sums, signature_text, &RELEASE_SIGNING_PUBKEY)
}

/// [`verify_sums_signature`] against a caller-supplied key: the
/// seam the fixture test uses to verify a real signature made
/// with its own test keypair, without touching the release key.
fn verify_sums_signature_with_key(sums: &[u8], signature_text: &str, pubkey: &[u8; 32]) -> bool {
    use base64::Engine;
    // Whitespace is stripped before decoding: a
    // signature file wrapped at 76 columns (a `base64` call
    // without `-w0`) is the same signature, and refusing it
    // would make every update to that release read as
    // unsigned. The documented flow still emits one line.
    let compact: String = signature_text.chars().filter(|c| !c.is_whitespace()).collect();
    let Ok(sig) = base64::engine::general_purpose::STANDARD.decode(compact) else {
        return false;
    };
    let key = ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, *pubkey);
    key.verify(sums, &sig).is_ok()
}

/// Parses a `SHA256SUMS` file into `(hash, file name)` pairs. Lines
/// follow the `sha256sum` format: hash, whitespace, then the name
/// (a leading `*` binary marker is stripped).
#[must_use]
pub fn parse_sha256sums(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.len() < 66 {
                return None;
            }
            // `get`, not `split_at`: byte 64 can fall inside a
            // multi-byte character, where `split_at` would panic.
            // A malformed line is skipped, never a crash.
            let hash = line.get(..64)?;
            let rest = line.get(64..)?;
            if !hash.chars().all(|c| c.is_ascii_hexdigit()) {
                return None;
            }
            let name = rest.trim().trim_start_matches('*').trim();
            if name.is_empty() {
                return None;
            }
            Some((hash.to_lowercase(), name.to_owned()))
        })
        .collect()
}

/// The expected SHA-256 hash for one file from parsed sums.
#[must_use]
pub fn expected_hash<'a>(sums: &'a [(String, String)], file_name: &str) -> Option<&'a str> {
    sums.iter().find(|(_, name)| name == file_name).map(|(hash, _)| hash.as_str())
}

/// Lowercase hex encoding of raw bytes (the digest display form).
fn hex_lower(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Computes the SHA-256 of a byte slice, lowercase hex.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex_lower(&Sha256::digest(bytes))
}

/// Computes the SHA-256 of a file, lowercase hex, reading in chunks
/// so large binaries never sit in memory whole.
///
/// # Errors
/// Returns [`UpdateError::Io`] when the file cannot be read.
pub fn sha256_file(path: &Path) -> Result<String, UpdateError> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    Ok(hex_lower(&digest))
}

/// True when `bytes` hash to the expected lowercase-or-uppercase hex
/// digest (surrounding whitespace is ignored).
#[must_use]
pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> bool {
    sha256_hex(bytes) == expected_hex.trim().to_lowercase()
}

/// How the running copy was installed, which decides whether the app
/// may replace its own binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallKind {
    /// A portable binary or an AppImage living in user space: the
    /// app can download and swap in a new version by itself.
    Portable,
    /// Installed by a system package manager (`.deb`, `.rpm`, a
    /// package under a system prefix): the app must not try to
    /// overwrite it, it points at the release page instead.
    SystemPackage,
}

/// Classifies an executable path as a portable or system install,
/// from the path alone. System prefixes are the read-only-for-users
/// locations package managers install into: `/usr`, `/bin`, `/sbin`,
/// `/opt`, `/Applications`, and the Windows `Program Files` folders.
/// Everything else (home folders, local bins, extracted AppImages)
/// counts as portable.
#[must_use]
pub fn classify_install_path(path: &Path) -> InstallKind {
    const SYSTEM_PREFIXES: [&str; 5] = ["/usr/", "/bin/", "/sbin/", "/opt/", "/applications/"];
    const SYSTEM_ROOTS: [&str; 5] = ["/usr", "/bin", "/sbin", "/opt", "/applications"];
    let normalized = path.to_string_lossy().replace('\\', "/").to_lowercase();
    let normalized = normalized.strip_suffix('/').unwrap_or(&normalized);
    if SYSTEM_PREFIXES.iter().any(|prefix| normalized.starts_with(prefix))
        || SYSTEM_ROOTS.contains(&normalized)
        || normalized.contains("/program files/")
        || normalized.ends_with("/program files")
        || normalized.contains("/program files (x86)/")
        || normalized.ends_with("/program files (x86)")
    {
        InstallKind::SystemPackage
    } else {
        InstallKind::Portable
    }
}

/// The sibling path a replaced binary is kept at during a swap
/// (`whatNext` becomes `whatNext.old`, `whatNext.exe` becomes
/// `whatNext.exe.old`).
#[must_use]
pub fn backup_path_for(current: &Path) -> PathBuf {
    let mut name = current
        .file_name()
        .map_or_else(|| "whatNext".to_owned(), |n| n.to_string_lossy().into_owned());
    name.push_str(".old");
    current.with_file_name(name)
}

/// Replaces the binary at `current` with the file at `staged`.
///
/// The old binary is first renamed to the backup path, then the new
/// file is moved in (copied when the two live on different file
/// systems). When the move fails, the old binary is restored before
/// the error is returned, so `current` is never left missing. On
/// Unix the new binary gets the executable bit. Returns the backup
/// path so the caller can clean it up on a later start; keeping it
/// is also the manual rollback.
///
/// # Errors
/// Returns [`UpdateError::Io`] on any file operation failure.
pub fn swap_binary(current: &Path, staged: &Path) -> Result<PathBuf, UpdateError> {
    let backup = backup_path_for(current);
    if backup.exists() {
        std::fs::remove_file(&backup)?;
    }
    std::fs::rename(current, &backup)?;
    match move_file(staged, current) {
        Ok(()) => {
            set_executable(current);
            Ok(backup)
        }
        Err(e) => {
            // Restore the old binary before reporting the failure.
            let _ = std::fs::rename(&backup, current);
            Err(e)
        }
    }
}

/// Renames a file, falling back to copy plus delete across file
/// systems (the download cache and the install dir often differ).
fn move_file(from: &Path, to: &Path) -> Result<(), UpdateError> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to)?;
    std::fs::remove_file(from)?;
    Ok(())
}

/// Sets the executable bits on Unix; a no-op on Windows. Only
/// the execute bits are added: the file's existing read and
/// write permissions are left exactly as they are, so a staged
/// file that arrived as `0600` becomes `0711`, not world-readable
/// `0755`.
#[cfg(unix)]
fn set_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = std::fs::metadata(path) {
        let mut perms = meta.permissions();
        perms.set_mode(perms.mode() | 0o111);
        let _ = std::fs::set_permissions(path, perms);
    }
}

/// Sets the executable bit on Unix; a no-op on Windows.
#[cfg(not(unix))]
fn set_executable(_path: &Path) {}

/// Something went wrong while preparing or performing an update.
#[derive(Debug)]
pub enum UpdateError {
    /// The release payload could not be understood.
    BadReleaseData,
    /// A release asset URL was not HTTPS or not hosted by GitHub
    /// GitHub, so the whole release was refused.
    UntrustedAssetUrl,
    /// The downloaded file's SHA-256 did not match the hash the
    /// release published for it. Kept distinct from every other
    /// failure: a mismatch can mean tampering, not just breakage.
    ChecksumMismatch {
        /// Hash from the release's `SHA256SUMS`.
        expected: String,
        /// Hash of the file that was actually downloaded.
        actual: String,
    },
    /// The release's `SHA256SUMS` was missing, unreadable, or did
    /// not list the asset being downloaded.
    BadChecksumFile,
    /// The release publishes no binary for this OS/architecture.
    NoAssetForPlatform,
    /// The download's byte count did not match the size the
    /// release declared for the asset.
    SizeMismatch {
        /// Declared size in bytes.
        expected: u64,
        /// Bytes actually received.
        actual: u64,
    },
    /// A file operation failed.
    Io(std::io::Error),
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadReleaseData => write!(f, "the release data could not be read"),
            Self::UntrustedAssetUrl => {
                write!(f, "a release download address was not a GitHub HTTPS address")
            }
            Self::ChecksumMismatch { expected, actual } => {
                write!(f, "checksum mismatch: expected {expected}, downloaded file is {actual}")
            }
            Self::BadChecksumFile => write!(f, "the release checksum file could not be used"),
            Self::NoAssetForPlatform => {
                write!(f, "the release has no download for this kind of computer")
            }
            Self::SizeMismatch { expected, actual } => {
                write!(f, "download size mismatch: expected {expected} bytes, got {actual}")
            }
            Self::Io(e) => write!(f, "a file operation failed: {e}"),
        }
    }
}

impl std::error::Error for UpdateError {}

impl From<std::io::Error> for UpdateError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;

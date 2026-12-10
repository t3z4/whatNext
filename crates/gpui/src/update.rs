//! Self-update workers for the GPUI shell: the egui updater
//! (`crates/app/src/update.rs`) ported without its UI glue.
//!
//! The shell asks GitHub for the latest whatNext release,
//! compares it with its own version, and, only when the user
//! clicks, downloads the asset for this platform, verifies it
//! against the release's signed checksums, and swaps it in
//! place of the running binary. Windows is the exception: its
//! only release asset is the per-user installer, so the
//! verified installer is launched instead of swapped in, and
//! the app exits so the installer can replace it. All
//! comparison, parsing, verification, and swap logic lives in
//! `core::update`; this module is the HTTP and file glue, and
//! every function here blocks, so the shell runs them on the
//! background executor.
//!
//! Copies installed by a system package manager (a `.deb` or
//! `.rpm` under a system prefix) are never overwritten: the
//! dialog points at the release page instead, and the download
//! worker re-checks the install kind itself so a system
//! package cannot be overwritten by accident.
//!
//! Failures stay typed end to end through the platform
//! [`UpdateFailure`]: a checksum mismatch, a signature
//! refusal, a network failure, and "no download for this
//! platform" stay distinguishable in the UI state instead of
//! collapsing into one another. Nothing here ever reports an
//! update installed before the swap (or the installer staging)
//! has actually happened.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use core::update::{InstallKind, ReleaseAsset, ReleaseInfo, UpdateError};

use crate::platform::{UpdateErrorKind, UpdateFailure};

/// GitHub API endpoint for the newest stable release, the
/// egui updater's endpoint over the shared repo constant.
fn latest_release_url() -> String {
    format!("https://api.github.com/repos/{}/releases/latest", core::crash::GITHUB_REPO)
}

/// Human-facing release page for manual downloads.
#[must_use]
pub fn release_page_url() -> String {
    format!("https://github.com/{}/releases/latest", core::crash::GITHUB_REPO)
}

/// Where this copy of the app lives, and whether the app may
/// replace it. An AppImage reports the image file through the
/// `APPIMAGE` variable (the running path itself is a read-only
/// mount); anything else uses the executable path.
///
/// The environment variable is only trusted when it names a
/// path that actually exists and is a file, and the named file
/// must also prove it is an AppImage of this app: an ELF
/// carrying the AppImage type-2 marker, or the very file the
/// OS says is running. A stale or hostile `APPIMAGE` must not
/// get to decide which file an update overwrites; anything
/// else falls back to the executable path.
#[must_use]
pub fn install_location() -> (PathBuf, InstallKind) {
    let path = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty() && p.is_file() && is_own_appimage(p))
        .or_else(|| std::env::current_exe().ok())
        .unwrap_or_else(|| PathBuf::from("whatNext"));
    let kind = core::update::classify_install_path(&path);
    (path, kind)
}

/// Whether `path` is plausibly this app's own AppImage: the
/// running executable itself, or an ELF file carrying the
/// AppImage type-2 marker (`AI\x02` at offset 8). Anything
/// else (another program's binary, a script, a random file)
/// is not a swap target this app may overwrite.
fn is_own_appimage(path: &Path) -> bool {
    if let Ok(exe) = std::env::current_exe() {
        if let (Ok(a), Ok(b)) = (std::fs::canonicalize(path), std::fs::canonicalize(&exe)) {
            if a == b {
                return true;
            }
        }
    }
    let Ok(mut f) = std::fs::File::open(path) else { return false };
    let mut head = [0u8; 16];
    if f.read_exact(&mut head).is_err() {
        return false;
    }
    head[0..4] == [0x7f, b'E', b'L', b'F'] && head[8..11] == [0x41, 0x49, 0x02]
}

/// Removes the `.old` backup a previous successful swap left
/// next to the binary. Called once at startup; failure is
/// silent because the backup doubles as a manual rollback
/// copy.
pub fn cleanup_stale_backup() {
    let (path, _) = install_location();
    let backup = core::update::backup_path_for(&path);
    if backup.exists() {
        let _ = std::fs::remove_file(backup);
    }
}

/// True when the staged update target is the Windows
/// installer, which the finish action launches (and then
/// exits) rather than a swapped-in binary to restart into.
/// Decided from the staged file name, the same name the
/// download was verified under.
#[must_use]
pub fn target_is_installer(target: Option<&Path>) -> bool {
    target
        .and_then(|path| path.file_name())
        .is_some_and(|name| core::update::is_installer_asset(&name.to_string_lossy()))
}

/// The sentence for a staged target that could not be started.
/// The two targets fail in opposite states: a swapped-in
/// binary is installed and only the restart failed, while an
/// installer that never spawned installed nothing and this
/// copy is still running, so Install now can simply be tried
/// again.
#[must_use]
pub fn launch_failure_message(target: &Path) -> &'static str {
    if target_is_installer(Some(target)) {
        "The installer could not be started, so nothing was installed. \
         whatNext is still running; please try Install now again."
    } else {
        "The update is installed, but the new copy could not be started. \
         Please reopen whatNext yourself."
    }
}

/// The offered version when `release` is newer than the
/// running build, else `None`. An unparseable own version
/// refuses the comparison: nothing is offered on a guess, the
/// egui rule.
#[must_use]
pub fn offered_version(release: &ReleaseInfo, current: &str) -> Option<String> {
    let current = core::update::Version::parse(current)?;
    release.version.is_newer_than(&current).then(|| release.version.to_string())
}

/// Live download progress, shared between the download worker
/// (which records each chunk) and the shell (which folds it
/// into the platform state on a timer). Byte counters only;
/// the fraction rule lives in the platform module.
#[derive(Debug, Default)]
pub struct UpdateProgress {
    received: AtomicU64,
}

impl UpdateProgress {
    /// Records the bytes received so far (the worker's running
    /// total, stored after each written chunk).
    fn record(&self, received: u64) {
        self.received.store(received, Ordering::Relaxed);
    }

    /// The bytes received so far.
    #[must_use]
    pub fn received(&self) -> u64 {
        self.received.load(Ordering::Relaxed)
    }
}

/// Turns a transport failure into a typed failure with a
/// sentence a person can act on.
fn network_failure(e: &ureq::Error) -> UpdateFailure {
    let message = match e {
        ureq::Error::Timeout(_) => {
            "The update server took too long to answer. Check your connection and try again."
                .to_owned()
        }
        ureq::Error::StatusCode(code) => {
            format!(
                "GitHub could not complete that request (error {code}). Please try again later."
            )
        }
        _ => "Could not reach GitHub. Check your internet connection and try again.".to_owned(),
    };
    UpdateFailure::new(UpdateErrorKind::Network, message)
}

/// A core update error as the platform failure the dialog
/// speaks, keeping the kind distinct per cause.
fn failure_from(e: UpdateError) -> UpdateFailure {
    match e {
        UpdateError::BadReleaseData => UpdateFailure::new(
            UpdateErrorKind::BadReleaseData,
            "The update answer could not be read. Please try again.",
        ),
        UpdateError::UntrustedAssetUrl => UpdateFailure::new(
            UpdateErrorKind::UntrustedAsset,
            "That release points at a download address whatNext does not trust, \
             so nothing was downloaded.",
        ),
        UpdateError::ChecksumMismatch { .. } => UpdateFailure::new(
            UpdateErrorKind::Checksum,
            "The downloaded file did not match the published checksum, \
             so it was deleted and nothing was changed.",
        ),
        UpdateError::BadChecksumFile => UpdateFailure::new(
            UpdateErrorKind::BadChecksumFile,
            "The checksum file could not be read, so nothing was changed.",
        ),
        UpdateError::NoAssetForPlatform => UpdateFailure::new(
            UpdateErrorKind::NoAsset,
            "There is no download for this kind of computer on the release page.",
        ),
        UpdateError::SizeMismatch { .. } => UpdateFailure::new(
            UpdateErrorKind::Size,
            "The download did not match the size published for it, so nothing was changed.",
        ),
        UpdateError::Io(_) => UpdateFailure::new(
            UpdateErrorKind::Io,
            "A file operation failed, so nothing was changed.",
        ),
    }
}

/// A short-lived HTTP agent with update-friendly timeouts.
/// HTTPS only, so a plaintext `http://` asset URL (or a
/// redirect down to one) is refused by the transport itself,
/// on top of the URL validation in `core::update`.
fn http_agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .https_only(true)
        .user_agent(concat!("whatNext/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent()
}

/// Largest `SHA256SUMS` body the updater will read. The real
/// file lists a handful of assets and is about a kilobyte;
/// 64 KiB is generous headroom, and anything larger is
/// refused instead of being buffered whole.
const MAX_SHA256SUMS_BYTES: u64 = 64 * 1024;
/// Cap for the latest-release answer. The release document is
/// a few tens of kilobytes; the cap keeps a broken or hostile
/// endpoint from making the check buffer an unbounded body,
/// matching the checksum fetch below.
const MAX_RELEASE_BYTES: u64 = 1024 * 1024;

/// One update check, blocking; the caller runs it off the UI
/// thread. The egui worker's shape: HTTPS only, a 30 second
/// budget, a capped answer, parsed by the shared
/// `core::update` release parser.
pub fn check_latest_release_blocking() -> Result<ReleaseInfo, UpdateFailure> {
    let agent = http_agent(Duration::from_secs(30));
    let mut response = agent.get(&latest_release_url()).call().map_err(|e| network_failure(&e))?;
    let body = response
        .body_mut()
        .with_config()
        .limit(MAX_RELEASE_BYTES)
        .read_to_string()
        .map_err(|_| failure_from(UpdateError::BadReleaseData))?;
    ReleaseInfo::parse(&body).map_err(failure_from)
}

/// Runs one blocking worker body behind a panic guard: a
/// worker panic reports as a typed stopped failure, never
/// strands the phase it was settling or takes the app down,
/// the egui worker rule for both the check and the download.
fn guard_worker<T>(
    work: impl FnOnce() -> Result<T, UpdateFailure>,
    stopped: &'static str,
) -> Result<T, UpdateFailure> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
        .unwrap_or_else(|_| Err(UpdateFailure::new(UpdateErrorKind::WorkerStopped, stopped)))
}

/// One update check, panic-guarded; the shell runs it on the
/// background executor.
pub fn check_latest_release() -> Result<ReleaseInfo, UpdateFailure> {
    guard_worker(
        check_latest_release_blocking,
        "The update check stopped unexpectedly. Please try again.",
    )
}

/// The three assets a download needs, selected from a release
/// before any byte moves: this platform's binary (or the
/// Windows installer), the checksums, and their signature. A
/// release missing any of them is refused here with its own
/// kind, so the shell can fail the offer honestly instead of
/// starting a download that can never verify.
#[derive(Debug)]
pub struct DownloadPlan {
    /// The asset for this OS and architecture.
    pub asset: ReleaseAsset,
    /// The `SHA256SUMS` asset.
    pub sums_asset: ReleaseAsset,
    /// The `SHA256SUMS.sig` asset.
    pub sig_asset: ReleaseAsset,
}

/// Selects the download plan for an OS/architecture pair from
/// a release, or the typed refusal when the release cannot
/// serve this platform verifiably.
pub fn download_plan(
    release: &ReleaseInfo,
    os: &str,
    arch: &str,
) -> Result<DownloadPlan, UpdateFailure> {
    let asset = release
        .asset_for(os, arch)
        .cloned()
        .ok_or_else(|| failure_from(UpdateError::NoAssetForPlatform))?;
    let sums_asset = release.asset(core::update::SHA256SUMS_ASSET).cloned().ok_or_else(|| {
        UpdateFailure::new(
            UpdateErrorKind::BadChecksumFile,
            "That release has no checksum file, so the download cannot be verified.",
        )
    })?;
    let sig_asset =
        release.asset(core::update::SHA256SUMS_SIG_ASSET).cloned().ok_or_else(|| {
            UpdateFailure::new(
                UpdateErrorKind::SignatureInvalid,
                "That release is not signed, so the update cannot be trusted.",
            )
        })?;
    Ok(DownloadPlan { asset, sums_asset, sig_asset })
}

/// Fetches one small release text asset (the checksums or
/// their signature). The two map their failures differently:
/// a signature that cannot be fetched or read is a signature
/// failure, not a checksum failure, so the user is told which
/// of the two artifacts actually went wrong. Verification
/// itself is unaffected either way (fail-closed).
fn fetch_small_text(
    agent: &ureq::Agent,
    asset: &ReleaseAsset,
    is_signature: bool,
) -> Result<String, UpdateFailure> {
    let (read_failure, oversize_failure) = if is_signature {
        (
            UpdateFailure::new(
                UpdateErrorKind::SignatureInvalid,
                "The checksum signature could not be read, so the update was refused.",
            ),
            UpdateFailure::new(
                UpdateErrorKind::SignatureInvalid,
                "The checksum signature was unexpectedly large, so the update was refused.",
            ),
        )
    } else {
        (
            failure_from(UpdateError::BadChecksumFile),
            UpdateFailure::new(
                UpdateErrorKind::BadChecksumFile,
                "The checksum file was unexpectedly large, so nothing was changed.",
            ),
        )
    };
    let mut resp = agent.get(&asset.url).call().map_err(|e| network_failure(&e))?;
    let mut bytes = Vec::new();
    resp.body_mut()
        .as_reader()
        .take(MAX_SHA256SUMS_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| read_failure.clone())?;
    if bytes.len() as u64 > MAX_SHA256SUMS_BYTES {
        return Err(oversize_failure);
    }
    String::from_utf8(bytes).map_err(|_| read_failure)
}

/// Streams the binary asset to `part_path`, enforcing the
/// size the release declared for it: the copy aborts the
/// moment more bytes arrive than declared, and afterwards
/// the total must match the declared size exactly. Each
/// written chunk is recorded on `progress`.
fn download_asset(
    agent: &ureq::Agent,
    asset: &ReleaseAsset,
    part_path: &Path,
    progress: &UpdateProgress,
) -> Result<(), UpdateFailure> {
    if asset.size == 0 {
        return Err(UpdateFailure::new(
            UpdateErrorKind::Size,
            "The release does not say how large this download should be, \
             so it cannot be checked safely. Nothing was changed.",
        ));
    }
    let mut resp = agent.get(&asset.url).call().map_err(|e| network_failure(&e))?;
    let mut file = std::fs::File::create(part_path).map_err(|_| {
        UpdateFailure::new(
            UpdateErrorKind::Io,
            "The download could not be saved, so nothing was changed.",
        )
    })?;
    // The staged binary is owner-only on Unix while it waits
    // for its checksum verdict (the swap sets the executable
    // bit on the installed copy itself).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
    }
    let mut reader = resp.body_mut().as_reader();
    let mut buf = [0u8; 64 * 1024];
    let mut received: u64 = 0;
    loop {
        let n = reader.read(&mut buf).map_err(|_| {
            UpdateFailure::new(
                UpdateErrorKind::Network,
                "The download was interrupted, so nothing was changed.",
            )
        })?;
        if n == 0 {
            break;
        }
        received = received.saturating_add(n as u64);
        if received > asset.size {
            return Err(failure_from(UpdateError::SizeMismatch {
                expected: asset.size,
                actual: received,
            }));
        }
        file.write_all(&buf[..n]).map_err(|_| {
            UpdateFailure::new(
                UpdateErrorKind::Io,
                "The download could not be saved, so nothing was changed.",
            )
        })?;
        progress.record(received);
    }
    if received != asset.size {
        return Err(failure_from(UpdateError::SizeMismatch {
            expected: asset.size,
            actual: received,
        }));
    }
    Ok(())
}

/// Verifies a staged download against its expected hash and
/// stages it. A mismatch deletes the staged file and keeps
/// its own typed kind (possible tampering), distinct from a
/// read failure (broken local file). Only a verified file
/// reaches [`stage_verified`], so nothing unverified ever
/// touches the running binary.
fn verify_and_stage(
    asset_name: &str,
    staged_path: PathBuf,
    expected: &str,
    target: PathBuf,
) -> Result<PathBuf, UpdateFailure> {
    let actual = core::update::sha256_file(&staged_path).map_err(failure_from)?;
    if actual != expected {
        let _ = std::fs::remove_file(&staged_path);
        return Err(failure_from(UpdateError::ChecksumMismatch {
            expected: expected.to_owned(),
            actual,
        }));
    }
    stage_verified(asset_name, staged_path, target, |target, staged| {
        core::update::swap_binary(target, staged).map_err(|e| match e {
            UpdateError::Io(_) => UpdateFailure::new(
                UpdateErrorKind::Io,
                "The new version could not be put in place. Your current version is unchanged.",
            ),
            other => failure_from(other),
        })?;
        Ok(target.to_path_buf())
    })
}

/// Stages a verified download. The Windows installer stays
/// where it was verified and is returned as the launch
/// target; it is never swapped in, which would replace the
/// app with its own installer. A raw binary swaps into place
/// through `swap` (the core swap, which restores the old
/// binary if it fails) and the installed path is the launch
/// target. The swap is a parameter so the no-swap rule for
/// the installer is pinned by a test, not by reading this
/// branch.
fn stage_verified(
    asset_name: &str,
    staged_path: PathBuf,
    target: PathBuf,
    swap: impl FnOnce(&Path, &Path) -> Result<PathBuf, UpdateFailure>,
) -> Result<PathBuf, UpdateFailure> {
    if core::update::is_installer_asset(asset_name) {
        return Ok(staged_path);
    }
    swap(&target, &staged_path)
}

/// The download worker body, blocking: download the
/// checksums, verify their signature, download the asset,
/// verify it, then stage it. A raw binary is swapped into
/// place; the Windows installer is never swapped in, it is
/// returned staged so the finish action can launch it. Every
/// failure returns a typed [`UpdateFailure`] and leaves the
/// running binary untouched. Only ever runs after the user
/// clicks Update now on a portable install; the install kind
/// is re-checked here so a system package can never be
/// overwritten by accident.
pub fn download_verify_stage(
    plan: &DownloadPlan,
    progress: &UpdateProgress,
) -> Result<PathBuf, UpdateFailure> {
    let (target, kind) = install_location();
    if kind == InstallKind::SystemPackage {
        return Err(UpdateFailure::new(
            UpdateErrorKind::SystemPackage,
            "This copy was installed by your system, so it has to be updated from the release page.",
        ));
    }
    let agent = http_agent(Duration::from_secs(600));
    // 1. The checksums for this exact release, and their
    // signature. The signature is verified against the
    // embedded release key before the checksums are trusted
    // with anything: checksums fetched from the same origin
    // as the binary only prove the download was not
    // corrupted, never who published it.
    let sums_text = fetch_small_text(&agent, &plan.sums_asset, false)?;
    let sig_text = fetch_small_text(&agent, &plan.sig_asset, true)?;
    if !core::update::verify_sums_signature(sums_text.as_bytes(), &sig_text) {
        return Err(UpdateFailure::new(
            UpdateErrorKind::SignatureInvalid,
            "The checksum file's signature does not match the release key, \
             so the update was refused.",
        ));
    }
    let sums = core::update::parse_sha256sums(&sums_text);
    let expected = core::update::expected_hash(&sums, &plan.asset.name)
        .ok_or_else(|| {
            UpdateFailure::new(
                UpdateErrorKind::BadChecksumFile,
                "The checksum file does not list this download, so nothing was changed.",
            )
        })?
        .to_owned();
    // 2. The binary itself, into the updates folder in the
    // data dir, the same folder the egui updater stages in.
    let dir = backend::data_dir().join("updates");
    std::fs::create_dir_all(&dir).map_err(|_| {
        UpdateFailure::new(
            UpdateErrorKind::Io,
            "whatNext could not create its updates folder, so nothing was changed.",
        )
    })?;
    let part_path = dir.join(format!("{}.part", plan.asset.name));
    let staged_path = dir.join(&plan.asset.name);
    if let Err(e) = download_asset(&agent, &plan.asset, &part_path, progress) {
        let _ = std::fs::remove_file(&part_path);
        return Err(e);
    }
    std::fs::rename(&part_path, &staged_path).map_err(|_| {
        UpdateFailure::new(
            UpdateErrorKind::Io,
            "The download could not be saved, so nothing was changed.",
        )
    })?;
    // 3. Verify before anything near the running binary
    // happens, then stage (see verify_and_stage).
    verify_and_stage(&plan.asset.name, staged_path, &expected, target)
}

/// The download worker, panic-guarded like the check; the
/// shell runs it on the background executor.
pub fn download_verify_stage_guarded(
    plan: &DownloadPlan,
    progress: &UpdateProgress,
) -> Result<PathBuf, UpdateFailure> {
    guard_worker(
        || download_verify_stage(plan, progress),
        "The update download stopped unexpectedly. Please try again.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release_with_assets(names: &[&str]) -> ReleaseInfo {
        let assets: Vec<String> = names
            .iter()
            .map(|name| {
                format!(
                    r#"{{"name":"{name}","browser_download_url":"https://github.com/t3z4/whatNext/releases/download/v9.9.9/{name}","size":123}}"#
                )
            })
            .collect();
        let json = format!(
            r#"{{"tag_name":"v9.9.9","name":"whatNext 9.9.9","body":"notes","assets":[{}]}}"#,
            assets.join(",")
        );
        ReleaseInfo::parse(&json).expect("fixture release parses")
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir()
            .join(format!("whatnext-gpui-update-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn plan_selects_the_platform_asset_and_refuses_unverifiable_releases() {
        let full = release_with_assets(&[
            "whatNext-linux-x86_64",
            "whatNext-linux-arm64",
            "whatNext-macos-arm64",
            "whatNext-Setup.exe",
            "SHA256SUMS",
            "SHA256SUMS.sig",
        ]);
        for (os, arch, want) in [
            ("linux", "x86_64", "whatNext-linux-x86_64"),
            ("linux", "aarch64", "whatNext-linux-arm64"),
            ("macos", "aarch64", "whatNext-macos-arm64"),
            ("windows", "x86_64", "whatNext-Setup.exe"),
        ] {
            let plan = download_plan(&full, os, arch).expect("plan");
            assert_eq!(plan.asset.name, want, "{os}/{arch}");
            assert_eq!(plan.sums_asset.name, "SHA256SUMS");
            assert_eq!(plan.sig_asset.name, "SHA256SUMS.sig");
        }
        // Platforms with no published download refuse typed.
        for (os, arch) in [("macos", "x86_64"), ("windows", "aarch64"), ("freebsd", "x86_64")] {
            let err = download_plan(&full, os, arch).unwrap_err();
            assert_eq!(err.kind, UpdateErrorKind::NoAsset, "{os}/{arch}");
        }
        // No checksums, or no signature: refused before any
        // download, each with its own kind.
        let no_sums = release_with_assets(&["whatNext-linux-x86_64", "SHA256SUMS.sig"]);
        assert_eq!(
            download_plan(&no_sums, "linux", "x86_64").unwrap_err().kind,
            UpdateErrorKind::BadChecksumFile
        );
        let unsigned = release_with_assets(&["whatNext-linux-x86_64", "SHA256SUMS"]);
        assert_eq!(
            download_plan(&unsigned, "linux", "x86_64").unwrap_err().kind,
            UpdateErrorKind::SignatureInvalid
        );
    }

    #[test]
    fn verify_and_stage_swaps_only_a_matching_binary() {
        let dir = temp_dir("swap");
        let target = dir.join("whatNext");
        std::fs::write(&target, b"old binary").expect("target");
        let staged = dir.join("whatNext-linux-x86_64");
        std::fs::write(&staged, b"new binary").expect("staged");
        let expected = core::update::sha256_hex(b"new binary");
        let launched = verify_and_stage("whatNext-linux-x86_64", staged, &expected, target.clone())
            .expect("verified swap");
        assert_eq!(launched, target);
        assert_eq!(std::fs::read(&target).expect("read"), b"new binary");
        assert_eq!(
            std::fs::read(core::update::backup_path_for(&target)).expect("backup"),
            b"old binary"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn checksum_mismatch_deletes_the_staged_file_and_touches_nothing() {
        let dir = temp_dir("mismatch");
        let target = dir.join("whatNext");
        std::fs::write(&target, b"old binary").expect("target");
        let staged = dir.join("whatNext-linux-x86_64");
        std::fs::write(&staged, b"tampered").expect("staged");
        let err = verify_and_stage(
            "whatNext-linux-x86_64",
            staged.clone(),
            &core::update::sha256_hex(b"the real release"),
            target.clone(),
        )
        .expect_err("mismatch refused");
        assert_eq!(err.kind, UpdateErrorKind::Checksum);
        assert!(!staged.exists(), "mismatched download is deleted");
        assert_eq!(std::fs::read(&target).expect("read"), b"old binary");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn installer_is_staged_never_swapped() {
        let dir = temp_dir("installer");
        let target = dir.join("whatNext.exe");
        std::fs::write(&target, b"running app").expect("target");
        let staged = dir.join("whatNext-Setup.exe");
        std::fs::write(&staged, b"installer bytes").expect("staged");
        let expected = core::update::sha256_hex(b"installer bytes");
        let launched =
            verify_and_stage("whatNext-Setup.exe", staged.clone(), &expected, target.clone())
                .expect("installer staged");
        assert_eq!(launched, staged);
        assert_eq!(std::fs::read(&target).expect("read"), b"running app");
        assert!(target_is_installer(Some(&launched)));
        assert!(!target_is_installer(Some(&target)));
        assert!(launch_failure_message(&launched).contains("nothing was installed"));
        assert!(launch_failure_message(&target).contains("update is installed"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_worker_panic_reports_as_stopped_not_a_stranded_phase() {
        let err = guard_worker::<()>(|| panic!("worker died"), "stopped").unwrap_err();
        assert_eq!(err.kind, UpdateErrorKind::WorkerStopped);
        assert_eq!(err.message, "stopped");
        assert_eq!(guard_worker(|| Ok(7), "stopped").expect("passthrough"), 7);
    }

    #[test]
    fn offered_version_refuses_an_unparseable_own_version() {
        let release = release_with_assets(&[]);
        assert_eq!(offered_version(&release, "0.2.0").as_deref(), Some("9.9.9"));
        assert_eq!(offered_version(&release, "9.9.9"), None);
        assert_eq!(offered_version(&release, "not-a-version"), None);
    }
}

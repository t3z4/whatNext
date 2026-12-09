//! In-app version check and one-click self-update.
//!
//! The app asks GitHub for the latest whatNext release, compares it
//! with its own version, and, only when the user clicks, downloads
//! the download for this platform, verifies it against the release's
//! published checksums, and swaps it in place of the running binary.
//! Windows is the exception: its only release asset is the per-user
//! installer, so the verified installer is launched instead of
//! swapped in, and the app exits so the installer can replace it.
//! All comparison, parsing, verification, and swap logic lives in
//! `core::update`; this module is the HTTP, threading, and UI glue.
//!
//! Copies installed by a system package manager (a `.deb` or `.rpm`
//! under a system prefix) are never overwritten: they show the
//! update and link to the release page instead, because replacing
//! them would need administrator rights the app does not have.
//!
//! Failures stay typed end to end: workers report an
//! [`UpdateFailure`] (a kind plus the human sentence), never a bare
//! string, so a checksum mismatch, a network failure, and "no
//! download for this platform" stay distinguishable in the UI state
//! and in any log line, instead of collapsing into one another.

use std::fmt;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::Duration;

use core::update::{InstallKind, ReleaseInfo, UpdateError, Version};

use crate::state::{now_unix, App, Notice, NoticeKind};

mod dialog;

/// GitHub API endpoint for the newest stable release.
fn latest_release_url() -> String {
    format!("https://api.github.com/repos/{}/releases/latest", core::crash::GITHUB_REPO)
}

/// Human-facing release page for manual downloads.
pub(crate) fn release_page_url() -> String {
    format!("https://github.com/{}/releases/latest", core::crash::GITHUB_REPO)
}

/// The version this build reports for itself. A build whose
/// embedded version does not parse is broken; it reports
/// `None` and the check refuses to run, instead of
/// falling back to 0.0.0, under which every release would
/// compare as newer and be offered.
pub(crate) fn current_version() -> Option<Version> {
    Version::parse(env!("CARGO_PKG_VERSION"))
}

/// Where this copy of the app lives, and whether the app may
/// replace it. An AppImage reports the image file through the
/// `APPIMAGE` variable (the running path itself is a read-only
/// mount); anything else uses the executable path.
///
/// The environment variable is only trusted when it names
/// a path that actually exists and is a file. A stale or hostile
/// `APPIMAGE` must not get to decide which file an update
/// overwrites; anything else falls back to the executable path.
///
/// Existence is not identity. The named file must also
/// prove it is an AppImage of this app: an ELF carrying the
/// AppImage type-2 marker, or the very file the OS says is
/// running. A stale variable pointing at another user-space
/// executable (which passes the existence check and would be
/// overwritten by a signed update) fails both tests and falls
/// back to the executable path.
pub(crate) fn install_location() -> (PathBuf, InstallKind) {
    let path = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty() && p.is_file() && is_own_appimage(p))
        .or_else(|| std::env::current_exe().ok())
        .unwrap_or_else(|| PathBuf::from("whatNext"));
    let kind = core::update::classify_install_path(&path);
    (path, kind)
}

/// True when the staged update target is the Windows installer,
/// which the finish action launches (and then exits) rather than
/// a swapped-in binary to restart into. Decided from the staged
/// file name, the same name the download was verified under.
pub(crate) fn target_is_installer(target: Option<&std::path::Path>) -> bool {
    target
        .and_then(|path| path.file_name())
        .is_some_and(|name| core::update::is_installer_asset(&name.to_string_lossy()))
}

/// The sentence for a staged target that could not be started.
/// The two targets fail in opposite states: a swapped-in binary
/// is installed and only the restart failed, while an installer
/// that never spawned installed nothing and this copy is still
/// running, so Install now can simply be tried again.
fn launch_failure_message(target: &std::path::Path) -> String {
    if target_is_installer(Some(target)) {
        crate::i18n::t("about_page.failure_installer_launch_failed")
    } else {
        crate::i18n::t("about_page.failure_restart_failed")
    }
}

/// Whether `path` is plausibly this app's own AppImage: the
/// running executable itself, or an ELF file carrying the
/// AppImage type-2 marker (`AI\x02` at offset 8). Anything else
/// (another program's binary, a script, a random file) is not a
/// swap target this app may overwrite.
fn is_own_appimage(path: &std::path::Path) -> bool {
    if let Ok(exe) = std::env::current_exe() {
        if let (Ok(a), Ok(b)) = (std::fs::canonicalize(path), std::fs::canonicalize(&exe)) {
            if a == b {
                return true;
            }
        }
    }
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(path) else { return false };
    let mut head = [0u8; 16];
    if f.read_exact(&mut head).is_err() {
        return false;
    }
    head[0..4] == [0x7f, b'E', b'L', b'F'] && head[8..11] == [0x41, 0x49, 0x02]
}

/// Removes the `.old` backup a previous successful swap left next
/// to the binary. Called once at startup; failure is silent because
/// the backup doubles as a manual rollback copy.
pub(crate) fn cleanup_stale_backup() {
    let (path, _) = install_location();
    let backup = core::update::backup_path_for(&path);
    if backup.exists() {
        let _ = std::fs::remove_file(backup);
    }
}

/// Which kind of update failure happened. The UI renders the human
/// sentence from the failure; the kind is what code (and logs) can
/// still tell apart afterwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UpdateErrorKind {
    /// The update server could not be reached or answered badly.
    Network,
    /// The release payload could not be understood.
    BadReleaseData,
    /// A release asset URL was not a trusted GitHub HTTPS address.
    UntrustedAssetUrl,
    /// The downloaded file's hash differs from the published one.
    ChecksumMismatch,
    /// The checksum file was missing, unusable, or incomplete.
    BadChecksumFile,
    /// The checksum file's signature did not verify against the
    /// release key, or the release carries no signature at all:
    /// the update is refused before anything downloads.
    SignatureInvalid,
    /// The release publishes no binary for this platform.
    NoAssetForPlatform,
    /// The download's size differs from the published size.
    SizeMismatch,
    /// This copy is owned by the system package manager.
    SystemPackage,
    /// A local file operation failed.
    Io,
    /// The worker stopped without reporting a result.
    WorkerStopped,
}

/// A typed update failure: the kind, kept for code and logs, plus
/// the sentence shown to the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UpdateFailure {
    /// What kind of failure this was.
    pub kind: UpdateErrorKind,
    /// The user-readable sentence for this failure.
    pub message: String,
}

impl UpdateFailure {
    fn new(kind: UpdateErrorKind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into() }
    }

    fn network(e: &ureq::Error) -> Self {
        Self::new(UpdateErrorKind::Network, friendly_net_error(e))
    }

    /// The sentence the user sees for this failure.
    pub(crate) fn user_message(&self) -> String {
        self.message.clone()
    }
}

impl fmt::Display for UpdateFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl From<UpdateError> for UpdateFailure {
    fn from(e: UpdateError) -> Self {
        match e {
            UpdateError::BadReleaseData => Self::new(
                UpdateErrorKind::BadReleaseData,
                crate::i18n::t("about_page.failure_bad_release_data"),
            ),
            UpdateError::UntrustedAssetUrl => Self::new(
                UpdateErrorKind::UntrustedAssetUrl,
                crate::i18n::t("about_page.failure_untrusted_asset"),
            ),
            UpdateError::ChecksumMismatch { .. } => Self::new(
                UpdateErrorKind::ChecksumMismatch,
                crate::i18n::t("about_page.failure_checksum_mismatch"),
            ),
            UpdateError::BadChecksumFile => Self::new(
                UpdateErrorKind::BadChecksumFile,
                crate::i18n::t("about_page.failure_checksum_unreadable"),
            ),
            UpdateError::NoAssetForPlatform => Self::new(
                UpdateErrorKind::NoAssetForPlatform,
                crate::i18n::t("about_page.failure_no_asset"),
            ),
            UpdateError::SizeMismatch { .. } => Self::new(
                UpdateErrorKind::SizeMismatch,
                crate::i18n::t("about_page.failure_size_mismatch"),
            ),
            UpdateError::Io(_) => {
                Self::new(UpdateErrorKind::Io, crate::i18n::t("about_page.failure_file_operation"))
            }
        }
    }
}

/// What the updater is doing right now, mirrored in Settings > About.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UpdatePhase {
    /// Nothing checked yet in this session.
    Idle,
    /// A check is running on a worker thread.
    Checking,
    /// The newest release is the one already running.
    UpToDate,
    /// A newer release exists and can be offered.
    Available,
    /// Downloading and verifying the new binary.
    Downloading,
    /// The download is verified and staged; finishing launches
    /// the staged binary (or, on Windows, the staged installer).
    Ready,
    /// The last step failed; the failure keeps its kind and its
    /// user-readable message.
    Failed(UpdateFailure),
}

/// What a click on the rail update button does, decided from
/// the phase alone so the rule is testable without a UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UpdateClick {
    /// Open the dialog: a standing offer or staged restart
    /// needs a decision, and only those two ever open it.
    ShowDialog,
    /// Start a background manual check and report by toast:
    /// nothing stands, the last word was "up to date", or
    /// the last attempt did not complete and the click is
    /// the retry. No modal ever rides a check.
    CheckInBackground,
    /// Work is already running in the background; the click
    /// answers with a busy toast and nothing else changes.
    ReportBusy,
}

/// The rail click rule: decisions open the dialog, checks
/// run in the background, running work reports busy.
pub(crate) fn update_click(phase: &UpdatePhase) -> UpdateClick {
    match phase {
        UpdatePhase::Idle | UpdatePhase::UpToDate | UpdatePhase::Failed(_) => {
            UpdateClick::CheckInBackground
        }
        UpdatePhase::Checking | UpdatePhase::Downloading => UpdateClick::ReportBusy,
        UpdatePhase::Available | UpdatePhase::Ready => UpdateClick::ShowDialog,
    }
}

/// Live download progress, shared between the download worker
/// (which records each chunk) and the UI (which reads it every
/// frame). Byte counters only; the fraction rule lives in
/// [`progress_fraction`] so it is testable without the atomics.
#[derive(Debug)]
pub(crate) struct UpdateProgress {
    received: std::sync::atomic::AtomicU64,
    total: std::sync::atomic::AtomicU64,
}

impl UpdateProgress {
    /// A fresh counter for a download of `total` bytes.
    pub(crate) fn new(total: u64) -> Self {
        Self::with(0, total)
    }

    /// A counter pre-set to `received` of `total` bytes (the
    /// QA rig's staged download state).
    pub(crate) fn with(received: u64, total: u64) -> Self {
        Self {
            received: std::sync::atomic::AtomicU64::new(received),
            total: std::sync::atomic::AtomicU64::new(total),
        }
    }

    /// Records the bytes received so far (the worker's running
    /// total, stored after each written chunk).
    pub(crate) fn record(&self, received: u64) {
        self.received.store(received, std::sync::atomic::Ordering::Relaxed);
    }

    /// The current (received, total) pair.
    pub(crate) fn snapshot(&self) -> (u64, u64) {
        (
            self.received.load(std::sync::atomic::Ordering::Relaxed),
            self.total.load(std::sync::atomic::Ordering::Relaxed),
        )
    }

    /// The current progress as a fraction, per
    /// [`progress_fraction`].
    #[allow(dead_code)]
    pub(crate) fn fraction(&self) -> Option<f32> {
        let (received, total) = self.snapshot();
        progress_fraction(received, total)
    }
}

/// Download progress as a 0.0..=1.0 fraction, or `None` when
/// the total is unknown (the spinner speaks instead of a bar
/// that would sit at zero). An overrun clamps to full: the
/// counters are advisory UI state, never a verdict.
pub(crate) fn progress_fraction(received: u64, total: u64) -> Option<f32> {
    if total == 0 {
        return None;
    }
    Some(((received as f64 / total as f64).min(1.0)) as f32)
}

/// The background download toast's text for a progress
/// snapshot: a percent while the total is known, the plain
/// line before the first chunk lands. The dialog closed
/// when the download started, so this toast is the only
/// progress surface; the poll refreshes it as the percent
/// moves.
pub(crate) fn download_toast_text(received: u64, total: u64) -> String {
    match progress_fraction(received, total) {
        Some(frac) => crate::i18n::tf(
            "about_page.dialog_downloading",
            "percent",
            &((frac * 100.0).round() as u32).to_string(),
        ),
        None => crate::i18n::t("about_page.dialog_downloading_unknown"),
    }
}

/// Messages from the update worker threads.
pub(crate) enum UpdateMsg {
    /// A version check finished.
    Checked(Result<ReleaseInfo, UpdateFailure>),
    /// A download and verification finished, and the swap too
    /// where one applies; the payload is the path to launch.
    Downloaded(Result<PathBuf, UpdateFailure>),
}

/// Turns a transport failure into a sentence a person can act on.
fn friendly_net_error(e: &ureq::Error) -> String {
    match e {
        ureq::Error::Timeout(_) => crate::i18n::t("about_page.failure_net_timeout"),
        ureq::Error::StatusCode(code) => {
            crate::i18n::tf("about_page.failure_net_status", "code", &code.to_string())
        }
        _ => crate::i18n::t("about_page.failure_net_unreachable"),
    }
}

/// A short-lived HTTP agent with update-friendly timeouts.
/// HTTPS only, so a plaintext `http://` asset URL (or a
/// redirect down to one) is refused by the transport itself, on
/// top of the URL validation in `core::update`.
fn http_agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .https_only(true)
        .user_agent(concat!("whatNext/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent()
}

/// Largest `SHA256SUMS` body the updater will read. The
/// real file lists a handful of assets and is about a kilobyte;
/// 64 KiB is generous headroom, and anything larger is refused
/// instead of being buffered whole.
const MAX_SHA256SUMS_BYTES: u64 = 64 * 1024;
/// Cap for the latest-release answer. The release document
/// is a few tens of kilobytes; the cap keeps a broken or
/// hostile endpoint from making the check buffer an
/// unbounded body, matching the checksum fetch below.
const MAX_RELEASE_BYTES: u64 = 1024 * 1024;

impl App {
    /// True when the Settings list should show the update dot on
    /// the About row.
    pub(crate) fn update_available(&self) -> bool {
        matches!(self.services.update.phase, UpdatePhase::Available | UpdatePhase::Ready)
    }

    /// Records a successful version check: the
    /// daily-check timestamp is stamped only when a check
    /// completes successfully, so a failed check (silent or
    /// manual) does not suppress the next auto-check for 24
    /// hours.
    fn note_update_check_completed(&mut self) {
        self.services.update.last_check = now_unix();
        let _ = self.persist_settings();
    }

    /// Starts a version check on a worker thread. `manual` checks
    /// surface failures in About; silent startup failures just reset
    /// to idle, nobody needs an error for a check they never asked
    /// for.
    pub(crate) fn start_update_check(&mut self, ctx: &egui::Context, manual: bool) {
        if self.services.update.rx.is_some() {
            return;
        }
        self.services.update.phase = UpdatePhase::Checking;
        self.services.update.manual = manual;
        self.services.update.worker_started = Some(std::time::Instant::now());
        if manual {
            self.shell.notice = Some(Notice::busy(crate::i18n::t("about_page.status_checking")));
        }
        let (tx, rx) = std::sync::mpsc::channel::<UpdateMsg>();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("whatNext-update-check".to_owned())
            .spawn(move || {
                // A worker panic must report as a failed
                // check, never take the app down with it.
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let agent = http_agent(Duration::from_secs(30));
                    agent
                        .get(&latest_release_url())
                        .call()
                        .map_err(|e| UpdateFailure::network(&e))
                        .and_then(|mut resp| {
                            resp.body_mut()
                                .with_config()
                                .limit(MAX_RELEASE_BYTES)
                                .read_to_string()
                                .map_err(|_| UpdateFailure::from(UpdateError::BadReleaseData))
                        })
                        .and_then(|text| ReleaseInfo::parse(&text).map_err(UpdateFailure::from))
                }))
                .unwrap_or_else(|_| {
                    Err(UpdateFailure::new(
                        UpdateErrorKind::WorkerStopped,
                        crate::i18n::t("about_page.failure_check_stopped"),
                    ))
                });
                let _ = tx.send(UpdateMsg::Checked(result));
                ctx.request_repaint();
            })
            .ok();
        self.services.update.rx = Some(rx);
    }

    /// Downloads this platform's release asset, verifies it
    /// against the release checksums, and stages it: swapped into
    /// place, or held as the installer to launch on Windows. Only
    /// ever runs after the user clicks Update now on a portable
    /// install; the thread re-checks the install kind itself so a
    /// system package can never be overwritten by accident.
    pub(crate) fn start_update_download(&mut self, ctx: &egui::Context) {
        if self.services.update.rx.is_some() {
            return;
        }
        let Some(release) = self.services.update.release.clone() else {
            return;
        };
        let Some(asset) = release.asset_for(std::env::consts::OS, std::env::consts::ARCH).cloned()
        else {
            self.services.update.phase =
                UpdatePhase::Failed(UpdateFailure::from(UpdateError::NoAssetForPlatform));
            return;
        };
        let Some(sums_asset) = release.asset(core::update::SHA256SUMS_ASSET).cloned() else {
            self.services.update.phase = UpdatePhase::Failed(UpdateFailure::new(
                UpdateErrorKind::BadChecksumFile,
                crate::i18n::t("about_page.failure_no_checksum_file"),
            ));
            return;
        };
        let Some(sig_asset) = release.asset(core::update::SHA256SUMS_SIG_ASSET).cloned() else {
            self.services.update.phase = UpdatePhase::Failed(UpdateFailure::new(
                UpdateErrorKind::SignatureInvalid,
                crate::i18n::t("about_page.failure_unsigned_release"),
            ));
            return;
        };
        self.services.update.phase = UpdatePhase::Downloading;
        self.services.update.dialog_open = false;
        self.services.update.worker_started = Some(std::time::Instant::now());
        let toast = download_toast_text(0, 0);
        self.services.update.download_toast = Some(toast.clone());
        self.shell.notice = Some(Notice::busy(toast));
        let progress = std::sync::Arc::new(UpdateProgress::new(asset.size));
        self.services.update.progress = Some(progress.clone());
        let (tx, rx) = std::sync::mpsc::channel::<UpdateMsg>();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("whatNext-update-download".to_owned())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    download_verify_stage(&asset, &sums_asset, &sig_asset, &progress)
                }))
                .unwrap_or_else(|_| {
                    Err(UpdateFailure::new(
                        UpdateErrorKind::WorkerStopped,
                        crate::i18n::t("about_page.failure_download_stopped"),
                    ))
                });
                let _ = tx.send(UpdateMsg::Downloaded(result));
                ctx.request_repaint();
            })
            .ok();
        self.services.update.rx = Some(rx);
    }

    /// Per-frame updater housekeeping: the once-a-day silent check
    /// on startup, and draining worker results.
    pub(crate) fn poll_update(&mut self, ctx: &egui::Context) {
        if !self.services.update.startup_done {
            self.services.update.startup_done = true;
            if auto_check_due(
                self.services.update.auto_check,
                self.services.update.last_check,
                now_unix(),
            ) {
                self.start_update_check(ctx, false);
            }
        }
        // The download runs behind a toast, so its percent
        // rides the toast: refresh the text as it moves,
        // but only while the toast this download raised
        // still stands. A notice another action raised in
        // the meantime is never clobbered.
        if self.services.update.phase == UpdatePhase::Downloading {
            if let Some(progress) = &self.services.update.progress {
                let (received, total) = progress.snapshot();
                let toast = download_toast_text(received, total);
                let standing = self.shell.notice.as_ref().is_some_and(|notice| {
                    notice.kind == NoticeKind::Busy
                        && self.services.update.download_toast.as_deref()
                            == Some(notice.text.as_str())
                });
                if standing && self.services.update.download_toast.as_deref() != Some(&toast) {
                    self.services.update.download_toast = Some(toast.clone());
                    self.shell.notice = Some(Notice::busy(toast));
                }
            }
        }
        // Watchdog: a check worker that outlives its
        // transport timeout plus slack is abandoned. The
        // phase resolves and the busy toast is replaced, so
        // the updater can never strand the UI in Checking.
        if self.services.update.phase == UpdatePhase::Checking
            && self
                .services
                .update
                .worker_started
                .is_some_and(|started| started.elapsed() > Duration::from_secs(40))
        {
            self.services.update.rx = None;
            self.services.update.worker_started = None;
            if self.services.update.manual {
                let failure = UpdateFailure::new(
                    UpdateErrorKind::WorkerStopped,
                    crate::i18n::t("about_page.failure_check_stopped"),
                );
                self.shell.notice = Some(Notice::error(failure.user_message()));
                self.services.update.phase = UpdatePhase::Failed(failure);
            } else {
                self.services.update.phase = UpdatePhase::Idle;
            }
            return;
        }
        let Some(rx) = &self.services.update.rx else {
            return;
        };
        let msg = match rx.try_recv() {
            Ok(msg) => msg,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                // A worker that died without reporting (spawn
                // failure, panic) must never strand the UI. Any
                // non-terminal phase becomes a failure the user can
                // retry, except a silent check, which just resets.
                self.services.update.rx = None;
                self.services.update.worker_started = None;
                match self.services.update.phase {
                    UpdatePhase::Checking => {
                        // A dead worker is a failed check: no
                        // stamp, so the next auto-check
                        // is not suppressed for a day.
                        if self.services.update.manual {
                            self.services.update.phase = UpdatePhase::Failed(UpdateFailure::new(
                                UpdateErrorKind::WorkerStopped,
                                crate::i18n::t("about_page.failure_check_stopped"),
                            ));
                        } else {
                            self.services.update.phase = UpdatePhase::Idle;
                        }
                    }
                    UpdatePhase::Downloading => {
                        self.services.update.progress = None;
                        self.services.update.download_toast = None;
                        self.services.update.phase = UpdatePhase::Failed(UpdateFailure::new(
                            UpdateErrorKind::WorkerStopped,
                            crate::i18n::t("about_page.failure_download_stopped"),
                        ));
                    }
                    _ => {}
                }
                return;
            }
        };
        self.services.update.rx = None;
        self.services.update.worker_started = None;
        match msg {
            UpdateMsg::Checked(result) => {
                // Stamp on success only, so a
                // failed check does not suppress retries for
                // the next 24 hours.
                if result.is_ok() {
                    self.note_update_check_completed();
                }
                match result {
                    Ok(release) => {
                        // An unparseable own version refuses
                        // the comparison: nothing is
                        // offered on a guess.
                        if current_version().is_some_and(|v| release.version.is_newer_than(&v)) {
                            self.services.update.release = Some(release);
                            self.services.update.phase = UpdatePhase::Available;
                            if self.services.update.manual {
                                self.services.update.dialog_open = true;
                            }
                        } else {
                            self.services.update.release = None;
                            self.services.update.phase = UpdatePhase::UpToDate;
                            if self.services.update.manual {
                                self.shell.notice = Some(Notice::info(crate::i18n::t(
                                    "about_page.status_up_to_date",
                                )));
                            }
                        }
                    }
                    Err(e) => {
                        if self.services.update.manual {
                            self.shell.notice = Some(Notice::error(e.user_message()));
                            self.services.update.phase = UpdatePhase::Failed(e);
                        } else {
                            self.services.update.phase = UpdatePhase::Idle;
                        }
                    }
                }
            }
            UpdateMsg::Downloaded(Ok(path)) => {
                self.services.update.progress = None;
                self.services.update.download_toast = None;
                self.services.update.target = Some(path);
                self.services.update.phase = UpdatePhase::Ready;
                self.services.update.dialog_open = true;
            }
            UpdateMsg::Downloaded(Err(e)) => {
                self.services.update.progress = None;
                self.services.update.download_toast = None;
                self.shell.notice = Some(Notice::error(e.user_message()));
                self.services.update.phase = UpdatePhase::Failed(e);
            }
        }
    }

    /// Launches the staged update and exits: the freshly swapped
    /// binary on most platforms, the verified installer on
    /// Windows (exiting first is what lets it replace this copy).
    /// When the target cannot be started, the app keeps running
    /// and says so; the staged update stays for the next try.
    pub(crate) fn restart_into_update(&mut self) {
        let Some(target) = self.services.update.target.clone() else {
            return;
        };
        match std::process::Command::new(&target).spawn() {
            Ok(_) => std::process::exit(0),
            Err(_) => {
                self.shell.notice = Some(Notice::error(launch_failure_message(&target)));
            }
        }
    }

    /// Opens the update dialog (the rail update button's click, and
    /// the QA rig's staged states). The phase decides the rest via
    /// [`update_click`]: a standing offer, download or restart is
    /// simply shown; anything else starts a manual check so the
    /// dialog always answers the click with fresh news.
    pub(crate) fn open_update_dialog(&mut self, ctx: &egui::Context) {
        match update_click(&self.services.update.phase) {
            UpdateClick::ShowDialog => self.services.update.dialog_open = true,
            UpdateClick::CheckInBackground => self.start_update_check(ctx, true),
            UpdateClick::ReportBusy => {
                if self.services.update.phase == UpdatePhase::Downloading {
                    let (received, total) = self
                        .services
                        .update
                        .progress
                        .as_ref()
                        .map(|progress| progress.snapshot())
                        .unwrap_or((0, 0));
                    let toast = download_toast_text(received, total);
                    self.services.update.download_toast = Some(toast.clone());
                    self.shell.notice = Some(Notice::busy(toast));
                } else {
                    self.shell.notice =
                        Some(Notice::busy(crate::i18n::t("about_page.status_checking")));
                }
            }
        }
    }

    /// Draws the update dialog (see update/dialog.rs). Called
    /// from the shell's popup pass.
    pub(crate) fn draw_update_dialog(&mut self, ctx: &egui::Context) {
        dialog::draw(self, ctx);
    }

    /// Stages one of the QA rig's update states (--update-badge,
    /// --update-available, --update-downloading, --update-ready).
    /// The staged release is [`demo_release`]: clearly labelled
    /// demo data that carries no checksum assets, so even a stray
    /// click on its Update button refuses the way a real
    /// unverifiable release does. The startup check is marked
    /// done so the silent launch check can never clobber the
    /// staged state.
    pub(crate) fn seed_qa_update(&mut self, stage: u8) {
        let update = &mut self.services.update;
        update.startup_done = true;
        update.release = Some(demo_release());
        match stage {
            1 => {
                update.phase = UpdatePhase::Available;
            }
            2 => {
                update.phase = UpdatePhase::Available;
                update.dialog_open = true;
            }
            3 => {
                update.phase = UpdatePhase::Downloading;
                update.progress = Some(std::sync::Arc::new(UpdateProgress::with(45, 100)));
            }
            _ => {
                update.phase = UpdatePhase::Ready;
                update.target = std::env::current_exe().ok();
                update.dialog_open = true;
            }
        }
    }
}

/// The QA rig's staged release: a version that always reads as
/// newer than the running build, notes that say plainly it is a
/// demo, and no assets at all, so the download path refuses it
/// on the missing checksum file instead of staging anything.
pub(crate) fn demo_release() -> ReleaseInfo {
    ReleaseInfo {
        tag: "v9.9.9-demo".to_owned(),
        version: Version::parse("9.9.9-demo").expect("the demo version parses"),
        name: "whatNext 9.9.9 (demo)".to_owned(),
        notes: "Demo release staged by the QA rig. Nothing here is real: this build \
                carries no downloadable assets, so the update cannot proceed past \
                verification."
            .to_owned(),
        assets: Vec::new(),
    }
}

/// Whether the silent startup check should fire: only when the
/// user has not opted out in Settings > About, and only when the
/// last completed check is at least a day old. Manual checks from
/// About never consult this; they are the user's own action.
fn auto_check_due(auto_check: bool, last_check: u64, now: u64) -> bool {
    auto_check && now.saturating_sub(last_check) >= 86_400
}

/// Fetches the release's `SHA256SUMS`, reading at most
/// [`MAX_SHA256SUMS_BYTES`] so a hostile or broken endpoint cannot
/// make the updater buffer an unbounded body.
fn fetch_sha256sums(
    agent: &ureq::Agent,
    sums_asset: &core::update::ReleaseAsset,
) -> Result<String, UpdateFailure> {
    fetch_small_text(agent, sums_asset, false)
}

/// Fetches one small release text asset (the checksums or
/// their signature). The two map their failures differently
/// A signature that cannot be fetched or read is a
/// signature failure, not a checksum failure, so the user is
/// told which of the two artifacts actually went wrong.
/// Verification itself is unaffected either way (fail-closed).
fn fetch_small_text(
    agent: &ureq::Agent,
    asset: &core::update::ReleaseAsset,
    is_signature: bool,
) -> Result<String, UpdateFailure> {
    let (read_failure, oversize_failure) = if is_signature {
        (
            UpdateFailure::new(
                UpdateErrorKind::SignatureInvalid,
                crate::i18n::t("about_page.failure_signature_unreadable"),
            ),
            UpdateFailure::new(
                UpdateErrorKind::SignatureInvalid,
                crate::i18n::t("about_page.failure_signature_too_large"),
            ),
        )
    } else {
        (
            UpdateFailure::from(UpdateError::BadChecksumFile),
            UpdateFailure::new(
                UpdateErrorKind::BadChecksumFile,
                crate::i18n::t("about_page.failure_checksum_too_large"),
            ),
        )
    };
    let mut resp = agent.get(&asset.url).call().map_err(|e| UpdateFailure::network(&e))?;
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

/// Streams the binary asset to `part_path`, enforcing the size the
/// release declared for it: the copy aborts the moment
/// more bytes arrive than declared, and afterwards the total must
/// match the declared size exactly. Each written chunk is recorded
/// on `progress`, the counter the update dialog's bar reads.
fn download_asset(
    agent: &ureq::Agent,
    asset: &core::update::ReleaseAsset,
    part_path: &std::path::Path,
    progress: &UpdateProgress,
) -> Result<(), UpdateFailure> {
    if asset.size == 0 {
        return Err(UpdateFailure::new(
            UpdateErrorKind::SizeMismatch,
            crate::i18n::t("about_page.failure_size_unknown"),
        ));
    }
    let mut resp = agent.get(&asset.url).call().map_err(|e| UpdateFailure::network(&e))?;
    let mut file = std::fs::File::create(part_path).map_err(|_| {
        UpdateFailure::new(UpdateErrorKind::Io, crate::i18n::t("about_page.failure_download_save"))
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
                crate::i18n::t("about_page.failure_download_interrupted"),
            )
        })?;
        if n == 0 {
            break;
        }
        received = received.saturating_add(n as u64);
        if received > asset.size {
            return Err(UpdateFailure::from(UpdateError::SizeMismatch {
                expected: asset.size,
                actual: received,
            }));
        }
        file.write_all(&buf[..n]).map_err(|_| {
            UpdateFailure::new(
                UpdateErrorKind::Io,
                crate::i18n::t("about_page.failure_download_save"),
            )
        })?;
        progress.record(received);
    }
    if received != asset.size {
        return Err(UpdateFailure::from(UpdateError::SizeMismatch {
            expected: asset.size,
            actual: received,
        }));
    }
    Ok(())
}

/// The worker body: download the checksums, download the asset,
/// verify, then stage it. A raw binary is swapped into place; the
/// Windows installer is never swapped in (that would replace the
/// app with its own installer), it is returned staged so the
/// finish action can launch it. Every failure returns a typed
/// [`UpdateFailure`] and leaves the running binary untouched.
fn download_verify_stage(
    asset: &core::update::ReleaseAsset,
    sums_asset: &core::update::ReleaseAsset,
    sig_asset: &core::update::ReleaseAsset,
    progress: &UpdateProgress,
) -> Result<PathBuf, UpdateFailure> {
    let (target, kind) = install_location();
    if kind == InstallKind::SystemPackage {
        return Err(UpdateFailure::new(
            UpdateErrorKind::SystemPackage,
            crate::i18n::t("about_page.failure_system_package_update"),
        ));
    }
    let agent = http_agent(Duration::from_secs(600));
    // 1. The checksums for this exact release, and their signature.
    // The signature is verified against the embedded release key
    // before the checksums are trusted with anything:
    // checksums fetched from the same origin as the binary only
    // prove the download was not corrupted, never who published it.
    let sums_text = fetch_sha256sums(&agent, sums_asset)?;
    let sig_text = fetch_small_text(&agent, sig_asset, true)?;
    if !core::update::verify_sums_signature(sums_text.as_bytes(), &sig_text) {
        return Err(UpdateFailure::new(
            UpdateErrorKind::SignatureInvalid,
            crate::i18n::t("about_page.failure_signature_mismatch"),
        ));
    }
    let sums = core::update::parse_sha256sums(&sums_text);
    let expected = core::update::expected_hash(&sums, &asset.name)
        .ok_or_else(|| {
            UpdateFailure::new(
                UpdateErrorKind::BadChecksumFile,
                crate::i18n::t("about_page.failure_checksum_missing_entry"),
            )
        })?
        .to_owned();
    // 2. The binary itself, into the updates folder in the data dir.
    let dir = backend::data_dir().join("updates");
    std::fs::create_dir_all(&dir).map_err(|_| {
        UpdateFailure::new(UpdateErrorKind::Io, crate::i18n::t("about_page.failure_updates_folder"))
    })?;
    let part_path = dir.join(format!("{}.part", asset.name));
    let staged_path = dir.join(&asset.name);
    if let Err(e) = download_asset(&agent, asset, &part_path, progress) {
        let _ = std::fs::remove_file(&part_path);
        return Err(e);
    }
    std::fs::rename(&part_path, &staged_path).map_err(|_| {
        UpdateFailure::new(UpdateErrorKind::Io, crate::i18n::t("about_page.failure_download_save"))
    })?;
    // 3. Verify before anything near the running binary happens.
    // A mismatch keeps its own typed kind (possible tampering),
    // distinct from a read failure (broken local file).
    let actual = core::update::sha256_file(&staged_path).map_err(UpdateFailure::from)?;
    if actual != expected {
        let _ = std::fs::remove_file(&staged_path);
        return Err(UpdateFailure::from(UpdateError::ChecksumMismatch { expected, actual }));
    }
    // 4. Stage (see stage_verified for the installer rule).
    stage_verified(&asset.name, staged_path, target, |target, staged| {
        core::update::swap_binary(target, staged).map_err(|e| match e {
            UpdateError::Io(_) => UpdateFailure::new(
                UpdateErrorKind::Io,
                crate::i18n::t("about_page.failure_swap_failed"),
            ),
            other => UpdateFailure::from(other),
        })?;
        Ok(target.to_path_buf())
    })
}

/// Stages a verified download. The Windows installer stays
/// where it was verified and is returned as the launch target;
/// it is never swapped in, which would replace the app with
/// its own installer. A raw binary swaps into place through
/// `swap` (the core swap, which restores the old binary if it
/// fails) and the installed path is the launch target. The
/// swap is a parameter so the no-swap rule for the installer
/// is pinned by a test, not by reading this branch.
fn stage_verified(
    asset_name: &str,
    staged_path: PathBuf,
    target: PathBuf,
    swap: impl FnOnce(&std::path::Path, &std::path::Path) -> Result<PathBuf, UpdateFailure>,
) -> Result<PathBuf, UpdateFailure> {
    if core::update::is_installer_asset(asset_name) {
        return Ok(staged_path);
    }
    swap(&target, &staged_path)
}

#[cfg(test)]
mod tests;

//! Per-frame updater housekeeping: the once-a-day silent
//! check on startup, the background toast refresh, the
//! check watchdog, and draining worker results into phase
//! changes and toasts. Split from update.rs so the worker
//! entry points and the poll each stay readable on their
//! own.

use std::time::Duration;

use core::update::ReleaseInfo;

use crate::state::{now_unix, App, Notice, NoticeKind};

use super::{
    auto_check_due, current_version, progress_fraction, UpdateErrorKind, UpdateFailure, UpdateMsg,
    UpdatePhase,
};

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

impl App {
    /// Per-frame updater housekeeping: the once-a-day
    /// silent check on startup, and draining worker
    /// results. Every step is bounded work on state the
    /// workers already produced; nothing here waits.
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
        self.refresh_download_toast();
        if self.check_watchdog_expired() {
            return;
        }
        let Some(rx) = &self.services.update.rx else {
            return;
        };
        let msg = match rx.try_recv() {
            Ok(msg) => msg,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.handle_worker_disconnected();
                return;
            }
        };
        self.services.update.rx = None;
        self.services.update.worker_started = None;
        match msg {
            UpdateMsg::Checked(result) => self.handle_checked(result),
            UpdateMsg::Downloaded(result) => self.handle_downloaded(result),
        }
    }

    /// The download runs behind a toast, so its percent
    /// rides the toast: refresh the text as it moves, but
    /// only while the toast this download raised still
    /// stands. A notice another action raised in the
    /// meantime is never clobbered.
    fn refresh_download_toast(&mut self) {
        if self.services.update.phase != UpdatePhase::Downloading {
            return;
        }
        let Some(progress) = &self.services.update.progress else {
            return;
        };
        let (received, total) = progress.snapshot();
        let toast = download_toast_text(received, total);
        let standing = self.shell.notice.as_ref().is_some_and(|notice| {
            notice.kind == NoticeKind::Busy
                && self.services.update.download_toast.as_deref() == Some(notice.text.as_str())
        });
        if standing && self.services.update.download_toast.as_deref() != Some(&toast) {
            self.services.update.download_toast = Some(toast.clone());
            self.shell.notice = Some(Notice::busy(toast));
        }
    }

    /// Watchdog: a check worker that outlives its
    /// transport timeout plus slack is abandoned. The
    /// phase resolves and the busy toast is replaced, so
    /// the updater can never strand the UI in Checking.
    /// True when the watchdog fired and the poll is done.
    fn check_watchdog_expired(&mut self) -> bool {
        let expired = self.services.update.phase == UpdatePhase::Checking
            && self
                .services
                .update
                .worker_started
                .is_some_and(|started| started.elapsed() > Duration::from_secs(40));
        if !expired {
            return false;
        }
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
        true
    }

    /// A worker that died without reporting (spawn
    /// failure, panic) must never strand the UI. Any
    /// non-terminal phase becomes a failure the user can
    /// retry, except a silent check, which just resets.
    fn handle_worker_disconnected(&mut self) {
        self.services.update.rx = None;
        self.services.update.worker_started = None;
        match self.services.update.phase {
            UpdatePhase::Checking => {
                // A dead worker is a failed check: no
                // stamp, so the next auto-check is not
                // suppressed for a day.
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
    }

    /// A finished check: stamp on success only, offer a
    /// newer release through the dialog when the check
    /// was manual, and answer every other manual outcome
    /// by toast. A silent check only moves the phase and
    /// the rail dot.
    fn handle_checked(&mut self, result: Result<ReleaseInfo, UpdateFailure>) {
        if result.is_ok() {
            self.note_update_check_completed();
        }
        match result {
            Ok(release) => {
                // An unparseable own version refuses the
                // comparison: nothing is offered on a guess.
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
                        self.shell.notice =
                            Some(Notice::info(crate::i18n::t("about_page.status_up_to_date")));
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

    /// A finished download: the staged restart opens its
    /// dialog for the decision, a failure answers by
    /// toast and keeps its typed kind in the phase.
    fn handle_downloaded(&mut self, result: Result<std::path::PathBuf, UpdateFailure>) {
        self.services.update.progress = None;
        self.services.update.download_toast = None;
        match result {
            Ok(path) => {
                self.services.update.target = Some(path);
                self.services.update.phase = UpdatePhase::Ready;
                self.services.update.dialog_open = true;
            }
            Err(e) => {
                self.shell.notice = Some(Notice::error(e.user_message()));
                self.services.update.phase = UpdatePhase::Failed(e);
            }
        }
    }
}

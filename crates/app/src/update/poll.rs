//! Per-frame updater housekeeping: the once-a-day silent
//! check on startup, the background toast refresh, the
//! check watchdog, and draining worker results into phase
//! changes and toasts. Free functions over the app state, split from
//! update.rs so the worker entry points and the poll
//! each stay readable on their own.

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

/// Per-frame updater housekeeping: the once-a-day
/// silent check on startup, and draining worker
/// results. Every step is bounded work on state the
/// workers already produced; nothing here waits.
pub(crate) fn poll_update(app: &mut App, ctx: &egui::Context) {
    if !app.services.update.startup_done {
        app.services.update.startup_done = true;
        if auto_check_due(
            app.services.update.auto_check,
            app.services.update.last_check,
            now_unix(),
        ) {
            app.start_update_check(ctx, false);
        }
    }
    refresh_download_toast(app);
    if check_watchdog_expired(app) {
        return;
    }
    let Some(rx) = &app.services.update.rx else {
        return;
    };
    let msg = match rx.try_recv() {
        Ok(msg) => msg,
        Err(std::sync::mpsc::TryRecvError::Empty) => return,
        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
            handle_worker_disconnected(app);
            return;
        }
    };
    app.services.update.rx = None;
    app.services.update.worker_started = None;
    match msg {
        UpdateMsg::Checked(result) => handle_checked(app, result),
        UpdateMsg::Downloaded(result) => handle_downloaded(app, result),
    }
}

/// The download runs behind a toast, so its percent
/// rides the toast: refresh the text as it moves, but
/// only while the toast this download raised still
/// stands. A notice another action raised in the
/// meantime is never clobbered.
fn refresh_download_toast(app: &mut App) {
    if app.services.update.phase != UpdatePhase::Downloading {
        return;
    }
    let Some(progress) = &app.services.update.progress else {
        return;
    };
    let (received, total) = progress.snapshot();
    let toast = download_toast_text(received, total);
    let standing = app.shell.notice.as_ref().is_some_and(|notice| {
        notice.kind == NoticeKind::Busy
            && app.services.update.download_toast.as_deref() == Some(notice.text.as_str())
    });
    if standing && app.services.update.download_toast.as_deref() != Some(&toast) {
        app.services.update.download_toast = Some(toast.clone());
        app.shell.notice = Some(Notice::busy(toast));
    }
}

/// Watchdog: a check worker that outlives its
/// transport timeout plus slack is abandoned. The
/// phase resolves and the busy toast is replaced, so
/// the updater can never strand the UI in Checking.
/// True when the watchdog fired and the poll is done.
fn check_watchdog_expired(app: &mut App) -> bool {
    let expired = app.services.update.phase == UpdatePhase::Checking
        && app
            .services
            .update
            .worker_started
            .is_some_and(|started| started.elapsed() > Duration::from_secs(40));
    if !expired {
        return false;
    }
    app.services.update.rx = None;
    app.services.update.worker_started = None;
    if app.services.update.manual {
        let failure = UpdateFailure::new(
            UpdateErrorKind::WorkerStopped,
            crate::i18n::t("about_page.failure_check_stopped"),
        );
        app.shell.notice = Some(Notice::error(failure.user_message()));
        app.services.update.phase = UpdatePhase::Failed(failure);
    } else {
        app.services.update.phase = UpdatePhase::Idle;
    }
    true
}

/// A worker that died without reporting (spawn
/// failure, panic) must never strand the UI. Any
/// non-terminal phase becomes a failure the user can
/// retry, except a silent check, which just resets.
fn handle_worker_disconnected(app: &mut App) {
    app.services.update.rx = None;
    app.services.update.worker_started = None;
    match app.services.update.phase {
        UpdatePhase::Checking => {
            // A dead worker is a failed check: no
            // stamp, so the next auto-check is not
            // suppressed for a day.
            if app.services.update.manual {
                app.services.update.phase = UpdatePhase::Failed(UpdateFailure::new(
                    UpdateErrorKind::WorkerStopped,
                    crate::i18n::t("about_page.failure_check_stopped"),
                ));
            } else {
                app.services.update.phase = UpdatePhase::Idle;
            }
        }
        UpdatePhase::Downloading => {
            app.services.update.progress = None;
            app.services.update.download_toast = None;
            app.services.update.phase = UpdatePhase::Failed(UpdateFailure::new(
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
fn handle_checked(app: &mut App, result: Result<ReleaseInfo, UpdateFailure>) {
    if result.is_ok() {
        app.note_update_check_completed();
    }
    match result {
        Ok(release) => {
            // An unparseable own version refuses the
            // comparison: nothing is offered on a guess.
            if current_version().is_some_and(|v| release.version.is_newer_than(&v)) {
                app.services.update.release = Some(release);
                app.services.update.phase = UpdatePhase::Available;
                if app.services.update.manual {
                    app.services.update.dialog_open = true;
                }
            } else {
                app.services.update.release = None;
                app.services.update.phase = UpdatePhase::UpToDate;
                if app.services.update.manual {
                    app.shell.notice =
                        Some(Notice::info(crate::i18n::t("about_page.status_up_to_date")));
                }
            }
        }
        Err(e) => {
            if app.services.update.manual {
                app.shell.notice = Some(Notice::error(e.user_message()));
                app.services.update.phase = UpdatePhase::Failed(e);
            } else {
                app.services.update.phase = UpdatePhase::Idle;
            }
        }
    }
}

/// A finished download: the staged restart opens its
/// dialog for the decision, a failure answers by
/// toast and keeps its typed kind in the phase.
fn handle_downloaded(app: &mut App, result: Result<std::path::PathBuf, UpdateFailure>) {
    app.services.update.progress = None;
    app.services.update.download_toast = None;
    match result {
        Ok(path) => {
            app.services.update.target = Some(path);
            app.services.update.phase = UpdatePhase::Ready;
            app.services.update.dialog_open = true;
        }
        Err(e) => {
            app.shell.notice = Some(Notice::error(e.user_message()));
            app.services.update.phase = UpdatePhase::Failed(e);
        }
    }
}

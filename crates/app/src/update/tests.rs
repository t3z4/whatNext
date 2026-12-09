//! Tests for the updater glue in `update.rs`: typed failures,
//! the auto-check gate, the rail click rule, progress, and the
//! Windows installer staging and wording rules.

use super::*;

#[test]
fn appimage_identity_needs_the_marker_or_the_running_file() {
    let dir = std::env::temp_dir().join(format!("whatNext-p152-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    // A plain ELF without the AppImage marker: not a target.
    let plain = dir.join("other-program");
    let mut bytes = vec![0x7f, b'E', b'L', b'F'];
    bytes.extend_from_slice(&[0u8; 12]);
    std::fs::write(&plain, &bytes).unwrap();
    assert!(!is_own_appimage(&plain));
    // An ELF with the type-2 marker at offset 8: a target.
    let image = dir.join("whatNext.AppImage");
    let mut bytes = vec![0x7f, b'E', b'L', b'F', 2, 1, 1, 0];
    bytes.extend_from_slice(&[0x41, 0x49, 0x02]);
    bytes.extend_from_slice(&[0u8; 5]);
    std::fs::write(&image, &bytes).unwrap();
    assert!(is_own_appimage(&image));
    // A non-ELF file is never a target.
    let text = dir.join("notes.txt");
    std::fs::write(&text, b"not a binary at all").unwrap();
    assert!(!is_own_appimage(&text));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn typed_failures_keep_their_kinds() {
    // The whole point of the typed path: these three failures
    // must stay distinguishable after crossing the worker
    // channel.
    let checksum = UpdateFailure::from(UpdateError::ChecksumMismatch {
        expected: "a".repeat(64),
        actual: "b".repeat(64),
    });
    assert_eq!(checksum.kind, UpdateErrorKind::ChecksumMismatch);
    assert!(checksum.user_message().contains("did not match the published checksum"));

    let no_asset = UpdateFailure::from(UpdateError::NoAssetForPlatform);
    assert_eq!(no_asset.kind, UpdateErrorKind::NoAssetForPlatform);

    let untrusted = UpdateFailure::from(UpdateError::UntrustedAssetUrl);
    assert_eq!(untrusted.kind, UpdateErrorKind::UntrustedAssetUrl);

    let size = UpdateFailure::from(UpdateError::SizeMismatch { expected: 10, actual: 11 });
    assert_eq!(size.kind, UpdateErrorKind::SizeMismatch);

    assert_ne!(checksum.kind, no_asset.kind);
    assert_ne!(checksum.kind, size.kind);
}

#[test]
fn auto_check_gate_honors_the_opt_out() {
    let now = 1_700_000_000;
    // On, and the last check is a day or more old: due.
    assert!(auto_check_due(true, now - 86_400, now));
    assert!(auto_check_due(true, 0, now));
    // On, but checked recently: not due.
    assert!(!auto_check_due(true, now - 3_600, now));
    assert!(!auto_check_due(true, now, now));
    // Off: never due, however stale the last check is. The
    // automatic path is the only thing the toggle gates;
    // `start_update_check` itself stays callable for the
    // manual button.
    assert!(!auto_check_due(false, 0, now));
    assert!(!auto_check_due(false, now - 86_400 * 30, now));
}

#[test]
fn failure_display_is_the_user_message() {
    let f = UpdateFailure::new(UpdateErrorKind::WorkerStopped, "try again");
    assert_eq!(f.to_string(), "try again");
    assert_eq!(f.user_message(), "try again");
}

#[test]
fn rail_click_checks_in_background_and_dialog_only_for_decisions() {
    // Nothing standing: the click is a manual check.
    assert_eq!(update_click(&UpdatePhase::Idle), UpdateClick::CheckInBackground);
    assert_eq!(update_click(&UpdatePhase::UpToDate), UpdateClick::CheckInBackground);
    let failed = UpdatePhase::Failed(UpdateFailure::new(UpdateErrorKind::Network, "x"));
    assert_eq!(update_click(&failed), UpdateClick::CheckInBackground);
    // A standing state speaks for itself: the dialog opens
    // on it and no second check is started.
    assert_eq!(update_click(&UpdatePhase::Checking), UpdateClick::ReportBusy);
    assert_eq!(update_click(&UpdatePhase::Available), UpdateClick::ShowDialog);
    assert_eq!(update_click(&UpdatePhase::Downloading), UpdateClick::ReportBusy);
    assert_eq!(update_click(&UpdatePhase::Ready), UpdateClick::ShowDialog);
}

#[test]
fn progress_fraction_needs_a_total_and_clamps() {
    assert_eq!(progress_fraction(0, 0), None);
    assert_eq!(progress_fraction(10, 0), None);
    assert_eq!(progress_fraction(0, 100), Some(0.0));
    assert_eq!(progress_fraction(50, 100), Some(0.5));
    assert_eq!(progress_fraction(100, 100), Some(1.0));
    // A counter that overruns its declared total (a worker
    // racing its own reset) never paints past full.
    assert_eq!(progress_fraction(140, 100), Some(1.0));
}

#[test]
fn progress_counter_round_trips_and_snapshots() {
    let progress = UpdateProgress::new(200);
    assert_eq!(progress.snapshot(), (0, 200));
    progress.record(75);
    assert_eq!(progress.snapshot(), (75, 200));
    assert_eq!(progress.fraction(), Some(0.375));
    let seeded = UpdateProgress::with(45, 100);
    assert_eq!(seeded.snapshot(), (45, 100));
    assert_eq!(seeded.fraction(), Some(0.45));
}

#[test]
fn download_toast_carries_the_percent() {
    // No total yet: the plain line, no invented percent.
    assert_eq!(download_toast_text(0, 0), "Downloading the new version...");
    assert_eq!(
        download_toast_text(45, 100),
        "Downloading the new version... 45%"
    );
    // An overrun clamps at full instead of passing it.
    assert_eq!(
        download_toast_text(140, 100),
        "Downloading the new version... 100%"
    );
}

#[test]
fn staged_installer_target_is_recognized() {
    let installer = PathBuf::from("updates").join("whatNext-Setup.exe");
    assert!(target_is_installer(Some(&installer)));
    let binary = PathBuf::from("whatNext");
    assert!(!target_is_installer(Some(&binary)));
    assert!(!target_is_installer(None));
}

#[test]
fn demo_release_is_newer_and_fails_closed() {
    // The QA rig's staged release must always read as an
    // update over the running build, and must carry no
    // checksum assets: a stray Update click on the staged
    // offer refuses on the missing checksum file, exactly
    // like a real release the updater cannot verify.
    let demo = demo_release();
    let current = current_version().expect("the build version parses");
    assert!(demo.version.is_newer_than(&current));
    assert!(demo.asset(core::update::SHA256SUMS_ASSET).is_none());
    assert!(demo.asset(core::update::SHA256SUMS_SIG_ASSET).is_none());
    assert!(demo.notes.contains("Demo"));
}

#[test]
fn staged_installer_is_returned_without_a_swap() {
    // The safety rule of the Windows path: the verified
    // installer is handed back staged for the finish action
    // to launch, and the swap never runs, so the running exe
    // can never be replaced by its own installer.
    let staged = PathBuf::from("updates").join("whatNext-Setup.exe");
    let target = PathBuf::from("whatNext.exe");
    let swapped = std::cell::Cell::new(false);
    let result = stage_verified("whatNext-Setup.exe", staged.clone(), target, |_, _| {
        swapped.set(true);
        panic!("the installer must never be swapped in");
    })
    .unwrap();
    assert_eq!(result, staged);
    assert!(!swapped.get());
}

#[test]
fn staged_binary_swaps_into_place() {
    // The other arm: a raw binary goes through the swap and
    // the installed path is the launch target.
    let staged = PathBuf::from("updates").join("whatNext-linux-x86_64");
    let target = PathBuf::from("whatNext");
    let swapped = std::cell::Cell::new(false);
    let result = stage_verified("whatNext-linux-x86_64", staged, target.clone(), |t, _| {
        swapped.set(true);
        Ok(t.to_path_buf())
    })
    .unwrap();
    assert_eq!(result, target);
    assert!(swapped.get());
}

#[test]
fn launch_failure_wording_matches_the_target() {
    // An installer that could not be started installed
    // nothing and this copy is still running; the sentence
    // must say so and point at retrying Install now, never
    // claim the update is installed.
    let installer = PathBuf::from("updates").join("whatNext-Setup.exe");
    let message = launch_failure_message(&installer);
    assert!(message.contains("nothing was installed"), "{message}");
    assert!(message.contains("still running"), "{message}");
    assert!(message.contains("Install now"), "{message}");
    assert!(!message.contains("The update is installed"), "{message}");
    // A swapped-in binary is installed; only its restart
    // failed, and the sentence says exactly that.
    let binary = PathBuf::from("whatNext");
    let message = launch_failure_message(&binary);
    assert!(message.contains("The update is installed"), "{message}");
}

/// A check worker that outlives its deadline resolves on
/// the next poll instead of stranding the phase: the busy
/// toast is replaced by the failure and the click rule can
/// retry. The poll itself is the per-frame housekeeping,
/// so it must stay far inside a frame budget.
#[test]
fn poll_watchdog_resolves_a_stale_check() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(crate::state::Args::from_env(), &ctx);
    app.session.live = None;
    app.session.live_mode = false;
    app.services.update.startup_done = true;
    app.services.update.phase = UpdatePhase::Checking;
    app.services.update.manual = true;
    app.services.update.worker_started =
        Some(std::time::Instant::now() - Duration::from_secs(41));
    app.shell.notice = Some(Notice::busy(crate::i18n::t("about_page.status_checking")));
    let started = std::time::Instant::now();
    app.poll_update(&ctx);
    assert!(
        started.elapsed() < Duration::from_millis(50),
        "one poll took {:?}",
        started.elapsed()
    );
    assert!(matches!(app.services.update.phase, UpdatePhase::Failed(_)));
    assert_eq!(app.shell.notice.as_ref().map(|n| n.kind), Some(NoticeKind::Error));
    assert_eq!(
        update_click(&app.services.update.phase),
        UpdateClick::CheckInBackground
    );
}

/// The download toast's percent follows the worker's
/// counters through the poll, and only while that toast
/// still stands: a notice another action raised meanwhile
/// is left alone.
#[test]
fn poll_refreshes_the_download_toast_percent() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(crate::state::Args::from_env(), &ctx);
    app.session.live = None;
    app.session.live_mode = false;
    app.services.update.startup_done = true;
    app.services.update.phase = UpdatePhase::Downloading;
    app.services.update.progress = Some(std::sync::Arc::new(UpdateProgress::with(45, 100)));
    let plain = download_toast_text(0, 0);
    app.services.update.download_toast = Some(plain.clone());
    app.shell.notice = Some(Notice::busy(plain));
    app.poll_update(&ctx);
    assert_eq!(
        app.shell.notice.as_ref().map(|n| n.text.as_str()),
        Some("Downloading the new version... 45%")
    );
    // Another action's busy notice stands: the percent
    // refresh must not steal it back.
    app.shell.notice = Some(Notice::busy("Sending..."));
    if let Some(progress) = &app.services.update.progress {
        progress.record(80);
    }
    app.poll_update(&ctx);
    assert_eq!(
        app.shell.notice.as_ref().map(|n| n.text.as_str()),
        Some("Sending...")
    );
}

//! The update dialog: the popup the rail update button opens.
//!
//! One surface speaks for every phase of the updater in
//! update.rs: checking, up to date, the offer (current version,
//! new version, and the release's own notes), the live download
//! progress, the staged restart, and a failure with a retry. It
//! rides the house modal shell (the confirm dialog's anatomy:
//! backdrop Area, centered dialog frame, safe action first,
//! confirming action last) and the existing machinery end to
//! end: the same check, download, verify, swap and restart the
//! Settings > About rows drive. Free functions, not an impl App
//! block: the dialog only reads the standing update state and
//! calls the updater's own entry points.

use core::update::{InstallKind, ReleaseInfo};

use crate::state::App;

use super::{
    current_version, install_location, progress_fraction, release_page_url, target_is_installer,
    UpdatePhase,
};

/// The dialog's standing state, snapshotted into egui temp data
/// each open frame so the exit animation still draws the last
/// state after the open flag drops (the confirm shell's
/// pattern): the phase, the release on offer, the download
/// progress counters, how this copy is installed, and whether
/// the staged target is the Windows installer.
type Snapshot = (UpdatePhase, Option<ReleaseInfo>, Option<(u64, u64)>, InstallKind, bool);

/// The action the dialog's primary button performs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Download,
    Restart,
    Retry,
}

/// What the dialog's action row decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    None,
    Close,
    Act(Action),
}

/// Draws the dialog while its open phase runs (see
/// `crate::anim::modal_phase`); the shell's popup pass calls
/// this every frame.
pub(crate) fn draw(app: &mut App, ctx: &egui::Context) {
    let t = app.shell.tokens;
    let open = app.services.update.dialog_open;
    let Some(p) = crate::anim::modal_phase(ctx, "update_dialog", open) else {
        return;
    };
    let snap_id = egui::Id::unique("update_dialog_state");
    if open {
        // The install kind cannot change while the app runs,
        // so resolve it once and reuse the snapshot's copy:
        // resolving it stats and canonicalizes paths (an
        // AppImage mount included), which has no business
        // running on every dialog frame.
        let install_kind = ctx
            .data(|d| d.get_temp::<Snapshot>(snap_id))
            .map(|snap| snap.3)
            .unwrap_or_else(|| install_location().1);
        let snap: Snapshot = (
            app.services.update.phase.clone(),
            app.services.update.release.clone(),
            app.services.update.progress.as_ref().map(|progress| progress.snapshot()),
            install_kind,
            target_is_installer(app.services.update.target.as_deref()),
        );
        ctx.data_mut(|d| d.insert_temp(snap_id, snap));
    }
    let Some((phase, release, progress, install_kind, staged_installer)) =
        ctx.data(|d| d.get_temp::<Snapshot>(snap_id))
    else {
        return;
    };
    let current = current_version()
        .map(|v| v.to_string())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());

    let mut outcome = Outcome::None;
    let mut open_release_page = false;
    if draw_backdrop(ctx, t, p) {
        outcome = Outcome::Close;
    }
    let area = egui::Area::new(egui::Id::unique("update_dialog"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_CENTER)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .interactable(true);
    let inner = area.show(ctx, |ui| {
        ui.set_opacity(p);
        crate::theme::dialog_frame(t).fill(crate::theme::popup_fill(t)).show(ui, |ui| {
            ui.set_width(352.0);
            let (title, primary) = title_for(&phase, staged_installer);
            ui.label(
                egui::RichText::new(title)
                    .size(20.0)
                    .strong()
                    .color(crate::theme::rgb(t.text_primary)),
            );
            ui.add_space(crate::theme::SP_2);
            if body(ui, t, &phase, &release, progress, install_kind, staged_installer, &current) {
                open_release_page = true;
            }
            ui.add_space(crate::theme::SP_6);
            outcome = actions_row(ui, t, &phase, install_kind, &primary);
        });
    });
    let center = inner.response.rect.center();
    crate::anim::modal_transform(ctx, egui::Id::unique("update_dialog"), center, p);

    if open_release_page {
        crate::crash_ui::open_or_copy_ctx(app, ctx, &release_page_url());
    }
    match outcome {
        Outcome::Act(Action::Download) => app.start_update_download(ctx),
        Outcome::Act(Action::Restart) => {
            app.services.update.dialog_open = false;
            app.restart_into_update();
        }
        Outcome::Act(Action::Retry) => app.start_update_check(ctx, true),
        Outcome::Close => app.services.update.dialog_open = false,
        Outcome::None => {}
    }
}

/// The backdrop: a full-screen dim whose click (or Escape)
/// closes the dialog. Returns true when a close was requested.
/// Closing never cancels the work: a download in flight keeps
/// running behind the dialog, and the About page and the rail
/// dot keep speaking for it.
fn draw_backdrop(ctx: &egui::Context, t: core::theme::Tokens, p: f32) -> bool {
    let mut close = false;
    let backdrop = egui::Area::new(egui::Id::unique("update_dialog_dim"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::Pos2::ZERO)
        .interactable(true);
    backdrop.show(ctx, |ui| {
        let rect = ui.ctx().content_rect();
        ui.painter().rect_filled(rect, 0.0, crate::theme::modal_backdrop(t, p));
        ui.allocate_rect(rect, egui::Sense::click());
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        if ui.ctx().input(|i| i.pointer.any_click())
            && ui.ctx().input(|i| {
                i.pointer.interact_pos().is_some_and(|pos| !card_rect(ctx).contains(pos))
            })
        {
            close = true;
        }
    });
    close
}

/// The dialog card's last painted rect, remembered so the
/// backdrop can tell a click on the dim from a click on the
/// card itself.
fn card_rect(ctx: &egui::Context) -> egui::Rect {
    ctx.memory(|m| m.area_rect(egui::Id::unique("update_dialog")).unwrap_or(egui::Rect::NOTHING))
}

/// The title and primary action for a phase. Informational
/// phases (checking, downloading, up to date) carry no primary
/// action; the safe action alone closes them.
fn title_for(phase: &UpdatePhase, staged_installer: bool) -> (String, Option<(String, Action)>) {
    match phase {
        UpdatePhase::Checking => (crate::i18n::t("about_page.dialog_title_checking"), None),
        UpdatePhase::Available => (
            crate::i18n::t("about_page.dialog_title_available"),
            Some((crate::i18n::t("about_page.update_now"), Action::Download)),
        ),
        UpdatePhase::Downloading => (crate::i18n::t("about_page.dialog_title_downloading"), None),
        UpdatePhase::Ready => (
            crate::i18n::t("about_page.dialog_title_ready"),
            Some((
                crate::i18n::t(if staged_installer {
                    "about_page.install_now"
                } else {
                    "about_page.restart_now"
                }),
                Action::Restart,
            )),
        ),
        UpdatePhase::Failed(_) => (
            crate::i18n::t("about_page.dialog_title_failed"),
            Some((crate::i18n::t("about_page.dialog_retry"), Action::Retry)),
        ),
        UpdatePhase::UpToDate | UpdatePhase::Idle => {
            (crate::i18n::t("about_page.dialog_title_up_to_date"), None)
        }
    }
}

/// The phase's body. Returns true when the release-page link
/// was clicked (a system-package install's update path).
#[allow(clippy::too_many_arguments)]
fn body(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    phase: &UpdatePhase,
    release: &Option<ReleaseInfo>,
    progress: Option<(u64, u64)>,
    install_kind: InstallKind,
    staged_installer: bool,
    current: &str,
) -> bool {
    match phase {
        UpdatePhase::Checking => {
            waiting_body(ui, t, &crate::i18n::t("about_page.status_checking"));
        }
        UpdatePhase::UpToDate | UpdatePhase::Idle => {
            ui.label(
                egui::RichText::new(crate::i18n::t("about_page.status_up_to_date"))
                    .size(15.0)
                    .color(crate::theme::rgb(t.text_secondary)),
            );
            ui.add_space(crate::theme::SP_2);
            version_line(ui, t, &crate::i18n::t("about_page.dialog_current_version"), current);
        }
        UpdatePhase::Available => {
            if let Some(release) = release {
                return offer_body(ui, t, release, install_kind, current);
            }
        }
        UpdatePhase::Downloading => download_body(ui, t, progress),
        UpdatePhase::Ready => {
            if let Some(release) = release {
                ui.label(
                    egui::RichText::new(crate::i18n::tf(
                        if staged_installer {
                            "about_page.dialog_ready_body_installer"
                        } else {
                            "about_page.dialog_ready_body"
                        },
                        "version",
                        &release.version.to_string(),
                    ))
                    .size(15.0)
                    .color(crate::theme::rgb(t.text_secondary)),
                );
            }
        }
        UpdatePhase::Failed(failure) => {
            ui.label(
                egui::RichText::new(failure.user_message())
                    .size(15.0)
                    .color(crate::theme::rgb(t.text_secondary)),
            );
        }
    }
    false
}

/// The offer body: the two version lines, then either the
/// system-package explanation with the release-page link (that
/// install never downloads in app) or the release's own notes.
fn offer_body(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    release: &ReleaseInfo,
    install_kind: InstallKind,
    current: &str,
) -> bool {
    version_line(ui, t, &crate::i18n::t("about_page.dialog_current_version"), current);
    version_line(
        ui,
        t,
        &crate::i18n::t("about_page.dialog_new_version"),
        &release.version.to_string(),
    );
    if install_kind == InstallKind::SystemPackage {
        ui.add_space(crate::theme::SP_2);
        ui.label(
            egui::RichText::new(crate::i18n::t("about_page.system_package_body"))
                .size(15.0)
                .color(crate::theme::rgb(t.text_secondary)),
        );
        ui.add_space(crate::theme::SP_1);
        return ui.link(crate::i18n::t("about_page.release_page")).clicked();
    }
    if !release.notes.trim().is_empty() {
        ui.add_space(crate::theme::SP_3);
        ui.label(
            egui::RichText::new(crate::i18n::t("about_page.dialog_notes_heading"))
                .size(13.5)
                .strong()
                .color(crate::theme::rgb(t.text_primary)),
        );
        ui.add_space(crate::theme::SP_1);
        egui::ScrollArea::vertical().max_height(150.0).auto_shrink([false, true]).show(ui, |ui| {
            ui.label(
                egui::RichText::new(release.notes.trim())
                    .size(13.5)
                    .color(crate::theme::rgb(t.text_secondary)),
            );
        });
    }
    false
}

/// The downloading body: a percent line and a bar fed by the
/// worker's progress counters, or a spinner while the total is
/// not known yet. The worker only repaints when it finishes, so
/// the body keeps the bar live itself.
fn download_body(ui: &mut egui::Ui, t: core::theme::Tokens, progress: Option<(u64, u64)>) {
    let fraction = progress.and_then(|(received, total)| progress_fraction(received, total));
    match fraction {
        Some(frac) => {
            let percent = (frac * 100.0).round() as u32;
            ui.label(
                egui::RichText::new(crate::i18n::tf(
                    "about_page.dialog_downloading",
                    "percent",
                    &percent.to_string(),
                ))
                .size(15.0)
                .color(crate::theme::rgb(t.text_secondary)),
            );
            ui.add_space(crate::theme::SP_2);
            let (rect, _) = ui.allocate_exact_size(
                egui::Vec2::new(ui.available_width(), 6.0),
                egui::Sense::hover(),
            );
            let painter = ui.painter();
            painter.rect_filled(rect, 3.0, crate::theme::rgb(t.bg_panel_alt));
            let mut fill = rect;
            fill.max.x = rect.min.x + rect.width() * frac;
            painter.rect_filled(fill, 3.0, crate::theme::rgb(t.accent));
        }
        None => {
            waiting_body(ui, t, &crate::i18n::t("about_page.dialog_downloading_unknown"));
            return;
        }
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
}

/// A waiting body that never spins the app: a label over an
/// indeterminate bar whose segment advances on a timed
/// wake. The egui spinner this replaces requests an
/// immediate repaint every frame, and a version check can
/// run the worker's full 30 s timeout on a dead network,
/// so the whole window (chat list, conversation, doodle)
/// repainted at display rate for that whole span and read
/// as a hang on every rail update press (owner report
/// 9 Dec 2026). The download bar already wakes on this
/// same 120 ms cadence; waiting now matches it.
fn waiting_body(ui: &mut egui::Ui, t: core::theme::Tokens, label: &str) {
    ui.label(egui::RichText::new(label).size(15.0).color(crate::theme::rgb(t.text_secondary)));
    ui.add_space(crate::theme::SP_2);
    let (rect, _) =
        ui.allocate_exact_size(egui::Vec2::new(ui.available_width(), 6.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 3.0, crate::theme::rgb(t.bg_panel_alt));
    // One segment travelling the track, wrapping: its
    // position is a pure function of the clock, so a
    // timed wake paints the right place with no state.
    let now = ui.ctx().input(|i| i.time);
    let travel = ((now / 1.2).rem_euclid(1.0)) as f32;
    let seg_w = rect.width() * 0.35;
    let x = rect.min.x - seg_w + travel * (rect.width() + seg_w);
    let seg = egui::Rect::from_min_max(
        egui::pos2(x.max(rect.min.x), rect.min.y),
        egui::pos2((x + seg_w).min(rect.max.x), rect.max.y),
    );
    if seg.width() > 0.0 {
        painter.rect_filled(seg, 3.0, crate::theme::rgb(t.accent));
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
}

/// The action row: the safe action (Later) first on the left,
/// the phase's primary action last on the right, per the house
/// dialog anatomy. A system-package install never downloads
/// from the dialog, so its offer shows no primary action.
fn actions_row(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    phase: &UpdatePhase,
    install_kind: InstallKind,
    primary: &Option<(String, Action)>,
) -> Outcome {
    let mut outcome = Outcome::None;
    ui.horizontal(|ui| {
        if crate::widgets::button(
            ui,
            t,
            &crate::i18n::t("about_page.dialog_later"),
            crate::widgets::Btn::Quiet,
        )
        .clicked()
        {
            outcome = Outcome::Close;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some((label, action)) = primary {
                let suppressed = matches!(phase, UpdatePhase::Available)
                    && install_kind == InstallKind::SystemPackage;
                if !suppressed
                    && crate::widgets::button(ui, t, label, crate::widgets::Btn::Primary).clicked()
                {
                    outcome = Outcome::Act(*action);
                }
            }
        });
    });
    outcome
}

/// One "label: version" line of the dialog.
fn version_line(ui: &mut egui::Ui, t: core::theme::Tokens, label: &str, version: &str) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).size(15.0).color(crate::theme::rgb(t.text_secondary)));
        ui.label(
            egui::RichText::new(version)
                .size(15.0)
                .strong()
                .color(crate::theme::rgb(t.text_primary)),
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_dialog_says_install_now_for_a_staged_installer() {
        // Nothing is installed yet on the Windows path, so
        // the primary action offers to install, not to
        // restart into an update that has not run.
        let (_, primary) = title_for(&UpdatePhase::Ready, true);
        let (label, action) = primary.expect("the ready dialog has a primary action");
        assert_eq!(label, "Install now");
        assert_eq!(action, Action::Restart);
        // A swapped-in binary is installed, so the same
        // dialog offers the restart instead.
        let (_, primary) = title_for(&UpdatePhase::Ready, false);
        let (label, action) = primary.expect("the ready dialog has a primary action");
        assert_eq!(label, "Restart now");
        assert_eq!(action, Action::Restart);
    }

    /// The rail update button's dialog must not spin the
    /// whole app at display rate while a check runs: the
    /// check can take the worker's full 30 s timeout on a
    /// dead network, and an immediate-repaint spinner in
    /// the Checking body repainted every surface (chat
    /// list, conversation, doodle) at vsync for that whole
    /// span, which reads as the app hanging on every press
    /// (owner report 9 Dec 2026). After the entrance
    /// spring settles, every frame must ask for a timed
    /// wake, never an immediate repaint.
    #[test]
    fn checking_dialog_does_not_spin_immediate_repaints() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = App::new(crate::state::Args::from_env(), &ctx);
        app.session.live = None;
        app.session.live_mode = false;
        app.services.update.phase = UpdatePhase::Checking;
        app.services.update.dialog_open = true;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1280.0, 800.0));
        let mut immediate_after_settle = 0usize;
        for frame in 0..120 {
            let time = f64::from(frame) / 60.0;
            let input = egui::RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ctx| {
                draw(&mut app, ctx);
            });
            out.textures_delta.clear();
            let delay = out
                .viewport_output
                .values()
                .map(|viewport| viewport.repaint_delay)
                .min()
                .unwrap_or(std::time::Duration::MAX);
            if time > 0.75 && delay == std::time::Duration::ZERO {
                immediate_after_settle += 1;
            }
        }
        assert_eq!(
            immediate_after_settle, 0,
            "checking dialog asked for {immediate_after_settle} immediate repaints after settling"
        );
    }
}

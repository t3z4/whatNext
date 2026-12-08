//! Crash-safety UI: the "whatNext crashed last time" banner, the
//! full-report viewer, and the shared open-a-URL helper (cross-platform
//! via the `open` crate; falls back to copying the URL + a note).
//!
//! This module also draws the one notice system: every notice
//! (Busy, Error, Info) and the crash banner share a single
//! geometry, a popup-frame card spanning the full window width
//! (minus the usual 12 pt side margins) stacked from the top,
//! the native snackbar/banners anatomy. A transient notice
//! dismisses itself when its TTL elapses (see
//! [`crate::state::Notice::ttl`]); an Error notice shows its
//! actual message in the banner itself, with Copy details /
//! Report as secondary actions and a Retry action when the
//! failed operation carries one.

use crate::state::{App, Notice, NoticeKind};
use crate::theme::{rgb, SP_1_5, SP_2_5, SP_HALF};
use eframe::egui::{self, CornerRadius, Pos2, RichText, Vec2};

/// Opens `url` in the system browser. On failure, copies the URL to
/// the clipboard and sets a notice telling the user what happened.
pub(crate) fn open_or_copy(app: &mut App, ui: &egui::Ui, url: &str) {
    open_or_copy_with(app, ui, url, |url: &str| open::that(url));
}

/// [`open_or_copy`] for callers that hold the egui context but
/// no `Ui` (a dialog applying its action flags after its draw
/// closures have closed).
pub(crate) fn open_or_copy_ctx(app: &mut App, ctx: &egui::Context, url: &str) {
    if open::that(url).is_err() {
        ctx.copy_text(url.to_owned());
        app.shell.notice = Some(Notice::info(
            "Could not open a browser, the link was copied to your clipboard.".to_owned(),
        ));
    }
}

/// [`open_or_copy`] with the system opener injected, so the
/// fallback is exercisable in tests that have no browser.
fn open_or_copy_with(
    app: &mut App,
    ui: &egui::Ui,
    url: &str,
    opener: impl Fn(&str) -> std::io::Result<()>,
) {
    if opener(url).is_err() {
        ui.ctx().copy_text(url.to_owned());
        app.shell.notice = Some(Notice::info(
            "Could not open a browser, the link was copied to your clipboard.".to_owned(),
        ));
    }
}

/// The two-action row itself, without side effects: surfaces
/// drawn inside closures that cannot touch `App` render this
/// row, collect the two flags, and apply them afterwards with
/// the same copy/open calls [`App::draw_error_actions`] uses.
/// Returns `(copy_clicked, report_clicked)`.
pub(crate) fn error_action_row(ui: &mut egui::Ui, accent: egui::Color32) -> (bool, bool) {
    let mut copy = false;
    let mut report = false;
    ui.horizontal(|ui| {
        if error_text_action(ui, &crate::i18n::t("error.copy_details"), accent) {
            copy = true;
        }
        ui.add_space(SP_2_5);
        if error_text_action(ui, &crate::i18n::t("error.report"), accent) {
            report = true;
        }
    });
    (copy, report)
}

/// One small text action in an error surface's action row: a
/// plain accent label with a click sense and the pointing
/// hand, no fill and no new chrome (house design: quiet,
/// native-feeling). Returns true when clicked.
fn error_text_action(ui: &mut egui::Ui, label: &str, color: egui::Color32) -> bool {
    ui.add(
        egui::Label::new(RichText::new(label).size(12.0).color(color)).sense(egui::Sense::click()),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
    .clicked()
}

impl App {
    /// Whether the "copied" confirmation is still fresh
    /// enough to show next to an error surface's actions.
    pub(crate) fn error_copied_fresh(&self) -> bool {
        matches!(self.shell.error_copied_at, Some(at) if at.elapsed() < std::time::Duration::from_secs(4))
    }

    /// The shared auditable-error affordance: the two actions
    /// every error surface offers, rendered the same way
    /// everywhere. Copy puts the composed report on the
    /// clipboard and confirms inline, next to the actions, so
    /// the error itself stays on screen and can still be
    /// reported afterwards; Report opens the prefilled GitHub
    /// issue in the browser (through the shared open-or-copy
    /// helper) and sends nothing by itself.
    pub(crate) fn draw_error_actions(
        &mut self,
        ui: &mut egui::Ui,
        message: &str,
        source: Option<&str>,
        context: &str,
    ) {
        let report = self.error_report_for(message, source, context);
        let t = self.tokens();
        let (copy, report_it) = error_action_row(ui, rgb(t.accent));
        if self.error_copied_fresh() {
            ui.label(
                RichText::new(crate::i18n::t("error.copied"))
                    .size(12.0)
                    .color(rgb(t.text_secondary)),
            );
        }
        if copy {
            ui.ctx().copy_text(report.to_text());
            self.shell.error_copied_at = Some(std::time::Instant::now());
        }
        if report_it {
            let url = report.issue_url();
            open_or_copy(self, ui, &url);
        }
    }

    /// Banners on the main screens, drawn as overlays above the
    /// screen: the standing notice (any kind) and the crash
    /// banner stack as cards in the one banner geometry, a card
    /// spanning the full window width minus the side margins,
    /// across the rail, the list and the conversation alike.
    pub(crate) fn draw_banners(&mut self, root: &mut egui::Ui) {
        self.draw_banners_impl(root, false);
    }

    /// The column the top banners are contained in: on the main
    /// screens it is the whole window, so a banner spans the
    /// conversation area like the native banner does (the old
    /// rail-plus-list cap is gone). On the connect screen it is
    /// the screen's own centered column, the one its content
    /// flows in. Every top banner shares this one column and
    /// one card geometry inside it.
    fn banner_column(&self, area: egui::Rect, on_connect: bool) -> egui::Rect {
        if on_connect {
            let col_w = if crate::connect::connect_wide(area.width()) {
                crate::connect::WIDE_W
            } else {
                crate::connect::COL_W.min(area.width())
            };
            egui::Rect::from_min_size(
                Pos2::new(area.center().x - col_w / 2.0, area.top()),
                Vec2::new(col_w, area.height()),
            )
        } else {
            area
        }
    }

    /// The connect screen's banner pass. Two differences from the
    /// main screens, both from the owner's v0.3.0 report: the crash
    /// banner is NOT an overlay here (the connect column renders it
    /// in flow, so it can never paint over the screen's header),
    /// and a notice that only repeats the failed start's reason is
    /// not painted either, because the failed-start panel inside
    /// the card already shows that text in flow. The crash details
    /// modal still draws: it is a real modal, dimmed and centred,
    /// on every screen.
    pub(crate) fn draw_banners_on_connect(&mut self, root: &mut egui::Ui) {
        self.draw_banners_impl(root, true);
    }

    fn draw_banners_impl(&mut self, root: &mut egui::Ui, on_connect: bool) {
        let area = root.max_rect();
        // Transient notices dismiss themselves: an Info or
        // Error notice whose TTL has elapsed is cleared here
        // instead of being painted again, and while one is
        // standing the frame schedules its own repaint for the
        // moment the TTL runs out, so the dismissal lands even
        // when nothing else is animating.
        if let Some(notice) = &self.shell.notice {
            let now = std::time::Instant::now();
            if notice.is_expired_at(now) {
                self.shell.notice = None;
            } else if let Some(ttl) = notice.ttl() {
                let remaining = ttl.saturating_sub(now.duration_since(notice.created_at));
                root.ctx().request_repaint_after(remaining);
            }
        }
        // The bug center's log: every standing Error notice
        // is recorded once (deduped by its creation instant),
        // and the pending crash report from a previous run is
        // read off disk once, so both survive the banner's own
        // TTL instead of vanishing with it. Only the notice's
        // text, kind and creation instant are read here.
        let standing = self.shell.notice.clone();
        if let Some(notice) = &standing {
            if notice.kind == NoticeKind::Error {
                self.shell.bug_log.log_error(notice);
            }
        }
        self.shell.bug_log.load_crash_once();
        // One geometry for the whole notice system: a
        // popup-frame card spanning the banner column (the full
        // window on the main screens) with the usual 12.0
        // margins, stacked from the top with an 8.0 gap. Busy,
        // Error and Info notices and the crash banner all wear
        // this same card; there is no second toast geometry.
        let column = self.banner_column(area, on_connect);
        let card_w = column.width() - 24.0;
        let card_x = column.left() + 12.0;
        let mut y = area.top() + 12.0;

        // A notice never paints while the crash details modal is
        // open.
        let notice = self.shell.notice.clone().filter(|_| {
            !self.shell.crash_details_open
                && !(on_connect && self.session.live_start_error.as_deref() == self.notice_str())
        });
        // The strip is drawn first so the crash banner below
        // stacks under it instead of over it.
        let strip_notice = notice.clone();
        // An Error strip carries the auditable error report,
        // composed once here so the strip's two actions share
        // the exact text Copy and Report both use.
        let strip_report = strip_notice.as_ref().filter(|n| n.kind == NoticeKind::Error).map(|n| {
            self.error_report_for(
                n.report_message(),
                n.source.as_deref(),
                n.context.as_deref().unwrap_or("notice banner"),
            )
        });
        if let Some(notice) = &strip_notice {
            if let Some(strip_h) =
                self.draw_notice_strip(root, notice, strip_report.as_ref(), card_w, card_x, y)
            {
                y += strip_h + 8.0;
            }
        }

        if !on_connect && self.shell.crash_report.is_some() {
            // The crash banner shares the strip's geometry
            // exactly: the same card width in the same banner
            // column, stacked under the strip, its height its
            // own content's.
            let rect = egui::Rect::from_min_size(Pos2::new(card_x, y), Vec2::new(card_w, 0.0));
            egui::Area::new(egui::Id::unique("crash_banner"))
                .fixed_pos(rect.min)
                .order(egui::Order::Foreground)
                .show(root.ctx(), |ui| {
                    self.draw_crash_banner(ui, card_w);
                });
        }

        // Called unconditionally (while a report exists): the
        // modal's exit animation runs after its open flag drops,
        // and the phase machine inside decides whether anything
        // is drawn at all.
        if self.shell.crash_report.is_some() {
            self.draw_crash_details(root);
        }
    }

    /// The standing notice banner, drawn as a card at the top
    /// of the banner column (its width and left edge are the
    /// caller's card geometry) through the shared popup frame,
    /// like the crash banner. Applies its own actions when the
    /// frame closes: Copy puts the composed report on the
    /// clipboard, Report opens the prefilled issue, Retry runs
    /// the notice's action, the close button dismisses the
    /// notice. Returns the height it painted at, or None while
    /// its popup phase is fully closed.
    fn draw_notice_strip(
        &mut self,
        root: &mut egui::Ui,
        notice: &Notice,
        strip_report: Option<&core::error_report::ErrorReport>,
        card_w: f32,
        card_x: f32,
        y: f32,
    ) -> Option<f32> {
        let t = self.tokens();
        let banner_p =
            crate::anim::popup_phase(root.ctx(), "notice_banner", true)?;
        let slide = (1.0 - banner_p) * 10.0;
        let mut flags = (false, false, false, false);
        let mut strip_h = 0.0;
        egui::Area::new(egui::Id::unique("notice_strip"))
            .fixed_pos(Pos2::new(card_x, y - slide))
            .order(egui::Order::Foreground)
            .show(root.ctx(), |ui| {
                if banner_p < 0.999 {
                    ui.set_opacity(banner_p);
                }
                let frame = crate::theme::popup_frame(t).show(ui, |ui| {
                    ui.set_width(card_w - 24.0);
                    flags = self.notice_strip_content(ui, notice, strip_report.is_some());
                });
                strip_h = frame.response.rect.height();
            });
        let (dismiss, copy_report, send_report, retry) = flags;
        if let Some(report) = strip_report {
            if copy_report {
                root.ctx().copy_text(report.to_text());
                self.shell.error_copied_at = Some(std::time::Instant::now());
            } else if send_report {
                let url = report.issue_url();
                open_or_copy(self, root, &url);
            }
        }
        if retry {
            // The notice's one action, applied here where the
            // whole app is reachable: a resend re-dispatches the
            // failed echo's send, and the notice clears only
            // when the resend actually went out (a refused
            // resend keeps the failure, and its Retry, on
            // screen).
            if let Some(crate::state::NoticeAction::ResendFailedMessage(id)) = notice.action {
                if self.resend_failed_message(id) {
                    self.shell.notice = None;
                }
            }
        }
        if dismiss {
            self.shell.notice = None;
        }
        Some(strip_h)
    }

    /// The strip card's content, the one notice anatomy for
    /// every kind: a headline row, the message itself, and one
    /// action row. An Error headlines with the localized
    /// summary line in the danger token and then shows its
    /// actual message as the banner's own body text (never
    /// hidden behind its actions); a Busy or Info notice's text
    /// is its message and headlines as itself, with the shared
    /// spinner in front of a Busy one. The action row carries
    /// the notice's one action first (Retry, when the failed
    /// operation supports one) and, for an Error, Copy details
    /// / Report as secondary actions after it. Dismissal: an
    /// Error or Busy notice keeps the close button; an Info
    /// notice carries none, it dismisses itself when its TTL
    /// elapses, like the native snackbar. Returns
    /// `(dismiss, copy, report, retry)` for the caller to apply.
    fn notice_strip_content(
        &self,
        ui: &mut egui::Ui,
        notice: &Notice,
        has_report: bool,
    ) -> (bool, bool, bool, bool) {
        let t = self.tokens();
        let mut dismiss = false;
        let mut copy_report = false;
        let mut send_report = false;
        let mut retry = false;
        ui.horizontal(|ui| {
            if notice.kind == NoticeKind::Busy {
                crate::widgets::spinner(ui, 14.0);
                ui.add_space(SP_HALF);
            }
            let label = if notice.kind == NoticeKind::Error {
                RichText::new(crate::i18n::t("error.banner_title")).size(12.0).color(rgb(t.danger))
            } else {
                RichText::new(&notice.text).size(12.0)
            };
            ui.label(label);
            if notice.kind != NoticeKind::Info {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::widgets::icon_button(
                        ui,
                        t,
                        crate::icons::Icon::X,
                        28.0,
                        &crate::i18n::t("common.close"),
                        None,
                    )
                    .clicked()
                    {
                        dismiss = true;
                    }
                });
            }
        });
        if notice.kind == NoticeKind::Error {
            // The actual error message, in the banner itself:
            // the reader learns what failed without opening
            // anything. (The report the actions compose still
            // uses the report-safe form; see report_message.)
            ui.label(RichText::new(&notice.text).size(12.0));
        }
        if notice.action.is_some() || has_report {
            ui.add_space(SP_HALF);
            ui.horizontal(|ui| {
                if notice.action.is_some() {
                    if error_text_action(ui, &crate::i18n::t("notice.retry"), rgb(t.accent)) {
                        retry = true;
                    }
                    ui.add_space(SP_2_5);
                }
                if has_report {
                    if error_text_action(ui, &crate::i18n::t("error.copy_details"), rgb(t.accent)) {
                        copy_report = true;
                    }
                    ui.add_space(SP_2_5);
                    if error_text_action(ui, &crate::i18n::t("error.report"), rgb(t.accent)) {
                        send_report = true;
                    }
                    if self.error_copied_fresh() {
                        ui.add_space(SP_2_5);
                        ui.label(
                            RichText::new(crate::i18n::t("error.copied"))
                                .size(12.0)
                                .color(rgb(t.text_secondary)),
                        );
                    }
                }
            });
        }
        (dismiss, copy_report, send_report, retry)
    }

    /// The crash banner's content, shared by the overlay on the
    /// main screens and the in-flow slot in the connect column:
    /// a title, ONE human sentence, and its actions in the
    /// unified notice anatomy: the close icon dismisses (the
    /// notice strip's dismissal), Report is the one primary
    /// button, and View details is a quiet accent text action
    /// like the notice strip's secondary actions. The raw panic
    /// text is never the banner's body; it stays inside the
    /// report, behind View details, Report, and Copy.
    /// Returns the height the banner painted at.
    pub(crate) fn draw_crash_banner(&mut self, ui: &mut egui::Ui, width: f32) -> f32 {
        let t = self.tokens();
        let mut action: Option<&str> = None;
        // The shared popup frame like every floating surface:
        // the danger voice lives in the title's screen, not in
        // a frame stroke (design standard, hairline discipline).
        let banner = crate::theme::popup_frame(t).show(ui, |ui| {
            ui.set_width(width - 24.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(crate::i18n::t("crash.title")).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::widgets::icon_button(
                        ui,
                        t,
                        crate::icons::Icon::X,
                        28.0,
                        &crate::i18n::t("crash.dismiss"),
                        None,
                    )
                    .clicked()
                    {
                        action = Some("dismiss");
                    }
                });
            });
            ui.label(
                RichText::new(crate::i18n::t("crash.body")).size(12.0).color(rgb(t.text_secondary)),
            );
            ui.add_space(SP_1_5);
            ui.horizontal(|ui| {
                if crate::widgets::button(
                    ui,
                    t,
                    &crate::i18n::t("crash.report"),
                    crate::widgets::Btn::Primary,
                )
                .clicked()
                {
                    action = Some("report");
                }
                ui.add_space(SP_2_5);
                if error_text_action(ui, &crate::i18n::t("crash.details"), rgb(t.accent)) {
                    action = Some("details");
                }
            });
        });
        match action {
            Some("report") => {
                if let Some(report) = self.shell.crash_report.clone() {
                    let url = core::crash::crash_issue_url(&report);
                    open_or_copy(self, ui, &url);
                }
                self.dismiss_crash();
            }
            Some("details") => {
                self.shell.crash_copied = false;
                self.shell.crash_details_open = true;
            }
            Some("dismiss") => self.dismiss_crash(),
            _ => {}
        }
        banner.response.rect.height()
    }

    /// Dismisses the crash on both its faces: the banner
    /// state here and the bug center's entry for the same
    /// report, with the dismissal recorded on disk. Every
    /// banner-side exit (Dismiss, Report, the details
    /// modal's Report) funnels through here, and the
    /// center's dismiss/report clears the banner in return,
    /// so neither face can outlive the other.
    fn dismiss_crash(&mut self) {
        if let Some(report) = &self.shell.crash_report {
            let dir = backend::data_dir().join("crashes");
            let _ = core::crash::mark_seen(&dir, report.timestamp_unix);
            self.shell.bug_log.dismiss_crash_entry(report.timestamp_unix);
        }
        self.shell.crash_report = None;
        self.shell.crash_details_open = false;
        self.shell.crash_copied = false;
    }

    /// The crash details modal: compact and human. A title, one
    /// sentence naming the version that crashed, and the actions.
    /// The full report text (error, location, backtrace) is never
    /// the dialog body; it leaves only through Copy (clipboard)
    /// or Report on GitHub (the prefilled issue), by the user's
    /// choice. Copy confirms inside the dialog ("Copied"), never
    /// as a toast painted over it.
    fn draw_crash_details(&mut self, root: &mut egui::Ui) {
        let t = self.tokens();
        let Some(report) = self.shell.crash_report.clone() else {
            self.shell.crash_details_open = false;
            return;
        };
        // Visibility runs through the popup phase machine, like
        // every other modal: fade and scale in, the same motion
        // shorter on the way out. The report outlives the open
        // flag, so the exit run still has its content.
        let Some(det_p) = crate::anim::popup_phase(
            root.ctx(),
            "crash_details",
            self.shell.crash_details_open,
        ) else {
            return;
        };
        let exiting = !self.shell.crash_details_open;
        let area = root.max_rect();
        // The shared dialog chrome, the same values the
        // confirmation modal uses: the tinted modal backdrop
        // (a click on it closes, like every other dialog), the
        // dialog frame at radius 32 with 24 pt padding, the
        // dialog type scale (title 20, body 15), and the quiet
        // outline button for the safe action. There is no X
        // button: Esc, a backdrop click, or Close dismisses,
        // the one dismissal dialect every dialog in the app
        // speaks. (These helpers are the confirm-chrome lane's
        // dialog_frame / modal_backdrop, implemented here to
        // the same values; merge reconciliation keeps one copy.)
        let mut close = false;
        if !exiting && root.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        egui::Area::new(egui::Id::unique("crash_details_dim"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::ZERO)
            .show(root.ctx(), |ui| {
                let resp = ui.allocate_rect(area, egui::Sense::click());
                ui.painter().rect_filled(
                    area,
                    CornerRadius::ZERO,
                    crate::theme::modal_backdrop(t, det_p),
                );
                if resp.clicked() && !exiting {
                    close = true;
                }
            });
        // The dialog is the native 400 pt class on wide
        // windows, and never wider than the window minus the
        // same 12.0 side margins, so a portrait window never
        // clips it. Its height is its content's: no fixed
        // height, the frame sizes to what it carries.
        let width = (area.width() - 24.0).min(400.0);
        let (dialog_close, copy, report_it) =
            crash_details_dialog(root, t, det_p, width, self.shell.crash_copied, &report);
        close |= dialog_close;
        if copy && !exiting {
            root.ctx().copy_text(report.full_text());
            self.shell.crash_copied = true;
        }
        if report_it && !exiting {
            let url = core::crash::crash_issue_url(&report);
            open_or_copy(self, root, &url);
            self.dismiss_crash();
        }
        if close {
            self.shell.crash_details_open = false;
        }
    }
}

/// The crash details dialog itself: the shared dialog chrome around the crash title, the
/// versioned body, and the Close / Report / Copy actions. Returns (close, copy, report_it).
fn crash_details_dialog(
    root: &mut egui::Ui,
    t: core::theme::Tokens,
    det_p: f32,
    width: f32,
    copied: bool,
    report: &core::crash::CrashReport,
) -> (bool, bool, bool) {
    let mut close = false;
    let mut copy = false;
    let mut report_it = false;
    egui::Area::new(egui::Id::unique("crash_details"))
        .pivot(egui::Align2::CENTER_CENTER)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show(root.ctx(), |ui| {
            if det_p < 0.999 {
                ui.set_opacity(det_p);
            }
            let frame = crate::theme::dialog_frame(t).fill(crate::theme::popup_fill(t));
            let _modal = frame.show(ui, |ui| {
                ui.set_width(width - 48.0);
                ui.label(RichText::new(crate::i18n::t("crash.details_title")).size(20.0).strong());
                ui.add_space(crate::theme::SP_2);
                ui.label(
                    RichText::new(crate::i18n::tf(
                        "crash.details_body",
                        "version",
                        &report.app_version,
                    ))
                    .size(15.0)
                    .color(rgb(t.text_secondary)),
                );
                ui.add_space(crate::theme::SP_6);
                ui.horizontal(|ui| {
                    if crate::widgets::button(
                        ui,
                        t,
                        &crate::i18n::t("common.close"),
                        crate::widgets::Btn::Quiet,
                    )
                    .clicked()
                    {
                        close = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::widgets::button(
                            ui,
                            t,
                            &crate::i18n::t("crash.report"),
                            crate::widgets::Btn::Primary,
                        )
                        .clicked()
                        {
                            report_it = true;
                        }
                        let copy_label =
                            crate::i18n::t(if copied { "crash.copied" } else { "crash.copy" });
                        if crate::widgets::button(
                            ui,
                            t,
                            &copy_label,
                            crate::widgets::Btn::Secondary,
                        )
                        .clicked()
                        {
                            copy = true;
                        }
                    });
                });
            });
        });
    (close, copy, report_it)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Args;

    const URL: &str = "https://example.invalid/whatNext-test-link";

    fn demo_app(ctx: &egui::Context) -> App {
        let mut app = App::new(Args::parse(), ctx);
        // App::new may have attempted a real live start against
        // this machine's data dir (and left its failure notice
        // behind when that start refused); the test owns the
        // state from here and wants a clean demo shell.
        app.session.live = None;
        app.session.live_mode = false;
        app.shell.notice = None;
        app
    }

    fn no_browser(_: &str) -> std::io::Result<()> {
        Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no opener in the test rig"))
    }

    fn browser(_: &str) -> std::io::Result<()> {
        Ok(())
    }

    fn run(
        app: &mut App,
        ctx: &egui::Context,
        opener: fn(&str) -> std::io::Result<()>,
    ) -> egui::FullOutput {
        ctx.begin_pass(egui::RawInput::default());
        egui::Area::new(egui::Id::unique("open-or-copy-test")).show(ctx, |ui| {
            open_or_copy_with(app, ui, URL, opener);
        });
        let mut out = ctx.end_pass();
        // No renderer will ever apply this frame's texture
        // deltas; clear them so dropping the output is quiet.
        out.textures_delta.clear();
        out
    }

    fn copied_texts(out: &egui::FullOutput) -> Vec<&str> {
        out.platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                egui::OutputCommand::CopyText(s) => Some(s.as_str()),
                _ => None,
            })
            .collect()
    }

    /// The About page's Report a bug action (and the crash
    /// banner's report link) reach the browser through
    /// open_or_copy: when the opener fails, the exact URL
    /// must land on the clipboard and the user must be told.
    #[test]
    fn a_failed_open_copies_the_url_and_says_so() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        let out = run(&mut app, &ctx, no_browser);
        assert_eq!(copied_texts(&out), [URL], "the link lands on the clipboard instead");
        assert_eq!(
            app.notice_str(),
            Some("Could not open a browser, the link was copied to your clipboard.")
        );
    }

    /// The report an Error notice's actions carry: composed
    /// from the notice text, its source and context, the app
    /// version, and the demo session summary.
    #[test]
    fn an_error_report_from_a_notice_has_every_field() {
        let ctx = egui::Context::default();
        let app = demo_app(&ctx);
        let report = app.error_report_for(
            "Could not save the pasted image: disk full",
            Some("os error 28"),
            "attach: save pasted image",
        );
        let text = report.to_text();
        assert!(text.contains("Error: Could not save the pasted image: disk full"), "{text}");
        assert!(text.contains("Details: os error 28"), "{text}");
        assert!(text.contains("Where: attach: save pasted image"), "{text}");
        assert!(text.contains(&format!("App version: {}", env!("CARGO_PKG_VERSION"))), "{text}");
        assert!(text.contains("Session: mode=demo, connected=no, sync=not applicable"), "{text}");
        let url = report.issue_url();
        assert!(url.starts_with("https://github.com/t3z4/whatNext/issues/new?title="), "{url}");
    }

    fn draw_banners_frame(app: &mut App, ctx: &egui::Context) {
        let screen = egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        let mut out = ctx.run_ui(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("notice_banner_test_root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.draw_banners(&mut root);
        });
        out.textures_delta.clear();
    }

    /// A transient Info notice whose TTL has elapsed is gone
    /// after the banner pass: the auto-dismiss the native
    /// snackbar has, without any click.
    #[test]
    fn an_expired_info_notice_dismisses_itself_in_the_banner_pass() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        let mut notice = Notice::info("Link copied.");
        notice.created_at = std::time::Instant::now()
            - (crate::state::NOTICE_INFO_TTL + std::time::Duration::from_secs(1));
        app.shell.notice = Some(notice);
        draw_banners_frame(&mut app, &ctx);
        assert_eq!(app.shell.notice, None, "the expired notice cleared itself");
    }

    /// A fresh Info notice survives the banner pass, and a
    /// Busy notice survives however old it is.
    #[test]
    fn fresh_and_busy_notices_survive_the_banner_pass() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        app.shell.notice = Some(Notice::info("Link copied."));
        draw_banners_frame(&mut app, &ctx);
        assert_eq!(app.notice_str(), Some("Link copied."));
        let mut busy = Notice::busy("Sending...");
        busy.created_at = std::time::Instant::now() - std::time::Duration::from_secs(3600);
        app.shell.notice = Some(busy);
        draw_banners_frame(&mut app, &ctx);
        assert_eq!(app.notice_str(), Some("Sending..."));
    }

    /// Dismissing the crash banner also removes the bug
    /// center's entry for the same report: one item, two
    /// faces, neither outlives the other.
    #[test]
    fn dismissing_the_crash_banner_clears_the_center_entry() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        let report = core::crash::CrashReport {
            app_version: "0.6.0".to_owned(),
            os: "linux".to_owned(),
            arch: "x86_64".to_owned(),
            timestamp_unix: 42,
            panic_message: "boom".to_owned(),
            location: None,
            backtrace: String::new(),
        };
        app.shell.crash_report = Some(report.clone());
        app.shell.bug_log.entries.push(crate::bug_center::BugEntry {
            message: report.summary(),
            at_unix: report.timestamp_unix,
            area: crate::bug_center::BugArea::App,
            cause: crate::bug_center::LikelyCause::Unknown,
            kind: crate::bug_center::BugKind::Crash,
            crash: Some(report),
        });
        app.dismiss_crash();
        assert!(app.shell.crash_report.is_none());
        assert!(app.shell.bug_log.entries.is_empty(), "the center entry went with the banner");
    }

    /// When the opener succeeds, nothing is copied and no
    /// notice appears: the browser has the link.
    #[test]
    fn a_successful_open_leaves_clipboard_and_notice_alone() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        let out = run(&mut app, &ctx, browser);
        assert!(copied_texts(&out).is_empty());
        assert_eq!(app.shell.notice, None);
    }
}

//! Bug center: the collected error log, shown as a popup.
//!
//! Error notices today only flash by as a banner and then vanish
//! (their TTL dismisses them after ten seconds). The center keeps
//! them: the banner pass records every Error notice once, and the
//! rail's bug entry opens a popup over the current screen listing
//! what failed, where exactly, and how often. Once a notice is
//! logged, opening the center dismisses its toast: the entry is
//! the notice's home now, and the floating banner would only hide
//! the panel's own rows. Each entry offers
//! the same two actions the old per-strip report rig offered,
//! Copy details and Report on GitHub, composed through the shared
//! auditable report (`error_report_for`); opening the prefilled
//! issue sends nothing by itself. Crash reports from a previous
//! run (written to disk by the panic hook) are listed here too:
//! there is no crash banner or details modal, so this panel is
//! the sole crash surface. Dismissing or reporting the crash
//! entry records the dismissal on disk, so it does not return
//! on the next start.
//!
//! Precision: a notice raised with an exact origin
//! (`Notice::error_detailed`) carries subsystem, operation,
//! kind and cause chain into the entry and its report.
//! Repeated identical failures dedupe into one entry with a
//! count and first/last seen, instead of flooding the list.
//! Bare notices still derive a coarse area and likely cause
//! from the message text, labelled as derived.

use crate::empty_states::composed as empty;
use crate::icons::Icon;
use crate::state::{App, Notice, NoticeKind};
use crate::theme::{rgb, SP_1, SP_2, SP_3, TEXT_BODY2, TEXT_CAPTION};
use eframe::egui::{self, RichText};

/// Entries kept: the log is a session record, not an archive.
/// Older entries drop off the front once the cap is hit, so a
/// failure storm cannot grow the list without bound.
pub(crate) const MAX_KEPT_ENTRIES: usize = 50;

/// What kind of failure an entry records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BugKind {
    /// A transient Error notice the user saw as a banner.
    Error,
    /// A crash report from a previous run, read off disk.
    Crash,
}

/// Where the failure happened, derived from the error message
/// text (see [`error_area`]): the area is a classification of
/// what the message names, not a recorded call site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BugArea {
    Export,
    MessageSend,
    Media,
    Calls,
    Sync,
    Groups,
    App,
}

/// The likely cause, derived from the error message text (see
/// [`likely_cause`]): a best-effort label for what the message
/// points at, never a certainty. `Unknown` is the honest answer
/// when the text names no cause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LikelyCause {
    Storage,
    Network,
    Timeout,
    Permission,
    Missing,
    RateLimited,
    Send,
    Unknown,
}

/// One collected failure: the message as shown, when it
/// happened (unix seconds, local wall clock at display time),
/// and the derived area and likely cause.
#[derive(Debug, Clone)]
pub(crate) struct BugEntry {
    pub message: String,
    /// First sighting (unix seconds).
    pub at_unix: i64,
    /// Most recent sighting; equals `at_unix` until a repeat.
    pub last_unix: i64,
    /// How many times this same failure fired.
    pub count: u32,
    pub area: BugArea,
    pub cause: LikelyCause,
    pub kind: BugKind,
    /// Exact origin when the raising site knew it.
    pub origin: Option<core::error_report::ErrorOrigin>,
    /// Underlying source detail for the report.
    pub detail: Option<String>,
    /// The crash report behind a Crash entry, for its Copy and
    /// Report actions. None for Error entries.
    pub crash: Option<std::rc::Rc<core::crash::CrashReport>>,
}

/// The session's collected failures, plus the dedup and
/// seen bookkeeping the banner pass and the rail dot need.
#[derive(Debug, Default)]
pub(crate) struct BugLog {
    pub entries: Vec<BugEntry>,
    /// The `created_at` of the last notice logged: the banner
    /// pass sees the same standing notice every frame, and this
    /// is what keeps it to one entry.
    last_logged: Option<std::time::Instant>,
    /// How many entries the user has seen (the rail dot shows
    /// while entries stand past this count).
    seen_count: usize,
    /// Whether the pending crash report (if any) has been read
    /// off disk yet this session. Read once: the banner pass
    /// runs every frame and must not hit the disk every time.
    crash_loaded: bool,
}

impl BugLog {
    /// Records an Error notice, once per notice instance: a
    /// second sighting of the same standing notice (same
    /// `created_at`) is ignored, while a fresh notice, even
    /// with the same text, is a new occurrence and is kept.
    pub(crate) fn log_error(&mut self, notice: &Notice) {
        if notice.kind != NoticeKind::Error {
            return;
        }
        if self.last_logged == Some(notice.created_at) {
            return;
        }
        self.last_logged = Some(notice.created_at);
        let now = crate::state::now_unix() as i64;
        // Dedupe: the same failure firing again (same message
        // and same origin identity) folds into its entry with
        // a count and a fresh last-seen, newest first.
        let key = notice.origin.as_ref().map(|o| o.dedupe_key());
        if let Some(pos) = self.entries.iter().position(|e| {
            e.kind == BugKind::Error
                && e.message == notice.text
                && e.origin.as_ref().map(|o| o.dedupe_key()) == key
        }) {
            let mut entry = self.entries.remove(pos);
            entry.count += 1;
            entry.last_unix = now;
            if entry.detail.is_none() {
                entry.detail = notice.detail.clone();
            }
            self.entries.insert(0, entry);
            return;
        }
        self.entries.insert(
            0,
            BugEntry {
                message: notice.text.clone(),
                at_unix: now,
                last_unix: now,
                count: 1,
                area: error_area(&notice.text),
                cause: likely_cause(&notice.text),
                kind: BugKind::Error,
                origin: notice.origin.clone(),
                detail: notice.detail.clone(),
            },
        );
        self.trim();
    }

    /// Records the pending crash report from a previous run, if
    /// one stands and this session has not loaded it yet. The
    /// crash entry carries the report itself, so its Copy and
    /// Report actions use the crash's own prefilled issue.
    pub(crate) fn load_crash_once(&mut self) {
        if self.crash_loaded {
            return;
        }
        self.crash_loaded = true;
        let dir = backend::data_dir().join("crashes");
        if let Some(report) = core::crash::unseen_report(&dir) {
            let message = report.summary();
            let at_unix = report.timestamp_unix;
            self.entries.insert(
                0,
                BugEntry {
                    message,
                    at_unix,
                    last_unix: at_unix,
                    count: 1,
                    area: BugArea::App,
                    cause: LikelyCause::Unknown,
                    kind: BugKind::Crash,
                    origin: None,
                    detail: None,
                    crash: Some(std::rc::Rc::new(report)),
                },
            );
            self.trim();
        }
    }

    /// Drops the oldest entries past the cap. Entries are
    /// newest-first, so the tail is the oldest.
    fn trim(&mut self) {
        if self.entries.len() > MAX_KEPT_ENTRIES {
            self.entries.truncate(MAX_KEPT_ENTRIES);
            self.seen_count = self.seen_count.min(self.entries.len());
        }
    }

    /// Test-only direct insert, newest-first like the log.
    #[cfg(test)]
    fn push(&mut self, entry: BugEntry) {
        self.entries.insert(0, entry);
        self.trim();
    }

    /// Entries the user has not seen yet (the rail dot's count).
    pub(crate) fn unseen_count(&self) -> usize {
        self.entries.len().saturating_sub(self.seen_count)
    }

    /// Marks every current entry seen (opening the panel).
    pub(crate) fn mark_seen(&mut self) {
        self.seen_count = self.entries.len();
    }

    /// Drops every entry. Clearing the list is not a crash
    /// dismissal: it does not mark a crash seen, so the crash
    /// entry returns next start. Only dismissing or reporting
    /// the crash entry itself records the dismissal.
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.seen_count = 0;
    }

    /// Drops one entry by index. A crash entry also records the
    /// dismissal on disk, so it does not return next start.
    pub(crate) fn dismiss(&mut self, index: usize) {
        if index >= self.entries.len() {
            return;
        }
        if let Some(report) = &self.entries[index].crash {
            let dir = backend::data_dir().join("crashes");
            let _ = core::crash::mark_seen(&dir, report.timestamp_unix);
        }
        self.remove_entry(index);
    }

    /// Removes one entry, keeping the seen count honest: only
    /// a seen entry (before the seen watermark) lowers it.
    fn remove_entry(&mut self, index: usize) {
        self.entries.remove(index);
        if index < self.seen_count {
            self.seen_count -= 1;
        }
        self.seen_count = self.seen_count.min(self.entries.len());
    }
}

/// Where the failure happened, classified from the message
/// text: the human error sentences name the operation ("Export
/// failed", "The message was not sent", "no call waiting"), so
/// the area follows the most specific noun the text carries.
/// The order is most-specific first: an export of an image is
/// an export, a group admin failure is a group failure even
/// when the sentence also says "message".
pub(crate) fn error_area(message: &str) -> BugArea {
    let m = message.to_lowercase();
    if m.contains("export") {
        BugArea::Export
    } else if m.contains("call") {
        BugArea::Calls
    } else if m.contains("sync") {
        BugArea::Sync
    } else if m.contains("group") || m.contains("channel") || m.contains("community") {
        BugArea::Groups
    } else if m.contains("image")
        || m.contains("photo")
        || m.contains("video")
        || m.contains("media")
        || m.contains("sticker")
        || m.contains("file")
        || m.contains("download")
        || m.contains("save")
    {
        BugArea::Media
    } else if m.contains("send") || m.contains("sent") || m.contains("message") {
        BugArea::MessageSend
    } else {
        BugArea::App
    }
}

/// The likely cause, classified from the message text. The
/// check order is the same one the human-error sentences are
/// written in: a storage sentence ("disk full") names its cause
/// before any other noun, a connection sentence before a
/// timeout, and a send sentence last, so "The message was not
/// sent" reads Send only when no sharper cause fired first.
pub(crate) fn likely_cause(message: &str) -> LikelyCause {
    let m = message.to_lowercase();
    if m.contains("disk full") || m.contains("no space") || m.contains("storage") {
        LikelyCause::Storage
    } else if m.contains("connection")
        || m.contains("internet")
        || m.contains("offline")
        || m.contains("network")
        || m.contains("dropped")
    {
        LikelyCause::Network
    } else if m.contains("timed out") || m.contains("timeout") || m.contains("took too long") {
        LikelyCause::Timeout
    } else if m.contains("permission")
        || m.contains("denied")
        || m.contains("refused")
        || m.contains("not authorized")
        || m.contains("forbidden")
        || m.contains("admin")
    {
        LikelyCause::Permission
    } else if m.contains("not found") || m.contains("missing") || m.contains("no such") {
        LikelyCause::Missing
    } else if m.contains("rate limit") {
        LikelyCause::RateLimited
    } else if m.contains("not sent") || m.contains("failed to send") || m.contains("could not send")
    {
        LikelyCause::Send
    } else {
        LikelyCause::Unknown
    }
}

/// When an entry happened, in the reader's words: the day label
/// ("Today", "Yesterday", or the full date) plus the local clock
/// time, the same pair the chat list uses for its rows.
pub(crate) fn format_when(at_unix: i64) -> String {
    format!("{}, {}", crate::live::fmt_day(at_unix), crate::live::fmt_time(at_unix))
}

/// The locale key for an area label.
fn area_key(area: BugArea) -> &'static str {
    match area {
        BugArea::Export => "bug_center.area_export",
        BugArea::MessageSend => "bug_center.area_send",
        BugArea::Media => "bug_center.area_media",
        BugArea::Calls => "bug_center.area_calls",
        BugArea::Sync => "bug_center.area_sync",
        BugArea::Groups => "bug_center.area_groups",
        BugArea::App => "bug_center.area_app",
    }
}

/// The locale key for a likely-cause label.
fn cause_key(cause: LikelyCause) -> &'static str {
    match cause {
        LikelyCause::Storage => "bug_center.cause_storage",
        LikelyCause::Network => "bug_center.cause_network",
        LikelyCause::Timeout => "bug_center.cause_timeout",
        LikelyCause::Permission => "bug_center.cause_permission",
        LikelyCause::Missing => "bug_center.cause_missing",
        LikelyCause::RateLimited => "bug_center.cause_rate_limited",
        LikelyCause::Send => "bug_center.cause_send",
        LikelyCause::Unknown => "bug_center.cause_unknown",
    }
}

/// One small text action in an entry's action row: a plain
/// accent label with a click sense and the pointing hand, no
/// fill and no new chrome, the notice strip's own action voice.
fn text_action(ui: &mut egui::Ui, label: &str, color: egui::Color32) -> bool {
    ui.add(
        egui::Label::new(RichText::new(label).size(TEXT_CAPTION).color(color))
            .sense(egui::Sense::click()),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
    .clicked()
}

/// The bug center popup: a centered modal over the current
/// screen (owner ruling: a popup, not a list panel replacing
/// the chat list), dim backdrop, native dialog frame, the
/// complete bug surface inside: entries with exact origin,
/// dedupe count and first/last seen, Copy, Report, dismiss,
/// clear all, and the empty state's Report a bug action.
/// Backdrop click, Escape, or the close button dismisses it;
/// the screen underneath never changes.
pub(crate) fn draw_bug_center_popup(app: &mut App, ctx: &egui::Context) {
    if !app.shell.bug_center_open {
        return;
    }
    let t = app.tokens();
    // The standing Error notice is the toast this popup
    // replaces once logged: clear it so it cannot hide the
    // popup's own rows.
    let standing = app.shell.notice.clone();
    if let Some(notice) = &standing {
        if notice.kind == NoticeKind::Error
            && app.shell.bug_log.last_logged == Some(notice.created_at)
        {
            app.shell.notice = None;
        }
    }
    app.shell.bug_log.mark_seen();
    let entries = app.shell.bug_log.entries.clone();
    let mut close = false;
    let mut clear = false;
    let mut copy_idx: Option<usize> = None;
    let mut report_idx: Option<usize> = None;
    let mut dismiss_idx: Option<usize> = None;
    let mut report_bug = false;
    egui::Area::new(egui::Id::unique("bug_center_dim"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::Pos2::ZERO)
        .show(ctx, |ui| {
            let screen = ui.ctx().content_rect();
            let resp = ui.allocate_rect(screen, egui::Sense::click());
            ui.painter().rect_filled(screen, 0.0, crate::theme::modal_dim(1.0));
            if resp.clicked() {
                close = true;
            }
        });
    egui::Area::new(egui::Id::unique("bug_center_popup"))
        .pivot(egui::Align2::CENTER_CENTER)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            crate::theme::dialog_frame(t).show(ui, |ui| {
                let width = (ctx.content_rect().width() - 48.0).clamp(320.0, 560.0);
                ui.set_width(width);
                ui.horizontal(|ui| {
                    crate::widgets::panel_title(ui, t, &crate::i18n::t("nav.bug_center"));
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
                            close = true;
                        }
                        if !entries.is_empty()
                            && text_action(
                                ui,
                                &crate::i18n::t("bug_center.clear_all"),
                                rgb(t.accent),
                            )
                        {
                            clear = true;
                        }
                    });
                });
                ui.add_space(SP_2);
                if entries.is_empty() {
                    if bug_center_empty(ui, t) {
                        report_bug = true;
                    }
                } else {
                    let max_h = (ctx.content_rect().height() - 220.0).clamp(200.0, 560.0);
                    egui::ScrollArea::vertical().max_height(max_h).show(ui, |ui| {
                        for (i, entry) in entries.iter().enumerate() {
                            bug_entry_row(
                                app,
                                ui,
                                entry,
                                i,
                                &mut copy_idx,
                                &mut report_idx,
                                &mut dismiss_idx,
                                t,
                            );
                            if i + 1 < entries.len() {
                                ui.add_space(SP_3);
                            }
                        }
                    });
                }
            });
        });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = true;
    }
    if close {
        app.shell.bug_center_open = false;
    }
    if clear {
        app.shell.bug_log.clear();
    }
    if let Some(i) = dismiss_idx {
        app.shell.bug_log.dismiss(i);
    }
    if let Some(i) = copy_idx {
        copy_bug_report(app, i, &entries, ctx);
    }
    if let Some(i) = report_idx {
        report_bug_on_github(app, i, &entries, ctx);
        if entries.get(i).map(|e| e.kind) == Some(BugKind::Crash) {
            app.shell.bug_log.dismiss(i);
        }
    }
    if report_bug {
        let url = core::crash::bug_issue_url();
        crate::crash_ui::open_or_copy_ctx(app, ctx, &url);
    }
}

/// The empty center: the composed native anatomy every other
/// list panel uses (glyph disc, title, caption, and the Report
/// a bug action centered under it). The bare top-left label
/// this replaces read as stray text, not an empty state.
/// Returns whether the action was clicked.
fn bug_center_empty(ui: &mut egui::Ui, t: core::theme::Tokens) -> bool {
    ui.add_space((ui.available_height() * 0.22).max(0.0));
    empty(ui, t, Icon::BugReport, "bug_center.empty", "bug_center.empty_caption");
    ui.add_space(SP_2);
    // The action centres on the same line as the title: a
    // plain link in a centred layout allocates the full
    // width and paints at its left, off the centre line.
    let label = crate::i18n::t("bug_center.report_bug");
    let font = egui::FontId::proportional(14.0);
    let text_w = ui
        .ctx()
        .fonts_mut(|f| f.layout_no_wrap(label.clone(), font.clone(), rgb(t.accent)).size().x);
    let mut clicked = false;
    ui.vertical_centered(|ui| {
        let (rect, resp) =
            ui.allocate_exact_size(egui::Vec2::new(text_w, 20.0), egui::Sense::click());
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            &label,
            font.clone(),
            rgb(t.accent),
        );
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            clicked = true;
        }
    });
    clicked
}

/// One entry's rows: the message itself, the meta line
/// (when, area, likely cause), and the Copy / Report /
/// dismiss actions. A crash entry's meta line names the
/// crash instead of guessing a cause.
#[allow(clippy::too_many_arguments)]
fn bug_entry_row(
    app: &App,
    ui: &mut egui::Ui,
    entry: &BugEntry,
    index: usize,
    copy_idx: &mut Option<usize>,
    report_idx: &mut Option<usize>,
    dismiss_idx: &mut Option<usize>,
    t: core::theme::Tokens,
) {
    ui.label(RichText::new(&entry.message).size(TEXT_BODY2));
    ui.add_space(SP_1);
    let meta = if entry.kind == BugKind::Crash {
        format!("{} · {}", format_when(entry.at_unix), crate::i18n::t("bug_center.crash"))
    } else if let Some(origin) = &entry.origin {
        // Exact origin, not a guessed area.
        format!(
            "{}/{} · {}",
            origin.subsystem, origin.operation, origin.kind
        )
    } else {
        format!(
            "{} · {}: {}",
            crate::i18n::t(area_key(entry.area)),
            crate::i18n::t("bug_center.likely"),
            crate::i18n::t(cause_key(entry.cause)),
        )
    };
    let seen = if entry.count > 1 {
        format!(
            "{} ×{} · {} {} · {} {}",
            crate::i18n::t("bug_center.seen"),
            entry.count,
            crate::i18n::t("bug_center.first"),
            format_when(entry.at_unix),
            crate::i18n::t("bug_center.last"),
            format_when(entry.last_unix),
        )
    } else {
        format_when(entry.at_unix)
    };
    ui.label(RichText::new(meta).size(TEXT_CAPTION).color(rgb(t.text_secondary)));
    ui.label(RichText::new(seen).size(TEXT_CAPTION).color(rgb(t.text_secondary)));
    ui.add_space(SP_1);
    ui.horizontal(|ui| {
        if text_action(ui, &crate::i18n::t("error.copy_details"), rgb(t.accent)) {
            *copy_idx = Some(index);
        }
        ui.add_space(SP_2);
        if text_action(ui, &crate::i18n::t("error.report"), rgb(t.accent)) {
            *report_idx = Some(index);
        }
        if app.error_copied_fresh() {
            ui.add_space(SP_2);
            ui.label(
                RichText::new(crate::i18n::t("error.copied"))
                    .size(TEXT_CAPTION)
                    .color(rgb(t.text_secondary)),
            );
        }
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
                *dismiss_idx = Some(index);
            }
        });
    });
}

/// Copies one entry's full report text to the clipboard:
/// the auditable error report for an Error entry, the
/// crash report text for a Crash entry. Runs after the
/// panel closes, where the outer Ui is free for the copy.
fn copy_bug_report(app: &mut App, index: usize, entries: &[BugEntry], ctx: &egui::Context) {
    let Some(entry) = entries.get(index) else {
        return;
    };
    let text = match (&entry.kind, &entry.crash) {
        (BugKind::Crash, Some(report)) => report.full_text(),
        _ => app
            .error_report_detailed(
                &entry.message,
                entry.detail.as_deref(),
                crate::i18n::t(area_key(entry.area)).as_str(),
                entry.origin.clone(),
                entry.count,
                Some(entry.at_unix),
                Some(entry.last_unix),
            )
            .to_text(),
    };
    ctx.copy_text(text);
    app.shell.error_copied_at = Some(std::time::Instant::now());
}

/// Opens one entry's prefilled GitHub issue in the
/// browser (through the shared open-or-copy helper, so a
/// missing browser copies the link instead). Opening
/// sends nothing: the user reviews the prefilled issue
/// and submits it themselves. Runs after the panel
/// closes, where the outer Ui is free for the open.
fn report_bug_on_github(app: &mut App, index: usize, entries: &[BugEntry], ctx: &egui::Context) {
    let Some(entry) = entries.get(index) else {
        return;
    };
    let url = match (&entry.kind, &entry.crash) {
        (BugKind::Crash, Some(report)) => core::crash::crash_issue_url(report.as_ref()),
        _ => app
            .error_report_detailed(
                &entry.message,
                entry.detail.as_deref(),
                crate::i18n::t(area_key(entry.area)).as_str(),
                entry.origin.clone(),
                entry.count,
                Some(entry.at_unix),
                Some(entry.last_unix),
            )
            .issue_url(),
    };
    crate::crash_ui::open_or_copy_ctx(app, ctx, &url);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Args;
    use eframe::egui::{Pos2, Vec2};

    fn notice(text: &str) -> Notice {
        Notice::error(text.to_owned())
    }

    /// A fresh App whose session is cleared to demo state, so
    /// the test owns the shell from here.
    fn demo_app(ctx: &egui::Context) -> App {
        let mut app = App::new(Args::from_env(), ctx);
        app.session.live = None;
        app.session.live_mode = false;
        app.shell.notice = None;
        app
    }

    fn draw_banners_frame(app: &mut App, ctx: &egui::Context) {
        let screen = egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        let mut out = ctx.run_ui(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("bug_center_banner_test_root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.draw_banners(&mut root);
        });
        out.textures_delta.clear();
    }

    fn draw_center_frame(app: &mut App, ctx: &egui::Context) {
        let screen = egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        let mut out = ctx.run_ui(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("bug_center_panel_test_root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.shell.bug_center_open = true;
            draw_bug_center_popup(app, &root.ctx().clone());
        });
        out.textures_delta.clear();
    }

    /// The panel dismisses a notice only once the banner pass
    /// has logged it: the first paint must keep an unlogged
    /// notice (the hook runs after the panel in the frame),
    /// and the next paint, with the entry in the log, clears
    /// the toast so it stops hiding the panel's own rows.
    #[test]
    fn opening_the_center_dismisses_a_logged_notice_only() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        app.shell.notice = Some(notice("Export failed: the export worker stopped."));
        draw_center_frame(&mut app, &ctx);
        assert!(app.shell.notice.is_some(), "an unlogged notice must survive the first paint");
        draw_banners_frame(&mut app, &ctx);
        let errors: Vec<&BugEntry> =
            app.shell.bug_log.entries.iter().filter(|e| e.kind == BugKind::Error).collect();
        assert_eq!(errors.len(), 1, "the banner pass logs it");
        draw_center_frame(&mut app, &ctx);
        assert!(app.shell.notice.is_none(), "a logged notice is dismissed once the center opens");
        let errors: Vec<&BugEntry> =
            app.shell.bug_log.entries.iter().filter(|e| e.kind == BugKind::Error).collect();
        assert_eq!(errors.len(), 1, "dismissing the toast keeps the entry");
    }

    /// The log hook's contract, end to end: an Error notice
    /// standing when the banner pass runs lands in the bug log
    /// once, classified, and a second frame does not log it
    /// again. (On the pre-feature tree this test cannot even
    /// compile: there is no bug log to read. That is the red.)
    #[test]
    fn an_error_notice_is_logged_once_by_the_banner_pass() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        app.shell.notice = Some(notice("Export failed: the export worker stopped."));
        draw_banners_frame(&mut app, &ctx);
        let errors: Vec<&BugEntry> =
            app.shell.bug_log.entries.iter().filter(|e| e.kind == BugKind::Error).collect();
        assert_eq!(errors.len(), 1, "the standing error is logged");
        assert_eq!(errors[0].area, BugArea::Export);
        assert_eq!(errors[0].cause, LikelyCause::Unknown);
        draw_banners_frame(&mut app, &ctx);
        let errors: Vec<&BugEntry> =
            app.shell.bug_log.entries.iter().filter(|e| e.kind == BugKind::Error).collect();
        assert_eq!(errors.len(), 1, "a second frame must not log it again");
    }

    /// The empty center paints the composed anatomy (title,
    /// caption, centered report action), not the old bare
    /// one-sentence label at the panel's top-left.
    #[test]
    fn the_empty_center_paints_title_caption_and_report_action() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = demo_app(&ctx);
        app.shell.bug_log.clear();
        let screen = egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));
        let mut shapes = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            let mut out = ctx.run_ui(input, |ctx| {
                let mut root = egui::Ui::new(
                    ctx.clone(),
                    egui::Id::unique("bug_center_empty_test_root"),
                    egui::UiBuilder::new().max_rect(screen),
                );
                app.shell.bug_center_open = true;
                draw_bug_center_popup(&mut app, &root.ctx().clone());
            });
            out.textures_delta.clear();
            shapes = out.shapes;
        }
        let painted: Vec<(String, f32)> = shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => {
                    Some((text.galley.job.text.clone(), text.pos.x + text.galley.rect.center().x))
                }
                _ => None,
            })
            .collect();
        for want in ["No errors yet", "When something fails, it shows up here.", "Report a bug"] {
            assert!(painted.iter().any(|(text, _)| text == want), "{want} paints: {painted:?}");
        }
        assert!(
            !painted.iter().any(|(text, _)| text.contains("No errors yet. When")),
            "the legacy bare sentence is gone: {painted:?}"
        );
        // Title and action share one center line, well right of
        // the panel inset a top-left label would hug.
        let center =
            |want: &str| painted.iter().find(|(text, _)| text == want).map(|(_, x)| *x).unwrap();
        assert!((center("No errors yet") - center("Report a bug")).abs() < 2.0, "{painted:?}");
        assert!(center("No errors yet") > 100.0, "centered, not top-left: {painted:?}");
    }

    #[test]
    fn classifiers_read_the_real_notice_texts() {
        // (message, area, cause): every row is a sentence the
        // app actually raises, via human_error or a call site.
        let cases: &[(&str, BugArea, LikelyCause)] = &[
            ("Export failed: the export worker stopped.", BugArea::Export, LikelyCause::Unknown),
            ("Could not save the pasted image: disk full.", BugArea::Media, LikelyCause::Storage),
            (
                "The connection had a problem. Check your internet and try again.",
                BugArea::App,
                LikelyCause::Network,
            ),
            (
                "The connection dropped. Check your internet and try again.",
                BugArea::App,
                LikelyCause::Network,
            ),
            (
                "That chat address was not accepted. The message was not sent.",
                BugArea::MessageSend,
                LikelyCause::Send,
            ),
            ("There is no call waiting to answer.", BugArea::Calls, LikelyCause::Unknown),
            ("That action needs a group admin.", BugArea::Groups, LikelyCause::Permission),
            (
                "WhatsApp is rate limiting this account. Wait a while and try again.",
                BugArea::App,
                LikelyCause::RateLimited,
            ),
            (
                "WhatsApp refused that action for this account.",
                BugArea::App,
                LikelyCause::Permission,
            ),
            ("Bundle export failed: channel closed", BugArea::Export, LikelyCause::Unknown),
            (
                "That link is not a whatNext link this build can open.",
                BugArea::App,
                LikelyCause::Unknown,
            ),
        ];
        for (text, area, cause) in cases {
            assert_eq!(error_area(text), *area, "{text}");
            assert_eq!(likely_cause(text), *cause, "{text}");
        }
    }

    #[test]
    fn repeated_identical_errors_dedupe_into_one_entry_with_a_count() {
        let mut log = BugLog::default();
        let first = notice("Export failed: the export worker stopped.");
        log.log_error(&first);
        log.log_error(&first);
        assert_eq!(log.entries.len(), 1, "the banner pass sees one notice every frame");
        assert_eq!(log.entries[0].count, 1, "same standing notice is not a repeat");
        // The owner's screenshot case: the same channel
        // directory error at 09:00, 09:24 and 11:29 is ONE
        // entry seen three times, not three rows.
        for _ in 0..2 {
            log.log_error(&notice("Export failed: the export worker stopped."));
        }
        assert_eq!(log.entries.len(), 1, "identical repeats dedupe");
        assert_eq!(log.entries[0].count, 3);
        assert!(log.entries[0].last_unix >= log.entries[0].at_unix);
        log.log_error(&notice("A different failure."));
        assert_eq!(log.entries.len(), 2, "a different failure is its own entry");
        assert_eq!(log.entries[0].message, "A different failure.", "newest first");
        log.mark_seen();
        assert_eq!(log.unseen_count(), 0, "opening the popup clears the dot");
    }

    #[test]
    fn detailed_notice_origin_reaches_the_entry() {
        let mut log = BugLog::default();
        log.log_error(&Notice::error_detailed(
            "Could not load the recommended channels.",
            core::error_report::ErrorOrigin::new(
                "channels",
                "fetch_channel_directory",
                "directory request refused",
                vec!["MEX GraphQL error: code=403".to_owned()],
            ),
            "MEX GraphQL error: code=403",
        ));
        let entry = &log.entries[0];
        let origin = entry.origin.as_ref().expect("origin recorded");
        assert_eq!(origin.subsystem, "channels");
        assert_eq!(origin.operation, "fetch_channel_directory");
        assert_eq!(entry.detail.as_deref(), Some("MEX GraphQL error: code=403"));
    }

    #[test]
    fn info_and_busy_notices_never_log() {
        let mut log = BugLog::default();
        log.log_error(&Notice::info("Link copied."));
        log.log_error(&Notice::busy("Sending..."));
        assert!(log.entries.is_empty(), "only failures belong in the center");
    }

    #[test]
    fn the_log_caps_at_fifty_and_drops_the_oldest() {
        let mut log = BugLog::default();
        for i in 0..MAX_KEPT_ENTRIES + 3 {
            log.log_error(&notice(&format!("Failure {i}")));
        }
        assert_eq!(log.entries.len(), MAX_KEPT_ENTRIES);
        assert_eq!(log.entries[0].message, "Failure 52", "newest first");
        assert_eq!(
            log.entries[MAX_KEPT_ENTRIES - 1].message,
            "Failure 3",
            "the oldest three dropped"
        );
    }

    fn crash_report() -> core::crash::CrashReport {
        core::crash::CrashReport {
            app_version: "0.6.0".to_owned(),
            os: "linux".to_owned(),
            arch: "x86_64".to_owned(),
            timestamp_unix: 42,
            panic_message: "boom".to_owned(),
            location: None,
            backtrace: String::new(),
            thread: Some("main".to_owned()),
            subsystem: Some("ui".to_owned()),
        }
    }

    fn crash_entry(report: &core::crash::CrashReport) -> BugEntry {
        BugEntry {
            message: report.summary(),
            at_unix: report.timestamp_unix,
            last_unix: report.timestamp_unix,
            count: 1,
            area: BugArea::App,
            cause: LikelyCause::Unknown,
            kind: BugKind::Crash,
            origin: None,
            detail: None,
            crash: Some(std::rc::Rc::new(report.clone())),
        }
    }

    /// The center is the sole crash surface: dismissing the
    /// crash entry removes only it, keeps the seen count
    /// honest, and leaves unrelated entries untouched. The
    /// disk dismissal itself is `core::crash::mark_seen`,
    /// called by `BugLog::dismiss` for a crash entry.
    #[test]
    fn dismissing_the_crash_entry_clears_only_it() {
        let mut log = BugLog::default();
        let report = crash_report();
        log.push(crash_entry(&report));
        log.log_error(&notice("Export failed."));
        assert_eq!(log.unseen_count(), 2);
        log.dismiss(1);
        assert_eq!(log.entries.len(), 1, "only the crash entry went");
        assert_eq!(log.entries[0].kind, BugKind::Error);
        assert_eq!(log.unseen_count(), 1, "the unseen count drops with it");
        // A seen crash entry dismissed after the panel opened
        // keeps the unseen count honest the other way.
        log.push(crash_entry(&report));
        log.mark_seen();
        assert_eq!(log.unseen_count(), 0);
        log.dismiss(0);
        assert_eq!(log.entries.len(), 1);
        assert_eq!(log.unseen_count(), 0);
    }

    #[test]
    fn dismissing_one_entry_keeps_the_rest() {
        let mut log = BugLog::default();
        log.log_error(&notice("First failure"));
        log.log_error(&notice("Second failure"));
        log.dismiss(0);
        assert_eq!(log.entries.len(), 1);
        assert_eq!(log.entries[0].message, "First failure");
        log.dismiss(99);
        assert_eq!(log.entries.len(), 1, "an out-of-range dismiss is a no-op");
    }
}

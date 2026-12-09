//! The bug center popup surface: centered modal over the
//! current screen with the complete bug list inside.

use super::*;
use crate::state::App;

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
                let (want_close, want_clear) = popup_header(ui, t, !entries.is_empty());
                close |= want_close;
                clear |= want_clear;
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


/// The popup header: title, clear-all, close.
fn popup_header(ui: &mut egui::Ui, t: core::theme::Tokens, has_entries: bool) -> (bool, bool) {
    let mut close = false;
    let mut clear = false;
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
            if has_entries
                && text_action(ui, &crate::i18n::t("bug_center.clear_all"), rgb(t.accent))
            {
                clear = true;
            }
        });
    });
    (close, clear)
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
        format!("{}/{} · {}", origin.subsystem, origin.operation, origin.kind)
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


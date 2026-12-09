//! The bug center popup surface: centered modal over the
//! current screen with the complete issue list inside.
//!
//! Simple for the user: a plain grouped list and one-tap
//! Report. Advanced for the developer: search, state
//! filter, severity, expandable origin/chain/fingerprint
//! detail, state controls, GitHub-ready markdown copy, and
//! a diagnostic bundle export.

use super::*;
use crate::state::App;

/// Actions collected during one popup paint, applied after
/// the areas close so the log can mutate freely.
#[derive(Default)]
struct PopupActions {
    close: bool,
    clear: bool,
    copy_idx: Option<usize>,
    copy_markdown_idx: Option<usize>,
    report_idx: Option<usize>,
    dismiss_idx: Option<usize>,
    report_bug: bool,
    report_all: bool,
    copy_bundle: bool,
    export_bundle: bool,
    toggle_expand: Option<String>,
    set_state: Option<(usize, IssueState)>,
    cycle_severity: Option<usize>,
}

/// The bug center popup: a centered modal over the current
/// screen (owner ruling: a popup, not a list panel replacing
/// the chat list), dim backdrop, native dialog frame, the
/// complete issue surface inside. Backdrop click, Escape, or
/// the close button dismisses it; the screen underneath
/// never changes.
pub(crate) fn draw_bug_center_popup(app: &mut App, ctx: &egui::Context) {
    if !app.shell.bug_log.open {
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
    let groups = app.shell.bug_log.visible_groups();
    let visible: Vec<usize> = groups.iter().flat_map(|(_, m)| m.iter().copied()).collect();
    let (total, new, critical) = app.shell.bug_log.summary_counts();
    let mut query = app.shell.bug_log.query.clone();
    let mut filter = app.shell.bug_log.filter;
    let expanded = app.shell.bug_log.expanded.clone();
    let copied_fresh = app.error_copied_fresh();
    let mut actions = PopupActions::default();
    egui::Area::new(egui::Id::unique("bug_center_dim"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::Pos2::ZERO)
        .show(ctx, |ui| {
            let screen = ui.ctx().content_rect();
            let resp = ui.allocate_rect(screen, egui::Sense::click());
            ui.painter().rect_filled(screen, 0.0, crate::theme::modal_dim(1.0));
            if resp.clicked() {
                actions.close = true;
            }
        });
    egui::Area::new(egui::Id::unique("bug_center_popup"))
        .pivot(egui::Align2::CENTER_CENTER)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            crate::theme::dialog_frame(t).show(ui, |ui| {
                let width = (ctx.content_rect().width() - 32.0).clamp(240.0, 560.0);
                ui.set_width(width);
                let (want_close, want_clear) = popup_header(ui, t, !entries.is_empty());
                actions.close |= want_close;
                actions.clear |= want_clear;
                ui.add_space(SP_2);
                if entries.is_empty() {
                    if bug_center_empty(ui, t) {
                        actions.report_bug = true;
                    }
                } else {
                    let summary = crate::i18n::t("bug_center.summary")
                        .replace("{total}", &total.to_string())
                        .replace("{new}", &new.to_string())
                        .replace("{critical}", &critical.to_string());
                    ui.label(
                        RichText::new(summary).size(TEXT_CAPTION).color(rgb(t.text_secondary)),
                    );
                    ui.add_space(SP_2);
                    ui.add(
                        egui::TextEdit::singleline(&mut query)
                            .hint_text(crate::i18n::t("bug_center.search_hint"))
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(SP_2);
                    ui.horizontal_wrapped(|ui| {
                        for candidate in IssueFilter::ALL {
                            let label = crate::i18n::t(filter_key(candidate));
                            let selected = filter == candidate;
                            let text = if selected {
                                RichText::new(label)
                                    .size(TEXT_CAPTION)
                                    .color(rgb(t.accent))
                                    .strong()
                            } else {
                                RichText::new(label).size(TEXT_CAPTION).color(rgb(t.text_secondary))
                            };
                            if ui
                                .add(egui::Label::new(text).sense(egui::Sense::click()))
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                filter = candidate;
                            }
                            ui.add_space(SP_2);
                        }
                    });
                    ui.add_space(SP_2);
                    ui.horizontal_wrapped(|ui| {
                        if text_action(ui, &crate::i18n::t("bug_center.report_all"), rgb(t.accent))
                        {
                            actions.report_all = true;
                        }
                        ui.add_space(SP_2);
                        if text_action(ui, &crate::i18n::t("bug_center.copy_bundle"), rgb(t.accent))
                        {
                            actions.copy_bundle = true;
                        }
                        ui.add_space(SP_2);
                        if text_action(
                            ui,
                            &crate::i18n::t("bug_center.export_bundle"),
                            rgb(t.accent),
                        ) {
                            actions.export_bundle = true;
                        }
                        if copied_fresh {
                            ui.add_space(SP_2);
                            ui.label(
                                RichText::new(crate::i18n::t("error.copied"))
                                    .size(TEXT_CAPTION)
                                    .color(rgb(t.text_secondary)),
                            );
                        }
                    });
                    ui.add_space(SP_3);
                    if visible.is_empty() {
                        ui.label(
                            RichText::new(crate::i18n::t("bug_center.no_matches"))
                                .size(TEXT_BODY2)
                                .color(rgb(t.text_secondary)),
                        );
                    } else {
                        let max_h = (ctx.content_rect().height() - 320.0).clamp(120.0, 520.0);
                        egui::ScrollArea::vertical().max_height(max_h).show(ui, |ui| {
                            for (group, members) in &groups {
                                ui.label(
                                    RichText::new(group_label(group))
                                        .size(TEXT_CAPTION)
                                        .color(rgb(t.text_secondary))
                                        .strong(),
                                );
                                ui.add_space(SP_1);
                                for (pos, index) in members.iter().enumerate() {
                                    bug_entry_row(
                                        ui,
                                        &entries[*index],
                                        *index,
                                        expanded.as_deref()
                                            == Some(entries[*index].fingerprint().as_str()),
                                        &mut actions,
                                        t,
                                    );
                                    if pos + 1 < members.len() {
                                        ui.add_space(SP_3);
                                    }
                                }
                                ui.add_space(SP_3);
                            }
                        });
                    }
                }
            });
        });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        actions.close = true;
    }
    app.shell.bug_log.query = query;
    app.shell.bug_log.filter = filter;
    apply_actions(app, ctx, &entries, &visible, actions);
}

fn filter_key(filter: IssueFilter) -> &'static str {
    match filter {
        IssueFilter::All => "bug_center.filter_all",
        IssueFilter::New => "bug_center.state_new",
        IssueFilter::Seen => "bug_center.state_seen",
        IssueFilter::Reported => "bug_center.state_reported",
        IssueFilter::Fixed => "bug_center.state_fixed",
    }
}

fn state_key(state: IssueState) -> &'static str {
    match state {
        IssueState::New => "bug_center.state_new",
        IssueState::Seen => "bug_center.state_seen",
        IssueState::Reported => "bug_center.state_reported",
        IssueState::Fixed => "bug_center.state_fixed",
    }
}

fn severity_key(severity: Severity) -> &'static str {
    match severity {
        Severity::Low => "bug_center.severity_low",
        Severity::Medium => "bug_center.severity_medium",
        Severity::High => "bug_center.severity_high",
        Severity::Critical => "bug_center.severity_critical",
    }
}

/// Group header text: the subsystem name as-is, or the
/// localized area label for derived groups.
fn group_label(group: &str) -> String {
    let area = match group {
        "export" => Some(BugArea::Export),
        "messagesend" => Some(BugArea::MessageSend),
        "media" => Some(BugArea::Media),
        "calls" => Some(BugArea::Calls),
        "sync" => Some(BugArea::Sync),
        "groups" => Some(BugArea::Groups),
        "app" => Some(BugArea::App),
        "crash" => return crate::i18n::t("bug_center.crash"),
        _ => None,
    };
    match area {
        Some(area) => crate::i18n::t(area_key(area)),
        None => group.to_owned(),
    }
}

/// Applies the collected actions after the paint.
fn apply_actions(
    app: &mut App,
    ctx: &egui::Context,
    entries: &[BugEntry],
    visible: &[usize],
    actions: PopupActions,
) {
    if actions.close {
        app.shell.bug_log.open = false;
    }
    if actions.clear {
        app.shell.bug_log.clear();
    }
    if let Some(fingerprint) = actions.toggle_expand {
        let log = &mut app.shell.bug_log;
        log.expanded = if log.expanded.as_deref() == Some(fingerprint.as_str()) {
            None
        } else {
            Some(fingerprint)
        };
    }
    if let Some((index, state)) = actions.set_state {
        app.shell.bug_log.set_state(index, state);
    }
    if let Some(index) = actions.cycle_severity {
        if let Some(entry) = app.shell.bug_log.entries.get(index) {
            let next = match entry.severity {
                Severity::Low => Severity::Medium,
                Severity::Medium => Severity::High,
                Severity::High => Severity::Critical,
                Severity::Critical => Severity::Low,
            };
            app.shell.bug_log.set_severity(index, next);
        }
    }
    if let Some(i) = actions.dismiss_idx {
        app.shell.bug_log.dismiss(i);
    }
    if let Some(i) = actions.copy_idx {
        copy_bug_report(app, i, entries, ctx);
    }
    if let Some(i) = actions.copy_markdown_idx {
        if let Some(entry) = entries.get(i) {
            let markdown = issue_markdown(entry, &entry_report_text(app, entry));
            ctx.copy_text(markdown);
            app.shell.error_copied_at = Some(std::time::Instant::now());
        }
    }
    if let Some(i) = actions.report_idx {
        report_bug_on_github(app, i, entries, ctx);
        if entries.get(i).map(|e| e.kind) == Some(BugKind::Crash) {
            app.shell.bug_log.dismiss(i);
        } else {
            app.shell.bug_log.set_state(i, IssueState::Reported);
        }
    }
    if actions.report_all || actions.copy_bundle || actions.export_bundle {
        let issues: Vec<(BugEntry, String)> = visible
            .iter()
            .filter_map(|i| entries.get(*i))
            .map(|entry| (entry.clone(), entry_report_text(app, entry)))
            .collect();
        if !issues.is_empty() {
            let bundle = bundle_markdown(&issues);
            if actions.copy_bundle {
                ctx.copy_text(bundle.clone());
                app.shell.error_copied_at = Some(std::time::Instant::now());
            }
            if actions.export_bundle {
                match export_bundle(&bundle) {
                    Ok(path) => {
                        let file = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        app.shell.notice = Some(Notice::info(crate::i18n::tf(
                            "bug_center.exported",
                            "file",
                            &file,
                        )));
                    }
                    Err(error) => {
                        app.shell.notice = Some(Notice::error_detailed(
                            crate::i18n::t("bug_center.export_failed"),
                            core::error_report::ErrorOrigin::new(
                                "bug_center",
                                "export_bundle",
                                "write failed",
                                vec![error.to_string()],
                            ),
                            error.to_string(),
                        ));
                    }
                }
            }
            if actions.report_all {
                let title = format!("Bug report bundle ({} issues)", issues.len());
                let url = core::error_report::issue_url_for(&title, &bundle);
                crate::crash_ui::open_or_copy_ctx(app, ctx, &url);
                for index in visible {
                    if entries.get(*index).map(|e| e.kind) == Some(BugKind::Error) {
                        app.shell.bug_log.set_state(*index, IssueState::Reported);
                    }
                }
            }
        }
    }
    if actions.report_bug {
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

/// One issue's rows: severity and state, the message, the
/// meta line, the plain actions (Report first), and the
/// expandable developer detail with state controls.
fn bug_entry_row(
    ui: &mut egui::Ui,
    entry: &BugEntry,
    index: usize,
    expanded: bool,
    actions: &mut PopupActions,
    t: core::theme::Tokens,
) {
    let state_label = if entry.state == IssueState::Fixed {
        match &entry.fixed_in {
            Some(version) => crate::i18n::tf("bug_center.fixed_in", "version", version),
            None => crate::i18n::t(state_key(entry.state)),
        }
    } else {
        crate::i18n::t(state_key(entry.state))
    };
    ui.label(
        RichText::new(format!(
            "{} · {}",
            crate::i18n::t(severity_key(entry.severity)),
            state_label
        ))
        .size(TEXT_CAPTION)
        .color(rgb(t.text_secondary)),
    );
    ui.label(RichText::new(&entry.message).size(TEXT_BODY2));
    ui.add_space(SP_1);
    let meta = if entry.kind == BugKind::Crash {
        format!("{} · {}", format_when(entry.at_unix), crate::i18n::t("bug_center.crash"))
    } else if let Some(origin) = &entry.origin {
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
    ui.horizontal_wrapped(|ui| {
        if text_action(ui, &crate::i18n::t("error.report"), rgb(t.accent)) {
            actions.report_idx = Some(index);
        }
        ui.add_space(SP_2);
        if text_action(ui, &crate::i18n::t("error.copy_details"), rgb(t.accent)) {
            actions.copy_idx = Some(index);
        }
        ui.add_space(SP_2);
        if text_action(ui, &crate::i18n::t("bug_center.copy_markdown"), rgb(t.accent)) {
            actions.copy_markdown_idx = Some(index);
        }
        ui.add_space(SP_2);
        let details_key = if expanded { "bug_center.hide_details" } else { "bug_center.details" };
        if text_action(ui, &crate::i18n::t(details_key), rgb(t.accent)) {
            actions.toggle_expand = Some(entry.fingerprint());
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
                actions.dismiss_idx = Some(index);
            }
        });
    });
    if expanded {
        ui.add_space(SP_2);
        developer_detail(ui, entry, index, actions, t);
    }
}

/// The expandable developer detail: fingerprint, exact
/// origin and cause chain, source detail, and the state and
/// severity controls. Everything shown here is the same
/// scrubbed data the report carries.
fn developer_detail(
    ui: &mut egui::Ui,
    entry: &BugEntry,
    index: usize,
    actions: &mut PopupActions,
    t: core::theme::Tokens,
) {
    let dim = rgb(t.text_secondary);
    ui.label(
        RichText::new(format!(
            "{}: {}",
            crate::i18n::t("bug_center.fingerprint"),
            entry.fingerprint()
        ))
        .size(TEXT_CAPTION)
        .color(dim),
    );
    if let Some(origin) = &entry.origin {
        ui.label(
            RichText::new(format!("{}/{} ({})", origin.subsystem, origin.operation, origin.kind))
                .size(TEXT_CAPTION)
                .color(dim),
        );
        for (i, cause) in origin.chain.iter().enumerate() {
            ui.label(RichText::new(format!("  {}. {cause}", i + 1)).size(TEXT_CAPTION).color(dim));
        }
    }
    if let Some(detail) = &entry.detail {
        ui.label(RichText::new(detail).size(TEXT_CAPTION).color(dim));
    }
    ui.add_space(SP_1);
    ui.horizontal_wrapped(|ui| {
        if text_action(ui, &crate::i18n::t("bug_center.mark_seen"), rgb(t.accent)) {
            actions.set_state = Some((index, IssueState::Seen));
        }
        ui.add_space(SP_2);
        if text_action(ui, &crate::i18n::t("bug_center.mark_reported"), rgb(t.accent)) {
            actions.set_state = Some((index, IssueState::Reported));
        }
        ui.add_space(SP_2);
        if entry.state == IssueState::Fixed {
            if text_action(ui, &crate::i18n::t("bug_center.reopen"), rgb(t.accent)) {
                actions.set_state = Some((index, IssueState::New));
            }
        } else if text_action(ui, &crate::i18n::t("bug_center.mark_fixed"), rgb(t.accent)) {
            actions.set_state = Some((index, IssueState::Fixed));
        }
        ui.add_space(SP_2);
        if text_action(
            ui,
            &format!(
                "{}: {}",
                crate::i18n::t(severity_key(entry.severity)),
                entry.severity.as_str()
            ),
            rgb(t.accent),
        ) {
            actions.cycle_severity = Some(index);
        }
    });
}

/// One entry's full report text: the auditable error report
/// for an Error entry, the crash report text for a Crash.
fn entry_report_text(app: &App, entry: &BugEntry) -> String {
    match (&entry.kind, &entry.crash) {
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
    }
}

/// Copies one entry's full report text to the clipboard.
fn copy_bug_report(app: &mut App, index: usize, entries: &[BugEntry], ctx: &egui::Context) {
    let Some(entry) = entries.get(index) else {
        return;
    };
    ctx.copy_text(entry_report_text(app, entry));
    app.shell.error_copied_at = Some(std::time::Instant::now());
}

/// Opens one entry's prefilled GitHub issue in the browser
/// (through the shared open-or-copy helper, so a missing
/// browser copies the link instead). Opening sends nothing:
/// the user reviews the prefilled issue and submits it
/// themselves.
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

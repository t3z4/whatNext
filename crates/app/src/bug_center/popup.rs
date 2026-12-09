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
    // The modal rides the gentle spring like the rest of the
    // confirmation family: the dim fades with the phase and
    // the sheet rises the last few points into place, and
    // closing morphs out instead of vanishing. While the
    // exit runs the sheet is inert.
    let Some(phase) = crate::anim::modal_phase(ctx, "bug_center", app.shell.bug_log.open) else {
        return;
    };
    let exiting = !app.shell.bug_log.open;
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
    if crate::widgets::dialog_backdrop_below_phase(ctx, "bug_center", t, phase) {
        actions.close = true;
    }
    egui::Area::new(egui::Id::unique("bug_center_popup"))
        .pivot(egui::Align2::CENTER_CENTER)
        .anchor(
            egui::Align2::CENTER_CENTER,
            egui::Vec2::new(0.0, (1.0 - phase.clamp(0.0, 1.0)) * 10.0),
        )
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            if phase < 0.999 {
                ui.set_opacity(phase.clamp(0.0, 1.0));
            }
            crate::widgets::dialog_frame(t).show(ui, |ui| {
                let view = PopupView {
                    entries: &entries,
                    groups: &groups,
                    visible: &visible,
                    counts: (total, new, critical),
                    expanded: expanded.as_deref(),
                    copied_fresh,
                };
                popup_body(ui, t, ctx, &view, &mut query, &mut filter, &mut actions);
            });
        });
    if !exiting && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        actions.close = true;
    }
    if exiting {
        return;
    }
    app.shell.bug_log.query = query;
    app.shell.bug_log.filter = filter;
    apply_actions(app, ctx, &entries, &visible, actions);
}

/// The popup's read-only paint inputs, cloned out of
/// the log before the areas open.
struct PopupView<'a> {
    entries: &'a [BugEntry],
    groups: &'a [(String, Vec<usize>)],
    visible: &'a [usize],
    counts: (usize, usize, usize),
    expanded: Option<&'a str>,
    copied_fresh: bool,
}

/// The dialog body: header, then the empty state or
/// the controls over the grouped issue list.
fn popup_body(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    ctx: &egui::Context,
    view: &PopupView<'_>,
    query: &mut String,
    filter: &mut IssueFilter,
    actions: &mut PopupActions,
) {
    let width = (ctx.content_rect().width() - 32.0).clamp(240.0, 560.0);
    ui.set_width(width);
    let (want_close, want_clear) = popup_header(ui, t, view);
    actions.close |= want_close;
    actions.clear |= want_clear;
    ui.add_space(SP_2);
    if view.entries.is_empty() {
        if bug_center_empty(ui, t) {
            actions.report_bug = true;
        }
    } else {
        popup_controls(ui, t, view, query, filter, actions);
        popup_list(ui, t, ctx, view, actions);
    }
}

/// The summary line, search field, state filter, and
/// the whole-set report actions.
fn popup_controls(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    view: &PopupView<'_>,
    query: &mut String,
    filter: &mut IssueFilter,
    actions: &mut PopupActions,
) {
    ui.add(
        egui::TextEdit::singleline(query)
            .hint_text(crate::i18n::t("bug_center.search_hint"))
            .desired_width(f32::INFINITY),
    );
    ui.add_space(SP_2);
    ui.horizontal_wrapped(|ui| {
        for candidate in IssueFilter::ALL {
            let label = crate::i18n::t(filter_key(candidate));
            if crate::widgets::chip(ui, &label, *filter == candidate, t).clicked() {
                *filter = candidate;
            }
            ui.add_space(SP_1_5);
        }
    });
    ui.add_space(SP_2);
    ui.horizontal_wrapped(|ui| {
        if crate::widgets::button(
            ui,
            t,
            &crate::i18n::t("bug_center.report_all"),
            crate::widgets::Btn::Primary,
        )
        .clicked()
        {
            actions.report_all = true;
        }
        ui.add_space(SP_2);
        if crate::widgets::button(
            ui,
            t,
            &crate::i18n::t("bug_center.copy_bundle"),
            crate::widgets::Btn::Secondary,
        )
        .clicked()
        {
            actions.copy_bundle = true;
        }
        ui.add_space(SP_2);
        if crate::widgets::button(
            ui,
            t,
            &crate::i18n::t("bug_center.export_bundle"),
            crate::widgets::Btn::Secondary,
        )
        .clicked()
        {
            actions.export_bundle = true;
        }
        if view.copied_fresh {
            ui.add_space(SP_2);
            ui.label(
                RichText::new(crate::i18n::t("error.copied"))
                    .size(TEXT_CAPTION)
                    .color(rgb(t.accent)),
            );
        }
    });
    ui.add_space(SP_3);
}

/// The grouped issue list, or the no-matches line.
fn popup_list(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    ctx: &egui::Context,
    view: &PopupView<'_>,
    actions: &mut PopupActions,
) {
    if view.visible.is_empty() {
        crate::empty_states::composed(
            ui,
            t,
            crate::icons::Icon::Search,
            "bug_center.no_matches",
            "chats.no_match_caption",
        );
    } else {
        let max_h = (ctx.content_rect().height() - 320.0).clamp(120.0, 520.0);
        egui::ScrollArea::vertical().max_height(max_h).show(ui, |ui| {
            for (group, members) in view.groups {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(group_label(group))
                            .size(TEXT_CAPTION)
                            .color(rgb(t.text_secondary))
                            .strong(),
                    );
                    ui.label(
                        RichText::new(members.len().to_string())
                            .size(TEXT_CAPTION)
                            .color(rgb(t.text_faint)),
                    );
                });
                ui.add_space(SP_1);
                for (pos, index) in members.iter().enumerate() {
                    bug_entry_row(
                        ui,
                        &view.entries[*index],
                        *index,
                        view.expanded == Some(view.entries[*index].fingerprint().as_str()),
                        actions,
                        t,
                    );
                    if pos + 1 < members.len() {
                        ui.add_space(SP_2);
                    }
                }
                ui.add_space(SP_3);
            }
        });
    }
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

/// The popup header: the bug glyph on its accent-tinted
/// disc, the title with the real counts as its caption,
/// then clear-all (quiet, it destroys) and close. The
/// counts live here once; the controls below carry no
/// second summary line.
fn popup_header(ui: &mut egui::Ui, t: core::theme::Tokens, view: &PopupView<'_>) -> (bool, bool) {
    let mut close = false;
    let mut clear = false;
    let (total, new, critical) = view.counts;
    ui.horizontal(|ui| {
        let (disc, _) = ui.allocate_exact_size(egui::Vec2::splat(40.0), egui::Sense::hover());
        ui.painter().circle_filled(disc.center(), 20.0, rgb(t.chip_active));
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::BugReport,
            disc.center(),
            22.0,
            rgb(t.accent),
            rgb(t.chip_active),
        );
        ui.add_space(SP_3);
        ui.vertical(|ui| {
            crate::widgets::panel_title(ui, t, &crate::i18n::t("nav.bug_center"));
            if !view.entries.is_empty() {
                let summary = crate::i18n::t("bug_center.summary")
                    .replace("{total}", &total.to_string())
                    .replace("{new}", &new.to_string())
                    .replace("{critical}", &critical.to_string());
                ui.label(RichText::new(summary).size(TEXT_CAPTION).color(rgb(t.text_secondary)));
            }
        });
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
            if !view.entries.is_empty()
                && text_action(ui, t, &crate::i18n::t("bug_center.clear_all"), t.text_secondary)
            {
                clear = true;
            }
        });
    });
    (close, clear)
}

/// Paints a pill's label centred, truncating inside the
/// pill's padding so a long localized label never paints
/// past the pill it names.
fn pill_label(
    ui: &egui::Ui,
    rect: egui::Rect,
    label: &str,
    font: egui::FontId,
    ink: egui::Color32,
    pad: f32,
) {
    let mut job = egui::text::LayoutJob::single_section(
        label.to_owned(),
        egui::TextFormat { font_id: font, color: ink, ..Default::default() },
    );
    job.wrap = egui::text::TextWrapping::from_wrap_mode_and_width(
        egui::TextWrapMode::Truncate,
        (rect.width() - pad).max(0.0),
    );
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, ink);
}

/// The shared keyboard focus ring for the popup's pills.
fn pill_focus(ui: &egui::Ui, t: core::theme::Tokens, rect: egui::Rect, resp: &egui::Response) {
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(0.75),
            egui::CornerRadius::same((rect.height() / 2.0).round() as u8),
            egui::Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
}

/// One state filter as a pill chip, the chat-list filter
/// anatomy: the selected chip rests on `chip_active` in
/// accent ink, the rest on the search rung, and the hover
/// wash eases on the shared spring instead of snapping.
fn filter_chip(ui: &mut egui::Ui, t: core::theme::Tokens, label: &str, selected: bool) -> bool {
    let font = egui::FontId::proportional(TEXT_CAPTION);
    let text_w = ui
        .ctx()
        .fonts_mut(|f| f.layout_no_wrap(label.to_owned(), font, rgb(t.text_primary)).size().x);
    let (rect, resp) = ui.allocate_exact_size(
        egui::Vec2::new((text_w + 24.0).min(ui.available_width()).max(0.0), 28.0),
        egui::Sense::click(),
    );
    let hov = crate::anim::hover_factor(ui, ("bug_filter_chip", label), resp.hovered());
    let base = if selected { t.chip_active } else { t.bg_search };
    let fill = rgb(core::theme::mix(base, t.text_primary, 0.07 * hov));
    ui.painter().rect_filled(rect, egui::CornerRadius::same(14), fill);
    pill_focus(ui, t, rect, &resp);
    // The selected ink matches the shared filter chip
    // (accent stepped toward the primary ink): the raw
    // accent on the light selected tint is under 3:1 at
    // caption size.
    let ink =
        if selected { core::theme::mix(t.accent, t.text_primary, 0.3) } else { t.text_secondary };
    pill_label(ui, rect, label, egui::FontId::proportional(TEXT_CAPTION), rgb(ink), 24.0);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// One whole-set action as a pill: Report all is the one
/// primary (accent fill, on-accent ink), Copy and Export
/// are quiet secondaries on the search rung. Before, all
/// three were equal accent text links beside seven more.
fn pill_action(ui: &mut egui::Ui, t: core::theme::Tokens, label: &str, primary: bool) -> bool {
    let font = egui::FontId::proportional(TEXT_CAPTION);
    let text_w = ui
        .ctx()
        .fonts_mut(|f| f.layout_no_wrap(label.to_owned(), font, rgb(t.text_primary)).size().x);
    let (rect, resp) = ui.allocate_exact_size(
        egui::Vec2::new((text_w + 28.0).min(ui.available_width()).max(0.0), 32.0),
        egui::Sense::click(),
    );
    let hov = crate::anim::hover_factor(ui, ("bug_pill_action", label), resp.hovered());
    let press =
        crate::anim::press_factor(ui, ("bug_pill_action", label), resp.is_pointer_button_down_on());
    let base = if primary { t.accent } else { t.bg_search };
    let fill = rgb(core::theme::mix(base, t.text_primary, 0.08 * hov + 0.06 * press));
    ui.painter().rect_filled(rect, egui::CornerRadius::same(16), fill);
    pill_focus(ui, t, rect, &resp);
    pill_label(
        ui,
        rect,
        label,
        crate::theme::semibold(TEXT_CAPTION),
        rgb(if primary { t.on_accent() } else { t.text_primary }),
        28.0,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The severity as a tinted chip: the tone is the real
/// severity state, not decoration. Low stays neutral,
/// Medium wears the warning tone, High and Critical the
/// danger tone at two strengths.
fn severity_chip(ui: &mut egui::Ui, t: core::theme::Tokens, severity: Severity) {
    let label = crate::i18n::t(severity_key(severity));
    // The tinted inks step toward the primary text until
    // they clear the AA floor on their own tint: the raw
    // warning tone on its light-scheme tint sits near
    // 1.6:1, and the raw danger tone near 3.4:1, both
    // illegible at caption size. Dark keeps its raw tones,
    // which already clear the floor.
    let (fill, ink) = match severity {
        Severity::Low => (t.bg_search, t.text_secondary),
        Severity::Medium => {
            let fill = core::theme::mix(t.bg_panel_alt, t.warning, 0.28);
            (fill, core::theme::contrast_stepped(t.warning, fill, t.text_primary))
        }
        Severity::High => {
            let fill = core::theme::mix(t.bg_panel_alt, t.danger, 0.24);
            (fill, core::theme::contrast_stepped(t.danger, fill, t.text_primary))
        }
        Severity::Critical => (t.danger, t.on_danger()),
    };
    let font = egui::FontId::proportional(TEXT_CAPTION);
    let text_w = ui.ctx().fonts_mut(|f| f.layout_no_wrap(label.clone(), font, rgb(ink)).size().x);
    let (rect, _) =
        ui.allocate_exact_size(egui::Vec2::new(text_w + 16.0, 20.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, egui::CornerRadius::same(10), rgb(fill));
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        crate::theme::semibold(TEXT_CAPTION),
        rgb(ink),
    );
}

/// One issue as a card on the alternate panel rung: the
/// severity chip and state on the top line with dismiss at
/// the corner, the message as the card's one strong line,
/// meta under it, and the actions with Report as the only
/// accent voice. Before, every issue was a bare text stack
/// on the dialog ground and seven accent links competed.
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
    egui::Frame::new()
        .fill(rgb(t.bg_panel_alt))
        // The readable hairline in both schemes: white on
        // the white light dialog, and one step above the
        // dark card rung on the dark dialog ground.
        .stroke(egui::Stroke::new(1.0_f32, crate::theme::hairline(t)))
        .corner_radius(egui::CornerRadius::same(t.radius.panel))
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                severity_chip(ui, t, entry.severity);
                ui.add_space(SP_2);
                ui.label(
                    RichText::new(state_label).size(TEXT_CAPTION).color(rgb(t.text_secondary)),
                );
                if entry.count > 1 {
                    ui.label(
                        RichText::new(format!("\u{d7}{}", entry.count))
                            .size(TEXT_CAPTION)
                            .color(rgb(t.text_faint)),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::widgets::icon_button(
                        ui,
                        t,
                        crate::icons::Icon::X,
                        24.0,
                        &crate::i18n::t("common.close"),
                        None,
                    )
                    .clicked()
                    {
                        actions.dismiss_idx = Some(index);
                    }
                });
            });
            ui.add_space(SP_2);
            ui.label(
                RichText::new(&entry.message)
                    .font(crate::theme::semibold(TEXT_BODY2))
                    .color(rgb(t.text_primary)),
            );
            ui.add_space(SP_1);
            let meta = if entry.kind == BugKind::Crash {
                format!(
                    "{} \u{b7} {}",
                    format_when(entry.at_unix),
                    crate::i18n::t("bug_center.crash")
                )
            } else if let Some(origin) = &entry.origin {
                format!("{}/{} \u{b7} {}", origin.subsystem, origin.operation, origin.kind)
            } else {
                format!(
                    "{} \u{b7} {}: {}",
                    crate::i18n::t(area_key(entry.area)),
                    crate::i18n::t("bug_center.likely"),
                    crate::i18n::t(cause_key(entry.cause)),
                )
            };
            let seen = if entry.count > 1 {
                format!(
                    "{} \u{b7} {} {}",
                    format_when(entry.at_unix),
                    crate::i18n::t("bug_center.last"),
                    format_when(entry.last_unix),
                )
            } else {
                format_when(entry.at_unix)
            };
            ui.label(
                RichText::new(format!("{meta} \u{b7} {seen}"))
                    .size(TEXT_CAPTION)
                    .color(rgb(t.text_secondary)),
            );
            ui.add_space(SP_2_5);
            ui.horizontal_wrapped(|ui| {
                if text_action(ui, t, &crate::i18n::t("error.report"), t.accent) {
                    actions.report_idx = Some(index);
                }
                ui.add_space(SP_3);
                if text_action(ui, t, &crate::i18n::t("error.copy_details"), t.text_secondary) {
                    actions.copy_idx = Some(index);
                }
                ui.add_space(SP_3);
                if text_action(ui, t, &crate::i18n::t("bug_center.copy_markdown"), t.text_secondary)
                {
                    actions.copy_markdown_idx = Some(index);
                }
                ui.add_space(SP_3);
                let details_key =
                    if expanded { "bug_center.hide_details" } else { "bug_center.details" };
                if text_action(ui, t, &crate::i18n::t(details_key), t.text_secondary) {
                    actions.toggle_expand = Some(entry.fingerprint());
                }
            });
            if expanded {
                ui.add_space(SP_2);
                developer_detail(ui, entry, index, actions, t);
            }
        });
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
    // The developer detail sits in its own inset well on the
    // panel rung, one step below the card, so diagnostics
    // read as a layer under the issue, not more card text.
    egui::Frame::new()
        .fill(rgb(t.bg_panel))
        .stroke(egui::Stroke::new(1.0_f32, crate::theme::hairline(t)))
        .corner_radius(egui::CornerRadius::same(t.radius.small))
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            developer_detail_body(ui, entry, index, actions, t);
        });
}

fn developer_detail_body(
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
        if text_action(ui, t, &crate::i18n::t("bug_center.mark_seen"), t.text_secondary) {
            actions.set_state = Some((index, IssueState::Seen));
        }
        ui.add_space(SP_2);
        if text_action(ui, t, &crate::i18n::t("bug_center.mark_reported"), t.text_secondary) {
            actions.set_state = Some((index, IssueState::Reported));
        }
        ui.add_space(SP_2);
        if entry.state == IssueState::Fixed {
            if text_action(ui, t, &crate::i18n::t("bug_center.reopen"), t.text_secondary) {
                actions.set_state = Some((index, IssueState::New));
            }
        } else if text_action(ui, t, &crate::i18n::t("bug_center.mark_fixed"), t.text_secondary) {
            actions.set_state = Some((index, IssueState::Fixed));
        }
        ui.add_space(SP_2);
        if text_action(
            ui,
            t,
            &format!(
                "{}: {}",
                crate::i18n::t(severity_key(entry.severity)),
                entry.severity.as_str()
            ),
            t.text_secondary,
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

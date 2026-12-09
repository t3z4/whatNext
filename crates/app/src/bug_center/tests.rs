//! Bug center tests: the log, the classifiers, the
//! persistence, and the popup paint.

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
        let root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("bug_center_panel_test_root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        app.shell.bug_log.open = true;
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
            let root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("bug_center_empty_test_root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.shell.bug_log.open = true;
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
        ("WhatsApp refused that action for this account.", BugArea::App, LikelyCause::Permission),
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
    // The owner's screenshot case: the same error
    // banner seen three times is ONE entry, not
    // three rows.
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
        "Could not load your channels.",
        core::error_report::ErrorOrigin::new(
            "channels",
            "fetch_channels",
            "list request refused",
            vec!["MEX GraphQL error: code=403".to_owned()],
        ),
        "MEX GraphQL error: code=403",
    ));
    let entry = &log.entries[0];
    let origin = entry.origin.as_ref().expect("origin recorded");
    assert_eq!(origin.subsystem, "channels");
    assert_eq!(origin.operation, "fetch_channels");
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
    assert_eq!(log.entries[MAX_KEPT_ENTRIES - 1].message, "Failure 3", "the oldest three dropped");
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
        state: IssueState::New,
        fixed_in: None,
        severity: Severity::Critical,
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

#[test]
fn issue_state_severity_and_fixed_version_persist_by_fingerprint() {
    let dir = std::env::temp_dir().join(format!("whatnext-bug-issues-{}", std::process::id()));
    let path = dir.join("bug-issues.json");
    let mut log = BugLog::with_store(path.clone());
    log.log_error(&notice("The message was not sent."));
    assert_eq!(log.entries[0].state, IssueState::New);
    assert_eq!(log.entries[0].severity, Severity::High, "send failures are high");
    log.set_severity(0, Severity::Critical);
    log.set_state(0, IssueState::Fixed);
    assert_eq!(log.entries[0].fixed_in.as_deref(), Some(env!("CARGO_PKG_VERSION")));
    // A fresh log over the same store restores management
    // state, and the recurrence reopens the fixed issue.
    let mut reopened = BugLog::with_store(path.clone());
    reopened.log_error(&notice("The message was not sent."));
    assert_eq!(reopened.entries[0].state, IssueState::New, "recurrence reopens");
    assert_eq!(reopened.entries[0].fixed_in, None);
    assert_eq!(reopened.entries[0].severity, Severity::Critical, "severity persisted");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn search_filter_and_grouping_organize_issues() {
    let mut log = BugLog::default();
    log.log_error(&Notice::error_detailed(
        "Could not load the recommended channels.",
        core::error_report::ErrorOrigin::new(
            "channels",
            "fetch_channel_directory",
            "directory request refused",
            vec!["code=403".to_owned()],
        ),
        "code=403",
    ));
    log.log_error(&notice("Export failed: the export worker stopped."));
    log.log_error(&notice("The message was not sent."));
    let groups = log.visible_groups();
    assert_eq!(groups.len(), 3, "channels, export, send groups: {groups:?}");
    assert!(groups.iter().any(|(k, _)| k == "channels"));
    log.query = "channels refused".to_owned();
    assert_eq!(log.visible_indices().len(), 1, "search matches origin words");
    log.query = "high".to_owned();
    assert_eq!(log.visible_indices().len(), 1, "search matches severity");
    log.query.clear();
    log.set_state(0, IssueState::Reported);
    log.filter = IssueFilter::Reported;
    assert_eq!(log.visible_indices().len(), 1);
    log.filter = IssueFilter::Fixed;
    assert!(log.visible_indices().is_empty());
    let (total, new, _) = log.summary_counts();
    assert_eq!((total, new), (3, 2));
}

#[test]
fn bundle_markdown_is_github_ready_and_carries_no_identifiers() {
    let mut log = BugLog::default();
    log.log_error(&notice("Export failed."));
    let entry = log.entries[0].clone();
    let report = core::error_report::ErrorReport::capture(
        "Export failed for 6281234567890@s.whatsapp.net",
        None,
        "Exports",
        "0.1.0",
        core::error_report::SessionSummary::demo(),
    );
    let bundle = bundle_markdown(&[(entry, report.to_text())]);
    // The heading comes from the raw notice text, not the
    // scrubbed report: it gets the same treatment.
    let mut log = BugLog::default();
    log.log_error(&notice("Send to 6281234567890@s.whatsapp.net failed token=zzz999888"));
    let heading_bundle = bundle_markdown(&[(log.entries[0].clone(), "report".to_owned())]);
    assert!(!heading_bundle.contains("6281234567890"), "{heading_bundle}");
    assert!(!heading_bundle.contains("whatsapp"), "{heading_bundle}");
    assert!(!heading_bundle.contains("zzz999888"), "{heading_bundle}");
    assert!(bundle.contains("# whatNext bug report bundle"), "{bundle}");
    assert!(bundle.contains("| Fingerprint |"), "{bundle}");
    assert!(bundle.contains("| Severity |"), "{bundle}");
    assert!(!bundle.contains("6281234567890"), "identifier leaked: {bundle}");
    assert!(!bundle.contains("@s.whatsapp.net"), "JID leaked: {bundle}");
}

#[test]
fn severity_derivation_ranks_crash_send_and_refusal() {
    assert_eq!(
        derive_severity(BugKind::Crash, BugArea::App, LikelyCause::Unknown, 1),
        Severity::Critical
    );
    assert_eq!(
        derive_severity(BugKind::Error, BugArea::MessageSend, LikelyCause::Send, 1),
        Severity::High
    );
    assert_eq!(
        derive_severity(BugKind::Error, BugArea::Groups, LikelyCause::Permission, 1),
        Severity::Medium
    );
    assert_eq!(
        derive_severity(BugKind::Error, BugArea::App, LikelyCause::Unknown, 5),
        Severity::Medium,
        "five occurrences bump one step"
    );
}

/// Opening the popup clears the rail dot without erasing
/// the New state the summary and filter report; closing
/// is what marks issues seen.
#[test]
fn opening_keeps_new_state_until_the_popup_closes() {
    let mut log = BugLog::default();
    log.log_error(&notice("Export failed."));
    log.mark_opened();
    assert_eq!(log.unseen_count(), 0, "the rail dot clears on open");
    assert_eq!(log.entries[0].state, IssueState::New, "still new while open");
    assert_eq!(log.summary_counts(), (1, 1, 0), "the summary counts it new");
    log.filter = IssueFilter::New;
    assert_eq!(log.visible_indices().len(), 1, "the New filter finds it");
    log.mark_seen();
    assert_eq!(log.entries[0].state, IssueState::Seen, "closing marks it seen");
    assert!(log.visible_indices().is_empty(), "and it leaves the New filter");
}

/// The popup paints scrubbed issue text, matching what a
/// report carries: a JID in the message, cause chain, or
/// detail never reaches the screen raw.
#[test]
fn the_popup_paints_scrubbed_issue_text() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = demo_app(&ctx);
    app.shell.bug_log.clear();
    app.shell.bug_log.log_error(&Notice::error_detailed(
        "Send to 6281234567890@s.whatsapp.net failed.",
        core::error_report::ErrorOrigin::new(
            "send",
            "send_message",
            "refused for 6281234567890@s.whatsapp.net",
            vec!["peer 6281234567890@s.whatsapp.net".to_owned()],
        ),
        "detail for 6281234567890@s.whatsapp.net",
    ));
    app.shell.bug_log.expanded = Some(app.shell.bug_log.entries[0].fingerprint());
    let screen = egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));
    let mut shapes = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        let mut out = ctx.run_ui(input, |ctx| {
            let root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("bug_center_scrub_test_root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.shell.bug_log.open = true;
            draw_bug_center_popup(&mut app, &root.ctx().clone());
        });
        out.textures_delta.clear();
        shapes = out.shapes;
    }
    let painted: Vec<String> = shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => Some(text.galley.job.text.clone()),
            _ => None,
        })
        .collect();
    assert!(
        !painted.iter().any(|text| text.contains("6281234567890")),
        "identifier painted raw: {painted:?}"
    );
    assert!(
        painted.iter().any(|text| text.contains("scrubbed first")),
        "the privacy note paints: {painted:?}"
    );
}

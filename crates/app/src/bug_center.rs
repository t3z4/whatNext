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
//!
//! Issue management: every entry is an issue with a stable
//! fingerprint, a state (new, seen, reported, fixed in a
//! version), and a severity. State and severity persist on
//! disk keyed by fingerprint, so marking an issue fixed
//! survives restarts and a recurrence after a fix reopens
//! it. The popup groups issues by subsystem, searches and
//! filters them, and reports one issue or the whole visible
//! set in one tap as GitHub-ready markdown or an exported
//! diagnostic bundle. The user sees a plain list and a
//! Report button; the developer detail (origin, cause
//! chain, fingerprint, state controls) expands per issue.

use crate::empty_states::composed as empty;
use crate::icons::Icon;
#[cfg(test)]
use crate::state::App;
use crate::state::{Notice, NoticeKind};
use crate::theme::{rgb, SP_1, SP_2, SP_3, TEXT_BODY2, TEXT_CAPTION};
use eframe::egui::{self, RichText};

mod popup;
pub(crate) use popup::draw_bug_center_popup;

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

/// Where an issue stands in its life. `Fixed` carries the
/// version it was fixed in on the entry itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IssueState {
    New,
    Seen,
    Reported,
    Fixed,
}

impl IssueState {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            IssueState::New => "new",
            IssueState::Seen => "seen",
            IssueState::Reported => "reported",
            IssueState::Fixed => "fixed",
        }
    }

    fn from_str(s: &str) -> Option<Self> {
        match s {
            "new" => Some(IssueState::New),
            "seen" => Some(IssueState::Seen),
            "reported" => Some(IssueState::Reported),
            "fixed" => Some(IssueState::Fixed),
            _ => None,
        }
    }
}

/// How much an issue matters. Derived at capture (a crash is
/// critical, a failed send outranks a refused directory) and
/// adjustable in the developer detail; the adjusted value
/// persists by fingerprint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Severity {
    Low,
    Medium,
    High,
    Critical,
}

impl Severity {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Severity::Low => "low",
            Severity::Medium => "medium",
            Severity::High => "high",
            Severity::Critical => "critical",
        }
    }

    fn from_str(s: &str) -> Option<Self> {
        match s {
            "low" => Some(Severity::Low),
            "medium" => Some(Severity::Medium),
            "high" => Some(Severity::High),
            "critical" => Some(Severity::Critical),
            _ => None,
        }
    }

    fn bumped(self) -> Self {
        match self {
            Severity::Low => Severity::Medium,
            Severity::Medium => Severity::High,
            Severity::High | Severity::Critical => Severity::Critical,
        }
    }
}

/// The popup's state filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum IssueFilter {
    #[default]
    All,
    New,
    Seen,
    Reported,
    Fixed,
}

impl IssueFilter {
    pub(crate) const ALL: [IssueFilter; 5] = [
        IssueFilter::All,
        IssueFilter::New,
        IssueFilter::Seen,
        IssueFilter::Reported,
        IssueFilter::Fixed,
    ];

    fn matches(self, state: IssueState) -> bool {
        match self {
            IssueFilter::All => true,
            IssueFilter::New => state == IssueState::New,
            IssueFilter::Seen => state == IssueState::Seen,
            IssueFilter::Reported => state == IssueState::Reported,
            IssueFilter::Fixed => state == IssueState::Fixed,
        }
    }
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
    /// Issue lifecycle state.
    pub state: IssueState,
    /// Version the issue was marked fixed in, when Fixed.
    pub fixed_in: Option<String>,
    /// Derived or user-adjusted severity.
    pub severity: Severity,
}

impl BugEntry {
    /// Stable identity across sessions: same kind, message and
    /// origin identity is the same issue. FNV-1a over the
    /// dedupe identity, hex. Carries no identifier itself.
    pub(crate) fn fingerprint(&self) -> String {
        let identity = format!(
            "{:?}|{}|{}",
            self.kind,
            self.message,
            self.origin.as_ref().map(|o| o.dedupe_key()).unwrap_or_default()
        );
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in identity.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        format!("{hash:016x}")
    }

    /// Grouping key: the exact subsystem when known, else the
    /// derived area, crashes under their own group.
    pub(crate) fn group_key(&self) -> String {
        if self.kind == BugKind::Crash {
            return "crash".to_owned();
        }
        match &self.origin {
            Some(origin) => origin.subsystem.clone(),
            None => format!("{:?}", self.area).to_lowercase(),
        }
    }

    /// Whether the search text matches this issue: message,
    /// origin, area, cause, state and severity all count.
    fn matches_query(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        let haystack = format!(
            "{} {} {} {:?} {:?} {} {}",
            self.message,
            self.origin.as_ref().map(|o| o.dedupe_key()).unwrap_or_default(),
            self.group_key(),
            self.area,
            self.cause,
            self.state.as_str(),
            self.severity.as_str(),
        )
        .to_lowercase();
        q.split_whitespace().all(|word| haystack.contains(word))
    }
}

/// Severity at capture: a crash is critical; failures that
/// block the user's own action (send, sync, calls) are high;
/// a refused or rate-limited request is medium; the rest low.
/// A failure seen five or more times bumps one step.
pub(crate) fn derive_severity(
    kind: BugKind,
    area: BugArea,
    cause: LikelyCause,
    count: u32,
) -> Severity {
    let base = if kind == BugKind::Crash {
        Severity::Critical
    } else if matches!(area, BugArea::MessageSend | BugArea::Sync | BugArea::Calls) {
        Severity::High
    } else if matches!(
        cause,
        LikelyCause::Permission | LikelyCause::RateLimited | LikelyCause::Storage
    ) {
        Severity::Medium
    } else {
        Severity::Low
    };
    if count >= 5 {
        base.bumped()
    } else {
        base
    }
}

/// Persisted per-issue management state, keyed by
/// fingerprint in `bug-issues.json` under the data dir.
#[derive(Debug, Clone)]
struct PersistedIssue {
    state: IssueState,
    fixed_in: Option<String>,
    severity: Severity,
}

/// The session's collected failures, plus the dedup and
/// seen bookkeeping the banner pass and the rail dot need.
#[derive(Debug)]
pub(crate) struct BugLog {
    pub entries: Vec<BugEntry>,
    /// Whether the bug center popup is open over the
    /// current screen (owner ruling: a popup, not a panel).
    pub open: bool,
    /// Popup search text.
    pub query: String,
    /// Popup state filter.
    pub filter: IssueFilter,
    /// Fingerprint of the issue whose developer detail is
    /// expanded, if any.
    pub expanded: Option<String>,
    /// The `created_at` of the last notice logged: the banner
    /// pass sees the same standing notice every frame, and this
    /// is what keeps it to one entry.
    pub(super) last_logged: Option<std::time::Instant>,
    /// How many entries the user has seen (the rail dot shows
    /// while entries stand past this count).
    seen_count: usize,
    /// Whether the pending crash report (if any) has been read
    /// off disk yet this session. Read once: the banner pass
    /// runs every frame and must not hit the disk every time.
    crash_loaded: bool,
    /// Where issue state persists; None in tests that do not
    /// opt in, so they never touch the real data dir.
    store_path: Option<std::path::PathBuf>,
    persisted: std::collections::HashMap<String, PersistedIssue>,
}

impl Default for BugLog {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            open: false,
            query: String::new(),
            filter: IssueFilter::All,
            expanded: None,
            last_logged: None,
            seen_count: 0,
            crash_loaded: false,
            store_path: None,
            persisted: std::collections::HashMap::new(),
        }
    }
}

impl BugLog {
    /// An empty log, popup open or closed, with persisted
    /// issue state loaded from the data dir.
    pub(crate) fn new(open: bool) -> Self {
        let path = backend::data_dir().join("bug-issues.json");
        let persisted = load_persisted(&path);
        Self { open, store_path: Some(path), persisted, ..Self::default() }
    }

    /// Test constructor with an explicit store path.
    #[cfg(test)]
    fn with_store(path: std::path::PathBuf) -> Self {
        let persisted = load_persisted(&path);
        Self { store_path: Some(path), persisted, ..Self::default() }
    }

    /// Applies persisted state/severity to a fresh entry.
    fn apply_persisted(&self, entry: &mut BugEntry) {
        if let Some(saved) = self.persisted.get(&entry.fingerprint()) {
            entry.state = saved.state;
            entry.fixed_in = saved.fixed_in.clone();
            entry.severity = saved.severity;
        }
    }

    /// Records one entry's management state to disk.
    fn persist_entry(&mut self, entry: &BugEntry) {
        self.persisted.insert(
            entry.fingerprint(),
            PersistedIssue {
                state: entry.state,
                fixed_in: entry.fixed_in.clone(),
                severity: entry.severity,
            },
        );
        if let Some(path) = &self.store_path {
            save_persisted(path, &self.persisted);
        }
    }

    /// Sets an issue's state, persisting it. Marking fixed
    /// records the current version; reopening clears it.
    pub(crate) fn set_state(&mut self, index: usize, state: IssueState) {
        let Some(entry) = self.entries.get_mut(index) else {
            return;
        };
        entry.state = state;
        entry.fixed_in = if state == IssueState::Fixed {
            Some(env!("CARGO_PKG_VERSION").to_owned())
        } else {
            None
        };
        let entry = entry.clone();
        self.persist_entry(&entry);
    }

    /// Sets an issue's severity, persisting it.
    pub(crate) fn set_severity(&mut self, index: usize, severity: Severity) {
        let Some(entry) = self.entries.get_mut(index) else {
            return;
        };
        entry.severity = severity;
        let entry = entry.clone();
        self.persist_entry(&entry);
    }

    /// Indices of entries matching the popup search + filter,
    /// newest first (the stored order).
    pub(crate) fn visible_indices(&self) -> Vec<usize> {
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, e)| self.filter.matches(e.state) && e.matches_query(&self.query))
            .map(|(i, _)| i)
            .collect()
    }

    /// Visible indices grouped by subsystem/area, groups in
    /// first-appearance order.
    pub(crate) fn visible_groups(&self) -> Vec<(String, Vec<usize>)> {
        let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
        for index in self.visible_indices() {
            let key = self.entries[index].group_key();
            match groups.iter_mut().find(|(k, _)| *k == key) {
                Some((_, members)) => members.push(index),
                None => groups.push((key, vec![index])),
            }
        }
        groups
    }

    /// Counts for the popup summary line.
    pub(crate) fn summary_counts(&self) -> (usize, usize, usize) {
        let new = self.entries.iter().filter(|e| e.state == IssueState::New).count();
        let critical = self.entries.iter().filter(|e| e.severity == Severity::Critical).count();
        (self.entries.len(), new, critical)
    }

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
            // A recurrence after a fix is a regression: the
            // issue reopens instead of staying fixed.
            let reopened = entry.state == IssueState::Fixed;
            if reopened {
                entry.state = IssueState::New;
                entry.fixed_in = None;
            }
            if entry.count == 5 {
                entry.severity = entry.severity.bumped();
            }
            self.entries.insert(0, entry);
            if reopened {
                let entry = self.entries[0].clone();
                self.persist_entry(&entry);
            }
            return;
        }
        let area = error_area(&notice.text);
        let cause = likely_cause(&notice.text);
        let mut entry = BugEntry {
            message: notice.text.clone(),
            at_unix: now,
            last_unix: now,
            count: 1,
            area,
            cause,
            kind: BugKind::Error,
            origin: notice.origin.clone(),
            detail: notice.detail.clone(),
            crash: None,
            state: IssueState::New,
            fixed_in: None,
            severity: derive_severity(BugKind::Error, area, cause, 1),
        };
        self.apply_persisted(&mut entry);
        if entry.state == IssueState::Fixed {
            // Seen again after the fix shipped: regression.
            entry.state = IssueState::New;
            entry.fixed_in = None;
            self.entries.insert(0, entry);
            let entry = self.entries[0].clone();
            self.persist_entry(&entry);
        } else {
            self.entries.insert(0, entry);
        }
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
            let mut entry = BugEntry {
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
                state: IssueState::New,
                fixed_in: None,
                severity: Severity::Critical,
            };
            self.apply_persisted(&mut entry);
            self.entries.insert(0, entry);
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

    /// Marks every current entry seen (opening the panel):
    /// the rail dot clears and New issues become Seen.
    pub(crate) fn mark_seen(&mut self) {
        self.seen_count = self.entries.len();
        let mut changed = Vec::new();
        for entry in &mut self.entries {
            if entry.state == IssueState::New {
                entry.state = IssueState::Seen;
                changed.push(entry.clone());
            }
        }
        for entry in &changed {
            self.persist_entry(entry);
        }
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

/// Loads persisted issue state. A missing or unreadable file
/// is an empty map: management state must never block the
/// log itself.
fn load_persisted(path: &std::path::Path) -> std::collections::HashMap<String, PersistedIssue> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return std::collections::HashMap::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return std::collections::HashMap::new();
    };
    let mut out = std::collections::HashMap::new();
    if let Some(map) = value.as_object() {
        for (fingerprint, saved) in map {
            let state = saved.get("state").and_then(|v| v.as_str()).and_then(IssueState::from_str);
            let severity =
                saved.get("severity").and_then(|v| v.as_str()).and_then(Severity::from_str);
            if let (Some(state), Some(severity)) = (state, severity) {
                out.insert(
                    fingerprint.clone(),
                    PersistedIssue {
                        state,
                        fixed_in: saved.get("fixed_in").and_then(|v| v.as_str()).map(str::to_owned),
                        severity,
                    },
                );
            }
        }
    }
    out
}

/// Saves persisted issue state atomically (temp + rename),
/// owner-only on Unix. Best effort: a failed save loses the
/// management state, never the issue itself.
fn save_persisted(
    path: &std::path::Path,
    persisted: &std::collections::HashMap<String, PersistedIssue>,
) {
    let mut map = serde_json::Map::new();
    for (fingerprint, saved) in persisted {
        map.insert(
            fingerprint.clone(),
            serde_json::json!({
                "state": saved.state.as_str(),
                "fixed_in": saved.fixed_in,
                "severity": saved.severity.as_str(),
            }),
        );
    }
    let Ok(text) = serde_json::to_string_pretty(&serde_json::Value::Object(map)) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, text).is_ok() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        let _ = std::fs::rename(&tmp, path);
    }
}

/// GitHub-ready markdown for one issue: summary table plus
/// the full auditable report in a code fence. The report
/// text arrives already scrubbed by `core::error_report`;
/// this only formats it.
pub(crate) fn issue_markdown(entry: &BugEntry, report_text: &str) -> String {
    let origin = entry
        .origin
        .as_ref()
        .map(|o| format!("{}/{} ({})", o.subsystem, o.operation, o.kind))
        .unwrap_or_else(|| entry.group_key());
    format!(
        "## {}\n\n\
         | Field | Value |\n\
         |---|---|\n\
         | Fingerprint | `{}` |\n\
         | Group | {} |\n\
         | Origin | {} |\n\
         | Severity | {} |\n\
         | State | {}{} |\n\
         | Occurrences | {} |\n\n\
         ```text\n{}\n```\n",
        entry.message,
        entry.fingerprint(),
        entry.group_key(),
        origin,
        entry.severity.as_str(),
        entry.state.as_str(),
        entry.fixed_in.as_ref().map(|v| format!(" in {v}")).unwrap_or_default(),
        entry.count,
        report_text.trim_end(),
    )
}

/// GitHub-ready markdown bundle for a set of issues: one
/// header with counts, then each issue. This is the one-tap
/// report body and the exported bundle content.
pub(crate) fn bundle_markdown(issues: &[(BugEntry, String)]) -> String {
    let critical = issues.iter().filter(|(e, _)| e.severity == Severity::Critical).count();
    let mut out = format!(
        "# whatNext bug report bundle\n\n{} issue(s), {} critical. Generated locally; \
         reports contain no phone numbers, chat identifiers, message contents, or \
         contact names. Please check once more before submitting.\n\n",
        issues.len(),
        critical,
    );
    for (entry, report_text) in issues {
        out.push_str(&issue_markdown(entry, report_text));
        out.push('\n');
    }
    out
}

/// Writes a bundle to `bug-reports/` under the data dir,
/// owner-only on Unix, and returns its path.
pub(crate) fn export_bundle(markdown: &str) -> std::io::Result<std::path::PathBuf> {
    let dir = backend::data_dir().join("bug-reports");
    std::fs::create_dir_all(&dir)?;
    let stamp = crate::state::now_unix();
    let path = dir.join(format!("whatnext-bug-bundle-{stamp}.md"));
    std::fs::write(&path, markdown)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(path)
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
pub(super) fn area_key(area: BugArea) -> &'static str {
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
pub(super) fn cause_key(cause: LikelyCause) -> &'static str {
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
pub(super) fn text_action(ui: &mut egui::Ui, label: &str, color: egui::Color32) -> bool {
    ui.add(
        egui::Label::new(RichText::new(label).size(TEXT_CAPTION).color(color))
            .sense(egui::Sense::click()),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
    .clicked()
}

/// The empty center: the composed native anatomy every other
/// list panel uses (glyph disc, title, caption, and the Report
/// a bug action centered under it). The bare top-left label
/// this replaces read as stray text, not an empty state.
/// Returns whether the action was clicked.
pub(super) fn bug_center_empty(ui: &mut egui::Ui, t: core::theme::Tokens) -> bool {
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
            "0.8.0",
            core::error_report::SessionSummary::demo(),
        );
        let bundle = bundle_markdown(&[(entry, report.to_text())]);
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
}

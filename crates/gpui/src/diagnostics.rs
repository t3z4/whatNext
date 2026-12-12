//! Launch diagnostics: the one-shot `--state-dump <path>` and
//! `--diagnostic-bundle`, the egui `consume_pending_dev_actions`
//! contract, the `--dev-protocol` file channel the shell
//! polls, the egui `poll_dev_protocol` contract, and the
//! debug banner and inspector the shell paints while
//! `--debug` stands, the egui `draw_debug_banner` and
//! `draw_debug_screen` over the data this shell holds. All compile
//! into debug and test builds only; in a release build the
//! flags are inert, exactly as the egui stubs leave them, and
//! `--debug` writes structured logs alone.
//!
//! The dump is counts and mode only. Never names, titles, JIDs,
//! phone numbers or message bodies, so it is safe to attach to
//! a bug report or feed an agent. The bundle is the shared
//! `core::debug::build_bundle` zip: redacted debug logs, the
//! in-app log ring as the timeline, the state summary, build
//! info and the latest crash report. Message bodies never ride
//! it: this shell keeps no trace ring with bodies to opt in.

use std::path::{Path, PathBuf};

/// The one-shot diagnostic flags a launch carried. Parsed in
/// `main` before the instance lock, consumed by the shell on
/// its first frame (the egui first-frame rule), then empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaunchDiagnostics {
    /// `--state-dump <path>`: write the JSON state dump here.
    pub state_dump: Option<PathBuf>,
    /// `--diagnostic-bundle`: export the bundle zip with no
    /// dialog and no bodies, ever.
    pub diagnostic_bundle: bool,
    /// `--debug` stood on the command line. The persisted
    /// Advanced choice turns logging on beside it but is not
    /// debug mode, the egui split.
    pub debug: bool,
    /// `--dev-protocol`: poll the local file channel in the
    /// data dir for JSON requests. Implies debug, the egui
    /// rule, so the log ring feeds the state answers.
    pub dev_protocol: bool,
}

/// Every name the dev protocol's `navigate` action accepts
/// and its `surfaces` action returns: the destinations this
/// shell paints, named as the state dump names them, plus
/// the search-family pages, the bug center overlay and
/// the debug inspector that stand on a destination of
/// their own. The app lock gate is not a navigate
/// target: the egui `locked` screen is the locked-chats
/// folder, a different surface, and no door here locks
/// the window for a file request.
pub const DEV_SURFACES: &[&str] = &[
    "chats",
    "calls",
    "status",
    "channels",
    "communities",
    "settings",
    "theme",
    "location",
    "media",
    "search",
    "archived",
    "starred",
    "labels",
    "about",
    "new-chat",
    "business",
    "connect",
    "bug-center",
    "debug",
];

impl LaunchDiagnostics {
    /// Parses the diagnostic flags out of a launch argv. Every
    /// other token is ignored here; the shell's other doors
    /// read their own flags. `--state-dump` takes the next
    /// token as its path, the egui rule, and a trailing flag
    /// with no token after it arms nothing.
    #[must_use]
    pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Self {
        let mut parsed = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--debug" => parsed.debug = true,
                "--dev-protocol" => {
                    parsed.dev_protocol = true;
                    parsed.debug = true;
                }
                "--diagnostic-bundle" => parsed.diagnostic_bundle = true,
                "--state-dump" => {
                    if let Some(path) = args.next() {
                        parsed.state_dump = Some(PathBuf::from(path));
                    }
                }
                _ => {}
            }
        }
        parsed
    }

    /// Whether a one-shot action still stands unconsumed.
    #[must_use]
    pub const fn pending(&self) -> bool {
        self.state_dump.is_some() || self.diagnostic_bundle
    }
}

/// The shell facts a state dump names, gathered by the shell
/// at consume time. Counts and mode only by construction:
/// there is no field a name, title or body could ride.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateSnapshot {
    /// The standing destination's stable name.
    pub screen: &'static str,
    /// The standing color scheme's name.
    pub theme: &'static str,
    /// List and conversation take turns full-width.
    pub single_pane: bool,
    /// The true 9:16 phone shape stands.
    pub portrait: bool,
    /// A conversation stands open in the pane.
    pub conversation_open: bool,
    /// The live shell, not the demo.
    pub live_mode: bool,
    /// The live shell runs the deterministic fake backend
    /// (no `whatsapp` feature in this build).
    pub fake_backend: bool,
    /// The connection state's stable name, reason text never
    /// included: a lost reason can carry a server string.
    pub link_status: &'static str,
    /// `--debug` stood on the command line.
    pub debug_mode: bool,
    /// `--dev-protocol` stood on the command line.
    pub dev_protocol: bool,
    /// Chats in the standing snapshot.
    pub chats: usize,
    /// Unread total across those chats.
    pub unread_total: u64,
    /// The selected chat id, when one stands.
    pub selected_chat: Option<u64>,
    /// Conversation rows loaded for the open chat.
    pub conversation_messages_loaded: usize,
    /// A toast stands.
    pub notice_present: bool,
    /// Entries in the in-app log ring.
    pub trace_entries: usize,
}

/// The machine-readable state dump, schema 1, the egui field
/// set over the facts this shell actually holds: no git or
/// target stamp, because this crate has no build script
/// minting them, rather than invented values.
#[must_use]
pub fn state_dump_json(snapshot: &StateSnapshot, version: &str) -> String {
    let dump = serde_json::json!({
        "schema": 1,
        "app": "whatNext",
        "version": version,
        "screen": snapshot.screen,
        "theme": snapshot.theme,
        "single_pane": snapshot.single_pane,
        "portrait": snapshot.portrait,
        "conversation_open": snapshot.conversation_open,
        "live_mode": snapshot.live_mode,
        "fake_backend": snapshot.fake_backend,
        "link_status": snapshot.link_status,
        "debug_mode": snapshot.debug_mode,
        "dev_protocol": snapshot.dev_protocol,
        "chats": snapshot.chats,
        "unread_total": snapshot.unread_total,
        "selected_chat": snapshot.selected_chat,
        "conversation_messages_loaded": snapshot.conversation_messages_loaded,
        "notice_present": snapshot.notice_present,
        "trace_entries": snapshot.trace_entries,
        "surfaces": DEV_SURFACES,
    });
    serde_json::to_string_pretty(&dump).unwrap_or_else(|_| "{}".to_owned())
}

/// One poll of the dev-protocol file channel under
/// `<data dir>/dev-protocol/`, the egui `poll_dev_protocol`
/// contract: the agent writes `request.json`
/// (`{"id": "...", "action": "...", ...}`), the handler
/// answers the action, and the response lands in
/// `response.json` through a renamed temp file, owner-only,
/// with the request consumed. An id that already answered
/// is left standing unanswered, the egui dedupe, so a
/// request the agent re-reads never runs twice; the next
/// request overwrites it. A request that is not JSON
/// answers the egui bad-request error under an empty id.
/// Returns whether a response was written, so the shell
/// notifies only when the channel actually moved.
pub fn poll_dev_protocol(
    dir: &Path,
    last_request: &mut Option<String>,
    mut handle: impl FnMut(&str, &serde_json::Value) -> Result<serde_json::Value, String>,
) -> bool {
    let request_path = dir.join("request").with_extension("json");
    let Ok(text) = std::fs::read_to_string(&request_path) else {
        return false;
    };
    let response = match serde_json::from_str::<serde_json::Value>(&text) {
        Ok(request) => {
            let id = request["id"].as_str().unwrap_or("").to_owned();
            if !id.is_empty() && last_request.as_deref() == Some(&id) {
                return false;
            }
            *last_request = Some(id.clone());
            let action = request["action"].as_str().unwrap_or("");
            match handle(action, &request) {
                Ok(result) => serde_json::json!({"id": id, "ok": true, "result": result}),
                Err(message) => serde_json::json!({"id": id, "ok": false, "error": message}),
            }
        }
        Err(error) => {
            serde_json::json!({"id": "", "ok": false, "error": format!("bad request json: {error}")})
        }
    };
    let _ = std::fs::create_dir_all(dir);
    let response_path = dir.join("response").with_extension("json");
    let mut tmp = response_path.clone().into_os_string();
    tmp.push(".tmp");
    if write_private(Path::new(&tmp), response.to_string().as_bytes()).is_ok() {
        let _ = std::fs::rename(Path::new(&tmp), &response_path);
    }
    let _ = std::fs::remove_file(&request_path);
    true
}

/// The severity choices the inspector's live log viewer
/// offers, the egui selectable labels whole: the label and
/// the highest rank it admits (`None` admits every level).
pub const LOG_SEVERITIES: [(&str, Option<u8>); 5] = [
    ("All", None),
    ("Error", Some(0)),
    ("Warn+", Some(1)),
    ("Info+", Some(2)),
    ("Debug+", Some(3)),
];

/// A section heading with an honest count: a capped list
/// says how much of the whole it shows instead of looking
/// complete, the egui `count_heading`.
#[must_use]
pub fn count_heading(title: &str, shown: usize, total: usize) -> String {
    if shown < total {
        format!("{title} (showing {shown} of {total})")
    } else {
        format!("{title} ({total})")
    }
}

/// The inspector's live log section over the standing ring
/// entries, the egui `draw_log_viewer` read: every entry
/// the severity and the substring admit counts in the
/// heading, the newest hundred paint newest first in the
/// egui line shape, and an empty match says so instead of
/// painting nothing. The substring reads the module target
/// and the message case-insensitively, the ring's own
/// `filtered` rule, so the two filters compose exactly as
/// they do in the egui viewer. Entries were redacted at
/// push, so no line here can carry a secret the ring did
/// not already scrub.
#[must_use]
pub fn inspector_log_lines(
    entries: &[core::debug::LogEntry],
    max_rank: Option<u8>,
    needle: &str,
) -> (String, Vec<String>) {
    let needle = needle.to_ascii_lowercase();
    let matching: Vec<&core::debug::LogEntry> = entries
        .iter()
        .filter(|entry| max_rank.is_none_or(|rank| core::debug::level_rank(&entry.level) <= rank))
        .filter(|entry| {
            needle.is_empty()
                || entry.target.to_ascii_lowercase().contains(&needle)
                || entry.message.to_ascii_lowercase().contains(&needle)
        })
        .collect();
    let shown = matching.len().min(100);
    let heading = count_heading("Live logs", shown, matching.len());
    if matching.is_empty() {
        return (heading, vec!["(no log entries match)".to_owned()]);
    }
    let lines = matching
        .iter()
        .rev()
        .take(shown)
        .map(|entry| {
            format!("#{} {:<5} {} {}", entry.seq, entry.level, entry.target, entry.message)
        })
        .collect();
    (heading, lines)
}

/// Writes a file owner-only on Unix (state dumps and bundles
/// carry session shape), the egui `write_private`: 0600 from
/// creation, not a chmod after a default-permissions write,
/// so the bytes never sit readable while the write flies.
///
/// # Errors
/// The parent folder or the file itself could not be written.
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    use std::io::Write as _;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path)?;
    file.write_all(bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// The in-app log ring as timeline JSON. Entries were redacted
/// at push and the bundle builder scrubs again; no message
/// body exists in this ring to include or exclude.
fn timeline_json() -> String {
    let entries = core::debug::log_ring()
        .lock()
        .map(|ring| ring.filtered(None, "", usize::MAX))
        .unwrap_or_default();
    let rows: Vec<serde_json::Value> = entries
        .iter()
        .map(|entry| {
            serde_json::json!({
                "seq": entry.seq,
                "level": entry.level,
                "target": entry.target,
                "message": entry.message,
            })
        })
        .collect();
    serde_json::to_string_pretty(&rows).unwrap_or_else(|_| "[]".to_owned())
}

/// Exports the diagnostic bundle zip under
/// `<data dir>/debug/whatNext-debug-bundle.zip`, the egui
/// path, and returns where it landed. Debug logs are the
/// daily appender files (`whatNext-debug.log.<date>`), the
/// name the prune rule already corrected to; an extension
/// check would select none of them. The write lands through
/// a sibling temp file renamed over the target, owner-only
/// on Unix, so a reader never sees a half-written bundle.
///
/// # Errors
/// The bundle could not be built or written; the message is
/// the egui toast wording's tail.
pub fn export_bundle(
    data_dir: &Path,
    state_summary_json: String,
    version: &str,
) -> Result<PathBuf, String> {
    let dir = data_dir.join("debug");
    let _ = std::fs::create_dir_all(&dir);
    let mut logs: Vec<(String, String)> = Vec::new();
    if let Ok(read) = std::fs::read_dir(&dir) {
        for entry in read.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("whatNext-debug.log") {
                if let Ok(text) = std::fs::read_to_string(entry.path()) {
                    logs.push((name, text));
                }
            }
        }
    }
    logs.sort();
    // Latest crash report, if any.
    let mut crash: Option<String> = None;
    if let Ok(read) = std::fs::read_dir(data_dir.join("crashes")) {
        let mut files: Vec<PathBuf> = read.flatten().map(|entry| entry.path()).collect();
        files.sort();
        if let Some(last) = files.last() {
            crash = std::fs::read_to_string(last).ok();
        }
    }
    let inputs = core::debug::BundleInputs {
        timeline_json: timeline_json(),
        logs,
        build_info: format!("whatNext {version}\ndebug mode bundle"),
        crash_report: crash,
        state_summary_json,
    };
    let bytes = core::debug::build_bundle(&inputs).map_err(|error| error.to_string())?;
    let path = dir.join("whatNext-debug-bundle.zip");
    let tmp = dir.join("whatNext-debug-bundle.zip.tmp");
    write_private(&tmp, &bytes).map_err(|error| error.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|error| error.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot() -> StateSnapshot {
        StateSnapshot {
            screen: "chats",
            theme: "Dark",
            single_pane: false,
            portrait: false,
            conversation_open: true,
            live_mode: false,
            fake_backend: false,
            link_status: "demo",
            debug_mode: true,
            dev_protocol: true,
            chats: 3,
            unread_total: 7,
            selected_chat: Some(2),
            conversation_messages_loaded: 11,
            notice_present: false,
            trace_entries: 5,
        }
    }

    #[test]
    fn launch_flags_parse_the_egui_spellings() {
        let parsed = LaunchDiagnostics::parse(
            ["--demo", "--state-dump", "/tmp/dump.json", "--diagnostic-bundle", "--dev-protocol"]
                .map(str::to_owned),
        );
        // The dev protocol implies debug, the egui rule.
        assert!(
            parsed.debug && parsed.dev_protocol && parsed.diagnostic_bundle && parsed.pending()
        );
        assert_eq!(parsed.state_dump.as_deref(), Some(Path::new("/tmp/dump.json")));
        // A trailing --state-dump with no path arms nothing,
        // and a plain launch stands empty.
        assert!(!LaunchDiagnostics::parse(["--state-dump".to_owned()]).pending());
        assert_eq!(LaunchDiagnostics::parse(Vec::<String>::new()), LaunchDiagnostics::default());
    }

    #[test]
    fn state_dump_carries_counts_not_content() {
        let dump: serde_json::Value =
            serde_json::from_str(&state_dump_json(&snapshot(), "0.2.0")).unwrap();
        assert_eq!(dump["schema"], 1);
        assert_eq!(dump["app"], "whatNext");
        assert_eq!(dump["screen"], "chats");
        assert_eq!(dump["chats"], 3);
        assert_eq!(dump["unread_total"], 7);
        assert_eq!(dump["selected_chat"], 2);
        assert_eq!(dump["conversation_messages_loaded"], 11);
        assert_eq!(dump["trace_entries"], 5);
        assert!(dump["surfaces"].as_array().is_some_and(|rows| !rows.is_empty()));
        assert_eq!(dump["dev_protocol"], true);
        // No field a name, title, JID or body could ride, and
        // no invented git or target stamp.
        for absent in ["git", "target", "name", "title", "jid", "body"] {
            assert!(dump.get(absent).is_none(), "{absent} must not stand in the dump");
        }
    }

    #[test]
    fn dev_protocol_channel_answers_dedupes_and_consumes() {
        let dir =
            std::env::temp_dir().join(format!("whatnext-gpui-dev-protocol-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let request = dir.join("request").with_extension("json");
        let response = dir.join("response").with_extension("json");
        let mut last = None;
        // No request standing: the poll moves nothing.
        assert!(!poll_dev_protocol(&dir, &mut last, |_, _| {
            panic!("no request, no handler call")
        }));
        std::fs::write(&request, r#"{"id": "1", "action": "state"}"#).unwrap();
        assert!(poll_dev_protocol(&dir, &mut last, |action, _| {
            assert_eq!(action, "state");
            Ok(serde_json::json!({"screen": "chats"}))
        }));
        assert!(!request.exists(), "the request is consumed");
        let answered: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&response).unwrap()).unwrap();
        assert_eq!(answered["id"], "1");
        assert_eq!(answered["ok"], true);
        assert_eq!(answered["result"]["screen"], "chats");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&response).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // The same id again stands unanswered, the egui
        // dedupe, until a new id overwrites it.
        std::fs::write(&request, r#"{"id": "1", "action": "state"}"#).unwrap();
        assert!(!poll_dev_protocol(&dir, &mut last, |_, _| {
            panic!("a duplicate id never runs twice")
        }));
        assert!(request.exists());
        // A handler error and a bad request both answer
        // ok false with the named error, and consume.
        std::fs::write(&request, r#"{"id": "2", "action": "bogus"}"#).unwrap();
        assert!(poll_dev_protocol(&dir, &mut last, |action, _| {
            Err(format!("unknown action {action}"))
        }));
        let refused: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&response).unwrap()).unwrap();
        assert_eq!(refused["ok"], false);
        assert_eq!(refused["error"], "unknown action bogus");
        std::fs::write(&request, "not json").unwrap();
        assert!(poll_dev_protocol(&dir, &mut last, |_, _| {
            panic!("bad json never reaches the handler")
        }));
        let bad: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&response).unwrap()).unwrap();
        assert_eq!(bad["id"], "");
        assert_eq!(bad["ok"], false);
        assert!(bad["error"].as_str().is_some_and(|e| e.starts_with("bad request json")));
        assert!(!request.exists());
        // Every surface the channel names is unique, the
        // inspector stands listed now that it paints, and
        // the gate stays unlisted.
        let mut seen = std::collections::HashSet::new();
        for name in DEV_SURFACES {
            assert!(seen.insert(*name), "duplicate surface {name}");
        }
        assert!(!DEV_SURFACES.contains(&"lock") && DEV_SURFACES.contains(&"debug"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn inspector_log_lines_filter_cap_and_count_honestly() {
        let entry = |seq: u64, level: &str| core::debug::LogEntry {
            seq,
            level: level.to_owned(),
            target: "shell".to_owned(),
            message: format!("line {seq}"),
        };
        let entries: Vec<_> =
            (1..=105).map(|seq| entry(seq, if seq % 5 == 0 { "error" } else { "info" })).collect();
        // All admits every entry; the newest hundred paint
        // newest first and the heading says what it caps.
        let (heading, lines) = inspector_log_lines(&entries, None, "");
        assert_eq!(heading, "Live logs (showing 100 of 105)");
        assert_eq!(lines.len(), 100);
        assert_eq!(lines[0], "#105 error shell line 105");
        assert_eq!(lines[99], "#6 info  shell line 6");
        // Error admits the severe rank alone.
        let (heading, lines) = inspector_log_lines(&entries, Some(0), "");
        assert_eq!(heading, "Live logs (21)");
        assert!(lines.iter().all(|line| line.contains(" error ")));
        // The substring reads target and message
        // case-insensitively and composes with the
        // severity: "LINE 10" admits the entries whose
        // message carries it (10 and 100 to 105), and
        // Error narrows those to the three severe ones.
        let (heading, lines) = inspector_log_lines(&entries, None, "LINE 10");
        assert_eq!(heading, "Live logs (7)");
        assert_eq!(lines[0], "#105 error shell line 105");
        let (heading, lines) = inspector_log_lines(&entries, Some(0), "line 10");
        assert_eq!(heading, "Live logs (3)");
        assert!(lines.iter().all(|line| line.contains(" error ")));
        let (heading, _) = inspector_log_lines(&entries, None, "SHELL");
        assert_eq!(heading, "Live logs (showing 100 of 105)");
        let (heading, lines) = inspector_log_lines(&entries, None, "no such text");
        assert_eq!(heading, "Live logs (0)");
        assert_eq!(lines, ["(no log entries match)"]);
        // An empty match says so under a zero heading.
        let (heading, lines) = inspector_log_lines(&[], None, "");
        assert_eq!(heading, "Live logs (0)");
        assert_eq!(lines, ["(no log entries match)"]);
        // The severity labels are the egui five, in order.
        assert_eq!(
            LOG_SEVERITIES.map(|(label, _)| label),
            ["All", "Error", "Warn+", "Info+", "Debug+"]
        );
    }

    #[test]
    fn bundle_exports_daily_logs_state_and_crash_owner_only() {
        let dir =
            std::env::temp_dir().join(format!("whatnext-gpui-diagnostics-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let debug = dir.join("debug");
        std::fs::create_dir_all(&debug).unwrap();
        std::fs::create_dir_all(dir.join("crashes")).unwrap();
        std::fs::write(debug.join("whatNext-debug.log.2026-12-12"), "daily log line").unwrap();
        std::fs::write(debug.join("unrelated.txt"), "not a log").unwrap();
        std::fs::write(dir.join("crashes").join("crash-1.txt"), "crash text").unwrap();
        let path = export_bundle(&dir, state_dump_json(&snapshot(), "0.2.0"), "0.2.0").unwrap();
        assert_eq!(path, debug.join("whatNext-debug-bundle.zip"));
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..2], b"PK", "the bundle is a zip");
        let text = String::from_utf8_lossy(&bytes);
        for member in [
            "timeline.json",
            "state-summary.json",
            "build-info.txt",
            "logs/whatNext-debug.log.2026-12-12",
            "crash-report.txt",
        ] {
            assert!(text.contains(member), "{member} stands in the bundle");
        }
        assert!(!text.contains("unrelated.txt"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // The dump write itself is owner-only and creates parents.
        let dump_path = dir.join("nested").join("dump.json");
        write_private(&dump_path, b"{}").unwrap();
        assert_eq!(std::fs::read_to_string(&dump_path).unwrap(), "{}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&dump_path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

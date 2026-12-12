//! One-shot launch diagnostics: `--state-dump <path>` and
//! `--diagnostic-bundle`, the egui `consume_pending_dev_actions`
//! contract. Both compile into debug and test builds only; in a
//! release build the flags are inert, exactly as the egui stubs
//! leave them, and `--debug` writes structured logs alone.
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
}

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
/// target stamp (this crate has no build script minting them)
/// and no dev-protocol flag (that channel does not stand
/// here yet), rather than invented values.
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
        "chats": snapshot.chats,
        "unread_total": snapshot.unread_total,
        "selected_chat": snapshot.selected_chat,
        "conversation_messages_loaded": snapshot.conversation_messages_loaded,
        "notice_present": snapshot.notice_present,
        "trace_entries": snapshot.trace_entries,
        "surfaces": crate::surfaces::Surface::ALL.map(|surface| surface.name()),
    });
    serde_json::to_string_pretty(&dump).unwrap_or_else(|_| "{}".to_owned())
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
            ["--demo", "--debug", "--state-dump", "/tmp/dump.json", "--diagnostic-bundle"]
                .map(str::to_owned),
        );
        assert!(parsed.debug && parsed.diagnostic_bundle && parsed.pending());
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
        // No field a name, title, JID or body could ride, and
        // no invented git, target or dev-protocol stamp.
        for absent in ["git", "target", "dev_protocol", "name", "title", "jid", "body"] {
            assert!(dump.get(absent).is_none(), "{absent} must not stand in the dump");
        }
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

//! Tests for crash reporting (split from crash.rs).
use super::*;

fn temp_dir(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("whatNext-crash-test-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn report_round_trips_and_redacts_home() {
    let dir = temp_dir("roundtrip");
    let home = Path::new("/home/someone");
    let report = CrashReport::capture(
        env!("CARGO_PKG_VERSION"),
        "index out of bounds in /home/someone/app".to_owned(),
        Some("/home/someone/src/main.rs:10:5".to_owned()),
        "frame at /home/someone/lib.rs".to_owned(),
    );
    let ts = report.timestamp_unix;
    let path = report.write_to(&dir, Some(home)).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("/home/someone"), "home path must be scrubbed: {text}");
    assert!(text.contains("~/app"), "redaction replaces the prefix with ~");
    let back = CrashReport::read_from(&path).unwrap();
    assert_eq!(back.timestamp_unix, ts);
    assert!(back.panic_message.contains("~/app"));
    assert!(back.location.unwrap().starts_with("~/src"));
    std::fs::remove_dir_all(&dir).ok();
}

/// A written report is owner-only (0600)
/// from creation, not merely tightened by a later pass.
#[cfg(unix)]
#[test]
fn written_report_is_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("permissions");
    let report =
        CrashReport::capture(env!("CARGO_PKG_VERSION"), "boom".to_owned(), None, "bt".to_owned());
    let path = report.write_to(&dir, None).unwrap();
    let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "a crash report is created owner-only: {path:?}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn unseen_report_respects_dismissal() {
    let dir = temp_dir("seen");
    let report =
        CrashReport::capture(env!("CARGO_PKG_VERSION"), "boom".to_owned(), None, "bt".to_owned());
    let ts = report.timestamp_unix;
    report.write_to(&dir, None).unwrap();
    assert!(unseen_report(&dir).is_some());
    mark_seen(&dir, ts).unwrap();
    assert!(unseen_report(&dir).is_none());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn crash_issue_url_is_prefilled_and_clean() {
    let report = CrashReport::capture(
        env!("CARGO_PKG_VERSION"),
        "boom".to_owned(),
        Some("src/x.rs:1:1".to_owned()),
        "bt".to_owned(),
    );
    let url = crash_issue_url(&report);
    assert!(url.starts_with("https://github.com/t3z4/whatNext/issues/new?"));
    assert!(url.contains("template=crash-report.md"));
    assert!(url.contains("Crash%3A%20boom"), "title is encoded: {url}");
    assert!(!url.contains(' '), "no raw spaces in a URL");
}

#[test]
fn capture_redacts_json_shaped_and_basic_auth_secrets() {
    // JSON spellings and Basic auth must not survive,
    // in the in-memory report, its summary, or the file.
    let report = CrashReport::capture(
        env!("CARGO_PKG_VERSION"),
        r#"failed with {"api_key": "jsonsecret123", "apiKey": "camelSecret456", "apikey": "lowerSecret789"} and Authorization: Basic dXNlcjpwYXNzd29yZA=="#.to_owned(),
        None,
        "bt".to_owned(),
    );
    for text in [report.panic_message.clone(), report.summary(), report.full_text()] {
        assert!(!text.contains("jsonsecret123"), "{text}");
        assert!(!text.contains("camelSecret456"), "{text}");
        assert!(!text.contains("lowerSecret789"), "{text}");
        assert!(!text.contains("dXNlcjpwYXNzd29yZA=="), "{text}");
    }
    // Existing shapes stay covered (Bearer via the debug scrubber).
    let report = CrashReport::capture(
        env!("CARGO_PKG_VERSION"),
        "Authorization: Bearer abcDEF123456789".to_owned(),
        None,
        "bt".to_owned(),
    );
    assert!(!report.summary().contains("abcDEF123456789"), "{}", report.summary());
    assert!(report.summary().contains("Bearer ***"), "{}", report.summary());
}

/// The version stamp is whatever the caller passed, never
/// this crate's own package version: the panic hook passes
/// the app binary's version, and a report must carry that.
#[test]
fn capture_stamps_the_version_it_is_given() {
    let report = CrashReport::capture("9.9.9-pin", "boom".to_owned(), None, "bt".to_owned());
    assert_eq!(report.app_version, "9.9.9-pin");
    assert!(report.full_text().starts_with("whatNext 9.9.9-pin crash report"));
}

#[test]
fn read_from_reredacts_a_hand_placed_report() {
    // A crash file that was NOT produced by the current
    // write_to (older build / hand-placed) is scrubbed on load.
    let dir = temp_dir("reredact");
    let path = dir.join("crash-1.json");
    let raw = serde_json::json!({
        "app_version": "0.0.0",
        "os": "linux",
        "arch": "x86_64",
        "timestamp_unix": 1,
        "panic_message": "boom {\"api_key\": \"plantedsecret42\"}",
        "location": null,
        "backtrace": "bt",
    });
    std::fs::write(&path, raw.to_string()).unwrap();
    let loaded = CrashReport::read_from(&path).unwrap();
    assert!(!loaded.panic_message.contains("plantedsecret42"), "{}", loaded.panic_message);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn percent_encoding_keeps_unreserved() {
    assert_eq!(percent_encode("a b&c~d"), "a%20b%26c~d");
}

#[test]
fn scrub_survives_length_changing_unicode_before_a_secret() {
    // `İ` lowercases to a longer byte string. Offsets computed
    // on a lowercased copy used to shift every later span: the
    // mask landed on the wrong bytes (secret survives) or
    // `replace_range` panicked, inside the panic hook itself.
    let out = scrub_secrets("İstanbul apiKey=supersecretvalue99");
    assert!(!out.contains("supersecretvalue99"), "{out}");
    assert!(out.contains("apiKey=***"), "{out}");
    let out = scrub_secrets("İ Basic dXNlcjpwYXNzd29yZA==");
    assert!(!out.contains("dXNlcjpwYXNzd29yZA=="), "{out}");
    // Degenerate inputs pass through untouched.
    assert_eq!(scrub_secrets(""), "");
    assert_eq!(scrub_secrets("İıß"), "İıß");
}

#[test]
fn scrub_masks_pretty_printed_json_secrets() {
    // Pretty-printed JSON puts newlines around the colon; the
    // value must still be masked, not copied as an ordinary
    // quoted string.
    for text in [
        "{\"api_key\":\n  \"plantedsecret42\"}",
        "{\"api_key\"\n:\n\"plantedsecret42\"}",
        "{\"token\":\r\n\t\"plantedsecret42\"}",
        "{\"password\":\n  plantedsecret42}",
    ] {
        let out = scrub_secrets(text);
        assert!(!out.contains("plantedsecret42"), "{text} leaked: {out}");
        assert!(out.contains("***"), "{text} was not masked: {out}");
    }
}

fn report_at(timestamp_unix: i64) -> CrashReport {
    CrashReport {
        app_version: "0.0.0".to_owned(),
        os: "linux".to_owned(),
        arch: "x86_64".to_owned(),
        timestamp_unix,
        panic_message: "boom".to_owned(),
        location: None,
        backtrace: "bt".to_owned(),
        thread: None,
        subsystem: None,
    }
}

#[test]
fn same_second_reports_do_not_overwrite_each_other() {
    let dir = temp_dir("same-second");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let first = report_at(1_700_000_000).write_to(&dir, None).unwrap();
    let second = report_at(1_700_000_000).write_to(&dir, None).unwrap();
    assert_ne!(first, second);
    assert!(first.exists() && second.exists(), "both reports survive");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn reports_are_pruned_to_the_newest_few() {
    let dir = temp_dir("prune");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for i in 0..MAX_KEPT_REPORTS as i64 + 3 {
        report_at(1_700_000_000 + i).write_to(&dir, None).unwrap();
    }
    let names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with("crash-"))
        .collect();
    assert_eq!(names.len(), MAX_KEPT_REPORTS, "{names:?}");
    let newest = format!("crash-{}-", 1_700_000_000 + MAX_KEPT_REPORTS as i64 + 2);
    assert!(names.iter().any(|n| n.starts_with(&newest)), "newest kept: {names:?}");
    assert!(!names.iter().any(|n| n.starts_with("crash-1700000000-")), "oldest pruned: {names:?}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn subsystem_attribution_prefers_thread_then_location() {
    assert_eq!(subsystem_for(Some("whatNext-backend"), None), "backend");
    assert_eq!(subsystem_for(Some("main"), Some("crates/backend/src/lib.rs:1:1")), "ui");
    assert_eq!(subsystem_for(None, Some("crates/store/src/lib.rs:9:3")), "store");
    assert_eq!(subsystem_for(None, Some("crates\\app\\src\\main.rs:9:3")), "ui");
    assert_eq!(subsystem_for(Some("tokio-runtime-worker"), None), "unknown");
    assert_eq!(subsystem_for(None, None), "unknown");
}

#[test]
fn capture_on_thread_records_thread_and_subsystem() {
    let report = CrashReport::capture_on_thread(
        "9.9.9-pin",
        "boom".to_owned(),
        Some("crates/backend/src/lib.rs:1:1".to_owned()),
        "bt".to_owned(),
        Some("whatNext-backend".to_owned()),
    );
    assert_eq!(report.thread.as_deref(), Some("whatNext-backend"));
    assert_eq!(report.subsystem.as_deref(), Some("backend"));
    assert!(report.full_text().contains("Subsystem: backend"), "{}", report.full_text());
    assert!(report.full_text().contains("Thread: whatNext-backend"));
}

#[test]
fn a_report_written_before_thread_context_still_parses() {
    let dir = temp_dir("legacy-report");
    let path = dir.join("crash-1.json");
    let raw = serde_json::json!({
        "app_version": "0.0.0",
        "os": "linux",
        "arch": "x86_64",
        "timestamp_unix": 1,
        "panic_message": "boom",
        "location": null,
        "backtrace": "bt",
    });
    std::fs::write(&path, raw.to_string()).unwrap();
    let loaded = CrashReport::read_from(&path).unwrap();
    assert_eq!(loaded.thread, None);
    assert_eq!(loaded.subsystem, None);
    assert!(loaded.full_text().contains("Subsystem: unknown"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn guard_subsystem_passes_values_and_contains_panics() {
    assert_eq!(guard_subsystem("media", || 41 + 1), Ok(42));
    let err = guard_subsystem("media", || panic!("decoder blew up")).unwrap_err();
    assert!(err.contains("media"), "{err}");
    assert!(err.contains("decoder blew up"), "{err}");
    let err = guard_subsystem("ui", || std::panic::panic_any(7_u32)).unwrap_err();
    assert!(err.contains("unknown panic"), "{err}");
}

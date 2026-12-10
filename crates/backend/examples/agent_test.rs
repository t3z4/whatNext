//! Headless agent test runner: drive the backend contract with no
//! window, no clicking, and no network.
//!
//! The default (and, in this runner, only) backend is the
//! deterministic [`FakeBackend`], so every run is offline and
//! reproducible. Live pairing lives in the `pair_harness` example
//! and is never started from here.
//!
//! ```text
//! cargo run -p backend --example agent_test -- list
//! cargo run -p backend --example agent_test -- scenario smoke --out /tmp/whatnext-agent
//! cargo run -p backend --example agent_test -- repl
//! ```
//!
//! `scenario` runs one named scenario with built-in assertions,
//! prints one JSON report to stdout, writes `report.json`,
//! `state.json`, and `events.jsonl` into `--out` when given, and
//! exits 0 on pass, 1 on a failed assertion, 2 on bad usage, and
//! 3 on a timeout or backend error.
//!
//! `repl` reads one JSON command per line on stdin and answers one
//! JSON object per line on stdout:
//!
//! ```json
//! {"cmd":"state"}
//! {"cmd":"send_text","chat":"dm","text":"hello"}
//! {"cmd":"archive","chat":"dm","archived":true}
//! {"cmd":"search","query":"hello"}
//! {"cmd":"wait_event","kind":"MessageSent","timeout_ms":5000}
//! {"cmd":"quit"}
//! ```
//!
//! Chat selectors are `dm` and `group` (the fake fixtures) or a
//! raw fixture JID. Reports and artifacts carry counts and event
//! kinds only: never message bodies, titles, or JIDs, so they are
//! safe to attach to a bug report or paste into an agent log. The
//! one exception is the `repl` state answer, which names the fake
//! fixture chats so an agent can address them; those are scripted
//! test data, not a real account.
//!
//! This is an example, not part of the shipped binary: release
//! builds of the app do not contain it, and it opens no listener.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use backend::{
    spawn_backend, Backend, BackendChannels, BackendCommand, BackendConfig, BackendEvent,
    ChatAction, FakeBackend, FAKE_DM_JID, FAKE_GROUP_JID,
};

const SCENARIOS: [&str; 3] = ["smoke", "send-archive", "search"];

#[derive(Debug, PartialEq, Eq)]
enum Mode {
    List,
    Scenario { name: String, out: Option<PathBuf>, timeout: Duration },
    Repl { out: Option<PathBuf> },
}

fn parse_args(args: &[String]) -> Result<Mode, String> {
    let mut iter = args.iter();
    match iter.next().map(String::as_str) {
        Some("list") => Ok(Mode::List),
        Some("scenario") => {
            let name = iter.next().cloned().ok_or("scenario needs a name")?;
            if !SCENARIOS.contains(&name.as_str()) {
                return Err(format!("unknown scenario {name}; known: {}", SCENARIOS.join(", ")));
            }
            let (out, timeout) = parse_out_timeout(&mut iter)?;
            Ok(Mode::Scenario { name, out, timeout })
        }
        Some("repl") => {
            let (out, _) = parse_out_timeout(&mut iter)?;
            Ok(Mode::Repl { out })
        }
        _ => Err("usage: agent_test list | scenario <name> [--out DIR] [--timeout-secs N] | repl [--out DIR]".to_owned()),
    }
}

fn parse_out_timeout<'a>(
    iter: &mut impl Iterator<Item = &'a String>,
) -> Result<(Option<PathBuf>, Duration), String> {
    let mut out = None;
    let mut timeout = Duration::from_secs(15);
    while let Some(flag) = iter.next() {
        match flag.as_str() {
            "--out" => {
                out = Some(PathBuf::from(iter.next().ok_or("--out needs a directory")?));
            }
            "--timeout-secs" => {
                let raw = iter.next().ok_or("--timeout-secs needs a number")?;
                let secs: u64 = raw.parse().map_err(|_| format!("bad --timeout-secs {raw}"))?;
                if secs == 0 || secs > 300 {
                    return Err("--timeout-secs must be between 1 and 300".to_owned());
                }
                timeout = Duration::from_secs(secs);
            }
            other => return Err(format!("unknown flag {other}")),
        }
    }
    Ok((out, timeout))
}

/// Resolve a chat selector to a fixture JID. Only the fake
/// fixtures are addressable; anything else is refused so this
/// runner can never be pointed at a real chat by accident.
fn resolve_chat(selector: &str) -> Result<&'static str, String> {
    match selector {
        "dm" | FAKE_DM_JID => Ok(FAKE_DM_JID),
        "group" | FAKE_GROUP_JID => Ok(FAKE_GROUP_JID),
        other => Err(format!("unknown chat selector {other}; use dm or group")),
    }
}

#[derive(Default)]
struct Tracked {
    connected: bool,
    chats: BTreeMap<String, (bool, u32)>, // jid -> (archived, unread)
    messages: Vec<(String, String, bool)>, // (chat_jid, body, from_me)
    event_kinds: Vec<String>,
    sent_ids: Vec<String>,
}

impl Tracked {
    fn apply(&mut self, event: &BackendEvent) {
        self.event_kinds.push(event_kind(event).to_owned());
        match event {
            BackendEvent::Connected { .. } => self.connected = true,
            BackendEvent::ChatUpsert(chat) => {
                self.chats.insert(chat.jid.clone(), (chat.archived, chat.unread));
            }
            BackendEvent::MessageUpsert(message) => {
                self.messages.push((
                    message.chat_jid.clone(),
                    message.body.clone(),
                    message.from_me,
                ));
            }
            BackendEvent::MessageSent { message_id, .. } => {
                self.sent_ids.push(message_id.clone());
            }
            BackendEvent::ArchiveChanged { chat_jid, archived } => {
                if let Some(entry) = self.chats.get_mut(chat_jid) {
                    entry.0 = *archived;
                }
            }
            _ => {}
        }
    }

    /// Counts and flags only. No bodies, titles, or JIDs.
    fn state_json(&self) -> serde_json::Value {
        serde_json::json!({
            "schema": 1,
            "backend": "fake",
            "connected": self.connected,
            "chats": self.chats.len(),
            "archived_chats": self.chats.values().filter(|(a, _)| *a).count(),
            "unread_total": self.chats.values().map(|(_, u)| u).sum::<u32>(),
            "messages_seen": self.messages.len(),
            "messages_sent": self.sent_ids.len(),
            "events_seen": self.event_kinds.len(),
        })
    }
}

fn event_kind(event: &BackendEvent) -> &'static str {
    match event {
        BackendEvent::Connected { .. } => "Connected",
        BackendEvent::LoggedOut => "LoggedOut",
        BackendEvent::ChatUpsert(_) => "ChatUpsert",
        BackendEvent::MessageUpsert(_) => "MessageUpsert",
        BackendEvent::MessageSent { .. } => "MessageSent",
        BackendEvent::ArchiveChanged { .. } => "ArchiveChanged",
        BackendEvent::SyncCompleted => "SyncCompleted",
        BackendEvent::Error { .. } => "Error",
        BackendEvent::Crashed { .. } => "Crashed",
        _ => "Other",
    }
}

struct Runner {
    channels: BackendChannels,
    tracked: Tracked,
    timeout: Duration,
}

impl Runner {
    fn start(timeout: Duration) -> Self {
        let config = BackendConfig {
            data_dir: std::env::temp_dir()
                .join(format!("whatNext-agent-test-{}", std::process::id())),
            account_id: "agent-test".to_owned(),
            db_key: [0; 32],
        };
        let channels = spawn_backend(
            || Box::new(FakeBackend::auto()) as Box<dyn Backend>,
            config,
            Arc::new(|| {}),
        );
        let _ = channels.commands.send(BackendCommand::ConnectQr);
        Self { channels, tracked: Tracked::default(), timeout }
    }

    /// Pump events until `done` holds or the deadline passes.
    fn wait_until(&mut self, what: &str, done: impl Fn(&Tracked) -> bool) -> Result<(), String> {
        let deadline = Instant::now() + self.timeout;
        loop {
            if done(&self.tracked) {
                return Ok(());
            }
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return Err(format!("timed out waiting for {what}"));
            };
            match self.channels.events.recv_timeout(left.min(Duration::from_millis(200))) {
                Ok(event) => {
                    if let BackendEvent::Error { .. } | BackendEvent::Crashed { .. } = event {
                        self.tracked.apply(&event);
                        return Err(format!(
                            "backend reported {} while waiting for {what}",
                            event_kind(&event)
                        ));
                    }
                    self.tracked.apply(&event);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("backend event channel closed".to_owned());
                }
            }
        }
    }

    /// Drain whatever is already queued without blocking long.
    fn drain(&mut self) {
        while let Ok(event) = self.channels.events.recv_timeout(Duration::from_millis(50)) {
            self.tracked.apply(&event);
        }
    }

    fn send_text(&mut self, chat: &str, text: &str) -> Result<(), String> {
        let jid = resolve_chat(chat)?;
        self.channels
            .commands
            .send(BackendCommand::SendText {
                chat_jid: jid.to_owned(),
                send_id: None,
                body: text.to_owned(),
                mentions: Vec::new(),
                quoted: None,
                ephemeral_secs: 0,
            })
            .map_err(|_| "backend command channel closed".to_owned())
    }

    fn set_archived(&mut self, chat: &str, archived: bool) -> Result<(), String> {
        let jid = resolve_chat(chat)?;
        self.channels
            .commands
            .send(BackendCommand::ChatAction {
                chat_jid: jid.to_owned(),
                action: if archived { ChatAction::Archive } else { ChatAction::Unarchive },
            })
            .map_err(|_| "backend command channel closed".to_owned())
    }

    fn search_count(&self, query: &str) -> usize {
        let needle = query.to_lowercase();
        self.tracked
            .messages
            .iter()
            .filter(|(_, body, _)| body.to_lowercase().contains(&needle))
            .count()
    }

    fn shutdown(self) {
        let _ = self.channels.commands.send(BackendCommand::Shutdown);
    }
}

#[derive(Default)]
struct Checks {
    passed: Vec<String>,
    failed: Vec<String>,
}

impl Checks {
    fn check(&mut self, name: &str, ok: bool) {
        if ok {
            self.passed.push(name.to_owned());
        } else {
            self.failed.push(name.to_owned());
        }
    }
}

fn run_scenario(name: &str, timeout: Duration) -> (serde_json::Value, i32, Tracked) {
    let mut runner = Runner::start(timeout);
    let mut checks = Checks::default();
    let mut error: Option<String> = None;
    let token = format!("agent-test-token-{}", std::process::id());

    let steps = (|| -> Result<(), String> {
        runner.wait_until("connected", |t| t.connected)?;
        checks.check("connected", true);
        runner.wait_until("seeded chats", |t| t.chats.len() >= 2)?;
        checks.check("seeded_chats_present", true);
        match name {
            "smoke" => {
                runner.drain();
                checks.check("messages_seeded", !runner.tracked.messages.is_empty());
            }
            "send-archive" => {
                runner.send_text("dm", &token)?;
                runner.wait_until("message sent", |t| !t.sent_ids.is_empty())?;
                checks.check("send_accepted", true);
                runner.wait_until("sent echo", |t| {
                    t.messages.iter().any(|(_, body, from_me)| *from_me && body == &token)
                })?;
                checks.check("send_echo_seen", true);
                runner.set_archived("dm", true)?;
                runner.wait_until("archived", |t| {
                    t.chats.get(FAKE_DM_JID).is_some_and(|(a, _)| *a)
                })?;
                checks.check("archive_applied", true);
                runner.set_archived("dm", false)?;
                runner.wait_until("unarchived", |t| {
                    t.chats.get(FAKE_DM_JID).is_some_and(|(a, _)| !*a)
                })?;
                checks.check("unarchive_applied", true);
            }
            "search" => {
                runner.drain();
                runner.send_text("dm", &token)?;
                runner.wait_until("sent echo", |t| {
                    t.messages.iter().any(|(_, body, _)| body == &token)
                })?;
                checks.check("search_finds_sent", runner.search_count(&token) >= 1);
                checks.check("search_misses_absent", runner.search_count("no-such-token-zzz") == 0);
            }
            _ => unreachable!("scenario names are validated by the parser"),
        }
        Ok(())
    })();
    if let Err(message) = steps {
        error = Some(message);
    }
    let state = runner.tracked.state_json();
    let tracked = std::mem::take(&mut runner.tracked);
    runner.shutdown();
    let ok = error.is_none() && checks.failed.is_empty();
    let report = serde_json::json!({
        "schema": 1,
        "scenario": name,
        "backend": "fake",
        "ok": ok,
        "checks_passed": checks.passed,
        "checks_failed": checks.failed,
        "error": error,
        "state": state,
    });
    (
        report,
        if ok {
            0
        } else if error.is_some() {
            3
        } else {
            1
        },
        tracked,
    )
}

fn write_artifacts(out: &std::path::Path, report: &serde_json::Value, tracked: &Tracked) {
    let _ = std::fs::create_dir_all(out);
    let _ = std::fs::write(
        out.join("report.json"),
        serde_json::to_string_pretty(report).unwrap_or_default(),
    );
    let _ = std::fs::write(
        out.join("state.json"),
        serde_json::to_string_pretty(&tracked.state_json()).unwrap_or_default(),
    );
    let mut events = String::new();
    for (index, kind) in tracked.event_kinds.iter().enumerate() {
        events.push_str(&serde_json::json!({"seq": index, "kind": kind}).to_string());
        events.push('\n');
    }
    let _ = std::fs::write(out.join("events.jsonl"), events);
}

fn repl(out: Option<PathBuf>) -> i32 {
    let mut runner = Runner::start(Duration::from_secs(15));
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    let mut exit = 0;
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let request: serde_json::Value = match serde_json::from_str(&line) {
            Ok(value) => value,
            Err(e) => {
                let _ = writeln!(
                    stdout,
                    "{}",
                    serde_json::json!({"ok": false, "error": format!("bad json: {e}")})
                );
                let _ = stdout.flush();
                continue;
            }
        };
        runner.drain();
        let (response, quit) = handle_repl(&mut runner, &request);
        if response["ok"] == serde_json::Value::Bool(false) {
            exit = 1;
        }
        let _ = writeln!(stdout, "{response}");
        let _ = stdout.flush();
        if quit {
            break;
        }
    }
    if let Some(dir) = out {
        let report = serde_json::json!({"schema": 1, "mode": "repl", "backend": "fake", "state": runner.tracked.state_json()});
        write_artifacts(&dir, &report, &runner.tracked);
    }
    runner.shutdown();
    exit
}

fn handle_repl(runner: &mut Runner, request: &serde_json::Value) -> (serde_json::Value, bool) {
    let cmd = request["cmd"].as_str().unwrap_or("");
    let result: Result<serde_json::Value, String> = (|| {
        Ok(match cmd {
            "state" => {
                let mut state = runner.tracked.state_json();
                // Fixture selectors only; these are scripted test
                // chats, never a real account.
                state["selectors"] =
                    serde_json::json!({"dm": FAKE_DM_JID, "group": FAKE_GROUP_JID});
                state
            }
            "wait_connected" => {
                runner.wait_until("connected", |t| t.connected)?;
                runner.tracked.state_json()
            }
            "send_text" => {
                let chat = request["chat"].as_str().ok_or("send_text needs chat")?;
                let text = request["text"].as_str().ok_or("send_text needs text")?;
                if text.is_empty() || text.len() > 4096 {
                    return Err("text must be 1 to 4096 bytes".to_owned());
                }
                let before = runner.tracked.sent_ids.len();
                runner.send_text(chat, text)?;
                runner.wait_until("message sent", |t| t.sent_ids.len() > before)?;
                serde_json::json!({"sent": true})
            }
            "archive" => {
                let chat = request["chat"].as_str().ok_or("archive needs chat")?;
                let archived =
                    request["archived"].as_bool().ok_or("archive needs archived bool")?;
                let jid = resolve_chat(chat)?;
                runner.set_archived(chat, archived)?;
                runner.wait_until("archive change", |t| {
                    t.chats.get(jid).is_some_and(|(a, _)| *a == archived)
                })?;
                serde_json::json!({"archived": archived})
            }
            "search" => {
                let query = request["query"].as_str().ok_or("search needs query")?;
                serde_json::json!({"matches": runner.search_count(query)})
            }
            "wait_event" => {
                let kind = request["kind"].as_str().ok_or("wait_event needs kind")?;
                let seen = runner.tracked.event_kinds.iter().filter(|k| *k == kind).count();
                runner.wait_until("event kind", |t| {
                    t.event_kinds.iter().filter(|k| *k == kind).count() > seen
                })?;
                serde_json::json!({"kind": kind, "seen": true})
            }
            "quit" => serde_json::json!({"bye": true}),
            other => return Err(format!("unknown cmd {other}")),
        })
    })();
    match result {
        Ok(value) => (serde_json::json!({"ok": true, "result": value}), cmd == "quit"),
        Err(message) => (serde_json::json!({"ok": false, "error": message}), false),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse_args(&args) {
        Ok(Mode::List) => {
            println!(
                "{}",
                serde_json::json!({"schema": 1, "backend": "fake", "scenarios": SCENARIOS})
            );
        }
        Ok(Mode::Scenario { name, out, timeout }) => {
            let (report, code, tracked) = run_scenario(&name, timeout);
            if let Some(dir) = out {
                write_artifacts(&dir, &report, &tracked);
            }
            println!("{report}");
            std::process::exit(code);
        }
        Ok(Mode::Repl { out }) => std::process::exit(repl(out)),
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(raw: &[&str]) -> Vec<String> {
        raw.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn parser_accepts_the_documented_forms() {
        assert_eq!(parse_args(&args(&["list"])), Ok(Mode::List));
        assert!(matches!(
            parse_args(&args(&["scenario", "smoke", "--out", "/tmp/x"])),
            Ok(Mode::Scenario { .. })
        ));
        assert!(matches!(parse_args(&args(&["repl"])), Ok(Mode::Repl { .. })));
    }

    #[test]
    fn parser_refuses_unknown_scenarios_flags_and_timeouts() {
        assert!(parse_args(&args(&["scenario", "nope"])).is_err());
        assert!(parse_args(&args(&["scenario", "smoke", "--live"])).is_err());
        assert!(parse_args(&args(&["scenario", "smoke", "--timeout-secs", "0"])).is_err());
        assert!(parse_args(&args(&[])).is_err());
    }

    #[test]
    fn only_fixture_chats_are_addressable() {
        assert_eq!(resolve_chat("dm"), Ok(FAKE_DM_JID));
        assert!(resolve_chat("628123456789@s.whatsapp.net").is_err());
    }

    #[test]
    fn state_json_carries_counts_not_content() {
        let mut tracked = Tracked::default();
        tracked.chats.insert(FAKE_DM_JID.to_owned(), (false, 2));
        tracked.messages.push((FAKE_DM_JID.to_owned(), "secret body".to_owned(), false));
        let text = tracked.state_json().to_string();
        assert!(!text.contains("secret body"), "{text}");
        assert!(!text.contains(FAKE_DM_JID), "{text}");
    }
}

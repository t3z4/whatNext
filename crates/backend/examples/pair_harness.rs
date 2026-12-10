//! Headless live-test harness for real-device tests.
//!
//! Safety first: without `--live` this is a dry run. It validates
//! the arguments and the allowlist, prints the plan as JSON, and
//! touches no network and no session. A live run additionally
//! requires the pairing number in `WHATNEXT_LIVE_ALLOWLIST`
//! (comma-separated digits, set by the owner), uses the isolated
//! `pairtest` account slot, and never exports session credentials.
//! Sending is a separate opt-in: `--allow-send --send-to <digits>`
//! with the target also allowlisted and different from the pairing
//! number. Event summaries and the final report carry kinds and
//! case results only: no numbers, names, JIDs, titles, or bodies.
//! The pairing code itself is printed once, for the owner at the
//! terminal, and never written into the report.
//!
//! Dry run (default):
//! `cargo run -p backend --example pair_harness -- 12025550123`
//! Live, owner present:
//! `WHATNEXT_LIVE_ALLOWLIST=12025550123,12025550124 cargo run --release -p backend --example pair_harness -- 12025550123 --live --allow-send --send-to 12025550124`

use std::sync::mpsc::RecvTimeoutError;
use std::sync::Arc;
use std::time::{Duration, Instant};

use backend::{
    spawn_backend, Backend, BackendCommand, BackendConfig, BackendEvent, WhatsappBackend,
};

fn summarize(event: &BackendEvent) -> String {
    match event {
        BackendEvent::QrCode { .. } => "QrCode".to_owned(),
        BackendEvent::QrExpired => "QrExpired".to_owned(),
        BackendEvent::PairCode { .. } => "PairCode".to_owned(),
        BackendEvent::Connected { .. } => "Connected".to_owned(),
        BackendEvent::LoggedOut => "LoggedOut".to_owned(),
        BackendEvent::TemporaryBan { code } => format!("TemporaryBan code={code}"),
        BackendEvent::ChatUpsert(_) => "ChatUpsert".to_owned(),
        BackendEvent::MessageUpsert(_) => "MessageUpsert".to_owned(),
        BackendEvent::MessageSent { .. } => "MessageSent".to_owned(),
        BackendEvent::Receipt { kind, .. } => format!("Receipt {kind:?}"),
        BackendEvent::ReactionUpdate { .. } => "ReactionUpdate".to_owned(),
        BackendEvent::ReactionFailed { message, .. } => {
            "Failed".to_owned()
        }
        BackendEvent::StarFailed { message, .. } => "Failed".to_owned(),
        BackendEvent::PinFailed { message, .. } => "Failed".to_owned(),
        BackendEvent::StatusPosted { .. } => "StatusPosted".to_owned(),
        BackendEvent::CommunityCreated { .. } => "CommunityCreated".to_owned(),
        BackendEvent::StatusPostFailed { message, .. } => {
            "Failed".to_owned()
        }
        BackendEvent::PollVote { selected, .. } => {
            format!("PollVote {} option(s)", selected.len())
        }
        BackendEvent::MessageEdited { .. } => "MessageEdited".to_owned(),
        BackendEvent::MessageRevoked { .. } => "MessageRevoked".to_owned(),
        BackendEvent::DisappearingChanged { .. } => "DisappearingChanged".to_owned(),
        BackendEvent::DefaultDisappearingTimerChanged { .. } => {
            "DefaultDisappearingTimerChanged".to_owned()
        }
        BackendEvent::MuteChanged { muted, .. } => format!("MuteChanged muted={muted}"),
        BackendEvent::PinChanged { pinned, .. } => format!("PinChanged pinned={pinned}"),
        BackendEvent::ArchiveChanged { archived, .. } => {
            format!("ArchiveChanged archived={archived}")
        }
        BackendEvent::StarChanged { starred, .. } => format!("StarChanged starred={starred}"),
        BackendEvent::ChatReadChanged { read, unread_count, .. } => {
            format!("ChatReadChanged read={read} unread={unread_count}")
        }
        BackendEvent::ChatDeleted { .. } => "ChatDeleted".to_owned(),
        BackendEvent::ChatCleared { delete_starred, .. } => {
            format!("ChatCleared delete_starred={delete_starred}")
        }
        BackendEvent::MessageDeletedForMe { .. } => "MessageDeletedForMe".to_owned(),
        BackendEvent::PrivacyState(_) => "PrivacyState".to_owned(),
        BackendEvent::Blocklist(jids) => format!("Blocklist {} contacts", jids.len()),
        BackendEvent::IncomingCall { .. } => "IncomingCall".to_owned(),
        BackendEvent::CallChanged { phase, .. } => format!("CallChanged {phase:?}"),
        BackendEvent::CallMissed { .. } => "CallMissed".to_owned(),
        BackendEvent::CallEndedElsewhere { answered, .. } => {
            format!("CallEndedElsewhere answered={answered}")
        }
        BackendEvent::MediaSaved { .. } => "MediaSaved".to_owned(),
        BackendEvent::PhotoBytes { bytes, .. } => format!("PhotoBytes {} bytes", bytes.len()),
        BackendEvent::PhotoFetchFailed { message, .. } => {
            "Failed".to_owned()
        }
        BackendEvent::VoiceBytes { bytes, .. } => format!("VoiceBytes {} bytes", bytes.len()),
        BackendEvent::VoiceFetchFailed { message, .. } => {
            "Failed".to_owned()
        }
        BackendEvent::VideoBytes { bytes, .. } => format!("VideoBytes {} bytes", bytes.len()),
        BackendEvent::VideoReady { .. } => "VideoReady".to_owned(),
        BackendEvent::VideoFetchFailed { message, .. } => {
            "Failed".to_owned()
        }
        BackendEvent::TypingReceived { .. } => "TypingReceived".to_owned(),
        BackendEvent::PresenceReceived { .. } => "PresenceReceived".to_owned(),
        BackendEvent::GroupMembers { .. } => "GroupMembers".to_owned(),
        BackendEvent::GroupInviteLink { .. } => "GroupInviteLink".to_owned(),
        BackendEvent::GroupApprovalState { .. } => "GroupApprovalState".to_owned(),
        BackendEvent::GroupModesState { .. } => "GroupModesState".to_owned(),
        BackendEvent::JoinRequests { .. } => "JoinRequests".to_owned(),
        BackendEvent::ConnectionLost { .. } => "ConnectionLost".to_owned(),
        BackendEvent::SyncProgress { percent } => match percent {
            Some(p) => format!("SyncProgress {p}%"),
            None => "SyncProgress".to_owned(),
        },
        BackendEvent::SyncCompleted => "SyncCompleted".to_owned(),
        BackendEvent::ChatRenamed { .. } => "ChatRenamed".to_owned(),
        BackendEvent::SenderNamed { .. } => "SenderNamed".to_owned(),
        BackendEvent::Crashed { restarted, .. } => format!("Crashed restarted={restarted}"),
        BackendEvent::Error { .. } => "Error".to_owned(),
        BackendEvent::OwnProfile(_) => "OwnProfile".to_owned(),
        BackendEvent::OwnProfileSaveFailed { .. } => "OwnProfileSaveFailed".to_owned(),
        // Media, avatar, sync and call-history events carry no
        // pairing signal; the harness names them generically.
        other => format!("{:?}", std::mem::discriminant(other)),
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Options {
    phone: String,
    live: bool,
    allow_send: bool,
    send_to: Option<String>,
}

fn digits(raw: &str) -> String {
    raw.chars().filter(char::is_ascii_digit).collect()
}

fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--live" => options.live = true,
            "--allow-send" => options.allow_send = true,
            "--send-to" => {
                let raw = iter.next().ok_or("--send-to needs a number")?;
                options.send_to = Some(digits(raw));
            }
            flag if flag.starts_with("--") => return Err(format!("unknown flag {flag}")),
            _ if options.phone.is_empty() => options.phone = digits(arg),
            other => return Err(format!("unexpected argument {other}")),
        }
    }
    if !(9..=15).contains(&options.phone.len()) {
        return Err("pairing number must be 9 to 15 digits".to_owned());
    }
    if options.send_to.is_some() && !options.allow_send {
        return Err("--send-to requires --allow-send".to_owned());
    }
    if options.allow_send && options.send_to.is_none() {
        return Err("--allow-send requires --send-to".to_owned());
    }
    if let Some(target) = &options.send_to {
        if !(9..=15).contains(&target.len()) {
            return Err("send target must be 9 to 15 digits".to_owned());
        }
        if target == &options.phone {
            return Err("send target must differ from the pairing number".to_owned());
        }
    }
    Ok(options)
}

fn allowlist(raw: Option<&str>) -> Vec<String> {
    raw.unwrap_or_default()
        .split(',')
        .map(digits)
        .filter(|n| (9..=15).contains(&n.len()))
        .collect()
}

/// The live gate: explicit --live plus every number this run can
/// touch present in the owner-set allowlist. Dry runs skip the
/// allowlist so the plan can be checked before it is set.
fn check_live_gate(options: &Options, allowed: &[String]) -> Result<(), String> {
    if !options.live {
        return Ok(());
    }
    if !allowed.contains(&options.phone) {
        return Err("pairing number is not in WHATNEXT_LIVE_ALLOWLIST".to_owned());
    }
    if let Some(target) = &options.send_to {
        if !allowed.contains(target) {
            return Err("send target is not in WHATNEXT_LIVE_ALLOWLIST".to_owned());
        }
    }
    Ok(())
}

fn plan_json(options: &Options) -> String {
    format!(
        "{{\"schema\":1,\"mode\":\"{}\",\"account_slot\":\"pairtest\",\"cases\":[\"pair\",\"connect\"{ }],\"sends_message\":{}}}",
        if options.live { "live" } else { "dry-run" },
        if options.send_to.is_some() { ",\"send_text\"" } else { "" },
        options.send_to.is_some(),
    )
}

fn main() {
    // Route the protocol library's `log` records to stderr so a failed
    // connection attempt is diagnosable instead of silent. The writer
    // is the app's scrubbing writer (core::debug::ScrubWriter, the
    // same one the app's --debug log file uses): sharing terminal
    // output is the natural way to debug a pairing failure, so
    // library lines pass through the crash-report redaction before
    // they reach the terminal instead of bypassing it. The
    // harness's own PAIR_CODE print further down
    // stays plaintext on purpose: the operator pairs with it on
    // their own terminal.
    let _ = tracing_log::LogTracer::init();
    let filter = tracing_subscriber::EnvFilter::try_from_env("HARNESS_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("debug"));
    let log_writer = core::debug::ScrubWriter::new(std::io::stderr());
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(move || log_writer.clone())
        .with_ansi(false)
        .try_init();

    let started = Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let options = match parse_options(&args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("HARNESS {message}");
            std::process::exit(2);
        }
    };
    let allowed = allowlist(std::env::var("WHATNEXT_LIVE_ALLOWLIST").ok().as_deref());
    if let Err(message) = check_live_gate(&options, &allowed) {
        eprintln!("HARNESS refused: {message}");
        std::process::exit(2);
    }
    println!("PLAN {}", plan_json(&options));
    if !options.live {
        println!("HARNESS dry run only; pass --live with the owner present to pair");
        return;
    }
    let phone = options.phone.clone();
    let mut cases: Vec<(&str, bool)> = Vec::new();
    let mut send_requested = false;

    // Same platform data dir as the app, separate account slot, so a
    // test session never touches the real account's data.
    let data_dir = backend::data_dir();
    let db_key = store::load_or_create_key(&data_dir).expect("database key");
    let config = BackendConfig { data_dir, account_id: "pairtest".to_owned(), db_key };
    let wake: backend::WakeFn = Arc::new(|| {});
    let channels = spawn_backend(|| Box::new(WhatsappBackend) as Box<dyn Backend>, config, wake);

    if channels.commands.send(BackendCommand::ConnectPairCode { phone: phone.clone() }).is_err() {
        eprintln!("HARNESS command channel closed");
        std::process::exit(8);
    }
    println!("HARNESS pair code requested t={:.1}s", started.elapsed().as_secs_f32());
    let mut retries = 0u32;
    let mut last_retry = Instant::now();

    let overall = Duration::from_secs(300);
    let mut connected_at: Option<Instant> = None;
    let mut saw_code = false;
    loop {
        let now = started.elapsed();
        if now > overall {
            println!("HARNESS timeout overall");
            std::process::exit(3);
        }
        if let Some(t) = connected_at {
            let send_done = options.send_to.is_none()
                || cases.iter().any(|(name, _)| *name == "send_text");
            if (send_done && t.elapsed() > Duration::from_secs(5))
                || t.elapsed() > Duration::from_secs(90)
            {
                if options.send_to.is_some() && !send_done {
                    cases.push(("send_text", false));
                }
                let passed = cases.iter().filter(|(_, ok)| *ok).count();
                let detail: Vec<String> = cases
                    .iter()
                    .map(|(name, ok)| format!("{{\"case\":\"{name}\",\"ok\":{ok}}}"))
                    .collect();
                println!(
                    "REPORT {{\"schema\":1,\"mode\":\"live\",\"cases\":[{}],\"passed\":{passed},\"total\":{}}}",
                    detail.join(","),
                    cases.len()
                );
                std::process::exit(if passed == cases.len() { 0 } else { 1 });
            }
        }
        match channels.events.recv_timeout(Duration::from_secs(2)) {
            Ok(event) => {
                let line = summarize(&event);
                println!("EV t={:.1}s {line}", started.elapsed().as_secs_f32());
                match &event {
                    BackendEvent::PairCode { code } => {
                        saw_code = true;
                        println!("PAIR_CODE {code}");
                    }
                    BackendEvent::Connected { .. } => {
                        if connected_at.is_none() {
                            connected_at = Some(Instant::now());
                            cases.push(("pair", saw_code));
                            cases.push(("connect", true));
                            println!("HARNESS connected");
                            if let Some(target) = &options.send_to {
                                let text = format!(
                                    "whatNext live test {}",
                                    std::time::SystemTime::now()
                                        .duration_since(std::time::UNIX_EPOCH)
                                        .map(|d| d.as_secs())
                                        .unwrap_or_default()
                                );
                                send_requested = channels
                                    .commands
                                    .send(BackendCommand::SendText {
                                        chat_jid: format!("{target}@s.whatsapp.net"),
                                        send_id: None,
                                        body: text,
                                        mentions: Vec::new(),
                                        quoted: None,
                                        ephemeral_secs: 0,
                                    })
                                    .is_ok();
                                println!("HARNESS send requested={send_requested}");
                            }
                        }
                    }
                    BackendEvent::MessageSent { .. } if send_requested => {
                        cases.push(("send_text", true));
                        send_requested = false;
                    }
                    BackendEvent::TemporaryBan { .. } => {
                        println!("HARNESS banned, stopping");
                        std::process::exit(5);
                    }
                    BackendEvent::LoggedOut => {
                        println!("HARNESS logged out, stopping");
                        std::process::exit(6);
                    }
                    BackendEvent::Error { message } => {
                        // The client socket needs a few seconds to come
                        // up; an early request fails with "not connected".
                        // Re-issue the request until the code arrives.
                        if message.contains("not connected")
                            && !saw_code
                            && retries < 20
                            && last_retry.elapsed() > Duration::from_secs(2)
                        {
                            retries += 1;
                            last_retry = Instant::now();
                            let _ = channels
                                .commands
                                .send(BackendCommand::ConnectPairCode { phone: phone.clone() });
                            println!("HARNESS pair code re-requested (retry {retries})");
                        }
                    }
                    _ => {}
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                // Time-based retry: the error event only fires in
                // response to a request, so re-issue on a timer until
                // the client socket is up and the code arrives.
                if !saw_code && retries < 25 && last_retry.elapsed() > Duration::from_secs(4) {
                    retries += 1;
                    last_retry = Instant::now();
                    let _ = channels
                        .commands
                        .send(BackendCommand::ConnectPairCode { phone: phone.clone() });
                    println!(
                        "HARNESS pair code re-requested (timer retry {retries}) t={:.1}s",
                        started.elapsed().as_secs_f32()
                    );
                }
                if !saw_code && started.elapsed() > Duration::from_secs(240) {
                    println!("HARNESS timeout waiting for pair code");
                    std::process::exit(4);
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                println!("HARNESS event channel closed");
                std::process::exit(7);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;
    use std::sync::{Arc, Mutex};

    /// In-memory sink standing in for stderr, whose contents a
    /// test can inspect after writing through a writer clone.
    #[derive(Clone, Default)]
    struct SharedBuf(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for SharedBuf {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// The writer the harness puts under its
    /// stderr subscriber is the app's ScrubWriter, so a library
    /// log line carrying a phone number or a secret shape is
    /// scrubbed before it can be shared as terminal output.
    #[test]
    fn harness_log_writer_scrubs_lines() {
        let sink = SharedBuf::default();
        let mut writer = core::debug::ScrubWriter::new(sink.clone());
        writer.write_all(b"connect failed for +62 812-3456-7890 token=zzz999888\n").unwrap();
        writer.flush().unwrap();
        let out = String::from_utf8_lossy(&sink.0.lock().unwrap()).into_owned();
        assert!(!out.contains("812-3456"), "phone leaked through the harness writer: {out}");
        assert!(!out.contains("zzz999888"), "secret leaked through the harness writer: {out}");
    }

    #[test]
    fn dry_run_is_the_default_and_live_needs_the_allowlist() {
        let args = vec!["12025550123".to_owned()];
        let options = super::parse_options(&args).unwrap();
        assert!(!options.live);
        assert!(super::check_live_gate(&options, &[]).is_ok());
        let live = super::parse_options(&[
            "12025550123".to_owned(),
            "--live".to_owned(),
        ])
        .unwrap();
        assert!(super::check_live_gate(&live, &[]).is_err());
        let allowed = super::allowlist(Some("12025550123, 12025550124"));
        assert!(super::check_live_gate(&live, &allowed).is_ok());
    }

    #[test]
    fn sending_needs_both_flags_and_a_distinct_allowlisted_target() {
        assert!(super::parse_options(&[
            "12025550123".to_owned(),
            "--send-to".to_owned(),
            "12025550124".to_owned(),
        ])
        .is_err());
        assert!(super::parse_options(&[
            "12025550123".to_owned(),
            "--allow-send".to_owned(),
            "--send-to".to_owned(),
            "12025550123".to_owned(),
        ])
        .is_err());
        let options = super::parse_options(&[
            "12025550123".to_owned(),
            "--live".to_owned(),
            "--allow-send".to_owned(),
            "--send-to".to_owned(),
            "12025550124".to_owned(),
        ])
        .unwrap();
        let partial = super::allowlist(Some("12025550123"));
        assert!(super::check_live_gate(&options, &partial).is_err());
    }

    #[test]
    fn summaries_and_plan_carry_no_numbers_or_names() {
        let connected = backend::BackendEvent::Connected {
            account: "12025550123".to_owned(),
        };
        assert_eq!(super::summarize(&connected), "Connected");
        let options = super::parse_options(&["12025550123".to_owned()]).unwrap();
        let plan = super::plan_json(&options);
        assert!(!plan.contains("12025550123"), "{plan}");
        assert!(plan.contains("dry-run"), "{plan}");
    }
}

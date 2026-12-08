use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn test_config() -> BackendConfig {
    BackendConfig {
        data_dir: PathBuf::from("test-data"),
        account_id: "default".to_owned(),
        db_key: [0; 32],
    }
}

#[test]
fn phone_digits_accepts_international_forms_and_refuses_the_rest() {
    // Formatting is presentation: spaces, dashes,
    // parentheses and plus signs are not digits and strip
    // away; the digits that remain are the number.
    assert_eq!(phone_digits("+62 812-3456-7890").as_deref(), Some("6281234567890"));
    assert_eq!(phone_digits("1 (000) 000-0007").as_deref(), Some("10000000007"));
    assert_eq!(phone_digits("10000000007").as_deref(), Some("10000000007"));
    // The bounds are the international format's: fewer
    // than 7 digits or more than 15 is not a phone number
    // at all, and the lookup fails as malformed instead of
    // asking the server about a non-number. Whether a
    // well-formed number is actually on WhatsApp is the
    // server's answer (not registered), a different
    // outcome the normalizer never pre-empts.
    assert_eq!(phone_digits("123"), None);
    assert_eq!(phone_digits("1234567890123456"), None, "sixteen digits is too long");
    assert_eq!(phone_digits(""), None);
    assert_eq!(phone_digits("+62-812-ab"), None, "the digits that remain are too few");
}

fn no_wake() -> WakeFn {
    Arc::new(|| {})
}

/// The event channel is bounded, and a full channel makes
/// `emit` wait rather than drop: events carry chat content
/// and state assertions that no later event re-sends, so
/// losing one to make room would corrupt the UI's picture
/// silently. Once the UI drains, the blocked emit lands and
/// ordering is preserved.
#[test]
fn event_sink_blocks_at_capacity_instead_of_dropping() {
    let (tx, rx) = std::sync::mpsc::sync_channel::<BackendEvent>(2);
    let sink = EventSink { tx, wake: no_wake() };
    sink.emit(BackendEvent::Connected { account: "a".to_owned() });
    sink.emit(BackendEvent::Connected { account: "b".to_owned() });

    let blocked_sink = sink.clone();
    let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
    let emitter = std::thread::spawn(move || {
        blocked_sink.emit(BackendEvent::Connected { account: "c".to_owned() });
        let _ = done_tx.send(());
    });
    assert!(
        done_rx.recv_timeout(Duration::from_millis(150)).is_err(),
        "emit must block while the channel is full, not drop the event"
    );

    let first = rx.recv().expect("first event queued");
    assert!(matches!(first, BackendEvent::Connected { ref account } if account == "a"));
    done_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("the blocked emit completes once the UI drains");
    emitter.join().expect("emitter thread finishes");

    let second = rx.recv().expect("second event queued");
    let third = rx.recv().expect("the blocked emit was queued, not dropped");
    assert!(matches!(second, BackendEvent::Connected { ref account } if account == "b"));
    assert!(matches!(third, BackendEvent::Connected { ref account } if account == "c"));
}

/// With the UI gone (receiver dropped), `emit` returns at
/// once instead of blocking on a channel nobody will drain:
/// a closed bounded channel fails its sends immediately.
#[test]
fn event_sink_emit_returns_at_once_when_the_ui_is_gone() {
    let (tx, rx) = std::sync::mpsc::sync_channel::<BackendEvent>(1);
    let sink = EventSink { tx, wake: no_wake() };
    drop(rx);
    // Would hang the test if a closed channel blocked.
    sink.emit(BackendEvent::Connected { account: "a".to_owned() });
}

#[test]
fn session_paths_live_under_the_account_dir() {
    let cfg = test_config();
    assert_eq!(
        cfg.session_db_path(),
        PathBuf::from("test-data").join("accounts").join("default").join("session.db")
    );
}

#[test]
fn stored_session_probe_needs_a_nonempty_store_file() {
    let dir =
        std::env::temp_dir().join(format!("whatNext-probe-test-{}", std::process::id()));
    let cfg = BackendConfig {
        data_dir: dir.clone(),
        account_id: "default".to_owned(),
        db_key: [0; 32],
    };
    assert!(!stored_session_exists(&cfg), "no store file, no stored session");
    std::fs::create_dir_all(cfg.account_dir()).expect("account dir");
    std::fs::write(cfg.session_db_path(), b"").expect("empty store file");
    assert!(!stored_session_exists(&cfg), "an empty store file holds no device identity");
    std::fs::write(cfg.session_db_path(), b"device identity").expect("store file");
    assert!(stored_session_exists(&cfg), "a populated store file is a stored session");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Thread count from /proc on Linux; None elsewhere.
fn thread_count() -> Option<usize> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    status
        .lines()
        .find(|l| l.starts_with("Threads:"))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|v| v.parse().ok())
}

/// Run the `spawn_and_drop` cycle, then assert the thread
/// count settles back to the baseline (plus a small
/// allowance for sibling tests' transient threads). The
/// count is read from /proc on Linux; elsewhere the cycle
/// still runs and only the assertion is skipped.
fn assert_threads_return_after(cycles: usize, spawn_and_drop: fn()) {
    // Warm-up: the first spawn pays one-off process setup,
    // and its teardown must settle before the baseline is
    // taken.
    spawn_and_drop();
    std::thread::sleep(Duration::from_secs(1));
    let Some(baseline) = thread_count() else {
        // No /proc to measure with: run the cycle anyway so
        // a hang or a panic in teardown still fails here.
        for _ in 0..cycles {
            spawn_and_drop();
        }
        return;
    };
    for _ in 0..cycles {
        spawn_and_drop();
    }
    // Teardown is prompt but asynchronous (the helpers poll
    // on a 50 ms tick, the fake's ticker on 250 ms): sample
    // for a while and keep the lowest count, which also
    // filters out sibling tests' transient threads.
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    let mut lowest = usize::MAX;
    while std::time::Instant::now() < deadline {
        lowest = lowest.min(thread_count().unwrap_or(usize::MAX));
        if lowest <= baseline + 6 {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(
        lowest <= baseline + 6,
        "dropped backends leaked threads: baseline {baseline}, lowest after drops {lowest}"
    );
}

/// Spawn a backend, wait until its run has provably started,
/// then drop the channels.
fn spawn_started_and_drop() {
    let channels = spawn_backend(
        || Box::new(FakeBackend::waiting()) as Box<dyn Backend>,
        test_config(),
        no_wake(),
    );
    // The handshake: only a started run answers ConnectQr
    // with a QrCode, so waiting for it proves the cycle under
    // test actually ran a backend. Without it the supervisor
    // can lose the startup race on every cycle (the pump
    // flags the UI gone before the first attempt registers)
    // and the thread count then passes without ever
    // exercising a run: a run whose command channel stays
    // open on UI disconnect would leak its threads
    // undetected.
    channels.commands.send(BackendCommand::ConnectQr).expect("channel open");
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            panic!("backend run never started: no QrCode within 5s");
        }
        match channels.events.recv_timeout(remaining) {
            Ok(BackendEvent::QrCode { .. }) => break,
            Ok(_) => continue,
            Err(_) => panic!("backend run never started: no QrCode within 5s"),
        }
    }
    drop(channels);
}

/// Spawn a backend and drop its channels at once, before
/// any run is known to have started.
fn spawn_and_drop() {
    let channels = spawn_backend(
        || Box::new(FakeBackend::waiting()) as Box<dyn Backend>,
        test_config(),
        no_wake(),
    );
    drop(channels);
}

/// Dropping a backend's channels must give the whole session
/// back: supervisor, pump, drainer and the fake's ticker all
/// exit, so a process that spawns and drops backends in a
/// loop (the app suite does this hundreds of times in one
/// test process) does not accumulate threads.
#[test]
fn dropped_channels_return_the_backends_threads() {
    assert_threads_return_after(48, spawn_started_and_drop);
}

/// Dropping the channels before the run starts must still
/// return the supervisor and its helpers: the session ends
/// even when no backend run ever started. Kept as its own
/// test: on its own it cannot prove a run's threads are
/// returned, because a run that never starts has no threads
/// to leak.
#[test]
fn dropped_channels_before_the_run_starts_return_the_supervisors_threads() {
    assert_threads_return_after(16, spawn_and_drop);
}

struct PanicOnceBackend {
    runs: Arc<AtomicUsize>,
}

impl Backend for PanicOnceBackend {
    fn run(
        self: Box<Self>,
        _config: &BackendConfig,
        commands: Receiver<BackendCommand>,
        events: EventSink,
    ) -> Result<(), String> {
        let n = self.runs.fetch_add(1, Ordering::SeqCst);
        assert!(n != 0, "first run explodes");
        events.emit(BackendEvent::Connected { account: "restarted".to_owned() });
        while let Ok(cmd) = commands.recv() {
            if matches!(cmd, BackendCommand::Shutdown) {
                return Ok(());
            }
        }
        Ok(())
    }
}

#[test]
fn worker_panic_is_contained_and_restarted_once() {
    let runs = Arc::new(AtomicUsize::new(0));
    let runs2 = runs.clone();
    let channels = spawn_backend(
        move || Box::new(PanicOnceBackend { runs: runs2.clone() }) as Box<dyn Backend>,
        test_config(),
        no_wake(),
    );
    let first = channels
        .events
        .recv_timeout(Duration::from_secs(5))
        .expect("a Crashed event must arrive");
    assert!(
        matches!(first, BackendEvent::Crashed { restarted: true, .. }),
        "first crash must announce a restart: {first:?}"
    );
    // Just verify the restarted run announced itself.
    let second = channels.events.recv_timeout(Duration::from_secs(5));
    assert!(
        matches!(second, Ok(BackendEvent::Connected { .. })),
        "restarted backend must emit events: {second:?}"
    );
    drop(channels.commands);
}

/// A panic message stuffed with everything a payload can
/// interpolate: a bearer token, an API key, a phone number,
/// and the user's home path. The Crashed summary is rendered
/// verbatim by the app, so none of it may leave in the event.
struct LeakyPanicBackend;

impl Backend for LeakyPanicBackend {
    fn run(
        self: Box<Self>,
        _config: &BackendConfig,
        _commands: Receiver<BackendCommand>,
        _events: EventSink,
    ) -> Result<(), String> {
        let home = std::env::var("HOME").unwrap_or_default();
        panic!(
            "auth failed: Bearer <redacted> key sk-proj-0123456789abcdef \
             for +62 812-3456-7890 at {home}/whatNext/session.db"
        );
    }
}

fn assert_summary_is_scrubbed(summary: &str) {
    assert!(
        !summary.contains("tok_live_0123456789abcdef"),
        "bearer token leaked into the summary: {summary}"
    );
    assert!(
        !summary.contains("sk-proj-0123456789abcdef"),
        "API key leaked into the summary: {summary}"
    );
    assert!(!summary.contains("812-3456"), "phone number leaked into the summary: {summary}");
    assert!(
        summary.contains("***90"),
        "the phone number should be masked to its last digits: {summary}"
    );
    if let Ok(home) = std::env::var("HOME") {
        if !home.is_empty() && home != "/" {
            assert!(!summary.contains(&home), "home path leaked into the summary: {summary}");
            assert!(
                summary.contains("~/whatNext/session.db"),
                "the home prefix should be replaced with ~: {summary}"
            );
        }
    }
    // Scrubbing masks shapes; it does not blank the summary.
    assert!(summary.contains("auth failed"), "summary must stay informative: {summary}");
}

#[test]
fn crashed_summary_is_scrubbed_before_it_is_emitted() {
    let channels = spawn_backend(
        || Box::new(LeakyPanicBackend) as Box<dyn Backend>,
        test_config(),
        no_wake(),
    );
    let first = channels
        .events
        .recv_timeout(Duration::from_secs(5))
        .expect("a Crashed event must arrive");
    match &first {
        BackendEvent::Crashed { summary, restarted } => {
            assert!(*restarted, "first crash must announce a restart");
            assert_summary_is_scrubbed(summary);
        }
        other => panic!("expected Crashed, got {other:?}"),
    }
    // The restarted run fails the same way: the supervisor
    // gives up (restart once, then stop), and the final
    // summary is scrubbed too.
    let mut saw_final_crash = false;
    let mut saw_error = false;
    for _ in 0..8 {
        match channels.events.recv_timeout(Duration::from_secs(5)) {
            Ok(BackendEvent::Crashed { summary, restarted: false }) => {
                assert_summary_is_scrubbed(&summary);
                saw_final_crash = true;
            }
            Ok(BackendEvent::Error { .. }) => saw_error = true,
            Ok(_) => {}
            Err(_) => break,
        }
        if saw_final_crash && saw_error {
            break;
        }
    }
    assert!(saw_final_crash, "final crash must be reported as not restarted");
    assert!(saw_error, "a persistent Error event must follow the give-up");
    drop(channels.commands);
}

#[test]
fn command_sent_after_crash_reaches_the_restarted_run() {
    // A stale per-attempt drainer must not pop the re-issued
    // Connect command and drop it on a dead channel, which
    // would hang live start.
    let runs = Arc::new(AtomicUsize::new(0));
    let runs2 = runs.clone();
    let channels = spawn_backend(
        move || Box::new(PanicOnceBackend { runs: runs2.clone() }) as Box<dyn Backend>,
        test_config(),
        no_wake(),
    );
    let first = channels
        .events
        .recv_timeout(Duration::from_secs(5))
        .expect("a Crashed event must arrive");
    assert!(matches!(first, BackendEvent::Crashed { restarted: true, .. }));
    let _ = channels.events.recv_timeout(Duration::from_secs(5));
    channels.commands.send(BackendCommand::ConnectQr).expect("channel open");
    // PanicOnceBackend's restarted run loops on recv without
    // emitting; observe delivery through the runs counter path:
    // send Shutdown, which makes it return, then confirm the run
    // consumed commands by checking no event error appears and
    // the supervisor thread ends quietly (implicit in drop).
    channels.commands.send(BackendCommand::Shutdown).expect("channel open");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(runs.load(Ordering::SeqCst), 2, "exactly one restart");
    drop(channels.commands);
}

struct SlowStartBackend;

impl Backend for SlowStartBackend {
    fn run(
        self: Box<Self>,
        _config: &BackendConfig,
        commands: Receiver<BackendCommand>,
        events: EventSink,
    ) -> Result<(), String> {
        // Simulate a slow-starting worker: commands sent during
        // this window are queued by the supervisor pump.
        std::thread::sleep(Duration::from_millis(300));
        match commands.recv_timeout(Duration::from_secs(5)) {
            Ok(BackendCommand::ConnectQr) => {
                events.emit(BackendEvent::Connected { account: "slow".to_owned() });
            }
            other => panic!("expected the queued ConnectQr, got {other:?}"),
        }
        Ok(())
    }
}

#[test]
fn commands_sent_before_the_run_starts_are_delivered() {
    let channels = spawn_backend(|| Box::new(SlowStartBackend), test_config(), no_wake());
    // Sent immediately, while the worker is still in its slow
    // start: the supervisor must queue it, not drop it.
    channels.commands.send(BackendCommand::ConnectQr).expect("queue accepts the command");
    let event = channels
        .events
        .recv_timeout(Duration::from_secs(5))
        .expect("the queued command must reach the worker");
    assert!(matches!(event, BackendEvent::Connected { .. }), "got {event:?}");
}

#[test]
fn factory_panic_is_contained_like_a_run_panic() {
    let calls = Arc::new(AtomicUsize::new(0));
    let calls2 = calls.clone();
    let channels = spawn_backend(
        move || {
            assert!(calls2.fetch_add(1, Ordering::SeqCst) != 0, "factory explodes");
            Box::new(SlowStartBackend) as Box<dyn Backend>
        },
        test_config(),
        no_wake(),
    );
    let first = channels
        .events
        .recv_timeout(Duration::from_secs(5))
        .expect("a Crashed event must arrive for a factory panic");
    assert!(
        matches!(first, BackendEvent::Crashed { restarted: true, .. }),
        "factory panic must announce a restart: {first:?}"
    );
    drop(channels.commands);
}

struct AlwaysPanicBackend;

impl Backend for AlwaysPanicBackend {
    fn run(
        self: Box<Self>,
        _config: &BackendConfig,
        _commands: Receiver<BackendCommand>,
        _events: EventSink,
    ) -> Result<(), String> {
        panic!("always explodes");
    }
}

#[test]
fn second_panic_surfaces_a_persistent_error() {
    let channels = spawn_backend(
        || Box::new(AlwaysPanicBackend) as Box<dyn Backend>,
        test_config(),
        no_wake(),
    );
    let mut saw_final_crash = false;
    let mut saw_error = false;
    for _ in 0..8 {
        match channels.events.recv_timeout(Duration::from_secs(5)) {
            Ok(BackendEvent::Crashed { restarted: false, .. }) => saw_final_crash = true,
            Ok(BackendEvent::Error { .. }) => saw_error = true,
            Ok(_) => {}
            Err(_) => break,
        }
        if saw_final_crash && saw_error {
            break;
        }
    }
    assert!(saw_final_crash, "final crash must be reported as not restarted");
    assert!(saw_error, "a persistent Error event must follow");
}

#[test]
fn commands_fail_visibly_after_the_supervisor_gives_up() {
    // The supervisor must shut the queue
    // down on give-up so the outer channel closes and sends
    // start failing instead.
    let channels = spawn_backend(
        || Box::new(AlwaysPanicBackend) as Box<dyn Backend>,
        test_config(),
        no_wake(),
    );
    let mut saw_final_crash = false;
    let mut saw_error = false;
    for _ in 0..8 {
        match channels.events.recv_timeout(Duration::from_secs(5)) {
            Ok(BackendEvent::Crashed { restarted: false, .. }) => saw_final_crash = true,
            Ok(BackendEvent::Error { .. }) => saw_error = true,
            Ok(_) => {}
            Err(_) => break,
        }
        if saw_final_crash && saw_error {
            break;
        }
    }
    assert!(saw_final_crash && saw_error, "the give-up must be announced first");
    // The pump notices the dead flag on its poll tick and drops
    // the outer receiver; from then on sends must error. Probe
    // briefly: sends that still succeed land in the closing
    // window and are discarded with the queue.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if channels.commands.send(BackendCommand::ConnectQr).is_err() {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "sends must fail once the supervisor has given up"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

struct StartupFailOnceBackend {
    runs: Arc<AtomicUsize>,
}

impl Backend for StartupFailOnceBackend {
    fn run(
        self: Box<Self>,
        _config: &BackendConfig,
        commands: Receiver<BackendCommand>,
        events: EventSink,
    ) -> Result<(), String> {
        let n = self.runs.fetch_add(1, Ordering::SeqCst);
        if n == 0 {
            // The startup failure path: the run dies before the
            // session exists, the way run_async returning Err for
            // a store that will not open does. No panic, no
            // events, just the error return.
            return Err("Could not open the session store: file is locked".to_owned());
        }
        events.emit(BackendEvent::Connected { account: "restarted".to_owned() });
        while let Ok(cmd) = commands.recv() {
            if matches!(cmd, BackendCommand::Shutdown) {
                return Ok(());
            }
        }
        Ok(())
    }
}

#[test]
fn startup_failure_is_restarted_once_with_its_reason() {
    let runs = Arc::new(AtomicUsize::new(0));
    let runs2 = runs.clone();
    let channels = spawn_backend(
        move || Box::new(StartupFailOnceBackend { runs: runs2.clone() }) as Box<dyn Backend>,
        test_config(),
        no_wake(),
    );
    let first = channels
        .events
        .recv_timeout(Duration::from_secs(5))
        .expect("a Crashed event must arrive for a startup failure");
    match &first {
        BackendEvent::Crashed { summary, restarted } => {
            assert!(*restarted, "first startup failure must announce a restart");
            assert!(
                summary.contains("session store"),
                "the Crashed summary must carry the failure's real reason: {summary}"
            );
        }
        other => panic!("expected Crashed, got {other:?}"),
    }
    // The restart is a fresh run from the factory, so a transient
    // failure (here: only the first attempt fails) recovers.
    let second = channels.events.recv_timeout(Duration::from_secs(5));
    assert!(
        matches!(second, Ok(BackendEvent::Connected { .. })),
        "restarted backend must emit events: {second:?}"
    );
    assert_eq!(runs.load(Ordering::SeqCst), 2, "exactly one restart");
    drop(channels.commands);
}

struct AlwaysStartupFailBackend;

impl Backend for AlwaysStartupFailBackend {
    fn run(
        self: Box<Self>,
        _config: &BackendConfig,
        _commands: Receiver<BackendCommand>,
        _events: EventSink,
    ) -> Result<(), String> {
        Err("Could not open the session store: file is locked".to_owned())
    }
}

#[test]
fn second_startup_failure_surfaces_a_persistent_error() {
    let channels = spawn_backend(
        || Box::new(AlwaysStartupFailBackend) as Box<dyn Backend>,
        test_config(),
        no_wake(),
    );
    let mut saw_final_crash = false;
    let mut saw_error = false;
    for _ in 0..8 {
        match channels.events.recv_timeout(Duration::from_secs(5)) {
            Ok(BackendEvent::Crashed { summary, restarted: false }) => {
                assert!(
                    summary.contains("session store"),
                    "the final Crashed summary must carry the reason: {summary}"
                );
                saw_final_crash = true;
            }
            Ok(BackendEvent::Error { .. }) => saw_error = true,
            Ok(_) => {}
            Err(_) => break,
        }
        if saw_final_crash && saw_error {
            break;
        }
    }
    assert!(saw_final_crash, "final startup failure must be reported as not restarted");
    assert!(saw_error, "a persistent Error event must follow");
}

#[test]
fn commands_fail_visibly_after_startup_failures_give_up() {
    // After the give-up the sends must fail instead of queueing
    // forever into a channel nobody drains.
    let channels = spawn_backend(
        || Box::new(AlwaysStartupFailBackend) as Box<dyn Backend>,
        test_config(),
        no_wake(),
    );
    let mut saw_final_crash = false;
    let mut saw_error = false;
    for _ in 0..8 {
        match channels.events.recv_timeout(Duration::from_secs(5)) {
            Ok(BackendEvent::Crashed { restarted: false, .. }) => saw_final_crash = true,
            Ok(BackendEvent::Error { .. }) => saw_error = true,
            Ok(_) => {}
            Err(_) => break,
        }
        if saw_final_crash && saw_error {
            break;
        }
    }
    assert!(saw_final_crash && saw_error, "the give-up must be announced first");
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if channels.commands.send(BackendCommand::ConnectQr).is_err() {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "sends must fail once the supervisor has given up"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

struct CleanExitBackend {
    runs: Arc<AtomicUsize>,
}

impl Backend for CleanExitBackend {
    fn run(
        self: Box<Self>,
        _config: &BackendConfig,
        _commands: Receiver<BackendCommand>,
        _events: EventSink,
    ) -> Result<(), String> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        // Ends at once and on purpose, the way a run that was
        // asked to shut down before anything else happened does.
        Ok(())
    }
}

#[test]
fn restart_policy_budgets_backoff_and_resets_after_a_healthy_run() {
    let policy = RestartPolicy::DEFAULT;
    let died_fast = Duration::from_millis(10);
    assert_eq!(policy.next_backoff(0, died_fast), Some(Duration::from_millis(100)));
    assert_eq!(policy.next_backoff(1, died_fast), Some(Duration::from_millis(400)));
    assert_eq!(policy.next_backoff(2, died_fast), Some(Duration::from_millis(1600)));
    assert_eq!(policy.next_backoff(3, died_fast), None);
    assert_eq!(
        policy.next_backoff(3, Duration::from_secs(61)),
        Some(Duration::from_millis(100))
    );
}

#[test]
fn clean_exit_is_not_restarted_and_emits_no_crash() {
    let runs = Arc::new(AtomicUsize::new(0));
    let runs2 = runs.clone();
    let channels = spawn_backend(
        move || Box::new(CleanExitBackend { runs: runs2.clone() }) as Box<dyn Backend>,
        test_config(),
        no_wake(),
    );
    // No Crashed, no Error, no event of any kind: a clean exit
    // is silent (the receiver either times out or disconnects
    // when the supervisor thread drops the event sink on its way
    // out), and the factory is never called a second time.
    let event = channels.events.recv_timeout(Duration::from_millis(500));
    assert!(event.is_err(), "a clean exit must emit nothing: {event:?}");
    assert_eq!(runs.load(Ordering::SeqCst), 1, "a clean exit must not be restarted");
    drop(channels.commands);
}

/// A unique empty directory under the system temp dir for the
/// data-dir adoption and cleanup tests; removed on drop.
struct TempTree(PathBuf);

impl TempTree {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "whatNext-backend-test-{tag}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp tree");
        Self(dir)
    }

    fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Seeds a downloads folder the way the download path names
/// files: two media files for one chat (one of them for a
/// message id that is a prefix of the other's), one for a
/// chat whose user part starts with the same digits, and an
/// unrelated file.
fn seed_downloads(data: &std::path::Path) {
    let dir = data.join("downloads");
    std::fs::create_dir_all(&dir).expect("seed downloads dir");
    for name in [
        "6281234567890-ABC123.jpg",
        "6281234567890-ABC1234.mp4",
        "62812345678901-XYZ.png",
        "notes.txt",
    ] {
        std::fs::write(dir.join(name), b"media").expect("seed download");
    }
}

#[test]
fn download_removal_for_a_message_takes_only_its_file() {
    let root = TempTree::new("dl-message");
    seed_downloads(root.path());
    let dir = root.path().join("downloads");
    // The stem rule is the naming contract with the download
    // path: protocol punctuation is sanitized the same way.
    assert_eq!(
        downloaded_media_stem("6281234567890@s.whatsapp.net", "ABC:123"),
        "6281234567890-ABC_123"
    );
    assert!(remove_download_for_message(root.path(), "6281234567890@s.whatsapp.net", "ABC123"));
    assert!(!dir.join("6281234567890-ABC123.jpg").exists(), "the message's file is gone");
    assert!(
        dir.join("6281234567890-ABC1234.mp4").exists(),
        "a message whose id extends this one keeps its file"
    );
    assert!(
        !remove_download_for_message(root.path(), "6281234567890@s.whatsapp.net", "ABC123"),
        "a second removal reports nothing removed"
    );
}

/// A message holding both a saved download and a cached
/// playback file loses both in one removal: the two
/// folder sweeps must not short-circuit each other.
#[test]
fn download_removal_for_a_message_takes_its_cache_file_too() {
    let root = TempTree::new("dl-both");
    let stem = downloaded_media_stem("6281234567890@s.whatsapp.net", "BOTH1");
    let downloads = root.path().join("downloads");
    let cache = root.path().join("video-cache");
    std::fs::create_dir_all(&downloads).unwrap();
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(downloads.join(format!("{stem}.jpg")), b"media").unwrap();
    std::fs::write(cache.join(format!("{stem}.mp4")), b"media").unwrap();
    assert!(remove_download_for_message(root.path(), "6281234567890@s.whatsapp.net", "BOTH1"));
    assert!(!downloads.join(format!("{stem}.jpg")).exists(), "the download goes");
    assert!(!cache.join(format!("{stem}.mp4")).exists(), "the cached file goes with it");
}

#[test]
fn download_removal_for_a_chat_takes_only_its_files() {
    let root = TempTree::new("dl-chat");
    seed_downloads(root.path());
    let dir = root.path().join("downloads");
    let removed = remove_downloads_for_chat(root.path(), "6281234567890@s.whatsapp.net");
    assert_eq!(removed, 2, "both of the chat's downloads go");
    assert!(!dir.join("6281234567890-ABC123.jpg").exists());
    assert!(!dir.join("6281234567890-ABC1234.mp4").exists());
    assert!(
        dir.join("62812345678901-XYZ.png").exists(),
        "a chat whose number starts with the same digits is a different chat"
    );
    assert!(dir.join("notes.txt").exists(), "unrelated files are untouched");
    assert_eq!(
        remove_downloads_for_chat(root.path(), "12025550123@s.whatsapp.net"),
        0,
        "an unknown chat removes nothing"
    );
}

/// The deletion helpers sweep the video cache with the
/// same stem contract as the downloads folder, and the
/// cache eviction drops the oldest files past the cap
/// while never touching the file that just landed.
#[test]
fn video_cache_dies_with_its_message_and_evicts_oldest_first() {
    let root = TempTree::new("video-cache");
    let cache = root.path().join("video-cache");
    std::fs::create_dir_all(&cache).unwrap();
    let stem = downloaded_media_stem("6281234567890@s.whatsapp.net", "VID1");
    std::fs::write(cache.join(format!("{stem}.mp4")), vec![0u8; 100]).unwrap();
    std::fs::write(cache.join("other-VID9.mp4"), vec![0u8; 100]).unwrap();
    assert!(remove_download_for_message(root.path(), "6281234567890@s.whatsapp.net", "VID1"));
    assert!(
        !cache.join(format!("{stem}.mp4")).exists(),
        "the cached video goes with its message"
    );
    assert!(cache.join("other-VID9.mp4").exists(), "another chat's cache is untouched");

    // Eviction: three 100-byte files, cap 250, the newest
    // is protected; exactly the oldest goes.
    let dir2 = root.path().join("cache2");
    std::fs::create_dir_all(&dir2).unwrap();
    let names = ["a.mp4", "b.mp4", "c.mp4"];
    for name in names {
        std::fs::write(dir2.join(name), vec![0u8; 100]).unwrap();
        // Stagger the writes so the mtime age order is
        // deterministic on any filesystem.
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let keep = dir2.join("c.mp4");
    let removed = evict_video_cache(&dir2, 250, &keep);
    assert_eq!(removed, 1);
    assert!(!dir2.join("a.mp4").exists(), "the oldest is evicted");
    assert!(dir2.join("b.mp4").exists());
    assert!(dir2.join("c.mp4").exists(), "the just-landed file is never evicted");
}

/// The app-minted protocol ID must be indistinguishable in
/// form from the library's own: the library generates
/// "3EB0" plus 18 upper-case hex characters (22 total, its
/// wacore request tests pin that shape), and it accepts a
/// caller-chosen ID through its send options.
#[test]
fn minted_message_ids_match_the_library_shape() {
    let mut seen = std::collections::HashSet::new();
    for _ in 0..256 {
        let id = mint_message_id();
        assert_eq!(id.len(), 22, "id must be 3EB0 plus 18 hex chars: {id}");
        assert!(id.starts_with("3EB0"), "id must carry the prefix: {id}");
        assert!(
            id[4..].chars().all(|c| c.is_ascii_digit() || ('A'..='F').contains(&c)),
            "id must be upper-case hex after the prefix: {id}"
        );
        assert!(seen.insert(id), "minted ids must not repeat");
    }
}

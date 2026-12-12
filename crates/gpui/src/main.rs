//! Thin entry point for the GPUI application. All surfaces live in
//! the `gpui_app` library; this file only parses the launch flags
//! and opens the main window.
//!
//! The default launch is the live shell over
//! [`LiveBackend`]: a plain run never paints demo data as if it
//! were the account. With the `whatsapp` feature the real
//! session spawns through `backend::spawn_backend` and the
//! encrypted archive backs global search; without it the
//! deterministic `FakeBackend` runs through the same live
//! adapter and the log says so, because a fake session is never
//! presented as a linked account. The demo shell stands behind
//! an explicit `--demo` flag (or `WHATNEXT_GPUI_DEMO=1`) for
//! shots and surface work; `--live` stays accepted as the
//! explicit spelling of the default.
//!
//! A `whatNext://` deep link arrives the way the egui shell
//! receives it per OS: on Linux and Windows the OS launches
//! this binary with the URL as one argv element (the desktop
//! entry's `%u`, the protocol command's `"%1"`), captured
//! here before the single-instance lock so a second process
//! can forward it to the running app through the link inbox
//! and exit; on macOS gpui-ce delivers it through
//! `Application::on_open_urls` and registration is
//! `App::register_url_scheme`, the pinned 0.2.2 surface
//! (its Linux and Windows platforms store that callback and
//! never invoke it, and answer `register_url_scheme`
//! unimplemented, which is why argv plus inbox carry those
//! platforms). A live launch takes the slot's instance
//! lock, self-installs the Linux desktop entry and icons,
//! and refreshes the Windows protocol keys, all best-effort
//! and silent like the egui startup; demo and bench launches
//! take no lock and install nothing.

use std::sync::Arc;
use std::time::Instant;

use gpui::{prelude::*, App, QuitMode};
use gpui_app::{
    backend::BackendPort, desktop, diagnostics::LaunchDiagnostics, emoji_font, live::LiveBackend,
    platform, r#virtual, shell, storage::StorageRoots,
};

/// Resident set size of this process from `/proc`, Linux
/// only; `None` elsewhere rather than a made-up zero.
fn rss_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("VmRSS:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib * 1024)
}

/// Headless proof numbers, no window and no GPU: model build,
/// search, and the two virtual scroll hot paths at the
/// rewrite plan's 10,000-row scale, plus resident memory.
/// Frame time on a real GPU window stays a separate proof;
/// nothing here claims it.
fn bench() {
    let started = Instant::now();
    let chats: Vec<String> = (0..10_000).map(|i| format!("Contact {i:05}")).collect();
    println!("chats_10000_build_ms={:.3}", started.elapsed().as_secs_f64() * 1000.0);
    let started = Instant::now();
    let hits: usize =
        (0..100).map(|_| chats.iter().filter(|name| name.contains("00042")).count()).sum();
    println!("search_100x10000_ms={:.3} hits={hits}", started.elapsed().as_secs_f64() * 1000.0);
    // Chat list scroll: uniform rows, one window query per
    // scroll step through all 10,000 chats.
    let chat_list = r#virtual::UniformList::new(10_000, 72.0);
    let report = r#virtual::benchmark_uniform_window_queries(&chat_list, 10_000, 900.0, 200.0);
    println!(
        "chat_scroll_10000_per_query_ns={:.1} checksum={}",
        report.per_query_ns(),
        report.checksum
    );
    // Conversation scroll: variable bubbles at the same scale.
    let heights = r#virtual::synthetic_bubble_heights(10_000, 42);
    let mut list = r#virtual::VariableList::from_heights(heights, 64.0);
    let report = r#virtual::benchmark_window_queries(&mut list, 10_000, 800.0, 200.0);
    println!(
        "bubble_scroll_10000_per_query_ns={:.1} checksum={}",
        report.per_query_ns(),
        report.checksum
    );
    let heights = r#virtual::synthetic_bubble_heights(100_000, 42);
    let mut list = r#virtual::VariableList::from_heights(heights, 64.0);
    let report = r#virtual::benchmark_window_queries(&mut list, 10_000, 800.0, 200.0);
    println!(
        "virtual_window_per_query_ns={:.1} checksum={}",
        report.per_query_ns(),
        report.checksum
    );
    // Secondary uniform lists (channels, search and new
    // chat rows at 72 pt, calls rows at 64 pt) share the
    // chat list geometry; measure both row heights at the
    // same 10,000-row scale, plus the owned snapshot the
    // uniform processor closes over, cloned once per panel
    // render the way the channels panel clones it.
    for (label, row_h) in [("secondary72", 72.0), ("secondary64", 64.0)] {
        let list = r#virtual::UniformList::new(10_000, row_h);
        let report = r#virtual::benchmark_uniform_window_queries(&list, 10_000, 900.0, 200.0);
        println!(
            "{label}_scroll_10000_per_query_ns={:.1} checksum={}",
            report.per_query_ns(),
            report.checksum
        );
    }
    let entries: Vec<gpui_app::channels::ChannelEntry> = (0..10_000)
        .map(|i| gpui_app::channels::ChannelEntry {
            role: gpui_app::channels::Role::Follower,
            muted: false,
            follower_muted: false,
            favorite: false,
            blocked: false,
            id: format!("channel-{i:05}"),
            name: format!("Channel {i:05}"),
            description: String::new(),
            followers: 1_000,
            verified: false,
            invite_code: None,
            created_label: None,
            unread: 0,
            last_post: "Last update".to_owned(),
            last_time_label: "12:00".to_owned(),
            photo: None,
            category: None,
        })
        .collect();
    let started = Instant::now();
    let mut cloned = 0usize;
    for _ in 0..100 {
        let snapshot: std::rc::Rc<[gpui_app::channels::ChannelEntry]> = entries.to_vec().into();
        cloned += snapshot.len();
    }
    println!(
        "channel_snapshot_clone_100x10000_ms={:.3} cloned={cloned}",
        started.elapsed().as_secs_f64() * 1000.0
    );
    // Mixed chrome flatten derivation, the egui bench
    // example's same fixture: a section label every 100
    // rows over 10,000 rows, owned strings, paid before a
    // variable list window paints.
    let started = Instant::now();
    let mut items = 0usize;
    for _ in 0..100 {
        let mut flat: Vec<String> = Vec::with_capacity(10_100);
        for (index, name) in chats.iter().enumerate() {
            if index % 100 == 0 {
                flat.push(format!("Section {}", index / 100));
            }
            flat.push(name.clone());
        }
        items += std::hint::black_box(flat.len());
    }
    println!(
        "mixed_flatten_100x10000_ms={:.3} items={items}",
        started.elapsed().as_secs_f64() * 1000.0
    );
    // Window clone: the visible window's owned rows cloned
    // out of the 10,000-row snapshot, the per-frame cost a
    // virtualized panel pays for the rows it paints.
    let started = Instant::now();
    let mut window_rows = 0usize;
    for step in 0..10_000usize {
        let first = step % (chats.len() - 20);
        let window: Vec<String> = chats[first..first + 20].to_vec();
        window_rows += std::hint::black_box(window.len());
    }
    println!(
        "window_clone_10000x20_ms={:.3} rows={window_rows}",
        started.elapsed().as_secs_f64() * 1000.0
    );
    match rss_bytes() {
        Some(rss) => println!("rss_bytes={rss}"),
        None => println!("rss_bytes=unavailable"),
    }
}

/// Whether the host explicitly asked for the demo shell. Demo
/// is opt-in now: anything else, `--live` included, is the
/// live adapter.
fn demo_requested() -> bool {
    std::env::args().any(|arg| arg == "--demo")
        || std::env::var("WHATNEXT_GPUI_DEMO").is_ok_and(|value| value == "1")
}

/// The account slot this binary owns, separate from the egui
/// app's `default`: the two binaries never open one session
/// store or one archive at the same time.
const ACCOUNT_ID: &str = "gpui";

/// Opens this slot's encrypted archive for search, when the
/// `archive` feature is built in. Returns the database key
/// (the same key encrypts the session store, the egui app's
/// arrangement) and the search closure to attach. The key
/// decision fails closed for a real session, the egui
/// `key_decision`: an unreadable key aborts the start
/// instead of handing the backend a substitute key. The
/// fake session is the one exception (it never opens a
/// database). An archive that will not open under a valid
/// key still degrades to session-cache search with a log
/// line: a launch must not die because search lost its
/// archive, and the shell never claims archive coverage it
/// does not have.
///
/// # Errors
/// The user-facing abort reason when a real start's key
/// could not be read.
/// What opening the archive hands the spawn: the
/// database key, the archive reads, and the account
/// sets store, each absent when no archive opened.
#[cfg(feature = "archive")]
type OpenedArchive = (
    [u8; 32],
    Option<gpui_app::live::ArchiveAccess>,
    Option<gpui_app::live::AccountSetsStore>,
    Option<gpui_app::live::LabelArchiveStore>,
    Option<gpui_app::live::QuickReplyArchiveStore>,
);

#[cfg(feature = "archive")]
fn open_archive(
    data_dir: &std::path::Path,
    slot: &str,
    fake: bool,
) -> Result<OpenedArchive, String> {
    let key_result = store::load_or_create_key(data_dir).map_err(|error| error.to_string());
    let key_unreadable = key_result.is_err();
    let key = gpui_app::backend::live_key_decision(key_result, fake)?;
    if key_unreadable {
        // Only the fake session reaches here, under the
        // placeholder key: no archive opens under it.
        eprintln!(
            "whatNext-gpui: database key unavailable; the fake session runs without \
             archive search"
        );
        return Ok((key, None, None, None, None));
    }
    // The egui slot rule: a non-default account keeps its
    // archive beside its session store.
    let archive_path = data_dir.join("accounts").join(slot).join("archive.db");
    if let Some(parent) = archive_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match store::Store::open(&archive_path, &key) {
        Ok(store) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ =
                    std::fs::set_permissions(&archive_path, std::fs::Permissions::from_mode(0o600));
            }
            let shared = Arc::new(std::sync::Mutex::new(store));
            Ok((
                key,
                Some(gpui_app::live::store_archive(shared.clone())),
                Some(gpui_app::live::store_account_sets(shared.clone())),
                Some(gpui_app::live::store_labels(shared.clone())),
                Some(gpui_app::live::store_quick_replies(shared)),
            ))
        }
        Err(error) => {
            eprintln!(
                "whatNext-gpui: chat archive unavailable ({error}); archive search off, \
                 session-cache search only"
            );
            Ok((key, None, None, None, None))
        }
    }
}

/// Spawns the backend worker for one account slot and
/// wraps its channels in the live adapter, with archive
/// search attached when the build carries it. The wake
/// callback is a no-op: the shell polls the adapter on
/// its own cadence, because the entity does not exist
/// yet when the worker spawns. `fresh` is the relink
/// teardown after a log out; `start_fresh` is the
/// confirmed stranded-data recovery. A slot id this
/// binary does not own never spawns: it falls back to
/// the first slot rather than opening another
/// binary's session store.
fn spawn_live(slot: &str, fresh: bool, start_fresh: bool) -> LiveBackend {
    let slot = if gpui_app::backend::is_gpui_slot(slot) { slot } else { ACCOUNT_ID };
    let data_dir = backend::data_dir();
    let slot_dir = data_dir.join("accounts").join(slot);
    let settings_path = slot_dir.join("settings.json");
    let storage_roots = StorageRoots { data_dir: data_dir.clone(), slot_dir: slot_dir.clone() };
    if start_fresh {
        // The stranded move is the recovery: when it
        // fails, nothing spawns over the half-moved
        // slot and the failed-start panel says so, the
        // egui `start_fresh` rule.
        if let Err(error) = gpui_app::backend::move_stranded_gpui_slot(&data_dir, slot) {
            eprintln!("whatNext-gpui: start fresh could not set the old data aside: {error}");
            return LiveBackend::failed_start(format!(
                "whatNext could not set the old data aside, so nothing was changed. {error}"
            ))
            .with_settings_file(settings_path)
            .with_storage_roots(storage_roots);
        }
        gpui_app::live::clear_persisted_account_state(&settings_path);
    }
    if fresh {
        // A relink respawn after a log out: the ended
        // account's persisted lock and About standing
        // clear before the settings document is read
        // back, and a real session's archive is removed
        // before it is reopened, so the next account
        // starts on an empty archive and no lock, the
        // egui end-of-session teardown. A fake session
        // never owned an archive and leaves the file
        // alone. Local preferences stand.
        gpui_app::live::clear_persisted_account_state(&settings_path);
        #[cfg(feature = "whatsapp")]
        gpui_app::storage::remove_archive_files(&slot_dir);
    }
    // A real session always carries the archive feature
    // (the `whatsapp` feature turns it on), so its key
    // comes from the fail-closed decision; without the
    // feature only the fake session runs, under the
    // placeholder key that encrypts nothing.
    #[cfg(feature = "archive")]
    let (db_key, archive_search, account_sets, label_archive, quick_reply_archive) =
        match open_archive(&data_dir, slot, !cfg!(feature = "whatsapp")) {
            Ok(opened) => opened,
            Err(message) => {
                eprintln!("whatNext-gpui: live start aborted: {message}");
                return LiveBackend::failed_start(message)
                    .with_settings_file(settings_path)
                    .with_storage_roots(storage_roots);
            }
        };
    #[cfg(not(feature = "archive"))]
    let db_key = [0; 32];
    let config = backend::BackendConfig { data_dir, account_id: slot.to_owned(), db_key };
    #[cfg(feature = "whatsapp")]
    let channels = {
        eprintln!(
            "whatNext-gpui: live shell with the real WhatsApp session on the {slot} \
             account slot; a stored session restores, otherwise the connect screen \
             pairs by QR or code"
        );
        backend::spawn_backend(
            || Box::new(backend::WhatsappBackend) as Box<dyn backend::Backend>,
            config,
            Arc::new(|| {}),
        )
    };
    #[cfg(not(feature = "whatsapp"))]
    let channels = {
        eprintln!(
            "whatNext-gpui: live shell without the whatsapp feature runs FakeBackend \
             through the live adapter on the {slot} slot; this is a scripted fake \
             session, not a linked WhatsApp account"
        );
        backend::spawn_backend(
            || Box::new(backend::FakeBackend::demo()) as Box<dyn backend::Backend>,
            config,
            Arc::new(|| {}),
        )
    };
    // The slot-local settings document: local preferences
    // (theme, enter to send, keep archived, notifications)
    // persist beside this slot's archive, never in the
    // egui app's own settings document.
    let live = LiveBackend::new(channels)
        .with_settings_file(settings_path)
        .with_storage_roots(storage_roots);
    #[cfg(feature = "archive")]
    let live = match archive_search {
        Some(access) => {
            eprintln!("whatNext-gpui: archive search attached to the slot archive");
            live.with_archive(access)
        }
        None => live,
    };
    // The blocked and synced sticker sets persist in
    // the encrypted archive, never the plaintext
    // settings document, the egui rule.
    #[cfg(feature = "archive")]
    let live = match account_sets {
        Some(sets) => live.with_account_sets(sets),
        None => live,
    };
    // The label set seeds from the archive so lists and
    // tags paint before the sync replay lands.
    #[cfg(feature = "archive")]
    let live = match label_archive {
        Some(labels) => live.with_label_archive(labels),
        None => live,
    };
    // The quick reply set seeds from the archive the
    // same way, so shortcuts stand before sync replay.
    #[cfg(feature = "archive")]
    let live = match quick_reply_archive {
        Some(replies) => live.with_quick_reply_archive(replies),
        None => live,
    };
    live
}

/// Wraps a debug-log writer so every line passes through
/// the crash-report redaction pipeline before it reaches
/// disk (the user's home prefix included, when the
/// environment names one), the egui `scrub_log_writer`.
/// Debug logs are the artifact users are asked to share
/// when reporting bugs, so backend and library lines
/// must not persist raw.
fn scrub_log_writer<W: std::io::Write>(inner: W) -> core::debug::ScrubWriter<W> {
    match std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        Some(home) if !home.is_empty() => {
            core::debug::ScrubWriter::with_home(inner, std::path::PathBuf::from(home))
        }
        _ => core::debug::ScrubWriter::new(inner),
    }
}

/// Tracing layer feeding the in-app log ring: every
/// event lands in `core::debug::log_ring` (redacted at
/// push) beside the file layer, the egui
/// `LogCaptureLayer`, so a live session is diagnosable
/// without a terminal.
struct LogCaptureLayer;

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for LogCaptureLayer {
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _ctx: tracing_subscriber::layer::Context<'_, S>,
    ) {
        struct MessageVisitor(String);
        impl tracing::field::Visit for MessageVisitor {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                if field.name() == "message" {
                    self.0 = format!("{value:?}");
                } else if !self.0.is_empty() {
                    self.0.push_str(&format!(" {}={value:?}", field.name()));
                }
            }
        }
        let mut visitor = MessageVisitor(String::new());
        event.record(&mut visitor);
        if let Ok(mut ring) = core::debug::log_ring().lock() {
            ring.push(event.metadata().level().as_str(), event.metadata().target(), &visitor.0);
        }
    }
}

/// Tightens the debug folder on Unix: the folder itself
/// owner-only (0700) and every file in it 0600, the
/// egui `tighten_tree` over the debug dir after the
/// appender creates today's file. Best effort: a file
/// that cannot be tightened is left as it is, never a
/// startup failure. Symlinks are not followed.
#[cfg(unix)]
fn tighten_debug_dir(dir: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_file() {
            let _ = std::fs::set_permissions(entry.path(), std::fs::Permissions::from_mode(0o600));
        }
    }
}

/// Installs the log subscriber before anything spawns,
/// the egui launch rule: `--debug` or `--dev-protocol`
/// (which implies debug) on the command line, or the
/// persisted Advanced debug choice in this
/// slot's settings document turns on structured tracing
/// to rotating daily log files under the data dir's
/// `debug/` folder, scrubbed before disk, with the
/// in-app log ring beside it. The switch applies on
/// restart, as its caption says; the flag is the
/// one-launch spelling. WHATNEXT_LOG wins the level
/// filter, else debug logging picks debug over the
/// plain launch's info on stderr.
fn init_logging() {
    let slot_doc = backend::data_dir().join("accounts").join(ACCOUNT_ID).join("settings.json");
    let persisted = std::fs::read_to_string(slot_doc)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .is_some_and(|doc| doc["advanced_debug"].as_bool().unwrap_or(false));
    let flag = std::env::args().any(|arg| arg == "--debug" || arg == "--dev-protocol");
    let debug = platform::debug_logging_enabled(flag, persisted);
    let filter = std::env::var("WHATNEXT_LOG").unwrap_or_else(|_| {
        if debug {
            "debug".to_owned()
        } else {
            "info".to_owned()
        }
    });
    let env_filter = tracing_subscriber::EnvFilter::try_new(filter)
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    if !debug {
        let _ = tracing_subscriber::fmt().with_env_filter(env_filter).try_init();
        return;
    }
    let dir = backend::data_dir().join("debug");
    let _ = std::fs::create_dir_all(&dir);
    platform::prune_debug_logs(&dir);
    let appender = tracing_appender::rolling::daily(&dir, "whatNext-debug.log");
    // The appender creates today's file eagerly, so
    // tighten the debug folder now that the fresh file
    // exists. A file created by a midnight rotation
    // during a long session still lands with default
    // permissions inside the owner-only folder and is
    // tightened at the next start.
    #[cfg(unix)]
    tighten_debug_dir(&dir);
    let (writer, guard) = tracing_appender::non_blocking(appender);
    // The writer guard is leaked on purpose: logging
    // lives as long as the process.
    std::mem::forget(guard);
    let writer = scrub_log_writer(writer);
    let file_layer =
        tracing_subscriber::fmt::layer().with_writer(move || writer.clone()).with_ansi(false);
    use tracing_subscriber::layer::SubscriberExt as _;
    let subscriber =
        tracing_subscriber::registry().with(env_filter).with(file_layer).with(LogCaptureLayer);
    let _ = tracing::subscriber::set_global_default(subscriber);
}

/// Builds the crash report for a panic, stamped with
/// this crate's version: the report must name the
/// application that crashed, not the core crate's
/// package version.
fn capture_report_on_thread(
    message: String,
    location: Option<String>,
    backtrace: String,
    thread: Option<String>,
) -> core::crash::CrashReport {
    core::crash::CrashReport::capture_on_thread(
        env!("CARGO_PKG_VERSION"),
        message,
        location,
        backtrace,
        thread,
    )
}

/// The panic hook, the egui main's: a panic writes its
/// redacted crash report under the data dir's crashes
/// folder, where the next start's bug center lists it.
/// The previous (default) hook is deliberately not
/// chained: it prints the raw panic payload to stderr,
/// and the redacted report plus summary below are the
/// only panic text that may leave the process.
fn install_panic_hook() {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    INSTALLED.call_once(|| {
        let crash_dir = backend::data_dir().join("crashes");
        std::panic::set_hook(Box::new(move |info| {
            // A panic inside the panic hook aborts the
            // process and loses the report, so the whole
            // capture runs contained: on any failure
            // inside, one static line reaches stderr and
            // unwinding of the original panic continues.
            let crash_dir = crash_dir.clone();
            let contained = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let message = if let Some(s) = info.payload().downcast_ref::<&str>() {
                    (*s).to_owned()
                } else if let Some(s) = info.payload().downcast_ref::<String>() {
                    s.clone()
                } else {
                    "unknown panic".to_owned()
                };
                let location =
                    info.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()));
                let backtrace = std::backtrace::Backtrace::force_capture().to_string();
                let thread = std::thread::current().name().map(str::to_owned);
                let report = capture_report_on_thread(message, location, backtrace, thread);
                let home = directories::BaseDirs::new().map(|b| b.home_dir().to_path_buf());
                match report.clone().write_to(&crash_dir, home.as_deref()) {
                    Ok(path) => {
                        eprintln!(
                            "whatNext: panic captured, crash report written to {}",
                            path.display()
                        );
                    }
                    Err(e) => {
                        eprintln!("whatNext: panic captured, could not write crash report: {e}");
                    }
                }
                eprintln!("whatNext: panic: {}", report.summary());
            }));
            if contained.is_err() {
                eprintln!("whatNext: panic captured, crash report could not be written");
            }
        }));
    });
}

fn main() {
    install_panic_hook();
    init_logging();
    if std::env::args().any(|arg| arg == "--bench") {
        bench();
        return;
    }
    let demo = demo_requested();
    if demo {
        eprintln!("whatNext-gpui: demo shell (--demo); a plain launch runs the live shell");
    }
    // Arguments are read before the instance lock is
    // taken: reading argv has no side effects, and the
    // held branch below needs the captured deep link, if
    // any, so it can forward it to the running instance
    // before exiting.
    // The one-shot diagnostic flags ride to the shell,
    // which consumes them on its first frame.
    let diagnostics = LaunchDiagnostics::parse(std::env::args().skip(1));
    let mut deep_link: Option<String> = None;
    for arg in std::env::args().skip(1) {
        platform::capture_link_arg(&mut deep_link, &arg);
    }
    // One live instance per account slot: a second full
    // instance would sync the same account twice and
    // write the same files concurrently, so a second
    // launch forwards its link and exits instead of
    // opening another window. The lock lives in this
    // binary's slot, apart from the egui app's, because
    // the two own separate session stores. Demo takes no
    // lock: it is a shots and surface-work launch, and
    // its link ends in the demo notice.
    let _instance_lock = if demo {
        None
    } else {
        match desktop::acquire_instance_lock_in(&desktop::gpui_slot_dir()) {
            desktop::LockOutcome::Acquired(lock) => Some(lock),
            desktop::LockOutcome::Held => {
                if let Some(link) = &deep_link {
                    desktop::forward_link(&desktop::gpui_slot_dir(), link);
                }
                eprintln!("whatNext is already running; not starting a second instance.");
                return;
            }
            desktop::LockOutcome::Failed(error) => {
                eprintln!("whatNext could not take its instance lock: {error}");
                std::process::exit(1);
            }
        }
    };
    if !demo {
        // Desktop integration (Wayland icon resolution and
        // the scheme handler) is user-level state the app
        // maintains itself; see desktop.rs for why a bare
        // binary must.
        #[cfg(target_os = "linux")]
        desktop::ensure_desktop_integration();
        // The Windows protocol registration refreshes
        // beside it (a no-op on Linux and macOS, where
        // registration rides on the desktop entry and the
        // bundle plus register_url_scheme respectively).
        desktop::sync_protocol_handler();
    }
    let app = gpui_platform::application().with_quit_mode(QuitMode::LastWindowClosed);
    // The macOS delivery: gpui-ce's delegate hands the
    // URLs here, cold launch and running app alike, and
    // the shell poll drains the queue through the same
    // validation as an argv link. On Linux and Windows
    // the pinned platform never invokes this.
    app.on_open_urls(desktop::queue_open_urls);
    app.run(move |cx: &mut App| {
        // Before the window opens and any text lays
        // out: a fallback shaped first can enter
        // GPUI's layout cache, and there is no epoch
        // hook to invalidate it later (see
        // emoji_font). Synchronous and never fatal;
        // the outcome is in the log either way.
        emoji_font::register(cx);
        shell::register(cx);
        // macOS scheme registration: gpui-ce sets this
        // bundle as the default handler for the scheme
        // (the bundle declaration in
        // packaging/macos/Info.plist is the other half).
        // Best-effort and silent, like every desktop
        // integration refresh at startup; an unbundled
        // dev binary simply cannot register. Linux and
        // Windows answer unimplemented here, so the
        // call stands macOS-only and their registration
        // rides on the desktop entry and protocol keys.
        #[cfg(target_os = "macos")]
        if !demo {
            for scheme in platform::DEEP_LINK_SCHEMES {
                cx.register_url_scheme(scheme).detach();
            }
        }
        cx.open_window(shell::window_options(), move |window, cx| {
            let entity = cx.new(|cx| {
                if demo {
                    shell::Shell::new(window, cx).with_launch_diagnostics(diagnostics.clone())
                } else {
                    // The factory tracks the running slot:
                    // a relink respawns it fresh after a
                    // log out, a switch or added account
                    // names its slot, and start fresh
                    // sets the named slot's stranded
                    // databases aside first.
                    let mut current_slot = ACCOUNT_ID.to_owned();
                    shell::Shell::live(
                        window,
                        cx,
                        spawn_live(ACCOUNT_ID, false, false),
                        Box::new(move |request| {
                            let backend = match request {
                                shell::RespawnRequest::Relink => {
                                    spawn_live(&current_slot, true, false)
                                }
                                shell::RespawnRequest::Slot(slot)
                                | shell::RespawnRequest::AddAccount(slot) => {
                                    current_slot = slot;
                                    spawn_live(&current_slot, false, false)
                                }
                                shell::RespawnRequest::StartFresh(slot) => {
                                    current_slot = slot;
                                    spawn_live(&current_slot, false, true)
                                }
                            };
                            Box::new(backend) as Box<dyn BackendPort>
                        }),
                    )
                    .with_launch_diagnostics(diagnostics.clone())
                }
            });
            // The cold-start link rides the shell queue
            // until the session can act on it; the
            // drain validates it like any other link.
            if let Some(link) = deep_link {
                entity.update(cx, |shell, _cx| shell.queue_deep_link(link));
            }
            entity
        })
        .expect("open main window");
        cx.activate(true);
    });
}

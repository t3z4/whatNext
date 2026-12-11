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
    backend::BackendPort, desktop, emoji_font, live::LiveBackend, platform, r#virtual, shell,
    storage::StorageRoots,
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
/// arrangement) and the search closure to attach. Any failure
/// degrades to session-cache search with a log line: a launch
/// must not die because search lost its archive, and the
/// shell never claims archive coverage it does not have.
#[cfg(feature = "archive")]
fn open_archive(
    data_dir: &std::path::Path,
) -> ([u8; 32], Option<gpui_app::live::ArchiveSearch>, Option<gpui_app::live::AccountSetsStore>) {
    let key = match store::load_or_create_key(data_dir) {
        Ok(key) => key,
        Err(error) => {
            eprintln!(
                "whatNext-gpui: database key unavailable ({error}); archive search off, \
                 session-cache search only"
            );
            return ([0; 32], None, None);
        }
    };
    // The egui slot rule: a non-default account keeps its
    // archive beside its session store.
    let archive_path = data_dir.join("accounts").join(ACCOUNT_ID).join("archive.db");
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
            (
                key,
                Some(gpui_app::live::store_search(shared.clone())),
                Some(gpui_app::live::store_account_sets(shared)),
            )
        }
        Err(error) => {
            eprintln!(
                "whatNext-gpui: chat archive unavailable ({error}); archive search off, \
                 session-cache search only"
            );
            (key, None, None)
        }
    }
}

/// Spawns the backend worker and wraps its channels in the
/// live adapter, with archive search attached when the build
/// carries it. The wake callback is a no-op: the shell polls
/// the adapter on its own cadence, because the entity does
/// not exist yet when the worker spawns.
fn spawn_live(fresh: bool) -> LiveBackend {
    let data_dir = backend::data_dir();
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
        let slot_dir = data_dir.join("accounts").join(ACCOUNT_ID);
        gpui_app::live::clear_persisted_account_state(&slot_dir.join("settings.json"));
        #[cfg(feature = "whatsapp")]
        gpui_app::storage::remove_archive_files(&slot_dir);
    }
    #[cfg(feature = "archive")]
    let (db_key, archive_search, account_sets) = open_archive(&data_dir);
    #[cfg(not(feature = "archive"))]
    let db_key = [0; 32];
    let slot_dir = data_dir.join("accounts").join(ACCOUNT_ID);
    let settings_path = slot_dir.join("settings.json");
    let storage_roots = StorageRoots { data_dir: data_dir.clone(), slot_dir };
    let config = backend::BackendConfig { data_dir, account_id: ACCOUNT_ID.to_owned(), db_key };
    #[cfg(feature = "whatsapp")]
    let channels = {
        eprintln!(
            "whatNext-gpui: live shell with the real WhatsApp session on the gpui account \
             slot; a stored session restores, otherwise the connect screen pairs by QR or code"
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
            "whatNext-gpui: live shell without the whatsapp feature runs FakeBackend through \
             the live adapter; this is a scripted fake session, not a linked WhatsApp account"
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
        Some(search) => {
            eprintln!("whatNext-gpui: archive search attached to the gpui slot archive");
            live.with_search(search)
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
    live
}

/// Installs the log subscriber before anything spawns:
/// WHATNEXT_LOG wins, else the persisted Advanced debug
/// choice in this slot's settings document picks debug
/// over info, the egui launch rule. The switch applies
/// on restart, as its caption says.
fn init_logging() {
    let slot_doc = backend::data_dir().join("accounts").join(ACCOUNT_ID).join("settings.json");
    let debug = std::fs::read_to_string(slot_doc)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .is_some_and(|doc| doc["advanced_debug"].as_bool().unwrap_or(false));
    let filter = std::env::var("WHATNEXT_LOG").unwrap_or_else(|_| {
        if debug {
            "debug".to_owned()
        } else {
            "info".to_owned()
        }
    });
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_new(filter)
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();
}

fn main() {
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
                    shell::Shell::new(window, cx)
                } else {
                    shell::Shell::live(
                        window,
                        cx,
                        spawn_live(false),
                        Box::new(|| Box::new(spawn_live(true)) as Box<dyn BackendPort>),
                    )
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

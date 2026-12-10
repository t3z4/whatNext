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

use std::sync::Arc;
use std::time::Instant;

use gpui::{prelude::*, App, QuitMode};
use gpui_app::{emoji_font, live::LiveBackend, r#virtual, shell, storage::StorageRoots};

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
fn open_archive(data_dir: &std::path::Path) -> ([u8; 32], Option<gpui_app::live::ArchiveSearch>) {
    let key = match store::load_or_create_key(data_dir) {
        Ok(key) => key,
        Err(error) => {
            eprintln!(
                "whatNext-gpui: database key unavailable ({error}); archive search off, \
                 session-cache search only"
            );
            return ([0; 32], None);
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
            (key, Some(gpui_app::live::store_search(shared)))
        }
        Err(error) => {
            eprintln!(
                "whatNext-gpui: chat archive unavailable ({error}); archive search off, \
                 session-cache search only"
            );
            (key, None)
        }
    }
}

/// Spawns the backend worker and wraps its channels in the
/// live adapter, with archive search attached when the build
/// carries it. The wake callback is a no-op: the shell polls
/// the adapter on its own cadence, because the entity does
/// not exist yet when the worker spawns.
fn spawn_live() -> LiveBackend {
    let data_dir = backend::data_dir();
    #[cfg(feature = "archive")]
    let (db_key, archive_search) = open_archive(&data_dir);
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
             slot; pairing QR is not in the shell yet, so only a stored session can link"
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
    live
}

fn main() {
    if std::env::args().any(|arg| arg == "--bench") {
        bench();
        return;
    }
    let demo = demo_requested();
    if demo {
        eprintln!("whatNext-gpui: demo shell (--demo); a plain launch runs the live shell");
    }
    gpui_platform::application().with_quit_mode(QuitMode::LastWindowClosed).run(
        move |cx: &mut App| {
            // Before the window opens and any text lays
            // out: a fallback shaped first can enter
            // GPUI's layout cache, and there is no epoch
            // hook to invalidate it later (see
            // emoji_font). Synchronous and never fatal;
            // the outcome is in the log either way.
            emoji_font::register(cx);
            shell::register(cx);
            cx.open_window(shell::window_options(), move |window, cx| {
                cx.new(|cx| {
                    if demo {
                        shell::Shell::new(window, cx)
                    } else {
                        shell::Shell::live(window, cx, spawn_live())
                    }
                })
            })
            .expect("open main window");
            cx.activate(true);
        },
    );
}

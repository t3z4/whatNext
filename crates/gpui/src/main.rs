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
use gpui_app::{live::LiveBackend, r#virtual, shell};

fn bench() {
    let started = Instant::now();
    let chats: Vec<String> = (0..10_000).map(|i| format!("Contact {i:05}")).collect();
    println!("chats_10000_build_ms={:.3}", started.elapsed().as_secs_f64() * 1000.0);
    let started = Instant::now();
    let hits: usize =
        (0..100).map(|_| chats.iter().filter(|name| name.contains("00042")).count()).sum();
    println!("search_100x10000_ms={:.3} hits={hits}", started.elapsed().as_secs_f64() * 1000.0);
    let heights = r#virtual::synthetic_bubble_heights(100_000, 42);
    let mut list = r#virtual::VariableList::from_heights(heights, 64.0);
    let report = r#virtual::benchmark_window_queries(&mut list, 10_000, 800.0, 200.0);
    println!(
        "virtual_window_per_query_ns={:.1} checksum={}",
        report.per_query_ns(),
        report.checksum
    );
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
) -> ([u8; 32], Option<gpui_app::live::ArchiveSearch>) {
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
                let _ = std::fs::set_permissions(
                    &archive_path,
                    std::fs::Permissions::from_mode(0o600),
                );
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
    let config = backend::BackendConfig {
        data_dir,
        account_id: ACCOUNT_ID.to_owned(),
        db_key,
    };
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
    let live = LiveBackend::new(channels);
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

//! Thin entry point for the GPUI application. All surfaces live in
//! the `gpui_app` library; this file only parses the launch flags
//! and opens the main window.
//!
//! The default launch is the demo shell. A live session stands
//! behind an explicit `--live` flag (or `WHATNEXT_GPUI_LIVE=1`)
//! until the pairing surface is ready to be the front door:
//! with the `whatsapp` feature the real session spawns through
//! `backend::spawn_backend`, without it the deterministic
//! `FakeBackend` runs through the same live adapter and the log
//! says so. A fake session is never presented as a linked
//! account.

use std::sync::Arc;
use std::time::Instant;

use gpui::{prelude::*, App, QuitMode};
use gpui_app::{live::LiveBackend, r#virtual, shell};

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

/// Whether the host explicitly asked for a live session.
fn live_requested() -> bool {
    std::env::args().any(|arg| arg == "--live")
        || std::env::var("WHATNEXT_GPUI_LIVE").is_ok_and(|value| value == "1")
}

/// Spawns the backend worker and wraps its channels in the
/// live adapter. The wake callback is a no-op: the shell
/// polls the adapter on its own cadence, because the entity
/// does not exist yet when the worker spawns.
fn spawn_live() -> LiveBackend {
    // A separate account slot from the egui app's "default":
    // this binary does not own the keyring key yet, so it
    // must never open the shipping session store. The zero
    // key is a placeholder the fake ignores and the real
    // session would encrypt with, which is exactly why the
    // slot stays separate and the log says so out loud.
    let config = backend::BackendConfig {
        data_dir: backend::data_dir(),
        account_id: "gpui".to_owned(),
        db_key: [0; 32],
    };
    #[cfg(feature = "whatsapp")]
    let channels = {
        eprintln!(
            "whatNext-gpui: --live with the real WhatsApp session on the gpui account slot; \
             pairing QR is not in the shell yet, so only a stored session can link, and the \
             keyring database key is not wired yet"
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
            "whatNext-gpui: --live without the whatsapp feature runs FakeBackend through the \
             live adapter; this is a scripted fake session, not a linked WhatsApp account"
        );
        backend::spawn_backend(
            || Box::new(backend::FakeBackend::demo()) as Box<dyn backend::Backend>,
            config,
            Arc::new(|| {}),
        )
    };
    LiveBackend::new(channels)
}

fn main() {
    if std::env::args().any(|arg| arg == "--bench") {
        bench();
        return;
    }
    let live = live_requested();
    if !live {
        eprintln!(
            "whatNext-gpui: demo shell; pass --live for a backend session \
             (FakeBackend unless built with --features whatsapp)"
        );
    }
    gpui_platform::application().with_quit_mode(QuitMode::LastWindowClosed).run(
        move |cx: &mut App| {
            shell::register(cx);
            cx.open_window(shell::window_options(), move |window, cx| {
                cx.new(|cx| {
                    if live {
                        shell::Shell::live(window, cx, spawn_live())
                    } else {
                        shell::Shell::new(window, cx)
                    }
                })
            })
            .expect("open main window");
            cx.activate(true);
        },
    );
}

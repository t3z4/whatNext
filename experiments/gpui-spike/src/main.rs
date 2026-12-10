// Modules land ahead of shell wiring during the rewrite; dead code
// warnings return once every surface is wired.
#![allow(dead_code)]

use gpui::{prelude::*, App, QuitMode};
use std::time::Instant;

mod a11y;
mod backend;
mod business;
mod calls;
mod chat_list;
mod composer;
mod composer_view;
mod connect;
mod conversation;
mod harness;
mod i18n;
mod icons;
mod info_dock;
mod media;
mod model;
mod platform;
mod primitives;
mod search;
mod settings_deep;
mod shell;
mod surfaces;
mod theme;
mod r#virtual;

fn bench() {
    let started = Instant::now();
    let chats: Vec<String> = (0..10_000).map(|i| format!("Contact {i:05}")).collect();
    println!(
        "chats_10000_build_ms={:.3}",
        started.elapsed().as_secs_f64() * 1000.0
    );
    let started = Instant::now();
    let hits: usize = (0..100)
        .map(|_| chats.iter().filter(|name| name.contains("00042")).count())
        .sum();
    println!(
        "search_100x10000_ms={:.3} hits={hits}",
        started.elapsed().as_secs_f64() * 1000.0
    );
    let heights = r#virtual::synthetic_bubble_heights(100_000, 42);
    let mut list = r#virtual::VariableList::from_heights(heights, 64.0);
    let report = r#virtual::benchmark_window_queries(&mut list, 10_000, 800.0, 200.0);
    println!(
        "virtual_window_per_query_ns={:.1} checksum={}",
        report.per_query_ns(),
        report.checksum
    );
}

fn main() {
    if std::env::args().any(|arg| arg == "--bench") {
        bench();
        return;
    }
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx: &mut App| {
            shell::register(cx);
            cx.open_window(shell::window_options(), |window, cx| {
                cx.new(|cx| shell::Shell::new(window, cx))
            })
            .expect("open main window");
            cx.activate(true);
        });
}

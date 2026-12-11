//! Headless egui-side numbers for the 10,000-row fixture
//! the GPUI bench (`gpui-app --bench`) measures, so the
//! rewrite parity record can quote both sides of the same
//! fixture instead of one.
//!
//! What this measures, honestly: fixture build, the same
//! substring search, the owned snapshot clone, the mixed
//! chrome flatten derivation, and real egui frames through
//! `egui::Context::run` with a `ScrollArea::show_rows`
//! chat list at 72 pt rows scrolling through all 10,000
//! rows. A headless egui frame covers layout and paint
//! shape generation on the CPU; it does not cover GPU
//! tessellation or presentation, and no number here claims
//! a GPU frame time. The GPUI side has no equivalent
//! headless frame in the pinned stack, so its recorded
//! numbers are window-query and clone derivations; the
//! parity record names that asymmetry instead of hiding it.
//!
//! Run in release on a worker box:
//! `cargo run --release -p app --example bench_10k`

use std::hint::black_box;
use std::time::Instant;

fn main() {
    let started = Instant::now();
    let chats: Vec<String> = (0..10_000).map(|i| format!("Contact {i:05}")).collect();
    println!("egui_chats_10000_build_ms={:.3}", started.elapsed().as_secs_f64() * 1000.0);

    let started = Instant::now();
    let hits: usize =
        (0..100).map(|_| chats.iter().filter(|name| name.contains("00042")).count()).sum();
    println!(
        "egui_search_100x10000_ms={:.3} hits={hits}",
        started.elapsed().as_secs_f64() * 1000.0
    );

    // The owned snapshot a panel render clones, the same
    // shape the GPUI channels panel clones per render.
    let started = Instant::now();
    let mut cloned = 0usize;
    for _ in 0..100 {
        let snapshot: Vec<String> = chats.clone();
        cloned += snapshot.len();
    }
    println!(
        "egui_snapshot_clone_100x10000_ms={:.3} cloned={cloned}",
        started.elapsed().as_secs_f64() * 1000.0
    );

    // Mixed chrome flatten derivation: a section label
    // every 100 rows over 10,000 rows, owned strings, the
    // derivation both shells pay before a window paints.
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
        items += black_box(flat.len());
    }
    println!(
        "egui_mixed_flatten_100x10000_ms={:.3} items={items}",
        started.elapsed().as_secs_f64() * 1000.0
    );

    // Real egui frames: a 440x900 panel, ScrollArea
    // show_rows at the chat row height, scrolling through
    // the whole list over 100 frames. Each visible row
    // paints its label, the standing egui row cost.
    let ctx = egui::Context::default();
    let frames = 100usize;
    let total_height = 10_000.0 * 72.0;
    let mut painted = 0usize;
    let started = Instant::now();
    for frame in 0..frames {
        let offset = total_height * frame as f32 / frames as f32;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(440.0, 900.0),
            )),
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .scroll_offset(egui::vec2(0.0, offset))
                    .show_rows(ui, 72.0, chats.len(), |ui, range| {
                        painted += range.len();
                        for index in range {
                            ui.allocate_ui(egui::vec2(ui.available_width(), 72.0), |ui| {
                                ui.label(&chats[index]);
                            });
                        }
                    });
            });
        });
        black_box(output.shapes.len());
    }
    println!(
        "egui_chat_frame_100x10000_ms={:.3} per_frame_ms={:.3} painted_rows={painted}",
        started.elapsed().as_secs_f64() * 1000.0,
        started.elapsed().as_secs_f64() * 1000.0 / frames as f64
    );
}

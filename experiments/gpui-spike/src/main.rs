// Modules land ahead of shell wiring during the rewrite; dead code
// warnings return once every surface is wired.
#![allow(dead_code)]

use gpui::{div, prelude::*, px, rgb, App, Context, QuitMode, Window, WindowOptions};
use std::time::Instant;

mod chat_list;
mod connect;
mod icons;
mod media;
mod settings_deep;
mod shell;
mod composer;
mod composer_view;
mod conversation;
mod info_dock;
mod model;
mod platform;
mod primitives;
mod surfaces;
mod theme;
mod r#virtual;

struct Chat {
    name: String,
    preview: String,
    time: String,
    unread: u32,
}
struct Spike {
    chats: Vec<Chat>,
    dark: bool,
    menu: bool,
    selected: usize,
    surface: Option<surfaces::Surface>,
    composer: composer::ComposerState,
    model: model::DemoModel,
}

fn make_chats() -> Vec<Chat> {
    (0..10_000)
        .map(|i| Chat {
            name: format!("Contact {:05}", i),
            preview: if i % 3 == 0 {
                "See you at the studio tonight".into()
            } else {
                "That sounds good, thanks".into()
            },
            time: format!("{:02}:{:02}", 9 + i % 12, i % 60),
            unread: if i % 7 == 0 { 3 } else { 0 },
        })
        .collect()
}

fn bench() {
    let t = Instant::now();
    let chats = make_chats();
    println!("chats_10000_build_ms={:.3}", t.elapsed().as_secs_f64() * 1000.0);
    let t = Instant::now();
    let hits: usize =
        (0..100).map(|_| chats.iter().filter(|c| c.preview.contains("studio")).count()).sum();
    println!("search_100x10000_ms={:.3} hits={}", t.elapsed().as_secs_f64() * 1000.0, hits);
    let t = Instant::now();
    let mut total = 0f32;
    for i in 0..100_000 {
        total += 34.0 + (i % 5) as f32 * 19.0;
    }
    println!("bubble_height_100k_ms={:.3} total={}", t.elapsed().as_secs_f64() * 1000.0, total);
    let heights = r#virtual::synthetic_bubble_heights(100_000, 42);
    let mut list = r#virtual::VariableList::from_heights(heights, 64.0);
    let report = r#virtual::benchmark_window_queries(&mut list, 10_000, 800.0, 200.0);
    println!(
        "virtual_window_per_query_ns={:.1} checksum={}",
        report.per_query_ns(),
        report.checksum
    );
}

impl Render for Spike {
    fn render(&mut self, _w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (panel, rail, conv, text, muted, bubble_in, bubble_out) = if self.dark {
            (0x161717, 0x1d1f1f, 0x0b141a, 0xe9edef, 0x8696a0, 0x202c33, 0x144d37)
        } else {
            (0xffffff, 0xf0f2f5, 0xefeae2, 0x111b21, 0x667781, 0xffffff, 0xd9fdd3)
        };
        let rows: Vec<_> = self
            .chats
            .iter()
            .take(14)
            .enumerate()
            .map(|(i, c)| {
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_4()
                    .py_3()
                    .w_full()
                    .when(i == self.selected, |d| {
                        d.bg(rgb(if self.dark { 0x2a3942 } else { 0xf0f2f5 }))
                    })
                    .child(
                        div()
                            .size(px(49.))
                            .rounded_full()
                            .bg(rgb(0x00a884))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(rgb(0xffffff))
                            .child(c.name[8..9].to_string()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .justify_between()
                                    .child(div().text_color(rgb(text)).child(c.name.clone()))
                                    .child(
                                        div()
                                            .text_color(rgb(if c.unread > 0 {
                                                0x21c063
                                            } else {
                                                muted
                                            }))
                                            .text_size(px(12.))
                                            .child(c.time.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_color(rgb(muted))
                                            .text_size(px(14.))
                                            .child(c.preview.clone()),
                                    )
                                    .when(c.unread > 0, |d| {
                                        d.child(
                                            div()
                                                .size(px(20.))
                                                .rounded_full()
                                                .bg(rgb(0x21c063))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_color(rgb(0x111b21))
                                                .text_size(px(12.))
                                                .child(c.unread.to_string()),
                                        )
                                    }),
                            ),
                    )
            })
            .collect();
        let bubbles: Vec<_> = (0..9).map(|i| {
            let out = i % 2 == 1;
            div().flex().w_full().when(out, |d| d.justify_end())
                .child(div().max_w(px(520.)).px_3().py_2().rounded_lg()
                    .bg(rgb(if out { bubble_out } else { bubble_in })).text_color(rgb(text))
                    .child(if i % 3 == 0 { "Slicing this in GPUI feels like Tailwind: flex, padding, radius, color, all on the element." }
                           else if out { "And the pixel values stay exact." } else { "Rail 64, list 440, bubble radius 8." }))
        }).collect();
        div()
            .size_full()
            .flex()
            .bg(rgb(conv))
            .font_family("sans-serif")
            .child(
                div()
                    .w(px(64.))
                    .h_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .py_4()
                    .gap_5()
                    .bg(rgb(rail))
                    .children(["◉", "◎", "◍", "☎", "⚙"].iter().map(|s| {
                        div()
                            .size(px(40.))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(rgb(text))
                            .text_size(px(20.))
                            .child(s.to_string())
                    })),
            )
            .child(
                div()
                    .w(px(440.))
                    .h_full()
                    .flex()
                    .flex_col()
                    .bg(rgb(panel))
                    .child(
                        div()
                            .px_4()
                            .py_4()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(div().text_color(rgb(text)).text_size(px(22.)).child("whatNext"))
                            .child(
                                div()
                                    .id("theme")
                                    .cursor_pointer()
                                    .text_color(rgb(0x21c063))
                                    .child(if self.dark { "Light" } else { "Dark" })
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        s.dark = !s.dark;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div().px_4().pb_3().child(
                            div()
                                .h(px(40.))
                                .rounded_lg()
                                .px_4()
                                .flex()
                                .items_center()
                                .bg(rgb(if self.dark { 0x202c33 } else { 0xf0f2f5 }))
                                .text_color(rgb(muted))
                                .child("Search or start a new chat"),
                        ),
                    )
                    .children(rows),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .h(px(64.))
                            .px_4()
                            .flex()
                            .items_center()
                            .justify_between()
                            .bg(rgb(panel))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .child(div().size(px(40.)).rounded_full().bg(rgb(0x00a884)))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .child(
                                                div().text_color(rgb(text)).child("Contact 00000"),
                                            )
                                            .child(
                                                div()
                                                    .text_color(rgb(muted))
                                                    .text_size(px(13.))
                                                    .child("online"),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .id("menu")
                                    .cursor_pointer()
                                    .text_color(rgb(text))
                                    .text_size(px(22.))
                                    .child("⋮")
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        s.menu = !s.menu;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .when(self.menu, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top(px(64.))
                                .right(px(16.))
                                .w(px(220.))
                                .py_2()
                                .rounded_lg()
                                .bg(rgb(panel))
                                .text_color(rgb(text))
                                .children(
                                    ["Contact info", "Search", "Mute notifications", "Clear chat"]
                                        .iter()
                                        .map(|s| div().px_5().py_3().child(s.to_string())),
                                ),
                        )
                    })
                    .child(
                        div().flex_1().px_16().py_6().flex().flex_col().gap_2().children(bubbles),
                    )
                    .child(
                        div()
                            .px_4()
                            .py_3()
                            .flex()
                            .items_center()
                            .gap_3()
                            .bg(rgb(panel))
                            .child(div().text_color(rgb(muted)).text_size(px(24.)).child("＋"))
                            .child(
                                div()
                                    .flex_1()
                                    .h(px(48.))
                                    .rounded_full()
                                    .px_5()
                                    .flex()
                                    .items_center()
                                    .bg(rgb(if self.dark { 0x2a3942 } else { 0xffffff }))
                                    .text_color(rgb(muted))
                                    .child("Type a message"),
                            )
                            .child(
                                div()
                                    .size(px(48.))
                                    .rounded_full()
                                    .bg(rgb(0x21c063))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_color(rgb(0xffffff))
                                    .text_size(px(20.))
                                    .child("➤"),
                            ),
                    ),
            )
    }
}

fn main() {
    if std::env::args().any(|a| a == "--bench") {
        bench();
        return;
    }
    gpui_platform::application().with_quit_mode(QuitMode::LastWindowClosed).run(|cx: &mut App| {
        cx.open_window(WindowOptions::default(), |_, cx| {
            cx.new(|_| Spike {
                chats: make_chats(),
                dark: true,
                menu: false,
                selected: 0,
                surface: None,
                composer: composer::ComposerState::default(),
                model: model::DemoModel::demo(),
            })
        })
        .unwrap();
        cx.activate(true);
    });
}

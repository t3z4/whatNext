//! Stateless GPUI slicing of the WhatsApp native secondary surfaces.
//!
//! The parent entity owns all state (`Surface`, dark mode) and wires clicks
//! through [`navigation`]; every function here only builds elements for one
//! frame, following the GPUI entity/element split. Rows that would come from
//! the store render as empty states, never invented contacts or messages.
//! Glyphs stand in for the WDS SVG icons until the asset pipeline lands.

use gpui::{div, prelude::*, px, rgb, Context, Div};

/// A secondary surface reachable from the rail or from settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Surface {
    Status,
    Channels,
    Communities,
    Calls,
    Settings,
    Theme,
    Lock,
    Location,
    Media,
    Search,
    Archived,
    About,
}

impl Surface {
    pub const ALL: [Self; 12] = [
        Self::Status,
        Self::Channels,
        Self::Communities,
        Self::Calls,
        Self::Settings,
        Self::Theme,
        Self::Lock,
        Self::Location,
        Self::Media,
        Self::Search,
        Self::Archived,
        Self::About,
    ];

    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Status => "Status",
            Self::Channels => "Channels",
            Self::Communities => "Communities",
            Self::Calls => "Calls",
            Self::Settings => "Settings",
            Self::Theme => "Theme",
            Self::Lock => "App lock",
            Self::Location => "Location",
            Self::Media => "Media",
            Self::Search => "Search",
            Self::Archived => "Archived",
            Self::About => "About",
        }
    }

    /// Stable element id, unique per surface, for click tracking.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Status => "surface-status",
            Self::Channels => "surface-channels",
            Self::Communities => "surface-communities",
            Self::Calls => "surface-calls",
            Self::Settings => "surface-settings",
            Self::Theme => "surface-theme",
            Self::Lock => "surface-lock",
            Self::Location => "surface-location",
            Self::Media => "surface-media",
            Self::Search => "surface-search",
            Self::Archived => "surface-archived",
            Self::About => "surface-about",
        }
    }

    const fn glyph(self) -> &'static str {
        match self {
            Self::Status => "◉",
            Self::Channels => "◎",
            Self::Communities => "◍",
            Self::Calls => "☎",
            Self::Settings => "⚙",
            Self::Theme => "◐",
            Self::Lock => "⚿",
            Self::Location => "⌖",
            Self::Media => "▣",
            Self::Search => "⌕",
            Self::Archived => "▤",
            Self::About => "ⓘ",
        }
    }

    /// Rail surfaces; the rest are reached from inside another surface.
    #[must_use]
    pub const fn is_primary(self) -> bool {
        matches!(
            self,
            Self::Status
                | Self::Channels
                | Self::Communities
                | Self::Calls
                | Self::Settings
                | Self::Search
                | Self::Archived
        )
    }
}

/// WDS colour tokens, matching the values already used by the shell spike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub panel: u32,
    pub rail: u32,
    pub conversation: u32,
    pub text: u32,
    pub muted: u32,
    pub field: u32,
    pub selected: u32,
    pub divider: u32,
    pub bubble_in: u32,
    pub bubble_out: u32,
    pub accent: u32,
    pub teal: u32,
}

impl Palette {
    #[must_use]
    pub const fn from_dark(dark: bool) -> Self {
        if dark {
            Self {
                panel: 0x161717,
                rail: 0x1d1f1f,
                conversation: 0x0b141a,
                text: 0xe9edef,
                muted: 0x8696a0,
                field: 0x202c33,
                selected: 0x2a3942,
                divider: 0x222d34,
                bubble_in: 0x202c33,
                bubble_out: 0x144d37,
                accent: 0x21c063,
                teal: 0x00a884,
            }
        } else {
            Self {
                panel: 0xffffff,
                rail: 0xf0f2f5,
                conversation: 0xefeae2,
                text: 0x111b21,
                muted: 0x667781,
                field: 0xf0f2f5,
                selected: 0xf0f2f5,
                divider: 0xe9edef,
                bubble_in: 0xffffff,
                bubble_out: 0xd9fdd3,
                accent: 0x21c063,
                teal: 0x00a884,
            }
        }
    }
}

/// Render one surface as a 440pt panel, the native list width. The caller
/// places it as the left panel or as a push drawer; this module never owns
/// layout beyond the panel itself.
#[must_use]
pub fn render(surface: Surface, dark: bool) -> Div {
    let palette = Palette::from_dark(dark);
    let body = match surface {
        Surface::Status => status(palette),
        Surface::Channels => channels(palette),
        Surface::Communities => communities(palette),
        Surface::Calls => calls(palette),
        Surface::Settings => settings(palette),
        Surface::Theme => theme(palette, dark),
        Surface::Lock => lock(palette),
        Surface::Location => location(palette),
        Surface::Media => media(palette),
        Surface::Search => search(palette),
        Surface::Archived => archived(palette),
        Surface::About => about(palette),
    };
    div()
        .w(px(440.))
        .h_full()
        .flex()
        .flex_col()
        .bg(rgb(palette.panel))
        .child(header(palette, surface.title(), "⋮"))
        .child(body)
}

/// The 64pt rail. Clicks mutate the parent entity through `on_select` and
/// notify, so selection state stays in exactly one place.
pub fn navigation<T: 'static>(
    active: Surface,
    dark: bool,
    cx: &mut Context<T>,
    on_select: impl Fn(&mut T, Surface) + Clone + 'static,
) -> Div {
    let palette = Palette::from_dark(dark);
    let items: Vec<_> = Surface::ALL
        .into_iter()
        .filter(|surface| surface.is_primary())
        .map(|surface| {
            let on_select = on_select.clone();
            div()
                .size(px(40.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .when(surface == active, |item| item.bg(rgb(palette.selected)))
                .text_color(rgb(if surface == active { palette.accent } else { palette.text }))
                .text_size(px(20.))
                .child(surface.glyph())
                .id(surface.id())
                .cursor_pointer()
                .on_click(cx.listener(move |view, _, _, cx| {
                    on_select(view, surface);
                    cx.notify();
                }))
        })
        .collect();
    div()
        .w(px(64.))
        .h_full()
        .flex()
        .flex_col()
        .items_center()
        .py_4()
        .gap_3()
        .bg(rgb(palette.rail))
        .children(items)
}

// ---------------------------------------------------------------------------
// Surfaces
// ---------------------------------------------------------------------------

fn status(palette: Palette) -> Div {
    column(vec![
        div()
            .flex()
            .items_center()
            .gap_3()
            .px_4()
            .py_3()
            .w_full()
            .child(status_ring(palette, "+"))
            .child(text_block(palette, "My status", "Tap to add status update")),
        section_label(palette, "Recent updates"),
        empty_state(palette, "No recent updates to show"),
        section_label(palette, "Muted"),
        empty_state(palette, "Muted status updates appear here"),
        divider(palette),
        row(palette, &Row::icon("⚙", "Status privacy", "My contacts")),
    ])
}

fn channels(palette: Palette) -> Div {
    column(vec![
        search_field(palette, "Search channels"),
        section_label(palette, "Channels you follow"),
        empty_state(palette, "Channels you follow appear here"),
        divider(palette),
        row(palette, &Row::icon("◎", "Find channels", "Browse channels to follow")),
        row(palette, &Row::icon("＋", "Create channel", "Reach followers with updates")),
    ])
}

fn communities(palette: Palette) -> Div {
    column(vec![
        row(
            palette,
            &Row::icon("＋", "New community", "Bring members together in topic-based groups"),
        ),
        divider(palette),
        section_label(palette, "Your communities"),
        empty_state(palette, "Communities you join appear here"),
    ])
}

fn calls(palette: Palette) -> Div {
    column(vec![
        row(palette, &Row::icon("∞", "Create call link", "Share a link for your call")),
        section_label(palette, "Recent"),
        empty_state(palette, "Your call history appears here"),
    ])
}

fn settings(palette: Palette) -> Div {
    column(vec![
        search_field(palette, "Search settings"),
        div()
            .flex()
            .items_center()
            .gap_3()
            .px_4()
            .py_3()
            .w_full()
            .child(avatar(palette, "Y", 56.))
            .child(text_block(palette, "Profile", "Name, about and profile photo")),
        divider(palette),
        rows(
            palette,
            &[
                Row::icon("⚿", "Account", "Security notifications, account info"),
                Row::icon("◉", "Privacy", "Blocked contacts, disappearing messages"),
                Row::icon("▤", "Chats", "Theme, wallpaper, chat settings"),
                Row::icon("♪", "Notifications", "Message notifications"),
                Row::icon("⌘", "Keyboard shortcuts", "Quick actions"),
                Row::icon("?", "Help", "Help centre, contact us, privacy policy"),
            ],
        ),
        section_label(palette, "whatNext"),
        rows(
            palette,
            &[
                Row::icon("◐", "Appearance", "Light, dark or system theme"),
                Row::icon("⚿", "App lock", "Require authentication to open"),
                Row::icon("ⓘ", "About", "Version and licences"),
            ],
        ),
    ])
}

fn theme(palette: Palette, dark: bool) -> Div {
    column(vec![
        div().px_4().py_3().child(
            div()
                .rounded_lg()
                .px_4()
                .py_4()
                .flex()
                .flex_col()
                .gap_2()
                .bg(rgb(palette.conversation))
                .child(bubble(palette, "How does this theme look?", false))
                .child(bubble(palette, "Exactly like native.", true)),
        ),
        section_label(palette, "Theme"),
        radio_row(palette, "System default", false),
        radio_row(palette, "Light", !dark),
        radio_row(palette, "Dark", dark),
        divider(palette),
        row(palette, &Row::icon("▣", "Chat wallpaper", "Set a wallpaper for chats")),
    ])
}

fn lock(palette: Palette) -> Div {
    let dots: Vec<Div> =
        (0..4).map(|_| div().size(px(14.)).rounded_full().bg(rgb(palette.divider))).collect();
    column(vec![
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .px_4()
            .py_6()
            .child(
                div()
                    .size(px(72.))
                    .rounded_full()
                    .bg(rgb(palette.field))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(palette.accent))
                    .text_size(px(32.))
                    .child("⚿"),
            )
            .child(div().text_color(rgb(palette.text)).text_size(px(20.)).child("Enter your PIN"))
            .child(
                div().text_color(rgb(palette.muted)).text_size(px(14.)).child("whatNext is locked"),
            )
            .child(div().flex().items_center().gap_3().py_3().children(dots)),
        keypad(palette),
        row(palette, &Row::icon("◎", "Use fingerprint", "Unlock with biometrics")),
    ])
}

fn location(palette: Palette) -> Div {
    column(vec![
        div().px_4().py_3().child(
            div()
                .h(px(220.))
                .rounded_lg()
                .bg(rgb(palette.conversation))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .child(div().text_color(rgb(palette.accent)).text_size(px(36.)).child("⌖"))
                .child(
                    div().text_color(rgb(palette.muted)).text_size(px(13.)).child("Map preview"),
                ),
        ),
        rows(
            palette,
            &[
                Row::icon("⌖", "Send your current location", "Accurate to a few metres"),
                Row::icon("◉", "Share live location", "Share for a set period"),
            ],
        ),
        section_label(palette, "Nearby places"),
        empty_state(palette, "Nearby places appear here"),
    ])
}

fn media(palette: Palette) -> Div {
    column(vec![
        chips(palette, &["Photos", "Videos", "Documents", "Links"]),
        div()
            .flex()
            .flex_col()
            .gap_2()
            .px_4()
            .py_3()
            .child(media_row(palette))
            .child(media_row(palette)),
        empty_state(palette, "Media from this chat appears here"),
    ])
}

fn search(palette: Palette) -> Div {
    column(vec![
        search_field(palette, "Search"),
        chips(palette, &["All", "Unread", "Groups", "Channels"]),
        section_label(palette, "Recent searches"),
        empty_state(palette, "Your recent searches appear here"),
    ])
}

fn archived(palette: Palette) -> Div {
    column(vec![
        banner(
            palette,
            "Archived chats stay archived when new messages arrive. \
             Tap to change this in settings.",
        ),
        empty_state(palette, "No archived chats"),
    ])
}

fn about(palette: Palette) -> Div {
    column(vec![
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .px_4()
            .py_6()
            .child(
                div()
                    .size(px(72.))
                    .rounded_full()
                    .bg(rgb(palette.accent))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(0xffffff))
                    .text_size(px(32.))
                    .child("W"),
            )
            .child(div().text_color(rgb(palette.text)).text_size(px(22.)).child("whatNext"))
            .child(
                div()
                    .text_color(rgb(palette.muted))
                    .text_size(px(14.))
                    .child("A native WhatsApp client, written in Rust"),
            ),
        divider(palette),
        rows(
            palette,
            &[
                Row::icon("▤", "Terms and privacy policy", ""),
                Row::icon("▣", "Licences", "Open source licences"),
                Row::icon("?", "Help", "Help centre and contact"),
            ],
        ),
    ])
}

// ---------------------------------------------------------------------------
// Components
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Row {
    glyph: &'static str,
    title: &'static str,
    subtitle: &'static str,
}

impl Row {
    const fn icon(glyph: &'static str, title: &'static str, subtitle: &'static str) -> Self {
        Self { glyph, title, subtitle }
    }
}

fn column(children: Vec<Div>) -> Div {
    div().flex_1().flex().flex_col().children(children)
}

fn rows(palette: Palette, rows: &[Row]) -> Div {
    div().flex().flex_col().children(rows.iter().map(|item| row(palette, item)))
}

fn row(palette: Palette, item: &Row) -> Div {
    div()
        .flex()
        .items_center()
        .gap_3()
        .px_4()
        .py_3()
        .w_full()
        .child(icon_tile(palette, item.glyph))
        .child(text_block(palette, item.title, item.subtitle))
}

fn header(palette: Palette, title: &'static str, action: &'static str) -> Div {
    div()
        .px_4()
        .py_4()
        .flex()
        .justify_between()
        .items_center()
        .child(div().text_color(rgb(palette.text)).text_size(px(22.)).child(title))
        .child(div().text_color(rgb(palette.muted)).text_size(px(20.)).child(action))
}

fn text_block(palette: Palette, title: &'static str, subtitle: &'static str) -> Div {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_color(rgb(palette.text)).text_size(px(16.)).child(title))
        .when(!subtitle.is_empty(), |block| {
            block.child(div().text_color(rgb(palette.muted)).text_size(px(14.)).child(subtitle))
        })
}

fn avatar(palette: Palette, initial: &'static str, size: f32) -> Div {
    div()
        .size(px(size))
        .rounded_full()
        .bg(rgb(palette.teal))
        .flex()
        .items_center()
        .justify_center()
        .text_color(rgb(0xffffff))
        .text_size(px(18.))
        .child(initial)
}

fn status_ring(palette: Palette, glyph: &'static str) -> Div {
    div()
        .size(px(56.))
        .rounded_full()
        .bg(rgb(palette.accent))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .size(px(50.))
                .rounded_full()
                .bg(rgb(palette.panel))
                .flex()
                .items_center()
                .justify_center()
                .child(avatar(palette, glyph, 44.)),
        )
}

fn icon_tile(palette: Palette, glyph: &'static str) -> Div {
    div()
        .size(px(40.))
        .rounded_full()
        .bg(rgb(palette.field))
        .flex()
        .items_center()
        .justify_center()
        .text_color(rgb(palette.muted))
        .text_size(px(18.))
        .child(glyph)
}

fn section_label(palette: Palette, label: &'static str) -> Div {
    div().px_4().py_3().text_color(rgb(palette.accent)).text_size(px(13.)).child(label)
}

fn empty_state(palette: Palette, message: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .px_4()
        .py_6()
        .child(div().text_color(rgb(palette.muted)).text_size(px(14.)).child(message))
}

fn banner(palette: Palette, message: &'static str) -> Div {
    div()
        .px_4()
        .py_3()
        .bg(rgb(palette.field))
        .text_color(rgb(palette.muted))
        .text_size(px(13.))
        .child(message)
}

fn divider(palette: Palette) -> Div {
    div().px_4().child(div().h(px(1.)).w_full().bg(rgb(palette.divider)))
}

fn search_field(palette: Palette, placeholder: &'static str) -> Div {
    div().px_4().pb_3().child(
        div()
            .h(px(40.))
            .rounded_lg()
            .px_4()
            .flex()
            .items_center()
            .gap_3()
            .bg(rgb(palette.field))
            .child(div().text_color(rgb(palette.muted)).text_size(px(16.)).child("⌕"))
            .child(div().text_color(rgb(palette.muted)).text_size(px(15.)).child(placeholder)),
    )
}

fn chips(palette: Palette, labels: &[&'static str]) -> Div {
    div().flex().gap_2().px_4().pb_3().children(labels.iter().enumerate().map(|(index, label)| {
        let active = index == 0;
        div()
            .px_3()
            .py_2()
            .rounded_full()
            .bg(rgb(if active { palette.bubble_out } else { palette.field }))
            .text_color(rgb(if active { palette.accent } else { palette.muted }))
            .text_size(px(14.))
            .child(*label)
    }))
}

fn radio_row(palette: Palette, label: &'static str, selected: bool) -> Div {
    div()
        .flex()
        .items_center()
        .gap_3()
        .px_4()
        .py_3()
        .w_full()
        .child(radio(palette, selected))
        .child(div().text_color(rgb(palette.text)).text_size(px(16.)).child(label))
}

fn radio(palette: Palette, selected: bool) -> Div {
    div()
        .size(px(20.))
        .rounded_full()
        .bg(rgb(if selected { palette.accent } else { palette.muted }))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div().size(px(if selected { 8. } else { 16. })).rounded_full().bg(rgb(if selected {
                0xffffff
            } else {
                palette.panel
            })),
        )
}

fn bubble(palette: Palette, text: &'static str, outgoing: bool) -> Div {
    div().flex().w_full().when(outgoing, |row| row.justify_end()).child(
        div()
            .max_w(px(320.))
            .px_3()
            .py_2()
            .rounded_lg()
            .bg(rgb(if outgoing { palette.bubble_out } else { palette.bubble_in }))
            .text_color(rgb(palette.text))
            .text_size(px(14.))
            .child(text),
    )
}

fn media_row(palette: Palette) -> Div {
    div().flex().gap_2().children((0..3).map(|_| {
        div()
            .flex_1()
            .h(px(132.))
            .rounded_lg()
            .bg(rgb(palette.field))
            .flex()
            .items_center()
            .justify_center()
            .text_color(rgb(palette.muted))
            .text_size(px(24.))
            .child("▣")
    }))
}

fn keypad(palette: Palette) -> Div {
    let keys = [["1", "2", "3"], ["4", "5", "6"], ["7", "8", "9"], ["", "0", "⌫"]];
    div().flex().flex_col().items_center().gap_3().py_4().children(keys.into_iter().map(
        |row_keys| {
            div().flex().gap_5().children(row_keys.into_iter().map(|key| {
                div()
                    .size(px(64.))
                    .rounded_full()
                    .when(!key.is_empty(), |cell| cell.bg(rgb(palette.field)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(palette.text))
                    .text_size(px(22.))
                    .child(key)
            }))
        },
    ))
}

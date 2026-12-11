//! Stateless GPUI slicing of the WhatsApp native secondary surfaces.
//!
//! The parent entity owns all state (`Surface`, dark mode) and wires clicks
//! through [`navigation`]; every function here only builds elements for one
//! frame, following the GPUI entity/element split. Rows that would come from
//! the store render as empty states, never invented contacts or messages.
//!
//! This module is the generic stand-in, not the destination. Most
//! surfaces already have a deep module the shell routes to directly
//! (status, channels, communities, calls, search, the media gallery,
//! deep settings), and [`Surface::deep_route`] names, per surface,
//! where the real page stands so a shell door never has to guess.
//! [`render`] keeps painting every variant so no caller breaks while
//! doors move over, but a surface whose route is not
//! [`DeepRoute::GenericOnly`] is painted here only until its door
//! calls the deep entry instead. [`Surface::Lock`] is the
//! unlock screen: its rotary PIN dial stands in
//! [`crate::app_lock`], and the app lock setup page in deep
//! settings is a different page that must not stand in
//! for it.
//!
//! Colors come from [`crate::theme::Theme`] tokens, glyphs from the
//! [`crate::icons`] facade (filled when selected, outline at rest), and
//! strings from [`crate::i18n`] wherever the core catalog subset carries
//! the key. The public API carries no locale yet, so lookups resolve at
//! [`Locale::En`], the catalog source locale, until the shell passes one;
//! the remaining literals are strings with no key in that subset yet, kept
//! verbatim rather than re-translated here.

use gpui::{div, prelude::*, px, Context, Div, FontWeight};

use crate::i18n::{t, Locale};
use crate::icons::{self, Icon};
use crate::settings_deep::SettingsPage;
use crate::theme::{Color, Scheme, Theme};

/// Locale the shell API resolves strings at today (module note).
const LOCALE: Locale = Locale::En;

/// Catalog lookup at [`LOCALE`]; keys are literals at every call site.
fn tr(key: &'static str) -> &'static str {
    t(key, LOCALE)
}

/// Where a surface's real page stands, for a shell door
/// deciding what to paint. The generic [`render`] in this
/// module paints every [`Surface`] so existing callers keep
/// compiling, but only [`DeepRoute::GenericOnly`] means the
/// generic slicing is still the page; every other route
/// names the deep entry the door should call instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeepRoute {
    /// A deep settings page, painted through
    /// `settings_deep::render_page` (or its named doors
    /// `render_theme_picker`, `render_custom_theme` and
    /// `render_app_lock_setup`) from the caller's standing
    /// `SettingsDeepState`. The generic body here is a
    /// stand-in with no state and no taps.
    Settings(SettingsPage),
    /// The media location picker, painted through
    /// `media::render_location` from a caller-owned
    /// `LocationState`. It needs that state and a media
    /// action handler, which is why the stateless generic
    /// [`render`] cannot delegate to it itself.
    LocationPicker,
    /// A deep module of its own (status, channels,
    /// communities, calls, search, the media gallery, the
    /// archived page inside search) that the shell already
    /// routes to with real state. The generic body here is
    /// unreachable from a correct door.
    ShellDeep,
    /// The unlock screen, painted through
    /// `app_lock::render_gate` from the caller's standing
    /// `GateState`. It takes the whole window, never the
    /// panel, and the generic body here is only the
    /// stateless stand-in.
    AppLock,
    /// No deep page stands yet; the generic slicing in
    /// this module is the page, honestly. No surface
    /// stands here today; a new one must name its route
    /// or admit this.
    GenericOnly,
}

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

    /// Rail and header glyph for this surface, from the icon facade.
    const fn icon(self) -> Icon {
        match self {
            Self::Status => Icon::Status,
            Self::Channels => Icon::Channel,
            Self::Communities => Icon::Communities,
            Self::Calls => Icon::Phone,
            Self::Settings => Icon::Settings,
            Self::Theme => Icon::Eye,
            Self::Lock => Icon::Lock,
            Self::Location => Icon::LocationOn,
            Self::Media => Icon::Image,
            Self::Search => Icon::Search,
            Self::Archived => Icon::Archive,
            Self::About => Icon::Info,
        }
    }

    /// Catalog key for the panel title, where the central catalog carries
    /// one; `None` falls back to the English [`Surface::title`].
    const fn title_key(self) -> Option<&'static str> {
        match self {
            Self::Status => Some("updates.title"),
            Self::Channels => Some("nav.channels"),
            Self::Communities => Some("communities.title"),
            Self::Calls => Some("nav.calls"),
            Self::Settings => Some("nav.settings"),
            Self::Theme => Some("appearance.theme"),
            Self::Lock | Self::Media => None,
            Self::Location => Some("attach.location"),
            Self::Search => Some("profile.search"),
            Self::Archived => Some("nav.archived"),
            Self::About => Some("settings.about"),
        }
    }

    /// Panel title in the active locale.
    fn localized_title(self) -> &'static str {
        match self.title_key() {
            Some(key) => tr(key),
            None => self.title(),
        }
    }

    /// Rail surfaces; the rest are reached from inside another
    /// surface. The native rail carries Calls, Updates,
    /// Channels and Communities as its surface stops, with no
    /// Settings gear: search and archived live inside the
    /// chat list, never as rail stops of their own.
    #[must_use]
    pub const fn is_primary(self) -> bool {
        matches!(self, Self::Calls | Self::Status | Self::Channels | Self::Communities)
    }

    /// Where this surface's real page stands; see
    /// [`DeepRoute`]. The mapping is the contract a shell
    /// door routes by, so it is total over [`Surface::ALL`]
    /// and pinned by test: a new surface cannot land
    /// without naming its deep home or admitting it has
    /// none.
    ///
    /// Two entries deserve their reasons. `About` routes
    /// to the deep Help page because the native client has
    /// no standalone about page; the version and project
    /// rows stand on Help. `Lock` routes to the app lock
    /// gate on purpose: it is the unlock screen a locked
    /// window shows, while `SettingsPage::AppLockSetup`
    /// arms and changes the code, so routing lock-now to
    /// setup would paint the enable switch where the code
    /// prompt belongs. Setup is reached from inside
    /// settings, the native door, never from the lock
    /// surface.
    #[must_use]
    pub const fn deep_route(self) -> DeepRoute {
        match self {
            Self::Status
            | Self::Channels
            | Self::Communities
            | Self::Calls
            | Self::Media
            | Self::Search
            | Self::Archived => DeepRoute::ShellDeep,
            Self::Settings => DeepRoute::Settings(SettingsPage::Root),
            Self::Theme => DeepRoute::Settings(SettingsPage::ThemePicker),
            Self::About => DeepRoute::Settings(SettingsPage::Help),
            Self::Location => DeepRoute::LocationPicker,
            Self::Lock => DeepRoute::AppLock,
        }
    }
}

/// Render one surface as a 440pt panel, the native list width. The caller
/// places it as the left panel or as a push drawer; this module never owns
/// layout beyond the panel itself.
///
/// Generic stand-in: this paints every variant so a caller that
/// still routes here keeps compiling, but only a
/// [`DeepRoute::GenericOnly`] surface (none today) is
/// honestly this module's page. For every other surface the
/// body below is stateless and tapless where the deep page is
/// neither, and the door belongs on the entry
/// [`Surface::deep_route`] names. This function cannot delegate
/// on its own: the deep entries need a `Context`, an action
/// handler and caller-owned state, none of which a
/// `(Surface, dark)` call carries.
#[must_use]
pub fn render(surface: Surface, dark: bool) -> Div {
    let theme = Theme::for_scheme(if dark { Scheme::Dark } else { Scheme::Light });
    let body = match surface {
        Surface::Status => status(theme),
        Surface::Channels => channels(theme),
        Surface::Communities => communities(theme),
        Surface::Calls => calls(theme),
        Surface::Settings => settings(theme),
        Surface::Theme => theme_surface(theme, dark),
        Surface::Lock => lock(theme),
        Surface::Location => location(theme),
        Surface::Media => media(theme),
        Surface::Search => search(theme),
        Surface::Archived => archived(theme),
        Surface::About => about(theme),
    };
    div()
        .w(px(theme.layout.chat_list))
        .h_full()
        .flex()
        .flex_col()
        .bg(theme.colors.bg_panel.gpui())
        .child(header(theme, surface.localized_title()))
        .child(body)
}

/// The 64pt rail's surface seats, in the native order
/// (Calls, Updates, Channels, Communities). The shell rail
/// is the authority and also paints the Chats and Meta AI
/// stops, the lower update and bug-center entries and the
/// profile avatar, none of which is a [`Surface`]; this
/// slicing carries only the surface seats, in the same
/// anatomy: a 40 pt seat, the selected disc behind the
/// icon, the secondary ink at rest and the primary ink
/// while selected. Clicks mutate the parent entity through
/// `on_select` and notify, so selection state stays in
/// exactly one place.
pub fn navigation<T: 'static>(
    active: Surface,
    dark: bool,
    cx: &mut Context<T>,
    on_select: impl Fn(&mut T, Surface) + Clone + 'static,
) -> Div {
    let theme = Theme::for_scheme(if dark { Scheme::Dark } else { Scheme::Light });
    // The selected disc: the rail rung stepped toward the
    // ink, the shell rail's fill.
    let disc = if dark {
        theme.colors.bg_app.mix(Color::opaque(0xff_ffff), 0.10)
    } else {
        theme.colors.bg_app.mix(Color::opaque(0xc2_bdb8), 0.15)
    };
    let seat = |surface: Surface, cx: &mut Context<T>| {
        let on_select = on_select.clone();
        let selected = surface == active;
        div()
            .size(px(40.0))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .when(selected, |item| item.bg(disc.gpui()))
            .hover(|style| {
                style.bg(if selected {
                    disc.mix(Color::opaque(0xff_ffff), 0.12).gpui()
                } else {
                    theme.colors.bg_panel_alt.gpui()
                })
            })
            .child(icons::element(
                surface.icon(),
                icons::SIZE_TAB,
                if selected { theme.colors.text_primary } else { theme.colors.text_secondary },
                selected,
            ))
            .id(surface.id())
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| {
                on_select(view, surface);
                cx.notify();
            }))
    };
    let items: Vec<_> = [Surface::Calls, Surface::Status, Surface::Channels, Surface::Communities]
        .into_iter()
        .map(|surface| seat(surface, cx))
        .collect();
    div()
        .w(px(theme.layout.rail))
        .h_full()
        .flex_none()
        .flex()
        .flex_col()
        .items_center()
        .py(px(theme.spacing.s2))
        .gap(px(theme.spacing.s1))
        .bg(theme.colors.bg_app.gpui())
        .children(items)
}

// ---------------------------------------------------------------------------
// Surfaces
// ---------------------------------------------------------------------------

fn status(theme: Theme) -> Div {
    column(vec![
        div()
            .h(px(64.))
            .flex()
            .items_center()
            .gap(px(theme.spacing.s3))
            .px(px(theme.spacing.s4))
            .w_full()
            .child(status_ring(theme))
            .child(text_block(theme, tr("updates.my_status"), tr("updates.add_prompt"))),
        section_label(theme, tr("updates.recent")),
        empty_state(theme, tr("updates.empty")),
        section_label(theme, "Muted"),
        empty_state(theme, "Muted status updates appear here"),
        divider(theme),
        row(theme, &Row::icon(Icon::Lock, tr("updates.status_privacy"), "My contacts")),
    ])
}

fn channels(theme: Theme) -> Div {
    column(vec![
        search_field(theme, tr("channels.search_hint")),
        section_label(theme, "Channels you follow"),
        empty_state(theme, tr("channels.empty_caption")),
        divider(theme),
        row(theme, &Row::disc(Icon::Search, "Find channels", "Browse channels to follow")),
        row(
            theme,
            &Row::accent_disc(Icon::Plus, tr("channels.create"), "Reach followers with updates"),
        ),
    ])
}

fn communities(theme: Theme) -> Div {
    column(vec![
        row(
            theme,
            &Row::accent_disc(
                Icon::Plus,
                tr("community.new"),
                "Bring members together in topic-based groups",
            ),
        ),
        divider(theme),
        section_label(theme, "Your communities"),
        empty_state(theme, tr("communities.empty_title")),
    ])
}

fn calls(theme: Theme) -> Div {
    column(vec![
        row(theme, &Row::disc(Icon::Link, "Create call link", "Share a link for your call")),
        section_label(theme, tr("calls.recent")),
        empty_state(theme, tr("calls.empty_hint")),
    ])
}

fn settings(theme: Theme) -> Div {
    column(vec![
        search_field(theme, tr("settings.panel_search")),
        div()
            .flex()
            .items_center()
            .gap(px(theme.spacing.s4))
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s3))
            .w_full()
            .child(crate::avatar::element(theme, "", crate::avatar::AvatarKind::Own, None, 56.))
            .child(text_block(
                theme,
                tr("settings.panel_profile"),
                "Name, about and profile photo",
            )),
        divider(theme),
        rows(
            theme,
            &[
                Row::icon(Icon::Key, tr("nav.account"), "Security notifications, account info"),
                Row::icon(
                    Icon::Shield,
                    tr("settings.privacy"),
                    "Blocked contacts, disappearing messages",
                ),
                Row::icon(Icon::ChatLines, tr("settings.chats"), "Theme, wallpaper, chat settings"),
                Row::icon(Icon::Bell, tr("settings.notifications"), "Message notifications"),
                Row::icon(Icon::Keyboard, tr("settings.panel_shortcuts"), "Quick actions"),
                Row::icon(
                    Icon::Help,
                    tr("settings.panel_help"),
                    "Help centre, contact us, privacy policy",
                ),
            ],
        ),
        section_label(theme, "whatNext"),
        rows(
            theme,
            &[
                Row::icon(Icon::Eye, "Appearance", "Light, dark or system theme"),
                Row::icon(Icon::Lock, "App lock", "Require authentication to open"),
                Row::icon(Icon::Info, tr("settings.about"), "Version and licences"),
            ],
        ),
    ])
}

fn theme_surface(theme: Theme, dark: bool) -> Div {
    column(vec![
        div().px_4().py_3().child(
            div()
                .rounded(px(theme.radius.panel))
                .px_4()
                .py_4()
                .flex()
                .flex_col()
                .gap_2()
                .bg(theme.colors.bg_chat.gpui())
                .child(bubble(theme, "How does this theme look?", false))
                .child(bubble(theme, "Exactly like native.", true)),
        ),
        section_label(theme, tr("appearance.theme")),
        radio_row(theme, "System default", false),
        radio_row(theme, "Light", !dark),
        radio_row(theme, "Dark", dark),
        divider(theme),
        row(theme, &Row::icon(Icon::Image, "Chat wallpaper", "Set a wallpaper for chats")),
    ])
}

fn lock(theme: Theme) -> Div {
    let dots: Vec<Div> =
        (0..4).map(|_| div().size(px(14.)).rounded_full().bg(theme.colors.border.gpui())).collect();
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
                    .bg(theme.colors.bg_search.gpui())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icons::element_resting(
                        Icon::Lock,
                        icons::SIZE_DISPLAY,
                        theme.colors.accent,
                    )),
            )
            .child(
                div()
                    .text_color(theme.colors.text_primary.gpui())
                    .text_size(px(theme.type_scale.dialog_title))
                    .child("Enter your PIN"),
            )
            .child(
                div()
                    .text_color(theme.colors.text_secondary.gpui())
                    .text_size(px(theme.type_scale.body2))
                    .child("whatNext is locked"),
            )
            .child(div().flex().items_center().gap_3().py_3().children(dots)),
        keypad(theme),
    ])
}

fn location(theme: Theme) -> Div {
    column(vec![
        div().px_4().py_3().child(
            div()
                .h(px(180.))
                .rounded(px(theme.radius.panel))
                .bg(theme.colors.bg_chat.gpui())
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .child(icons::element_resting(
                    Icon::LocationOn,
                    icons::SIZE_DISPLAY,
                    theme.colors.accent,
                ))
                .child(
                    div()
                        .text_color(theme.colors.text_secondary.gpui())
                        .text_size(px(theme.type_scale.body2))
                        .child("Map preview"),
                ),
        ),
        rows(
            theme,
            &[
                Row::disc(
                    Icon::LocationOn,
                    "Send your current location",
                    "Accurate to a few metres",
                ),
                Row::disc(Icon::Share, "Share live location", "Share for a set period"),
            ],
        ),
        section_label(theme, "Nearby places"),
        empty_state(theme, "Nearby places appear here"),
    ])
}

fn media(theme: Theme) -> Div {
    column(vec![
        chips(theme, &["Photos", "Videos", "Documents", "Links"]),
        div()
            .flex()
            .flex_col()
            .gap(px(theme.spacing.s1))
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s3))
            .child(media_row(theme))
            .child(media_row(theme)),
        empty_state(theme, "Media from this chat appears here"),
    ])
}

fn search(theme: Theme) -> Div {
    column(vec![
        search_field(theme, tr("profile.search")),
        chips(
            theme,
            &[
                tr("chats.filter_all"),
                tr("chats.filter_unread"),
                tr("chats.filter_groups"),
                tr("chats.filter_channels"),
            ],
        ),
        section_label(theme, "Recent searches"),
        empty_state(theme, "Your recent searches appear here"),
    ])
}

fn archived(theme: Theme) -> Div {
    column(vec![
        banner(theme, tr("chats.archived_explainer")),
        empty_state(theme, "No archived chats"),
    ])
}

fn about(theme: Theme) -> Div {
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
                    .bg(theme.colors.accent.gpui())
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(theme.colors.on_accent.gpui())
                    .text_size(px(32.))
                    .child("W"),
            )
            .child(
                div()
                    .text_color(theme.colors.text_primary.gpui())
                    .text_size(px(theme.type_scale.heading))
                    .child("whatNext"),
            )
            .child(
                div()
                    .text_color(theme.colors.text_secondary.gpui())
                    .text_size(px(theme.type_scale.body2))
                    .child("A native WhatsApp client, written in Rust"),
            ),
        divider(theme),
        rows(
            theme,
            &[
                Row::icon(Icon::Document, "Terms and privacy policy", ""),
                Row::icon(Icon::Info, "Licences", "Open source licences"),
                Row::icon(Icon::Help, tr("help_page.help_center"), "Help centre and contact"),
            ],
        ),
    ])
}

// ---------------------------------------------------------------------------
// Components
// ---------------------------------------------------------------------------

/// How a row's mark stands: plain on the shared icon seat
/// (settings and info rows), on a neutral disc (call link,
/// location), or on the accent disc (create doors).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Seat {
    Plain,
    Disc,
    AccentDisc,
}

#[derive(Clone, Copy)]
struct Row {
    icon: Icon,
    title: &'static str,
    subtitle: &'static str,
    seat: Seat,
}

impl Row {
    const fn icon(icon: Icon, title: &'static str, subtitle: &'static str) -> Self {
        Self { icon, title, subtitle, seat: Seat::Plain }
    }

    const fn disc(icon: Icon, title: &'static str, subtitle: &'static str) -> Self {
        Self { icon, title, subtitle, seat: Seat::Disc }
    }

    const fn accent_disc(icon: Icon, title: &'static str, subtitle: &'static str) -> Self {
        Self { icon, title, subtitle, seat: Seat::AccentDisc }
    }
}

fn column(children: Vec<Div>) -> Div {
    div().flex_1().flex().flex_col().children(children)
}

fn rows(theme: Theme, rows: &[Row]) -> Div {
    div().flex().flex_col().children(rows.iter().map(|item| row(theme, item)))
}

fn row(theme: Theme, item: &Row) -> Div {
    // The settings root rhythm: a 56 pt row, the plain seat
    // at the panel inset with the text column 56 pt in. A
    // disc row keeps the list axis instead: 40 pt disc, the
    // text 68 pt in.
    let gap = if item.seat == Seat::Plain { theme.spacing.s4 } else { theme.spacing.s3 };
    div()
        .min_h(px(56.))
        .flex()
        .items_center()
        .gap(px(gap))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s1_5))
        .w_full()
        .child(icon_seat(theme, item))
        .child(text_block(theme, item.title, item.subtitle))
}

fn header(theme: Theme, title: &'static str) -> Div {
    // The panel header every deep module paints: 64 pt,
    // semibold heading at the inset, the kebab in its 40 pt
    // disc at the right edge.
    div()
        .h(px(theme.layout.header))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s1))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .truncate()
                .text_color(theme.colors.text_primary.gpui())
                .text_size(px(theme.type_scale.heading))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            div()
                .size(px(40.))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element_resting(
                    Icon::MoreVert,
                    icons::SIZE_MENU,
                    theme.colors.text_secondary,
                )),
        )
}

fn text_block(theme: Theme, title: &'static str, subtitle: &'static str) -> Div {
    div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.half))
        .child(
            div()
                .overflow_hidden()
                .truncate()
                .text_color(theme.colors.text_primary.gpui())
                .text_size(px(theme.type_scale.body))
                .line_height(px(theme.type_scale.leading_body))
                .child(title),
        )
        .when(!subtitle.is_empty(), |block| {
            block.child(
                div()
                    .overflow_hidden()
                    .truncate()
                    .text_color(theme.colors.text_secondary.gpui())
                    .text_size(px(theme.type_scale.body2))
                    .line_height(px(theme.type_scale.leading_body2))
                    .child(subtitle),
            )
        })
}

/// My Status avatar at the feed measure: the 49 pt own
/// avatar with the add badge riding its lower right (a
/// near-white disc, dark plus, ringed in the panel color,
/// the status module's measured badge), never a green disc
/// with a plus for a face.
fn status_ring(theme: Theme) -> Div {
    div()
        .relative()
        .flex_none()
        .child(crate::avatar::element(
            theme,
            "",
            crate::avatar::AvatarKind::Own,
            None,
            theme.layout.avatar_list + 6.0,
        ))
        .child(
            div()
                .absolute()
                .right(px(-2.))
                .bottom(px(-2.))
                .size(px(20.))
                .rounded_full()
                .bg(theme.colors.bg_panel.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .size(px(17.))
                        .rounded_full()
                        .bg(Color::opaque(0xfa_fafa).gpui())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icons::element_resting(
                            Icon::Plus,
                            icons::SIZE_BADGE,
                            Color::opaque(0x12_1212),
                        )),
                ),
        )
}

fn icon_seat(theme: Theme, item: &Row) -> Div {
    match item.seat {
        Seat::Plain => div().w(px(24.)).flex_none().flex().justify_center().child(
            icons::element_resting(item.icon, icons::SIZE_MENU, theme.colors.text_secondary),
        ),
        Seat::Disc | Seat::AccentDisc => {
            let accent = item.seat == Seat::AccentDisc;
            div()
                .size(px(40.))
                .flex_none()
                .rounded_full()
                .bg(if accent { theme.colors.accent } else { theme.colors.bg_search }.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element_resting(
                    item.icon,
                    icons::SIZE_MENU,
                    if accent { theme.colors.on_accent } else { theme.colors.text_secondary },
                ))
        }
    }
}

fn section_label(theme: Theme, label: &'static str) -> Div {
    // The grouped-list section line (ui-kit `section_label`):
    // semibold at the caption step in the secondary tone,
    // never accent green at an off-ladder size.
    div()
        .px(px(theme.spacing.s4))
        .pt(px(theme.spacing.s4))
        .pb(px(theme.spacing.s2))
        .text_color(theme.colors.text_secondary.gpui())
        .text_size(px(theme.type_scale.caption))
        .font_weight(FontWeight::SEMIBOLD)
        .child(label)
}

fn empty_state(theme: Theme, message: &'static str) -> Div {
    div().flex().flex_col().items_center().gap_2().px_4().py_6().child(
        div()
            .text_color(theme.colors.text_secondary.gpui())
            .text_size(px(theme.type_scale.body2))
            .child(message),
    )
}

fn banner(theme: Theme, message: &'static str) -> Div {
    div()
        .px_4()
        .py_3()
        .bg(theme.colors.bg_search.gpui())
        .text_color(theme.colors.text_secondary.gpui())
        .text_size(px(theme.type_scale.body2))
        .line_height(px(theme.type_scale.leading_body2))
        .child(message)
}

fn divider(theme: Theme) -> Div {
    div().px_4().child(div().h(px(1.)).w_full().bg(theme.colors.border.gpui()))
}

fn search_field(theme: Theme, placeholder: &'static str) -> Div {
    // The one search pill (ui-kit `search_pill`): 40 pt,
    // fully round, glyph at menu size in the faint tone,
    // the 15 pt hint starting 48 pt in.
    div().px(px(theme.spacing.s4)).pb(px(theme.spacing.s3)).child(
        div()
            .h(px(theme.layout.search_pill))
            .rounded_full()
            .px(px(theme.spacing.s4))
            .flex()
            .items_center()
            .gap(px(theme.spacing.s3))
            .bg(theme.colors.bg_search.gpui())
            .child(icons::element_resting(Icon::Search, icons::SIZE_MENU, theme.colors.text_faint))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .truncate()
                    .text_color(theme.colors.text_secondary.gpui())
                    .text_size(px(theme.type_scale.dialog_body))
                    .child(placeholder),
            ),
    )
}

fn chips(theme: Theme, labels: &[&'static str]) -> Div {
    // The filter chip (ui-kit `chip`): 28 pt tall, medium
    // label, the resting chip transparent over the panel
    // and read through its inset ring, the selected chip
    // on the chip tone. The row wraps instead of clipping
    // the last chip at the panel edge.
    div()
        .flex()
        .flex_wrap()
        .gap(px(theme.spacing.s2))
        .px(px(theme.spacing.s4))
        .pb(px(theme.spacing.s3))
        .children(labels.iter().enumerate().map(|(index, label)| {
            let active = index == 0;
            div()
                .h(px(theme.layout.chip_h))
                .flex_none()
                .px(px(theme.spacing.s3))
                .rounded_full()
                .flex()
                .items_center()
                .bg(if active { theme.colors.chip_active } else { theme.colors.bg_panel }.gpui())
                .border_1()
                .border_color(theme.chip_ring().gpui())
                .text_color(
                    if active { theme.colors.accent } else { theme.colors.text_secondary }.gpui(),
                )
                .text_size(px(theme.type_scale.body2))
                .font_weight(FontWeight::MEDIUM)
                .child(*label)
        }))
}

fn radio_row(theme: Theme, label: &'static str, selected: bool) -> Div {
    div()
        .min_h(px(52.))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .px(px(theme.spacing.s4))
        .w_full()
        .child(radio(theme, selected))
        .child(
            div()
                .text_color(theme.colors.text_primary.gpui())
                .text_size(px(theme.type_scale.body))
                .child(label),
        )
}

fn radio(theme: Theme, selected: bool) -> Div {
    // The native radio: a 20 pt ring with a 2 pt stroke and
    // a 10 pt accent centre, never a filled disc.
    div()
        .size(px(theme.layout.radio))
        .flex_none()
        .rounded_full()
        .border_2()
        .border_color(if selected { theme.colors.accent } else { theme.colors.text_faint }.gpui())
        .flex()
        .items_center()
        .justify_center()
        .when(selected, |ring| {
            ring.child(
                div()
                    .size(px(theme.layout.radio_dot))
                    .rounded_full()
                    .bg(theme.colors.accent.gpui()),
            )
        })
}

fn bubble(theme: Theme, text: &'static str, outgoing: bool) -> Div {
    div().flex().w_full().when(outgoing, |row| row.justify_end()).child(
        div()
            .max_w(px(320.))
            .px(px(theme.spacing.s2))
            .py(px(theme.spacing.s1_5))
            .rounded(px(theme.radius.bubble))
            .shadow_sm()
            .bg(if outgoing { theme.colors.bubble_out } else { theme.colors.bubble_in }.gpui())
            .text_color(theme.colors.text_primary.gpui())
            .text_size(px(theme.type_scale.body))
            .line_height(px(theme.type_scale.leading_body))
            .child(text),
    )
}

fn media_row(theme: Theme) -> Div {
    // Grid tiles at the micro radius on the tile rung,
    // 4 pt gutters, the drawer gallery's anatomy.
    div().flex().gap(px(theme.spacing.s1)).children((0..3).map(|_| {
        div()
            .flex_1()
            .h(px(132.))
            .rounded(px(theme.radius.micro))
            .bg(theme.colors.bg_tile.gpui())
            .flex()
            .items_center()
            .justify_center()
            .child(icons::element_resting(
                Icon::Image,
                icons::SIZE_LARGE,
                theme.colors.text_secondary,
            ))
    }))
}

fn keypad(theme: Theme) -> Div {
    // Empty string is the blank cell; "back" is the backspace icon.
    let keys = [["1", "2", "3"], ["4", "5", "6"], ["7", "8", "9"], ["", "0", "back"]];
    div().flex().flex_col().items_center().gap_3().py_4().children(keys.into_iter().map(
        |row_keys| {
            div().flex().gap_5().children(row_keys.into_iter().map(|key| {
                let cell = div()
                    .size(px(64.))
                    .rounded_full()
                    .when(!key.is_empty(), |cell| cell.bg(theme.colors.bg_search.gpui()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(theme.colors.text_primary.gpui())
                    .text_size(px(theme.type_scale.heading));
                if key == "back" {
                    cell.child(icons::element_resting(
                        Icon::Backspace,
                        icons::SIZE_MENU,
                        theme.colors.text_primary,
                    ))
                } else {
                    cell.child(key)
                }
            }))
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rail_stops_are_the_native_surface_destinations() {
        let primary: Vec<Surface> =
            Surface::ALL.into_iter().filter(|surface| surface.is_primary()).collect();
        assert_eq!(
            primary,
            [Surface::Status, Surface::Channels, Surface::Communities, Surface::Calls]
        );
        // Settings has no rail gear, search and archived are
        // chat-list doors, and the drilled surfaces stay off
        // the rail too.
        for surface in [
            Surface::Settings,
            Surface::Search,
            Surface::Archived,
            Surface::Theme,
            Surface::Lock,
            Surface::Location,
            Surface::Media,
            Surface::About,
        ] {
            assert!(!surface.is_primary(), "{surface:?}");
        }
    }

    #[test]
    fn every_surface_names_its_deep_home() {
        // The routing contract, pinned whole: a surface that
        // gains or loses a deep page changes this table in
        // the same commit, never silently.
        let expected = [
            (Surface::Status, DeepRoute::ShellDeep),
            (Surface::Channels, DeepRoute::ShellDeep),
            (Surface::Communities, DeepRoute::ShellDeep),
            (Surface::Calls, DeepRoute::ShellDeep),
            (Surface::Settings, DeepRoute::Settings(SettingsPage::Root)),
            (Surface::Theme, DeepRoute::Settings(SettingsPage::ThemePicker)),
            (Surface::Lock, DeepRoute::AppLock),
            (Surface::Location, DeepRoute::LocationPicker),
            (Surface::Media, DeepRoute::ShellDeep),
            (Surface::Search, DeepRoute::ShellDeep),
            (Surface::Archived, DeepRoute::ShellDeep),
            (Surface::About, DeepRoute::Settings(SettingsPage::Help)),
        ];
        assert_eq!(expected.len(), Surface::ALL.len());
        for (surface, route) in expected {
            assert_eq!(surface.deep_route(), route, "{surface:?}");
        }
        // No surface is still honestly generic, and app
        // lock setup is a different page from the unlock
        // screen: no surface routes to it.
        let generic: Vec<Surface> = Surface::ALL
            .into_iter()
            .filter(|surface| surface.deep_route() == DeepRoute::GenericOnly)
            .collect();
        assert!(generic.is_empty(), "{generic:?}");
        for surface in Surface::ALL {
            assert_ne!(
                surface.deep_route(),
                DeepRoute::Settings(SettingsPage::AppLockSetup),
                "{surface:?} must not stand setup in for another page"
            );
        }
    }
}

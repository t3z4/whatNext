//! Per-destination empty states for the content pane, plus the
//! end-to-end encryption footers (NUI-9, reworked after the
//! second critique pass).
//!
//! The native Windows client gives every rail destination its
//! own right-side empty state instead of one generic placeholder:
//! Chats carries a row of shortcut circles, Calls three large
//! tiles, Status a pictogram with two shortcut circles,
//! Channels a pictogram with a Create circle, and
//! Communities a pictogram with no actions.
//! The Chats circles are Send document, Add contact and Invite
//! friends; the native fourth circle (Ask Meta AI) follows
//! the Meta AI entry work. Invite friends copies the account's
//! own click-to-chat link (`https://wa.me/<own number>`, built
//! from the adopted own-profile JID) to the clipboard and says
//! so in a notice: that is the invite artifact this app can
//! really issue, so the circle is wired, never dead.
//!
//! The Status, Channels and Communities destination
//! pictograms are WhatsApp's own filled WDS glyphs (the
//! status ring, the channel bubble, the communities trio)
//! painted bare in the native measured grey #454545, with no
//! disc behind them: the owner's native screenshots show
//! exactly those plain grey marks, so generated green
//! illustrations there are a mismatch, not a style choice
//! (owner correction 9 Dec 2026). The Lists intro carries
//! WhatsApp Web's own illustration artwork. Surfaces
//! WhatsApp has no empty state for (the bug center, labels,
//! starred, filters, calls history)
//! carry generated raster illustrations in the same WhatsApp
//! language instead (owner order 9 Dec 2026): pale mint and
//! cream shapes, WhatsApp green fills, dark ink outlines, bare
//! on the surface with no glyph disc. One anatomy everywhere:
//! illustration, title, caption, then the surface's action.
//!
//! Encryption footers come in two native shapes. The list
//! panels (Chats, Calls) carry the line at the foot of the
//! panel with the encryption phrase in the accent green. The
//! right pane carries it only on Calls and Communities, in
//! plain secondary grey with no accent, painted on the pane's
//! own background so no darker band crosses it. Chats, Status
//! and Channels right panes have no footer at all.

use crate::state::{App, NewChatStep, Screen};

/// The composed list-panel empty state by locale keys: the
/// one-line call every panel uses, so the anatomy
/// (illustration, title, caption) cannot drift between
/// surfaces. The icon names the subject; the illustration
/// for that subject is painted instead of a glyph disc.
pub(crate) fn composed(
    ui: &mut egui::Ui,
    t: Tokens,
    icon: crate::icons::Icon,
    title_key: &str,
    caption_key: &str,
) {
    illustrated(
        ui,
        t,
        pictogram_for(icon),
        &crate::i18n::t(title_key),
        &crate::i18n::t(caption_key),
    );
}

/// `composed` with already-localized strings, for the
/// call sites that build their title from a filter name.
pub(crate) fn composed_icon(
    ui: &mut egui::Ui,
    t: Tokens,
    icon: crate::icons::Icon,
    title: &str,
    caption: &str,
) {
    illustrated(ui, t, pictogram_for(icon), title, caption);
}

/// The illustration for one empty-state subject.
fn pictogram_for(icon: crate::icons::Icon) -> Pictogram {
    use crate::icons::Icon;
    match icon {
        Icon::BugReport => Pictogram::Bug,
        Icon::Search => Pictogram::Search,
        Icon::Star => Pictogram::Star,
        Icon::Archive => Pictogram::Archive,
        Icon::Group => Pictogram::Group,
        Icon::Communities => Pictogram::Communities,
        Icon::Shield | Icon::Lock | Icon::Block => Pictogram::Lock,
        Icon::Label => Pictogram::Label,
        Icon::Person | Icon::AccountCircle => Pictogram::Person,
        Icon::Phone | Icon::AddCall | Icon::CallMissed => Pictogram::Call,
        Icon::Image | Icon::PhotoCamera | Icon::Video => Pictogram::Media,
        Icon::Status => Pictogram::Status,
        Icon::Channel | Icon::Megaphone => Pictogram::Channels,
        _ => Pictogram::Chat,
    }
}

/// Scales a pictogram down to the surface it stands on,
/// keeping its aspect: the wide illustrations (the Lists
/// intro at 240 pt, the generated set at 168 pt) otherwise
/// clip at both edges inside a narrow picker or a
/// single-pane panel, where the title under them already
/// wraps to the surface.
fn fit_pictogram(size: Vec2, available_width: f32) -> Vec2 {
    let cap = (available_width - 32.0).max(0.0);
    if size.x <= cap || size.x <= 0.0 {
        size
    } else {
        size * (cap / size.x)
    }
}

/// The one empty-state anatomy: the illustration bare and
/// centred, the title under it, then the caption. The
/// surface's action, when it has one, follows below.
pub(crate) fn illustrated(
    ui: &mut egui::Ui,
    t: Tokens,
    pictogram: Pictogram,
    title: &str,
    caption: &str,
) {
    ui.add_space(crate::theme::SP_4);
    ui.vertical_centered(|ui| {
        let size = fit_pictogram(pictogram.display_size(), ui.available_width());
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        paint_pictogram(ui, pictogram, rect);
        ui.add_space(crate::theme::SP_3);
        empty_label(ui, title, crate::theme::semibold(16.0), rgb(t.text_primary));
        if !caption.is_empty() {
            ui.add_space(crate::theme::SP_1);
            empty_label(ui, caption, FontId::proportional(14.0), rgb(t.text_secondary));
        }
    });
}

/// The inline form for pickers and menus, where the full
/// anatomy would outweigh the list: the same illustration
/// at half size over one centred line.
pub(crate) fn inline(ui: &mut egui::Ui, t: Tokens, pictogram: Pictogram, text: &str) {
    ui.add_space(crate::theme::SP_3);
    ui.vertical_centered(|ui| {
        let size = fit_pictogram(pictogram.display_size() * 0.55, ui.available_width());
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        paint_pictogram(ui, pictogram, rect);
        ui.add_space(crate::theme::SP_2);
        empty_label(ui, text, FontId::proportional(14.0), rgb(t.text_secondary));
    });
    ui.add_space(crate::theme::SP_3);
}

/// One centred empty-state line, wrapped to the surface.
fn empty_label(ui: &mut egui::Ui, text: &str, font: FontId, color: egui::Color32) {
    let width = (ui.available_width() - 32.0).clamp(0.0, 420.0);
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat { font_id: font, color, ..Default::default() },
    );
    job.wrap = egui::text::TextWrapping::from_wrap_mode_and_width(egui::TextWrapMode::Wrap, width);
    job.halign = egui::Align::Center;
    let galley = ui.painter().layout_job(job);
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), galley.size().y), Sense::hover());
    let pos = Pos2::new(rect.center().x - galley.rect.center().x, rect.top());
    ui.painter().galley(pos, galley, color);
}
use crate::theme::rgb;
use core::theme::{Rgb, Tokens};
use eframe::egui::{self, Align2, FontId, Pos2, Sense, Vec2};

/// One shortcut on an empty state. Every variant performs the
/// real action it names; there are no decorative buttons here.
#[derive(Clone, Copy)]
enum EmptyAction {
    /// Open the new-chat picker (Send document lands here too:
    /// a document is sent into a chat, so the picker is the
    /// first real step of that flow).
    NewChatPicker,
    /// Open the new-chat popup on its new-contact form.
    AddContact,
    /// Copy the account's own click-to-chat invite link.
    InviteFriends,
    /// Open the Calls panel's contact picker to start a call.
    StartCall,
    /// Open the Calls dial sheet: enter a number, check it
    /// against WhatsApp, and call the resolved contact.
    CallNumber,
    /// Open the call-link creation dialog.
    NewCallLink,
    /// Open the channel creation page.
    CreateChannel,
}

/// The bare pictogram a destination's empty state carries.
/// Status, Channels and Communities are the native filled
/// WDS glyphs in grey (see [`Pictogram::native_glyph`]),
/// never generated raster: WhatsApp has the originals and
/// shows them plain. Calls has none: its native pane is
/// the tiles alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pictogram {
    Status,
    Channels,
    Communities,
    /// The Communities panel's empty-state illustration:
    /// generated full composition in the WhatsApp language
    /// (the extracted crop clipped its own edges).
    CommunitiesIntro,
    /// The Lists intro popup's illustration: WhatsApp Web's
    /// WDSIllustrationWdsIllContactFilters artwork (240 x 120),
    /// rendered from the vendored WA Web bundle's own SVG paths
    /// at twice the display size, alpha where the artwork is
    /// bare. WAWebListsIntroPopup centres it over the title.
    ListsIntro,
    /// Generated WA-style illustrations for the surfaces
    /// WhatsApp has no empty state for (see module note).
    Bug,
    Search,
    Chat,
    Call,
    Star,
    Archive,
    Group,
    Lock,
    Label,
    Person,
    Catalog,
    Media,
}

impl Pictogram {
    /// The WhatsApp-original filled glyph for this pictogram,
    /// with the font-size factor that makes the glyph ink
    /// span the display rect's width (the WDS paths ink
    /// 20/24 of the em for Status and Channels, 22/24 for
    /// Communities), or None for the raster illustrations.
    fn native_glyph(self) -> Option<(crate::icons::Icon, f32)> {
        use crate::icons::Icon;
        match self {
            Self::Status => Some((Icon::Status, 24.0 / 20.0)),
            Self::Channels => Some((Icon::Channel, 24.0 / 20.0)),
            Self::Communities => Some((Icon::Communities, 24.0 / 22.0)),
            _ => None,
        }
    }

    /// The embedded raster for this pictogram, or None for
    /// the native-glyph pictograms, which carry no asset.
    fn bytes(self) -> Option<&'static [u8]> {
        Some(match self {
            Self::Status | Self::Channels | Self::Communities => return None,
            Self::CommunitiesIntro => {
                include_bytes!("../assets/empty-states/communities-intro.png")
            }
            Self::ListsIntro => include_bytes!("../assets/empty-states/lists-intro.png"),
            Self::Bug => include_bytes!("../assets/empty-states/bug.png"),
            Self::Search => include_bytes!("../assets/empty-states/search.png"),
            Self::Chat => include_bytes!("../assets/empty-states/chat.png"),
            Self::Call => include_bytes!("../assets/empty-states/call.png"),
            Self::Star => include_bytes!("../assets/empty-states/star.png"),
            Self::Archive => include_bytes!("../assets/empty-states/archive.png"),
            Self::Group => include_bytes!("../assets/empty-states/group.png"),
            Self::Lock => include_bytes!("../assets/empty-states/lock.png"),
            Self::Label => include_bytes!("../assets/empty-states/label.png"),
            Self::Person => include_bytes!("../assets/empty-states/person.png"),
            Self::Catalog => include_bytes!("../assets/empty-states/catalog.png"),
            Self::Media => include_bytes!("../assets/empty-states/media.png"),
        })
    }

    /// The texture name the decoded pictogram is cached under,
    /// or None for the native-glyph pictograms.
    fn name(self) -> Option<&'static str> {
        Some(match self {
            Self::Status | Self::Channels | Self::Communities => return None,
            Self::CommunitiesIntro => "empty-pictogram-communities-intro",
            Self::ListsIntro => "empty-pictogram-lists-intro",
            Self::Bug => "empty-illustration-bug",
            Self::Search => "empty-illustration-search",
            Self::Chat => "empty-illustration-chat",
            Self::Call => "empty-illustration-call",
            Self::Star => "empty-illustration-star",
            Self::Archive => "empty-illustration-archive",
            Self::Group => "empty-illustration-group",
            Self::Lock => "empty-illustration-lock",
            Self::Label => "empty-illustration-label",
            Self::Person => "empty-illustration-person",
            Self::Catalog => "empty-illustration-catalog",
            Self::Media => "empty-illustration-media",
        })
    }

    /// The on-screen size in points. The native glyphs carry
    /// their measured ink size from the owner's native
    /// screenshots (status and channels about 73 pt square,
    /// communities about 86 x 56 pt), not the enlarged
    /// generated-illustration measure they briefly wore.
    pub(crate) fn display_size(self) -> Vec2 {
        match self {
            Self::Status => Vec2::new(73.0, 72.0),
            Self::Channels => Vec2::new(73.0, 73.0),
            Self::Communities => Vec2::new(86.0, 56.0),
            Self::CommunitiesIntro => Vec2::new(200.0, 151.0),
            Self::ListsIntro => Vec2::new(240.0, 120.0),
            // The generated set: one 168 pt measure, each
            // height its asset's aspect at that width.
            Self::Bug => Vec2::new(146.0, 168.0),
            Self::Search => Vec2::new(168.0, 164.0),
            Self::Chat => Vec2::new(168.0, 150.0),
            Self::Call => Vec2::new(165.0, 168.0),
            Self::Star => Vec2::new(168.0, 163.0),
            Self::Archive => Vec2::new(168.0, 155.0),
            Self::Group => Vec2::new(168.0, 141.0),
            Self::Lock => Vec2::new(168.0, 142.0),
            Self::Label => Vec2::new(168.0, 155.0),
            Self::Person => Vec2::new(147.0, 168.0),
            Self::Catalog => Vec2::new(157.0, 168.0),
            Self::Media => Vec2::new(158.0, 168.0),
        }
    }
}

/// The decoded pictogram texture, decoded once and kept for
/// the life of the app (the brand texture's caching pattern).
/// A decode failure yields no pictogram rather than a
/// substitute glyph: the artwork is never improvised.
pub(crate) fn pictogram_texture(
    ctx: &egui::Context,
    pictogram: Pictogram,
) -> Option<egui::TextureId> {
    let bytes = pictogram.bytes()?;
    let name = pictogram.name()?;
    thread_local! {
        static CACHE: std::cell::RefCell<[Option<Option<egui::TextureHandle>>; 14]> =
            const { std::cell::RefCell::new([const { None }; 14]) };
    }
    let idx = match pictogram {
        Pictogram::Status | Pictogram::Channels | Pictogram::Communities => return None,
        Pictogram::CommunitiesIntro => 0,
        Pictogram::ListsIntro => 1,
        Pictogram::Bug => 2,
        Pictogram::Search => 3,
        Pictogram::Chat => 4,
        Pictogram::Call => 5,
        Pictogram::Star => 6,
        Pictogram::Archive => 7,
        Pictogram::Group => 8,
        Pictogram::Lock => 9,
        Pictogram::Label => 10,
        Pictogram::Person => 11,
        Pictogram::Catalog => 12,
        Pictogram::Media => 13,
    };
    CACHE.with(|cell| {
        let mut slots = cell.borrow_mut();
        if slots[idx].is_none() {
            slots[idx] = Some(image::load_from_memory(bytes).ok().map(|img| {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let color = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                ctx.load_texture(name, color, egui::TextureOptions::LINEAR)
            }));
        }
        slots.get(idx)?.as_ref()?.as_ref().map(egui::TextureHandle::id)
    })
}

/// Paints a destination pictogram bare in `rect` (no disc
/// behind it, owner ruling 1), at the caller's size. The
/// native glyphs paint WhatsApp's filled WDS path in the
/// measured native grey #454545 in both schemes, the tone
/// the owner's native crops carry.
pub(crate) fn paint_pictogram(ui: &egui::Ui, pictogram: Pictogram, rect: egui::Rect) {
    if let Some((icon, factor)) = pictogram.native_glyph() {
        crate::icons::draw_filled(
            ui.painter(),
            icon,
            rect.center(),
            rect.width() * factor,
            egui::Color32::from_rgb(0x45, 0x45, 0x45),
            egui::Color32::TRANSPARENT,
        );
        return;
    }
    if let Some(tex) = pictogram_texture(ui.ctx(), pictogram) {
        ui.painter().image(
            tex,
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }
}

/// The encryption line directly under a panel's content when
/// the content leaves room for it (the Calls panel's native
/// S10 placement): paints the strip under `content_bottom`
/// inside the panel's inner rect and reports whether it fit.
pub(crate) fn paint_panel_e2ee_footer_under_content(
    ui: &egui::Ui,
    content_bottom: Option<f32>,
    t: Tokens,
    prefix: &str,
) -> bool {
    let Some(bottom) = content_bottom else { return false };
    let inner = ui.max_rect();
    let strip = egui::Rect::from_min_size(
        Pos2::new(inner.left(), bottom + crate::theme::SP_2),
        Vec2::new(inner.width(), 30.0),
    );
    if strip.bottom() > inner.bottom() {
        return false;
    }
    paint_panel_e2ee_footer_under(ui.painter(), strip, t, prefix);
    true
}

/// The end-to-end encryption line for a surface: a lock glyph
/// and one sentence. `accent_phrase` colours the encryption
/// phrase with the accent, the list-panel construction; the
/// right pane's line is plain secondary grey throughout, the
/// way native paints it there.
fn e2ee_layout_job(t: Tokens, prefix: &str, accent_phrase: bool) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    let font = FontId::proportional(12.5);
    job.append(
        prefix,
        0.0,
        egui::text::TextFormat {
            font_id: font.clone(),
            color: rgb(t.text_secondary),
            ..Default::default()
        },
    );
    job.append(
        &crate::i18n::t("e2ee.phrase"),
        0.0,
        egui::text::TextFormat {
            font_id: font,
            color: if accent_phrase { rgb(t.accent) } else { rgb(t.text_secondary) },
            ..Default::default()
        },
    );
    job
}

/// Paints the encryption line centred in `strip`. The strip
/// is first filled with `fill`, so the line owns its strip
/// instead of painting over whatever the surface left there.
fn paint_e2ee_line(
    painter: &egui::Painter,
    strip: egui::Rect,
    t: Tokens,
    prefix: &str,
    accent_phrase: bool,
    fill: egui::Color32,
) {
    painter.rect_filled(strip, egui::CornerRadius::ZERO, fill);
    let galley = painter.layout_job(e2ee_layout_job(t, prefix, accent_phrase));
    let total_w = 14.0 + 6.0 + galley.size().x;
    let cy = strip.center().y;
    let mut x = strip.center().x - total_w / 2.0;
    crate::icons::draw(
        painter,
        crate::icons::Icon::Lock,
        Pos2::new(x + 7.0, cy),
        13.0,
        rgb(t.text_secondary),
        fill,
    );
    x += 14.0 + 6.0;
    painter.galley(Pos2::new(x, cy - galley.size().y / 2.0), galley, rgb(t.text_secondary));
}

/// The 30pt strip at the bottom of `rect`, where the pinned
/// encryption footers sit.
fn bottom_strip(rect: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_size(
        Pos2::new(rect.left(), rect.bottom() - 30.0),
        Vec2::new(rect.width(), 30.0),
    )
}

/// The encryption footer at the foot of a list panel (Chats,
/// Calls): painted after the panel, from the panel's own rect,
/// with the accent phrase, on the panel ground.
pub(crate) fn paint_panel_e2ee_footer(
    root: &egui::Ui,
    panel_rect: egui::Rect,
    t: Tokens,
    prefix: &str,
) {
    paint_e2ee_line(root.painter(), bottom_strip(panel_rect), t, prefix, true, rgb(t.bg_panel));
}

/// The encryption line directly under a panel's content, with
/// a hairline above it: the Calls panel's native placement
/// (S10), where the footer follows the last content row instead
/// of pinning to the window's bottom edge. `strip` is the 30pt
/// band the line paints in, on the panel ground.
pub(crate) fn paint_panel_e2ee_footer_under(
    painter: &egui::Painter,
    strip: egui::Rect,
    t: Tokens,
    prefix: &str,
) {
    let top = strip.top();
    painter.line_segment(
        [Pos2::new(strip.left(), top), Pos2::new(strip.right(), top)],
        egui::Stroke::new(1.0, rgb(t.border)),
    );
    paint_e2ee_line(painter, strip, t, prefix, true, rgb(t.bg_panel));
}

/// One shortcut circle: a filled disc on the top ladder rung
/// (`bg_search`) with its glyph, and its label centred under it.
/// Returns true on click.
fn shortcut_circle(
    ui: &mut egui::Ui,
    t: Tokens,
    id: &str,
    icon: crate::icons::Icon,
    label: &str,
    center_x: f32,
    top: f32,
) -> bool {
    const D: f32 = 56.0;
    let rect = egui::Rect::from_min_size(Pos2::new(center_x - D / 2.0, top), Vec2::splat(D));
    let resp = ui.interact(rect, egui::Id::unique(("empty_circle", id)), Sense::click());
    let hov = crate::anim::hover_factor(ui, ("empty_circle_hov", id), resp.hovered());
    let fill = rgb(core::theme::mix(t.bg_search, t.text_primary, 0.07 * hov));
    ui.painter().circle_filled(rect.center(), D / 2.0, fill);
    crate::icons::draw(ui.painter(), icon, rect.center(), 24.0, rgb(t.text_primary), fill);
    ui.painter().text(
        Pos2::new(center_x, top + D + 14.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.5),
        rgb(t.text_primary),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// One Calls tile: a large square on a tile rung, its glyph
/// centred inside, and its label outside and below it in
/// secondary grey, the native construction (S10). The first
/// tile rests on `bg_tile` (#262828); the second and third
/// rest one step higher on `bg_tile_alt` (#343636), the two
/// fills S10 measures. Returns true on click.
/// What one Calls tile shows and the rung it rests on.
struct TileSpec<'a> {
    id: &'a str,
    icon: crate::icons::Icon,
    label: &'a str,
    rung: Rgb,
}

fn shortcut_tile(
    ui: &mut egui::Ui,
    t: Tokens,
    spec: TileSpec<'_>,
    left: f32,
    top: f32,
    tile: f32,
) -> bool {
    let rect = egui::Rect::from_min_size(Pos2::new(left, top), Vec2::splat(tile));
    let resp = ui.interact(rect, egui::Id::unique(("empty_tile", spec.id)), Sense::click());
    let hov = crate::anim::hover_factor(ui, ("empty_tile_hov", spec.id), resp.hovered());
    let fill = rgb(core::theme::mix(spec.rung, t.text_primary, 0.07 * hov));
    ui.painter().rect_filled(rect, egui::CornerRadius::same(14), fill);
    crate::icons::draw(ui.painter(), spec.icon, rect.center(), 26.0, rgb(t.text_primary), fill);
    ui.painter().text(
        Pos2::new(rect.center().x, top + tile + 25.0),
        Align2::CENTER_CENTER,
        spec.label,
        FontId::proportional(12.5),
        rgb(t.text_secondary),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The Calls action block: two tiles on the top row, one
/// centred below, each label under its tile (S10's measured
/// geometry: 120pt tiles, a 90pt gap in the row, the second
/// row 116pt below the first row's foot).
/// The Calls tile block's scale at a pane width: the
/// measured 330 pt row (two 120 pt tiles, a 90 pt gap)
/// shrinks as one piece inside a narrower pane instead of
/// clipping the outer tiles, and never grows past the
/// measured size in a wide one.
fn calls_tiles_scale(pane_width: f32) -> f32 {
    ((pane_width - 32.0) / 330.0).clamp(0.0, 1.0)
}

/// The Calls action block: two tiles on the top
/// row, one centred below, each label under its
/// tile (S10's measured geometry: 120pt tiles, a
/// 90pt gap in the row, the second row 116pt
/// below the first row's foot).
fn calls_tiles(
    ui: &mut egui::Ui,
    t: Tokens,
    cx: f32,
    y: f32,
    pane_width: f32,
) -> Option<EmptyAction> {
    let mut action = None;
    let scale = calls_tiles_scale(pane_width);
    let tile = 120.0 * scale;
    let gap = 90.0 * scale;
    let row_w = tile * 2.0 + gap;
    let mut x = cx - row_w / 2.0;
    if shortcut_tile(
        ui,
        t,
        TileSpec {
            id: "calls_start",
            icon: crate::icons::Icon::VideoCall,
            label: &crate::i18n::t("empty.calls_start"),
            rung: t.bg_tile,
        },
        x,
        y,
        tile,
    ) {
        action = Some(EmptyAction::StartCall);
    }
    x += tile + gap;
    if shortcut_tile(
        ui,
        t,
        TileSpec {
            id: "calls_link",
            icon: crate::icons::Icon::Link,
            label: &crate::i18n::t("empty.calls_link"),
            rung: t.bg_tile_alt,
        },
        x,
        y,
        tile,
    ) {
        action = Some(EmptyAction::NewCallLink);
    }
    if shortcut_tile(
        ui,
        t,
        TileSpec {
            id: "calls_dial",
            icon: crate::icons::Icon::Dialpad,
            label: &crate::i18n::t("empty.calls_dial"),
            rung: t.bg_tile_alt,
        },
        cx - tile / 2.0,
        y + tile + 116.0 * scale,
        tile,
    ) {
        action = Some(EmptyAction::CallNumber);
    }
    action
}

impl App {
    /// The content pane's empty state for the active
    /// destination, replacing the old single generic placeholder
    /// (brand mark, product name, one link) that every
    /// destination shared. Shown while no conversation is open
    /// in the pane; the layout is the native one per destination
    /// (see the module note), centred in the pane. Only Calls
    /// and Communities carry the encryption line at the foot of
    /// the pane, in its plain right-pane form. In single-pane
    /// mode a back chevron at the top returns to the list,
    /// mirroring the conversation header.
    pub(crate) fn draw_conversation_placeholder(&mut self, root: &mut egui::Ui) {
        let t = self.tokens();
        let screen = self.shell.screen;
        let mut action: Option<EmptyAction> = None;
        // The pane fill is the app background, not the chat
        // ground: the native empty right side measures #1D1F1F
        // (the rail rung, bg_app), while the open conversation's
        // ground measures #161717 (bg_chat). See
        // riset-nui/PALETTE-RECHECK-1.md.
        egui::CentralPanel::default().frame(egui::Frame::new().fill(rgb(t.bg_app))).show(
            root,
            |ui| {
                if self.shell.single_pane {
                    ui.horizontal(|ui| {
                        if crate::widgets::icon_button(
                            ui,
                            t,
                            crate::icons::Icon::ChevronLeft,
                            32.0,
                            &crate::i18n::t("common.back"),
                            None,
                        )
                        .clicked()
                        {
                            self.shell.conversation_open = false;
                        }
                    });
                }
                let rect = ui.available_rect_before_wrap();
                let cx = rect.center().x;
                // The destination's pictogram, heading and
                // subheading, where the native state carries
                // them. Chats has none of the three: its native
                // state is the circles row alone (the owner's
                // screenshots), so nothing is invented above it
                // here. Calls has none either: the tiles alone.
                let (pictogram, heading, sub): (Option<Pictogram>, Option<String>, Option<String>) =
                    match screen {
                        Screen::Updates => (
                            Some(Pictogram::Status),
                            Some(crate::i18n::t("empty.status_title")),
                            Some(crate::i18n::t("empty.status_sub")),
                        ),
                        Screen::Channels => (
                            Some(Pictogram::Channels),
                            Some(crate::i18n::t("empty.channels_title")),
                            Some(crate::i18n::t("empty.channels_sub")),
                        ),
                        Screen::Communities => (
                            Some(Pictogram::Communities),
                            Some(crate::i18n::t("empty.communities_title")),
                            Some(crate::i18n::t("empty.communities_sub")),
                        ),
                        _ => (None, None, None),
                    };
                // Vertical budget: pictogram, heading,
                // subheading, then the action row; the block is
                // centred as one.
                let sub_galley = sub.as_ref().map(|s| {
                    ui.painter().layout(
                        s.clone(),
                        FontId::proportional(14.0),
                        rgb(t.text_secondary),
                        (rect.width() - 32.0).clamp(0.0, 420.0),
                    )
                });
                // The Calls action block: two tiles on the top
                // row, one centred below, each label under its
                // tile (S10's measured geometry: 120pt tiles, a
                // 90pt gap in the row, the second row 116pt
                // below the first row's foot).
                let calls_block_h =
                    (120.0 + 116.0 + 120.0) * calls_tiles_scale(rect.width()) + 38.0;
                let mut block_h = 0.0;
                if let Some(p) = pictogram {
                    block_h += p.display_size().y + 18.0;
                }
                if heading.is_some() {
                    block_h += 30.0 + 8.0;
                }
                if let Some(g) = &sub_galley {
                    block_h += g.size().y + 20.0;
                }
                block_h += if screen == Screen::Calls { calls_block_h } else { 56.0 + 28.0 };
                // The pane footer (Calls, Communities) reserves
                // its strip at the foot; the block centres in
                // what remains above it.
                let has_pane_footer = matches!(screen, Screen::Calls | Screen::Communities);
                let avail_h = rect.height() - if has_pane_footer { 30.0 } else { 0.0 };
                let mut y = rect.top() + ((avail_h - block_h) / 2.0).max(0.0);
                if let Some(p) = pictogram {
                    let size = p.display_size();
                    let prect = egui::Rect::from_min_size(Pos2::new(cx - size.x / 2.0, y), size);
                    paint_pictogram(ui, p, prect);
                    y += size.y + 18.0;
                }
                if let Some(heading) = &heading {
                    ui.painter().text(
                        Pos2::new(cx, y + 15.0),
                        Align2::CENTER_CENTER,
                        heading,
                        crate::theme::semibold(22.0),
                        rgb(t.text_primary),
                    );
                    y += 30.0 + 8.0;
                }
                if let Some(g) = sub_galley {
                    let size = g.size();
                    ui.painter().galley(Pos2::new(cx - size.x / 2.0, y), g, rgb(t.text_secondary));
                    y += size.y + 20.0;
                }
                // The action row, per destination. The
                // three-circle row keeps its measured 144 pt
                // pitch in a wide pane and tightens inside a
                // narrow one, so the outer circles (56 pt)
                // never clip at the pane edges.
                let circle_offset = 144.0_f32.min((rect.width() / 2.0 - 36.0).max(64.0));
                match screen {
                    Screen::Calls => {
                        if let Some(a) = calls_tiles(ui, t, cx, y, rect.width()) {
                            action = Some(a);
                        }
                    }
                    Screen::Updates => {
                        // No actions here: the live Status empty
                        // state (its two creation ovals included)
                        // is drawn by `draw_status_placeholder`
                        // in panels/status.rs; this arm is the
                        // unreachable fallback and only ever
                        // paints the pictogram and the lines.
                    }
                    Screen::Channels => {
                        // The Create channel action circle,
                        // wired to the same page the panel
                        // header opens. There is no Explore
                        // circle: the directory is removed.
                        if shortcut_circle(
                            ui,
                            t,
                            "channels_create",
                            crate::icons::Icon::Plus,
                            &crate::i18n::t("channels.create"),
                            cx,
                            y,
                        ) {
                            action = Some(EmptyAction::CreateChannel);
                        }
                    }
                    Screen::Communities => {
                        // No actions on the Communities pane.
                    }
                    _ => {
                        // Chats (and the filtered chat-list modes):
                        // Send document, Add contact, Invite
                        // friends, the native row minus the
                        // owner-skipped Meta AI circle.
                        if shortcut_circle(
                            ui,
                            t,
                            "chats_document",
                            crate::icons::Icon::Document,
                            &crate::i18n::t("empty.chats_document"),
                            cx - circle_offset,
                            y,
                        ) {
                            action = Some(EmptyAction::NewChatPicker);
                        }
                        if shortcut_circle(
                            ui,
                            t,
                            "chats_add_contact",
                            crate::icons::Icon::GroupAdd,
                            &crate::i18n::t("chats.add_contact"),
                            cx,
                            y,
                        ) {
                            action = Some(EmptyAction::AddContact);
                        }
                        if shortcut_circle(
                            ui,
                            t,
                            "chats_invite",
                            crate::icons::Icon::Mail,
                            &crate::i18n::t("empty.chats_invite"),
                            cx + circle_offset,
                            y,
                        ) {
                            action = Some(EmptyAction::InviteFriends);
                        }
                    }
                }
                // The encryption line at the foot of the pane:
                // native carries it here only on Calls and
                // Communities, in plain grey, on the pane's own
                // background (no band, no accent phrase).
                if has_pane_footer {
                    let prefix = match screen {
                        Screen::Calls => crate::i18n::t("e2ee.calls_prefix"),
                        _ => crate::i18n::t("e2ee.communities_prefix"),
                    };
                    paint_e2ee_line(
                        ui.painter(),
                        bottom_strip(rect),
                        t,
                        &prefix,
                        false,
                        rgb(t.bg_app),
                    );
                }
            },
        );
        self.apply_empty_action(action, root.ctx());
    }
    /// Applies the placeholder action row's choice, split
    /// from `draw_conversation_placeholder`.
    fn apply_empty_action(&mut self, action: Option<EmptyAction>, ctx: &egui::Context) {
        match action {
            Some(EmptyAction::NewChatPicker) => {
                self.panels.new_chat.open = true;
            }
            Some(EmptyAction::AddContact) => {
                self.panels.new_chat.open = true;
                self.panels.new_chat.form_dirty = false;
                self.panels.new_chat.step = NewChatStep::ContactForm;
            }
            Some(EmptyAction::InviteFriends) => {
                self.copy_invite_link(ctx);
            }
            Some(EmptyAction::StartCall) => {
                self.calls.picker_search.clear();
                self.calls.picker_open = true;
            }
            Some(EmptyAction::CallNumber) => {
                self.calls.dial.number.clear();
                self.calls.dial.checking = None;
                self.calls.dial.not_found = None;
                self.calls.dial.error = None;
                self.calls.dial.open = true;
            }
            Some(EmptyAction::NewCallLink) => {
                self.calls.link_create_open = true;
                self.calls.link_created = None;
            }
            Some(EmptyAction::CreateChannel) => {
                self.panels.channel_create_open = true;
            }
            None => {}
        }
    }

    /// The Invite friends action: copies the account's own
    /// click-to-chat link to the clipboard and confirms it in a
    /// notice. The link is built from the account's phone JID
    /// (the first of [`App::own_jids`]): `wa.me/<number>` is the
    /// invite artifact WhatsApp itself issues for an account.
    /// Before the own profile has been read back there is no
    /// number to invite to, and the notice says so instead of
    /// copying a dead link.
    fn copy_invite_link(&mut self, ctx: &egui::Context) {
        let number: String = self
            .own_jids()
            .first()
            .map(|jid| jid.chars().take_while(|c| c.is_ascii_digit()).collect())
            .unwrap_or_default();
        if number.is_empty() {
            self.shell.notice =
                Some(crate::state::Notice::info(crate::i18n::t("empty.invite_unavailable")));
        } else {
            let link = format!("https://wa.me/{number}");
            ctx.copy_text(link.clone());
            self.shell.notice = Some(crate::state::Notice::info(crate::i18n::tf(
                "empty.invite_copied",
                "link",
                &link,
            )));
        }
    }
}

/// The empty state for a call history with no calls at
/// all: the shared illustration anatomy (the generated
/// call illustration, title, hint), centred in the space
/// the panel hands it. The search and filter no-match
/// case takes the search illustration through `composed`.
pub(crate) fn calls_empty_state(ui: &mut egui::Ui, t: core::theme::Tokens) {
    let height = ui.available_height().max(220.0);
    // Centre the block: illustration, gaps, title, hint.
    let block_h = Pictogram::Call.display_size().y + 76.0;
    ui.add_space(((height - block_h) / 2.0).max(0.0));
    illustrated(
        ui,
        t,
        Pictogram::Call,
        &crate::i18n::t("calls.empty"),
        &crate::i18n::t("calls.empty_hint"),
    );
}

/// The calls search/filter no-match state. In portrait the
/// caller passes the bottom-bar inset and the block rides the
/// same inset scroll area as the Recent rows, so its caption
/// stays reachable above the bar however many favorites sit
/// above it; the wide panel passes `None`.
pub(crate) fn calls_no_match(ui: &mut egui::Ui, t: Tokens, nav_inset: Option<f32>) {
    let draw = |ui: &mut egui::Ui| {
        composed(ui, t, crate::icons::Icon::Search, "calls.no_match", "chats.no_match_caption");
    };
    match nav_inset {
        Some(inset) => {
            crate::widgets::show_scroll_area_at_panel_edge(
                ui,
                "calls_no_match_page",
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .content_margin(egui::Margin { bottom: inset as i8, ..Default::default() }),
                draw,
            );
        }
        None => draw(ui),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destination_pictograms_are_native_glyphs_without_raster() {
        // WhatsApp has originals for these three and shows
        // them as plain grey filled glyphs; a generated
        // raster here is the mismatch the owner rejected.
        for (pictogram, icon) in [
            (Pictogram::Status, crate::icons::Icon::Status),
            (Pictogram::Channels, crate::icons::Icon::Channel),
            (Pictogram::Communities, crate::icons::Icon::Communities),
        ] {
            assert_eq!(pictogram.native_glyph().map(|(i, _)| i), Some(icon));
            assert!(pictogram.bytes().is_none(), "{pictogram:?} carries no asset");
            assert!(pictogram.name().is_none());
        }
        assert_eq!(pictogram_for(crate::icons::Icon::Communities), Pictogram::Communities);
        assert_eq!(pictogram_for(crate::icons::Icon::Status), Pictogram::Status);
        assert_eq!(pictogram_for(crate::icons::Icon::Channel), Pictogram::Channels);
    }

    #[test]
    fn native_glyph_sizes_are_the_measured_ink_sizes() {
        assert_eq!(Pictogram::Status.display_size(), Vec2::new(73.0, 72.0));
        assert_eq!(Pictogram::Channels.display_size(), Vec2::new(73.0, 73.0));
        assert_eq!(Pictogram::Communities.display_size(), Vec2::new(86.0, 56.0));
    }

    #[test]
    fn pictograms_and_calls_tiles_fit_a_narrow_pane() {
        // Wide surfaces keep the measured sizes untouched.
        assert_eq!(fit_pictogram(Vec2::new(240.0, 120.0), 440.0), Vec2::new(240.0, 120.0));
        assert_eq!(calls_tiles_scale(800.0), 1.0);
        // A 272 pt pane leaves 240 pt inside the insets: the
        // Lists intro fits exactly and the Calls row scales
        // to the same inner width instead of clipping.
        assert_eq!(fit_pictogram(Vec2::new(240.0, 120.0), 272.0), Vec2::new(240.0, 120.0));
        let shrunk = fit_pictogram(Vec2::new(240.0, 120.0), 152.0);
        assert_eq!(shrunk, Vec2::new(120.0, 60.0), "aspect kept while shrinking");
        assert!((330.0 * calls_tiles_scale(272.0) - 240.0).abs() < 0.01);
        assert_eq!(calls_tiles_scale(32.0), 0.0);
    }

    #[test]
    fn generated_set_stays_raster_for_surfaces_whatsapp_lacks() {
        // The audit's other half: surfaces WhatsApp has no
        // empty-state original for keep the generated
        // illustrations, and ListsIntro keeps WhatsApp Web's
        // own artwork. None of them is a native glyph.
        for pictogram in [
            Pictogram::CommunitiesIntro,
            Pictogram::ListsIntro,
            Pictogram::Bug,
            Pictogram::Search,
            Pictogram::Chat,
            Pictogram::Call,
            Pictogram::Star,
            Pictogram::Archive,
            Pictogram::Group,
            Pictogram::Lock,
            Pictogram::Label,
            Pictogram::Person,
            Pictogram::Catalog,
            Pictogram::Media,
        ] {
            assert!(pictogram.native_glyph().is_none(), "{pictogram:?}");
            assert!(pictogram.bytes().is_some_and(|b| !b.is_empty()), "{pictogram:?}");
        }
    }
}

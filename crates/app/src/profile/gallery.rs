//! The profile dock's gallery (design standard section 25):
//! the open chat's media, links and documents, collected from
//! the conversation by the pure core derivations beside the
//! counts that advertise them. Every item acts through the
//! path its kind already owns: a photo opens the photo
//! viewer, a document downloads through the same path as
//! its bubble, a video, sticker or carousel locates its
//! message in the stream, and a link opens through the
//! system opener. Every media and document item also carries
//! a context menu with the message actions its bubble menu
//! offers (Forward, Star, Download, Show in chat, Delete),
//! gated by the same rules, so no action is click-only. Like
//! the dock bodies, this is a free function over state pieces;
//! the clicks it gathers land in [`GalleryActions`] and the
//! panel applies them after the draw.

use crate::icons::Icon;
use crate::state::GallerySection;
use crate::theme::{rgb, SP_1, SP_2, SP_2_5, SP_HALF};
use crate::tokens;
use core::model::{Message, MessageKind};
use core::theme::Tokens;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Vec2};

/// Clicks gathered while the gallery renders, applied by the
/// panel after the draw.
#[derive(Default)]
pub(crate) struct GalleryActions {
    /// Back to the profile body.
    pub back: bool,
    /// Switch to this gallery section.
    pub section: Option<GallerySection>,
    /// Open this photo in the viewer.
    pub view_photo: Option<u64>,
    /// Locate this message in the stream.
    pub locate: Option<u64>,
    /// Download this message's media or document.
    pub download: Option<u64>,
    /// Toggle this message's star.
    pub star: Option<u64>,
    /// Open the forward picker for this message.
    pub forward: Option<u64>,
    /// Open the delete-forms dialog for this message.
    pub delete: Option<u64>,
    /// Start the display fetch for these photo messages.
    pub fetch_photos: Vec<u64>,
    /// Start the display fetch for these sticker messages.
    pub fetch_stickers: Vec<u64>,
}

/// Which rows one gallery item's context menu offers. The
/// rules mirror the bubble menu: view-once media is never
/// forwarded or downloaded, channels carry no forward, star
/// or delete-for-me, and Delete shows only when a delete
/// form applies (mine anywhere, anyone's outside channels;
/// a group admin's everyone form rides the same row).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GalleryMenuRows {
    pub forward: bool,
    pub star: bool,
    pub download: bool,
    pub delete: bool,
}

pub(crate) fn gallery_menu_rows(view_once: bool, mine: bool, in_channel: bool) -> GalleryMenuRows {
    GalleryMenuRows {
        forward: !view_once && !in_channel,
        star: !in_channel,
        download: !view_once,
        delete: mine || !in_channel,
    }
}

/// One gallery item's context menu, shared by media cells
/// and document rows: the picks land in `actions` and the
/// panel applies them after the draw.
fn item_context_menu(
    ui: &mut egui::Ui,
    t: Tokens,
    msg: &Message,
    in_channel: bool,
    actions: &mut GalleryActions,
) {
    // The native context menu anatomy, the same rows the
    // chat list menu wears: a 41 pt row, a 20 pt icon
    // centred 30 pt from the menu edge, the label at 52 pt,
    // and the destructive tail in the danger ink. Raw egui
    // buttons read as a foreign toolkit menu beside it.
    ui.set_width(220.0);
    ui.spacing_mut().item_spacing.y = 0.0;
    let rows = gallery_menu_rows(msg.is_view_once(), msg.sender.is_none(), in_channel);
    if rows.forward
        && crate::widgets::menu_item_context(
            ui,
            t,
            Icon::Forward,
            &crate::i18n::t("menu.forward"),
            false,
        )
        .clicked()
    {
        actions.forward = Some(msg.id);
        ui.close();
    }
    if rows.star
        && crate::widgets::menu_item_context(
            ui,
            t,
            Icon::Star,
            &crate::i18n::t(if msg.starred { "menu.unstar" } else { "menu.star" }),
            false,
        )
        .clicked()
    {
        actions.star = Some(msg.id);
        ui.close();
    }
    if rows.download
        && crate::widgets::menu_item_context(
            ui,
            t,
            Icon::Download,
            &crate::i18n::t("viewer.download"),
            false,
        )
        .clicked()
    {
        actions.download = Some(msg.id);
        ui.close();
    }
    if crate::widgets::menu_item_context(
        ui,
        t,
        Icon::Chat,
        &crate::i18n::t("profile.gallery_show_in_chat"),
        false,
    )
    .clicked()
    {
        actions.locate = Some(msg.id);
        ui.close();
    }
    if rows.delete
        && crate::widgets::menu_item_context(
            ui,
            t,
            Icon::Delete,
            &crate::i18n::t("common.delete"),
            true,
        )
        .clicked()
    {
        actions.delete = Some(msg.id);
        ui.close();
    }
}

/// Paints a texture into a cell with cover cropping (the cell
/// is filled; the overflow is cropped symmetrically), the
/// gallery grid's one image treatment.
pub(super) fn paint_cover(
    painter: &egui::Painter,
    tex: egui::TextureId,
    rect: Rect,
    tex_aspect: f32,
    radius: u8,
) {
    let cell_aspect = rect.width() / rect.height().max(1.0);
    let uv = if tex_aspect > cell_aspect {
        let w = cell_aspect / tex_aspect;
        let x0 = (1.0 - w) / 2.0;
        Rect::from_min_max(Pos2::new(x0, 0.0), Pos2::new(x0 + w, 1.0))
    } else {
        let h = tex_aspect / cell_aspect.max(0.01);
        let y0 = (1.0 - h) / 2.0;
        Rect::from_min_max(Pos2::new(0.0, y0), Pos2::new(1.0, y0 + h))
    };
    crate::widgets::paint_rounded_image(
        painter,
        tex,
        rect,
        uv,
        CornerRadius::same(radius),
        Color32::WHITE,
    );
}

/// Whether a gallery cell is inside the painted window:
/// the clip rect grown by one cell on each side, so the
/// row about to scroll in is ready but a long gallery
/// never decodes or fetches media far off screen. Opening
/// a chat with hundreds of photos used to resolve every
/// thumbnail and start every display fetch in one frame.
pub(super) fn in_painted_window(rect: Rect, clip: Rect) -> bool {
    rect.intersects(clip.expand(rect.height()))
}

/// The URL's host for a link row's title line: the scheme and
/// path fall away, leaving the site the link leads to.
fn link_host(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);
    rest.split('/').next().unwrap_or(rest).to_owned()
}

/// A document's size line, in the units the document bubble
/// uses: bytes below 1 KiB, KiB below a MiB, one-decimal MiB
/// above it.
fn doc_size(size_bytes: u64) -> String {
    if size_bytes < 1024 {
        format!("{size_bytes} B")
    } else if size_bytes < 1024 * 1024 {
        format!("{} KB", size_bytes / 1024)
    } else {
        format!("{:.1} MB", size_bytes as f64 / (1024.0 * 1024.0))
    }
}

/// The height of the empty-state text block: the 20 pt title
/// line, the SP_1 gap and the 13 pt body line.
const EMPTY_STATE_BLOCK_H: f32 = 44.0;

/// The native empty state for one gallery tab: a centred
/// title over its explanation, nothing else. The block is
/// centred in the space under the tabs: in the native
/// reference (image-007ea6df, 583x1141) the block spans
/// y 593-722 under a tabs baseline at y 179, so its centre
/// sits at 49.7 percent of the region below the tabs.
pub(crate) fn native_empty_state(ui: &mut egui::Ui, t: Tokens, title: &str, body: &str) {
    ui.add_space(((ui.available_height() - EMPTY_STATE_BLOCK_H) / 2.0).max(0.0));
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(title).size(tokens::profile::TITLE_SIZE).color(rgb(t.text_primary)));
        ui.add_space(SP_1);
        ui.label(RichText::new(body).size(tokens::profile::BODY_SIZE).color(rgb(t.text_secondary)));
    });
}

/// The gallery body: back row, the section tabs, and the
/// active section's content, newest first.
#[allow(clippy::too_many_arguments)]
pub(crate) fn profile_gallery_body(
    ui: &mut egui::Ui,
    t: Tokens,
    media: &mut crate::state::MediaState,
    live: Option<&crate::live::LiveSession>,
    demo_allowed: bool,
    source: &[Message],
    section: GallerySection,
    in_channel: bool,
    actions: &mut GalleryActions,
) {
    // Back row: the way back to the profile. The native
    // surface carries no title here; the tabs below name the
    // sections.
    ui.horizontal(|ui| {
        if crate::widgets::icon_button(
            ui,
            t,
            Icon::ArrowBack,
            28.0,
            &crate::i18n::t("common.back"),
            None,
        )
        .clicked()
        {
            actions.back = true;
        }
    });
    ui.add_space(SP_2);
    // Section tabs in the native order (Media, Docs, Links):
    // equal-width labels, the active one in the primary text
    // colour with the accent underline, the rest secondary.
    // The cross-chat "see media from all chats" row the
    // native empty state carries is not drawn: this client
    // has no all-chats media hub for it to open. The hub
    // was an invented composite and was removed .
    let tab_w = ui.available_width() / 3.0;
    let (tab_rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::hover());
    for (i, (label, sec)) in [
        (crate::i18n::t("profile.counts_media"), GallerySection::Media),
        (crate::i18n::t("profile.counts_docs"), GallerySection::Docs),
        (crate::i18n::t("profile.counts_links"), GallerySection::Links),
    ]
    .iter()
    .enumerate()
    {
        let cell = Rect::from_min_size(
            Pos2::new(tab_rect.left() + tab_w * i as f32, tab_rect.top()),
            Vec2::new(tab_w, tab_rect.height()),
        );
        let resp = ui.interact(cell, ui.scope_id().with(("gallery_tab", i)), Sense::click());
        let active = section == *sec;
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Tab, true, active, label.clone())
        });
        if resp.has_focus() {
            ui.painter().rect_stroke(
                cell.shrink(0.75),
                CornerRadius::same(t.radius.micro),
                Stroke::new(1.5_f32, rgb(t.accent)),
                egui::StrokeKind::Inside,
            );
        }
        let shown = crate::widgets::ellipsize(
            ui,
            label,
            egui::FontId::proportional(tokens::TEXT_BODY2),
            (cell.width() - 16.0).max(0.0),
        );
        ui.painter().text(
            cell.center(),
            egui::Align2::CENTER_CENTER,
            shown,
            egui::FontId::proportional(tokens::TEXT_BODY2),
            rgb(if active { t.text_primary } else { t.text_secondary }),
        );
        if active {
            ui.painter().hline(
                cell.x_range(),
                cell.bottom() - 1.0,
                Stroke::new(2.0_f32, rgb(t.accent)),
            );
        }
        let tab_label = label.clone();
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Tab, true, active, tab_label.clone())
        });
        if resp.has_focus() {
            ui.painter().rect_stroke(
                cell,
                CornerRadius::same(t.radius.micro),
                Stroke::new(1.5_f32, rgb(t.accent)),
                egui::StrokeKind::Inside,
            );
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            actions.section = Some(*sec);
        }
    }
    ui.painter().hline(
        tab_rect.x_range(),
        tab_rect.bottom() - 0.5,
        Stroke::new(1.0_f32, rgb(t.border)),
    );
    ui.add_space(SP_2_5);
    match section {
        GallerySection::Media => {
            media_section(ui, t, media, live, demo_allowed, source, in_channel, actions)
        }
        GallerySection::Links => links_section(ui, t, source),
        GallerySection::Docs => docs_section(ui, t, source, in_channel, actions),
    }
}

/// The Media section: a three-column grid of square cells,
/// one per media message, newest first. Photos paint their
/// own thumbnail or bytes (the same tile states the stream
/// decides by); videos paint their embedded frame; stickers
/// their bytes; view-once and carousel cells are placeholders
/// that locate the message, never content.
#[allow(clippy::too_many_arguments)]
pub(crate) fn media_section(
    ui: &mut egui::Ui,
    t: Tokens,
    media: &mut crate::state::MediaState,
    live: Option<&crate::live::LiveSession>,
    demo_allowed: bool,
    source: &[Message],
    in_channel: bool,
    actions: &mut GalleryActions,
) {
    let items = core::model::gallery_media(source);
    if items.is_empty() {
        native_empty_state(
            ui,
            t,
            &crate::i18n::t("profile.gallery_media_empty"),
            &crate::i18n::t("profile.gallery_media_empty_body"),
        );
        return;
    }
    let gap = 4.0;
    let cols = 3usize;
    let cell = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32).max(48.0);
    let ctx = ui.ctx().clone();
    for row in items.iter().rev().collect::<Vec<_>>().chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for msg in row {
                media_cell(ui, t, media, live, demo_allowed, &ctx, msg, cell, in_channel, actions);
            }
        });
        ui.add_space(gap);
    }
    if ui.data(|d| d.get_temp::<bool>(egui::Id::unique("qa_gallery_item_menu"))).unwrap_or(false) {
        // QA hook (--gallery-item-menu): stage the first
        // (newest) item's context menu open under the
        // grid's first cell, so the rig can capture the
        // surface a right-click opens (the rig cannot
        // right-click). The body is the item menu's own,
        // drawn through the same helper the context menu
        // uses, so the rows and their gating are the real
        // ones; picks land in actions like a real pick.
        // Demo/fake only: the flag is never set live.
        if let Some(msg) = items.last() {
            let screen = ui.ctx().content_rect();
            let x = (screen.right() - 228.0).max(screen.left() + 8.0);
            egui::Area::new(egui::Id::unique("qa_gallery_item_menu"))
                .order(egui::Order::Foreground)
                .fixed_pos(Pos2::new(x, 196.0))
                .show(ui.ctx(), |ui| {
                    crate::theme::glass_panel_frame(t, t.radius.panel).show(ui, |ui| {
                        ui.set_width(220.0);
                        item_context_menu(ui, t, msg, in_channel, actions);
                    });
                });
        }
    }
}

/// One media grid cell: paints the message's tile and records
/// its click.
#[allow(clippy::too_many_arguments)]
pub(crate) fn media_cell(
    ui: &mut egui::Ui,
    t: Tokens,
    media: &mut crate::state::MediaState,
    live: Option<&crate::live::LiveSession>,
    demo_allowed: bool,
    ctx: &egui::Context,
    msg: &Message,
    cell: f32,
    in_channel: bool,
    actions: &mut GalleryActions,
) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(cell), Sense::click());
    if !in_painted_window(rect, ui.clip_rect()) {
        // Off the painted window: keep the layout slot so
        // the scroll height stays honest, but resolve no
        // thumbnail and start no fetch for this cell.
        return;
    }
    let cell_label = crate::i18n::t(match &msg.kind {
        MessageKind::Video { .. } => "profile.gallery_video",
        MessageKind::Sticker => "profile.gallery_sticker",
        _ => "profile.gallery_photo",
    });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, cell_label.clone()));
    // Captured before the match arms move the response into
    // their cursor calls; the focus ring paints after them.
    let cell_focused = resp.has_focus();
    // Pointer factors are read here, before the match arms move
    // the response into their cursor calls; the wash itself is
    // painted after the match so it lies over the cell content.
    let cell_hov = crate::anim::hover_factor(ui, ("gallery_cell", msg.id), resp.hovered());
    let cell_press =
        crate::anim::press_factor(ui, ("gallery_cell", msg.id), resp.is_pointer_button_down_on());
    let painter = ui.painter();
    // Cell base: the panel-alt surface every placeholder and
    // not-yet-loaded tile stands on.
    painter.rect_filled(rect, CornerRadius::same(t.radius.micro), crate::theme::panel_step_fill(t));
    let view_once = msg.is_view_once();
    let info_resp = resp.clone();
    resp.clone().context_menu(|ui| item_context_menu(ui, t, msg, in_channel, actions));
    match &msg.kind {
        MessageKind::Image { .. } if !view_once => {
            let tex = crate::state::App::photo_thumb_texture(media, live, ctx, msg.id)
                .or_else(|| {
                    media
                        .textures
                        .get(&msg.id)
                        .map(|h| (h.id(), h.size_vec2().x / h.size_vec2().y.max(1.0)))
                })
                .or_else(|| {
                    demo_allowed.then(|| {
                        // The shared demo texture, built once
                        // like every other surface's: building
                        // it here per cell per frame regenerates
                        // and re-uploads the whole image for
                        // every photo cell on every frame.
                        let handle = media
                            .photo_texture
                            .get_or_insert_with(|| crate::media::demo_photo(ctx));
                        (handle.id(), 1.0)
                    })
                });
            match tex {
                Some((id, aspect)) => paint_cover(painter, id, rect, aspect, t.radius.micro),
                None => {
                    // No pixels yet: the photo glyph, and the
                    // display fetch starts (the stream's rule:
                    // fetch on render while the tile is idle).
                    crate::widgets::paint_loading_block(
                        painter,
                        rect,
                        crate::theme::RADIUS_MICRO,
                        t,
                        (msg.id % 10) as usize,
                    );
                    if !media.textures.contains_key(&msg.id)
                        && !media.photo_fetch.contains_key(&msg.id)
                    {
                        actions.fetch_photos.push(msg.id);
                    }
                }
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                actions.view_photo = Some(msg.id);
            }
        }
        MessageKind::Video { secs, .. } if !view_once => {
            if let Some((id, aspect)) =
                crate::state::App::video_thumb_texture(media, live, ctx, msg.id)
            {
                // The frame's own aspect is the texture's; the
                // cell crops it like a photo.
                paint_cover(painter, id, rect, aspect, t.radius.micro);
            } else {
                crate::widgets::paint_loading_block(
                    painter,
                    rect,
                    crate::theme::RADIUS_MICRO,
                    t,
                    (msg.id % 10) as usize,
                );
            }
            // Play marker and duration: the cell leads to the
            // stream's player, and says so. Both ride the
            // media scrim with a white glyph, the stream video
            // tile's treatment: theme ink over a thumbnail
            // inverted with the scheme and vanished on bright
            // frames in the light scheme.
            painter.circle_filled(
                rect.center(),
                crate::icons::SIZE_CONTROL * 0.75,
                crate::tokens::media::DISC_SCRIM,
            );
            crate::icons::draw(
                painter,
                Icon::Play,
                rect.center(),
                crate::icons::SIZE_CONTROL,
                Color32::WHITE,
                crate::tokens::media::DISC_SCRIM,
            );
            painter.text(
                Pos2::new(rect.right() - 5.0, rect.bottom() - 5.0),
                egui::Align2::RIGHT_BOTTOM,
                format!("{}:{:02}", secs / 60, secs % 60),
                egui::FontId::proportional(tokens::TEXT_MICRO),
                Color32::WHITE,
            );
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                actions.locate = Some(msg.id);
            }
        }
        MessageKind::Sticker if !view_once => {
            match media.textures.get(&msg.id) {
                Some(handle) => {
                    let size = handle.size_vec2();
                    let scale =
                        (rect.width() / size.x.max(1.0)).min(rect.height() / size.y.max(1.0));
                    let fitted = Rect::from_center_size(rect.center(), size * scale);
                    painter.image(
                        handle.id(),
                        fitted,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                None => {
                    crate::widgets::paint_loading_block(
                        painter,
                        rect,
                        crate::theme::RADIUS_MICRO,
                        t,
                        (msg.id % 10) as usize,
                    );
                    if !media.sticker_fetch.contains_key(&msg.id) {
                        actions.fetch_stickers.push(msg.id);
                    }
                }
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                actions.locate = Some(msg.id);
            }
        }
        _ => {
            // View-once media and carousels: a placeholder cell
            // (the lock for view-once, the blocks glyph for a
            // carousel) that locates the message in the stream,
            // where its own rules apply. View-once content is
            // never painted here.
            let icon = if view_once { Icon::Lock } else { Icon::Blocks };
            crate::icons::draw(
                painter,
                icon,
                rect.center(),
                crate::icons::SIZE_CONTROL,
                rgb(t.text_faint),
                rgb(t.bg_panel_alt),
            );
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                actions.locate = Some(msg.id);
            }
        }
    }
    // Pointer feedback, painted last so it lies over whatever
    // the cell holds. The wash is
    // lighter than a list row's (it lies over imagery) and
    // crossfades on the shared factors.
    let cell_label = match core::model::PreviewMedia::of(&msg.kind) {
        Some(media) => format!("{}, {}", media.label(), msg.time),
        None => msg.time.clone(),
    };
    info_resp
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, cell_label.clone()));
    if info_resp.has_focus() {
        painter.rect_stroke(
            rect,
            CornerRadius::same(t.radius.micro),
            Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    let hov = cell_hov;
    let press = cell_press;
    if cell_focused {
        painter.rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(t.radius.micro),
            Stroke::new(1.5, rgb(t.accent)),
            egui::StrokeKind::Outside,
        );
    }
    // One wash at the stronger of the two alphas, so a
    // release crossfades back to the hover wash instead of
    // snapping it in after the press decays.
    let wash_a = (hov * 70.0).max(press * 115.0);
    if wash_a > 0.5 {
        painter.rect_filled(
            rect,
            CornerRadius::same(t.radius.micro),
            crate::theme::glass_wash(t, t.bg_panel_alt, wash_a as u8),
        );
    }
}

/// The Links section: one row per link, newest first, the
/// preview's title (or the host) over the URL. A click opens
/// the URL through the system opener.
pub(crate) fn links_section(ui: &mut egui::Ui, t: Tokens, source: &[Message]) {
    let rows: Vec<(&Message, String)> = core::model::gallery_links(source)
        .into_iter()
        .map(|link| (link.message, link.url))
        .collect();
    links_rows(ui, t, &rows);
}

/// The Links rows themselves: `rows` are the section's
/// links in source order; the rows paint newest first. A
/// click opens the URL through the system opener.
fn links_rows(ui: &mut egui::Ui, t: Tokens, rows: &[(&Message, String)]) {
    if rows.is_empty() {
        native_empty_state(
            ui,
            t,
            &crate::i18n::t("profile.gallery_links_empty"),
            &crate::i18n::t("profile.gallery_links_empty_body"),
        );
        return;
    }
    for (msg, url) in rows.iter().rev() {
        let url = url.as_str();
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::click());
        if !in_painted_window(rect, ui.clip_rect()) {
            ui.add_space(SP_HALF);
            continue;
        }
        let hov = crate::anim::hover_factor(ui, ("gallery_link_row", msg.id), resp.hovered());
        if hov > 0.001 {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(t.radius.small),
                crate::theme::glass_wash(t, t.bg_panel_alt, (hov * 115.0) as u8),
            );
        }
        let press = crate::anim::press_factor(
            ui,
            ("gallery_link_row", msg.id),
            resp.is_pointer_button_down_on(),
        );
        if press > 0.001 {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(t.radius.small),
                crate::theme::glass_wash(t, t.bg_panel_alt, (press * 170.0) as u8),
            );
        }
        let painter = ui.painter();
        let title = msg
            .link_preview
            .as_ref()
            .map(|p| p.title.trim())
            .filter(|title| !title.is_empty())
            .map_or_else(|| link_host(url), str::to_owned);
        let left = rect.left() + 10.0;
        let budget = (rect.width() - 20.0).max(0.0);
        let raw_title = title.clone();
        let title = crate::widgets::ellipsize(
            ui,
            &title,
            crate::theme::medium(tokens::profile::ROW_SIZE),
            budget,
        );
        painter.text(
            Pos2::new(left, rect.top() + 15.0),
            egui::Align2::LEFT_CENTER,
            title,
            crate::theme::medium(tokens::profile::ROW_SIZE),
            rgb(t.text_primary),
        );
        let url_text = crate::widgets::ellipsize(
            ui,
            url,
            egui::FontId::proportional(tokens::TEXT_CAPTION),
            budget,
        );
        painter.text(
            Pos2::new(left, rect.top() + 35.0),
            egui::Align2::LEFT_CENTER,
            url_text,
            egui::FontId::proportional(tokens::TEXT_CAPTION),
            rgb(t.accent),
        );
        let row_label = format!("{}, {}", raw_title, url);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, row_label.clone()));
        if resp.has_focus() {
            crate::widgets::paint_row_focus_ring(ui, t, rect);
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            // The URL is sender-controlled (a link preview or
            // message text), so it takes the same scheme
            // allowlist as every other chat link instead of
            // going straight to the system opener.
            crate::bubble::open_external_target(url);
        }
        ui.add_space(SP_HALF);
    }
}

/// The Docs section: one row per document, newest first, the
/// file's name over its size and date. A click downloads the
/// document through its bubble's own path; the context menu
/// carries the same message actions as a media cell.
pub(crate) fn docs_section(
    ui: &mut egui::Ui,
    t: Tokens,
    source: &[Message],
    in_channel: bool,
    actions: &mut GalleryActions,
) {
    let rows: Vec<&Message> = core::model::gallery_docs(source).into_iter().collect();
    docs_rows(ui, t, &rows, in_channel, actions);
}

/// The Docs rows themselves: `rows` are the section's
/// documents in source order; the rows paint newest first.
fn docs_rows(
    ui: &mut egui::Ui,
    t: Tokens,
    rows: &[&Message],
    in_channel: bool,
    actions: &mut GalleryActions,
) {
    if rows.is_empty() {
        native_empty_state(
            ui,
            t,
            &crate::i18n::t("profile.gallery_docs_empty"),
            &crate::i18n::t("profile.gallery_docs_empty_body"),
        );
        return;
    }
    for &msg in rows.iter().rev() {
        let MessageKind::Document { name, size_bytes, .. } = &msg.kind else {
            continue;
        };
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::click());
        if !in_painted_window(rect, ui.clip_rect()) {
            ui.add_space(SP_HALF);
            continue;
        }
        let hov = crate::anim::hover_factor(ui, ("gallery_doc_row", msg.id), resp.hovered());
        if hov > 0.001 {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(t.radius.small),
                crate::theme::glass_wash(t, t.bg_panel_alt, (hov * 115.0) as u8),
            );
        }
        let press = crate::anim::press_factor(
            ui,
            ("gallery_doc_row", msg.id),
            resp.is_pointer_button_down_on(),
        );
        if press > 0.001 {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(t.radius.small),
                crate::theme::glass_wash(t, t.bg_panel_alt, (press * 170.0) as u8),
            );
        }
        let painter = ui.painter();
        crate::icons::draw(
            painter,
            Icon::Document,
            Pos2::new(rect.left() + 18.0, rect.center().y),
            crate::icons::SIZE_CONTROL,
            rgb(t.text_secondary),
            rgb(t.bg_panel),
        );
        let left = rect.left() + 38.0;
        let budget = (rect.width() - 48.0).max(0.0);
        let fallback;
        let name = if name.is_empty() {
            fallback = crate::i18n::t("message.document");
            &fallback
        } else {
            name
        };
        let raw_name = name.to_owned();
        let name = crate::widgets::ellipsize(
            ui,
            name,
            crate::theme::medium(tokens::profile::ROW_SIZE),
            budget,
        );
        painter.text(
            Pos2::new(left, rect.top() + 15.0),
            egui::Align2::LEFT_CENTER,
            name,
            crate::theme::medium(tokens::profile::ROW_SIZE),
            rgb(t.text_primary),
        );
        let day = msg.day_label();
        let meta = if day.is_empty() || day == "Today" {
            format!("{} · {}", doc_size(*size_bytes), msg.time)
        } else {
            format!(
                "{} · {} · {}",
                doc_size(*size_bytes),
                crate::live::day_label_display(day),
                msg.time
            )
        };
        painter.text(
            Pos2::new(left, rect.top() + 35.0),
            egui::Align2::LEFT_CENTER,
            meta.clone(),
            egui::FontId::proportional(tokens::TEXT_CAPTION),
            rgb(t.text_secondary),
        );
        resp.clone().context_menu(|ui| item_context_menu(ui, t, msg, in_channel, actions));
        let row_label = format!("{}, {}", raw_name, meta);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, row_label.clone()));
        if resp.has_focus() {
            crate::widgets::paint_row_focus_ring(ui, t, rect);
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            actions.download = Some(msg.id);
        }
        ui.add_space(SP_HALF);
    }
}

#[cfg(test)]
mod tests {
    use super::{gallery_menu_rows, in_painted_window};
    use eframe::egui::{Pos2, Rect, Vec2};

    #[test]
    fn painted_window_covers_one_cell_past_the_clip() {
        let clip = Rect::from_min_size(Pos2::new(0.0, 100.0), Vec2::new(300.0, 400.0));
        let cell = |y: f32| Rect::from_min_size(Pos2::new(0.0, y), Vec2::splat(90.0));
        assert!(in_painted_window(cell(200.0), clip), "visible cell paints");
        assert!(in_painted_window(cell(500.0), clip), "next row down is ready");
        assert!(!in_painted_window(cell(700.0), clip), "far cells stay unresolved");
        assert!(!in_painted_window(cell(-300.0), clip), "far cells above stay unresolved");
    }

    #[test]
    fn gallery_menu_offers_message_actions_outside_channels() {
        let rows = gallery_menu_rows(false, false, false);
        assert!(rows.forward && rows.star && rows.download && rows.delete);
    }

    #[test]
    fn gallery_menu_never_forwards_or_downloads_view_once() {
        let rows = gallery_menu_rows(true, true, false);
        assert!(!rows.forward && !rows.download);
        assert!(rows.star && rows.delete);
    }

    #[test]
    fn gallery_menu_in_channel_keeps_only_download_and_own_delete() {
        let other = gallery_menu_rows(false, false, true);
        assert!(other.download);
        assert!(!other.forward && !other.star && !other.delete);
        let mine = gallery_menu_rows(false, true, true);
        assert!(mine.delete && !mine.forward && !mine.star);
    }
}

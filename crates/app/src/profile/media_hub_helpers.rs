//! Helpers for the media hub (`media_hub`): search
//! matching, (chat, message) key resolution, the search
//! field's geometry, the dim layer and the section body.
//! Split into their own module so the hub file stays
//! inside its module fence; everything here is a free
//! function over plain values and state slices.

use crate::icons::Icon;
use crate::profile::media_hub::HubItem;
use crate::profile::media_hub::EMPTY_ILLUSTRATION_BYTES;
use crate::state::GallerySection;
use crate::theme::{rgb, SP_1, SP_3};
use core::model::{Message, MessageKind};
use core::theme::Tokens;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Vec2};

/// Whether a message matches the hub search query: the
/// sender's name or the caption (an image or video
/// caption, a document's file name, or the body for link
/// carriers), case-insensitively.
pub(crate) fn hub_item_matches(msg: &Message, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    let caption = match &msg.kind {
        MessageKind::Image { caption, .. } | MessageKind::Video { caption, .. } => caption.as_str(),
        MessageKind::Document { name, .. } => name.as_str(),
        _ => msg.body.as_str(),
    };
    msg.sender.as_deref().is_some_and(|s| s.to_lowercase().contains(&q))
        || caption.to_lowercase().contains(&q)
        || msg.body.to_lowercase().contains(&q)
}

/// The hub item a (chat, message) pair names: message ids
/// are only unique within a chat, so the pair, never the
/// bare id, decides the match.
pub(crate) fn hub_item_by_key(items: &[HubItem], key: (u64, u64)) -> Option<HubItem> {
    items.iter().find(|i| (i.chat_id, i.msg.id) == key).cloned()
}

/// The search field's rect inside the hub header. On wide
/// panels it keeps its place beside the title block (the
/// fixed 300pt offset); on narrow panels that offset would
/// eat the whole field, so the field instead starts at the
/// title block's own left edge and spans the header (the
/// search state replaces the title block, as in the native
/// hub). The right edge always leaves room for Cancel.
pub(crate) fn search_field_rect(header_rect: Rect, panel_w: f32) -> Rect {
    let left =
        if panel_w >= 640.0 { header_rect.left() + 300.0 } else { header_rect.left() + 20.0 };
    Rect::from_min_max(
        Pos2::new(left, header_rect.top() + 14.0),
        Pos2::new(header_rect.right() - 84.0, header_rect.bottom() - 14.0),
    )
}

/// The search field's inner rect, where the text edit
/// lives: the horizontal inset is clamped to the field's
/// own width, so the usable text width never goes negative
/// on a narrow field.
pub(crate) fn search_field_inner(field_rect: Rect) -> Rect {
    let inset_x = (field_rect.width() / 2.0).clamp(0.0, 38.0);
    field_rect.shrink2(Vec2::new(inset_x, 6.0))
}

/// The empty-state illustration's texture, decoded once
/// and cached in the context's temp data.
pub(crate) fn empty_illustration(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique("media_hub_empty_illustration");
    ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)).or_else(|| {
        let tex = crate::media::decode_photo(ctx, EMPTY_ILLUSTRATION_BYTES);
        if let Some(tex) = &tex {
            ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
        }
        tex
    })
}

/// A plain text button in the hub header ("Cancel" in the
/// search and selection states).
pub(crate) fn header_text_button(ui: &mut egui::Ui, t: Tokens, label: &str) -> bool {
    let resp = ui
        .add(
            egui::Label::new(RichText::new(label).size(14.0).color(rgb(t.text_primary)))
                .sense(Sense::click()),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.clicked()
}

/// The hub's dim layer: paints the modal dim over the
/// whole window and reports whether it was clicked (a
/// click outside the panel closes the hub).
pub(crate) fn media_hub_dim_clicked(ctx: &egui::Context, screen: Rect) -> bool {
    let mut clicked = false;
    egui::Area::new(egui::Id::unique("media_hub_dim"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::ZERO)
        .show(ctx, |ui| {
            let resp = ui.allocate_rect(screen, Sense::click());
            ui.painter().rect_filled(screen, 0.0, crate::theme::modal_dim(1.0));
            if resp.clicked() {
                clicked = true;
            }
        });
    clicked
}

/// The hub's body for one section: the empty state when
/// the section has nothing, else the gallery's own rows.
/// A free function over the draw's disjoint state slices
/// (the items borrow the state's cache while the media
/// state is borrowed mutably), not an `App` method.
#[allow(clippy::too_many_arguments)]
pub(crate) fn media_hub_body(
    ui: &mut egui::Ui,
    t: Tokens,
    section: GallerySection,
    items: &[(u64, Message)],
    media: &mut crate::state::MediaState,
    live: Option<&crate::live::LiveSession>,
    demo_allowed: bool,
    selecting: bool,
    selected: &[(u64, u64)],
    actions: &mut crate::profile::gallery::GalleryActions,
    toggle_item: &mut Option<(u64, u64)>,
    open_item: &mut Option<HubItem>,
) {
    if items.is_empty() {
        match section {
            GallerySection::Media => {
                ui.add_space((ui.available_height() * 0.22).max(0.0));
                ui.vertical_centered(|ui| {
                    if let Some(tex) = empty_illustration(ui.ctx()) {
                        let size = tex.size_vec2();
                        let display_w = 139.0;
                        let display =
                            Vec2::new(display_w, display_w * size.y / size.x.max(1.0));
                        ui.add(egui::Image::new((tex.id(), display)));
                    }
                    ui.add_space(SP_3);
                    ui.label(
                        RichText::new(crate::i18n::t("profile.hub_empty_title"))
                            .size(20.0)
                            .color(rgb(t.text_primary)),
                    );
                    ui.add_space(SP_1);
                    ui.label(
                        RichText::new(crate::i18n::t("profile.hub_empty_body"))
                            .size(13.0)
                            .color(rgb(t.text_secondary)),
                    );
                });
            }
            GallerySection::Docs => crate::profile::gallery::native_empty_state(
                ui,
                t,
                &crate::i18n::t("profile.hub_docs_empty"),
                &crate::i18n::t("profile.hub_docs_empty_body"),
            ),
            GallerySection::Links => crate::profile::gallery::native_empty_state(
                ui,
                t,
                &crate::i18n::t("profile.hub_links_empty"),
                &crate::i18n::t("profile.hub_links_empty_body"),
            ),
        }
        return;
    }
    crate::widgets::show_scroll_area(
        ui,
        "media_hub_body",
        egui::ScrollArea::vertical(),
        |ui| {
            match section {
                GallerySection::Media => {
                    // The per-chat grid's cells at the
                    // dock's cell size, panel-fit columns.
                    let gap = 4.0;
                    let cell = 118.0;
                    let cols =
                        (((ui.available_width() + gap) / (cell + gap)).floor() as usize).max(1);
                    let ctx = ui.ctx().clone();
                    for row in items.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for item in row {
                                let mut cell_actions =
                                    crate::profile::gallery::GalleryActions::default();
                                let out = ui.allocate_ui(Vec2::splat(cell), |ui| {
                                    crate::profile::gallery::media_cell(
                                        ui,
                                        t,
                                        media,
                                        live,
                                        demo_allowed,
                                        &ctx,
                                        &item.1,
                                        cell,
                                        &mut cell_actions,
                                    );
                                });
                                actions.fetch_photos.extend(cell_actions.fetch_photos);
                                actions.fetch_stickers.extend(cell_actions.fetch_stickers);
                                let clicked = cell_actions.view_photo.is_some()
                                    || cell_actions.locate.is_some();
                                if selecting {
                                    // Selection marker disc at
                                    // the cell's top-left, filled
                                    // with a check when selected.
                                    let rect = out.response.rect;
                                    let centre =
                                        Pos2::new(rect.left() + 14.0, rect.top() + 14.0);
                                    let picked =
                                        selected.contains(&(item.0, item.1.id));
                                    if picked {
                                        ui.painter().circle_filled(centre, 10.0, rgb(t.accent));
                                        crate::icons::draw(
                                            ui.painter(),
                                            Icon::Check,
                                            centre,
                                            12.0,
                                            Color32::WHITE,
                                            rgb(t.accent),
                                        );
                                        ui.painter().rect_stroke(
                                            rect,
                                            CornerRadius::same(crate::theme::RADIUS_MICRO),
                                            Stroke::new(2.0_f32, rgb(t.accent)),
                                            egui::StrokeKind::Inside,
                                        );
                                    } else {
                                        ui.painter().circle_filled(
                                            centre,
                                            10.0,
                                            Color32::from_rgba_unmultiplied(0, 0, 0, 140),
                                        );
                                        ui.painter().circle_stroke(
                                            centre,
                                            10.0,
                                            Stroke::new(1.4_f32, Color32::WHITE),
                                        );
                                    }
                                    if clicked {
                                        *toggle_item = Some((item.0, item.1.id));
                                    }
                                } else if clicked {
                                    *open_item = Some(HubItem {
                                        chat_id: item.0,
                                        msg: item.1.clone(),
                                    });
                                }
                            }
                        });
                        ui.add_space(gap);
                    }
                }
                GallerySection::Docs => {
                    let mut sec_actions = crate::profile::gallery::GalleryActions::default();
                    crate::profile::gallery::docs_section_keyed(
                        ui,
                        t,
                        items,
                        &mut sec_actions,
                    );
                    if let Some(key) = sec_actions.locate_item {
                        if let Some(pair) =
                            items.iter().find(|p| (p.0, p.1.id) == key)
                        {
                            if selecting {
                                *toggle_item = Some(key);
                            } else {
                                *open_item = Some(HubItem {
                                    chat_id: pair.0,
                                    msg: pair.1.clone(),
                                });
                            }
                        }
                    }
                }
                GallerySection::Links => {
                    let mut sec_actions = crate::profile::gallery::GalleryActions::default();
                    crate::profile::gallery::links_section_keyed(
                        ui,
                        t,
                        items,
                        &mut sec_actions,
                        selecting,
                    );
                    // In selection mode a link click is a
                    // selection toggle, like the Media and
                    // Docs branches, never a browser open.
                    if selecting {
                        if let Some(key) = sec_actions.locate_item {
                            if items.iter().any(|p| (p.0, p.1.id) == key) {
                                *toggle_item = Some(key);
                            }
                        }
                    }
                }
            }
        },
    );
}

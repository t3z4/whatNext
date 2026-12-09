//! The Calls panel's Favorites section: the chats the user
//! marked as favorites (the same flag the chat list's
//! Favorites filter reads, persisted in the store and adopted
//! from the phone's app-state sync), drawn above the Recent
//! section the way the native panel draws them: a section
//! header with a green outline "See all" pill at its right,
//! and one row per favorite carrying a video and a phone
//! action at its trailing edge. Both actions start the real
//! call flow the Recent rows and the new call picker use
//! ([`App::call_chat_kind`]); the row itself opens the chat.
//! "See all" switches the panel to the full favorites list
//! in-panel (see `draw_calls_favorites_page` in the parent
//! module); the view flag is pure view state and rides egui
//! frame data, the status viewer's precedent, so it needs no
//! state partition entry.
//!
//! Only chats that can be called take part: channels carry
//! no call flow, and locked chats stay out, the same rule
//! the chat list's favorites count follows. A favorite with
//! no call history still lists here: the section is built
//! from the chat roster, never from the call log.

use crate::theme::rgb;
use crate::tokens;
use core::model::{Chat, ChatKind};
use eframe::egui::{self, CornerRadius, FontId, Pos2, Sense, Stroke, Vec2};

/// How many favorites the collapsed section shows before
/// "See all" becomes the door to the rest.
pub(super) const FAVORITES_COLLAPSED: usize = 3;

/// Rows of photo resolution kept around the painted range:
/// the first frame has no painted range yet, so it resolves
/// this many rows from the top, and later frames expand the
/// last painted range by this buffer on each side. Photo
/// resolution must stay inside this window: resolving the
/// whole call log synchronously decodes every caller's
/// picture on the UI thread, and once the distinct callers
/// outnumber the avatar texture cache the LRU evicts early
/// rows that the next frame decodes again, a per-frame
/// decode storm that hangs the panel on open.
const PHOTO_WINDOW: usize = 48;
const PHOTO_BUFFER: usize = 16;

/// The row range whose photos the caller should resolve
/// this frame: the last painted range for `salt`, expanded
/// by the buffer, or the top window before anything has
/// painted. Clamped to `total`.
pub(super) fn photo_window_range(
    ctx: &egui::Context,
    salt: &str,
    total: usize,
) -> std::ops::Range<usize> {
    let stored = ctx.data_mut(|d| {
        d.get_persisted::<(usize, usize)>(egui::Id::unique(("calls_photo_window", salt)))
    });
    let (start, end) = match stored {
        Some((start, end)) if start < total && end > start => {
            (start.saturating_sub(PHOTO_BUFFER), end.saturating_add(PHOTO_BUFFER))
        }
        _ => (0, PHOTO_WINDOW),
    };
    start.min(total)..end.min(total).max(start.min(total))
}

/// Records the range a virtualized list just painted, so
/// the next frame resolves photos for exactly that window.
pub(super) fn store_painted_range(ctx: &egui::Context, salt: &str, range: &std::ops::Range<usize>) {
    ctx.data_mut(|d| {
        d.insert_persisted(egui::Id::unique(("calls_photo_window", salt)), (range.start, range.end))
    });
}

/// The favorite chats the Calls surfaces may offer, in
/// roster order: favorite, unlocked, callable (not a
/// channel), and matching the panel search when one is
/// typed (the query arrives trimmed and lowercased, the
/// same normalization the Recent filter applies).
pub(super) fn favorite_chats<'a>(chats: &'a [Chat], query: &str) -> Vec<&'a Chat> {
    chats
        .iter()
        .filter(|c| c.favorite && !c.locked && c.kind != ChatKind::Channel)
        .filter(|c| query.is_empty() || title_matches_query(&c.title, query))
        .collect()
}

/// Whether `title` contains the already-lowercased `query`,
/// case-insensitively. The panels re-run this per row per
/// frame while a search is typed, so the common ASCII title
/// is matched in place instead of allocating a lowercased
/// copy of every title on every frame; a non-ASCII title
/// keeps the exact Unicode lowercase semantics.
pub(super) fn title_matches_query(title: &str, query: &str) -> bool {
    if title.is_ascii() && query.is_ascii() {
        let (hay, needle) = (title.as_bytes(), query.as_bytes());
        needle.is_empty()
            || hay.windows(needle.len()).any(|window| window.eq_ignore_ascii_case(needle))
    } else {
        title.to_lowercase().contains(query)
    }
}

/// The favorites as identity clones: row paint needs no
/// message history, and cloning it every frame is what
/// hung the panel on open.
pub(super) fn favorite_identities(chats: &[Chat], query: &str) -> Vec<Chat> {
    favorite_chats(chats, query).into_iter().map(Chat::identity_clone).collect()
}

/// What one pass over the favorites surfaces can ask the
/// panel to do: open a chat, start a call (chat id, video
/// flag), or switch between the collapsed section and the
/// full list.
#[derive(Default)]
pub(super) struct FavoriteActions {
    pub(super) open: Option<u64>,
    pub(super) call: Option<(u64, bool)>,
    pub(super) see_all: bool,
    pub(super) back: bool,
}

impl FavoriteActions {
    /// Folds another pass's outcomes into this one, keeping
    /// the first open and call asks (a frame acts on one).
    pub(super) fn absorb(&mut self, other: FavoriteActions) {
        if self.open.is_none() {
            self.open = other.open;
        }
        if self.call.is_none() {
            self.call = other.call;
        }
        self.see_all |= other.see_all;
        self.back |= other.back;
    }
}

/// The full-list view flag: pure view state in egui
/// persisted data (temp data is cleared each frame, so
/// it cannot carry a view across frames), read at the
/// top of the panel draw and written by the sections
/// See all pill and the full lists back button.
pub(super) fn favorites_all_open(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| {
        d.get_persisted::<bool>(egui::Id::unique("calls_favorites_all")).unwrap_or(false)
    })
}

pub(super) fn set_favorites_all_open(ctx: &egui::Context, open: bool) {
    ctx.data_mut(|d| d.insert_persisted(egui::Id::unique("calls_favorites_all"), open));
}

/// The native section's "See all": a pill with a green
/// outline and a green label on the panel fill, hand-painted
/// like the shared chips so hover and press crossfade
/// through the animation helpers instead of snapping.
fn green_outline_pill(ui: &mut egui::Ui, t: core::theme::Tokens, label: &str) -> egui::Response {
    let font = FontId::proportional(tokens::rich::BODY_SIZE);
    let text_size = ui
        .ctx()
        .fonts_mut(|f| f.layout_no_wrap(label.to_owned(), font.clone(), rgb(t.accent)).size());
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(text_size.x + 24.0, 28.0), Sense::click());
    let hov = crate::anim::hover_factor(ui, ("calls_see_all", label), response.hovered());
    let fill = core::theme::mix(t.bg_panel, core::theme::hover_step(t.bg_panel), hov);
    let radius = CornerRadius::same((rect.height() / 2.0).round() as u8);
    let painter = ui.painter();
    painter.rect_filled(rect, radius, rgb(fill));
    painter.rect_stroke(rect, radius, Stroke::new(1.0, rgb(t.accent)), egui::StrokeKind::Inside);
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, label, font, rgb(t.accent));
    let pill_label = label.to_owned();
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, pill_label.clone()));
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A panel section header in the native treatment the
/// portrait slice already uses for "Recent" (semibold 15 in
/// the primary color), with the "See all" pill at the right
/// edge when the caller offers one. Returns the pill's
/// click.
pub(super) fn section_header(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    label: &str,
    see_all: bool,
) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label)
                .font(crate::theme::semibold(tokens::rich::ROW_SIZE))
                .color(rgb(t.text_primary)),
        );
        if see_all {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if green_outline_pill(ui, t, &crate::i18n::t("calls.see_all")).clicked() {
                    clicked = true;
                }
            });
        }
    });
    clicked
}

/// One favorite row: avatar and name, with the video and
/// phone actions at the trailing edge in the native order
/// (video first). The actions start real calls through the
/// same outcome the picker rows produce; the row body opens
/// the chat. The video action follows the picker's rule: it
/// is not offered on Windows, where the camera crate is a
/// no-op and a video call could never open a camera.
pub(super) fn draw_favorite_row(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    chat: &Chat,
    photo: crate::widgets::AvatarPhoto,
    nav_index: Option<usize>,
) -> FavoriteActions {
    let mut actions = FavoriteActions::default();
    let row =
        crate::widgets::list_row_std(ui, t, ("call_favorite_row", chat.id), false, Sense::click());
    crate::widgets::list_nav_register_at(ui, &row.response, nav_index);
    let rect = row.rect;
    let painter = ui.painter();
    crate::widgets::paint_chat_avatar_state(
        painter,
        row.avatar_center(),
        crate::chat_list::AVATAR_R,
        chat,
        photo,
    );
    let text_left = rect.left() + crate::chat_list::TEXT_X;
    let name_budget = (rect.right() - 88.0 - text_left).max(0.0);
    let name_text = crate::widgets::ellipsize(
        ui,
        &chat.title,
        crate::theme::medium(tokens::rich::ROW_SIZE),
        name_budget,
    );
    painter.text(
        Pos2::new(text_left, rect.center().y),
        egui::Align2::LEFT_CENTER,
        name_text,
        crate::theme::medium(tokens::rich::ROW_SIZE),
        rgb(t.text_primary),
    );
    // Trailing actions, phone at the edge and video inside
    // it, each in its own click zone over the row's.
    let mut zones: Vec<(bool, f32, crate::icons::Icon, &'static str)> =
        vec![(false, rect.right() - 22.0, crate::icons::Icon::Phone, "calls.voice")];
    if !cfg!(target_os = "windows") {
        zones.push((true, rect.right() - 58.0, crate::icons::Icon::Video, "calls.video"));
    }
    for (video, cx, icon, label_key) in zones {
        let zone = egui::Rect::from_center_size(Pos2::new(cx, rect.center().y), Vec2::splat(34.0));
        let resp =
            ui.interact(zone, egui::Id::unique(("call_favorite", chat.id, video)), Sense::click());
        if resp.hovered() {
            painter.circle_filled(zone.center(), 17.0, rgb(t.bg_panel_alt));
        }
        crate::icons::draw(
            painter,
            icon,
            zone.center(),
            crate::icons::SIZE_MENU,
            rgb(t.text_secondary),
            rgb(t.bg_panel),
        );
        let zone_label = format!("{}, {}", crate::i18n::t(label_key), chat.title);
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, zone_label.clone())
        });
        if resp.has_focus() {
            painter.circle_stroke(zone.center(), 16.25, egui::Stroke::new(1.5_f32, rgb(t.accent)));
        }
        let resp = resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(crate::i18n::t(label_key));
        if resp.clicked() {
            actions.call = Some((chat.id, video));
        }
    }
    let row_label = chat.title.clone();
    row.response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, row_label.clone()));
    if row.response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
        && actions.call.is_none()
    {
        actions.open = Some(chat.id);
    }
    actions
}

/// The collapsed Favorites section: the header, then up to
/// [`FAVORITES_COLLAPSED`] rows. The "See all" pill is part
/// of the section header's native anatomy (N24), so it is
/// offered whenever the section renders, even when the cap
/// hides nothing: with three or fewer favorites the full
/// list behind it repeats the rows already here, which is
/// what the native panel does.
pub(super) fn draw_favorites_section(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    favorites: &[Chat],
    photos: &std::collections::HashMap<u64, crate::widgets::AvatarPhoto>,
) -> FavoriteActions {
    let mut actions = FavoriteActions::default();
    if section_header(ui, t, &crate::i18n::t("calls.favorites"), true) {
        actions.see_all = true;
    }
    ui.add_space(crate::theme::SP_1);
    for chat in favorites.iter().take(FAVORITES_COLLAPSED) {
        let row_actions =
            draw_favorite_row(ui, t, chat, photos.get(&chat.id).copied().unwrap_or_default(), None);
        if row_actions.open.is_some() {
            actions.open = row_actions.open;
        }
        if row_actions.call.is_some() {
            actions.call = row_actions.call;
        }
    }
    actions
}

/// The Recent list, virtualized: only the painted range
/// is laid out, however long the call log grows. Returns
/// the clicked row's chat and kind, and the content
/// bottom the panel footer placement reads.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_recent_rows(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    salt: &str,
    rows: &[super::CallRow],
    chats: &[Chat],
    photos: &std::collections::HashMap<u64, crate::widgets::AvatarPhoto>,
    nav_inset: f32,
    nav_offset: usize,
) -> (Option<(u64, super::CallKind)>, f32) {
    let mut open = None;
    let mut painted = 0..0;
    // A navigation target outside the painted range
    // scrolls into the viewport first, then takes focus
    // on the frame its row paints.
    let mut area = egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .content_margin(egui::Margin { bottom: nav_inset as i8, ..Default::default() });
    if let Some(offset) = crate::widgets::list_nav_pending_offset(
        ui.ctx(),
        "calls_panel",
        64.0,
        ui.spacing().item_spacing.y,
        ui.available_height(),
        nav_offset,
    ) {
        area = area.vertical_scroll_offset(offset);
    }
    let out = crate::widgets::show_scroll_rows_at_panel_edge(
        ui,
        salt,
        area,
        64.0,
        rows.len(),
        |ui, range| {
            painted = range.clone();
            for (idx, row) in rows.iter().enumerate().skip(range.start).take(range.len()) {
                let chat = chats.iter().find(|c| c.id == row.entry.chat_id);
                let photo = chat.map_or(crate::widgets::AvatarPhoto::Absent, |c| {
                    photos.get(&c.id).copied().unwrap_or_default()
                });
                if super::draw_call_row(ui, t, &row.entry, row.count, chat, photo, nav_offset + idx)
                {
                    open = Some((row.entry.chat_id, row.entry.kind));
                }
            }
        },
    );
    store_painted_range(ui.ctx(), salt, &painted);
    (open, out.inner_rect.top() + out.content_size.y)
}

/// Opens the Calls panel's arrow-key walk: the favorites
/// section first, then Recent, with ArrowDown entering
/// from the search field. Returns how many favorites the
/// collapsed section shows, the Recent rows' index offset
/// in the walk.
pub(super) fn calls_panel_nav_begin(
    ui: &egui::Ui,
    favorites: usize,
    recent: usize,
    viewport_h: f32,
) -> usize {
    let fav_shown = favorites.min(FAVORITES_COLLAPSED);
    crate::widgets::list_nav_begin(
        ui.ctx(),
        "calls_panel",
        Some(egui::Id::unique("calls_search")),
        Some(fav_shown + recent),
        viewport_h,
    );
    fav_shown
}

/// Opens the full Favorites list's arrow-key walk and
/// returns its scroll area, scrolled to a navigation
/// target outside the painted range when one waits.
pub(super) fn favorites_page_area(
    ui: &egui::Ui,
    favorites: usize,
    nav_inset: f32,
) -> egui::ScrollArea {
    crate::widgets::list_nav_begin(
        ui.ctx(),
        "calls_favorites_page",
        None,
        Some(favorites),
        ui.available_height(),
    );
    let mut area = egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .content_margin(egui::Margin { bottom: nav_inset as i8, ..Default::default() });
    if let Some(offset) = crate::widgets::list_nav_pending_offset(
        ui.ctx(),
        "calls_favorites_page",
        64.0,
        ui.spacing().item_spacing.y,
        ui.available_height(),
        0,
    ) {
        area = area.vertical_scroll_offset(offset);
    }
    area
}

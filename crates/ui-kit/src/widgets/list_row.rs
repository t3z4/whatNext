//! The shared list row: one component for every left-panel row
//! built on the chat row's anatomy (chat list, global search
//! hits, starred, calls, updates/status, communities).
//!
//! Why one component: five-plus panels need the same row;
//! hand-painted copies would drift into different
//! hover-wash dialects. This component owns the row height and
//! padding geometry, the avatar slot, the title/snippet/meta
//! layout positions, and the state washes, so a panel only
//! supplies its own content for those slots.
//!
//! State washes are one uniform OPAQUE step wash (owner vote C
//! for rows): hover is the hover step of the row's resting
//! surface, pressed is its pressed step, and the selected
//! row rests on the ladder's top rung with the same two
//! steps running from there. No translucent wash remains on
//! any row this component paints.

use crate::theme::rgb;
use crate::tokens::{TEXT_BODY, TEXT_CAPTION};
use core::theme::Tokens;
use egui::{self, CornerRadius, FontId, Pos2, Sense, Stroke, Vec2};

/// Shared list-row metrics: the one geometry every row built on
/// the chat row's anatomy uses, so the rows can never drift
/// apart. The values are the compact list metrics (owner's
/// compact pass, 1 Dec 2026): a 64 px row carrying a 44 px
/// avatar, the title line centred 22 px down and the snippet
/// line 44 px down. All values are in points, relative to the
/// row rect.
pub const ROW_H: f32 = 64.0;
/// Height of a row that carries a community parent line
/// (three text lines instead of two). Measured on the native
/// references (image-5632bfe4 and image-b1283f27): two-line
/// rows pitch 94-95 px in those frames while three-line rows
/// pitch 119-122 px, a ratio of about 1.27, so a parent-line
/// row stands 64 * 1.27, about 81 px, against the standard
/// 64. The three lines keep the standard rows' line spacing:
/// the parent line centres 20 px down (a title line's 22
/// pulled slightly up, as measured), the title 42 and the
/// snippet 64.
pub const PARENT_ROW_H: f32 = 81.0;
/// Parent line centre y offset in a parent-line row.
pub const PARENT_LINE_DY: f32 = 20.0;
/// Title line centre y offset in a parent-line row.
pub const PARENT_TITLE_DY: f32 = 42.0;
/// Snippet line centre y offset in a parent-line row.
pub const PARENT_SNIPPET_DY: f32 = 64.0;
/// Avatar centre x offset from the row's left edge.
pub const AVATAR_CX: f32 = 32.0;
/// Avatar radius.
pub const AVATAR_R: f32 = 22.0;
/// Text column x offset from the row's left edge.
pub const TEXT_X: f32 = 68.0;
/// Title line centre y offset from the row's top edge.
pub const TITLE_DY: f32 = 22.0;
/// Snippet line centre y offset from the row's top edge.
pub const SNIPPET_DY: f32 = 44.0;
/// Height of a compact entry row (the chat list's Archived
/// entry): one line, no snippet slot.
pub const ENTRY_ROW_H: f32 = 44.0;

/// Paints one row's state wash: the uniform opaque step wash.
/// `pressed` is passed in rather than read from the response
/// because one caller (the managed-group row) derives its press
/// from a sub-rect of the row, short of its kebab slot.
pub fn paint_list_row_wash_with_press(
    ui: &mut egui::Ui,
    t: Tokens,
    rect: egui::Rect,
    key: impl std::hash::Hash + std::fmt::Debug + Clone,
    selected: bool,
    hovered: bool,
    pressed: bool,
) -> egui::Color32 {
    // The factors run in both selection states: skipping
    // them while selected left stale values behind, so the
    // wash snapped when the row lost selection under a
    // parked pointer, and the selected row itself gave no
    // hover or press answer at all.
    let hov = crate::anim::hover_factor(ui, ("list_row", key.clone()), hovered);
    let press = crate::anim::press_factor(ui, ("list_row", key), pressed);
    // The selected row rests on the ladder's top rung, the
    // pinned `bg_search` token: measured on the native app,
    // the open conversation's row is the LIGHTEST panel-side
    // step (#2E2F2F on dark), not a pressed step down. Hover
    // and press step from that resting fill like every other
    // control, so the open row still answers the pointer.
    let rest = if selected { t.bg_search } else { t.bg_panel };
    if !selected && hov <= 0.001 && press <= 0.001 {
        return rgb(rest);
    }
    let fill = super::wash_fill(
        rest,
        core::theme::hover_step(rest),
        core::theme::pressed_step(rest),
        hov,
        press,
    );
    let surface = rgb(fill);
    ui.painter().rect_filled(rect, CornerRadius::same(t.radius.small), surface);
    surface
}

/// Paints the state wash for a row whose press state is its
/// response's own pointer-down state (the common case).
pub fn paint_list_row_wash(
    ui: &mut egui::Ui,
    t: Tokens,
    rect: egui::Rect,
    resp: &egui::Response,
    key: impl std::hash::Hash + std::fmt::Debug + Clone,
    selected: bool,
) -> egui::Color32 {
    let surface = paint_list_row_wash_with_press(
        ui,
        t,
        rect,
        key,
        selected,
        resp.hovered(),
        resp.is_pointer_button_down_on(),
    );
    if resp.has_focus() {
        paint_row_focus_ring(ui, t, rect);
    }
    surface
}

/// Paints the shared keyboard focus ring inside a row rect:
/// 1.5 px accent, reading apart from selection and hover.
/// Rows whose click targets are sub-rects of the row (the
/// managed-group row's open area and kebab) paint it on the
/// focused sub-rect through this same entry point, so every
/// row's focus reads in one language.
pub fn paint_row_focus_ring(ui: &egui::Ui, t: Tokens, rect: egui::Rect) {
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(t.radius.small),
        Stroke::new(1.5_f32, rgb(t.accent)),
        egui::StrokeKind::Inside,
    );
}

/// One allocated list row: its rect and response plus the
/// shared slot positions every row content paints into.
pub struct ListRow {
    pub rect: egui::Rect,
    pub response: egui::Response,
    /// The row's actual painted background (the selected,
    /// hover or press wash, or the panel color at rest), for
    /// content that must blend into the row's own surface.
    pub surface: egui::Color32,
}

impl ListRow {
    /// The avatar slot's centre: every row's avatar, icon or
    /// cover glyph centres on this one point.
    pub fn avatar_center(&self) -> Pos2 {
        Pos2::new(self.rect.left() + AVATAR_CX, self.rect.center().y)
    }

    /// The text column's left edge.
    pub fn text_left(&self) -> f32 {
        self.rect.left() + TEXT_X
    }

    /// The title line's paint position.
    pub fn title_pos(&self) -> Pos2 {
        Pos2::new(self.text_left(), self.rect.top() + TITLE_DY)
    }

    /// The snippet line's paint position.
    pub fn snippet_pos(&self) -> Pos2 {
        Pos2::new(self.text_left(), self.rect.top() + SNIPPET_DY)
    }
}

/// Allocates a full-width row of `height` and paints its state
/// wash. This is the one entry point panels use for a row built
/// on the shared anatomy.
pub fn list_row(
    ui: &mut egui::Ui,
    t: Tokens,
    key: impl std::hash::Hash + std::fmt::Debug + Clone,
    height: f32,
    selected: bool,
    sense: Sense,
) -> ListRow {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), sense);
    let surface = paint_list_row_wash(ui, t, rect, &response, key, selected);
    if response.has_focus() {
        // Keyboard focus on a row: the shared 1.5 px accent
        // ring inside the wash, the menu rows' idiom, so
        // tabbing through a list is visible.
        ui.painter().rect_stroke(
            rect.shrink(0.75),
            CornerRadius::same(t.radius.small),
            egui::Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    ListRow { rect, response, surface }
}

/// Allocates a standard-height ([`ROW_H`]) row and paints its
/// state wash.
pub fn list_row_std(
    ui: &mut egui::Ui,
    t: Tokens,
    key: impl std::hash::Hash + std::fmt::Debug + Clone,
    selected: bool,
    sense: Sense,
) -> ListRow {
    list_row(ui, t, key, ROW_H, selected, sense)
}

/// Paints a row's title line into the shared title slot,
/// ellipsized to `budget`, and returns the painted rect (rows
/// with badges after the title measure from it).
pub fn paint_row_title(
    ui: &mut egui::Ui,
    row: &ListRow,
    text: &str,
    font: FontId,
    color: egui::Color32,
    budget: f32,
) -> egui::Rect {
    let shown = core::bidi::display(&crate::widgets::ellipsize(ui, text, font.clone(), budget));
    ui.painter().text(row.title_pos(), egui::Align2::LEFT_CENTER, shown, font, color)
}

/// Paints a row's snippet line into the shared snippet slot,
/// ellipsized to the width between the text column and
/// `right_limit`. An empty snippet paints nothing.
pub fn paint_row_snippet(
    ui: &mut egui::Ui,
    row: &ListRow,
    text: &str,
    font: FontId,
    color: egui::Color32,
    right_limit: f32,
) {
    if text.is_empty() {
        return;
    }
    let budget = (right_limit - row.text_left()).max(0.0);
    let shown = core::bidi::display(&crate::widgets::ellipsize(ui, text, font.clone(), budget));
    if !shown.is_empty() {
        ui.painter().text(row.snippet_pos(), egui::Align2::LEFT_CENTER, shown, font, color);
    }
}

/// One compact entry row of the chat list (Archived and its
/// portrait sibling): a glyph in the avatar
/// slot, a one-line label in the text column, and a count at
/// the right edge, on the shared wash. Returns the row response.
pub fn entry_row(
    ui: &mut egui::Ui,
    t: Tokens,
    key: impl std::hash::Hash + std::fmt::Debug + Clone,
    icon: crate::icons::Icon,
    label: &str,
    count: &str,
) -> egui::Response {
    let row = list_row(ui, t, key, ENTRY_ROW_H, false, Sense::click());
    crate::icons::draw(
        ui.painter(),
        icon,
        row.avatar_center(),
        crate::icons::SIZE_CONTROL,
        rgb(t.text_secondary),
        rgb(t.bg_panel),
    );
    // The label ellipsizes before the count: unbounded, a
    // long localized entry name painted under the count
    // in a narrow panel.
    let count_w = ui
        .ctx()
        .fonts_mut(|f| {
            f.layout_no_wrap(
                count.to_owned(),
                FontId::proportional(TEXT_CAPTION),
                rgb(t.text_faint),
            )
        })
        .size()
        .x;
    let budget = (row.rect.right() - 6.0 - count_w - 8.0 - row.text_left()).max(0.0);
    let shown = crate::widgets::ellipsize(ui, label, crate::theme::medium(TEXT_BODY), budget);
    ui.painter().text(
        Pos2::new(row.text_left(), row.rect.center().y),
        egui::Align2::LEFT_CENTER,
        shown,
        crate::theme::medium(TEXT_BODY),
        rgb(t.text_primary),
    );
    ui.painter().text(
        Pos2::new(row.rect.right() - 6.0, row.rect.center().y),
        egui::Align2::RIGHT_CENTER,
        count,
        FontId::proportional(TEXT_CAPTION),
        rgb(t.text_faint),
    );
    let row_label = if count.is_empty() { label.to_owned() } else { format!("{label}, {count}") };
    row.response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, row_label.clone()));
    // List rows keep the default arrow cursor, like native
    // no pointing hand on rows.
    row.response
}

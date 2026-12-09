//! Popup menu rows: the one row style for context menus and popup menus.
//!
//! Menu width rule (native content width, COVERAGE A1-18): a menu
//! is as wide as its longest row's content plus the row padding,
//! clamped to [`MENU_MIN_W`]..=[`MENU_MAX_W`] for standard rows
//! ([`MENU_WIDE_MAX_W`] for the stacked rows, whose title and
//! description are sender-controlled). No menu takes the width of
//! its plumbing: egui offers an unsized popup or area
//! `Spacing::default_area_size` (600 pt), and a row that allocates
//! `available_width()` renders the whole menu at that width. The
//! rows below therefore resolve their width through
//! [`menu_row_width`]: on a sizing pass (egui runs one when a
//! popup opens) a row claims only its measured content width, so
//! the popup sizes to the widest row; on a normal pass a row
//! fills the width the popup settled on, so every row stays
//! clickable across the full menu width. Inside a fixed-width
//! sheet (the caller set an explicit width) a row fills that
//! width, exactly as before.

use crate::anim::menu_transform;
use crate::theme::rgb;
use crate::tokens::{widgets, TEXT_BODY2, TEXT_CAPTION, TEXT_LABEL};
use core::theme::{Rgb, Tokens};
use egui::{self, FontId};

#[path = "menus_nav.rs"]
mod nav;
use nav::{menu_nav_begin, menu_nav_close, menu_nav_end, menu_nav_register};

/// Opens the keyboard-navigation scope for a hand-rolled
/// menu area (the chat row menu and its submenu flyout,
/// which paint their own frames instead of riding
/// [`menu_popup`]): rows painted until [`menu_scope_end`]
/// register into it, and the arrows, Home, End and Tab
/// answer against them exactly as in a shell menu.
/// `anchor` is the trigger the arrows enter from; a
/// submenu flyout anchors on its parent row, so ArrowRight
/// from that row enters the flyout at its first row once
/// the flyout stands open.
pub fn menu_scope_begin(ctx: &egui::Context, key: &str, anchor: Option<egui::Id>) {
    menu_nav_begin(ctx, egui::Id::unique(("menu_nav", key)), anchor, true);
}

/// Closes the scope [`menu_scope_begin`] pushed.
pub fn menu_scope_end(ctx: &egui::Context, key: &str) {
    menu_nav_end(ctx, egui::Id::unique(("menu_nav", key)));
}

/// The hand-rolled menu closed: focus returns to the
/// widget that held it when the menu opened, the shell
/// menus' rule.
pub fn menu_scope_close(ctx: &egui::Context, key: &str, anchor: Option<egui::Id>) {
    menu_nav_close(ctx, egui::Id::unique(("menu_nav", key)), anchor);
}

/// The narrowest a popup menu's inner width (inside the frame)
/// may be. The native kebab is compact and vertical: it hugs
/// its longest label (owner, 9 Dec 2026, the 200 pt floor read
/// as an ugly wide slab beside it), so the floor only keeps a
/// two-row menu from collapsing to a sliver.
pub const MENU_MIN_W: f32 = 168.0;

/// The widest a standard popup menu's inner width may be. The
/// menu frame pads only vertically, so a capped menu totals
/// 256 pt, inside the native menu family; a longer label
/// truncates with an ellipsis instead of widening the menu
/// past it.
pub const MENU_MAX_W: f32 = 256.0;

/// The attach menu's icon disc: a 32 pt coloured disc in the
/// 41 pt disc row, carrying an 18 pt white glyph (the native
/// glyph reads a little over half the disc). The row stands
/// on the chat-row context menu's measured native metrics
/// (owner frame S7: 41 pt pitch, icon centre 30 pt from the
/// menu edge, label at 52 pt in regular 14 pt), so the two
/// menus a right-click and the attach button open share one
/// density instead of the attach menu reading cramped beside
/// it. The exact native disc diameter is UNVERIFIED
/// ; the fit to the row is what this pins.
pub const MENU_DISC_D: f32 = 32.0;
/// The glyph size on an attach menu disc.
pub const MENU_DISC_GLYPH: f32 = 18.0;
/// The attach disc row's height: the context menu's 41 pt
/// pitch (S7), not the standard row's 32 pt.
pub const MENU_DISC_ROW_H: f32 = 41.0;

/// The standard menu row height (32 pt): text and icon rows
/// and the stacked rows' single line share it, so a menu's
/// height is its row count times this plus the frame
/// margins. The attach disc rows stand taller
/// ([`MENU_DISC_ROW_H`]).
pub const MENU_ROW_H: f32 = 32.0;

/// The cap for the stacked rows (a list message's pickable
/// rows): their text is sender-controlled and wraps, so the
/// sheet they live in may run wider than a standard menu, up
/// to the 400 pt sheet width the choice dialog sets.
pub const MENU_WIDE_MAX_W: f32 = 400.0;

/// An offered width at or above this cannot be a real menu
/// parent in this app (the widest menu sheet is 400 pt); it is
/// egui's unsized default (600 pt) reaching a menu that no
/// sizing pass ran for, so the row falls back to its content
/// width and lets the area shrink around the rows.
const UNSIZED_OFFER_W: f32 = 480.0;

/// The width one menu row claims, resolved from the width its
/// parent offers and the row's measured content width. Pure, so
/// the rule is testable without a Ui; [`menu_row_width`] feeds
/// it the live values.
fn resolve_menu_width(offered: f32, content_w: f32, cap: f32, sizing_pass: bool) -> f32 {
    let content = content_w.clamp(MENU_MIN_W, cap);
    if sizing_pass || offered > UNSIZED_OFFER_W {
        return content;
    }
    if offered >= content {
        // The popup already settled on a width (its sizing
        // pass, or a caller's explicit width): fill it, capped
        // so a wide sheet's rows stay menu-like.
        offered.min(MENU_WIDE_MAX_W)
    } else {
        // A parent narrower than the content: never overflow
        // it; the label truncates at the row's edge instead.
        offered
    }
}

fn menu_row_width(ui: &egui::Ui, content_w: f32, cap: f32) -> f32 {
    resolve_menu_width(ui.available_width(), content_w, cap, ui.is_sizing_pass())
}

/// The laid-out width of one line of text in the given font,
/// measured through the painter's own layout so the menu width
/// tracks the real glyphs, not a per-character estimate.
fn text_w(ui: &egui::Ui, text: &str, font: FontId) -> f32 {
    ui.painter().layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE).size().x
}

/// Paints a row label at `x`, vertically centred in the row,
/// truncating with an ellipsis when the label is wider than
/// `max_w` (the native behaviour past a menu's maximum width)
/// instead of painting past the menu's edge.
fn paint_row_label(ui: &egui::Ui, rect: egui::Rect, x: f32, max_w: f32, label: &str, color: Rgb) {
    paint_row_label_font(ui, rect, x, max_w, label, color, crate::theme::medium(TEXT_LABEL));
}

/// [`paint_row_label`] in a caller font: the attach disc rows
/// label in the context menu's regular 14 pt, the standard
/// rows in medium 12 pt.
fn paint_row_label_font(
    ui: &egui::Ui,
    rect: egui::Rect,
    x: f32,
    max_w: f32,
    label: &str,
    color: Rgb,
    font: FontId,
) {
    let mut job = egui::text::LayoutJob::single_section(
        label.to_owned(),
        egui::TextFormat { font_id: font, color: rgb(color), ..Default::default() },
    );
    job.wrap =
        egui::text::TextWrapping::from_wrap_mode_and_width(egui::TextWrapMode::Truncate, max_w);
    let galley = ui.painter().layout_job(job);
    let y = rect.center().y - galley.size().y / 2.0;
    ui.painter().galley(egui::pos2(x, y), galley, rgb(color));
}

/// The sense a menu row allocates with: click normally, hover
/// only inside a disabled scope, so a menu playing its exit
/// animation (drawn disabled) can never be clicked through.
fn menu_sense(ui: &egui::Ui) -> egui::Sense {
    if ui.is_enabled() {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    }
}

/// Paints one menu row's hover and pressed wash through the
/// shared animation factors, so menu rows crossfade on the
/// motion system's HOVER and PRESS durations (and snap
/// instantly under Motion Off) like every other row and button,
/// instead of snapping between hard fills.
fn menu_wash(ui: &mut egui::Ui, t: Tokens, rect: egui::Rect, resp: &egui::Response, key: &str) {
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::MenuItem, ui.is_enabled(), key.to_owned())
    });
    let hov = crate::anim::hover_factor(ui, ("menu_row", key), resp.hovered());
    let press = crate::anim::press_factor(ui, ("menu_row", key), resp.is_pointer_button_down_on());
    if let Some(fill) = menu_wash_fill(t, hov, press) {
        ui.painter().rect_filled(rect, egui::CornerRadius::same(t.radius.micro), rgb(fill));
    }
}

/// The wash fill for one menu row state, mixed off the
/// popup surface the row actually sits on toward the
/// search rung. The panel-to-panel-alt mix it replaces
/// painted white on white in the light scheme (both rungs
/// are white there), so kebab and popup rows gave no
/// hover feedback at all in that scheme. The mixes chain
/// rest to hover to pressed, so releasing a press or
/// dragging off a held row crossfades instead of snapping.
fn menu_wash_fill(t: Tokens, hov: f32, press: f32) -> Option<Rgb> {
    if hov <= 0.001 && press <= 0.001 {
        return None;
    }
    let surface = if t.is_light() { t.bg_panel } else { t.bg_app };
    Some(super::wash_fill(surface, t.bg_search, core::theme::pressed_step(t.bg_search), hov, press))
}

/// The keyboard focus ring on a menu row: the text fields'
/// 1.5 px accent ring inside the wash rect, so tabbing through
/// a menu shows where the keyboard stands (the hover wash
/// alone left keyboard focus invisible).
fn menu_focus_ring(ui: &egui::Ui, t: Tokens, rect: egui::Rect, resp: &egui::Response) {
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(0.75),
            egui::CornerRadius::same(t.radius.micro),
            egui::Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
}

/// The divider between menu groups: a soft hairline inset to
/// the label line, claiming only the menu floor on a sizing
/// pass so it never widens a content-sized menu, filling the
/// settled width on a normal pass. One form everywhere, so
/// kebab, member and filter menus break identically.
pub fn menu_separator(ui: &mut egui::Ui, t: Tokens) {
    ui.add_space(crate::theme::SP_1);
    let width = menu_row_width(ui, MENU_MIN_W, MENU_MAX_W);
    let (line, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
    // The full readable hairline: the border token at
    // partial alpha dissolved into the menu fill in both
    // schemes, so grouped menus read as one unbroken list.
    ui.painter().hline(
        (line.left() + 16.0)..=(line.right() - 16.0),
        line.center().y,
        egui::Stroke::new(1.0_f32, crate::theme::hairline(t)),
    );
    ui.add_space(crate::theme::SP_1);
}

/// A popup menu row with the standard icon gutter: an 18 px icon
/// slot at a fixed inset on every row, so labels align down the
/// whole menu, plus an optional right-aligned shortcut hint.
/// Hints are only ever passed for shortcuts that really exist;
/// most actions have none and pass `None`.
pub fn menu_item_icon(
    ui: &mut egui::Ui,
    t: Tokens,
    icon: Option<crate::icons::Icon>,
    label: &str,
    hint: Option<&str>,
) -> egui::Response {
    menu_item_row(ui, t, icon.map(|i| (i, t.text_secondary)), label, hint, false)
}

/// Like [`menu_item_icon`], with the icon drawn in a caller
/// colour (the star on an already-starred message, in the
/// accent, say).
pub fn menu_item_icon_tinted(
    ui: &mut egui::Ui,
    t: Tokens,
    icon: crate::icons::Icon,
    color: Rgb,
    label: &str,
) -> egui::Response {
    menu_item_row(ui, t, Some((icon, color)), label, None, false)
}

/// A popup menu row with the native attach treatment: the icon
/// is a white glyph on a disc of the caller's colour (the
/// attach menu's coloured set), in the standard icon
/// gutter so the label aligns with the plain rows.
pub fn menu_item_icon_disc(
    ui: &mut egui::Ui,
    t: Tokens,
    icon: crate::icons::Icon,
    disc: Rgb,
    label: &str,
) -> egui::Response {
    menu_item_disc_row(ui, t, icon, disc, label)
}

/// A popup menu row with no icon at all: the label starts at
/// the row's text inset, with no gutter reserved for a glyph.
/// Other menus (message rows, header overflow) use this form.
/// The chat-row menu does NOT: every native S7 row carries an
/// icon, so its rows use [`menu_item_context`] instead.
pub fn menu_item_text(ui: &mut egui::Ui, t: Tokens, label: &str) -> egui::Response {
    menu_item_text_row(ui, t, label, false)
}

/// Like [`menu_item_text`], with the label in the danger
/// colour: the destructive tail of a text-only menu.
pub fn menu_item_text_danger(ui: &mut egui::Ui, t: Tokens, label: &str) -> egui::Response {
    menu_item_text_row(ui, t, label, true)
}

fn menu_item_text_row(ui: &mut egui::Ui, t: Tokens, label: &str, danger: bool) -> egui::Response {
    // Text inset 16 on the left, the same again on the right.
    let content_w = 32.0 + text_w(ui, label, crate::theme::medium(TEXT_LABEL));
    let width = menu_row_width(ui, content_w, MENU_MAX_W);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, MENU_ROW_H), menu_sense(ui));
    menu_nav_register(ui, &resp);
    menu_wash(ui, t, rect, &resp, label);
    menu_focus_ring(ui, t, rect, &resp);
    paint_row_label(
        ui,
        rect,
        rect.left() + 16.0,
        (width - 32.0).max(0.0),
        label,
        if danger { t.danger } else { t.text_primary },
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One row of the chat-row context menu, at the native menu's
/// own metrics (owner frame S7, measured): a 41 pt row, a 20 pt
/// icon centred 30 pt from the menu's left edge, and the label
/// at 52 pt in regular 14 pt. Every native row carries an icon,
/// the destructive tail included; `danger` paints icon and
/// label in the menu's danger ink. The wash is mixed off the
/// menu fill itself, so it lightens the surface the row
/// actually sits on instead of borrowing a panel tone.
pub fn menu_item_context(
    ui: &mut egui::Ui,
    t: Tokens,
    icon: crate::icons::Icon,
    label: &str,
    danger: bool,
) -> egui::Response {
    menu_item_context_row(ui, t, icon, label, danger, false)
}

/// Like [`menu_item_context`], with the trailing chevron a
/// submenu row wears (Mute, Add to list): the flyout opens
/// beside the menu, and the chevron says so before the hover.
pub fn menu_item_context_submenu(
    ui: &mut egui::Ui,
    t: Tokens,
    icon: crate::icons::Icon,
    label: &str,
) -> egui::Response {
    menu_item_context_row(ui, t, icon, label, false, true)
}

fn menu_item_context_row(
    ui: &mut egui::Ui,
    t: Tokens,
    icon: crate::icons::Icon,
    label: &str,
    danger: bool,
    submenu: bool,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 41.0), menu_sense(ui));
    menu_nav_register(ui, &resp);
    context_wash(ui, t, rect, &resp, label);
    menu_focus_ring(
        ui,
        t,
        egui::Rect::from_min_max(
            egui::pos2(rect.left() + 6.0, rect.top()),
            egui::pos2(rect.right() - 6.0, rect.bottom()),
        ),
        &resp,
    );
    let ink = if danger { crate::theme::context_menu_danger(t) } else { rgb(t.text_primary) };
    // The icon answers the pointer on the shared springs: a
    // small grow on hover, a press dip, so the row feels held
    // rather than merely washed.
    let hov = crate::anim::hover_factor(ui, ("context_menu_row", label), resp.hovered());
    let press = crate::anim::press_scale_factor(
        ui,
        ("context_menu_row", label),
        resp.is_pointer_button_down_on(),
    );
    crate::icons::draw(
        ui.painter(),
        icon,
        egui::pos2(rect.left() + 30.0, rect.center().y),
        crate::icons::SIZE_MENU * (1.0 + 0.08 * hov - 0.08 * press),
        ink,
        crate::theme::context_menu_fill(t),
    );
    // Truncate inside the menu like every other row
    // family: a long localized label otherwise paints
    // past the menu edge (and under the submenu chevron).
    let label_budget = (width - 52.0 - if submenu { 36.0 } else { 16.0 }).max(0.0);
    let mut job = egui::text::LayoutJob::single_section(
        label.to_owned(),
        egui::TextFormat {
            font_id: FontId::proportional(TEXT_BODY2),
            color: ink,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::from_wrap_mode_and_width(
        egui::TextWrapMode::Truncate,
        label_budget,
    );
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        egui::pos2(rect.left() + 52.0, rect.center().y - galley.size().y / 2.0),
        galley,
        ink,
    );
    if submenu {
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::ChevronRight,
            egui::pos2(rect.right() - 18.0, rect.center().y),
            16.0,
            rgb(t.text_faint),
            crate::theme::context_menu_fill(t),
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The context menu rows' hover and pressed wash: the shared
/// animation factors over the menu fill, lightened toward
/// white in the dark scheme (the fill is a mid rung; a panel
/// step would darken it) and stepped toward the panel alt in
/// the light scheme. The wash insets 6 pt at each side with
/// the micro radius, the flyout rhythm: egui cannot clip a
/// square wash to the frame's rounded corners the way the
/// native overflow-hidden menu cell is clipped, so the inset
/// rounded wash is what keeps the hover inside the frame.
fn context_wash(ui: &mut egui::Ui, t: Tokens, rect: egui::Rect, resp: &egui::Response, key: &str) {
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::MenuItem, ui.is_enabled(), key.to_owned())
    });
    let hov = crate::anim::hover_factor(ui, ("context_menu_row", key), resp.hovered());
    let press =
        crate::anim::press_factor(ui, ("context_menu_row", key), resp.is_pointer_button_down_on());
    let fill = crate::theme::context_menu_fill_rgb(t);
    let wash = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 6.0, rect.top()),
        egui::pos2(rect.right() - 6.0, rect.bottom()),
    );
    if hov > 0.001 || press > 0.001 {
        let target = if t.is_light() { t.bg_panel_alt } else { Rgb(0xFF, 0xFF, 0xFF) };
        let fill_now = super::wash_fill(
            fill,
            core::theme::mix(fill, target, 0.08),
            core::theme::mix(fill, target, 0.14),
            hov,
            press,
        );
        ui.painter().rect_filled(wash, egui::CornerRadius::same(t.radius.micro), rgb(fill_now));
    }
}

/// A destructive popup menu row: icon and label in the danger
/// colour, same gutter anatomy as [`menu_item_icon`].
pub fn menu_item_danger(
    ui: &mut egui::Ui,
    t: Tokens,
    icon: crate::icons::Icon,
    label: &str,
) -> egui::Response {
    menu_item_row(ui, t, Some((icon, t.danger)), label, None, true)
}

/// A popup row with a title and a description line under
/// it (a list message's pickable rows in the selection
/// sheet): no icon gutter, the sheet's rows name options,
/// not actions. Without a description the row keeps the
/// single-line height. The wash is the menu rows' own, so
/// the sheet's rows hover and press like every other popup
/// row.
pub fn menu_item_stacked(
    ui: &mut egui::Ui,
    t: Tokens,
    title: &str,
    description: &str,
) -> egui::Response {
    // The content width is the wider of the two unwrapped
    // lines plus the text insets; past the wide cap the lines
    // wrap at the row's text width instead of widening it.
    let content_w = 32.0
        + text_w(ui, title, crate::theme::medium(widgets::MENU_TITLE_SIZE)).max(text_w(
            ui,
            description,
            FontId::proportional(TEXT_CAPTION),
        ));
    let width = menu_row_width(ui, content_w, MENU_WIDE_MAX_W);
    // Title and description wrap at the row's text width:
    // both are sender-controlled (a list message's row text),
    // and an unbounded single line would paint past the
    // sheet's edge. The row's height comes from the laid-out
    // galleys, keeping the rhythm the fixed heights encoded
    // (38 title-only, 54 with a one-line description).
    let text_w = (width - 32.0).max(0.0);
    let wrap_job = |text: &str, font: FontId, color: Rgb| {
        let mut job = egui::text::LayoutJob::single_section(
            text.to_owned(),
            egui::TextFormat { font_id: font, color: rgb(color), ..Default::default() },
        );
        job.wrap =
            egui::text::TextWrapping::from_wrap_mode_and_width(egui::TextWrapMode::Wrap, text_w);
        job
    };
    let title_galley = ui.painter().layout_job(wrap_job(
        title,
        crate::theme::medium(widgets::MENU_TITLE_SIZE),
        t.text_primary,
    ));
    let desc_galley = if description.is_empty() {
        None
    } else {
        Some(ui.painter().layout_job(wrap_job(
            description,
            FontId::proportional(TEXT_CAPTION),
            t.text_secondary,
        )))
    };
    let height = match &desc_galley {
        None => 38.0f32.max(title_galley.size().y + 22.0),
        Some(galley) => title_galley.size().y + galley.size().y + 23.0,
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), menu_sense(ui));
    menu_nav_register(ui, &resp);
    menu_wash(ui, t, rect, &resp, title);
    menu_focus_ring(ui, t, rect, &resp);
    let x = rect.left() + 16.0;
    match &desc_galley {
        None => {
            let y = rect.center().y - title_galley.size().y / 2.0;
            ui.painter().galley(egui::pos2(x, y), title_galley, rgb(t.text_primary));
        }
        Some(galley) => {
            let desc_y = rect.top() + 13.0 + title_galley.size().y;
            ui.painter().galley(
                egui::pos2(x, rect.top() + 10.0),
                title_galley,
                rgb(t.text_primary),
            );
            ui.painter().galley(egui::pos2(x, desc_y), galley.clone(), rgb(t.text_secondary));
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn menu_item_row(
    ui: &mut egui::Ui,
    t: Tokens,
    icon: Option<(crate::icons::Icon, Rgb)>,
    label: &str,
    hint: Option<&str>,
    danger: bool,
) -> egui::Response {
    // Label at the 38 pt text inset (past the icon gutter);
    // a hint rides at the right edge with its own inset, so
    // the content width reserves the gap between the two.
    let label_w = text_w(ui, label, crate::theme::medium(TEXT_LABEL));
    let content_w = match hint {
        Some(hint) => {
            38.0 + label_w + 24.0 + text_w(ui, hint, FontId::proportional(TEXT_CAPTION)) + 10.0
        }
        None => 38.0 + label_w + 16.0,
    };
    let width = menu_row_width(ui, content_w, MENU_MAX_W);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, MENU_ROW_H), menu_sense(ui));
    menu_nav_register(ui, &resp);
    menu_wash(ui, t, rect, &resp, label);
    menu_focus_ring(ui, t, rect, &resp);
    if let Some((icon, color)) = icon {
        crate::icons::draw(
            ui.painter(),
            icon,
            egui::pos2(rect.left() + 19.0, rect.center().y),
            crate::icons::SIZE_MENU,
            rgb(color),
            crate::theme::popup_fill(t),
        );
    }
    let label_max_w = match hint {
        Some(hint) => {
            (width - 38.0 - 24.0 - text_w(ui, hint, FontId::proportional(TEXT_CAPTION)) - 10.0)
                .max(0.0)
        }
        None => (width - 38.0 - 16.0).max(0.0),
    };
    paint_row_label(
        ui,
        rect,
        rect.left() + 38.0,
        label_max_w,
        label,
        if danger { t.danger } else { t.text_primary },
    );
    if let Some(hint) = hint {
        ui.painter().text(
            egui::pos2(rect.right() - 10.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            hint,
            FontId::proportional(TEXT_CAPTION),
            rgb(t.text_secondary),
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The attach menu's disc row: the context menu's 41 pt
/// anatomy (disc centre 30 pt from the edge, label at 52 pt
/// in regular 14 pt) with the icon a white glyph on a
/// coloured disc (the native attach set) instead of a
/// monochrome glyph. The disc answers the pointer on the
/// shared springs, growing a touch on hover and dipping on
/// press, the same held feel the context rows carry.
fn menu_item_disc_row(
    ui: &mut egui::Ui,
    t: Tokens,
    icon: crate::icons::Icon,
    disc: Rgb,
    label: &str,
) -> egui::Response {
    let label_w = text_w(ui, label, FontId::proportional(TEXT_BODY2));
    let content_w = 52.0 + label_w + 16.0;
    let width = menu_row_width(ui, content_w, MENU_MAX_W);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, MENU_DISC_ROW_H), menu_sense(ui));
    menu_nav_register(ui, &resp);
    menu_wash(ui, t, rect, &resp, label);
    menu_focus_ring(ui, t, rect, &resp);
    let hov = crate::anim::hover_factor(ui, ("menu_row", label), resp.hovered());
    let press =
        crate::anim::press_scale_factor(ui, ("menu_row", label), resp.is_pointer_button_down_on());
    let scale = 1.0 + 0.07 * hov - 0.08 * press;
    let center = egui::pos2(rect.left() + 30.0, rect.center().y);
    ui.painter().circle_filled(center, MENU_DISC_D / 2.0 * scale, rgb(disc));
    crate::icons::draw(
        ui.painter(),
        icon,
        center,
        MENU_DISC_GLYPH * scale,
        egui::Color32::WHITE,
        rgb(disc),
    );
    paint_row_label_font(
        ui,
        rect,
        rect.left() + 52.0,
        (width - 52.0 - 16.0).max(0.0),
        label,
        t.text_primary,
        FontId::proportional(TEXT_BODY2),
    );
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::MenuItem, ui.is_enabled(), label.to_owned())
    });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Where an anchored menu popup hangs from.
#[derive(Clone, Copy, Debug)]
pub enum MenuAnchor {
    /// Fixed top-left position (the header kebab's menu,
    /// the attach menu by the composer button).
    At(egui::Pos2),
    /// Pivot + fixed position (the message menu: flips
    /// above or below its anchor bubble).
    Pivot(egui::Align2, egui::Pos2),
}

/// How an anchored menu popup dismisses on a click
/// outside it. Escape always dismisses; the caller owns
/// the open flag and closes on the shell's report.
#[derive(Clone, Copy, Debug)]
pub enum MenuDismiss {
    /// No outside-click dismissal: the caller closes the
    /// menu itself (the attach menu: Escape + row picks).
    None,
    /// A full-screen catcher under the menu: any click
    /// outside it closes the menu (the header menu).
    Catcher,
    /// A primary press outside the menu's last painted
    /// rect closes it (the message menu: the rect is its
    /// own record from the previous frame).
    OutsideRect(egui::Rect),
}

/// What the menu popup shell reports back: the menu's
/// painted rect this frame (the caller's placement and
/// dismissal record) and whether Escape or an outside
/// click dismissed the menu.
pub struct MenuPopup {
    pub rect: egui::Rect,
    pub dismissed: bool,
}

/// The one anchored menu popup shell: an `Area` at the
/// anchor wearing the shared `menu_frame`, fading and
/// scaling in on the caller's popup phase and out on the
/// same motion reversed, its rows disabled while it
/// exits, and dismissed by Escape or the caller's
/// outside-click rule. The menu sizes to its content
/// (the row width rule, COVERAGE A1-18): the shell sets
/// no width of its own, so a menu is as wide as its
/// longest row, clamped to the native range. The caller
/// owns the phase and the open state, like the dialog
/// shell's callers own theirs: run `popup_phase` first,
/// return early when it runs out, and close on
/// `dismissed` or on a row pick.
#[allow(clippy::too_many_arguments)]
pub fn menu_popup<R>(
    ctx: &egui::Context,
    t: Tokens,
    key: &str,
    phase: f32,
    exiting: bool,
    anchor: MenuAnchor,
    transform_origin: egui::Pos2,
    dismiss: MenuDismiss,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> (R, MenuPopup) {
    let mut dismissed = false;
    if !exiting && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        dismissed = true;
    }
    match dismiss {
        MenuDismiss::None => {}
        MenuDismiss::Catcher => {
            if !exiting {
                egui::Area::new(egui::Id::unique(("menu_catcher", key)))
                    .order(egui::Order::Foreground)
                    .fixed_pos(egui::Pos2::ZERO)
                    .show(ctx, |ui| {
                        let screen = ui.ctx().content_rect();
                        if ui.allocate_rect(screen, egui::Sense::click()).clicked() {
                            dismissed = true;
                        }
                    });
            }
        }
        MenuDismiss::OutsideRect(rect) => {
            if !exiting {
                let pressed_outside = ctx.input(|i| {
                    i.pointer.primary_pressed()
                        && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p))
                });
                if pressed_outside {
                    dismissed = true;
                }
            }
        }
    }
    let mut area = egui::Area::new(egui::Id::unique(key)).order(egui::Order::Foreground);
    area = match anchor {
        MenuAnchor::At(pos) => area.fixed_pos(pos),
        MenuAnchor::Pivot(pivot, pos) => area.pivot(pivot).fixed_pos(pos),
    };
    let nav_id = egui::Id::unique(("menu_nav", key));
    let out = area.show(ctx, |ui| {
        if phase < 0.999 {
            ui.set_opacity(phase);
        }
        // The frame and the disabled scope each wrap the
        // content's return in their own response, so the
        // content value sits two inners down from the
        // frame's response. The navigation scope wraps the
        // rows so arrows, Home, End and Tab move inside
        // the menu while it stands open.
        crate::theme::menu_frame(t)
            .show(ui, |ui| {
                ui.add_enabled_ui(!exiting, |ui| {
                    menu_nav_begin(ui.ctx(), nav_id, None, !exiting);
                    let value = add(ui);
                    menu_nav_end(ui.ctx(), nav_id);
                    value
                })
            })
            .inner
            .inner
    });
    if dismissed || exiting {
        menu_nav_close(ctx, nav_id, None);
    }
    menu_transform(ctx, egui::Id::unique(key), transform_origin, phase);
    (out.inner, MenuPopup { rect: out.response.rect, dismissed })
}

/// The frame a stock menu popup wears. The two variants
/// are the two frames the call sites already used, named
/// once here so a surface cannot drift into a third
/// dialect: row menus sit edge to edge in the glass
/// panel frame, pickers keep the padded popup frame.
#[derive(Clone, Copy, Debug)]
pub enum StockMenuFrame {
    /// The shared menu frame: 8 pt vertical padding, none
    /// at the sides, so the menu rows carry their own
    /// horizontal insets and run edge to edge (the kebab
    /// menu family).
    Menu,
    /// The shared popup frame at the popover padding:
    /// content that is not menu rows (the emoji grids,
    /// the channel find filter).
    Padded,
}

/// The one stock menu popup shell: egui's `Popup::menu`
/// anchored to a trigger response, wearing the shared
/// frame at the caller's width, with the shared enter
/// treatment applied after the show call. Every kebab,
/// status, channel and label menu in the app opens
/// through here, so frame, width handling and entrance
/// cannot drift per surface. Dismissal and the open
/// state stay egui's, exactly as the hand-rolled call
/// sites had them; rows close the popup with
/// `ui.close()` on a pick. Returns the content's value
/// while the popup is shown, `None` while it is closed.
pub fn stock_menu_popup<R>(
    anchor: &egui::Response,
    t: Tokens,
    width: Option<f32>,
    frame: StockMenuFrame,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    stock_menu_popup_open(anchor, t, width, frame, false, add)
}

/// [`stock_menu_popup`] with the popup held open while
/// `force_open` stands: the screenshot rig's hook for
/// the filter labels dropdown (--labels-menu), which
/// stages the real surface without a click the rig
/// cannot make.
pub fn stock_menu_popup_forced<R>(
    anchor: &egui::Response,
    t: Tokens,
    width: Option<f32>,
    frame: StockMenuFrame,
    force_open: bool,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    stock_menu_popup_open(anchor, t, width, frame, force_open, add)
}

/// The frame behind [`StockMenuFrame`]: both variants
/// share the glass fill, panel radius and shadow; only
/// the inner margin differs, which is the whole reason
/// the variant exists.
fn stock_menu_frame(t: Tokens, frame: StockMenuFrame) -> egui::Frame {
    match frame {
        StockMenuFrame::Menu => crate::theme::menu_frame(t),
        StockMenuFrame::Padded => crate::theme::popup_frame(t),
    }
}

/// A padded menu's width at a window width: the caller's
/// preference, yielded inside an 8 pt margin on each side
/// of a narrow window. Pure, pinned by tests.
fn padded_menu_width(window_width: f32, preferred: f32) -> f32 {
    preferred.min((window_width - 16.0).max(0.0))
}

fn stock_menu_popup_open<R>(
    anchor: &egui::Response,
    t: Tokens,
    width: Option<f32>,
    frame: StockMenuFrame,
    force_open: bool,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let mut popup = egui::Popup::menu(anchor).frame(stock_menu_frame(t, frame));
    // A row menu sizes to its longest row (the compact native
    // kebab); the caller's width is only a legacy ceiling the
    // rows already cap under, never a fixed slab. Padded
    // content (grids, filters) is not rows, so it keeps the
    // caller's explicit width.
    if let (Some(width), StockMenuFrame::Padded) = (width, frame) {
        // Padded content keeps the caller's width on desktop
        // widths and yields inside an 8 pt window margin on
        // a narrow window instead of running off the edge.
        let window_w = anchor.ctx.content_rect().width();
        popup = popup.width(padded_menu_width(window_w, width));
    }
    if force_open {
        popup = popup.open(true);
    }
    let nav_id = egui::Id::unique(("menu_nav", egui::Popup::default_response_id(anchor)));
    let out = popup.show(|ui| {
        menu_nav_begin(ui.ctx(), nav_id, Some(anchor.id), true);
        let value = add(ui);
        menu_nav_end(ui.ctx(), nav_id);
        value
    });
    if out.is_none() {
        menu_nav_close(&anchor.ctx, nav_id, Some(anchor.id));
    }
    crate::anim::stock_popup_enter(
        &anchor.ctx,
        egui::Popup::default_response_id(anchor),
        anchor.rect.center(),
    );
    out.map(|inner| inner.inner)
}

#[cfg(test)]
mod tests {
    use super::{
        padded_menu_width, resolve_menu_width, stock_menu_frame, StockMenuFrame, MENU_DISC_D,
        MENU_DISC_ROW_H, MENU_MAX_W, MENU_MIN_W, MENU_ROW_H, MENU_WIDE_MAX_W,
    };

    #[test]
    fn attach_disc_rows_stand_on_the_context_menu_pitch() {
        // The attach menu and the chat-row context menu share
        // the measured native 41 pt pitch, and the disc fits
        // its row with clear space on both sides.
        let disc_row = std::hint::black_box(MENU_DISC_ROW_H);
        assert_eq!(disc_row, 41.0);
        assert!(disc_row > std::hint::black_box(MENU_ROW_H));
        assert!(std::hint::black_box(MENU_DISC_D) < disc_row);
    }

    #[test]
    fn sizing_pass_claims_the_measured_content_width() {
        // egui's unsized offer (600) must not bind: the row
        // claims its content, so the popup sizes to the widest
        // row in the menu.
        assert_eq!(resolve_menu_width(600.0, 150.0, MENU_MAX_W, true), MENU_MIN_W);
        assert_eq!(resolve_menu_width(600.0, 230.0, MENU_MAX_W, true), 230.0);
        assert_eq!(resolve_menu_width(220.0, 230.0, MENU_MAX_W, true), 230.0);
    }

    #[test]
    fn long_labels_cap_at_the_native_maximum() {
        assert_eq!(resolve_menu_width(600.0, 900.0, MENU_MAX_W, true), MENU_MAX_W);
        assert_eq!(resolve_menu_width(600.0, 900.0, MENU_WIDE_MAX_W, true), MENU_WIDE_MAX_W);
    }

    #[test]
    fn settled_menus_fill_their_width_in_full() {
        // After the sizing pass the popup offers the settled
        // width: rows fill it so they stay clickable edge to
        // edge, even rows whose own content is short.
        assert_eq!(resolve_menu_width(230.0, 120.0, MENU_MAX_W, false), 230.0);
        // A caller's explicit sheet width is filled the same
        // way (the stacked rows' 400 pt sheet).
        assert_eq!(resolve_menu_width(376.0, 120.0, MENU_WIDE_MAX_W, false), 376.0);
    }

    #[test]
    fn unsized_areas_fall_back_to_content() {
        // A hand-rolled area with no sizing pass offers the
        // 600 pt default on its first frame: content wins, so
        // the area shrinks around the rows.
        assert_eq!(resolve_menu_width(600.0, 210.0, MENU_MAX_W, false), 210.0);
    }

    #[test]
    fn narrow_parents_are_never_overflowed() {
        assert_eq!(resolve_menu_width(140.0, 230.0, MENU_MAX_W, false), 140.0);
    }

    #[test]
    fn stock_menu_frames_differ_only_in_inner_margin() {
        // The two variants share fill, radius, border and
        // shadow; the inner margin is the only difference:
        // menu rows pad vertically only, padded content
        // takes the popover padding on both axes.
        for t in [core::theme::Tokens::dark(), core::theme::Tokens::light()] {
            let menu = stock_menu_frame(t, StockMenuFrame::Menu);
            let padded = stock_menu_frame(t, StockMenuFrame::Padded);
            assert_eq!(menu.fill, padded.fill);
            assert_eq!(menu.corner_radius, padded.corner_radius);
            assert_eq!(menu.inner_margin, egui::Margin::symmetric(0, crate::theme::MENU_PAD_Y));
            assert_eq!(
                padded.inner_margin,
                egui::Margin::symmetric(
                    crate::theme::POPOVER_PADDING,
                    crate::theme::POPOVER_PADDING
                )
            );
            assert_eq!(menu.shadow, padded.shadow);
            assert_eq!(menu.stroke, padded.stroke);
        }
    }

    #[test]
    fn padded_menu_width_yields_inside_a_narrow_window() {
        assert_eq!(padded_menu_width(1440.0, 272.0), 272.0);
        assert_eq!(padded_menu_width(320.0, 272.0), 272.0);
        assert_eq!(padded_menu_width(240.0, 272.0), 224.0);
        assert_eq!(padded_menu_width(10.0, 272.0), 0.0);
    }

    #[test]
    fn menu_row_wash_reads_in_both_schemes() {
        for t in [core::theme::Tokens::dark(), core::theme::Tokens::light()] {
            let surface = if t.is_light() { t.bg_panel } else { t.bg_app };
            assert_eq!(super::menu_wash_fill(t, 0.0, 0.0), None);
            let hover = super::menu_wash_fill(t, 1.0, 0.0).expect("hover paints");
            assert_ne!(hover, surface, "hover separates from the menu surface");
            let pressed = super::menu_wash_fill(t, 1.0, 1.0).expect("press paints");
            assert_ne!(pressed, hover, "press steps past hover");
        }
    }
}

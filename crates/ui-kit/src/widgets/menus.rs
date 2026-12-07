//! Popup menu rows: the one row style for context menus and popup menus.

use crate::theme::rgb;
use core::theme::{Rgb, Tokens};
use egui::{self, FontId};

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
    let hov = crate::anim::hover_factor(ui, ("menu_row", key), resp.hovered());
    let press = crate::anim::press_factor(ui, ("menu_row", key), resp.is_pointer_button_down_on());
    if press > 0.001 {
        let pressed = core::theme::pressed_step(t.bg_panel_alt);
        let fill = core::theme::mix(t.bg_panel_alt, pressed, press);
        ui.painter().rect_filled(rect, egui::CornerRadius::same(8), rgb(fill));
    } else if hov > 0.001 {
        let fill = core::theme::mix(t.bg_panel, t.bg_panel_alt, hov);
        ui.painter().rect_filled(rect, egui::CornerRadius::same(8), rgb(fill));
    }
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
    // The row fills the width the popup settled on, like every
    // other menu row here; the label sits at the text inset
    // (16 pt) with no icon gutter reserved. The content-sized
    // width rule lives in the menu-width work, which is not
    // part of this tree.
    let width = ui.available_width().max(120.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 32.0), menu_sense(ui));
    menu_wash(ui, t, rect, &resp, label);
    ui.painter().text(
        egui::pos2(rect.left() + 16.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        crate::theme::medium(12.0),
        if danger { rgb(t.danger) } else { rgb(t.text_primary) },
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
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 41.0), menu_sense(ui));
    context_wash(ui, t, rect, &resp, label);
    let ink = if danger { crate::theme::context_menu_danger(t) } else { rgb(t.text_primary) };
    crate::icons::draw(
        ui.painter(),
        icon,
        egui::pos2(rect.left() + 30.0, rect.center().y),
        crate::icons::SIZE_MENU,
        ink,
        crate::theme::context_menu_fill(t),
    );
    ui.painter().text(
        egui::pos2(rect.left() + 52.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.0),
        ink,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The context menu rows' hover and pressed wash: the shared
/// animation factors over the menu fill, lightened toward
/// white in the dark scheme (the fill is a mid rung; a panel
/// step would darken it) and stepped toward the panel alt in
/// the light scheme. The wash insets 6 pt at each side with
/// the micro radius, the flyout rhythm.
fn context_wash(ui: &mut egui::Ui, t: Tokens, rect: egui::Rect, resp: &egui::Response, key: &str) {
    let hov = crate::anim::hover_factor(ui, ("context_menu_row", key), resp.hovered());
    let press =
        crate::anim::press_factor(ui, ("context_menu_row", key), resp.is_pointer_button_down_on());
    let fill = crate::theme::context_menu_fill_rgb(t);
    let wash = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 6.0, rect.top()),
        egui::pos2(rect.right() - 6.0, rect.bottom()),
    );
    if press > 0.001 {
        let target = if t.is_light() { t.bg_panel_alt } else { Rgb(0xFF, 0xFF, 0xFF) };
        let fill_now = core::theme::mix(fill, target, 0.14 * press);
        ui.painter().rect_filled(wash, egui::CornerRadius::same(8), rgb(fill_now));
    } else if hov > 0.001 {
        let target = if t.is_light() { t.bg_panel_alt } else { Rgb(0xFF, 0xFF, 0xFF) };
        let fill_now = core::theme::mix(fill, target, 0.08 * hov);
        ui.painter().rect_filled(wash, egui::CornerRadius::same(8), rgb(fill_now));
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
    let width = ui.available_width().max(120.0);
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
        job.wrap = egui::text::TextWrapping::from_wrap_mode_and_width(
            egui::TextWrapMode::Wrap,
            text_w,
        );
        job
    };
    let title_galley =
        ui.painter().layout_job(wrap_job(title, crate::theme::medium(13.0), t.text_primary));
    let desc_galley = if description.is_empty() {
        None
    } else {
        Some(ui.painter().layout_job(wrap_job(
            description,
            FontId::proportional(12.0),
            t.text_faint,
        )))
    };
    let height = match &desc_galley {
        None => 38.0f32.max(title_galley.size().y + 22.0),
        Some(galley) => title_galley.size().y + galley.size().y + 23.0,
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), menu_sense(ui));
    menu_wash(ui, t, rect, &resp, title);
    let x = rect.left() + 16.0;
    match &desc_galley {
        None => {
            let y = rect.center().y - title_galley.size().y / 2.0;
            ui.painter().galley(egui::pos2(x, y), title_galley, rgb(t.text_primary));
        }
        Some(galley) => {
            let desc_y = rect.top() + 13.0 + title_galley.size().y;
            ui.painter().galley(egui::pos2(x, rect.top() + 10.0), title_galley, rgb(t.text_primary));
            ui.painter().galley(egui::pos2(x, desc_y), galley.clone(), rgb(t.text_faint));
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
    let width = ui.available_width().max(120.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 32.0), menu_sense(ui));
    menu_wash(ui, t, rect, &resp, label);
    if let Some((icon, color)) = icon {
        crate::icons::draw(
            ui.painter(),
            icon,
            egui::pos2(rect.left() + 19.0, rect.center().y),
            crate::icons::SIZE_MENU,
            rgb(color),
            rgb(t.bg_panel),
        );
    }
    ui.painter().text(
        egui::pos2(rect.left() + 38.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        crate::theme::medium(12.0),
        if danger { rgb(t.danger) } else { rgb(t.text_primary) },
    );
    if let Some(hint) = hint {
        ui.painter().text(
            egui::pos2(rect.right() - 10.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            hint,
            FontId::proportional(12.0),
            rgb(t.text_faint),
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

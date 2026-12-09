//! The navigation rail button and its badge anchor, split
//! from the general button family so each file stays inside
//! the module fence.

use crate::theme::rgb;
use core::theme::Tokens;
use egui::{self, Color32, CornerRadius, Pos2, Sense, Stroke, Vec2};

/// The center of a rail button's count badge. The pill is
/// anchored 7 px in from the button's top-right corner, then
/// pulled left by however much its width overflows the rail,
/// so its right edge stops 2 px short of the rail's right edge
/// instead of painting past it. A one-digit pill (20 px wide)
/// never moves; a "2K+" pill is about 33 px wide and ends
/// about half a px inside the limit in the 64 px rail; a
/// wider pill still crosses it and is pulled in. Before the
/// pull existed the overflow painted past the edge, where
/// the list panel painted over it and the count read as
/// cropped.
pub fn rail_badge_center(button: egui::Rect, size: Vec2, rail_right: f32) -> Pos2 {
    let anchored = button.right_top() + Vec2::new(-7.0, 7.0);
    let max_x = rail_right - 2.0 - size.x / 2.0;
    Pos2::new(anchored.x.min(max_x), anchored.y)
}

/// A navigation rail button: icon in a 40 px square with the
/// reference client's selected treatment (a filled circle
/// behind the icon: the native client's selected disc,
/// measured at 40 points in its 64 point rail), plus the one
/// badge language every surface shares: a numeric count pill
/// at the top-right anchor when `badge_count > 0`, a plain
/// accent dot at the same anchor when `dot` is set, and no
/// marker at all otherwise.
#[allow(clippy::too_many_arguments)]
pub fn rail_button(
    ui: &mut egui::Ui,
    icon: crate::icons::Icon,
    label: &str,
    a11y_label: &str,
    selected: Option<bool>,
    badge_count: u32,
    dot: bool,
    t: Tokens,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(40.0, 40.0), Sense::click());
    let accent = rgb(t.accent);
    // The background actually behind the glyph, handed to the
    // icon painter so knocked-out details (the chats bubble's
    // lines) open onto the surface the user sees: the selected
    // circle's fill when selected, the rail's own fill at rest,
    // the hover or pressed wash while those run.
    let mut glyph_bg = rgb(t.bg_app);
    // The selection disc morphs: the seat springs in with a
    // small overshoot on the button gaining selection and
    // shrinks out on the one losing it, so the disc reads as
    // travelling between icons instead of teleporting. Hover
    // and press washes paint under it and crossfade on their
    // own springs.
    let selected_state = selected;
    let selected = selected.unwrap_or(false);
    let seat = crate::anim::selection_factor(ui, ("rail_button", response.id), selected);
    let hov = crate::anim::hover_factor(ui, ("rail_button", response.id), response.hovered());
    let press = crate::anim::press_factor(
        ui,
        ("rail_button", response.id),
        response.is_pointer_button_down_on(),
    );
    if !selected && (hov > 0.001 || press > 0.001) {
        let fill = super::wash_fill(
            t.bg_app,
            t.bg_panel_alt,
            core::theme::pressed_step(t.bg_panel_alt),
            hov,
            press,
        );
        glyph_bg = rgb(fill);
        ui.painter().rect_filled(rect, CornerRadius::same(t.radius.small), rgb(fill));
    }
    if seat > 0.001 {
        // The selected circle rests on the ladder's top rung
        // (the `bg_search` token) stepped a touch toward the
        // ink: on the dark scheme that lands at #343535, within
        // a step of the native circle sampled from the owner's
        // screenshots (#343636). Hover and press step the disc
        // itself, so the selected destination answers the
        // pointer instead of sitting inert under it.
        let rest = core::theme::mix(t.bg_search, t.text_primary, 0.03);
        let fill = if selected {
            super::wash_fill(
                rest,
                core::theme::hover_step(rest),
                core::theme::pressed_step(rest),
                hov,
                press,
            )
        } else {
            rest
        };
        if seat > 0.5 {
            glyph_bg = rgb(fill);
        }
        let base = rgb(fill);
        let disc = Color32::from_rgba_unmultiplied(
            base.r(),
            base.g(),
            base.b(),
            (seat.clamp(0.0, 1.0) * 255.0) as u8,
        );
        ui.painter().circle_filled(rect.center(), 20.0 * (0.55 + 0.45 * seat), disc);
    }
    let color = rgb(core::theme::mix(t.text_secondary, t.text_primary, seat.clamp(0.0, 1.0)));
    // The two-style language: the resting glyph is the outline
    // construction, the selected glyph is filled. Hover alone
    // never fills the glyph (the native rule, REPORT section
    // 2.1): an unselected item under the pointer keeps the
    // outline construction, with only the hover wash behind it.
    if seat > 0.5 {
        crate::icons::draw_filled(
            ui.painter(),
            icon,
            rect.center(),
            crate::icons::SIZE_TAB,
            color,
            glyph_bg,
        );
    } else {
        crate::icons::draw(
            ui.painter(),
            icon,
            rect.center(),
            crate::icons::SIZE_TAB,
            color,
            glyph_bg,
        );
    }
    if badge_count > 0 {
        // A count badge at the button's top-right, painted by
        // the shared badge component, anchored to sit on the
        // 40 px rail button.
        let label = core::filter::format_count(u64::from(badge_count));
        let size = super::badge_size(ui, &label, 1.0);
        let center = rail_badge_center(rect, size, ui.max_rect().right());
        super::paint_badge(ui.painter(), center, &label, size, t, false, 1.0);
    } else if dot {
        // The plain presence dot (Status with an unviewed
        // update): the accent disc at the same top-right
        // anchor the count pill uses.
        let size = Vec2::splat(10.0);
        let center = rail_badge_center(rect, size, ui.max_rect().right());
        ui.painter().circle_filled(center, 5.0, accent);
    }
    if response.has_focus() {
        ui.painter().circle_stroke(rect.center(), 19.25, Stroke::new(1.5_f32, rgb(t.accent)));
    }
    // The accessible name carries what the badge and dot
    // say visually (the caller composes it), and the
    // selected state rides along for the entries that have
    // one; a plain action entry passes None and announces
    // as a button only.
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::Button, true, a11y_label.to_owned());
        info.selected = selected_state;
        info
    });
    response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(label).clicked()
}

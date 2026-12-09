//! The PIN dial shared by the lock surfaces: a rotary-dial
//! composition (digits on a ticked ring, the brand mark at
//! its centre, PIN progress as an arc around the mark), the
//! keyboard entry, the wrong-code shake and the quiet mode
//! toggle. Pure drawing over the caller's entry string; the
//! surfaces in lock_ui own what submitting means.
//!
//! Why a dial and not a keypad grid: the owner asked for a
//! digit PIN that behaves like a dial, and a ring is the
//! honest shape for that. The digits sit on one circle in
//! reading order from the top, tick marks carry the rotary
//! read, and the centre stays empty of controls, so nothing
//! under the resting pointer can look selected. Targets stay
//! large (the key discs are 52 pt or more at the sizes the
//! surfaces pass), every key is a labelled button for
//! assistive tech, keyboard focus paints a ring and never a
//! fill, and typed digits, Backspace and Enter keep working
//! through `pin_keyboard`.

use crate::theme::rgb;
use crate::tokens;
use eframe::egui::{self, Align2, Vec2};

/// The reserved error line under the dial (or the password
/// field): one line tall whether or not a failure is
/// showing, so the surface holds its place.
pub(crate) fn lock_error_slot(ui: &mut egui::Ui, t: core::theme::Tokens, message: Option<String>) {
    let (slot, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), egui::Sense::hover());
    if let Some(message) = message {
        ui.painter().text(
            slot.center(),
            Align2::CENTER_CENTER,
            message,
            egui::FontId::proportional(tokens::lock::CAPTION_SIZE),
            rgb(t.danger),
        );
    }
}

/// The brand mark: the app's own icon (the shared brand
/// texture, light/dark aware), never an improvised glyph.
/// A decode failure leaves the lock badge instead of a
/// hole. The same mark heads the unlock screen, the create
/// prompt and the dial's centre, so the gate has one
/// identity in every state.
pub(crate) fn brand_mark(ui: &mut egui::Ui, t: core::theme::Tokens, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    paint_brand_mark(ui.painter(), t, rect.center(), size);
}

/// Paints the brand mark centred at `center` without
/// allocating layout space (the dial's centre).
fn paint_brand_mark(
    painter: &egui::Painter,
    t: core::theme::Tokens,
    center: egui::Pos2,
    size: f32,
) {
    let rect = egui::Rect::from_center_size(center, Vec2::splat(size));
    if let Some(tex) = crate::widgets::brand_texture(painter.ctx(), t) {
        painter.image(
            tex,
            rect,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    } else {
        let tint = core::theme::mix(t.accent, t.bg_panel, 0.82);
        painter.circle_filled(center, size / 2.0, rgb(tint));
        crate::icons::draw(
            painter,
            crate::icons::Icon::Lock,
            center,
            size * 0.52,
            rgb(t.accent),
            rgb(tint),
        );
    }
}

/// The angle of dial digit `index` (0 is "1", 9 is "0"):
/// reading order clockwise from the top of the ring.
fn dial_angle(index: usize) -> f32 {
    -std::f32::consts::FRAC_PI_2 + index as f32 * std::f32::consts::TAU / 10.0
}

/// The centre of dial digit `index` on a ring of `radius`
/// around `center`.
fn dial_key_center(center: egui::Pos2, radius: f32, index: usize) -> egui::Pos2 {
    let angle = dial_angle(index);
    center + Vec2::new(angle.cos(), angle.sin()) * radius
}

/// How many arc seats the PIN progress shows: the minimum
/// code length, growing with the entry, so a longer PIN
/// visibly has more seats and the model never implies a
/// fixed four-digit code.
fn pin_arc_seats(entry_len: usize) -> usize {
    entry_len.max(core::lockcode::MIN_CODE_LEN)
}

/// Keyboard entry for dial mode: typed digits append,
/// Backspace deletes, Enter reports. Returns whether
/// Enter was pressed. The entry caps at 24 digits; longer
/// codes belong to the password form.
pub(crate) fn pin_keyboard(ctx: &egui::Context, entry: &mut String) -> bool {
    let mut enter = false;
    ctx.input(|input| {
        for event in &input.events {
            match event {
                egui::Event::Text(text) => {
                    for ch in text.chars() {
                        if ch.is_ascii_digit() && entry.chars().count() < 24 {
                            entry.push(ch);
                        }
                    }
                }
                egui::Event::Key { key: egui::Key::Backspace, pressed: true, .. } => {
                    entry.pop();
                }
                egui::Event::Key { key: egui::Key::Enter, pressed: true, .. } => {
                    enter = true;
                }
                _ => {}
            }
        }
    });
    enter
}

/// The rotary PIN dial at `diameter`: tick marks on the
/// outer ring, the ten digits as large discs on the ring,
/// the brand mark at the centre and the PIN progress as
/// arc segments around it, then Clear and backspace as
/// quiet controls under the dial. `shake_x` offsets the
/// whole dial on a wrong code. No digit is filled by
/// default: hover lifts the fill one step, a press takes
/// the accent tint, and keyboard focus is a ring.
pub(crate) fn draw_pin_dial(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    entry: &mut String,
    diameter: f32,
    shake_x: f32,
    id_salt: &'static str,
) {
    let key_r = (diameter * 0.105).clamp(26.0, 34.0);
    let ring_r = diameter / 2.0 - key_r - 10.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(diameter), egui::Sense::hover());
    let center = rect.center() + Vec2::new(shake_x, 0.0);
    let painter = ui.painter().clone();

    // The dial track and its tick ring: the rotary read.
    // Minor ticks every 6 degrees, a longer tick at each
    // digit, all in the faint ink so the digits stay the
    // loudest thing on the ring.
    painter.circle_stroke(center, ring_r, egui::Stroke::new(1.0_f32, rgb(t.border)));
    let tick_outer = diameter / 2.0 - 2.0;
    for step in 0..60 {
        let angle = step as f32 * std::f32::consts::TAU / 60.0;
        let major = step % 6 == 0;
        let len = if major { 9.0 } else { 5.0 };
        let dir = Vec2::new(angle.cos(), angle.sin());
        painter.line_segment(
            [center + dir * (tick_outer - len), center + dir * tick_outer],
            egui::Stroke::new(
                if major { 1.6_f32 } else { 1.0_f32 },
                rgb(if major { t.text_faint } else { t.border }),
            ),
        );
    }

    // PIN progress as arc segments around the brand mark:
    // one seat per digit the model expects (at least the
    // minimum), filled seats in the accent, the rest on
    // the border rung. The arc shows progress, never the
    // code.
    let entry_len = entry.chars().count();
    let seats = pin_arc_seats(entry_len);
    let arc_r = ring_r - key_r - 16.0;
    if arc_r > 30.0 {
        let gap = 0.14_f32;
        for seat in 0..seats {
            let start = -std::f32::consts::FRAC_PI_2
                + seat as f32 * std::f32::consts::TAU / seats as f32
                + gap / 2.0;
            let end = -std::f32::consts::FRAC_PI_2
                + (seat + 1) as f32 * std::f32::consts::TAU / seats as f32
                - gap / 2.0;
            let filled = seat < entry_len;
            let pop = crate::anim::swap_factor(ui, (id_salt, "pin_arc", seat), filled);
            let width = if filled { 3.0 + 2.5 * pop } else { 3.0 };
            let color = if filled { rgb(t.accent) } else { rgb(t.border) };
            let steps = 10;
            let points: Vec<egui::Pos2> = (0..=steps)
                .map(|s| {
                    let angle = start + (end - start) * s as f32 / steps as f32;
                    center + Vec2::new(angle.cos(), angle.sin()) * arc_r
                })
                .collect();
            painter.add(egui::Shape::line(points, egui::Stroke::new(width, color)));
        }
    }
    paint_brand_mark(&painter, t, center, (arc_r * 0.95).clamp(34.0, 52.0));

    // The digit discs. Fill is the tile rung in light (the
    // WA light surface step, visible on the white panel)
    // and the panel-alt rung in dark, always with a
    // hairline ring so the discs read on either ground.
    let key_fill = if t.is_light() { t.bg_tile } else { t.bg_panel_alt };
    let key_stroke = rgb(core::theme::mix(t.border, t.text_faint, 0.4));
    const DIGITS: [&str; 10] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];
    for (index, digit) in DIGITS.iter().enumerate() {
        let key_center = dial_key_center(center, ring_r, index);
        let key_rect = egui::Rect::from_center_size(key_center, Vec2::splat(key_r * 2.0));
        let resp = ui.interact(
            key_rect,
            egui::Id::unique((id_salt, "pin_key", *digit)),
            egui::Sense::click(),
        );
        let label = crate::i18n::tf("app_lock.digit", "digit", digit);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
        let hov = crate::anim::hover_factor(ui, (id_salt, "pin_key", *digit), resp.hovered());
        let pressed = resp.is_pointer_button_down_on();
        let fill = if pressed {
            rgb(t.chip_active)
        } else if hov > 0.001 {
            rgb(core::theme::mix(key_fill, core::theme::hover_step(key_fill), hov))
        } else {
            rgb(key_fill)
        };
        painter.circle_filled(key_center, key_r, fill);
        painter.circle_stroke(key_center, key_r, egui::Stroke::new(1.0_f32, key_stroke));
        if resp.has_focus() {
            painter.circle_stroke(
                key_center,
                key_r + 3.0,
                egui::Stroke::new(2.5_f32, rgb(t.accent)),
            );
        }
        painter.text(
            key_center,
            Align2::CENTER_CENTER,
            digit,
            crate::theme::medium(tokens::TEXT_HEADLINE1),
            rgb(if pressed { t.accent } else { t.text_primary }),
        );
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
            && entry.chars().count() < 24
        {
            entry.push_str(digit);
        }
    }

    // Clear and backspace under the dial, quiet and wide
    // apart: editing controls, not more digits.
    ui.add_space(10.0);
    let (row, _) = ui.allocate_exact_size(Vec2::new(diameter, 40.0), egui::Sense::hover());
    let clear_label = crate::i18n::t("app_lock.clear");
    let clear_galley = painter.layout_no_wrap(
        clear_label.clone(),
        crate::theme::medium(tokens::lock::OPTION_SIZE),
        rgb(t.text_secondary),
    );
    let clear_rect = egui::Rect::from_min_size(
        egui::Pos2::new(row.min.x, row.min.y),
        Vec2::new(clear_galley.size().x + 32.0, 40.0),
    );
    let clear_resp =
        ui.interact(clear_rect, egui::Id::unique((id_salt, "pin_clear")), egui::Sense::click());
    clear_resp
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, clear_label.clone()));
    let hov = crate::anim::hover_factor(ui, (id_salt, "pin_clear"), clear_resp.hovered());
    if hov > 0.001 {
        painter.rect_filled(
            clear_rect,
            egui::CornerRadius::same(tokens::lock::ACTION_RADIUS),
            crate::theme::glass_wash(t, t.bg_panel_alt, (hov * 160.0) as u8),
        );
    }
    if clear_resp.has_focus() {
        painter.rect_stroke(
            clear_rect,
            egui::CornerRadius::same(tokens::lock::ACTION_RADIUS),
            egui::Stroke::new(2.0_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    painter.galley(
        clear_rect.center() - clear_galley.size() / 2.0,
        clear_galley,
        rgb(t.text_secondary),
    );
    if clear_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        entry.clear();
    }

    let back_rect = egui::Rect::from_min_size(
        egui::Pos2::new(row.max.x - 56.0, row.min.y),
        Vec2::new(56.0, 40.0),
    );
    let back_resp =
        ui.interact(back_rect, egui::Id::unique((id_salt, "pin_back")), egui::Sense::click());
    let back_label = crate::i18n::t("app_lock.delete_digit");
    back_resp
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, back_label.clone()));
    let hov = crate::anim::hover_factor(ui, (id_salt, "pin_back"), back_resp.hovered());
    if hov > 0.001 {
        painter.rect_filled(
            back_rect,
            egui::CornerRadius::same(tokens::lock::ACTION_RADIUS),
            crate::theme::glass_wash(t, t.bg_panel_alt, (hov * 160.0) as u8),
        );
    }
    if back_resp.has_focus() {
        painter.rect_stroke(
            back_rect,
            egui::CornerRadius::same(tokens::lock::ACTION_RADIUS),
            egui::Stroke::new(2.0_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    crate::icons::draw(
        &painter,
        crate::icons::Icon::Backspace,
        back_rect.center(),
        24.0,
        rgb(t.text_secondary),
        rgb(t.bg_panel),
    );
    if back_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(back_label).clicked()
    {
        entry.pop();
    }
}

/// The lock primary action (Unlock / Continue / Create
/// code) at a caller-chosen width: one pill shape in both
/// states, armed in the accent, empty on the quiet tile
/// rung with faint ink, so the empty state never reads as
/// a washed-out version of the armed one. Returns whether
/// it was clicked; a disabled pill reports no click.
pub(crate) fn lock_primary_button(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    label: &str,
    enabled: bool,
    width: f32,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(width.min(ui.available_width()).max(0.0), 44.0),
        if enabled { egui::Sense::click() } else { egui::Sense::hover() },
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label.to_owned()));
    let hov = if enabled {
        crate::anim::hover_factor(ui, ("lock_primary", label.to_owned()), resp.hovered())
    } else {
        0.0
    };
    let painter = ui.painter().clone();
    let (fill, ink) = if enabled {
        (
            rgb(core::theme::mix(t.accent, core::theme::hover_step(t.accent), hov)),
            rgb(t.on_accent()),
        )
    } else if t.is_light() {
        (rgb(t.bg_tile), rgb(t.text_secondary))
    } else {
        (rgb(t.bg_panel_alt), rgb(t.text_secondary))
    };
    painter.rect_filled(rect, egui::CornerRadius::same(tokens::lock::SUBMIT_RADIUS), fill);
    if !enabled {
        painter.rect_stroke(
            rect,
            egui::CornerRadius::same(tokens::lock::SUBMIT_RADIUS),
            egui::Stroke::new(1.0_f32, rgb(core::theme::mix(t.border, t.text_faint, 0.4))),
            egui::StrokeKind::Inside,
        );
    }
    if enabled && resp.has_focus() {
        painter.rect_stroke(
            rect,
            egui::CornerRadius::same(tokens::lock::SUBMIT_RADIUS),
            egui::Stroke::new(1.5_f32, rgb(t.on_accent())),
            egui::StrokeKind::Inside,
        );
    }
    let shown = crate::widgets::ellipsize(
        ui,
        label,
        crate::theme::medium(tokens::TEXT_BODY2),
        (rect.width() - 32.0).max(0.0),
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        shown,
        crate::theme::medium(tokens::TEXT_BODY2),
        ink,
    );
    enabled && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// A quiet centred text action (the mode toggle, Back):
/// secondary ink, hover wash, no pill competing with the
/// primary action and no accent shouting over it.
pub(crate) fn mode_toggle(ui: &mut egui::Ui, t: core::theme::Tokens, label: &str) -> bool {
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        crate::theme::medium(tokens::lock::META_SIZE),
        rgb(t.text_secondary),
    );
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new((galley.size().x + 24.0).min(ui.available_width()).max(0.0), 30.0),
        egui::Sense::click(),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.to_owned()));
    let hov = crate::anim::hover_factor(ui, ("mode_toggle", label.to_owned()), resp.hovered());
    if hov > 0.001 {
        // The search rung stepped in from the surface:
        // panel-alt at partial alpha is white on white in
        // the light scheme, on the dialog and lock screen
        // alike.
        let fill = core::theme::mix(t.bg_panel, t.bg_search, hov);
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(tokens::lock::KEY_RADIUS),
            rgb(fill),
        );
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(tokens::lock::KEY_RADIUS),
            egui::Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    let shown = crate::widgets::ellipsize(
        ui,
        label,
        crate::theme::medium(tokens::lock::META_SIZE),
        (rect.width() - 24.0).max(0.0),
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        shown,
        crate::theme::medium(tokens::lock::META_SIZE),
        rgb(t.text_secondary),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The wrong-code shake: when `nonce` changes to a new
/// nonzero value the dial shakes for under half a second
/// with a decaying swing, then rest. Repaints only while
/// shaking.
pub(crate) fn shake_offset(ctx: &egui::Context, id_salt: &'static str, nonce: u32) -> f32 {
    let id = egui::Id::unique((id_salt, "shake"));
    let now = ctx.input(|i| i.time);
    let (seen, start) = ctx.data(|d| d.get_temp::<(u32, f64)>(id)).unwrap_or((0, 0.0));
    let start = if nonce != seen {
        let start = if nonce == 0 { 0.0 } else { now };
        ctx.data_mut(|d| d.insert_temp(id, (nonce, start)));
        start
    } else {
        start
    };
    let elapsed = now - start;
    // Animations off: no shake. The wrong-code state is
    // already carried by the cleared dots and the message.
    if start == 0.0 || elapsed > 0.45 || !crate::motion::enabled(ctx) {
        return 0.0;
    }
    ctx.request_repaint();
    ((elapsed * 42.0).sin() * 9.0 * (-elapsed * 7.0).exp()) as f32
}

/// A centred, wrapping label across an explicit width.
/// Plain labels in a centred layout left-align their text
/// from the centre point and overflow the card on long
/// strings (the unlock prompt's body did exactly that),
/// and the available width inside a centred layout is not
/// the surface width, so callers pass the width and the
/// text paints through a centre-aligned layout job in a
/// rect allocated at exactly that width.
pub(crate) fn centered_label(
    ui: &mut egui::Ui,
    text: &str,
    font: egui::FontId,
    color: egui::Color32,
    width: f32,
) {
    let mut job = egui::text::LayoutJob {
        halign: egui::Align::Center,
        wrap: egui::text::TextWrapping { max_width: width, ..Default::default() },
        ..Default::default()
    };
    job.append(text, 0.0, egui::text::TextFormat { font_id: font, color, ..Default::default() });
    let galley = ui.ctx().fonts_mut(|f| f.layout_job(job));
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, galley.size().y), egui::Sense::hover());
    // In a centred layout the allocated rect lands half a
    // width left of the surface (its right edge on the
    // surface's left edge), so the galley paints half a
    // width right of the rect to land centred. Verified
    // against the lock screenshots, where painting at
    // rect.min put the title on the card's left edge.
    ui.painter().galley(rect.min + Vec2::new(width / 2.0, 0.0), galley, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dial_digits_ring_the_centre_in_reading_order() {
        let center = egui::Pos2::new(200.0, 200.0);
        // "1" at the top, then clockwise; every key on the ring.
        let first = dial_key_center(center, 100.0, 0);
        assert!((first.x - 200.0).abs() < 0.01 && (first.y - 100.0).abs() < 0.01);
        for index in 0..10 {
            let key = dial_key_center(center, 100.0, index);
            assert!((key.distance(center) - 100.0).abs() < 0.01);
            // No key sits on the centre, where the resting
            // pointer would make it look selected.
            assert!(key.distance(center) > 60.0);
        }
        // Neighbours are a full key apart at dial sizes.
        let a = dial_key_center(center, 104.0, 0);
        let b = dial_key_center(center, 104.0, 1);
        assert!(a.distance(b) > 60.0, "chord {}", a.distance(b));
    }

    #[test]
    fn pin_arc_seats_grow_past_the_minimum() {
        assert_eq!(pin_arc_seats(0), core::lockcode::MIN_CODE_LEN);
        assert_eq!(pin_arc_seats(3), core::lockcode::MIN_CODE_LEN);
        assert_eq!(pin_arc_seats(4), 4);
        assert_eq!(pin_arc_seats(7), 7);
    }
}

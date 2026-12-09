//! The PIN dial shared by the lock surfaces: dots, the
//! numeric pad, keyboard entry, the wrong-code shake, the
//! brand mark and the quiet mode toggle. Pure drawing over
//! the caller's entry string; the surfaces in lock_ui own
//! what submitting means.

use crate::theme::rgb;
use eframe::egui::{self, Align2, Vec2};

/// The reserved error line under the dots (or the password
/// field): one line tall whether or not a failure is
/// showing, so the dial holds its place.
pub(crate) fn lock_error_slot(ui: &mut egui::Ui, t: core::theme::Tokens, message: Option<String>) {
    let (slot, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), egui::Sense::hover());
    if let Some(message) = message {
        ui.painter().text(
            slot.center(),
            Align2::CENTER_CENTER,
            message,
            egui::FontId::proportional(12.5),
            rgb(t.danger),
        );
    }
}

/// The brand mark at the head of the lock column: the
/// app's own icon (the shared brand texture, light/dark
/// aware), never an improvised glyph. A decode failure
/// leaves the lock badge instead of a hole.
pub(crate) fn brand_mark(ui: &mut egui::Ui, t: core::theme::Tokens, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    if let Some(tex) = crate::widgets::brand_texture(ui.ctx(), t) {
        ui.painter().image(
            tex,
            rect,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    } else {
        let tint = core::theme::mix(t.accent, t.bg_app, 0.82);
        ui.painter().circle_filled(rect.center(), size / 2.0, rgb(tint));
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Lock,
            rect.center(),
            size * 0.52,
            rgb(t.accent),
            rgb(tint),
        );
    }
}

/// The centred lock badge over the code prompt's title.
pub(crate) fn lock_badge(ui: &mut egui::Ui, t: core::theme::Tokens) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(44.0), egui::Sense::hover());
    let tint = core::theme::mix(t.accent, t.bg_panel, 0.82);
    ui.painter().circle_filled(rect.center(), 22.0, rgb(tint));
    crate::icons::draw(
        ui.painter(),
        crate::icons::Icon::Lock,
        rect.center(),
        22.0,
        rgb(t.accent),
        rgb(tint),
    );
}

/// The PIN dots: at least four seats (the minimum code
/// length), growing as the entry does, filled in the
/// primary ink with a small pop as each digit lands, the
/// whole row shaking on a wrong code. The dots show
/// progress, never the code.
pub(crate) fn draw_pin_dots(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    entry_len: usize,
    shake_x: f32,
    id_salt: &'static str,
) {
    let seats = entry_len.max(core::lockcode::MIN_CODE_LEN);
    let spacing = if seats > 8 { 22.0 } else { 28.0 };
    let width = seats as f32 * spacing;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 18.0), egui::Sense::hover());
    let painter = ui.painter().clone();
    for index in 0..seats {
        let center = egui::Pos2::new(
            rect.min.x + spacing * index as f32 + spacing / 2.0 + shake_x,
            rect.center().y,
        );
        let filled = index < entry_len;
        let pop = crate::anim::swap_factor(ui, (id_salt, "pin_dot", index), filled);
        if filled || pop > 0.001 {
            painter.circle_filled(center, 7.0 * (0.45 + 0.55 * pop), rgb(t.text_primary));
        } else {
            painter.circle_stroke(center, 6.5, egui::Stroke::new(1.5_f32, rgb(t.text_faint)));
        }
    }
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

/// The numeric dial: 1-9, then Clear, 0, backspace, as
/// quiet circles on the tile rung. Hover lifts one value
/// step, press takes the accent-tinted selected fill, so
/// a tap reads at a glance without decoration.
pub(crate) fn draw_pin_pad(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    entry: &mut String,
    key_d: f32,
    id_salt: &'static str,
) {
    const KEYS: [&str; 12] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "clear", "0", "back"];
    let gap = 14.0;
    for row in KEYS.chunks(3) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for key in row {
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(key_d), egui::Sense::click());
                let hov = crate::anim::hover_factor(ui, (id_salt, "pin_key", *key), resp.hovered());
                let pressed = resp.is_pointer_button_down_on();
                let fill = if pressed {
                    rgb(t.chip_active)
                } else if hov > 0.001 {
                    rgb(core::theme::mix(t.bg_tile, core::theme::hover_step(t.bg_tile), hov))
                } else {
                    rgb(t.bg_tile)
                };
                let painter = ui.painter().clone();
                painter.circle_filled(rect.center(), key_d / 2.0, fill);
                match *key {
                    "clear" => {
                        painter.text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            crate::i18n::t("app_lock.clear"),
                            crate::theme::medium(13.0),
                            rgb(t.text_secondary),
                        );
                    }
                    "back" => {
                        crate::icons::draw(
                            &painter,
                            crate::icons::Icon::Backspace,
                            rect.center(),
                            26.0,
                            rgb(t.text_primary),
                            fill,
                        );
                    }
                    digit => {
                        painter.text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            digit,
                            crate::theme::medium(26.0),
                            rgb(if pressed { t.accent } else { t.text_primary }),
                        );
                    }
                }
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                let resp = match *key {
                    "clear" => resp.on_hover_text(crate::i18n::t("app_lock.clear")),
                    "back" => resp.on_hover_text(crate::i18n::t("app_lock.delete_digit")),
                    _ => resp,
                };
                if resp.clicked() {
                    match *key {
                        "clear" => entry.clear(),
                        "back" => {
                            entry.pop();
                        }
                        digit => {
                            if entry.chars().count() < 24 {
                                entry.push_str(digit);
                            }
                        }
                    }
                }
            }
        });
        ui.add_space(gap);
    }
    // The last row's gap is the caller's spacing to own.
    ui.add_space(-gap);
}

/// A quiet centred text action (the mode toggle, Back):
/// accent ink, hover wash, no pill competing with the
/// primary action.
pub(crate) fn mode_toggle(ui: &mut egui::Ui, t: core::theme::Tokens, label: &str) -> bool {
    let galley =
        ui.painter().layout_no_wrap(label.to_owned(), crate::theme::medium(13.5), rgb(t.accent));
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(galley.size().x + 24.0, 30.0), egui::Sense::click());
    let hov = crate::anim::hover_factor(ui, ("mode_toggle", label.to_owned()), resp.hovered());
    if hov > 0.001 {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(15),
            crate::theme::glass_wash(t, t.chip_active, (hov * 160.0) as u8),
        );
    }
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, rgb(t.accent));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The wrong-code shake: when `nonce` changes to a new
/// nonzero value the dots shake for under half a second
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
    if start == 0.0 || elapsed > 0.45 {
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
    job.append(
        text,
        0.0,
        egui::text::TextFormat { font_id: font, color, ..Default::default() },
    );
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

//! The connect screen's native shell: the WA Web link page's
//! anatomy (cream wash, one white card, the footer lines under
//! it) as free painters, per the module fences (no `impl App`
//! here; `connect.rs` owns the flow and calls these).
//!
//! The palette is the link page's own, not the app theme's:
//! WA Web serves this light shell before any account exists,
//! so the screen renders it in both app themes. Values are
//! sourced, not eyeballed: the wash is WhatsApp's published
//! cream token (#FCF5EB, the Project Emerald `pe-cream`), the
//! card is white, the ink is the WA Web charcoal (#1C1E21),
//! the primary button green (#22A861) and the QR module ink
//! (#193234) are measured from the owner's native WA Web
//! screenshots of this exact page, and the link underline is
//! the family badge green (#25D366).

use crate::icons::{draw as draw_icon, Icon};
use crate::theme::rgb;
use crate::tokens;
use core::theme::{Rgb, Tokens};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};

/// The page wash: WhatsApp's published cream.
pub(crate) const WASH: Rgb = Rgb(0xFC, 0xF5, 0xEB);
/// The card surface.
pub(crate) const CARD: Rgb = Rgb(0xFF, 0xFF, 0xFF);
/// Primary ink on the shell (WA Web charcoal).
pub(crate) const INK: Rgb = Rgb(0x1C, 0x1E, 0x21);
/// Secondary ink (captions, the footer lock line).
pub(crate) const INK_SECONDARY: Rgb = Rgb(0x54, 0x65, 0x6F);
/// Faint ink (the terms and disclaimer lines under the
/// card): the family secondary grey-blue stepped down one
/// notch. Those lines paint on the cream wash (#FCF5EB),
/// where the family step (#667781) is 4.29:1, below AA
/// for small text; this step is 4.53:1 on the wash and
/// 4.91:1 on the card.
pub(crate) const INK_FAINT: Rgb = Rgb(0x63, 0x73, 0x7D);
/// Hairlines on the shell: field borders, step discs, the
/// step connector.
pub(crate) const HAIRLINE: Rgb = Rgb(0xD1, 0xD7, 0xDB);
/// The primary button's green, measured from the native
/// page's Next button.
pub(crate) const BUTTON_GREEN: Rgb = Rgb(0x22, 0xA8, 0x61);
/// The link underline green (the family badge green).
pub(crate) const LINK_GREEN: Rgb = Rgb(0x25, 0xD3, 0x66);
/// The QR modules' ink, measured from the native page's code
/// (a deep teal-charcoal, not pure black).
pub(crate) const QR_INK: Rgb = Rgb(0x19, 0x32, 0x34);

/// The shell's palette in one scheme. Light is the native
/// link page's own (above); dark follows the app's measured
/// native dark ladder, so the add-connection screen matches
/// the theme the user already chose instead of flashing a
/// light page inside a dark app.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Palette {
    pub(crate) wash: Rgb,
    pub(crate) card: Rgb,
    pub(crate) ink: Rgb,
    pub(crate) ink_secondary: Rgb,
    pub(crate) ink_faint: Rgb,
    pub(crate) hairline: Rgb,
    pub(crate) button_green: Rgb,
    pub(crate) link_green: Rgb,
    pub(crate) dark: bool,
}

pub(crate) const LIGHT: Palette = Palette {
    wash: WASH,
    card: CARD,
    ink: INK,
    ink_secondary: INK_SECONDARY,
    ink_faint: INK_FAINT,
    hairline: HAIRLINE,
    button_green: BUTTON_GREEN,
    link_green: LINK_GREEN,
    dark: false,
};

pub(crate) const DARK: Palette = Palette {
    wash: Rgb(0x16, 0x17, 0x17),
    card: Rgb(0x24, 0x26, 0x26),
    ink: Rgb(0xED, 0xED, 0xED),
    ink_secondary: Rgb(0xB0, 0xB0, 0xB0),
    ink_faint: Rgb(0x8F, 0x8F, 0x8F),
    hairline: Rgb(0x34, 0x36, 0x36),
    button_green: Rgb(0x21, 0xC0, 0x63),
    link_green: Rgb(0x21, 0xC0, 0x63),
    dark: true,
};

pub(crate) fn palette(dark: bool) -> Palette {
    if dark {
        DARK
    } else {
        LIGHT
    }
}

/// The card never grows past this, however wide the window:
/// the native page's card is a fixed-max sheet centred on the
/// wash.
pub(crate) const CARD_MAX_W: f32 = 1060.0;
/// The card's corner radius on the native page: the WDS
/// sheet step (24).
pub(crate) const CARD_RADIUS: u8 = tokens::RADIUS_SHEET;
/// Card padding: the native page's generous inset.
pub(crate) const CARD_PAD_X: f32 = 52.0;
/// Card vertical padding.
pub(crate) const CARD_PAD_Y: f32 = 44.0;
/// The form's width in phone mode: the country pill, the
/// number pill and the picker all span exactly it (the native
/// page's centred form column).
pub(crate) const FORM_W: f32 = 400.0;

/// The card's width for a window: the max sheet, or the
/// window minus a page margin on each side when narrower.
pub(crate) fn card_width(area_w: f32) -> f32 {
    CARD_MAX_W.min((area_w - 48.0).max(0.0))
}

/// Whether a card of this width lays the QR flow out in two
/// columns (steps left, code right) like the native page, or
/// stacks it in one column.
pub(crate) fn two_column(card_w: f32) -> bool {
    card_w >= 880.0
}

/// The page's top-left brand: the app's own mark (the shared
/// brand texture, never improvised) beside the wordmark. The
/// native page carries the WhatsApp logo here; the adaptation
/// is the app's brand in the same seat, in ink.
pub(crate) fn brand_row(ui: &mut egui::Ui, pal: Palette) {
    if let Some(tex) = crate::widgets::brand_texture(
        ui.ctx(),
        if pal.dark { Tokens::native_dark() } else { Tokens::native_light() },
    ) {
        let size = Vec2::splat(30.0);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter().image(
            tex,
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    ui.add_space(8.0);
    ui.label(
        RichText::new("whatNext")
            .font(crate::theme::semibold(tokens::connect::WORDMARK_SIZE))
            .color(rgb(pal.ink)),
    );
}

/// One underlined link in the native page's voice: ink text,
/// a green underline, and an optional trailing glyph (the
/// diagonal arrow on help-style links, the chevron on the
/// mode-switch links). Hand-painted so the underline can wear
/// the green while the text stays ink. Returns the response;
/// the caller decides what a click does.
pub(crate) fn link(
    ui: &mut egui::Ui,
    pal: Palette,
    text: &str,
    glyph: Option<Icon>,
) -> egui::Response {
    link_impl(ui, pal, text, 15.0, glyph, true)
}

fn link_impl(
    ui: &mut egui::Ui,
    pal: Palette,
    text: &str,
    size: f32,
    glyph: Option<Icon>,
    interactive: bool,
) -> egui::Response {
    let font = FontId::proportional(size);
    let text_w = ui
        .ctx()
        .fonts_mut(|f| f.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE).size().x);
    let glyph_w = if glyph.is_some() { 20.0 } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(text_w + glyph_w, size + 8.0),
        if interactive { Sense::click() } else { Sense::hover() },
    );
    let painter = ui.painter();
    let ink = rgb(pal.ink);
    painter.text(Pos2::new(rect.left(), rect.center().y), Align2::LEFT_CENTER, text, font, ink);
    // The underline: 4pt under the text's baseline area, in
    // the family green, spanning the words only.
    let y = rect.bottom() - 2.0;
    painter.line_segment(
        [Pos2::new(rect.left(), y), Pos2::new(rect.left() + text_w, y)],
        Stroke::new(2.0_f32, rgb(pal.link_green)),
    );
    if let Some(icon) = glyph {
        let center = Pos2::new(rect.left() + text_w + 10.0, rect.center().y);
        let bg = rgb(pal.card);
        draw_icon(painter, icon, center, 15.0, ink, bg);
    }
    if interactive {
        let link_label = text.to_owned();
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, link_label.clone()));
        if resp.has_focus() {
            painter.rect_stroke(
                rect,
                CornerRadius::same(tokens::RADIUS_HAIRLINE),
                Stroke::new(1.5_f32, rgb(pal.link_green)),
                egui::StrokeKind::Inside,
            );
        }
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// The native page's primary button: a green pill, white
/// medium label, sized to its text. Hand-painted (like the
/// shared app button) so its fill is the measured green and
/// its label the page's 15pt, not the app button's 12pt.
pub(crate) fn primary_button(ui: &mut egui::Ui, pal: Palette, label: &str) -> egui::Response {
    let font = crate::theme::medium(tokens::connect::BUTTON_LABEL_SIZE);
    let text_w = ui
        .ctx()
        .fonts_mut(|f| f.layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE).size().x);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(text_w + 56.0, 40.0), Sense::click());
    let hov = crate::anim::hover_factor(ui, ("connect_primary", label), resp.hovered());
    let press =
        crate::anim::press_factor(ui, ("connect_primary", label), resp.is_pointer_button_down_on());
    let hovered = core::theme::hover_step(pal.button_green);
    let active = core::theme::pressed_step(pal.button_green);
    let cur = core::theme::mix(core::theme::mix(pal.button_green, hovered, hov), active, press);
    let radius = CornerRadius::same((rect.height() / 2.0).round() as u8);
    ui.painter().rect_filled(rect, radius, rgb(cur));
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, font, Color32::WHITE);
    let button_label = label.to_owned();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, button_label.clone()));
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.5_f32, Color32::WHITE),
            egui::StrokeKind::Inside,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// What one step's disc shows: its number, or a check once
/// the flow has actually passed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StepMark {
    Number,
    Check,
}

/// The marks for the connect steps. The steps are actions on
/// the user's phone, which this screen cannot observe one by
/// one, so while pairing is in progress every step is numbered
/// and none is checked: a check would claim progress the flow
/// has not seen. Only a linked session, which proves the
/// whole sequence happened, turns all three into checks.
fn step_marks(complete: bool) -> [StepMark; 3] {
    if complete {
        [StepMark::Check; 3]
    } else {
        [StepMark::Number; 3]
    }
}

/// The native step list: a white disc with a hairline ring
/// and its number (a green check once the flow has linked),
/// one row per step, a hairline connector running down the
/// discs' axis. Row heights come from the laid-out labels, so
/// a wrapped step grows its row instead of clipping.
pub(crate) fn steps(ui: &mut egui::Ui, pal: Palette, items: &[String], complete: bool) {
    let marks = step_marks(complete);
    let width = ui.available_width();
    let text_x = 44.0;
    let font = FontId::proportional(tokens::connect::STEP_SIZE);
    let galleys: Vec<_> = items
        .iter()
        .map(|text| {
            ui.ctx()
                .fonts_mut(|f| f.layout(text.clone(), font.clone(), rgb(pal.ink), width - text_x))
        })
        .collect();
    let heights: Vec<f32> = galleys.iter().map(|g| (g.size().y + 22.0).max(54.0)).collect();
    let total: f32 = heights.iter().sum();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, total), Sense::hover());
    let painter = ui.painter();
    let cx = rect.left() + 14.0;
    let mut y = rect.top();
    let mut centers = Vec::with_capacity(items.len());
    for (i, h) in heights.iter().enumerate() {
        centers.push(Pos2::new(cx, y + h / 2.0));
        if i > 0 {
            let from = Pos2::new(cx, centers[i - 1].y + 15.0);
            let to = Pos2::new(cx, centers[i].y - 15.0);
            painter.line_segment([from, to], Stroke::new(1.0_f32, rgb(pal.hairline)));
        }
        y += h;
    }
    for (i, (center, galley)) in centers.iter().zip(galleys.iter()).enumerate() {
        if marks[i] == StepMark::Check {
            painter.circle_filled(*center, 14.0, rgb(pal.button_green));
            draw_icon(painter, Icon::Check, *center, 15.0, Color32::WHITE, rgb(pal.button_green));
        } else {
            painter.circle_filled(*center, 14.0, rgb(pal.card));
            painter.circle_stroke(*center, 14.0, Stroke::new(1.0_f32, rgb(pal.hairline)));
            painter.text(
                *center,
                Align2::CENTER_CENTER,
                format!("{}", i + 1),
                FontId::proportional(tokens::connect::STEP_NUM_SIZE),
                rgb(pal.ink),
            );
        }
        painter.galley(
            Pos2::new(rect.left() + text_x, center.y - galley.size().y / 2.0),
            galley.clone(),
            rgb(pal.ink),
        );
    }
}

/// The footer block under the card, centred: the sign-up
/// line, the encryption line with its lock, the terms line,
/// and the app's own unofficial-client disclaimer last in
/// the faintest voice. The sign-up and terms links are
/// styled text, not click targets: their native
/// destinations are not destinations this build can open
/// (the gap is recorded with the connect screen's work).
pub(crate) fn footer(ui: &mut egui::Ui, pal: Palette) {
    // Each line is centred as a unit on the page axis: the
    // row is allocated at its measured content width (the
    // column's centre alignment then centres the row), and
    // the parts are laid out inside it.
    let avail = ui.available_width();
    let no_account = crate::i18n::t("connect.no_account");
    let get_started = format!("{} \u{2197}", crate::i18n::t("connect.get_started"));
    let w1 = text_width(ui, &no_account, 15.0) + 6.0 + text_width(ui, &get_started, 15.0);
    if w1 <= avail {
        let (row1, _) = ui.allocate_exact_size(Vec2::new(w1, 23.0), Sense::hover());
        let mut line1 = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(row1)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        line1.label(
            RichText::new(no_account).size(tokens::connect::FOOTER_LINE_SIZE).color(rgb(pal.ink)),
        );
        line1.add_space(6.0);
        if link(&mut line1, pal, &get_started, None).clicked() {
            let _ = open::that("https://www.whatsapp.com/download");
        }
    } else {
        // Narrow window: the line stacks instead of painting
        // past both edges of the column.
        ui.label(
            RichText::new(no_account).size(tokens::connect::FOOTER_LINE_SIZE).color(rgb(pal.ink)),
        );
        if link(ui, pal, &get_started, None).clicked() {
            let _ = open::that("https://www.whatsapp.com/download");
        }
    }
    ui.add_space(16.0);
    let encrypted = crate::i18n::t("connect.footer_encrypted");
    let w2 = 16.0 + 6.0 + text_width(ui, &encrypted, 14.0);
    if w2 <= avail {
        let (row2, _) = ui.allocate_exact_size(Vec2::new(w2, 16.0), Sense::hover());
        let mut line2 = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(row2)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let (icon_rect, _) = line2.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
        draw_icon(
            line2.painter(),
            Icon::Lock,
            icon_rect.center(),
            15.0,
            rgb(pal.ink_secondary),
            rgb(pal.wash),
        );
        line2.add_space(6.0);
        line2
            .label(RichText::new(encrypted).size(tokens::TEXT_BODY2).color(rgb(pal.ink_secondary)));
    } else {
        ui.label(RichText::new(encrypted).size(tokens::TEXT_BODY2).color(rgb(pal.ink_secondary)));
    }
    ui.add_space(12.0);
    if ui
        .add(
            egui::Label::new(
                RichText::new(crate::i18n::t("connect.terms_privacy"))
                    .size(tokens::connect::TERMS_SIZE)
                    .color(rgb(pal.ink_faint)),
            )
            .sense(Sense::click()),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        let _ = open::that("https://www.whatsapp.com/legal");
    }
    ui.add_space(8.0);
    ui.label(
        RichText::new(crate::i18n::t("connect.disclaimer"))
            .size(tokens::connect::FOOTNOTE_SIZE)
            .color(rgb(pal.ink_faint)),
    );
}

/// The demo entry under the card: a quiet pill in the
/// footer's voice, discoverable without competing with
/// the pairing flow.
pub(crate) fn demo_entry(ui: &mut egui::Ui, pal: Palette, label: &str) -> egui::Response {
    let font = FontId::proportional(tokens::connect::DEMO_ENTRY_SIZE);
    let text_w = text_width(ui, label, tokens::connect::DEMO_ENTRY_SIZE);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(text_w + 44.0, 34.0), Sense::click());
    // A quiet pill, not faded text alone: the demo is
    // whatNext's own door, so it reads as an entry at a
    // glance while staying below the pairing flow. The
    // hairline and the accent dot carry it at rest; hover
    // warms the fill toward the button green on the
    // shared spring.
    let hov = crate::anim::hover_factor(ui, "connect_demo_entry", resp.hovered());
    let fill = core::theme::mix(pal.wash, pal.button_green, hov * 0.14);
    let ring = core::theme::mix(pal.hairline, pal.button_green, hov * 0.7);
    let radius = CornerRadius::same((rect.height() / 2.0).round() as u8);
    ui.painter().rect_filled(rect, radius, rgb(fill));
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, rgb(ring)),
        egui::StrokeKind::Inside,
    );
    ui.painter().circle_filled(
        Pos2::new(rect.left() + 16.0, rect.center().y),
        3.0,
        rgb(pal.button_green),
    );
    let color = core::theme::mix(pal.ink_secondary, pal.ink, hov);
    ui.painter().text(
        Pos2::new(rect.center().x + 8.0, rect.center().y),
        Align2::CENTER_CENTER,
        label,
        font,
        rgb(color),
    );
    let entry_label = label.to_owned();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, entry_label.clone()));
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.5_f32, rgb(pal.button_green)),
            egui::StrokeKind::Inside,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The laid-out width of one line of text in the given
/// proportional size, for the footer's centred rows.
fn text_width(ui: &egui::Ui, text: &str, size: f32) -> f32 {
    ui.ctx()
        .fonts_mut(|f| {
            f.layout_no_wrap(text.to_owned(), FontId::proportional(size), Color32::WHITE)
        })
        .size()
        .x
}

/// The app's own mark at the QR's centre: the shared brand
/// texture (the whatNext bubble from `packaging/icons/`),
/// in the seat the native page gives its own logo. The mark
/// is the black variant: this shell is always the light one
/// and the disc is white, so the dark mark reads exactly as
/// the native glyph did in its measured ink. The disc and
/// mark scale with the code (the native proportions: disc
/// about 27% of the code's width, mark about 21%), and the
/// mark paints square: it is a square raster, so the old
/// glyph's 372/384 aspect would distort it. A decode failure
/// paints no mark rather than an imitation.
pub(crate) fn paint_qr_center(painter: &egui::Painter, rect: Rect) {
    let center = rect.center();
    painter.circle_filled(center, rect.width() * 0.135, Color32::WHITE);
    if let Some(tex) = crate::widgets::brand_texture(painter.ctx(), Tokens::native_light()) {
        let w = rect.width() * 0.21;
        let glyph = Rect::from_center_size(center, Vec2::splat(w));
        painter.image(
            tex,
            glyph,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
}

/// Where the account popup sits: anchored to the rail
/// avatar, opening right and up from the avatar's bottom
/// edge, and clamped inside the screen with an 8-point
/// margin. Without an anchor (portrait has no rail) it
/// falls back to the centred placement the modal used:
/// horizontally centred, 96 points below the top.
pub(crate) fn account_popup_rect(
    anchor: Option<Pos2>,
    size: Vec2,
    screen: egui::Rect,
) -> egui::Rect {
    let min = match anchor {
        Some(anchor) => Pos2::new(anchor.x + 36.0, anchor.y + 20.0 - size.y),
        None => Pos2::new(screen.center().x - size.x / 2.0, screen.top() + 96.0),
    };
    let max_x = (screen.max.x - 8.0 - size.x).max(screen.min.x + 8.0);
    let max_y = (screen.max.y - 8.0 - size.y).max(screen.min.y + 8.0);
    let min =
        Pos2::new(min.x.clamp(screen.min.x + 8.0, max_x), min.y.clamp(screen.min.y + 8.0, max_y));
    egui::Rect::from_min_size(min, size)
}

/// The account popup's height: one row per other stored
/// account plus the session rows, capped at the window so
/// the rows scroll inside it instead of running off the
/// bottom edge.
pub(crate) fn account_menu_height(
    can_log_out: bool,
    other_slots: usize,
    demo_active: bool,
    app_lock_enabled: bool,
    area_h: f32,
) -> f32 {
    ((if can_log_out { 384.0 } else { 334.0 })
        + other_slots as f32 * 50.0
        + if demo_active { 50.0 } else { 0.0 }
        + if app_lock_enabled { 50.0 } else { 0.0 })
    .min((area_h - 16.0).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::{
        account_menu_height, account_popup_rect, card_width, paint_qr_center, step_marks,
        two_column, StepMark, CARD_MAX_W,
    };

    #[test]
    fn qr_center_paints_the_whatnext_mark_not_the_whatsapp_logo() {
        // The QR centre must carry the app's own mark, never the
        // WhatsApp logo: paint it on a bare context and read the
        // textures the paint allocated by name. On the old code
        // this fails: the paint loaded `connect-wa-logo` and
        // never touched the brand texture.
        let ctx = egui::Context::default();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(304.0));
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1440.0, 900.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            paint_qr_center(ui.painter(), rect);
        });
        // The paint allocates textures; the run's delta must be
        // cleared before the context drops, or egui's
        // debug_assert on unapplied deltas fails the test (the
        // shell tests do the same).
        out.textures_delta.clear();
        let names: Vec<String> =
            ctx.tex_manager().read().allocated().map(|(_, meta)| meta.name.clone()).collect();
        assert!(
            names.iter().any(|name| name == "whatNext-brand"),
            "the QR centre paints the shared whatNext brand texture, got: {names:?}"
        );
        assert!(
            !names.iter().any(|name| name == "connect-wa-logo"),
            "the WhatsApp logo texture must never load, got: {names:?}"
        );
    }

    #[test]
    fn steps_are_numbered_until_the_flow_actually_links() {
        // In progress, no step may wear a check: the steps
        // happen on the phone, where this screen cannot see
        // them.
        assert_eq!(step_marks(false), [StepMark::Number; 3]);
        // A linked session proves the whole sequence happened.
        assert_eq!(step_marks(true), [StepMark::Check; 3]);
    }

    #[test]
    fn card_caps_at_the_native_max_and_respects_the_margins() {
        assert_eq!(card_width(1920.0), CARD_MAX_W);
        assert_eq!(card_width(1280.0), CARD_MAX_W);
        assert_eq!(card_width(800.0), 752.0);
        assert_eq!(card_width(390.0), 342.0);
    }

    #[test]
    fn account_menu_caps_at_the_minimum_window() {
        // Many stored accounts at the 480pt minimum height:
        // the popup fits the window and its rows scroll.
        let h = account_menu_height(true, 12, true, true, 480.0);
        assert_eq!(h, 464.0);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320.0, 480.0));
        let rect = account_popup_rect(None, egui::vec2(296.0, h), screen);
        assert!(screen.contains_rect(rect), "popup {rect:?} inside {screen:?}");
        // A roomy window keeps the natural height.
        assert_eq!(account_menu_height(false, 1, false, false, 900.0), 384.0);
        // A point height under the old 160 pt floor (a
        // raised render scale) keeps yielding instead of
        // running off the bottom edge.
        assert_eq!(account_menu_height(true, 12, true, true, 150.0), 134.0);
    }

    #[test]
    fn two_columns_only_when_the_card_can_hold_them() {
        assert!(two_column(CARD_MAX_W));
        assert!(two_column(880.0));
        assert!(!two_column(879.0));
        assert!(!two_column(342.0));
    }
}

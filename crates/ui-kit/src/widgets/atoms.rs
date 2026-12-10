//! Layout atoms: the section label, the hairline divider and
//! the flat section card. One home each, so a panel never
//! hand-rolls its own dialect of the same native atom.
//!
//! The values are the shipped native ones, moved unchanged:
//! section labels at the WDS Body3 step (12) semibold in the
//! secondary tone, body section labels at Body2 (14) regular,
//! dividers one point in the border tone (soft at alpha 100
//! inside a section, full where a section itself breaks),
//! and sections flat on the panel with no fill, radius or
//! shadow of their own, the reference client's presentation.

use crate::theme::{rgb, TEXT_BODY2, TEXT_LABEL};
use core::theme::Tokens;
use egui::{self, Color32, Stroke};

/// The soft divider alpha: a hairline inside one section
/// reads at this alpha of the border tone, never at full
/// border contrast.
pub const HAIRLINE_SOFT_ALPHA: u8 = 100;

/// The section label above a grouped list: semibold at the
/// 12 pt step in the secondary tone. Callers own the casing
/// (the status panel uppercases, like native) and the air
/// around the label.
pub fn section_label(ui: &mut egui::Ui, t: Tokens, text: &str) {
    // All-caps labels (the status panel's RECENT and
    // VIEWED, like native) carry overline tracking; a
    // mixed-case label keeps the body setting.
    let caps = text.chars().any(char::is_alphabetic) && !text.chars().any(char::is_lowercase);
    let tracking = if caps { crate::tokens::widgets::TRACKING_OVERLINE } else { 0.0 };
    ui.label(
        egui::RichText::new(text)
            .font(crate::theme::semibold(TEXT_LABEL))
            .extra_letter_spacing(tracking)
            .color(rgb(t.text_secondary)),
    );
}

/// The body-size section label: regular at the 14 pt step in
/// the secondary tone, for sections whose label reads as a
/// field name rather than a group heading.
pub fn section_label_body(ui: &mut egui::Ui, t: Tokens, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .font(egui::FontId::proportional(TEXT_BODY2))
            .color(rgb(t.text_secondary)),
    );
}

/// One full-contrast hairline divider, inset from the left
/// edge by `inset_left` points so it can start under a row's
/// text column instead of its avatar slot.
pub fn hairline(ui: &mut egui::Ui, t: Tokens, inset_left: f32) {
    hairline_paint(ui, rgb(t.border), inset_left);
}

/// The soft hairline between two rows of one section: the
/// border tone at [`HAIRLINE_SOFT_ALPHA`], inset like
/// [`hairline`].
pub fn hairline_soft(ui: &mut egui::Ui, t: Tokens, inset_left: f32) {
    let c = rgb(t.border);
    let soft = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), HAIRLINE_SOFT_ALPHA);
    hairline_paint(ui, soft, inset_left);
}

fn hairline_paint(ui: &mut egui::Ui, color: Color32, inset_left: f32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
    ui.painter().hline(
        (rect.left() + inset_left)..=rect.right(),
        rect.center().y,
        Stroke::new(1.0_f32, color),
    );
}

/// One grouped section, flat on the panel: no fill, border,
/// radius, shadow or padding of its own. Sections separate
/// by spacing and rows inside a section by hairlines, the
/// native settings and info-dock presentation. The section
/// spans the full available width, so a section whose body
/// is one short row never hugs its content while its
/// neighbours stretch.
pub fn flat_section<R>(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            body(ui)
        })
        .inner
}

/// One emoji glyph cell of a picker grid: a fixed square so
/// wrapped rows lay out as an even grid regardless of each
/// glyph's own advance width, answering the pointer with
/// the hover wash and press dip on the shared springs and
/// the accent ring under keyboard focus. The composer
/// picker's cells wear this anatomy; the channel, list and
/// about emoji popups hand-rolled frameless stock buttons
/// that gave no feedback and read as printed text.
pub fn emoji_cell(
    ui: &mut egui::Ui,
    t: Tokens,
    glyph: &str,
    glyph_size: f32,
    cell: f32,
    key: impl std::hash::Hash + std::fmt::Debug,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::Vec2::splat(cell), egui::Sense::click());
    let hov = crate::anim::hover_factor(ui, ("emoji_cell_hover", &key), resp.hovered());
    let press = crate::anim::press_scale_factor(
        ui,
        ("emoji_cell_press", &key),
        resp.is_pointer_button_down_on(),
    );
    if hov > 0.001 {
        let fill = core::theme::mix(t.bg_panel, t.bg_panel_alt, hov * 0.55);
        ui.painter().rect_filled(rect, egui::CornerRadius::same(t.radius.micro), rgb(fill));
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(0.75),
            egui::CornerRadius::same(t.radius.micro),
            egui::Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    let scale = 1.0 + 0.08 * hov - 0.10 * press;
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        glyph,
        egui::FontId::proportional(glyph_size * scale),
        rgb(t.text_primary),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, glyph.to_owned()));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run<R>(width: f32, body: impl FnOnce(&mut egui::Ui) -> R) -> (R, Vec<egui::Shape>) {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut result = None;
        let mut body = Some(body);
        let mut out = ctx.run_pass(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 200.0),
                )),
                ..Default::default()
            },
            |ctx| {
                let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 200.0));
                let mut ui = egui::Ui::new(
                    ctx.clone(),
                    egui::Id::unique("atoms-test"),
                    egui::UiBuilder::new()
                        .max_rect(rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                if let Some(body) = body.take() {
                    result = Some(body(&mut ui));
                }
            },
        );
        out.textures_delta.clear();
        let shapes = out.shapes.into_iter().map(|clipped| clipped.shape).collect();
        (result.expect("the body ran"), shapes)
    }

    #[test]
    fn hairline_is_one_point_and_starts_at_its_inset() {
        let t = Tokens::dark();
        let ((), shapes) = run(300.0, |ui| hairline_soft(ui, t, 38.0));
        let line = shapes
            .iter()
            .find_map(|shape| match shape {
                egui::Shape::LineSegment { points, stroke } => Some((points, stroke)),
                _ => None,
            })
            .expect("the hairline paints one line segment");
        assert_eq!(line.0[0].x, 38.0, "the line starts at the label-line inset");
        assert_eq!(line.0[1].x, 300.0, "the line runs to the section edge");
        assert_eq!(line.1.width, 1.0);
        assert_eq!(line.1.color.a(), HAIRLINE_SOFT_ALPHA);
    }

    /// All-caps section labels paint wider than the same
    /// glyphs set solid: the overline tracking is real
    /// letter spacing in the galley, not a comment.
    #[test]
    fn caps_section_label_carries_overline_tracking() {
        let t = Tokens::dark();
        let width = |text: &str| {
            let (_, shapes) = run(300.0, |ui| section_label(ui, t, text));
            shapes
                .iter()
                .find_map(|shape| match shape {
                    egui::Shape::Text(text_shape) => Some(text_shape.galley.size().x),
                    _ => None,
                })
                .expect("the label paints one text shape")
        };
        let caps = width("RECENT");
        let solid = {
            let ctx = egui::Context::default();
            crate::theme::install_fonts(&ctx);
            let mut warm = ctx.run_pass(egui::RawInput::default(), |_| {});
            warm.textures_delta.clear();
            ctx.fonts_mut(|f| {
                f.layout_no_wrap(
                    "RECENT".to_owned(),
                    crate::theme::semibold(TEXT_LABEL),
                    egui::Color32::WHITE,
                )
                .size()
                .x
            })
        };
        assert!(
            caps > solid + 2.0,
            "caps label {caps} must exceed the solid setting {solid} by the tracking"
        );
    }

    #[test]
    fn flat_section_spans_the_available_width() {
        let (width, _) = run(300.0, |ui| flat_section(ui, |ui| ui.available_width()));
        assert_eq!(width, 300.0);
    }
}

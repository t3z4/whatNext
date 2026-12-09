//! The unknown-business safety card over the composer: its
//! text and the Block / Keep outline pills. Split out of
//! `composer` under the module fences; the composer decides
//! when the card stands and applies the pick.

use super::*;

/// The unknown-business safety card itself: a full-width
/// card pinned over the composer, its text on the left
/// and the two outline pills on the right, Block in the
/// danger tone with the block glyph, Keep in the accent
/// tone with the check-circle glyph, the native card's
/// anatomy. Returns the pick (true: block, false: keep)
/// for the caller to apply once the composer Area's
/// paint is done.
pub(super) fn safety_card_row(ui: &mut egui::Ui, t: Tokens) -> Option<bool> {
    let width = ui.available_width();
    let block_label = crate::i18n::t("conversation.safety_block");
    let keep_label = crate::i18n::t("conversation.safety_keep");
    let label_font = crate::theme::medium(14.0);
    let label_w = |ui: &egui::Ui, s: &str| {
        ui.ctx()
            .fonts_mut(|f| f.layout_no_wrap(s.to_owned(), label_font.clone(), Color32::WHITE))
            .size()
            .x
    };
    let block_w = 12.0 + 18.0 + 6.0 + label_w(ui, &block_label) + 14.0;
    let keep_w = 12.0 + 18.0 + 6.0 + label_w(ui, &keep_label) + 14.0;
    let buttons_w = block_w + 10.0 + keep_w;
    let pad = 16.0;
    // Narrow panes stack: the text takes the full card
    // width and the pills move to their own row under it,
    // the native phone arrangement. Side by side below
    // roughly 560 points starves the text into a
    // word-per-line column (the owner's narrow-window
    // report), because the pills keep their full width.
    let stacked = width - pad * 2.0 - buttons_w - 16.0 < 240.0;
    let text_w = if stacked { width - pad * 2.0 } else { width - pad * 2.0 - buttons_w - 16.0 };
    let job = egui::text::LayoutJob::simple(
        core::bidi::display(&crate::i18n::t("conversation.unknown_business_safety")),
        FontId::proportional(15.0),
        rgb(t.text_primary),
        text_w.max(48.0),
    );
    let galley = ui.ctx().fonts_mut(|f| f.layout_job(job));
    let card_h = if stacked {
        galley.size().y + 28.0 + 36.0 + 12.0
    } else {
        (galley.size().y + 28.0).max(56.0)
    };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, card_h), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect(
        rect,
        CornerRadius::same(t.radius.panel),
        rgb(t.bubble_in),
        Stroke::new(1.0, rgb(t.border)),
        egui::StrokeKind::Inside,
    );
    let text_top =
        if stacked { rect.top() + 14.0 } else { rect.center().y - galley.size().y / 2.0 };
    let text_h = galley.size().y;
    painter.galley(Pos2::new(rect.left() + pad, text_top), galley, rgb(t.text_primary));
    let mut action = None;
    let mid_y = if stacked { rect.top() + 14.0 + text_h + 12.0 + 18.0 } else { rect.center().y };
    let block_rect = egui::Rect::from_min_size(
        Pos2::new(rect.right() - pad - buttons_w, mid_y - 18.0),
        Vec2::new(block_w, 36.0),
    );
    let keep_rect = egui::Rect::from_min_size(
        Pos2::new(block_rect.right() + 10.0, mid_y - 18.0),
        Vec2::new(keep_w, 36.0),
    );
    for (brect, icon, label, tone, is_block) in [
        (block_rect, crate::icons::Icon::Block, block_label, t.danger, true),
        (keep_rect, crate::icons::Icon::CheckCircle, keep_label, t.accent, false),
    ] {
        if safety_card_button(
            ui,
            &painter,
            t,
            brect,
            icon,
            &label,
            tone,
            is_block,
            mid_y,
            &label_font,
        ) {
            action = Some(is_block);
        }
    }
    action
}

/// One safety-card outline pill: its glyph and label, the
/// hover fill, the accessible name, and the focus ring.
/// Returns true on click.
#[allow(clippy::too_many_arguments)]
fn safety_card_button(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    t: Tokens,
    brect: egui::Rect,
    icon: crate::icons::Icon,
    label: &str,
    tone: core::theme::Rgb,
    is_block: bool,
    mid_y: f32,
    label_font: &FontId,
) -> bool {
    let resp = ui.interact(brect, egui::Id::unique(("safety_card_btn", is_block)), Sense::click());
    painter.rect(
        brect,
        CornerRadius::same(18),
        if resp.hovered() { rgb(core::theme::hover_step(t.bubble_in)) } else { rgb(t.bubble_in) },
        Stroke::new(1.0, rgb(t.border)),
        egui::StrokeKind::Inside,
    );
    crate::icons::draw(
        painter,
        icon,
        Pos2::new(brect.left() + 21.0, mid_y),
        18.0,
        rgb(tone),
        rgb(t.bubble_in),
    );
    painter.text(
        Pos2::new(brect.left() + 36.0, mid_y),
        egui::Align2::LEFT_CENTER,
        label,
        label_font.clone(),
        rgb(tone),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.to_owned()));
    if resp.has_focus() {
        painter.rect_stroke(
            brect,
            CornerRadius::same(18),
            Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    let clicked = resp.clicked();
    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    clicked
}

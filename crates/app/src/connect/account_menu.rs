//! The account menu's row painters: the action row
//! shape and the stored-account switch rows.

use super::*;

/// An account-menu row label on one line, truncated
/// with an ellipsis to the row's width: a long account
/// label or localized action name ends inside the
/// popup, never past its edge.
fn menu_label_galley(
    painter: &egui::Painter,
    label: &str,
    max_w: f32,
    color: egui::Color32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        label.to_owned(),
        egui::TextFormat {
            font_id: FontId::proportional(tokens::connect::ROW_LABEL_SIZE),
            color,
            ..Default::default()
        },
    );
    job.wrap.max_width = max_w.max(0.0);
    job.wrap.max_rows = 1;
    job.wrap.overflow_character = Some('…');
    painter.layout_job(job)
}

/// One account-menu action row: a 44-point row with
/// the hover wash, an icon slot at +26 and the label
/// at +52. Paints the wash and label and returns the
/// icon centre and the click; the caller paints its
/// icon and runs its action.
pub(super) fn account_menu_row(
    ui: &mut egui::Ui,
    t: Tokens,
    size: Vec2,
    label: &str,
    danger: bool,
) -> (Pos2, bool) {
    let (rrect, rresp) = ui.allocate_exact_size(Vec2::new(size.x - 28.0, 44.0), Sense::click());
    // The hover wash eases in on the shared spring, like
    // every other menu row, instead of snapping on.
    let hov = crate::anim::hover_factor(ui, ("account_menu_row", label), rresp.hovered());
    if hov > 0.001 {
        let base = if t.is_light() { t.bg_panel } else { t.bg_app };
        ui.painter().rect_filled(
            rrect,
            CornerRadius::same(tokens::RADIUS_SMALL),
            rgb(core::theme::mix(base, t.bg_panel_alt, hov)),
        );
    }
    let label_galley = menu_label_galley(
        ui.painter(),
        label,
        (rrect.width() - 64.0).max(0.0),
        rgb(if danger { t.danger } else { t.text_primary }),
    );
    ui.painter().galley(
        Pos2::new(rrect.left() + 52.0, rrect.center().y - label_galley.size().y / 2.0),
        label_galley,
        rgb(if danger { t.danger } else { t.text_primary }),
    );
    let row_label = label.to_owned();
    rresp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::MenuItem, true, row_label.clone()));
    if rresp.has_focus() {
        crate::widgets::paint_row_focus_ring(ui, t, rrect);
    }
    (Pos2::new(rrect.left() + 26.0, rrect.center().y), rresp.clicked())
}

/// The other stored accounts as switch rows in the account
/// menu: one row each, so every session on this device is
/// reachable from the switcher. Returns the clicked slot.
pub(super) fn account_switch_rows(
    ui: &mut egui::Ui,
    t: Tokens,
    width: f32,
    known: &[crate::state::AccountSlot],
    current: &str,
    exiting: bool,
) -> Option<String> {
    let mut chosen = None;
    for slot in known.iter().filter(|slot| slot.id != current) {
        ui.add_space(SP_1_5);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width - 28.0, 44.0), Sense::click());
        let hov = crate::anim::hover_factor(ui, ("account_switch_row", &slot.id), resp.hovered());
        if hov > 0.001 {
            let base = if t.is_light() { t.bg_panel } else { t.bg_app };
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(tokens::RADIUS_SMALL),
                rgb(core::theme::mix(base, t.bg_panel_alt, hov)),
            );
        }
        crate::widgets::paint_own_avatar(
            ui.painter(),
            Pos2::new(rect.left() + 26.0, rect.center().y),
            14.0,
        );
        let label = if slot.label.is_empty() {
            crate::i18n::t("account.stored_account")
        } else {
            slot.label.clone()
        };
        let label_galley = menu_label_galley(
            ui.painter(),
            &label,
            (rect.width() - 64.0).max(0.0),
            rgb(t.text_primary),
        );
        ui.painter().galley(
            Pos2::new(rect.left() + 52.0, rect.center().y - label_galley.size().y / 2.0),
            label_galley,
            rgb(t.text_primary),
        );
        let row_label = label.clone();
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::MenuItem, true, row_label.clone())
        });
        if resp.has_focus() {
            crate::widgets::paint_row_focus_ring(ui, t, rect);
        }
        if resp.clicked() && !exiting {
            chosen = Some(slot.id.clone());
        }
    }
    chosen
}

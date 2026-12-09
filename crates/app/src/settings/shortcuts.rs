//! The Keyboard shortcuts dialog. Like the reference
//! client, the settings list entry opens the modal dialog
//! directly: label and key-cap rows in two columns (one at
//! narrow widths) over a
//! dim, scrollable, with one green OK button. There is no
//! shortcuts settings page behind the entry (a page whose
//! only row opened this dialog was a wrapper, not a
//! destination). The rows render from the same table the
//! shortcut handler answers (crate::shortcuts::SHORTCUTS),
//! so the dialog cannot promise a chord the app does not
//! honor, or hide one it does.

use super::*;
use crate::shortcuts::{Shortcut, ShortcutSection};

impl App {
    /// The Keyboard shortcuts modal: the shared tinted
    /// backdrop over the app, a centered panel on the one
    /// centered-dialog shell (dialog radius, modal shadow,
    /// popup fill) with the title, the two-column
    /// scrollable row list (the Calls rows under their own
    /// heading), and the green OK pill at the bottom right.
    /// It rises and fades on the modal spring like the rest
    /// of the dialog family. Clicking the backdrop or
    /// pressing Escape closes it too; the Escape half lives
    /// in the shortcut handler, which stands down for
    /// everything else while the dialog is open.
    pub(crate) fn draw_shortcuts_dialog(&mut self, ctx: &egui::Context) {
        let t = self.tokens();
        let Some(p) = crate::anim::modal_phase(ctx, "shortcuts_dialog", self.shell.shortcuts_open)
        else {
            return;
        };
        let exiting = !self.shell.shortcuts_open;
        let mut close = false;
        if crate::widgets::dialog_backdrop(ctx, "shortcuts_dialog", t, p) && !exiting {
            close = true;
        }
        egui::Area::new(egui::Id::unique("shortcuts_dialog"))
            .pivot(egui::Align2::CENTER_CENTER)
            .anchor(
                egui::Align2::CENTER_CENTER,
                Vec2::new(0.0, (1.0 - p) * crate::motion::MODAL_RISE_PX),
            )
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_opacity(p);
                let screen = ui.ctx().content_rect();
                let width = (screen.width() - 32.0).clamp(240.0, 880.0);
                let height = (screen.height() - 48.0).clamp(280.0, 640.0);
                crate::widgets::dialog_frame(t).inner_margin(Margin::symmetric(28, 24)).show(
                    ui,
                    |ui| {
                        ui.set_width(width - 56.0);
                        ui.set_height(height - 48.0);
                        crate::widgets::dialog_title(ui, &crate::i18n::t("shortcuts.title"));
                        ui.add_space(SP_3);
                        let body_h = (height - 48.0 - 120.0).max(120.0);
                        egui::ScrollArea::vertical()
                            .id_salt("shortcuts_dialog_scroll")
                            .max_height(body_h)
                            .show(ui, |ui| {
                                let main: Vec<&Shortcut> = crate::shortcuts::SHORTCUTS
                                    .iter()
                                    .filter(|s| s.section == ShortcutSection::Main)
                                    .collect();
                                shortcut_columns(ui, t, &main);
                                ui.add_space(SP_4);
                                ui.label(
                                    RichText::new(crate::i18n::t("shortcuts.calls"))
                                        .font(crate::theme::semibold(crate::theme::TEXT_HEADING))
                                        .color(rgb(t.text_primary)),
                                );
                                ui.add_space(SP_3);
                                let calls: Vec<&Shortcut> = crate::shortcuts::SHORTCUTS
                                    .iter()
                                    .filter(|s| s.section == ShortcutSection::Calls)
                                    .collect();
                                shortcut_columns(ui, t, &calls);
                            });
                        ui.add_space(SP_3);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::widgets::button(
                                ui,
                                t,
                                &crate::i18n::t("shortcuts.ok"),
                                crate::widgets::Btn::Primary,
                            )
                            .clicked()
                            {
                                close = true;
                            }
                        });
                    },
                );
            });
        if close {
            self.shell.shortcuts_open = false;
        }
    }
}

/// How many columns the row block lays out at a body
/// width: two at the reference dialog's width, one when
/// the window is narrow enough that a half column would
/// squeeze the label into its key caps (the minimum
/// window leaves each column about 110 px, narrower than
/// most labels plus their chord).
fn shortcut_column_count(body_w: f32) -> usize {
    if body_w < 560.0 {
        1
    } else {
        2
    }
}

/// The dialog's row block. The table is in the reference
/// dialog's row-major order, so at two columns the rows
/// deal out across the columns one row at a time: even
/// rows down the left column, odd rows down the right,
/// and each visual row pairs a left entry with the right
/// entry native puts next to it. At one column the rows
/// keep table order top to bottom.
fn shortcut_columns(ui: &mut egui::Ui, t: core::theme::Tokens, rows: &[&Shortcut]) {
    let count = shortcut_column_count(ui.available_width());
    ui.columns(count, |cols| {
        for (i, shortcut) in rows.iter().enumerate() {
            shortcut_row(&mut cols[i % count], t, shortcut);
        }
    });
}

/// One dialog row: the action label on the left, its key-cap
/// chips right-aligned.
fn shortcut_row(ui: &mut egui::Ui, t: core::theme::Tokens, shortcut: &Shortcut) {
    // The 12 px right inset keeps the key caps clear of the
    // dialog's scroll bar, which floats over the content's
    // right edge.
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new((ui.available_width() - 12.0).max(0.0), 45.0),
        Sense::hover(),
    );
    // The key caps: one chip per chord part, laid out from
    // the row's right edge backwards so the sequence reads
    // left to right in chord order. Their total width is
    // measured first so the label ellipsizes clear of them
    // instead of painting underneath at narrow widths.
    let parts: Vec<&str> = shortcut.chord.split('+').collect();
    let chips_w: f32 =
        parts.iter().map(|part| 14.0 + part.chars().count() as f32 * 7.0 + 4.0).sum();
    let label = crate::widgets::ellipsize(
        ui,
        &crate::i18n::t(shortcut.label_key),
        FontId::proportional(13.5),
        (rect.width() - chips_w - 8.0).max(0.0),
    );
    ui.painter().text(
        Pos2::new(rect.left(), rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.5),
        rgb(t.text_primary),
    );
    let mut x = rect.right();
    for part in parts.iter().rev() {
        let chip_w = 14.0 + part.chars().count() as f32 * 7.0;
        x -= chip_w;
        let chip = egui::Rect::from_min_size(
            Pos2::new(x, rect.center().y - 11.0),
            Vec2::new(chip_w, 22.0),
        );
        ui.painter().rect(
            chip,
            CornerRadius::same(5),
            rgb(t.bg_panel_alt),
            egui::Stroke::new(1.0, rgb(t.border)),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            chip.center(),
            egui::Align2::CENTER_CENTER,
            *part,
            FontId::proportional(11.0),
            rgb(t.text_secondary),
        );
        x -= 4.0;
    }
}

#[cfg(test)]
mod tests {
    use super::shortcut_column_count;

    #[test]
    fn shortcut_columns_collapse_at_narrow_widths() {
        // The minimum window leaves a body near 232 px:
        // one column, so labels keep room beside their
        // key caps. The reference width keeps two.
        assert_eq!(shortcut_column_count(232.0), 1);
        assert_eq!(shortcut_column_count(559.0), 1);
        assert_eq!(shortcut_column_count(560.0), 2);
        assert_eq!(shortcut_column_count(824.0), 2);
    }
}

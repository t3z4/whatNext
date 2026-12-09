//! The Keyboard shortcuts dialog. Like the reference
//! client, the settings list entry opens the modal dialog
//! directly: two columns of label and key-cap rows over a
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
    /// popup fill) with the title, the scrollable row list (the Calls rows under their own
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
                let width = (screen.width() - 32.0).clamp(0.0, 880.0);
                let height = (screen.height() - 48.0).clamp(0.0, 640.0);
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

/// The narrowest dialog body that still carries two
/// columns: below it a column is too narrow for the
/// longest label beside its key caps (the Indonesian
/// mark-as-unread label and its four caps need about
/// 340 points), so the rows stack in one column in table
/// order instead of painting over each other. The window
/// minimum is 320 points wide, where two columns gave
/// each row about 110 points.
const TWO_COLUMN_MIN_W: f32 = 720.0;

/// How many columns the row block lays out at `width`.
fn shortcut_column_count(width: f32) -> usize {
    if width >= TWO_COLUMN_MIN_W { 2 } else { 1 }
}

/// The dialog's row block. The table is in the reference
/// dialog's row-major order, so at two columns the rows
/// deal out across the columns one row at a time: even
/// rows down the left column, odd rows down the right,
/// and each visual row pairs a left entry with the right
/// entry native puts next to it. One column keeps the
/// table order top to bottom.
fn shortcut_columns(ui: &mut egui::Ui, t: core::theme::Tokens, rows: &[&Shortcut]) {
    let columns = shortcut_column_count(ui.available_width());
    ui.columns(columns, |cols| {
        for (i, shortcut) in rows.iter().enumerate() {
            shortcut_row(&mut cols[i % columns], t, shortcut);
        }
    });
}

/// One key cap's width for `part`, the chip formula the
/// row paints with.
fn chip_width(part: &str) -> f32 {
    14.0 + part.chars().count() as f32 * 7.0
}

/// The full width of a chord's key caps, gaps included.
fn chips_width(chord: &str) -> f32 {
    let parts: Vec<&str> = chord.split('+').collect();
    parts.iter().map(|part| chip_width(part)).sum::<f32>()
        + 4.0 * parts.len().saturating_sub(1) as f32
}

/// Whether a row stacks its key caps under the label: the
/// label and the caps together exceed the row, so side by
/// side the caps would paint over the label's tail.
fn shortcut_row_stacks(row_w: f32, label_w: f32, chord: &str) -> bool {
    label_w + 12.0 + chips_width(chord) > row_w
}

/// One dialog row: the action label on the left, its key-cap
/// chips right-aligned, or under the label when the row is
/// too narrow for both. The row paints its text, so
/// assistive tech gets the same label and chord from the
/// widget info.
fn shortcut_row(ui: &mut egui::Ui, t: core::theme::Tokens, shortcut: &Shortcut) {
    let label = crate::i18n::t(shortcut.label_key);
    let label_w = ui.fonts_mut(|f| {
        f.layout_no_wrap(label.clone(), FontId::proportional(13.5), egui::Color32::WHITE)
            .size()
            .x
    });
    // The 12 px right inset keeps the key caps clear of the
    // dialog's scroll bar, which floats over the content's
    // right edge.
    let row_w = (ui.available_width() - 12.0).max(0.0);
    let stacks = shortcut_row_stacks(row_w, label_w, shortcut.chord);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(row_w, if stacks { 68.0 } else { 45.0 }), Sense::hover());
    let info = format!("{label}, {}", shortcut.chord);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, info.clone()));
    let label_y = if stacks { rect.top() + 14.0 } else { rect.center().y };
    ui.painter().text(
        Pos2::new(rect.left(), label_y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.5),
        rgb(t.text_primary),
    );
    // The key caps: one chip per chord part, laid out from
    // the row's right edge backwards so the sequence reads
    // left to right in chord order.
    let parts: Vec<&str> = shortcut.chord.split('+').collect();
    let chips_y = if stacks { rect.bottom() - 18.0 } else { rect.center().y };
    let mut x = rect.right();
    for part in parts.iter().rev() {
        let chip_w = chip_width(part);
        x -= chip_w;
        let chip = egui::Rect::from_min_size(
            Pos2::new(x, chips_y - 11.0),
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
    use super::{chips_width, shortcut_column_count, shortcut_row_stacks};

    #[test]
    fn narrow_dialog_bodies_stack_in_one_column() {
        // The 320 point window minimum leaves a 232 point
        // dialog body; two columns there gave each row
        // about 110 points, under the longest label alone.
        assert_eq!(shortcut_column_count(232.0), 1);
        assert_eq!(shortcut_column_count(719.0), 1);
        assert_eq!(shortcut_column_count(720.0), 2);
        assert_eq!(shortcut_column_count(824.0), 2);
    }

    #[test]
    fn long_labels_stack_their_key_caps_underneath() {
        // Four caps for the mark-as-unread chord, gaps
        // included, beside a long label in a narrow row.
        assert_eq!(chips_width("Ctrl+Alt+Shift+U"), 42.0 + 35.0 + 42.0 + 21.0 + 12.0);
        assert!(shortcut_row_stacks(220.0, 180.0, "Ctrl+Alt+Shift+U"));
        assert!(!shortcut_row_stacks(404.0, 180.0, "Ctrl+Alt+Shift+U"));
        assert!(!shortcut_row_stacks(220.0, 60.0, "Escape"));
    }
}

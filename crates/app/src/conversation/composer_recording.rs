//! The live recording bar inside the composer pill: pulsing
//! dot, running timer, level waveform, pause and cancel.

use super::composer::fade;
use super::*;

/// The recording timer's label, in the same m:ss shape the
/// voice bubble states its duration in.
fn recording_timer_label(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// The live recording bar: pulsing dot, running timer, level
/// waveform, pause and cancel, in place of the composer input.
pub(super) fn draw_recording_bar(app: &mut App, ui: &mut egui::Ui, t: Tokens, now: f64) {
    // Live state (timer, levels, pulse): wake on cadence while mounted.
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(
        crate::motion::RECORDING_REPAINT_MS,
    ));
    let secs = app.media.recorder.as_ref().map_or(0, |r| r.elapsed_secs());
    let levels = app.media.recorder.as_ref().map_or(Vec::new(), |r| r.levels(24));
    let paused = app.media.recorder.as_ref().is_some_and(|r| r.is_paused());
    let mut cancel = false;
    let mut toggle_pause = false;
    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        // The pulsing red dot, a soft breathing alpha.
        let (dot, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
        // Animations off: the dot rests at full alpha; the
        // running timer still carries the live state.
        // A paused take rests: the dot holds a dim alpha
        // and the timer and waveform freeze with it.
        let pulse = if paused {
            0.35
        } else if crate::motion::enabled(ui.ctx()) {
            0.55 + 0.45 * f32::sin((now * crate::motion::RECORDING_PULSE_RATE) as f32)
        } else {
            1.0
        };
        let red = rgb(t.danger);
        ui.painter().circle_filled(dot.center(), 5.5, fade(red, pulse));
        let label = recording_timer_label(secs);
        ui.label(
            RichText::new(label).font(crate::theme::semibold(12.0)).color(rgb(t.text_primary)),
        );
        // The level waveform grows across whatever width the row
        // still has, leaving room for the pause and cancel
        // controls.
        let wave_w = (ui.available_width() - 80.0).max(40.0);
        let (wave, _) = ui.allocate_exact_size(Vec2::new(wave_w, 22.0), Sense::hover());
        let bars = levels.len().max(1);
        let bw = wave.width() / bars as f32;
        for (i, level) in levels.iter().enumerate() {
            let h = (wave.height() * level.clamp(0.04, 1.0)).max(2.0);
            let x = wave.left() + i as f32 * bw;
            let rect = egui::Rect::from_min_size(
                Pos2::new(x + 0.5, wave.center().y - h / 2.0),
                Vec2::new((bw - 1.5).max(1.0), h),
            );
            // Neutral waveform, like native: the green accent
            // belongs to sent voice notes, not the live bar.
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(crate::theme::RADIUS_HAIRLINE),
                rgb(t.text_secondary),
            );
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // Discard wears the delete glyph, not the generic
            // close glyph: the control throws the recording
            // away, and the X stays with the non-destructive
            // dismissals (the reply and edit bars) whose state
            // survives being closed.
            if crate::widgets::icon_button(
                ui,
                t,
                crate::icons::Icon::Delete,
                30.0,
                &crate::i18n::t("attach.recording_cancel"),
                None,
            )
            .clicked()
            {
                cancel = true;
            }
            // Pause and resume share one control, its glyph
            // and label following the take's state; sending
            // from a paused take stays the send slot's job.
            let (pause_icon, pause_label) = if paused {
                (crate::icons::Icon::Play, crate::i18n::t("voice.resume_recording"))
            } else {
                (crate::icons::Icon::Pause, crate::i18n::t("voice.pause_recording"))
            };
            if crate::widgets::icon_button(ui, t, pause_icon, 30.0, &pause_label, None).clicked() {
                toggle_pause = true;
            }
        });
    });
    if cancel {
        app.cancel_recording();
    } else if toggle_pause {
        app.toggle_recording_pause();
    }
}

#[cfg(test)]
mod tests {
    use super::recording_timer_label;

    #[test]
    fn recording_timer_states_minutes_like_the_bubble() {
        assert_eq!(recording_timer_label(0), "0:00");
        assert_eq!(recording_timer_label(7), "0:07");
        assert_eq!(recording_timer_label(65), "1:05");
        assert_eq!(recording_timer_label(300), "5:00");
    }
}

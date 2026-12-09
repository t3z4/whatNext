//! Calls empty states (split from empty_states.rs).

use super::*;

/// The empty state for a call history with no calls at
/// all: the shared illustration anatomy (the generated
/// call illustration, title, hint), centred in the space
/// the panel hands it. The search and filter no-match
/// case takes the search illustration through `composed`.
pub(crate) fn calls_empty_state(ui: &mut egui::Ui, t: core::theme::Tokens) {
    let height = ui.available_height().max(220.0);
    // Centre the block: illustration, gaps, title, hint.
    let block_h = Pictogram::Call.display_size().y + 76.0;
    ui.add_space(((height - block_h) / 2.0).max(0.0));
    illustrated(
        ui,
        t,
        Pictogram::Call,
        &crate::i18n::t("calls.empty"),
        &crate::i18n::t("calls.empty_hint"),
    );
}

/// The calls search/filter no-match state. In portrait the
/// caller passes the bottom-bar inset and the block rides the
/// same inset scroll area as the Recent rows, so its caption
/// stays reachable above the bar however many favorites sit
/// above it; the wide panel passes `None`.
pub(crate) fn calls_no_match(ui: &mut egui::Ui, t: Tokens, nav_inset: Option<f32>) {
    let draw = |ui: &mut egui::Ui| {
        composed(ui, t, crate::icons::Icon::Search, "calls.no_match", "chats.no_match_caption");
    };
    match nav_inset {
        Some(inset) => {
            crate::widgets::show_scroll_area_at_panel_edge(
                ui,
                "calls_no_match_page",
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .content_margin(egui::Margin { bottom: inset as i8, ..Default::default() }),
                draw,
            );
        }
        None => draw(ui),
    }
}

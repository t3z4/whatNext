use crate::tokens;
use eframe::egui::{self};

/// The media viewer's stage palette and its small stateless
/// helpers: the fixed dark stage colours, the stage icon
/// button, and the transport and facts formatting. Split out
/// of `viewer.rs` so the viewer file stays under the module
/// fence's 1000-line ceiling; nothing here holds state, so
/// the move is behaviour-identical.
///
/// The palette itself lives in `crate::tokens::viewer` and is
/// re-exported here so existing import paths keep working.
pub(crate) use crate::tokens::viewer::{viewer_backdrop, VIEWER_TEXT, VIEWER_TEXT_SECONDARY};

/// One icon button on the viewer's dark stage: a circular
/// hover wash in the stage's own palette (the theme tokens do
/// not apply on the fixed dark stage), the glyph in the stage's
/// text colour, a tooltip, and the pointing hand. `active`
/// paints the glyph filled in the accent, the starred state.
/// Returns true on click.
pub(crate) fn viewer_icon_button(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    icon: crate::icons::Icon,
    tooltip: &str,
    active: bool,
) -> bool {
    let resp = ui
        .interact(rect, egui::Id::unique(("viewer_bar", tooltip.to_owned())), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tooltip);
    if resp.hovered() || active {
        ui.painter().circle_filled(
            rect.center(),
            tokens::viewer::WASH_RADIUS,
            tokens::viewer::WASH,
        );
    }
    let color = if active { tokens::viewer::STAR_GLYPH } else { VIEWER_TEXT };
    if active {
        crate::icons::draw_filled(
            ui.painter(),
            icon,
            rect.center(),
            tokens::viewer::ICON_SIZE,
            color,
            viewer_backdrop(),
        );
    } else {
        crate::icons::draw(
            ui.painter(),
            icon,
            rect.center(),
            tokens::viewer::ICON_SIZE,
            color,
            viewer_backdrop(),
        );
    }
    resp.clicked()
}

/// A playback clock reading: `m:ss` under an hour, `h:mm:ss`
/// above it. Pure formatting for the viewer's transport line.
pub(crate) fn video_clock(secs: f64) -> String {
    let total = secs.max(0.0) as u64;
    if total >= 3600 {
        format!("{}:{:02}:{:02}", total / 3600, (total % 3600) / 60, total % 60)
    } else {
        format!("{}:{:02}", total / 60, total % 60)
    }
}

/// A byte count in the viewer's facts line.
pub(crate) fn video_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{} KB", bytes / 1024)
    } else {
        format!("{bytes} B")
    }
}

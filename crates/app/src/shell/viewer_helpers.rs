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
    // The wash springs in and deepens under a press, like
    // every other control; the starred seat rests at full
    // wash. The focus ring keeps the bar keyboard-readable
    // on the dark stage.
    let hov = crate::anim::hover_factor(ui, ("viewer_bar_wash", tooltip.to_owned()), resp.hovered());
    let press = crate::anim::press_factor(
        ui,
        ("viewer_bar_wash", tooltip.to_owned()),
        resp.is_pointer_button_down_on(),
    );
    let wash_a = if active {
        22
    } else {
        (hov * 22.0 + press * 18.0).min(40.0) as u8
    };
    if wash_a > 0 {
        ui.painter().circle_filled(
            rect.center(),
            tokens::viewer::WASH_RADIUS - press * 1.0,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, wash_a),
        );
    }
    if resp.has_focus() {
        ui.painter().circle_stroke(
            rect.center(),
            tokens::viewer::WASH_RADIUS + 2.0,
            egui::Stroke::new(1.5, VIEWER_TEXT),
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

/// What one click on the video transport asked for. The
/// viewer owns the player and the window, so the bar only
/// reports; it never touches either itself.
pub(crate) enum TransportAction {
    TogglePlay,
    Seek(f64),
    ToggleMute,
    ToggleFullscreen,
}

/// The native video transport: one control bar inside the
/// frame's bottom edge (play/pause, seek, time, mute,
/// fullscreen), not a centre disc with the seek bar and
/// clock stacked under the frame. `muted` is `None` when
/// the video has no playing sound track, and then no mute
/// button is drawn rather than a dead one.
#[allow(clippy::too_many_arguments)]
pub(crate) fn video_transport(
    ui: &mut egui::Ui,
    control: egui::Rect,
    accent: egui::Color32,
    playing: bool,
    position: f64,
    duration: f64,
    muted: Option<bool>,
    fullscreen: bool,
) -> Option<TransportAction> {
    let painter = ui.painter().clone();
    painter.rect_filled(control, egui::CornerRadius::ZERO, tokens::viewer::CONTROL_BAR);
    let mut action = None;
    let play_center = egui::Pos2::new(control.left() + 24.0, control.center().y);
    let play_rect = egui::Rect::from_center_size(play_center, egui::Vec2::splat(36.0));
    if ui.interact(play_rect, egui::Id::unique("video_toggle"), egui::Sense::click()).clicked() {
        action = Some(TransportAction::TogglePlay);
    }
    crate::icons::draw(
        &painter,
        if playing { crate::icons::Icon::Pause } else { crate::icons::Icon::Play },
        play_center,
        crate::icons::SIZE_TAB,
        egui::Color32::WHITE,
        egui::Color32::TRANSPARENT,
    );
    // Right-hand buttons, laid out from the bar's right
    // edge: fullscreen, then mute when there is sound.
    let mut bx = control.right();
    let mut slot = || {
        bx -= 36.0;
        egui::Rect::from_center_size(
            egui::Pos2::new(bx + 18.0, control.center().y),
            egui::Vec2::splat(36.0),
        )
    };
    let fs_rect = slot();
    let fs_label =
        crate::i18n::t(if fullscreen { "viewer.exit_fullscreen" } else { "viewer.fullscreen" });
    if ui
        .interact(fs_rect, egui::Id::unique("video_fullscreen"), egui::Sense::click())
        .on_hover_text(fs_label)
        .clicked()
    {
        action = Some(TransportAction::ToggleFullscreen);
    }
    crate::icons::draw(
        &painter,
        if fullscreen {
            crate::icons::Icon::FullscreenExit
        } else {
            crate::icons::Icon::Fullscreen
        },
        fs_rect.center(),
        crate::icons::SIZE_TAB,
        egui::Color32::WHITE,
        egui::Color32::TRANSPARENT,
    );
    if let Some(muted) = muted {
        let mute_rect = slot();
        let mute_label = crate::i18n::t(if muted { "common.unmute" } else { "common.mute" });
        if ui
            .interact(mute_rect, egui::Id::unique("video_mute"), egui::Sense::click())
            .on_hover_text(mute_label)
            .clicked()
        {
            action = Some(TransportAction::ToggleMute);
        }
        crate::icons::draw(
            &painter,
            if muted { crate::icons::Icon::VolumeOff } else { crate::icons::Icon::VolumeUp },
            mute_rect.center(),
            crate::icons::SIZE_TAB,
            egui::Color32::WHITE,
            egui::Color32::TRANSPARENT,
        );
    }
    // Seek bar between the toggle and the clock: the filled
    // part is the presented position over the real duration;
    // clicking or dragging seeks there.
    let clock = format!("{} / {}", video_clock(position), video_clock(duration));
    let clock_w = 92.0;
    let bar = egui::Rect::from_min_size(
        egui::Pos2::new(control.left() + 48.0, control.center().y - 2.0),
        egui::Vec2::new((bx - control.left() - 48.0 - clock_w).max(40.0), 4.0),
    );
    painter.rect_filled(
        bar,
        egui::CornerRadius::same(tokens::RADIUS_HAIRLINE),
        tokens::viewer::SEEK_TRACK,
    );
    let bar_resp = ui.interact(
        bar.expand2(egui::Vec2::new(0.0, 10.0)),
        egui::Id::unique("video_seek"),
        egui::Sense::click_and_drag(),
    );
    if duration > 0.0 {
        let frac = (position / duration).clamp(0.0, 1.0) as f32;
        let filled = egui::Rect::from_min_size(bar.min, egui::Vec2::new(bar.width() * frac, 4.0));
        painter.rect_filled(filled, egui::CornerRadius::same(tokens::RADIUS_HAIRLINE), accent);
        // The seek knob at the presented position: the
        // transport's one grabbable point, growing a touch
        // on the hover spring while the pointer is on the
        // bar, as the native transport's thumb does.
        let knob_hov = crate::anim::hover_factor(ui, ("video_seek_knob",), bar_resp.hovered());
        painter.circle_filled(
            egui::Pos2::new(bar.left() + bar.width() * frac, bar.center().y),
            6.0 + knob_hov * 2.0,
            accent,
        );
    }
    if bar_resp.clicked() || bar_resp.dragged() {
        if let Some(pos) = bar_resp.interact_pointer_pos() {
            let frac = ((pos.x - bar.left()) / bar.width()).clamp(0.0, 1.0);
            action = Some(TransportAction::Seek(f64::from(frac) * duration));
        }
    }
    painter.text(
        egui::Pos2::new(bx - 10.0, control.center().y),
        egui::Align2::RIGHT_CENTER,
        clock,
        egui::FontId::proportional(tokens::TEXT_LABEL),
        egui::Color32::WHITE,
    );
    action
}

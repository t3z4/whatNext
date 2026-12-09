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
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, tooltip.to_owned())
    });
    // The wash springs in and deepens under a press, like
    // every other control; the starred seat rests at full
    // wash. The focus ring keeps the bar keyboard-readable
    // on the dark stage.
    let hov =
        crate::anim::hover_factor(ui, ("viewer_bar_wash", tooltip.to_owned()), resp.hovered());
    let press = crate::anim::press_factor(
        ui,
        ("viewer_bar_wash", tooltip.to_owned()),
        resp.is_pointer_button_down_on(),
    );
    let wash = tokens::viewer::WASH;
    let wash_a =
        if active { wash.a() } else { (hov * f32::from(wash.a()) + press * 18.0).min(40.0) as u8 };
    if wash_a > 0 {
        ui.painter().circle_filled(
            rect.center(),
            tokens::viewer::WASH_RADIUS - press * 1.0,
            egui::Color32::from_rgba_unmultiplied(wash.r(), wash.g(), wash.b(), wash_a),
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

/// One transport button's pointer answer: the stage wash
/// on hover and press, and the white focus ring the top
/// bar buttons carry, so play, mute and fullscreen read
/// like every other viewer control instead of sitting flat.
fn transport_button_wash(
    ui: &egui::Ui,
    rect: egui::Rect,
    resp: &egui::Response,
    key: &'static str,
) {
    let hov = crate::anim::hover_factor(ui, ("video_transport", key), resp.hovered());
    let press =
        crate::anim::press_factor(ui, ("video_transport", key), resp.is_pointer_button_down_on());
    let alpha = (hov * 28.0 + press * 18.0).min(46.0) as u8;
    if alpha > 0 {
        ui.painter().circle_filled(
            rect.center(),
            17.0 - press * 1.0,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, alpha),
        );
    }
    if resp.has_focus() {
        ui.painter().circle_stroke(
            rect.center(),
            19.0,
            egui::Stroke::new(1.5, egui::Color32::WHITE),
        );
    }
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
    frame_radius: u8,
    accent: egui::Color32,
    playing: bool,
    position: f64,
    duration: f64,
    muted: Option<bool>,
    fullscreen: bool,
) -> Option<TransportAction> {
    let painter = ui.painter().clone();
    // The bar sits inside the frame's bottom edge, so its
    // bottom corners carry the frame radius and its top
    // corners stay square: square bottom corners would poke
    // past the rounded frame over the backdrop.
    painter.rect_filled(
        control,
        egui::CornerRadius { nw: 0, ne: 0, se: frame_radius, sw: frame_radius },
        tokens::viewer::CONTROL_BAR,
    );
    let mut action = None;
    let play_center = egui::Pos2::new(control.left() + 24.0, control.center().y);
    let play_rect = egui::Rect::from_center_size(play_center, egui::Vec2::splat(36.0));
    let play_label = crate::i18n::t(if playing { "viewer.pause" } else { "viewer.play" });
    let play_resp = ui
        .interact(play_rect, egui::Id::unique("video_toggle"), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(&play_label);
    play_resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, play_label.clone())
    });
    transport_button_wash(ui, play_rect, &play_resp, "video_toggle");
    if play_resp.clicked() {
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
    let fs_resp = ui
        .interact(fs_rect, egui::Id::unique("video_fullscreen"), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(&fs_label);
    fs_resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, fs_label.clone())
    });
    transport_button_wash(ui, fs_rect, &fs_resp, "video_fullscreen");
    if fs_resp.clicked() {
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
        let mute_resp = ui
            .interact(mute_rect, egui::Id::unique("video_mute"), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(&mute_label);
        mute_resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, mute_label.clone())
        });
        transport_button_wash(ui, mute_rect, &mute_resp, "video_mute");
        if mute_resp.clicked() {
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
    // Measured, not assumed: an hour-plus clock is wider
    // than the fixed slot the bar used to reserve, and the
    // right-aligned text then painted back over the seek
    // bar. The seek bar gives up exactly the clock's width.
    let clock_w = painter
        .layout_no_wrap(
            clock.clone(),
            egui::FontId::proportional(tokens::TEXT_LABEL),
            egui::Color32::WHITE,
        )
        .size()
        .x
        + 20.0;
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
    bar_resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Slider,
            duration > 0.0,
            crate::i18n::t("viewer.seek"),
        )
    });
    if bar_resp.has_focus() {
        painter.rect_stroke(
            bar.expand2(egui::Vec2::new(2.0, 8.0)),
            egui::CornerRadius::same(tokens::RADIUS_HAIRLINE),
            egui::Stroke::new(1.5, egui::Color32::WHITE),
            egui::StrokeKind::Outside,
        );
        // A focused seek bar owns the arrow keys (the
        // viewer skips its media stepping while it holds
        // focus): five seconds a press, clamped to the
        // real duration.
        if duration > 0.0 {
            if ui.ctx().input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                action = Some(TransportAction::Seek((position - 5.0).clamp(0.0, duration)));
            }
            if ui.ctx().input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                action = Some(TransportAction::Seek((position + 5.0).clamp(0.0, duration)));
            }
        }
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

/// The caption pill: the caption galley in its own
/// translucent stage band, the same band as the top bar,
/// so a caption over the photo's foot stays readable.
pub(crate) fn paint_caption_pill(
    ui: &egui::Ui,
    galley: std::sync::Arc<egui::Galley>,
    center_x: f32,
    cap_y: f32,
    t: core::theme::Tokens,
) {
    let cap_pill = egui::Rect::from_min_size(
        egui::Pos2::new(center_x - galley.size().x / 2.0 - 14.0, cap_y - 7.0),
        galley.size() + egui::Vec2::new(28.0, 14.0),
    );
    ui.painter().rect_filled(
        cap_pill,
        egui::CornerRadius::same(t.radius.panel),
        tokens::viewer::CONTROL_BAR,
    );
    ui.painter().galley(
        egui::Pos2::new(center_x - galley.size().x / 2.0, cap_y),
        galley,
        tokens::viewer::CAPTION_TEXT,
    );
}

/// The viewer's overflow menu sheet under the top bar:
/// message info and delete for me, the remaining real
/// per-message actions. Returns the chosen row (0 info,
/// 1 delete), if any. The sheet floats on the overlay
/// shadow at the panel radius, and its rows wash in on
/// the hover spring inside a small inset.
pub(crate) fn paint_overflow_menu(
    ui: &mut egui::Ui,
    bar: egui::Rect,
    t: core::theme::Tokens,
) -> Option<u8> {
    let menu_w = 208.0;
    let menu_rect = egui::Rect::from_min_size(
        egui::Pos2::new(bar.right() - 12.0 - menu_w, bar.bottom() + 4.0),
        egui::Vec2::new(menu_w, 84.0),
    );
    ui.painter().add(
        crate::theme::overlay_shadow(t)
            .as_shape(menu_rect, egui::CornerRadius::same(t.radius.panel)),
    );
    ui.painter().rect_filled(
        menu_rect,
        egui::CornerRadius::same(t.radius.panel),
        tokens::viewer::OVERFLOW_MENU_FILL,
    );
    let info_label = crate::i18n::t("menu.message_info");
    let delete_label = crate::i18n::t("menu.delete_for_me");
    let rows: [(&str, u8); 2] = [(&info_label, 0), (&delete_label, 1)];
    let mut chosen = None;
    for (label, which) in rows {
        let row = egui::Rect::from_min_size(
            egui::Pos2::new(menu_rect.left(), menu_rect.top() + f32::from(which) * 42.0),
            egui::Vec2::new(menu_w, 42.0),
        );
        let resp = ui
            .interact(
                row,
                egui::Id::unique(("viewer_overflow_row", which)),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::MenuItem, true, label.to_owned())
        });
        if resp.has_focus() {
            ui.painter().rect_stroke(
                row.shrink2(egui::Vec2::new(6.0, 3.0)),
                egui::CornerRadius::same(t.radius.micro),
                egui::Stroke::new(1.5, VIEWER_TEXT),
                egui::StrokeKind::Inside,
            );
        }
        let row_hov = crate::anim::hover_factor(ui, ("viewer_overflow_row", which), resp.hovered());
        if row_hov > 0.001 {
            let wash = tokens::viewer::OVERFLOW_ROW_HOVER;
            ui.painter().rect_filled(
                row.shrink2(egui::Vec2::new(6.0, 3.0)),
                egui::CornerRadius::same(t.radius.micro),
                egui::Color32::from_rgba_unmultiplied(
                    wash.r(),
                    wash.g(),
                    wash.b(),
                    (row_hov * f32::from(wash.a())) as u8,
                ),
            );
        }
        ui.painter().text(
            egui::Pos2::new(row.left() + 14.0, row.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(tokens::viewer::ROW_LABEL_SIZE),
            VIEWER_TEXT,
        );
        if resp.clicked() {
            chosen = Some(which);
        }
    }
    chosen
}

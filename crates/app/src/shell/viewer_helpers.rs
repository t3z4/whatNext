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

/// The stable widget id of one viewer bar button. The key
/// names the seat, never the current label: a toggle whose
/// label flips with its state (star / unstar) keeps the
/// same id across the flip, so keyboard focus stays on it
/// instead of dropping when the label changes.
fn viewer_bar_id(key: &str) -> egui::Id {
    egui::Id::unique(("viewer_bar", key.to_owned()))
}

/// One icon button on the viewer's dark stage: a circular
/// hover wash in the stage's own palette (the theme tokens do
/// not apply on the fixed dark stage), the glyph in the stage's
/// text colour, a tooltip, and the pointing hand. `key` is
/// the seat's stable identity (see `viewer_bar_id`);
/// `active` paints the glyph filled in the accent, the
/// starred state. Returns true on click.
pub(crate) fn viewer_icon_button(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    key: &str,
    icon: crate::icons::Icon,
    tooltip: &str,
    active: bool,
) -> bool {
    let resp = ui
        .interact(rect, viewer_bar_id(key), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tooltip);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tooltip.to_owned()));
    // The wash springs in and deepens under a press, like
    // every other control; the starred seat rests at full
    // wash. The focus ring keeps the bar keyboard-readable
    // on the dark stage.
    let hov = crate::anim::hover_factor(ui, ("viewer_bar_wash", key.to_owned()), resp.hovered());
    let press = crate::anim::press_factor(
        ui,
        ("viewer_bar_wash", key.to_owned()),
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

/// What one frame of the viewer's top bar asked for. The
/// viewer owns the media and the overflow state, so the bar
/// only reports; it never touches either itself.
#[derive(Default)]
pub(crate) struct ViewerTopBarAction {
    pub(crate) close: bool,
    pub(crate) toggle_overflow: bool,
    pub(crate) download: bool,
    pub(crate) forward: bool,
    pub(crate) star: bool,
    pub(crate) info: bool,
    pub(crate) delete: bool,
}

/// The viewer's top bar action set, the native anatomy:
/// laid out from the bar's right edge (close, overflow,
/// download, forward, star), but registered for keyboard
/// focus in visual reading order, left to right (star,
/// forward, download, overflow, close), with the overflow
/// menu's rows after the bar they drop from. View-once
/// media offers none of star / forward / download (it is
/// viewed once, in place, and never kept or relayed; the
/// actions refuse as a backstop too).
pub(crate) fn viewer_top_bar(
    ui: &mut egui::Ui,
    bar: egui::Rect,
    t: core::theme::Tokens,
    view_once: bool,
    starred: bool,
    overflow_open: bool,
) -> ViewerTopBarAction {
    let mut action = ViewerTopBarAction::default();
    // Seats are measured from the right edge first, so the
    // buttons below can be created in reading order without
    // moving a single pixel.
    let mut bx = bar.right() - 12.0;
    let mut slot = || {
        bx -= 40.0;
        egui::Rect::from_min_size(egui::Pos2::new(bx, bar.top() + 12.0), egui::Vec2::splat(40.0))
    };
    let close_rect = slot();
    let overflow_rect = slot();
    let (star_rect, forward_rect, download_rect) = if view_once {
        (None, None, None)
    } else {
        let download = slot();
        let forward = slot();
        let star = slot();
        (Some(star), Some(forward), Some(download))
    };
    if let Some(rect) = star_rect {
        if viewer_icon_button(
            ui,
            rect,
            "star",
            crate::icons::Icon::Star,
            &crate::i18n::t(if starred { "menu.unstar" } else { "menu.star" }),
            starred,
        ) {
            action.star = true;
        }
    }
    if let Some(rect) = forward_rect {
        if viewer_icon_button(
            ui,
            rect,
            "forward",
            crate::icons::Icon::Forward,
            &crate::i18n::t("menu.forward"),
            false,
        ) {
            action.forward = true;
        }
    }
    if let Some(rect) = download_rect {
        if viewer_icon_button(
            ui,
            rect,
            "download",
            crate::icons::Icon::Download,
            &crate::i18n::t("viewer.download"),
            false,
        ) {
            action.download = true;
        }
    }
    if viewer_icon_button(
        ui,
        overflow_rect,
        "overflow",
        crate::icons::Icon::MoreVert,
        &crate::i18n::t("conversation.more_options"),
        overflow_open,
    ) {
        action.toggle_overflow = true;
    }
    if viewer_icon_button(
        ui,
        close_rect,
        "close",
        crate::icons::Icon::Cancel,
        &crate::i18n::t("common.close"),
        false,
    ) {
        action.close = true;
    }
    // The overflow menu: the viewer's remaining real
    // per-message actions (message info and delete for me,
    // both owned by the same menu code as the bubble's
    // context menu). Choosing one closes the viewer onto
    // that surface.
    if overflow_open {
        match paint_overflow_menu(ui, bar, t) {
            Some(0) => action.info = true,
            Some(_) => action.delete = true,
            None => {}
        }
    }
    action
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

/// The seek slider's stable widget id, shared by the
/// transport that registers it and the viewers that must
/// know whether it holds keyboard focus.
fn seek_slider_id() -> egui::Id {
    egui::Id::unique("video_seek")
}

/// Whether the video seek slider holds keyboard focus.
pub(crate) fn seek_slider_focused(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.focused()) == Some(seek_slider_id())
}

/// The media step an arrow key asks for in a viewer, or
/// none while the seek slider holds keyboard focus: then
/// the arrows step the position instead of the media, the
/// slider's own keyboard contract. Shared by the media
/// viewer and the status viewer, whose video stage (and
/// its seek slider) is the same surface. When both arrows
/// land in one frame the right one wins, as before.
pub(crate) fn arrow_step(seek_focused: bool, left: bool, right: bool) -> Option<i32> {
    if seek_focused {
        None
    } else if right {
        Some(1)
    } else if left {
        Some(-1)
    } else {
        None
    }
}

/// One keyboard seek step: a twentieth of the duration, at
/// least a second, so short clips still move visibly.
fn seek_step(duration: f64) -> f64 {
    (duration / 20.0).max(1.0)
}

/// A keyboard seek target held inside the media: stepping
/// past either end lands on the end, never outside it.
fn seek_clamp(target: f64, duration: f64) -> f64 {
    target.clamp(0.0, duration.max(0.0))
}

/// The seek slider's accessibility description: its name
/// and the current position as the numeric value.
fn seek_widget_info(label: String, position: f64, duration: f64) -> egui::WidgetInfo {
    egui::WidgetInfo::slider(duration > 0.0, seek_clamp(position, duration), label)
}

/// The rest of the seek slider's accessibility contract,
/// which `WidgetInfo` has no fields for: the range a
/// screen reader may set (the whole media) and the step
/// its increment and decrement actions move by, the same
/// step the arrow keys use. Declared on the accesskit
/// node the way egui's own slider declares it, with the
/// actions the transport answers below.
fn declare_seek_slider(ui: &egui::Ui, position: f64, duration: f64) {
    if duration <= 0.0 {
        return;
    }
    ui.ctx().accesskit_node_builder(seek_slider_id(), |builder| {
        use egui::accesskit::Action;
        builder.set_min_numeric_value(0.0);
        builder.set_max_numeric_value(duration);
        builder.set_numeric_value_step(seek_step(duration));
        builder.add_action(Action::SetValue);
        if position < duration {
            builder.add_action(Action::Increment);
        }
        if position > 0.0 {
            builder.add_action(Action::Decrement);
        }
    });
}

/// A seek a screen reader asked for through the slider's
/// declared actions: an absolute set, or increment /
/// decrement steps from the presented position.
fn seek_action_request(ui: &egui::Ui, position: f64, duration: f64) -> Option<f64> {
    if duration <= 0.0 {
        return None;
    }
    ui.input(|input| {
        use egui::accesskit::{Action, ActionData};
        let set = input
            .accesskit_action_requests(seek_slider_id(), Action::SetValue)
            .filter_map(|request| match request.data {
                Some(ActionData::NumericValue(value)) => Some(value),
                _ => None,
            })
            .last();
        if let Some(value) = set {
            return Some(seek_clamp(value, duration));
        }
        let steps = input.num_accesskit_action_requests(seek_slider_id(), Action::Increment)
            as f64
            - input.num_accesskit_action_requests(seek_slider_id(), Action::Decrement) as f64;
        (steps != 0.0).then(|| seek_clamp(position + steps * seek_step(duration), duration))
    })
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
/// button is drawn rather than a dead one. The controls
/// register for keyboard focus in visual order (play,
/// seek, mute, fullscreen), however their seats are
/// measured.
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
    // The transport's buttons are the stage's own icon
    // button, not a second hand-rolled dialect: the same
    // hover wash, press step, focus ring, pointing hand and
    // tooltip the viewer's top bar wears. They rested as
    // bare glyphs with no state at all before.
    // Seats first, measured as before (play at the left,
    // fullscreen and mute from the right edge, the seek bar
    // and clock between), so the controls can be created in
    // visual order below without moving a pixel.
    let play_center = egui::Pos2::new(control.left() + 24.0, control.center().y);
    let play_rect = egui::Rect::from_center_size(play_center, egui::Vec2::splat(36.0));
    let mut bx = control.right();
    let mut slot = || {
        bx -= 36.0;
        egui::Rect::from_center_size(
            egui::Pos2::new(bx + 18.0, control.center().y),
            egui::Vec2::splat(36.0),
        )
    };
    let fs_rect = slot();
    let mute_rect = muted.map(|_| slot());
    let clock = format!("{} / {}", video_clock(position), video_clock(duration));
    let clock_w = 92.0;
    let bar = egui::Rect::from_min_size(
        egui::Pos2::new(control.left() + 48.0, control.center().y - 2.0),
        egui::Vec2::new((bx - control.left() - 48.0 - clock_w).max(40.0), 4.0),
    );
    // Play / pause.
    let play_label = crate::i18n::t(if playing { "viewer.pause" } else { "viewer.play" });
    if viewer_icon_button(
        ui,
        play_rect,
        "video_toggle",
        if playing { crate::icons::Icon::Pause } else { crate::icons::Icon::Play },
        &play_label,
        false,
    ) {
        action = Some(TransportAction::TogglePlay);
    }
    // Seek bar between the toggle and the clock: the filled
    // part is the presented position over the real duration;
    // clicking or dragging seeks there.
    painter.rect_filled(
        bar,
        egui::CornerRadius::same(tokens::RADIUS_HAIRLINE),
        tokens::viewer::SEEK_TRACK,
    );
    let bar_resp = ui
        .interact(
            bar.expand2(egui::Vec2::new(0.0, 10.0)),
            seek_slider_id(),
            egui::Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if duration > 0.0 {
        let frac = (position / duration).clamp(0.0, 1.0) as f32;
        let filled = egui::Rect::from_min_size(bar.min, egui::Vec2::new(bar.width() * frac, 4.0));
        painter.rect_filled(filled, egui::CornerRadius::same(tokens::RADIUS_HAIRLINE), accent);
        // The seek knob at the presented position: the
        // transport's one grabbable point, growing a touch
        // on the hover spring while the pointer is on the
        // bar, as the native transport's thumb does.
        // The knob holds its grown size through a scrub:
        // keying it on hover alone shrank it mid-drag the
        // moment the pointer strayed off the bar's strip.
        let knob_hov = crate::anim::hover_factor(
            ui,
            ("video_seek_knob",),
            bar_resp.hovered() || bar_resp.dragged(),
        );
        painter.circle_filled(
            egui::Pos2::new(bar.left() + bar.width() * frac, bar.center().y),
            6.0 + knob_hov * 2.0,
            accent,
        );
    }
    let seek_label = crate::i18n::t("viewer.seek");
    bar_resp.widget_info(|| seek_widget_info(seek_label.clone(), position, duration));
    declare_seek_slider(ui, position, duration);
    if let Some(target) = seek_action_request(ui, position, duration) {
        action = Some(TransportAction::Seek(target));
    }
    if bar_resp.has_focus() {
        // The ring wraps the seek hit area, so the focused
        // slider reads at the size the pointer grabs.
        ui.painter().rect_stroke(
            bar.expand2(egui::Vec2::new(0.0, 10.0)),
            egui::CornerRadius::same(tokens::RADIUS_HAIRLINE),
            egui::Stroke::new(1.5, egui::Color32::WHITE),
            egui::StrokeKind::Inside,
        );
        // Arrow keys step the position while the slider holds
        // focus, Home and End reach the ends: the keyboard
        // counterpart of clicking or dragging the bar.
        if duration > 0.0 {
            let step = seek_step(duration);
            let target = ui.input(|i| {
                if i.key_pressed(egui::Key::ArrowLeft) {
                    Some(position - step)
                } else if i.key_pressed(egui::Key::ArrowRight) {
                    Some(position + step)
                } else if i.key_pressed(egui::Key::Home) {
                    Some(0.0)
                } else if i.key_pressed(egui::Key::End) {
                    Some(duration)
                } else {
                    None
                }
            });
            if let Some(target) = target {
                action = Some(TransportAction::Seek(seek_clamp(target, duration)));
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
    // Mute, when there is sound to mute.
    if let (Some(muted), Some(mute_rect)) = (muted, mute_rect) {
        let mute_label = crate::i18n::t(if muted { "common.unmute" } else { "common.mute" });
        if viewer_icon_button(
            ui,
            mute_rect,
            "video_mute",
            if muted { crate::icons::Icon::VolumeOff } else { crate::icons::Icon::VolumeUp },
            &mute_label,
            false,
        ) {
            action = Some(TransportAction::ToggleMute);
        }
    }
    // Fullscreen, the bar's right edge.
    let fs_label =
        crate::i18n::t(if fullscreen { "viewer.exit_fullscreen" } else { "viewer.fullscreen" });
    if viewer_icon_button(
        ui,
        fs_rect,
        "video_fullscreen",
        if fullscreen {
            crate::icons::Icon::FullscreenExit
        } else {
            crate::icons::Icon::Fullscreen
        },
        &fs_label,
        false,
    ) {
        action = Some(TransportAction::ToggleFullscreen);
    }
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
        let resp = ui.interact(
            row,
            egui::Id::unique(("viewer_overflow_row", which)),
            egui::Sense::click(),
        );
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::MenuItem, true, label.to_owned())
        });
        let row_hov = crate::anim::hover_factor(
            ui,
            ("viewer_overflow_row", which),
            resp.hovered() || resp.has_focus(),
        );
        if resp.has_focus() {
            ui.painter().rect_stroke(
                row.shrink2(egui::Vec2::new(6.0, 3.0)),
                egui::CornerRadius::same(t.radius.micro),
                egui::Stroke::new(1.5, VIEWER_TEXT),
                egui::StrokeKind::Inside,
            );
        }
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

/// Photo zoom in the media viewer, the native gestures: the
/// wheel (or pinch) zooms toward the pointer, a double
/// click toggles between fit and twice fit, dragging pans
/// while zoomed, and plus, minus and zero step or reset
/// from the keyboard. The state rides the frame temp data
/// keyed by the viewed item, so stepping to another photo
/// or reopening the viewer starts at fit again.
#[derive(Clone, Copy)]
pub(crate) struct ViewerZoom {
    scale: f32,
    pan: egui::Vec2,
}

impl Default for ViewerZoom {
    fn default() -> Self {
        Self { scale: 1.0, pan: egui::Vec2::ZERO }
    }
}

const VIEWER_ZOOM_MAX: f32 = 4.0;

impl ViewerZoom {
    fn rect(self, fit: egui::Rect) -> egui::Rect {
        egui::Rect::from_center_size(fit.center() + self.pan, fit.size() * self.scale)
    }

    /// Keeps the zoomed photo covering the stage on any
    /// axis where it is larger than the stage, and centred
    /// on the fit rect where it is not, so panning never
    /// strands the photo off stage with blank beside it.
    fn clamp_pan(&mut self, fit: egui::Rect, stage: egui::Rect) {
        if self.scale <= 1.0 {
            self.pan = egui::Vec2::ZERO;
            return;
        }
        let size = fit.size() * self.scale;
        let clamp_axis =
            |center: f32, fit_center: f32, len: f32, stage_min: f32, stage_max: f32| {
                if len <= stage_max - stage_min {
                    fit_center
                } else {
                    center.clamp(stage_max - len / 2.0, stage_min + len / 2.0)
                }
            };
        let center = fit.center() + self.pan;
        let clamped = egui::Pos2::new(
            clamp_axis(center.x, fit.center().x, size.x, stage.left(), stage.right()),
            clamp_axis(center.y, fit.center().y, size.y, stage.top(), stage.bottom()),
        );
        self.pan = clamped - fit.center();
    }

    fn zoom_at(&mut self, factor: f32, pointer: egui::Pos2, fit: egui::Rect, stage: egui::Rect) {
        let next = (self.scale * factor).clamp(1.0, VIEWER_ZOOM_MAX);
        if (next - self.scale).abs() < f32::EPSILON {
            return;
        }
        // The photo point under the pointer stays under it.
        let center = fit.center() + self.pan;
        let anchored = pointer - (pointer - center) * (next / self.scale);
        self.scale = next;
        self.pan = anchored - fit.center();
        self.clamp_pan(fit, stage);
    }

    fn toggle(&mut self, pointer: egui::Pos2, fit: egui::Rect, stage: egui::Rect) {
        if self.scale > 1.01 {
            *self = Self::default();
        } else {
            self.zoom_at(2.0, pointer, fit, stage);
        }
    }

    fn pan_by(&mut self, delta: egui::Vec2, fit: egui::Rect, stage: egui::Rect) {
        if self.scale <= 1.0 {
            return;
        }
        self.pan += delta;
        self.clamp_pan(fit, stage);
    }
}

/// Paints the viewer's photo fitted into the stage, with
/// the zoom gestures above. Returns the fit rect's bottom
/// edge, where the caption sits regardless of zoom.
pub(crate) fn paint_zoomable_photo(
    ui: &mut egui::Ui,
    stage: egui::Rect,
    item_id: u64,
    tex: &egui::TextureHandle,
    radius: u8,
    exiting: bool,
    fresh_open: bool,
) -> f32 {
    let max_w = (stage.width() - 48.0).max(80.0);
    // Fit the texture's real aspect inside the stage,
    // letterboxed: a portrait or square photo must never
    // be stretched into a fixed landscape frame.
    let tex_size = tex.size_vec2();
    let aspect = if tex_size.y > 0.0 { (tex_size.x / tex_size.y).clamp(0.05, 20.0) } else { 1.0 };
    let max_h = (stage.height() - 150.0).max(80.0);
    let mut size = egui::Vec2::new(max_w, max_w / aspect);
    if size.y > max_h {
        size = egui::Vec2::new(max_h * aspect, max_h);
    }
    let fit = egui::Rect::from_center_size(
        egui::Pos2::new(stage.center().x, stage.center().y + 16.0),
        size,
    );
    let zoom_id = egui::Id::unique("viewer_photo_zoom");
    let mut zoom: ViewerZoom = ui
        .ctx()
        .data(|d| d.get_temp::<(u64, ViewerZoom)>(zoom_id))
        .filter(|(id, _)| *id == item_id && !fresh_open)
        .map(|(_, zoom)| zoom)
        .unwrap_or_default();
    if !exiting {
        // The stage below the top bar takes the gestures;
        // the bar and the side arrows interact after this
        // and stay on top of it.
        let gesture_rect =
            egui::Rect::from_min_max(egui::Pos2::new(stage.left(), stage.top() + 64.0), stage.max);
        let resp =
            ui.interact(gesture_rect, zoom_id.with("gesture"), egui::Sense::click_and_drag());
        let pointer = resp.interact_pointer_pos().unwrap_or_else(|| fit.center());
        if resp.double_clicked() {
            zoom.toggle(pointer, fit, stage);
        } else if resp.dragged() {
            zoom.pan_by(resp.drag_delta(), fit, stage);
        }
        if resp.hovered() {
            let (scroll, pinch) = ui.ctx().input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            if pinch != 1.0 {
                zoom.zoom_at(pinch, pointer, fit, stage);
            } else if scroll != 0.0 {
                zoom.zoom_at((scroll * 0.0015).exp(), pointer, fit, stage);
            }
        }
        let (zoom_in, zoom_out, reset) = ui.ctx().input(|i| {
            (
                i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals),
                i.key_pressed(egui::Key::Minus),
                i.key_pressed(egui::Key::Num0),
            )
        });
        if zoom_in {
            zoom.zoom_at(1.25, fit.center(), fit, stage);
        } else if zoom_out {
            zoom.zoom_at(0.8, fit.center(), fit, stage);
        } else if reset {
            zoom = ViewerZoom::default();
        }
        if zoom.scale > 1.0 {
            ui.ctx().set_cursor_icon(if resp.dragged() {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::Grab
            });
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(zoom_id, (item_id, zoom)));
    let painter = ui.painter().with_clip_rect(stage);
    crate::widgets::paint_rounded_image(
        &painter,
        tex.id(),
        zoom.rect(fit),
        egui::Rect::from_min_max(egui::Pos2::new(0.0, 0.0), egui::Pos2::new(1.0, 1.0)),
        egui::CornerRadius::same(radius),
        egui::Color32::WHITE,
    );
    fit.bottom()
}

#[cfg(test)]
mod viewer_zoom_tests {
    use super::ViewerZoom;
    use eframe::egui::{pos2, vec2, Rect};

    fn stage() -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0))
    }

    fn fit() -> Rect {
        Rect::from_center_size(pos2(500.0, 416.0), vec2(800.0, 600.0))
    }

    #[test]
    fn zoom_anchors_on_the_pointer_and_caps() {
        let mut zoom = ViewerZoom::default();
        zoom.zoom_at(2.0, pos2(700.0, 416.0), fit(), stage());
        // The point 200 right of centre stays under the
        // pointer: the centre moves 200 left of it.
        let rect = zoom.rect(fit());
        assert!((rect.center().x - 300.0).abs() < 0.01, "{rect:?}");
        assert_eq!(rect.size(), vec2(1600.0, 1200.0));
        zoom.zoom_at(10.0, pos2(500.0, 400.0), fit(), stage());
        assert_eq!(zoom.scale, 4.0, "zoom caps at four times fit");
        zoom.zoom_at(0.01, pos2(500.0, 400.0), fit(), stage());
        assert_eq!(zoom.scale, 1.0);
        assert_eq!(zoom.pan, vec2(0.0, 0.0), "back at fit the pan resets");
    }

    #[test]
    fn pan_never_strands_the_photo_off_stage() {
        let mut zoom = ViewerZoom::default();
        zoom.toggle(pos2(500.0, 416.0), fit(), stage());
        assert_eq!(zoom.scale, 2.0);
        zoom.pan_by(vec2(5000.0, 5000.0), fit(), stage());
        let rect = zoom.rect(fit());
        assert!(rect.left() <= 0.01, "still covers the left edge: {rect:?}");
        assert!(rect.top() <= 0.01, "still covers the top edge: {rect:?}");
        zoom.pan_by(vec2(-10000.0, -10000.0), fit(), stage());
        let rect = zoom.rect(fit());
        assert!(rect.right() >= 999.99, "still covers the right edge: {rect:?}");
        assert!(rect.bottom() >= 799.99, "still covers the bottom edge: {rect:?}");
        zoom.toggle(pos2(500.0, 416.0), fit(), stage());
        assert_eq!(zoom.scale, 1.0, "double click again returns to fit");
        assert_eq!(zoom.pan, vec2(0.0, 0.0));
    }
}

#[cfg(test)]
mod tests {
    use super::{
        arrow_step, seek_clamp, seek_slider_id, seek_widget_info, video_clock, video_transport,
        viewer_bar_id, viewer_top_bar,
    };
    use eframe::egui;

    #[test]
    fn keyboard_seek_stays_inside_the_media() {
        assert_eq!(seek_clamp(-5.0, 60.0), 0.0);
        assert_eq!(seek_clamp(30.0, 60.0), 30.0);
        assert_eq!(seek_clamp(90.0, 60.0), 60.0);
        assert_eq!(seek_clamp(10.0, 0.0), 0.0);
    }

    #[test]
    fn transport_clock_reads_minutes_then_hours() {
        assert_eq!(video_clock(0.0), "0:00");
        assert_eq!(video_clock(65.0), "1:05");
        assert_eq!(video_clock(3661.0), "1:01:01");
    }

    #[test]
    fn arrows_seek_while_the_slider_is_focused_and_navigate_otherwise() {
        // Seek focused: neither arrow steps the media, in
        // either viewer that shares this guard.
        assert_eq!(arrow_step(true, true, false), None);
        assert_eq!(arrow_step(true, false, true), None);
        assert_eq!(arrow_step(true, true, true), None);
        // Otherwise the arrows navigate, right winning a tie.
        assert_eq!(arrow_step(false, true, false), Some(-1));
        assert_eq!(arrow_step(false, false, true), Some(1));
        assert_eq!(arrow_step(false, true, true), Some(1));
        assert_eq!(arrow_step(false, false, false), None);
    }

    #[test]
    fn seek_slider_reports_its_value() {
        let info = seek_widget_info("Seek".to_owned(), 30.0, 60.0);
        assert_eq!(info.role, egui::Role::Slider);
        assert!(info.enabled);
        assert_eq!(info.label.as_deref(), Some("Seek"));
        assert_eq!(info.value, Some(30.0));
        // A position past the end reports the end, and a
        // duration-less slider reports disabled at zero.
        assert_eq!(seek_widget_info("Seek".to_owned(), 90.0, 60.0).value, Some(60.0));
        let empty = seek_widget_info("Seek".to_owned(), 10.0, 0.0);
        assert!(!empty.enabled);
        assert_eq!(empty.value, Some(0.0));
    }

    /// The focused widget after each of `tabs` Tab presses,
    /// drawing the same surface every frame.
    fn tab_sequence(mut draw: impl FnMut(&mut egui::Ui), tabs: usize) -> Vec<Option<egui::Id>> {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(800.0, 600.0));
        let mut out = ctx.run_ui(
            egui::RawInput { screen_rect: Some(screen), ..Default::default() },
            &mut draw,
        );
        out.textures_delta.clear();
        let mut focused = Vec::new();
        for _ in 0..tabs {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events: vec![egui::Event::Key {
                    key: egui::Key::Tab,
                    physical_key: Some(egui::Key::Tab),
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, &mut draw);
            out.textures_delta.clear();
            focused.push(ctx.memory(|m| m.focused()));
        }
        focused
    }

    #[test]
    fn transport_tabs_in_visual_order() {
        let focused = tab_sequence(
            |ui| {
                let control = egui::Rect::from_min_size(
                    egui::Pos2::new(100.0, 500.0),
                    egui::Vec2::new(600.0, 40.0),
                );
                let _ = video_transport(
                    ui,
                    control,
                    egui::Color32::WHITE,
                    false,
                    30.0,
                    60.0,
                    Some(false),
                    false,
                );
            },
            4,
        );
        assert_eq!(
            focused,
            vec![
                Some(viewer_bar_id("video_toggle")),
                Some(seek_slider_id()),
                Some(viewer_bar_id("video_mute")),
                Some(viewer_bar_id("video_fullscreen")),
            ]
        );
    }

    #[test]
    fn top_bar_tabs_in_reading_order_with_the_overflow_rows_after_it() {
        let focused = tab_sequence(
            |ui| {
                let bar =
                    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(800.0, 64.0));
                let _ = viewer_top_bar(ui, bar, core::theme::Tokens::dark(), false, false, true);
            },
            7,
        );
        assert_eq!(
            focused,
            vec![
                Some(viewer_bar_id("star")),
                Some(viewer_bar_id("forward")),
                Some(viewer_bar_id("download")),
                Some(viewer_bar_id("overflow")),
                Some(viewer_bar_id("close")),
                Some(egui::Id::unique(("viewer_overflow_row", 0_u8))),
                Some(egui::Id::unique(("viewer_overflow_row", 1_u8))),
            ]
        );
    }

    #[test]
    fn star_toggle_keeps_its_focus_across_the_label_flip() {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(800.0, 600.0));
        let bar = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(800.0, 64.0));
        let mut draw = |ui: &mut egui::Ui, starred: bool| {
            let _ = viewer_top_bar(ui, bar, core::theme::Tokens::dark(), false, starred, false);
        };
        let mut out = ctx.run_ui(
            egui::RawInput { screen_rect: Some(screen), ..Default::default() },
            |ui| draw(ui, false),
        );
        out.textures_delta.clear();
        ctx.memory_mut(|m| m.request_focus(viewer_bar_id("star")));
        // The toggle flips the label to unstar; the seat's id
        // does not move, so the focus survives the frame.
        let mut out = ctx.run_ui(
            egui::RawInput { screen_rect: Some(screen), ..Default::default() },
            |ui| draw(ui, true),
        );
        out.textures_delta.clear();
        assert_eq!(ctx.memory(|m| m.focused()), Some(viewer_bar_id("star")));
    }
}

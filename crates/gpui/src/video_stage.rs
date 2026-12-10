//! The GPUI video stage: one shared-crate player presented
//! on a viewer surface, with the transport bar the settled
//! egui viewer paints (`paint_video_stage` plus
//! `video_transport` in the app crate).
//!
//! [`VideoStage`] owns the [`video::VideoPlayer`] for the
//! item on screen. The shell starts it when the shown
//! item's fetched source lands, pumps it on the frame
//! cadence, and drops it when the viewer steps away or
//! closes, which stops the decode worker. The player
//! starts paused on its first frame, the egui rule: the
//! poster paints until that frame presents, then the
//! frame replaces it and the transport offers play.
//! The same stage loops a GIF in its conversation tile:
//! the shell starts it on the first visible GIF, pumps
//! it with [`VideoStage::pump_loop`], and drops it when
//! the tile leaves the viewport or the viewer opens,
//! the egui stream's one-player rule.
//!
//! Frames cross into GPUI as decoded pixels: the decoder
//! hands RGBA, GPUI's [`RenderImage`] carries BGRA, so
//! the red and blue channels swap once per presented
//! frame and the result rides an
//! [`ImageSource::Render`]. A fresh `RenderImage` is
//! built only when the presented frame's timestamp
//! changes, never per repaint. That source bypasses
//! GPUI's asset and image caches, and every
//! `RenderImage` mints a new image id, so a painted
//! frame's atlas tile stays until it is evicted by
//! hand: presenting a frame evicts the one it replaces
//! through `App::drop_image`, and closing the stage
//! evicts the last one, so a long video holds one
//! frame tile, never one per presented frame.
//!
//! The transport is the egui bar rule for rule: a 40pt
//! black-alpha bar inside the stage's bottom edge, the
//! play or pause toggle in its 36pt slot, the 4pt seek
//! track filled in the accent with its 12pt knob, the
//! `position / duration` clock, the mute toggle only
//! while a sound track is actually playing, and the
//! fullscreen toggle at the bar's right edge. A press or
//! drag on the track seeks to the pointer's fraction.
//! Fullscreen reports through [`TransportAction`] like
//! every other gesture: the shell owns the window and
//! calls gpui-ce's `Window::toggle_fullscreen`, and the
//! caller feeds the window's real state back in
//! [`TransportState::fullscreen`] so the glyph and label
//! never claim a mode the window is not in. Failure and
//! sound-track notes are the typed
//! [`video::VideoError`] values in the viewer's words,
//! copied from the egui locale catalogs.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    canvas, div, prelude::*, px, AnyElement, App, Bounds, Context, Div, ImageSource, MouseButton,
    Pixels, RenderImage, Stateful,
};

use crate::a11y;
use crate::i18n::Locale;
use crate::icons::{self, Icon};
use crate::status;
use crate::theme::{Color, Theme};

/// Transport bar height, the egui bar's measure.
pub const TRANSPORT_H: f32 = 40.0;
/// One transport button slot, the egui measure.
const SLOT: f32 = 36.0;
/// Seek track height.
const TRACK_H: f32 = 4.0;
/// Seek knob diameter at rest.
const KNOB: f32 = 12.0;
/// The bar's fill: black at the egui control-bar alpha.
const BAR_FILL: Color = Color::with_alpha(0x00_0000, 140);
/// The seek track's unfilled part: white at the egui
/// seek-track alpha.
const TRACK_FILL: Color = Color::with_alpha(0xFF_FFFF, 60);
/// Transport ink on the dark bar.
const INK: Color = Color::opaque(0xFF_FFFF);
/// The note line's ink under the transport.
const INK_SECONDARY: Color = Color::with_alpha(0xFF_FFFF, 180);

/// What one transport gesture asked for. The caller owns
/// the stage, so the bar only reports.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TransportAction {
    /// Play or pause toggle.
    TogglePlay,
    /// Seek to this position in seconds.
    Seek(f64),
    /// Mute or unmute toggle.
    ToggleMute,
    /// Fullscreen toggle; the caller owns the window.
    ToggleFullscreen,
}

/// One frame of transport facts, snapshot for painting:
/// the caller reads them off the stage each render.
#[derive(Debug, Clone, PartialEq)]
pub struct TransportState {
    /// The player is running.
    pub playing: bool,
    /// Presented position in seconds.
    pub position_secs: f64,
    /// The stream's duration in seconds.
    pub duration_secs: f64,
    /// Mute state, `None` with no sound track playing.
    pub muted: Option<bool>,
    /// The window is fullscreen, as the shell reads it
    /// from the platform; the stage itself never knows.
    pub fullscreen: bool,
}

/// The one presented frame and its timestamp. A frame
/// the slot stops holding is handed to the caller's
/// eviction, never just dropped: dropping the `Arc`
/// frees the pixels but leaves the painted atlas tile
/// behind, which is the growth a long video must not
/// accumulate. The eviction is a callback so the
/// bounding is measurable without a window; the stage
/// binds it to `App::drop_image`.
#[derive(Default)]
struct FrameSlot {
    frame: Option<Arc<RenderImage>>,
    pts_bits: Option<u64>,
}

impl FrameSlot {
    /// Presents `next` for `pts_bits`, evicting the
    /// frame it replaces. The same timestamp presents
    /// nothing and evicts nothing, so a paused stage
    /// repaints its one tile. Returns whether what
    /// paints changed.
    fn present(
        &mut self,
        pts_bits: u64,
        next: Option<Arc<RenderImage>>,
        evict: impl FnOnce(Arc<RenderImage>),
    ) -> bool {
        if self.pts_bits == Some(pts_bits) {
            return false;
        }
        self.pts_bits = Some(pts_bits);
        if let Some(old) = std::mem::replace(&mut self.frame, next) {
            evict(old);
        }
        true
    }

    /// Evicts the held frame, if any: the stage is
    /// closing or stepping away.
    fn retire(&mut self, evict: impl FnOnce(Arc<RenderImage>)) {
        self.pts_bits = None;
        if let Some(old) = self.frame.take() {
            evict(old);
        }
    }
}

/// A playing (or paused) video on one viewer surface.
pub struct VideoStage {
    /// The item this stage shows, so the shell can tell
    /// its stage apart from a stale one.
    key: String,
    player: video::VideoPlayer,
    /// The presented frame as GPUI pixels, rebuilt only
    /// when the frame's timestamp changes.
    slot: FrameSlot,
    /// The viewer froze playback (hold, menu, viewers
    /// sheet, reply focus): resume on release only when
    /// the freeze, not the user, paused it.
    viewer_paused: bool,
}

impl VideoStage {
    /// Starts a stage for `key` from its fetched source,
    /// paused on the first frame. `seconds` is the item's
    /// stated duration; the player corrects it from the
    /// stream itself once demuxed.
    #[must_use]
    pub fn start(key: String, source: video::VideoSource, seconds: u32) -> Self {
        let info = video::VideoInfo { width: 0, height: 0, duration_secs: f64::from(seconds) };
        // The shared player keys on a numeric id; the
        // stage's own key is the caller's item id, so the
        // numeric slot rests unused here.
        let player = video::VideoPlayer::start(0, source, info);
        Self { key, player, slot: FrameSlot::default(), viewer_paused: false }
    }

    /// The item this stage shows.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Advances the player and presents the frame whose
    /// time has come, evicting the replaced frame's
    /// atlas tile. Returns true when what paints
    /// changed and the caller should repaint. The
    /// eviction runs outside any window update, so no
    /// current window is passed: every window's atlas
    /// drops the tile, and the repaint this returns
    /// true for paints the new frame before anything
    /// presents again.
    pub fn pump(&mut self, cx: &mut App) -> bool {
        let changed = self.player.pump();
        let Some(frame) = &self.player.current else {
            return changed;
        };
        let pts_bits = frame.pts.to_bits();
        if self.slot.pts_bits == Some(pts_bits) {
            return changed;
        }
        let next = frame_source(frame.width, frame.height, &frame.rgba);
        self.slot.present(pts_bits, next, |old| cx.drop_image(old, None));
        true
    }

    /// Closes the stage: the player drops, which stops
    /// the decode worker, and the held frame comes
    /// back for the caller to evict from the atlas.
    /// The frame returns instead of evicting here
    /// because closing often runs inside a window
    /// update (a viewer tap), where `App::drop_image`
    /// without the current window would miss that
    /// window's atlas; the caller drains retired
    /// frames on its next render, window in hand.
    #[must_use]
    pub fn into_retired_frame(mut self) -> Option<Arc<RenderImage>> {
        let mut retired = None;
        self.slot.retire(|old| retired = Some(old));
        retired
    }

    /// Advances the player as a looping GIF tile: the
    /// egui stream pump, where an ended GIF starts over
    /// at once while animated autoplay stands, and
    /// stays on its last frame with autoplay off. The
    /// restart seeks to zero, so the next tick presents
    /// the first frame again; the last frame paints
    /// until it lands, never a poster flash.
    pub fn pump_loop(&mut self, autoplay: bool, cx: &mut App) -> bool {
        let changed = self.pump(cx);
        if gif_loop_restart(self.player.ended, autoplay) {
            self.player.play();
            return true;
        }
        changed
    }

    /// Starts playback from the presented frame, the
    /// GIF tile's autoplay on sight.
    pub fn play(&mut self) {
        self.player.play();
    }

    /// Pauses on the presented frame: animated
    /// autoplay switched off under a looping tile.
    pub fn pause(&mut self) {
        self.player.pause();
    }

    /// The player is running.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.player.is_playing()
    }

    /// The stream presented its last frame.
    #[must_use]
    pub fn ended(&self) -> bool {
        self.player.ended
    }

    /// The presented frame's pixels, once one presents.
    /// `None` while the poster still covers the stage.
    #[must_use]
    pub fn frame(&self) -> Option<ImageSource> {
        self.slot.frame.clone().map(ImageSource::Render)
    }

    /// Whether a frame has presented yet.
    #[must_use]
    pub fn has_frame(&self) -> bool {
        self.slot.frame.is_some()
    }

    /// The transport facts for this frame's paint.
    #[must_use]
    pub fn transport(&self) -> TransportState {
        TransportState {
            playing: self.player.is_playing(),
            position_secs: self.player.position(),
            duration_secs: self.player.info.duration_secs,
            muted: self.player.has_audio().then(|| self.player.is_muted()),
            // The shell overwrites this with the window's
            // real state; a stage alone cannot know it.
            fullscreen: false,
        }
    }

    /// A typed playback failure, when the stream cannot
    /// proceed.
    #[must_use]
    pub fn failed(&self) -> Option<&video::VideoError> {
        self.player.failed.as_ref()
    }

    /// A typed note about a sound track that exists but
    /// is not playing.
    #[must_use]
    pub fn audio_note(&self) -> Option<&video::VideoError> {
        self.player.audio_note.as_ref()
    }

    /// Applies one transport gesture.
    pub fn apply(&mut self, action: TransportAction) {
        // Fullscreen is the window's, not the player's:
        // the caller intercepts it, and it must not take
        // playback back from the viewer's freeze either.
        if matches!(action, TransportAction::ToggleFullscreen) {
            return;
        }
        // A hand on the transport takes playback back from
        // the viewer's freeze bookkeeping.
        self.viewer_paused = false;
        match action {
            TransportAction::TogglePlay => self.player.toggle(),
            TransportAction::Seek(target) => self.player.seek(target),
            TransportAction::ToggleMute => self.player.toggle_mute(),
            TransportAction::ToggleFullscreen => {}
        }
    }

    /// Freezes or releases playback with the viewer's
    /// pause reasons. A freeze pauses a running player
    /// and remembers it did; the release resumes only
    /// that player, never one the user paused by hand.
    pub fn sync_viewer_paused(&mut self, paused: bool) {
        if paused {
            if self.player.is_playing() {
                self.player.pause();
                self.viewer_paused = true;
            }
        } else if self.viewer_paused {
            self.viewer_paused = false;
            self.player.play();
        }
    }
}

/// Whether an ended GIF starts over: only under
/// animated autoplay, the egui stream and viewer rule.
/// With autoplay off the tile holds its last frame and
/// the viewer offers the transport instead.
#[must_use]
pub fn gif_loop_restart(ended: bool, autoplay: bool) -> bool {
    ended && autoplay
}

/// One decoded RGBA frame as GPUI pixels: channels swap
/// to the BGRA order [`RenderImage`] carries. A frame
/// whose byte count does not match its measure presents
/// nothing rather than a torn picture. The call stage
/// presents its decoded remote frames through the same
/// conversion, so both stages mint and retire atlas
/// tiles the same way.
pub fn frame_source(width: u32, height: u32, rgba: &[u8]) -> Option<Arc<RenderImage>> {
    let mut bgra = rgba.to_vec();
    if bgra.len() != width as usize * height as usize * 4 {
        return None;
    }
    swap_red_blue(&mut bgra);
    let buffer = image::RgbaImage::from_raw(width, height, bgra)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

/// Swaps the red and blue channel of every pixel in
/// place: RGBA becomes BGRA, alpha untouched.
fn swap_red_blue(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
}

/// A playback clock reading: `m:ss` under an hour,
/// `h:mm:ss` above it, the egui transport's format.
#[must_use]
pub fn video_clock(secs: f64) -> String {
    let total = if secs.is_finite() { secs.max(0.0) as u64 } else { 0 };
    if total >= 3600 {
        format!("{}:{:02}:{:02}", total / 3600, (total % 3600) / 60, total % 60)
    } else {
        format!("{}:{:02}", total / 60, total % 60)
    }
}

/// The seek fraction a pointer at `pointer_x` asks for
/// on a track starting at `track_left` spanning
/// `track_width`, clamped to the track.
#[must_use]
pub fn seek_fraction(pointer_x: f32, track_left: f32, track_width: f32) -> f64 {
    if track_width <= 0.0 || !pointer_x.is_finite() {
        return 0.0;
    }
    f64::from(((pointer_x - track_left) / track_width).clamp(0.0, 1.0))
}

/// The localized sentence for one typed video failure,
/// key for key the egui viewer's lines.
#[must_use]
pub fn video_error_text(error: &video::VideoError, locale: Locale) -> String {
    use video::{AudioCodecName, VideoError};
    match error {
        VideoError::NotPlayable => status::s("video.not_playable", locale).to_owned(),
        VideoError::NoTrack => status::s("video.no_track", locale).to_owned(),
        VideoError::CodecUnsupported { name } => {
            status::sf("video.codec_unsupported", locale, "name", name)
        }
        VideoError::DecoderStartFailed => {
            status::s("video.decoder_start_failed", locale).to_owned()
        }
        VideoError::DecodeFailed => status::s("video.decode_failed", locale).to_owned(),
        VideoError::AudioDecodeFailed => status::s("video.audio_decode_failed", locale).to_owned(),
        VideoError::AudioTooLong => status::s("video.audio_too_long", locale).to_owned(),
        VideoError::AudioReadFailed => status::s("video.audio_read_failed", locale).to_owned(),
        VideoError::FileReadFailed => status::s("video.file_read_failed", locale).to_owned(),
        VideoError::AudioCodecUnsupported { codec } => {
            let codec = match codec {
                AudioCodecName::Named(name) => name.clone(),
                AudioCodecName::Mpeg4AudioType(kind) => {
                    status::sf("video.audio_codec_type", locale, "type", &format!("0x{kind:02X}"))
                }
            };
            status::sf("video.audio_codec_unsupported", locale, "codec", &codec)
        }
        VideoError::PlaybackStartFailed { error } => {
            status::sf("viewer.playback_start_failed", locale, "error", error)
        }
        VideoError::PlaybackStopped => status::s("viewer.playback_stopped", locale).to_owned(),
        VideoError::NoAudioOutput => status::s("viewer.no_audio_output", locale).to_owned(),
        VideoError::AudioOutputUnavailable { error } => {
            status::sf("viewer.audio_output_unavailable", locale, "error", error)
        }
        VideoError::AudioFormatUnsupported { format } => {
            status::sf("viewer.audio_format_unsupported", locale, "format", format)
        }
        VideoError::AudioOutputStartFailed { error } => {
            status::sf("viewer.audio_output_start_failed", locale, "error", error)
        }
        VideoError::AudioOutputOpenFailed { error } => {
            status::sf("viewer.audio_output_open_failed", locale, "error", error)
        }
    }
}

/// The transport bar inside the stage's bottom edge:
/// play or pause, the seek track with its knob, the
/// clock, mute while sound plays, and fullscreen at the
/// right edge, the egui bar's order. Gestures report
/// through `on_action`; the bar owns no player.
pub fn render_transport<T: 'static, F>(
    theme: Theme,
    locale: Locale,
    state: &TransportState,
    width: f32,
    cx: &mut Context<T>,
    on_action: F,
) -> Div
where
    F: Fn(&mut T, TransportAction, &mut Context<T>) + Clone + 'static,
{
    let duration = state.duration_secs.max(0.0);
    let position = state.position_secs.clamp(0.0, duration.max(0.0));
    let fraction = if duration > 0.0 { (position / duration).clamp(0.0, 1.0) } else { 0.0 };
    let clock = format!("{} / {}", video_clock(position), video_clock(duration));
    // The seek track takes what the play slot, the clock,
    // the mute slot and the fullscreen slot leave of the
    // stage width, so the filled part and knob measure in
    // exact points.
    let mute_w = if state.muted.is_some() { SLOT } else { 0.0 };
    let track_w = (width - SLOT - 88.0 - mute_w - SLOT).max(40.0);
    let filled_w = track_w * fraction as f32;

    let play_label =
        status::s(if state.playing { "viewer.pause" } else { "viewer.play" }, locale).to_owned();
    let play = transport_button(
        "video-transport-play",
        if state.playing { Icon::Pause } else { Icon::Play },
        play_label,
        TransportAction::TogglePlay,
        cx,
        on_action.clone(),
    );

    // The seek track: painted bounds ride a canvas
    // overlay (the voice waveform's capture), so a press
    // or drag seeks to the pointer's fraction of the
    // track the user sees.
    let track_bounds: Rc<RefCell<Option<Bounds<Pixels>>>> = Rc::new(RefCell::new(None));
    let weak = cx.entity().downgrade();
    let seek_at = {
        let track_bounds = Rc::clone(&track_bounds);
        let on_action = on_action.clone();
        move |pointer_x: f32, app: &mut gpui::App| {
            let Some(bounds) = *track_bounds.borrow() else { return };
            let fraction =
                seek_fraction(pointer_x, f32::from(bounds.origin.x), f32::from(bounds.size.width));
            let _ = weak.update(app, |this, cx| {
                on_action(this, TransportAction::Seek(fraction * duration), cx);
            });
        }
    };
    let painted_bounds = Rc::clone(&track_bounds);
    let press_seek = seek_at.clone();
    let drag_seek = seek_at;
    let seek_node = a11y::slider(
        status::s("viewer.seek", locale).to_owned(),
        a11y::NumericValue {
            value: position,
            min: 0.0,
            max: duration,
            step: Some((duration / 20.0).max(1.0)),
        },
        a11y::Axis::Horizontal,
    );
    let track = seek_node
        .apply(
            div()
                .id("video-transport-seek")
                .relative()
                .w(px(track_w))
                .flex_none()
                .h(px(SLOT))
                .flex()
                .items_center()
                .cursor_pointer()
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(TRACK_H))
                        .rounded(px(theme.radius.hairline))
                        .bg(TRACK_FILL.gpui())
                        .child(
                            div()
                                .absolute()
                                .left(px(0.0))
                                .top(px(0.0))
                                .h(px(TRACK_H))
                                .w(px(filled_w))
                                .rounded(px(theme.radius.hairline))
                                .bg(theme.colors.accent.gpui()),
                        ),
                )
                .child(
                    canvas(
                        |_bounds, _window, _cx| {},
                        move |bounds, _state, _window, _cx| {
                            *painted_bounds.borrow_mut() = Some(bounds);
                        },
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                ),
        )
        .on_mouse_down(MouseButton::Left, move |event, _window, app| {
            press_seek(f32::from(event.position.x), app);
            app.stop_propagation();
        })
        .on_mouse_move(move |event, _window, app| {
            if event.pressed_button == Some(MouseButton::Left) {
                drag_seek(f32::from(event.position.x), app);
            }
        });
    // The knob rides its own overlay so its center lands
    // on the presented fraction without stretching the
    // track's flex measure.
    let knob = div()
        .absolute()
        .left(px((filled_w - KNOB / 2.0).max(0.0)))
        .size(px(KNOB))
        .rounded_full()
        .bg(theme.colors.accent.gpui());
    let seek = div().relative().flex_none().flex().items_center().child(track).child(knob);

    let mut bar = div()
        .w_full()
        .h(px(TRANSPORT_H))
        .flex()
        .items_center()
        .bg(BAR_FILL.gpui())
        .text_color(INK.gpui())
        .child(play)
        .child(seek)
        .child(
            div()
                .px(px(theme.spacing.s2))
                .flex_none()
                .text_size(px(theme.type_scale.caption))
                .child(clock),
        );
    if let Some(muted) = state.muted {
        let mute_label =
            status::s(if muted { "common.unmute" } else { "common.mute" }, locale).to_owned();
        bar = bar.child(transport_button(
            "video-transport-mute",
            if muted { Icon::VolumeOff } else { Icon::VolumeUp },
            mute_label,
            TransportAction::ToggleMute,
            cx,
            on_action.clone(),
        ));
    }
    // Fullscreen, the bar's right edge, the egui seat.
    let fullscreen_label = status::s(
        if state.fullscreen { "viewer.exit_fullscreen" } else { "viewer.fullscreen" },
        locale,
    )
    .to_owned();
    bar.child(transport_button(
        "video-transport-fullscreen",
        if state.fullscreen { Icon::FullscreenExit } else { Icon::Fullscreen },
        fullscreen_label,
        TransportAction::ToggleFullscreen,
        cx,
        on_action,
    ))
}

/// One 36pt transport button: white glyph, soft wash on
/// hover, an a11y button node naming the action.
fn transport_button<T: 'static, F>(
    id: &'static str,
    icon: Icon,
    label: String,
    action: TransportAction,
    cx: &mut Context<T>,
    on_action: F,
) -> Stateful<Div>
where
    F: Fn(&mut T, TransportAction, &mut Context<T>) + Clone + 'static,
{
    let node = a11y::button(label);
    let button = div()
        .id(id)
        .size(px(SLOT))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|style| style.bg(Color::with_alpha(0xFF_FFFF, 36).gpui()))
        .child(icons::element(icon, icons::SIZE_MENU, INK, false))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            cx.stop_propagation();
            on_action(this, action, cx);
        }));
    node.apply(button)
}

/// The sound-track note line under the transport, in
/// the viewer's words. Sound that plays needs no note.
#[must_use]
pub fn render_audio_note(theme: Theme, note: &str) -> AnyElement {
    div()
        .w_full()
        .px(px(theme.spacing.s3))
        .py(px(theme.spacing.s1))
        .bg(BAR_FILL.gpui())
        .text_size(px(theme.type_scale.caption))
        .text_color(INK_SECONDARY.gpui())
        .child(note.to_owned())
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_reads_minutes_then_hours() {
        assert_eq!(video_clock(0.0), "0:00");
        assert_eq!(video_clock(65.9), "1:05");
        assert_eq!(video_clock(3661.0), "1:01:01");
        assert_eq!(video_clock(-3.0), "0:00");
        assert_eq!(video_clock(f64::NAN), "0:00");
    }

    #[test]
    fn seek_fraction_clamps_to_the_track() {
        assert_eq!(seek_fraction(150.0, 100.0, 200.0), 0.25);
        assert_eq!(seek_fraction(50.0, 100.0, 200.0), 0.0);
        assert_eq!(seek_fraction(400.0, 100.0, 200.0), 1.0);
        assert_eq!(seek_fraction(150.0, 100.0, 0.0), 0.0);
    }

    #[test]
    fn frames_swap_red_and_blue_only() {
        let mut pixels = vec![10, 20, 30, 255, 1, 2, 3, 128];
        swap_red_blue(&mut pixels);
        assert_eq!(pixels, vec![30, 20, 10, 255, 3, 2, 1, 128]);
        assert!(frame_source(2, 1, &[0; 7]).is_none());
        assert!(frame_source(1, 1, &[255, 0, 0, 255]).is_some());
    }

    #[test]
    fn a_gif_restarts_only_at_the_end_under_autoplay() {
        assert!(gif_loop_restart(true, true), "the loop wraps");
        assert!(!gif_loop_restart(true, false), "autoplay off holds the last frame");
        assert!(!gif_loop_restart(false, true), "mid-stream never restarts");
        assert!(!gif_loop_restart(false, false));
    }

    #[test]
    fn fullscreen_words_resolve_in_both_locales() {
        for locale in [Locale::En, Locale::Id] {
            for key in ["viewer.fullscreen", "viewer.exit_fullscreen"] {
                assert_ne!(status::s(key, locale), key);
            }
        }
        assert_eq!(status::s("viewer.fullscreen", Locale::En), "Fullscreen");
        assert_eq!(status::s("viewer.exit_fullscreen", Locale::Id), "Keluar dari layar penuh");
    }

    #[test]
    fn presented_frames_evict_the_frame_they_replace() {
        // A long video presents frame after frame; the
        // slot must hold one live image at a time and
        // hand every replaced one to eviction, so the
        // atlas tiles the stage owns stay at one. The
        // eviction here drops the image, as drop_image
        // drops its tile; the weak handles measure what
        // is still alive.
        let mut slot = FrameSlot::default();
        let mut evicted = 0usize;
        let mut presented = Vec::new();
        for pts in 0..120u64 {
            let frame = frame_source(2, 2, &[0; 16]).expect("a 2x2 frame presents");
            presented.push(Arc::downgrade(&frame));
            assert!(slot.present(pts, Some(frame), |_old| evicted += 1));
            let live = presented.iter().filter(|weak| weak.upgrade().is_some()).count();
            assert_eq!(live, 1, "one live frame after presenting {pts}");
            assert_eq!(evicted, pts as usize, "every replaced frame evicted");
        }
        // The same timestamp again (a paused repaint)
        // presents and evicts nothing.
        let frame = frame_source(2, 2, &[0; 16]).expect("a 2x2 frame presents");
        assert!(!slot.present(119, Some(frame), |_old| evicted += 1));
        assert_eq!(evicted, 119);
        // A frame that presents nothing (a torn decode)
        // still evicts the frame it replaces.
        assert!(slot.present(120, None, |_old| evicted += 1));
        assert_eq!(evicted, 120);
        assert!(slot.frame.is_none());
        // Closing evicts the last held frame, leaving
        // none live.
        let frame = frame_source(2, 2, &[0; 16]).expect("a 2x2 frame presents");
        presented.push(Arc::downgrade(&frame));
        assert!(slot.present(121, Some(frame), |_old| evicted += 1));
        slot.retire(|_old| evicted += 1);
        assert_eq!(evicted, 121);
        assert_eq!(presented.iter().filter(|weak| weak.upgrade().is_some()).count(), 0);
    }

    #[test]
    fn error_words_resolve_in_both_locales() {
        for locale in [Locale::En, Locale::Id] {
            let text = video_error_text(&video::VideoError::DecodeFailed, locale);
            assert_ne!(text, "video.decode_failed");
            let codec = video_error_text(
                &video::VideoError::CodecUnsupported { name: "hvc1".to_owned() },
                locale,
            );
            assert!(codec.contains("hvc1"), "{codec}");
        }
    }
}

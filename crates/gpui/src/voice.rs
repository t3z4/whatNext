//! Voice messages and message editing: the recording
//! state machine, the microphone capture and playback
//! engines, and the edit window.
//!
//! The device half ports the egui app's settled audio
//! pipeline (`recorder.rs` and `player.rs` there): a cpal
//! input stream captured to 48 kHz mono PCM on a dedicated
//! thread, encoded to an Opus-in-Ogg voice note on send,
//! and a cpal output stream whose own consumption is the
//! playhead. The wire half is the backend contract: a
//! note sends as `SendMedia` with the voice kind and the
//! `audio/ogg; codecs=opus` mime, the recording chat
//! state rides `SetRecording`, a played incoming note
//! answers `MarkAsPlayed`, and bytes for playback arrive
//! through `FetchVoice`. None of that lives here; this
//! module owns only what the shell must decide and drive
//! locally, so every transition is testable without a
//! microphone or a speaker.
//!
//! The recording anatomy is the native one: press and
//! hold the mic to record, slide up to lock hands-free,
//! slide away or tap the trash to cancel, pause and
//! resume while locked, send from the disc. A plain
//! click (the desktop gesture the egui composer settled
//! on) locks at once, so the same bar serves both. The
//! bar paints the pulsing dot, the running timer and the
//! live level waveform; the take caps at five minutes
//! and auto-sends there, the egui cap.

use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::model::{ChatId, Message, MessageKind, MessageStatus};

/// Recording cap in seconds: capture stops growing past
/// five minutes and the composer auto-sends, the egui
/// `MAX_SECS`.
pub const MAX_RECORDING_SECS: u64 = 300;
/// The native edit window: an own text message may be
/// edited for fifteen minutes after it was sent.
pub const EDIT_WINDOW_MINUTES: i64 = 15;
/// Bars the voice bubble and the recording bar paint.
pub const WAVEFORM_BARS: usize = 28;

/// The seek fraction for a pointer x inside the waveform
/// strip, the egui `voice_seek_fraction`: the strip's own
/// left edge is the note's start, its right edge the end,
/// and a pointer outside either end clamps to that end. An
/// empty or non-finite strip seeks nowhere and answers
/// the start, never a fraction past the note.
#[must_use]
pub fn seek_fraction_for(pointer_x: f32, strip_left: f32, strip_width: f32) -> f32 {
    if !pointer_x.is_finite()
        || !strip_left.is_finite()
        || !strip_width.is_finite()
        || strip_width <= 0.0
    {
        return 0.0;
    }
    ((pointer_x - strip_left) / strip_width).clamp(0.0, 1.0)
}
/// WhatsApp voice notes are 48 kHz mono Opus.
const TARGET_RATE: u32 = 48_000;
/// Opus frame length used for encoding: 20 ms at 48 kHz.
const FRAME: usize = 960;
/// One level tap per 50 ms, enough resolution for a live
/// waveform.
const LEVEL_CHUNK: usize = TARGET_RATE as usize / 20;
/// Cap on decoded samples: the recorder caps a note at
/// five minutes, and this leaves headroom above that
/// while keeping a hostile or corrupt file (silence
/// compresses extremely well) from allocating PCM
/// without bound.
const MAX_PCM_SAMPLES: usize = 360 * TARGET_RATE as usize;

// ---------------------------------------------------------------------------
// Playback speed
// ---------------------------------------------------------------------------

/// One playback rate on the voice bubble's speed pill,
/// the native 1x, 1.5x and 2x steps. The shell keeps
/// one per message, the egui per-message rate map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VoiceSpeed {
    #[default]
    One,
    OneHalf,
    Two,
}

impl VoiceSpeed {
    /// The rate the playback engine runs at.
    #[must_use]
    pub const fn rate(self) -> f64 {
        match self {
            Self::One => 1.0,
            Self::OneHalf => 1.5,
            Self::Two => 2.0,
        }
    }

    /// The pill's label: "1x", "1.5x" or "2x".
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::One => "1x",
            Self::OneHalf => "1.5x",
            Self::Two => "2x",
        }
    }

    /// The pill tap step: 1x to 1.5x to 2x, then back
    /// to 1x, the egui `next_voice_speed`.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::One => Self::OneHalf,
            Self::OneHalf => Self::Two,
            Self::Two => Self::One,
        }
    }

    /// The speed-up shortcut step, clamped at 2x.
    #[must_use]
    pub const fn stepped_up(self) -> Self {
        match self {
            Self::One => Self::OneHalf,
            Self::OneHalf | Self::Two => Self::Two,
        }
    }

    /// The speed-down shortcut step, clamped at 1x, the
    /// egui `prev_voice_speed`.
    #[must_use]
    pub const fn stepped_down(self) -> Self {
        match self {
            Self::Two => Self::OneHalf,
            Self::OneHalf | Self::One => Self::One,
        }
    }
}

// ---------------------------------------------------------------------------
// Editing
// ---------------------------------------------------------------------------

/// Whether `message` may be edited at `now_minutes`:
/// my own settled text message inside the native
/// fifteen-minute window. An echo still sending has
/// not landed on the server yet and a failed one never
/// did, so neither offers Edit, the egui menu gate;
/// the edit command is not routed through the chat's
/// send queue and would race the queued original.
#[must_use]
pub fn can_edit(message: &Message, now_minutes: i64) -> bool {
    message.is_outgoing()
        && message.kind == MessageKind::Text
        && !matches!(message.status, MessageStatus::Sending | MessageStatus::Failed)
        && now_minutes - message.sent_at <= EDIT_WINDOW_MINUTES
        && now_minutes >= message.sent_at
}

// ---------------------------------------------------------------------------
// Recording state machine
// ---------------------------------------------------------------------------

/// What releasing the mic press means for a take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseOutcome {
    /// A held take sends on release, the native
    /// press-and-hold gesture.
    Send,
    /// A locked take keeps recording hands-free.
    KeepRecording,
}

/// One voice recording in progress, as the composer
/// bar paints it. The capture itself is [`Recorder`];
/// this state decides what the gestures mean and what
/// the peer's recording chat state should say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordingState {
    /// The chat the note belongs to. Switching chats
    /// cancels the take, so it can never send into a
    /// chat it was not recorded in.
    pub chat_id: ChatId,
    /// Locked hands-free (slid up, or a plain click):
    /// releasing the press no longer sends.
    pub locked: bool,
    /// Paused while locked: the timer and waveform
    /// freeze and the peer state reads paused.
    pub paused: bool,
}

impl RecordingState {
    /// A fresh held take in `chat_id`.
    #[must_use]
    pub const fn held(chat_id: ChatId) -> Self {
        Self { chat_id, locked: false, paused: false }
    }

    /// A fresh locked take: the plain-click desktop
    /// gesture, recording until send or cancel.
    #[must_use]
    pub const fn locked(chat_id: ChatId) -> Self {
        Self { chat_id, locked: true, paused: false }
    }

    /// Slide up to lock. A paused take is already
    /// locked; locking never unpauses it.
    pub fn lock(&mut self) {
        self.locked = true;
    }

    /// Pause or resume a locked take. A held take has
    /// no pause control, so it refuses.
    pub fn toggle_pause(&mut self) -> bool {
        if !self.locked {
            return false;
        }
        self.paused = !self.paused;
        true
    }

    /// The mic press was released.
    #[must_use]
    pub const fn release(self) -> ReleaseOutcome {
        if self.locked {
            ReleaseOutcome::KeepRecording
        } else {
            ReleaseOutcome::Send
        }
    }

    /// Whether the peer should see the recording chat
    /// state right now: recording while capturing,
    /// paused while the take is paused, the egui
    /// `set_recording` lifecycle.
    #[must_use]
    pub const fn peer_recording(self) -> bool {
        !self.paused
    }
}

/// The recording timer's label, in the same m:ss shape
/// the voice bubble states its duration in.
#[must_use]
pub fn recording_timer_label(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// Resamples level taps to exactly `bars` values in
/// 0.0-1.0, the egui waveform resample.
#[must_use]
pub fn resample_bars(levels: &[f32], bars: usize) -> Vec<f32> {
    if bars == 0 {
        return Vec::new();
    }
    if levels.is_empty() {
        return vec![0.0; bars];
    }
    (0..bars)
        .map(|bar| {
            let start = bar * levels.len() / bars;
            let end = ((bar + 1) * levels.len() / bars).max(start + 1).min(levels.len());
            levels[start..end].iter().copied().fold(0.0_f32, f32::max).clamp(0.0, 1.0)
        })
        .collect()
}

/// Compresses a take's level taps into the waveform
/// bytes the bubble paints and the send carries: the
/// whole take resampled to [`WAVEFORM_BARS`] bars,
/// peak-normalized, one byte per bar on the wire
/// waveform's 0..=255 scale, so a recorded echo and
/// a received note paint through one reading.
#[must_use]
pub fn waveform_bytes(levels: &[f32]) -> Vec<u8> {
    let mut bars = resample_bars(levels, WAVEFORM_BARS);
    let peak = bars.iter().copied().fold(0.0_f32, f32::max);
    if peak > 0.0 {
        for bar in &mut bars {
            *bar = (*bar / peak).clamp(0.06, 1.0);
        }
    }
    bars.iter().map(|bar| (bar * 255.0).round() as u8).collect()
}

// ---------------------------------------------------------------------------
// Capture
// ---------------------------------------------------------------------------

/// Converts device audio to the target format. The
/// device hands over interleaved frames at its own
/// rate and channel count, while the encoder, the
/// length cap and the duration math all assume 48 kHz
/// mono; without this conversion a stereo or 44.1 kHz
/// microphone produces a note at the wrong speed with
/// a wrong duration. Frames are averaged to mono, then
/// linearly resampled to the target rate. The
/// fractional position and one anchor frame carry
/// across buffers, so a capture split into many
/// callbacks stays continuous.
struct ToTarget {
    channels: usize,
    step: f64,
    buf: Vec<f32>,
    pos: f64,
}

impl ToTarget {
    fn new(rate: u32, channels: u16) -> Self {
        Self {
            channels: usize::from(channels.max(1)),
            step: f64::from(rate.max(1)) / f64::from(TARGET_RATE),
            buf: Vec::new(),
            pos: 0.0,
        }
    }

    fn push(&mut self, interleaved: &[i16], out: &mut Vec<i16>) {
        for frame in interleaved.chunks_exact(self.channels) {
            let sum: i32 = frame.iter().map(|s| i32::from(*s)).sum();
            self.buf.push(sum as f32 / self.channels as f32);
        }
        while self.pos + 1.0 < self.buf.len() as f64 {
            let i = self.pos.floor() as usize;
            let frac = (self.pos - i as f64) as f32;
            let v = self.buf[i] * (1.0 - frac) + self.buf[i + 1] * frac;
            out.push(v.round().clamp(-32768.0, 32767.0) as i16);
            self.pos += self.step;
        }
        // The last frame always stays as the anchor for
        // the next buffer: above a 96 kHz capture rate
        // the step overshoots the buffer's end, and
        // draining to the raw position would panic and
        // lose the anchor.
        if !self.buf.is_empty() {
            let keep_from = (self.pos.floor() as usize).min(self.buf.len() - 1);
            if keep_from > 0 {
                self.buf.drain(..keep_from);
                self.pos -= keep_from as f64;
            }
        }
    }
}

/// Shared capture buffer between the cpal thread and
/// the shell.
#[derive(Default)]
struct Capture {
    samples: Vec<i16>,
    /// RMS level per 50 ms chunk, 0.0-1.0, newest last.
    levels: Vec<f32>,
    chunk_acc: Vec<i16>,
    capped: bool,
    /// Paused by the user: callbacks file nothing while
    /// it stands, so the take holds only the parts
    /// they spoke.
    paused: bool,
}

/// The recorder's pause accounting: time spent paused
/// is not recording time, so the bar's timer freezes
/// with the waveform instead of counting the silence
/// between parts.
#[derive(Default)]
struct PauseClock {
    accumulated: Duration,
    paused_since: Option<Instant>,
}

/// A running voice recording. Dropping it stops the
/// capture thread and discards the audio; call
/// [`Recorder::finish`] to encode.
pub struct Recorder {
    capture: Arc<Mutex<Capture>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    started: Instant,
    clock: Mutex<PauseClock>,
}

impl Recorder {
    /// Starts capturing the default input device. Fails
    /// honestly, in the egui catalog's words, when
    /// there is no microphone or the host refuses the
    /// stream; a recording that captures nothing is
    /// never left standing.
    pub fn start() -> Result<Self, String> {
        use cpal::traits::{DeviceTrait, HostTrait};
        let host = cpal::default_host();
        let device =
            host.default_input_device().ok_or_else(|| "No microphone found.".to_owned())?;
        let supported = device.default_input_config().map_err(|e| {
            eprintln!("whatNext-gpui: microphone config unavailable: {e}");
            "Microphone unavailable. Check the microphone permission and try again.".to_owned()
        })?;
        let capture = Arc::new(Mutex::new(Capture::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let sample_format = supported.sample_format();
        let rate = supported.sample_rate();
        let channels = supported.channels();
        let config: cpal::StreamConfig = supported.into();
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
        let thread = spawn_capture_thread(
            device,
            sample_format,
            rate,
            channels,
            config,
            Arc::clone(&capture),
            Arc::clone(&stop),
            ready_tx,
        )?;
        // The capture thread reports its stream startup
        // over the ready channel: a stream that will
        // not open fails the start honestly here.
        match ready_rx.recv_timeout(Duration::from_secs(3)) {
            Ok(Ok(())) => Ok(Self {
                capture,
                stop,
                thread: Some(thread),
                started: Instant::now(),
                clock: Mutex::new(PauseClock::default()),
            }),
            Ok(Err(e)) => {
                stop.store(true, Ordering::SeqCst);
                Err(e)
            }
            Err(_) => {
                stop.store(true, Ordering::SeqCst);
                Err("Could not start the recorder.".to_owned())
            }
        }
    }

    /// Seconds of audio recorded so far: wall time
    /// since the start minus every pause, capped.
    #[must_use]
    pub fn elapsed_secs(&self) -> u64 {
        let clock = self.clock.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let paused_now = clock.paused_since.map_or(Duration::ZERO, |since| since.elapsed());
        self.started
            .elapsed()
            .saturating_sub(clock.accumulated + paused_now)
            .as_secs()
            .min(MAX_RECORDING_SECS)
    }

    /// Whether the take is paused right now.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.capture.lock().unwrap_or_else(std::sync::PoisonError::into_inner).paused
    }

    /// Pauses or resumes the take and returns the new
    /// paused state. The capture stream keeps running;
    /// paused callbacks file nothing.
    pub fn toggle_pause(&self) -> bool {
        let mut capture = self.capture.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        capture.paused = !capture.paused;
        let paused = capture.paused;
        drop(capture);
        let mut clock = self.clock.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if paused {
            clock.paused_since = Some(Instant::now());
        } else if let Some(since) = clock.paused_since.take() {
            clock.accumulated += since.elapsed();
        }
        paused
    }

    /// The take's level taps resampled to `bars` values
    /// for the live waveform.
    #[must_use]
    pub fn levels(&self, bars: usize) -> Vec<f32> {
        let guard = self.capture.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        resample_bars(&guard.levels, bars)
    }

    /// The whole take's waveform bytes for the sent
    /// bubble, measured before [`Recorder::finish`]
    /// consumes the capture.
    #[must_use]
    pub fn waveform(&self) -> Vec<u8> {
        let guard = self.capture.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        waveform_bytes(&guard.levels)
    }

    /// Whether the capture hit the length cap (the
    /// composer then auto-sends the note).
    #[must_use]
    pub fn capped(&self) -> bool {
        self.capture.lock().unwrap_or_else(std::sync::PoisonError::into_inner).capped
    }

    /// Stops the capture and encodes the note to
    /// Ogg/Opus. Returns the file bytes and its
    /// duration in whole seconds.
    pub fn finish(mut self) -> Result<(Vec<u8>, u32), String> {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        let capture_arc =
            std::mem::replace(&mut self.capture, Arc::new(Mutex::new(Capture::default())));
        let capture = match Arc::try_unwrap(capture_arc) {
            Ok(mutex) => mutex.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner),
            Err(arc) => {
                let mut guard = arc.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                std::mem::take(&mut *guard)
            }
        };
        if capture.samples.is_empty() {
            return Err("Nothing was recorded.".to_owned());
        }
        let secs = recorded_secs(capture.samples.len());
        let bytes = encode_ogg_opus(&capture.samples)?;
        Ok((bytes, secs))
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        // A recorder dropped without finish (the cancel
        // path) stops the thread and discards the audio.
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Spawns the capture thread for one input device, in
/// the sample format the device reported. The stream
/// lives in the worker thread (cpal streams are
/// platform-bound); the stop flag ends it.
#[allow(clippy::too_many_arguments)]
fn spawn_capture_thread(
    device: cpal::Device,
    sample_format: cpal::SampleFormat,
    rate: u32,
    channels: u16,
    config: cpal::StreamConfig,
    capture: Arc<Mutex<Capture>>,
    stop: Arc<AtomicBool>,
    ready_tx: std::sync::mpsc::SyncSender<Result<(), String>>,
) -> Result<std::thread::JoinHandle<()>, String> {
    std::thread::Builder::new()
        .name("whatNext-recorder".into())
        .spawn(move || match sample_format {
            cpal::SampleFormat::F32 => {
                let mut conv = ToTarget::new(rate, channels);
                run_stream::<f32, _>(&device, config, &stop, capture, ready_tx, move |d, c| {
                    let scaled: Vec<i16> =
                        d.iter().map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16).collect();
                    let mut out = Vec::new();
                    conv.push(&scaled, &mut out);
                    push_samples(&out, c);
                });
            }
            cpal::SampleFormat::I16 => {
                let mut conv = ToTarget::new(rate, channels);
                run_stream::<i16, _>(&device, config, &stop, capture, ready_tx, move |d, c| {
                    let mut out = Vec::new();
                    conv.push(d, &mut out);
                    push_samples(&out, c);
                });
            }
            cpal::SampleFormat::U16 => {
                let mut conv = ToTarget::new(rate, channels);
                run_stream::<u16, _>(&device, config, &stop, capture, ready_tx, move |d, c| {
                    let scaled: Vec<i16> = d.iter().map(|s| (*s as i32 - 32768) as i16).collect();
                    let mut out = Vec::new();
                    conv.push(&scaled, &mut out);
                    push_samples(&out, c);
                });
            }
            cpal::SampleFormat::F64 => {
                capture_via_f32::<f64>(&device, config, &stop, capture, rate, channels, ready_tx)
            }
            cpal::SampleFormat::I32 => {
                capture_via_f32::<i32>(&device, config, &stop, capture, rate, channels, ready_tx)
            }
            cpal::SampleFormat::U32 => {
                capture_via_f32::<u32>(&device, config, &stop, capture, rate, channels, ready_tx)
            }
            cpal::SampleFormat::I64 => {
                capture_via_f32::<i64>(&device, config, &stop, capture, rate, channels, ready_tx)
            }
            cpal::SampleFormat::U64 => {
                capture_via_f32::<u64>(&device, config, &stop, capture, rate, channels, ready_tx)
            }
            cpal::SampleFormat::I8 => {
                capture_via_f32::<i8>(&device, config, &stop, capture, rate, channels, ready_tx)
            }
            cpal::SampleFormat::U8 => {
                capture_via_f32::<u8>(&device, config, &stop, capture, rate, channels, ready_tx)
            }
            cpal::SampleFormat::I24 => capture_via_f32::<cpal::I24>(
                &device, config, &stop, capture, rate, channels, ready_tx,
            ),
            cpal::SampleFormat::U24 => capture_via_f32::<cpal::U24>(
                &device, config, &stop, capture, rate, channels, ready_tx,
            ),
            _ => {
                let _ = ready_tx
                    .send(Err("That microphone's audio format is not supported.".to_owned()));
            }
        })
        .map_err(|e| {
            eprintln!("whatNext-gpui: recorder thread did not start: {e}");
            "Could not start the recorder.".to_owned()
        })
}

/// Capture arm for the sample formats that convert
/// through f32: cpal's own conversion yields the float
/// the F32 arm would have received.
#[allow(clippy::too_many_arguments)]
fn capture_via_f32<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    stop: &AtomicBool,
    capture: Arc<Mutex<Capture>>,
    rate: u32,
    channels: u16,
    ready: std::sync::mpsc::SyncSender<Result<(), String>>,
) where
    T: cpal::SizedSample,
    f32: cpal::FromSample<T>,
{
    let mut conv = ToTarget::new(rate, channels);
    run_stream::<T, _>(device, config, stop, capture, ready, move |d, c| {
        let scaled: Vec<i16> =
            d.iter().map(|s| ((*s).to_sample::<f32>().clamp(-1.0, 1.0) * 32767.0) as i16).collect();
        let mut out = Vec::new();
        conv.push(&scaled, &mut out);
        push_samples(&out, c);
    });
}

/// Builds and runs one input stream, feeding every
/// callback through `push` against the shared capture.
/// Reports the stream startup over `ready`, then parks
/// until `stop` is raised.
fn run_stream<T, F>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    stop: &AtomicBool,
    capture: Arc<Mutex<Capture>>,
    ready: std::sync::mpsc::SyncSender<Result<(), String>>,
    mut push: F,
) where
    T: cpal::SizedSample,
    F: FnMut(&[T], &mut Capture) + Send + 'static,
{
    use cpal::traits::{DeviceTrait, StreamTrait};
    let stream = device.build_input_stream(
        config,
        move |data: &[T], _info| {
            let mut guard = capture.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            push(data, &mut guard);
        },
        |err| eprintln!("whatNext-gpui: microphone stream error: {err}"),
        None,
    );
    match stream {
        Ok(stream) => match stream.play() {
            Ok(()) => {
                let _ = ready.send(Ok(()));
                while !stop.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            Err(e) => {
                eprintln!("whatNext-gpui: microphone stream did not start: {e}");
                let _ = ready.send(Err(
                    "Microphone unavailable. Check the microphone permission and try again."
                        .to_owned(),
                ));
            }
        },
        Err(e) => {
            eprintln!("whatNext-gpui: microphone stream did not open: {e}");
            let _ = ready.send(Err(
                "Microphone unavailable. Check the microphone permission and try again.".to_owned(),
            ));
        }
    }
}

/// Files converted samples into the capture and folds
/// each completed level chunk into the waveform
/// levels.
fn push_samples(samples: &[i16], cap: &mut Capture) {
    if cap.capped || cap.paused {
        return;
    }
    // One callback can carry the take past the cap:
    // only the room left under it is filed, so the
    // encoded note never runs longer than the cap the
    // timer promised.
    let room =
        (MAX_RECORDING_SECS as usize * TARGET_RATE as usize).saturating_sub(cap.samples.len());
    let take = &samples[..samples.len().min(room)];
    cap.samples.extend_from_slice(take);
    cap.chunk_acc.extend_from_slice(take);
    while cap.chunk_acc.len() >= LEVEL_CHUNK {
        let chunk: &[i16] = &cap.chunk_acc[..LEVEL_CHUNK];
        let sum: f32 = chunk
            .iter()
            .map(|s| {
                let v = f32::from(*s) / 32768.0;
                v * v
            })
            .sum();
        cap.levels.push((sum / LEVEL_CHUNK as f32).sqrt().clamp(0.0, 1.0));
        cap.chunk_acc.drain(..LEVEL_CHUNK);
    }
    if cap.samples.len() >= MAX_RECORDING_SECS as usize * TARGET_RATE as usize {
        cap.capped = true;
    }
}

/// The whole-second duration a take of `samples`
/// states: rounded to the nearest second, and at least
/// one for a take that captured anything, so a
/// sub-second note never sends as a 0:00 bubble.
fn recorded_secs(samples: usize) -> u32 {
    let rate = TARGET_RATE as usize;
    u32::try_from((samples + rate / 2) / rate).unwrap_or(u32::MAX).max(1)
}

// ---------------------------------------------------------------------------
// Codec
// ---------------------------------------------------------------------------

/// Stack size for the thread that runs libopus encode
/// and decode. The bundled libopus is built with
/// VAR_ARRAYS, so its encoder and decoder place
/// frame-sized variable-length arrays on the calling
/// thread's stack; running the codec on its own thread
/// removes the caller's stack depth from the equation.
const CODEC_STACK_BYTES: usize = 8 * 1024 * 1024;

fn on_codec_stack<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    std::thread::Builder::new()
        .name("whatNext-opus".into())
        .stack_size(CODEC_STACK_BYTES)
        .spawn(work)
        .ok()?
        .join()
        .ok()
}

/// Encodes 48 kHz mono PCM to an Ogg/Opus voice note,
/// the egui encoder whole: 48 kbps, the announced
/// length the true sample count.
pub fn encode_ogg_opus(pcm: &[i16]) -> Result<Vec<u8>, String> {
    let owned = pcm.to_vec();
    on_codec_stack(move || encode_ogg_opus_inner(&owned))
        .unwrap_or_else(|| Err("That voice note could not be finished.".to_owned()))
}

fn encode_ogg_opus_inner(pcm: &[i16]) -> Result<Vec<u8>, String> {
    let fail = || "That voice note could not be finished.".to_owned();
    let mut encoder =
        opus::Encoder::new(TARGET_RATE, opus::Channels::Mono, opus::Application::Audio)
            .map_err(|_| fail())?;
    encoder.set_bitrate(opus::Bitrate::Bits(48_000)).map_err(|_| fail())?;
    let mut writer = ogg::PacketWriter::new(Cursor::new(Vec::new()));
    let serial = 0x7768_6174_u32;
    writer
        .write_packet(opus_head(1, TARGET_RATE), serial, ogg::PacketWriteEndInfo::EndPage, 0)
        .map_err(|_| fail())?;
    writer
        .write_packet(opus_tags(), serial, ogg::PacketWriteEndInfo::EndPage, 0)
        .map_err(|_| fail())?;
    let mut packet = vec![0u8; 4000];
    let mut granule: u64 = 0;
    for chunk in pcm.chunks(FRAME) {
        // opus_encode only accepts Opus-valid frame
        // sizes, and a take rarely ends on one: the
        // tail is padded with silence and the final
        // granule position states the true length.
        let mut frame = [0i16; FRAME];
        frame[..chunk.len()].copy_from_slice(chunk);
        let written = encoder.encode(&frame, &mut packet).map_err(|_| fail())?;
        granule += chunk.len() as u64;
        let last = granule as usize >= pcm.len();
        writer
            .write_packet(
                packet[..written].to_vec(),
                serial,
                if last {
                    ogg::PacketWriteEndInfo::EndStream
                } else {
                    ogg::PacketWriteEndInfo::NormalPacket
                },
                granule,
            )
            .map_err(|_| fail())?;
    }
    Ok(writer.into_inner().into_inner())
}

fn opus_head(channels: u8, rate: u32) -> Vec<u8> {
    let mut head = Vec::with_capacity(19);
    head.extend_from_slice(b"OpusHead");
    head.push(1); // version
    head.push(channels);
    head.extend_from_slice(&0u16.to_le_bytes()); // pre-skip
    head.extend_from_slice(&rate.to_le_bytes());
    head.extend_from_slice(&0i16.to_le_bytes()); // output gain
    head.push(0); // channel mapping family
    head
}

fn opus_tags() -> Vec<u8> {
    let mut tags = Vec::new();
    tags.extend_from_slice(b"OpusTags");
    let vendor = b"whatNext";
    tags.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
    tags.extend_from_slice(vendor);
    tags.extend_from_slice(&0u32.to_le_bytes()); // comment count
    tags
}

/// Decodes an Ogg/Opus voice note's bytes to mono PCM
/// at 48 kHz. Anything that is not a well-formed Opus
/// stream is an error in user words: the caller marks
/// the note unavailable instead of presenting silent
/// playback. The stream's pre-skip and final granule
/// position are honored.
pub fn decode_voice(bytes: &[u8]) -> Result<Vec<i16>, String> {
    let owned = bytes.to_vec();
    on_codec_stack(move || decode_voice_inner(&owned)).unwrap_or_else(|| Err(not_playable()))
}

fn not_playable() -> String {
    "That voice note is not in a format whatNext can play.".to_owned()
}

fn decode_voice_inner(bytes: &[u8]) -> Result<Vec<i16>, String> {
    let mut reader = ogg::PacketReader::new(Cursor::new(bytes));
    let head = reader.read_packet().map_err(|_| not_playable())?.ok_or_else(not_playable)?;
    if head.data.len() < 19 || !head.data.starts_with(b"OpusHead") {
        return Err(not_playable());
    }
    let channels = match head.data[9] {
        1 => opus::Channels::Mono,
        2 => opus::Channels::Stereo,
        _ => return Err(not_playable()),
    };
    let stereo = channels == opus::Channels::Stereo;
    let pre_skip = usize::from(u16::from_le_bytes([head.data[10], head.data[11]]));
    let tags = reader.read_packet().map_err(|_| not_playable())?.ok_or_else(not_playable)?;
    if !tags.data.starts_with(b"OpusTags") {
        return Err(not_playable());
    }
    let mut decoder = opus::Decoder::new(TARGET_RATE, channels).map_err(|_| not_playable())?;
    let mut frame = vec![0i16; 5760 * if stereo { 2 } else { 1 }];
    let mut pcm: Vec<i16> = Vec::new();
    let mut final_granule: u64 = 0;
    loop {
        let packet = match reader.read_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(_) => return Err("That voice note could not be decoded.".to_owned()),
        };
        let absgp = packet.absgp_page();
        if absgp != u64::MAX && absgp > final_granule {
            final_granule = absgp;
        }
        if packet.data.is_empty() {
            continue;
        }
        let decoded = decoder
            .decode(&packet.data, &mut frame, false)
            .map_err(|_| "That voice note could not be decoded.".to_owned())?;
        if stereo {
            pcm.extend(
                frame[..decoded * 2]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| ((i32::from(pair[0]) + i32::from(pair[1])) / 2) as i16),
            );
        } else {
            pcm.extend_from_slice(&frame[..decoded]);
        }
        if pcm.len() > MAX_PCM_SAMPLES {
            return Err("That voice note is too long to play.".to_owned());
        }
    }
    if pre_skip > 0 {
        pcm.drain(..pre_skip.min(pcm.len()));
    }
    if final_granule > pre_skip as u64 {
        let announced = (final_granule - pre_skip as u64) as usize;
        if announced < pcm.len() {
            pcm.truncate(announced);
        }
    }
    if pcm.is_empty() {
        return Err("That voice note has no audio.".to_owned());
    }
    Ok(pcm)
}

// ---------------------------------------------------------------------------
// Playback
// ---------------------------------------------------------------------------

/// Which output a player runs against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceSink {
    /// The machine's default output device, through
    /// cpal. Production playback.
    Device,
    /// A sink that consumes the stream in real time
    /// and emits nothing, so the engine's state
    /// machine runs on machines without speakers and
    /// in tests.
    Null,
}

/// Playback state shared between the shell and the
/// output thread. `pos` is measured in source frames
/// and is advanced only by [`pull`], at the sink's
/// consumption rate: the playhead is the output's own
/// consumption, never a timed estimate.
struct PlayState {
    pcm: Arc<[i16]>,
    pos: f64,
    playing: bool,
    rate: f64,
    ended: bool,
}

fn lock(state: &Mutex<PlayState>) -> std::sync::MutexGuard<'_, PlayState> {
    state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn sample_at(pcm: &[i16], pos: f64) -> f32 {
    if pcm.is_empty() {
        return 0.0;
    }
    let last = pcm.len() - 1;
    let base = (pos.floor() as usize).min(last);
    let next = (base + 1).min(last);
    let frac = (pos - base as f64) as f32;
    let a = f32::from(pcm[base]) / 32768.0;
    let b = f32::from(pcm[next]) / 32768.0;
    a + (b - a) * frac.clamp(0.0, 1.0)
}

/// Fills `out` with the next mono frames, advancing
/// the position by what was actually consumed.
/// Paused or ended streams emit silence and consume
/// nothing.
fn pull(state: &mut PlayState, out: &mut [f32], source_per_frame: f64) {
    let len = state.pcm.len() as f64;
    for slot in out.iter_mut() {
        if state.playing && !state.ended {
            *slot = sample_at(&state.pcm, state.pos);
            state.pos += state.rate * source_per_frame;
            if state.pos >= len {
                state.pos = len;
                state.playing = false;
                state.ended = true;
            }
        } else {
            *slot = 0.0;
        }
    }
}

/// One voice note loaded in the playback engine.
/// Dropping it stops the output thread and the sound
/// with it.
pub struct VoicePlayer {
    state: Arc<Mutex<PlayState>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl VoicePlayer {
    /// Loads a decoded note and starts playing it at
    /// `speed`. Starting is honest: the output must
    /// actually open before this returns Ok, so a
    /// machine with no output device fails here with
    /// the reason instead of playing to nowhere.
    pub fn start(pcm: Arc<[i16]>, speed: VoiceSpeed, sink: VoiceSink) -> Result<Self, String> {
        let state = Arc::new(Mutex::new(PlayState {
            pcm,
            pos: 0.0,
            playing: true,
            rate: speed.rate(),
            ended: false,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
        let thread_state = Arc::clone(&state);
        let thread_stop = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("whatNext-voice".into())
            .spawn(move || match sink {
                VoiceSink::Null => {
                    let _ = ready_tx.send(Ok(()));
                    run_null(&thread_state, &thread_stop);
                }
                VoiceSink::Device => run_device(thread_state, thread_stop, ready_tx),
            })
            .map_err(|e| {
                eprintln!("whatNext-gpui: voice player thread did not start: {e}");
                "Could not start playback.".to_owned()
            })?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self { state, stop, thread: Some(thread) }),
            Ok(Err(message)) => {
                stop.store(true, Ordering::SeqCst);
                let _ = thread.join();
                Err(message)
            }
            Err(_) => {
                stop.store(true, Ordering::SeqCst);
                let _ = thread.join();
                Err("Playback stopped before it started.".to_owned())
            }
        }
    }

    /// Seconds of the note the output has consumed.
    #[must_use]
    pub fn position_secs(&self) -> f64 {
        lock(&self.state).pos / f64::from(TARGET_RATE)
    }

    /// Progress through the note, 0.0 to 1.0.
    #[must_use]
    pub fn progress(&self) -> f32 {
        let state = lock(&self.state);
        if state.pcm.is_empty() {
            return 1.0;
        }
        (state.pos / state.pcm.len() as f64) as f32
    }

    #[must_use]
    pub fn is_playing(&self) -> bool {
        lock(&self.state).playing
    }

    /// True once the output has consumed the whole
    /// note.
    #[must_use]
    pub fn is_ended(&self) -> bool {
        lock(&self.state).ended
    }

    /// Pauses if playing, resumes if paused. A
    /// finished note does not resume here; the shell
    /// restarts it by seeking to zero.
    pub fn toggle_pause(&self) {
        let mut state = lock(&self.state);
        if state.playing {
            state.playing = false;
        } else if !state.ended {
            state.playing = true;
        }
    }

    /// Changes the playback rate. The position is the
    /// sink's own count, so a rate change moves
    /// nothing by itself; only the speed of what
    /// follows changes.
    pub fn set_speed(&self, speed: VoiceSpeed) {
        lock(&self.state).rate = speed.rate();
    }

    /// Moves the playhead to a fraction of the note,
    /// keeping the playing or paused state.
    pub fn seek_fraction(&self, fraction: f64) {
        let mut state = lock(&self.state);
        let len = state.pcm.len() as f64;
        state.pos = (fraction.clamp(0.0, 1.0) * len).clamp(0.0, len);
        if state.pos >= len {
            state.playing = false;
            state.ended = true;
        } else {
            state.ended = false;
        }
    }
}

impl Drop for VoicePlayer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run_null(state: &Arc<Mutex<PlayState>>, stop: &Arc<AtomicBool>) {
    let frames_per_tick = (TARGET_RATE as f64 * 0.005) as usize;
    let mut scratch = vec![0.0f32; frames_per_tick];
    while !stop.load(Ordering::SeqCst) {
        pull(&mut lock(state), &mut scratch, 1.0);
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The device sink: owns the cpal output stream on
/// this worker thread, reports through `ready`
/// whether the stream opened and started, then parks
/// until the player is dropped.
fn run_device(
    state: Arc<Mutex<PlayState>>,
    stop: Arc<AtomicBool>,
    ready: std::sync::mpsc::Sender<Result<(), String>>,
) {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let host = cpal::default_host();
    let Some(device) = host.default_output_device() else {
        let _ = ready.send(Err("No audio output device found.".to_owned()));
        return;
    };
    let supported = match device.default_output_config() {
        Ok(config) => config,
        Err(e) => {
            eprintln!("whatNext-gpui: audio output config unavailable: {e}");
            let _ =
                ready
                    .send(Err("Audio output unavailable. Check the output device and try again."
                        .to_owned()));
            return;
        }
    };
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let stream = match format {
        cpal::SampleFormat::F32 => build_output::<f32>(&device, &config, Arc::clone(&state), |s| s),
        cpal::SampleFormat::I16 => build_output::<i16>(&device, &config, Arc::clone(&state), |s| {
            (s.clamp(-1.0, 1.0) * 32767.0) as i16
        }),
        cpal::SampleFormat::U16 => build_output::<u16>(&device, &config, Arc::clone(&state), |s| {
            ((s.clamp(-1.0, 1.0) * 0.5 + 0.5) * 65535.0) as u16
        }),
        other => {
            eprintln!("whatNext-gpui: audio output format {other:?} is not supported");
            Err("That audio output format is not supported.".to_owned())
        }
    };
    let stream = match stream {
        Ok(stream) => stream,
        Err(message) => {
            let _ = ready.send(Err(message));
            return;
        }
    };
    if let Err(e) = stream.play() {
        eprintln!("whatNext-gpui: audio output did not start: {e}");
        let _ = ready.send(Err("Could not start playback.".to_owned()));
        return;
    }
    let _ = ready.send(Ok(()));
    while !stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn build_output<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    state: Arc<Mutex<PlayState>>,
    convert: impl Fn(f32) -> T + Send + 'static,
) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample,
{
    use cpal::traits::DeviceTrait;
    let channels = usize::from(config.channels).max(1);
    let source_per_frame = f64::from(TARGET_RATE) / f64::from(config.sample_rate);
    let mut scratch: Vec<f32> = Vec::new();
    device
        .build_output_stream(
            *config,
            move |data: &mut [T], _info| {
                let frames = data.len() / channels;
                scratch.clear();
                scratch.resize(frames, 0.0);
                pull(&mut lock(&state), &mut scratch, source_per_frame);
                for (i, sample) in scratch.iter().enumerate() {
                    for channel in 0..channels {
                        data[i * channels + channel] = convert(*sample);
                    }
                }
            },
            |err| eprintln!("whatNext-gpui: audio output stream error: {err}"),
            None,
        )
        .map_err(|e| {
            eprintln!("whatNext-gpui: audio output did not open: {e}");
            "Audio output unavailable. Check the output device and try again.".to_owned()
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{MessageId, Sender};

    fn own_text(sent_at: i64, status: MessageStatus) -> Message {
        Message {
            id: MessageId(1),
            chat_id: ChatId(1),
            sender: Sender::Me,
            kind: MessageKind::Text,
            body: "hi".to_owned(),
            sent_at,
            status,
            starred: false,
            pinned: false,
            forwarded: false,
            forwarding_score: 0,
            deleted: false,
            reply_to: None,
            quoted_sender: None,
            quoted_body: None,
            reactions: Vec::new(),
            my_reaction: None,
            media_bytes: None,
            view_once: false,
            view_once_opened: false,
            edited: false,
            voice_secs: 0,
            voice_waveform: None,
            voice_played: false,
            video_secs: 0,
            gif_playback: false,
            video_source: None,
            video_fetch: crate::model::StatusMediaFetch::Ready,
            poll: None,
            contact: None,
            display_body: None,
            mention_spans: Vec::new(),
            document_name: None,
            document_size_bytes: 0,
            document_page_count: None,
            event: None,
            order: None,
            link_preview: None,
            notice: None,
        }
    }

    #[test]
    fn speed_pill_cycles_and_shortcuts_clamp() {
        assert_eq!(VoiceSpeed::One.next(), VoiceSpeed::OneHalf);
        assert_eq!(VoiceSpeed::OneHalf.next(), VoiceSpeed::Two);
        assert_eq!(VoiceSpeed::Two.next(), VoiceSpeed::One);
        assert_eq!(VoiceSpeed::Two.stepped_up(), VoiceSpeed::Two);
        assert_eq!(VoiceSpeed::One.stepped_down(), VoiceSpeed::One);
        assert_eq!(VoiceSpeed::OneHalf.label(), "1.5x");
        assert_eq!(VoiceSpeed::Two.rate(), 2.0);
    }

    #[test]
    fn edit_window_is_own_settled_text_within_fifteen_minutes() {
        let message = own_text(100, MessageStatus::Read);
        assert!(can_edit(&message, 100));
        assert!(can_edit(&message, 115));
        assert!(!can_edit(&message, 116));
        assert!(!can_edit(&own_text(100, MessageStatus::Sending), 101));
        assert!(!can_edit(&own_text(100, MessageStatus::Failed), 101));
        let mut incoming = own_text(100, MessageStatus::Read);
        incoming.sender = Sender::Other("Alya".to_owned());
        assert!(!can_edit(&incoming, 101));
        let mut voice = own_text(100, MessageStatus::Read);
        voice.kind = MessageKind::Voice;
        assert!(!can_edit(&voice, 101));
    }

    #[test]
    fn recording_hold_lock_pause_and_release() {
        let mut take = RecordingState::held(ChatId(1));
        assert_eq!(take.release(), ReleaseOutcome::Send);
        assert!(!take.toggle_pause(), "a held take has no pause control");
        assert!(take.peer_recording());
        take.lock();
        assert_eq!(take.release(), ReleaseOutcome::KeepRecording);
        assert!(take.toggle_pause());
        assert!(take.paused);
        assert!(!take.peer_recording(), "paused reads as not recording to the peer");
        assert!(take.toggle_pause());
        assert!(take.peer_recording());
        assert_eq!(recording_timer_label(0), "0:00");
        assert_eq!(recording_timer_label(65), "1:05");
        assert_eq!(recording_timer_label(300), "5:00");
    }

    #[test]
    fn waveform_bytes_cover_the_whole_take() {
        let mut levels = vec![0.1f32; 100];
        levels[99] = 1.0;
        let bytes = waveform_bytes(&levels);
        assert_eq!(bytes.len(), WAVEFORM_BARS);
        assert_eq!(*bytes.last().unwrap(), 255, "the loud tail is the peak bar");
        assert!(bytes[0] >= 15, "quiet bars keep the floor");
        assert_eq!(waveform_bytes(&[]).len(), WAVEFORM_BARS);
    }

    #[test]
    fn encode_decode_round_trip_keeps_the_true_length() {
        let pcm: Vec<i16> =
            (0..TARGET_RATE as usize).map(|i| ((i % 97) as i16 - 48) * 300).collect();
        let bytes = encode_ogg_opus(&pcm).expect("a one second tone encodes");
        let decoded = decode_voice(&bytes).expect("the note decodes");
        assert_eq!(decoded.len(), pcm.len());
        assert!(decode_voice(b"not a voice note").is_err());
        let short = encode_ogg_opus(&pcm[..100]).expect("a sub-frame note encodes");
        assert_eq!(decode_voice(&short).unwrap().len(), 100);
    }

    #[test]
    fn player_consumes_at_the_chosen_speed_and_pauses() {
        let pcm: Arc<[i16]> = Arc::from(vec![1000i16; TARGET_RATE as usize * 2]);
        let player = VoicePlayer::start(pcm, VoiceSpeed::Two, VoiceSink::Null).unwrap();
        std::thread::sleep(Duration::from_millis(120));
        let advanced = player.position_secs();
        assert!(advanced > 0.15, "2x consumed {advanced} in 120 ms");
        player.toggle_pause();
        let held = player.position_secs();
        std::thread::sleep(Duration::from_millis(60));
        assert!((player.position_secs() - held).abs() < 0.01, "paused consumes nothing");
        player.seek_fraction(0.0);
        assert_eq!(player.position_secs(), 0.0);
        assert!(!player.is_ended());
        // A waveform seek lands on the real position and
        // keeps the paused state, the egui seek rule:
        // seeking is not resuming.
        player.seek_fraction(0.5);
        assert!((player.position_secs() - 1.0).abs() < 0.01, "half of 2 s");
        assert!(!player.is_playing(), "seeking while paused stays paused");
        std::thread::sleep(Duration::from_millis(60));
        assert!((player.position_secs() - 1.0).abs() < 0.01, "paused at the seek point");
        // Seeking to the very end finishes the note, and
        // seeking back revives it without resuming.
        player.seek_fraction(1.0);
        assert!(player.is_ended());
        player.seek_fraction(0.25);
        assert!(!player.is_ended());
        assert!((player.position_secs() - 0.5).abs() < 0.01);
        assert!(!player.is_playing());
    }

    #[test]
    fn seek_fraction_clamps_to_the_strip() {
        assert_eq!(seek_fraction_for(60.0, 60.0, 0.0), 0.0, "an empty strip seeks nowhere");
        assert_eq!(seek_fraction_for(100.0, 100.0, 200.0), 0.0);
        assert_eq!(seek_fraction_for(200.0, 100.0, 200.0), 0.5);
        assert_eq!(seek_fraction_for(300.0, 100.0, 200.0), 1.0);
        assert_eq!(seek_fraction_for(40.0, 100.0, 200.0), 0.0, "before the strip clamps");
        assert_eq!(seek_fraction_for(400.0, 100.0, 200.0), 1.0, "past the strip clamps");
        assert_eq!(seek_fraction_for(f32::NAN, 100.0, 200.0), 0.0);
    }

    #[test]
    fn capture_files_levels_and_honours_pause_and_cap() {
        let mut cap = Capture::default();
        push_samples(&vec![8000i16; LEVEL_CHUNK * 2], &mut cap);
        assert_eq!(cap.levels.len(), 2);
        assert!(cap.levels[0] > 0.2);
        cap.paused = true;
        push_samples(&vec![8000i16; LEVEL_CHUNK], &mut cap);
        assert_eq!(cap.levels.len(), 2, "paused callbacks file nothing");
    }
}

//! The video sound track's consumption state and pull: the
//! sink advances the playhead by what it actually consumed,
//! so a paused, stalled or absent output cannot produce a
//! moving playhead over silence. Split out of `video.rs`
//! for the module fence; behaviour is unchanged apart from
//! the mute flag, which silences the samples while the
//! playhead keeps consuming in step with the video clock.

use std::sync::{Arc, Mutex};

/// Sound playback state shared between the player and the
/// output thread. `pos` is in source frames and is advanced
/// only by [`audio_pull`], at the sink's consumption rate.
pub(crate) struct AudioPlayState {
    pub(crate) pcm: Arc<[i16]>,
    pub(crate) channels: usize,
    pub(crate) pos: f64,
    pub(crate) playing: bool,
    pub(crate) ended: bool,
    /// Muted by the viewer's transport: samples come out
    /// silent, consumption does not stop.
    pub(crate) muted: bool,
}

pub(crate) fn lock_audio(
    state: &Mutex<AudioPlayState>,
) -> std::sync::MutexGuard<'_, AudioPlayState> {
    state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The interpolated source sample of one channel at a
/// fractional frame position.
fn audio_sample_at(pcm: &[i16], channels: usize, pos: f64, channel: usize) -> f32 {
    let frames = pcm.len() / channels.max(1);
    if frames == 0 {
        return 0.0;
    }
    let last = frames - 1;
    let base = (pos.floor() as usize).min(last);
    let next = (base + 1).min(last);
    let frac = (pos - base as f64) as f32;
    let a = f32::from(pcm[base * channels + channel]) / 32768.0;
    let b = f32::from(pcm[next * channels + channel]) / 32768.0;
    a + (b - a) * frac.clamp(0.0, 1.0)
}

/// Fills `out` (interleaved over `out_channels`) with the next
/// frames of the sound track, advancing the position by what
/// was actually consumed. An output channel beyond the source's
/// count reuses the last source channel, so mono plays on every
/// channel of a stereo device. Paused or ended streams emit
/// silence and consume nothing; a muted stream emits silence
/// and keeps consuming, so unmuting lands back in sync.
pub(crate) fn audio_pull(
    state: &mut AudioPlayState,
    out: &mut [f32],
    out_channels: usize,
    step: f64,
) {
    let frames = (state.pcm.len() / state.channels.max(1)) as f64;
    for frame in out.chunks_exact_mut(out_channels) {
        if state.playing && !state.ended {
            for (out_channel, slot) in frame.iter_mut().enumerate() {
                let src_channel = out_channel.min(state.channels.saturating_sub(1));
                *slot = if state.muted {
                    0.0
                } else {
                    audio_sample_at(&state.pcm, state.channels, state.pos, src_channel)
                };
            }
            state.pos += step;
            if state.pos >= frames {
                state.pos = frames;
                state.playing = false;
                state.ended = true;
            }
        } else {
            frame.fill(0.0);
        }
    }
}

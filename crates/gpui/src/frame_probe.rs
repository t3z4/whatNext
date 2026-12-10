//! Opt-in frame cadence probe for a real window.
//!
//! Set `WHATNEXT_GPUI_FRAME_PROBE_SECS=<seconds>` and launch the
//! binary in a window: the shell render path calls [`tick`] once
//! per frame, the probe keeps requesting animation frames so the
//! window repaints continuously, and after the requested span it
//! prints `frame_probe_*` lines (frame count, presented cadence,
//! interval percentiles, viewport) and exits the process. The
//! exit is deliberate: this is a measurement harness, not an app
//! feature, and a deterministic stop keeps the numbers tied to
//! the span that was asked for.
//!
//! What the interval measures: render-start to render-start on
//! the main thread, so it covers element build, layout, paint,
//! scene encoding, GPU submission and the wait for the next
//! display tick. It is a presented-cadence number, not a pure
//! GPU execution time, and it says nothing about which adapter
//! painted the window; the host probe (adapter name, `/dev/dri`,
//! driver) has to be recorded beside it before anyone calls a
//! run GPU proof. Without the env var the probe is one cached
//! `None` check per frame and requests nothing.

use std::sync::Mutex;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gpui::Window;

/// Env var that arms the probe, in whole or fractional seconds.
pub const PROBE_ENV: &str = "WHATNEXT_GPUI_FRAME_PROBE_SECS";

/// Intervals that start inside this span after the first frame
/// are warmup (first paint, atlas upload, font load) and stay
/// out of the percentiles.
const WARMUP: Duration = Duration::from_millis(500);

struct Probe {
    span: Duration,
    started: Option<Instant>,
    last: Option<Instant>,
    frames: u64,
    intervals_ms: Vec<f64>,
}

fn probe() -> Option<&'static Mutex<Probe>> {
    static PROBE: OnceLock<Option<Mutex<Probe>>> = OnceLock::new();
    PROBE
        .get_or_init(|| {
            let raw = std::env::var(PROBE_ENV).ok()?;
            let secs: f64 = raw.parse().ok()?;
            if !secs.is_finite() || secs <= 0.0 {
                return None;
            }
            Some(Mutex::new(Probe {
                span: Duration::from_secs_f64(secs),
                started: None,
                last: None,
                frames: 0,
                intervals_ms: Vec::new(),
            }))
        })
        .as_ref()
}

/// Percentile of an ascending-sorted slice, nearest-rank.
fn percentile(sorted_ms: &[f64], pct: f64) -> f64 {
    if sorted_ms.is_empty() {
        return 0.0;
    }
    let rank = (pct / 100.0 * sorted_ms.len() as f64).ceil() as usize;
    sorted_ms[rank.clamp(1, sorted_ms.len()) - 1]
}

/// Summary lines for one finished probe run. Pure so the math
/// is unit-tested without a window.
fn summary(frames: u64, elapsed: Duration, intervals_ms: &[f64], viewport: (f32, f32)) -> String {
    let mut sorted = intervals_ms.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mean = if sorted.is_empty() {
        0.0
    } else {
        sorted.iter().sum::<f64>() / sorted.len() as f64
    };
    let fps = if elapsed.as_secs_f64() > 0.0 {
        frames as f64 / elapsed.as_secs_f64()
    } else {
        0.0
    };
    format!(
        "frame_probe_frames={frames}\n\
         frame_probe_elapsed_s={:.3}\n\
         frame_probe_fps={fps:.2}\n\
         frame_probe_interval_mean_ms={mean:.3}\n\
         frame_probe_interval_median_ms={:.3}\n\
         frame_probe_interval_p95_ms={:.3}\n\
         frame_probe_interval_p99_ms={:.3}\n\
         frame_probe_interval_max_ms={:.3}\n\
         frame_probe_samples={}\n\
         frame_probe_viewport={}x{}",
        elapsed.as_secs_f64(),
        percentile(&sorted, 50.0),
        percentile(&sorted, 95.0),
        percentile(&sorted, 99.0),
        sorted.last().copied().unwrap_or(0.0),
        sorted.len(),
        viewport.0,
        viewport.1,
    )
}

/// One render-path tick. No-op unless the probe env var armed
/// it; when armed it requests the next animation frame, records
/// the cadence, and on span end prints the summary and exits.
pub fn tick(window: &mut Window) {
    let Some(probe) = probe() else { return };
    window.request_animation_frame();
    let now = Instant::now();
    let viewport = window.viewport_size();
    let viewport = (f32::from(viewport.width), f32::from(viewport.height));
    let finished = {
        let mut probe = probe.lock().expect("frame probe lock");
        let started = *probe.started.get_or_insert(now);
        if let Some(last) = probe.last {
            if last.duration_since(started) >= WARMUP {
                probe.intervals_ms.push(now.duration_since(last).as_secs_f64() * 1000.0);
            }
        }
        probe.last = Some(now);
        probe.frames += 1;
        let elapsed = now.duration_since(started);
        (elapsed >= probe.span && probe.frames >= 2)
            .then(|| summary(probe.frames, elapsed, &probe.intervals_ms, viewport))
    };
    if let Some(report) = finished {
        println!("{report}");
        use std::io::Write;
        let _ = std::io::stdout().flush();
        std::process::exit(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentile_uses_nearest_rank() {
        let sorted: Vec<f64> = (1..=100).map(f64::from).collect();
        assert_eq!(percentile(&sorted, 50.0), 50.0);
        assert_eq!(percentile(&sorted, 95.0), 95.0);
        assert_eq!(percentile(&sorted, 99.0), 99.0);
        assert_eq!(percentile(&[], 95.0), 0.0);
    }

    #[test]
    fn summary_reports_cadence_and_percentiles() {
        let report = summary(601, Duration::from_secs(10), &[16.0, 17.0, 33.0], (1280.0, 800.0));
        assert!(report.contains("frame_probe_frames=601"));
        assert!(report.contains("frame_probe_fps=60.10"));
        assert!(report.contains("frame_probe_interval_median_ms=17.000"));
        assert!(report.contains("frame_probe_interval_max_ms=33.000"));
        assert!(report.contains("frame_probe_samples=3"));
        assert!(report.contains("frame_probe_viewport=1280x800"));
    }
}

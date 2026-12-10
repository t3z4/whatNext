//! Pure helpers for the debug inspector (split from debug_ui.rs):
//! dev-protocol paths, bundle file writing, and measured stats.

use eframe::egui;

/// The dev-protocol channel directory in the app data dir.
pub(super) fn dev_protocol_dir() -> std::path::PathBuf {
    backend::data_dir().join("dev-protocol")
}

/// Writes a file owner-only on Unix (state dumps and protocol
/// responses carry session shape; screenshots carry pixels).
pub(super) fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // Owner-only from creation (0600 open mode on Unix), not
    // a chmod after a default-permissions write: the bytes
    // must never sit readable while the write is in flight.
    use std::io::Write as _;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path)?;
    file.write_all(bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// Encodes an egui screenshot as PNG bytes.
pub(super) fn encode_png(image: &egui::ColorImage) -> Option<Vec<u8>> {
    let [width, height] = image.size;
    let mut rgba = Vec::with_capacity(width * height * 4);
    for pixel in &image.pixels {
        rgba.extend_from_slice(&pixel.to_array());
    }
    let mut png = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut png);
    image::ImageEncoder::write_image(
        encoder,
        &rgba,
        width as u32,
        height as u32,
        image::ExtendedColorType::Rgba8,
    )
    .ok()?;
    Some(png)
}

/// FPS (from the mean) and p95 frame time in ms over the ring.
/// Empty ring reads (0, 0): no frames measured yet.
pub(super) fn frame_stats(frames: &[f32]) -> (f32, f32) {
    if frames.is_empty() {
        return (0.0, 0.0);
    }
    let mean = frames.iter().sum::<f32>() / frames.len() as f32;
    let fps = if mean > 0.0 { 1000.0 / mean } else { 0.0 };
    let mut sorted = frames.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = ((sorted.len() as f32 * 0.95).ceil() as usize).saturating_sub(1);
    (fps, sorted[idx.min(sorted.len() - 1)])
}

/// Human bytes for the overlay: B, KiB, MiB, GiB at one decimal.
pub(super) fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Size of a database file plus its `-wal`/`-shm` sidecars.
pub(super) fn file_family_bytes(path: &std::path::Path) -> u64 {
    let mut total = std::fs::metadata(path).map_or(0, |m| m.len());
    for suffix in ["-wal", "-shm"] {
        let side = path.with_file_name(format!(
            "{}{suffix}",
            path.file_name().unwrap_or_default().to_string_lossy()
        ));
        total += std::fs::metadata(side).map_or(0, |m| m.len());
    }
    total
}

/// Resident set size of this process. Linux reads VmRSS from
/// /proc; other platforms report `None` and the overlay shows
/// "n/a" instead of inventing a number.
pub(super) fn resident_bytes() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        parse_vmrss(&status)
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// Parses the VmRSS line (kB) out of /proc/self/status text.
#[cfg(any(target_os = "linux", test))]
pub(super) fn parse_vmrss(status: &str) -> Option<u64> {
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb * 1024);
        }
    }
    None
}

/// Section heading with an honest count: a capped list says
/// how much of the whole it shows instead of looking complete.
pub(super) fn count_heading(title: &str, shown: usize, total: usize) -> String {
    if shown < total {
        format!("{title} (showing {shown} of {total})")
    } else {
        format!("{title} ({total})")
    }
}

/// Trace summary for a sync progress report.
pub(super) fn sync_progress_summary(percent: &Option<u32>) -> String {
    match percent {
        Some(p) => format!("SyncProgress {p}%"),
        None => "SyncProgress".to_owned(),
    }
}

/// Trace summary for media byte/ready/failed events, split
/// from `trace_event` so neither function grows past its fence.
/// Saved-file paths stay out: they carry the local account name
/// and media file names, and redaction cannot mask either.
pub(super) fn trace_media_summary(
    event: &backend::BackendEvent,
) -> Option<(&'static str, String, Option<String>)> {
    use backend::BackendEvent;
    Some(match event {
        BackendEvent::MediaSaved { chat_jid, .. } => {
            ("backend", format!("MediaSaved for {chat_jid} (path redacted)"), None)
        }
        BackendEvent::PhotoBytes { chat_jid, bytes, .. } => {
            ("backend", format!("PhotoBytes for {chat_jid}: {} bytes", bytes.len()), None)
        }
        BackendEvent::PhotoFetchFailed { chat_jid, message, .. } => {
            ("backend", format!("PhotoFetchFailed for {chat_jid}: {message}"), None)
        }
        BackendEvent::VoiceBytes { chat_jid, bytes, .. } => {
            ("backend", format!("VoiceBytes for {chat_jid}: {} bytes", bytes.len()), None)
        }
        BackendEvent::VoiceFetchFailed { chat_jid, message, .. } => {
            ("backend", format!("VoiceFetchFailed for {chat_jid}: {message}"), None)
        }
        BackendEvent::VideoBytes { chat_jid, bytes, .. } => {
            ("backend", format!("VideoBytes for {chat_jid}: {} bytes", bytes.len()), None)
        }
        BackendEvent::VideoReady { chat_jid, .. } => {
            ("backend", format!("VideoReady for {chat_jid} (path redacted)"), None)
        }
        BackendEvent::VideoFetchFailed { chat_jid, message, .. } => {
            ("backend", format!("VideoFetchFailed for {chat_jid}: {message}"), None)
        }
        _ => return None,
    })
}

/// The trace summary for one upserted message: chat and
/// sender by JID only, the body attached for the local
/// inspector (see `trace_event`).
pub(super) fn trace_message_upsert(
    message: &backend::LiveMessage,
) -> (&'static str, String, Option<String>) {
    (
        "message",
        format!(
            "MessageUpsert in {} from {}",
            message.chat_jid,
            message.sender_jid.as_deref().unwrap_or(if message.from_me { "me" } else { "unknown" })
        ),
        Some(message.body.clone()),
    )
}

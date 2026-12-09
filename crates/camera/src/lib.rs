//! Camera capture over Video4Linux2, Media Foundation and AVFoundation.
//!
//! This crate exists because the rest of the workspace forbids
//! unsafe code, and talking to a camera on Linux means ioctls
//! and mmap. The whole unsafe surface lives here, in one small
//! audited crate: open a device, negotiate YUYV, queue mmap
//! buffers, and hand out borrowed frames that requeue themselves
//! on drop. Everything above this crate sees plain safe Rust.
//!
//! The ioctl numbers and struct layouts are the fixed kernel
//! ABI, cross-checked against <linux/videodev2.h> (sizes:
//! capability 104, format 208, requestbuffers 20, buffer 88)
//! and pinned by the layout test in tests.rs (the v4l2
//! module's test file).
//! The `v4l` crate is deliberately not used: its sys crate runs
//! bindgen at build time and would require libclang on every
//! build host, release builds included.
//!
//! Windows has no Video4Linux2, so it runs a Media Foundation
//! backend behind the same public API instead: devices are
//! enumerated with MFEnumDeviceSources, frames arrive through
//! the async source reader's callback into a one-slot queue,
//! and the reader's video processing stays enabled, so cameras
//! that natively offer only NV12 or MJPEG are converted to YUYV
//! by Media Foundation itself. macOS runs AVFoundation (macos.rs).

// The platform seam (MODULES.md, "Platform seam"): one
// module per platform behind the public API above the
// seam, selected here and nowhere else. Linux is
// Video4Linux2 (v4l2.rs), Windows is Media Foundation
// (windows.rs), macOS is AVFoundation (macos.rs), and
// every other platform gets the deliberate no-op
// (noop.rs), whose open_first answers the no-camera
// sentence. A new platform is a new module file plus
// one declaration here, never a cfg branch inside a
// shared file.
#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
mod noop;
#[cfg(target_os = "linux")]
mod v4l2;
#[cfg(target_os = "windows")]
mod windows;

/// The outcome of one [`Camera::next_frame`] wait.
pub enum FrameOutcome<'a> {
    /// A frame is ready; it requeues when dropped.
    Frame(Frame<'a>),
    /// No frame arrived within the timeout.
    Timeout,
    /// The device errored.
    Failed,
}

/// One captured frame: a borrowed view of the driver's mmap
/// buffer, valid until the frame is dropped (which hands the
/// buffer back to the driver).
pub struct Frame<'a> {
    camera: &'a mut Camera,
    index: u32,
    data: &'a [u8],
}

impl Frame<'_> {
    /// The frame's YUYV bytes (two bytes per pixel).
    #[must_use]
    pub fn data(&self) -> &[u8] {
        self.data
    }
}

impl Drop for Frame<'_> {
    fn drop(&mut self) {
        // Best effort: a failed requeue loses one buffer from
        // the rotation, it must not panic during teardown.
        let _ = self.camera.queue(self.index);
    }
}

/// One open camera: the negotiated frame shape and the
/// platform capture state (fd and mmap'd buffers on Linux,
/// Media Foundation objects on Windows, AVFoundation on macOS).
pub struct Camera {
    #[cfg(target_os = "linux")]
    fd: libc::c_int,
    width: u32,
    height: u32,
    #[cfg(target_os = "linux")]
    buffers: Vec<(*mut libc::c_void, usize)>,
    #[cfg(target_os = "windows")]
    win: windows::WinState,
    #[cfg(target_os = "macos")]
    backend: macos::Backend,
}

// SAFETY: the fd and buffers are only ever touched through &mut self
// (next_frame borrows exclusively, open/drop are exclusive), so moving
// the camera between threads cannot race. The capture thread owns it.
unsafe impl Send for Camera {}

impl Camera {
    /// The negotiated frame width.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// The negotiated frame height.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }
}

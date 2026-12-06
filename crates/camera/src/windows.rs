//! The Windows camera backend: Media Foundation behind
//! the crate's public contract (see lib.rs). One module
//! per platform is the platform seam rule (MODULES.md):
//! this file owns the async source reader, its callback,
//! and the COM and Media Foundation setup and teardown;
//! no other platform's code compiles here, and no cfg
//! branches remain inside it.

use std::time::Duration;

use crate::{Camera, Frame, FrameOutcome};

/// Shared state between the capture thread (which owns the Camera
/// and waits in next_frame) and the Media Foundation worker threads
/// (which run the source reader callback). One frame slot, newest
/// wins: a slow consumer drops stale frames instead of building
/// latency, matching the call pipeline's shallow-channel design.
struct Shared {
    slot: std::sync::Mutex<Slot>,
    ready: std::sync::Condvar,
    /// Set once by open_first; the callback re-issues ReadSample
    /// on it after every sample. A mutex, not a OnceLock, so a
    /// failed open can clear it: reader -> callback -> Shared ->
    /// reader is otherwise a self-sustaining cycle.
    reader: std::sync::Mutex<Option<ReaderSlot>>,
}

#[derive(Default)]
struct Slot {
    latest: Option<Vec<u8>>,
    failed: bool,
    closed: bool,
}

/// An IMFSourceReader handle shared with the async callback.
///
/// SAFETY: re-issuing ReadSample from inside OnReadSample is the
/// documented async source reader pattern, and IMFSourceReader is
/// a free-threaded Media Foundation object; the windows crate does
/// not mark the interface Send or Sync, so the assertion lives here
/// with its reason, the same style as the Send note on Camera.
struct ReaderSlot(windows::Win32::Media::MediaFoundation::IMFSourceReader);

unsafe impl Send for ReaderSlot {}
unsafe impl Sync for ReaderSlot {}

/// Everything the Windows backend owns besides the negotiated
/// size: the shared frame slot, the frame currently handed out,
/// and the COM objects, kept alive for the camera's whole life.
pub(crate) struct WinState {
    shared: std::sync::Arc<Shared>,
    scratch: Vec<u8>,
    reader: Option<windows::Win32::Media::MediaFoundation::IMFSourceReader>,
    source: Option<windows::Win32::Media::MediaFoundation::IMFMediaSource>,
    #[allow(dead_code)]
    callback: Option<windows::Win32::Media::MediaFoundation::IMFSourceReaderCallback>,
    com_initialized: bool,
    mf_started: bool,
}

/// The async source reader callback. Media Foundation calls
/// OnReadSample on its own worker threads whenever a requested
/// sample lands; the callback copies the frame into the shared
/// slot and immediately asks for the next one, so exactly one
/// ReadSample is ever outstanding.
#[windows::core::implement(windows::Win32::Media::MediaFoundation::IMFSourceReaderCallback)]
struct FrameCallback {
    shared: std::sync::Arc<Shared>,
}

impl windows::Win32::Media::MediaFoundation::IMFSourceReaderCallback_Impl for FrameCallback_Impl {
    fn OnReadSample(
        &self,
        status: windows::core::HRESULT,
        _stream_index: u32,
        stream_flags: u32,
        _timestamp: i64,
        sample: windows::core::Ref<'_, windows::Win32::Media::MediaFoundation::IMFSample>,
    ) -> windows::core::Result<()> {
        use windows::Win32::Media::MediaFoundation::{
            MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED, MF_SOURCE_READERF_ENDOFSTREAM,
            MF_SOURCE_READERF_ERROR, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
        };
        // A mid-stream media type change is a failure, not a
        // renegotiation: dimensions are negotiated once at open.
        let failed = status.is_err()
            || stream_flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0
            || stream_flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0
            || stream_flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0;
        if failed {
            if let Ok(mut slot) = self.shared.slot.lock() {
                slot.failed = true;
            }
            self.shared.ready.notify_all();
            return Ok(());
        }
        if let Some(sample) = sample.as_ref() {
            // SAFETY: the sample is the one Media Foundation just
            // delivered to this callback; converting it to a
            // contiguous buffer and copying out of its locked
            // memory happens entirely before the lock is released.
            let bytes = unsafe {
                sample.ConvertToContiguousBuffer().and_then(|buffer| {
                    let mut ptr: *mut u8 = std::ptr::null_mut();
                    let mut len = 0u32;
                    buffer.Lock(&mut ptr, None, Some(&mut len))?;
                    let data = if ptr.is_null() || len == 0 {
                        Vec::new()
                    } else {
                        std::slice::from_raw_parts(ptr, len as usize).to_vec()
                    };
                    let _ = buffer.Unlock();
                    Ok(data)
                })
            };
            match bytes {
                Ok(data) => {
                    if !data.is_empty() {
                        if let Ok(mut slot) = self.shared.slot.lock() {
                            if !slot.closed {
                                slot.latest = Some(data);
                            }
                        }
                        self.shared.ready.notify_all();
                    }
                }
                Err(_) => {
                    // A delivered sample whose bytes cannot be
                    // extracted is a dead capture, not a gap:
                    // record it like the async error path above.
                    if let Ok(mut slot) = self.shared.slot.lock() {
                        slot.failed = true;
                    }
                    self.shared.ready.notify_all();
                    return Ok(());
                }
            }
        }
        // Ask for the next sample unless teardown has begun.
        let closed = self.shared.slot.lock().map(|slot| slot.closed).unwrap_or(true);
        if !closed {
            // SAFETY: one outstanding ReadSample at a time is
            // the async reader's contract; only this callback re-issues it.
            let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
            let sync_failed = self
                .shared
                .reader
                .lock()
                .map(|guard| {
                    guard.as_ref().is_some_and(|reader| unsafe {
                        reader.0.ReadSample(stream, 0, None, None, None, None).is_err()
                    })
                })
                .unwrap_or(false);
            if sync_failed {
                // A synchronous failure means no further callback
                // arrives, so record it like the async error path
                // above; else next_frame times out forever.
                if let Ok(mut slot) = self.shared.slot.lock() {
                    slot.failed = true;
                }
                self.shared.ready.notify_all();
            }
        }
        Ok(())
    }

    fn OnFlush(&self, _stream_index: u32) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnEvent(
        &self,
        _stream_index: u32,
        _event: windows::core::Ref<'_, windows::Win32::Media::MediaFoundation::IMFMediaEvent>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
}

const NO_CAMERA: &str = "No camera found on this machine.";
const WOULD_NOT_OPEN: &str = "The camera would not open, or its format is not supported.";

/// Undoes open_first's MFStartup (and flagged CoInitializeEx);
/// only for exits after it succeeded. SAFETY: nothing MF lives there.
fn mf_teardown(com_initialized: bool) {
    use windows::Win32::Media::MediaFoundation::MFShutdown;
    unsafe {
        let _ = MFShutdown();
        if com_initialized {
            windows::Win32::System::Com::CoUninitialize();
        }
    }
}

/// The Media Foundation implementation (Windows). Same public
/// API and same error sentences as the Video4Linux2 path.
impl Camera {
    /// Enumerates Media Foundation video capture devices in
    /// order and returns the first one that opens and accepts
    /// YUYV output at (or near) the asked size; the source
    /// reader's advanced video processing is enabled, so cameras
    /// that natively offer only NV12 or MJPEG are converted to
    /// YUYV by its video processor instead of being refused
    /// (the basic attribute documents only YUV-to-RGB32).
    ///
    /// # Errors
    /// A user-readable sentence: no capture device answered, or
    /// every answering device refused to open or to produce YUYV.
    /// Permission-denied (Windows camera privacy) lands in the
    /// second sentence, like an open refusal on Linux.
    pub fn open_first(width: u32, height: u32) -> Result<Self, String> {
        use windows::Win32::Media::MediaFoundation::*;
        use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_MULTITHREADED};

        // COM and Media Foundation live on this thread, which in
        // the caller is the dedicated capture thread that owns the
        // camera for its whole life. MTA: the async reader delivers
        // callbacks on MF worker threads and this thread never
        // pumps messages.
        // SAFETY: plain COM/MF process initialization on the
        // calling thread; the booleans record exactly what this
        // call started so teardown undoes only its own work.
        let com_initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        // SAFETY: as above; MFStartup pairs with the MFShutdown in
        // teardown and in the failure exits below.
        let mf_started = unsafe { MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) }.is_ok();
        if !mf_started {
            if com_initialized {
                // SAFETY: pairs with the CoInitializeEx above.
                unsafe { windows::Win32::System::Com::CoUninitialize() };
            }
            return Err(WOULD_NOT_OPEN.to_owned());
        }
        // Enumerate capture devices.
        // SAFETY: MFEnumDeviceSources fills an array of
        // IMFActivate pointers and a count; the array is freed
        // with CoTaskMemFree after the devices are taken out of
        // it, each element moved out exactly once, so the vector
        // owns the caller's one reference per device.
        let devices: Vec<IMFActivate> = unsafe {
            let mut attrs: Option<IMFAttributes> = None;
            if MFCreateAttributes(&mut attrs, 1).is_err() {
                mf_teardown(com_initialized);
                return Err(WOULD_NOT_OPEN.to_owned());
            }
            let Some(attrs) = attrs else {
                mf_teardown(com_initialized);
                return Err(WOULD_NOT_OPEN.to_owned());
            };
            if attrs
                .SetGUID(
                    &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
                    &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
                )
                .is_err()
            {
                mf_teardown(com_initialized);
                return Err(WOULD_NOT_OPEN.to_owned());
            }
            let mut raw: *mut Option<IMFActivate> = std::ptr::null_mut();
            let mut count = 0u32;
            if MFEnumDeviceSources(&attrs, &mut raw, &mut count).is_err() {
                mf_teardown(com_initialized);
                return Err(WOULD_NOT_OPEN.to_owned());
            }
            let mut found = Vec::new();
            if !raw.is_null() {
                for item in std::slice::from_raw_parts_mut(raw, count as usize) {
                    if let Some(device) = item.take() {
                        found.push(device);
                    }
                }
                CoTaskMemFree(Some(raw.cast()));
            }
            found
        };
        Self::open_from_devices(devices, width, height, com_initialized)
    }

    /// The device half of open_first, split out so tests can
    /// inject the enumeration: an empty list answers the
    /// no-camera sentence on any host, every open failure the
    /// would-not-open sentence. COM and MF are already started
    /// by the caller; exits tear them down, success defers to Drop.
    fn open_from_devices(
        devices: Vec<windows::Win32::Media::MediaFoundation::IMFActivate>,
        width: u32,
        height: u32,
        com_initialized: bool,
    ) -> Result<Self, String> {
        if devices.is_empty() {
            mf_teardown(com_initialized);
            return Err(NO_CAMERA.to_owned());
        }
        for device in devices {
            match Self::open_device(device, width, height, com_initialized) {
                Ok(camera) => return Ok(camera),
                Err(()) => continue,
            }
        }
        mf_teardown(com_initialized);
        Err(WOULD_NOT_OPEN.to_owned())
    }

    /// Activates one enumerated device, builds the async source
    /// reader, and negotiates YUYV output. Any failure is a plain
    /// Err; the caller tries the next device. On failure the media
    /// source is shut down before returning.
    fn open_device(
        device: windows::Win32::Media::MediaFoundation::IMFActivate,
        want_w: u32,
        want_h: u32,
        com_initialized: bool,
    ) -> Result<Self, ()> {
        use windows::Win32::Media::MediaFoundation::*;

        // SAFETY: the activate object came from
        // MFEnumDeviceSources in open_first and is consumed here.
        let source: IMFMediaSource = unsafe { device.ActivateObject() }.map_err(|_| ())?;

        let shared = std::sync::Arc::new(Shared {
            slot: std::sync::Mutex::new(Slot::default()),
            ready: std::sync::Condvar::new(),
            reader: std::sync::Mutex::new(None),
        });
        let callback: IMFSourceReaderCallback = FrameCallback { shared: shared.clone() }.into();

        // SAFETY: attribute stores are plain COM objects; every
        // call's HRESULT is checked, and on any error the source
        // is shut down before the Err return.
        let reader = unsafe {
            let mut attrs: Option<IMFAttributes> = None;
            let built = (|| -> windows::core::Result<IMFSourceReader> {
                MFCreateAttributes(&mut attrs, 2)?;
                let attrs = attrs
                    .as_ref()
                    .ok_or(windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
                attrs.SetUnknown(&MF_SOURCE_READER_ASYNC_CALLBACK, &callback)?;
                attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
                MFCreateSourceReaderFromMediaSource(&source, attrs)
            })();
            match built {
                Ok(reader) => reader,
                Err(_) => {
                    let _ = source.Shutdown();
                    return Err(());
                }
            }
        };

        // Negotiate YUYV at the asked size; if the exact size is
        // refused, retry with the subtype alone (the V4L2 path
        // likewise accepts the driver's adjusted size, but never
        // a substituted format). If both fail the device is
        // rejected: proceeding would use the reader's default
        // type, not necessarily YUYV.
        // SAFETY: media type objects are plain COM objects; the
        // subtype is always set to YUY2 by this code, so a success
        // means YUYV output by construction, whatever the camera
        // natively produces.
        let negotiated = unsafe {
            let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
            let make_type = |with_size: bool| -> windows::core::Result<IMFMediaType> {
                let mtype: IMFMediaType = MFCreateMediaType()?;
                mtype.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                mtype.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_YUY2)?;
                if with_size {
                    mtype.SetUINT64(
                        &MF_MT_FRAME_SIZE,
                        (u64::from(want_w) << 32) | u64::from(want_h),
                    )?;
                }
                Ok(mtype)
            };
            let exact =
                make_type(true).and_then(|mtype| reader.SetCurrentMediaType(stream, None, &mtype));
            if exact.is_err() {
                let fallback = make_type(false)
                    .and_then(|mtype| reader.SetCurrentMediaType(stream, None, &mtype));
                if fallback.is_err() {
                    // Failure exit of open_device (this block is
                    // inside its unsafe scope): reject the device.
                    let _ = source.Shutdown();
                    return Err(());
                }
            }
            reader.GetCurrentMediaType(stream).and_then(|mtype| mtype.GetUINT64(&MF_MT_FRAME_SIZE))
        };
        let (width, height) = match negotiated {
            Ok(packed) => ((packed >> 32) as u32, packed as u32),
            Err(_) => {
                // SAFETY: failure exit; the reader holds the only
                // other reference to the source.
                unsafe {
                    let _ = source.Shutdown();
                }
                return Err(());
            }
        };
        if width == 0 || height == 0 || width % 2 != 0 || height % 2 != 0 {
            // SAFETY: as above.
            unsafe {
                let _ = source.Shutdown();
            }
            return Err(());
        }

        if shared.reader.lock().map(|mut slot| *slot = Some(ReaderSlot(reader.clone()))).is_err() {
            Self::shutdown_attempt(&shared, &source);
            return Err(());
        }
        // Kick off the first read; the callback re-issues it from
        // here on.
        // SAFETY: the reader is fully configured and the callback
        // is registered; this is the one ReadSample issued outside
        // the callback.
        unsafe {
            if reader
                .ReadSample(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, 0, None, None, None, None)
                .is_err()
            {
                Self::shutdown_attempt(&shared, &source);
                return Err(());
            }
        }
        // A submitted ReadSample is not a working camera yet: if
        // the first completion is an error, or no frame lands in
        // the budget, this device is rejected like the open
        // failures above and the caller tries the next one.
        if Self::wait_first_frame(&shared).is_err() {
            Self::shutdown_attempt(&shared, &source);
            return Err(());
        }

        Ok(Self {
            width,
            height,
            win: WinState {
                shared,
                scratch: Vec::new(),
                reader: Some(reader),
                source: Some(source),
                callback: Some(callback),
                com_initialized,
                mf_started: true,
            },
        })
    }

    /// Tears down a failed open attempt (the cycle note is on Shared).
    fn shutdown_attempt(
        shared: &Shared,
        source: &windows::Win32::Media::MediaFoundation::IMFMediaSource,
    ) {
        if let Ok(mut slot) = shared.reader.lock() {
            *slot = None;
        }
        // SAFETY: failure exit of open_device; the reader holds
        // the only other reference to the source.
        unsafe {
            let _ = source.Shutdown();
        }
    }

    /// Waits for the first frame (or a failure) after the first
    /// ReadSample, up to a short per-device budget: the caller
    /// allows the whole device search about three seconds.
    fn wait_first_frame(shared: &Shared) -> Result<(), ()> {
        let deadline = std::time::Instant::now() + Duration::from_millis(750);
        let mut slot = shared.slot.lock().map_err(|_| ())?;
        loop {
            if slot.failed {
                return Err(());
            }
            if slot.latest.is_some() {
                return Ok(());
            }
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                return Err(());
            }
            // A timeout wakeup re-enters the loop; the spent deadline ends it.
            let (guard, _) = shared.ready.wait_timeout(slot, remaining).map_err(|_| ())?;
            slot = guard;
        }
    }

    /// There is no capture buffer to requeue; frames are owned
    /// copies by the time they are handed out.
    pub(crate) fn queue(&self, _index: u32) -> Result<(), ()> {
        Ok(())
    }

    /// Waits up to `timeout` for the callback to deliver a frame.
    /// The returned frame borrows the camera; dropping it is a
    /// no-op beyond releasing the borrow.
    pub fn next_frame(&mut self, timeout: Duration) -> FrameOutcome<'_> {
        let shared = self.win.shared.clone();
        let frame = {
            let mut slot = shared.slot.lock().unwrap_or_else(|p| p.into_inner());
            // Cap the wait so an extreme timeout cannot overflow
            // the Instant addition; a queued frame still wins,
            // as the loop re-checks the slot before the deadline.
            let deadline = std::time::Instant::now() + timeout.min(Duration::from_secs(86_400));
            loop {
                if slot.failed {
                    return FrameOutcome::Failed;
                }
                if let Some(frame) = slot.latest.take() {
                    break frame;
                }
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                if remaining.is_zero() {
                    return FrameOutcome::Timeout;
                }
                let (guard, outcome) =
                    shared.ready.wait_timeout(slot, remaining).unwrap_or_else(|p| p.into_inner());
                slot = guard;
                if outcome.timed_out() && slot.latest.is_none() && !slot.failed {
                    return FrameOutcome::Timeout;
                }
            }
        };
        self.win.scratch = frame;
        // SAFETY: the scratch buffer holds exactly one delivered
        // frame and is not touched again until the Frame is
        // dropped: the Frame carries the &mut borrow of the
        // camera, so no second next_frame (or any other access)
        // can intervene, the same argument as the V4L2 mmap slice.
        let data = unsafe {
            std::slice::from_raw_parts(self.win.scratch.as_ptr(), self.win.scratch.len())
        };
        FrameOutcome::Frame(Frame { camera: self, index: 0, data })
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        use windows::Win32::Media::MediaFoundation::MFShutdown;
        // Stop the callback first, then shut the source down
        // (which ends async delivery), then MF and COM. All best
        // effort: teardown must not panic.
        if let Ok(mut slot) = self.win.shared.slot.lock() {
            slot.closed = true;
        }
        self.win.shared.ready.notify_all();
        // Break the reader -> callback -> Shared -> reader cycle
        // before the COM teardown below (see Shared).
        if let Ok(mut slot) = self.win.shared.reader.lock() {
            *slot = None;
        }
        if let Some(source) = &self.win.source {
            // SAFETY: the source is owned by this camera and is
            // not used after this call.
            unsafe {
                let _ = source.Shutdown();
            }
        }
        self.win.reader = None;
        self.win.source = None;
        self.win.callback = None;
        if self.win.mf_started {
            // SAFETY: pairs with the MFStartup in open_first,
            // which ran on this same thread (the camera never
            // leaves its capture thread).
            unsafe {
                let _ = MFShutdown();
            }
        }
        if self.win.com_initialized {
            // SAFETY: pairs with the CoInitializeEx in open_first,
            // on this same thread.
            unsafe {
                windows::Win32::System::Com::CoUninitialize();
            }
        }
    }
}

#[cfg(test)]
#[path = "windows_tests.rs"]
mod windows_tests;

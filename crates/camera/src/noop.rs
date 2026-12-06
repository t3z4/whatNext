//! The camera backend for platforms with no backend: a
//! deliberate sibling of the per-platform modules (see
//! lib.rs), not a fallback inside one of them. There is
//! no camera on these platforms as far as this crate is
//! concerned: open_first answers the same no-camera
//! sentence the real backends use, so callers word the
//! failure exactly like a machine with no device.

use std::time::Duration;

use crate::{Camera, FrameOutcome};

impl Camera {
    /// No platform backend exists here, so no device can
    /// ever answer: the no-camera sentence, on every call.
    ///
    /// # Errors
    /// Always the no-camera sentence.
    pub fn open_first(_width: u32, _height: u32) -> Result<Self, String> {
        Err("No camera found on this machine.".to_owned())
    }

    /// Unreachable in practice (open_first never returns
    /// a camera here); present so the public API compiles
    /// whole on this platform. Answers Failed, like a
    /// device that errored.
    pub fn next_frame(&mut self, _timeout: Duration) -> FrameOutcome<'_> {
        FrameOutcome::Failed
    }

    /// There is no capture buffer to requeue; present so
    /// Frame's Drop has the same call to make on every
    /// platform.
    pub(crate) fn queue(&self, _index: u32) -> Result<(), ()> {
        Ok(())
    }
}

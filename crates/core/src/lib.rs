//! whatNext core, pure logic for the whatNext desktop client.
//!
//! This crate intentionally knows nothing about windows or drawing.
//! It owns:
//!
//! - [`model`], chats, messages, contacts and the demo dataset.
//! - [`theme`], semantic theme tokens generated from one seed color.
//! - [`filter`], chat-list filtering and searching.
//! - [`credentials`], [`update`], [`crash`], [`debug`], [`error_report`], [`rich`],
//!   credential storage, self-update checks, crash reports, debug
//!   bundles and rich-text parsing.
//! - [`error_text`], the humanized backend-error table both shells
//!   translate by key.
//! - [`net`], the shared public-address validation every remote
//!   fetch (GIF media) runs before connecting.
//!
//! Everything here is unit-tested without a GUI. The application crate
//! (the `app` crate) is a thin shell that draws what this crate describes.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod bidi;
pub mod countries;
pub mod crash;
pub mod credentials;
pub mod debug;
pub mod error_report;
pub mod error_text;
pub mod filter;
pub mod lockcode;
pub mod model;
pub mod net;
pub mod rich;
pub mod theme;
pub mod update;

/// Current unix time in seconds, clamped to the `i64` range
/// report timestamps use. A clock set before the epoch reads
/// as 0 rather than failing report capture. Shared by the
/// crash and error report modules so their timestamps follow
/// one rule.
pub(crate) fn unix_now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod props_tests;

#[cfg(test)]
mod debug_level_tests;

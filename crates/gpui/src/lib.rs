//! whatNext GPUI application library.
//!
//! The native WhatsApp interface rewritten on GPUI, surface by
//! surface, behind the same backend and store contracts as the egui
//! app. The binary in `main.rs` is a thin entry point over this
//! library so every surface module stays unit testable without a
//! window. Parity state and the batch log live in `PARITY.md` at the
//! crate root; module rules live in `ARCHITECTURE.md`.

// Dead code warnings stand for every module but one: the
// headless shot renderer in `shots` only compiles its capture
// path under the `headless-shots` feature, so that module
// alone carries the allowance while the feature is off.

pub mod a11y;
pub mod app_lock;
pub mod asset_cache;
pub mod avatar;
pub mod backend;
pub mod business;
pub mod calls;
pub mod channels;
pub mod chat_list;
pub mod communities;
pub mod composer;
pub mod composer_view;
pub mod connect;
pub mod conversation;
pub mod desktop;
pub mod diagnostics;
pub mod emoji_font;
pub mod frame_probe;
pub mod harness;
pub mod i18n;
pub mod icons;
mod icons_data;
pub mod info_dock;
pub(crate) mod latex;
pub mod live;
pub mod media;
pub mod model;
pub mod msginfo;
pub mod msgmenu;
pub mod new_chat;
pub mod photo_editor;
pub mod platform;
pub mod primitives;
pub(crate) mod rich_text;
pub mod rowmenu;
pub mod search;
pub mod settings_deep;
pub mod shell;
#[cfg_attr(not(feature = "headless-shots"), allow(dead_code))]
pub mod shots;
pub mod status;
pub mod storage;
pub mod surfaces;
pub mod theme;
pub mod update;
pub mod video_stage;
pub mod r#virtual;
pub mod voice;

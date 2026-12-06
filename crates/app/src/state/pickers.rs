//! Update and media picker state.

use super::*;

/// Self-update state (see update.rs): the phase, the release on offer, worker results and check bookkeeping.
pub(crate) struct UpdateState {
    /// Self-update: what the updater is doing (see update.rs).
    pub(crate) phase: crate::update::UpdatePhase,
    /// Self-update: the newer release on offer, if any.
    pub(crate) release: Option<core::update::ReleaseInfo>,
    /// Self-update: in-flight worker results.
    pub(crate) rx: Option<std::sync::mpsc::Receiver<crate::update::UpdateMsg>>,
    /// Self-update: last check time (Unix seconds), persisted; the
    /// silent startup check runs at most once a day.
    pub(crate) last_check: u64,
    /// Self-update: whether the silent once-a-day check runs at
    /// all, persisted; the user's opt-out from Settings > About.
    /// Manual checks are unaffected. Default on.
    pub(crate) auto_check: bool,
    /// Self-update: whether the running check was user-triggered
    /// (manual checks surface their failures, silent ones do not).
    pub(crate) manual: bool,
    /// Self-update: the once-per-startup silent check has run.
    pub(crate) startup_done: bool,
    /// Self-update: path to restart into after a successful swap.
    pub(crate) target: Option<std::path::PathBuf>,
}

/// Media picker state: the emoji and sticker panel, its drafts and results, decoded textures and in-flight workers.
pub(crate) struct PickerState {
    /// Media picker panel open (Emoji/Stickers).
    pub(crate) open: bool,
    /// Active picker tab id ("emoji" or a native feature tab id).
    pub(crate) tab: String,
    /// The emoji picker's search text.
    pub(crate) emoji_search: String,
    /// Recently used emoji, newest first, persisted; drives the
    /// picker's Recent strip.
    pub(crate) emoji_recents: Vec<String>,
    /// Sticker packs on disk (refreshed when the picker opens).
    pub(crate) sticker_packs: Vec<stickers::Pack>,
    /// New-pack name draft (Stickers tab).
    pub(crate) sticker_new_pack: String,
    /// New text-sticker draft (Stickers tab).
    pub(crate) sticker_new_text: String,
    /// Decoded sticker PNG textures, keyed by file path. Bounded
    /// (see `extras::TextureCache`).
    pub(crate) sticker_textures: crate::extras::TextureCache<std::path::PathBuf>,
    /// Sticker files whose preview decode failed, remembered
    /// against the file's stamp so a bad file is attempted once,
    /// not once per repaint, and a replaced file is retried.
    pub(crate) sticker_failures: crate::extras::StickerFailureCache,
    /// Sticker paths a preview worker is currently decoding.
    pub(crate) sticker_pending: std::collections::HashSet<std::path::PathBuf>,
    /// Shared sender handed to sticker preview workers.
    pub(crate) sticker_tx: Option<std::sync::mpsc::Sender<crate::extras::StickerPreviewMsg>>,
    /// In-flight sticker preview worker results.
    pub(crate) sticker_rx: Option<std::sync::mpsc::Receiver<crate::extras::StickerPreviewMsg>>,
    /// The archive's sticker references by filehash, as the
    /// store's scan returns them (newest first), resolved
    /// lazily on the first stickers-tab draw that needs them
    /// and refreshed each time the picker opens: the lookup
    /// that turns a synced favorite or recent filehash into
    /// the reference its bytes can be fetched with, and the
    /// order the Recents section derives from. `None` until
    /// first resolved.
    pub(crate) synced_sticker_refs: Option<Vec<(String, backend::StickerRef, i64)>>,
    /// Fetched bytes of synced stickers, by filehash: a tile
    /// with bytes can be sent at once, and the bytes are what
    /// its texture decodes from.
    pub(crate) synced_sticker_bytes: std::collections::HashMap<String, Vec<u8>>,
    /// Decoded synced-sticker textures, by filehash. Bounded
    /// (see `extras::TextureCache`).
    pub(crate) synced_sticker_textures: crate::extras::TextureCache<String>,
    /// Filehashes a by-reference fetch is in flight for, so a
    /// tile asks once, not once per repaint.
    pub(crate) synced_sticker_fetching: std::collections::HashSet<String>,
    /// Filehashes whose by-reference fetch failed: their tiles
    /// rest on the placeholder instead of retrying every
    /// repaint.
    pub(crate) synced_sticker_failed: std::collections::HashSet<String>,
}

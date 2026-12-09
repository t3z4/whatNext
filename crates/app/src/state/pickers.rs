//! Update and media picker state.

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
    /// Self-update: the update dialog is open (rail button, or a
    /// QA rig seed).
    pub(crate) dialog_open: bool,
    /// Self-update: the running download's progress counters,
    /// shared with the download worker; the dialog's bar reads
    /// them, About and the rail need only the phase.
    pub(crate) progress: Option<std::sync::Arc<crate::update::UpdateProgress>>,
    /// Self-update: when the running worker started. The
    /// poll watchdog abandons a check that outlives its
    /// deadline, so no worker state can strand the UI.
    pub(crate) worker_started: Option<std::time::Instant>,
    /// Self-update: the exact busy-toast text the download
    /// last raised, so the poll can refresh its percent
    /// only while that toast still stands and never
    /// clobber a notice another action raised since.
    pub(crate) download_toast: Option<String>,
}

/// Media picker state: the emoji and sticker panel, its drafts and results, decoded textures and in-flight workers.
pub(crate) struct PickerState {
    /// Media picker panel open (Emoji/Stickers).
    pub(crate) open: bool,
    /// Active picker tab id ("emoji" or a native feature tab id).
    pub(crate) tab: String,
    /// The emoji picker's search text.
    pub(crate) emoji_search: String,
    /// The sticker picker's search text: filters local packs
    /// by pack name and sticker file name.
    pub(crate) sticker_search: String,
    /// Selected emoji skin tone: 0 for the default
    /// presentation, 1 to 5 for the Fitzpatrick modifiers.
    pub(crate) emoji_skin_tone: u8,
    /// Category the emoji grid should scroll to on its next
    /// draw, set by the category rail and consumed by the
    /// grid.
    pub(crate) emoji_category_jump: Option<usize>,
    /// Recently used emoji, newest first, persisted; drives the
    /// picker's Recent strip.
    pub(crate) emoji_recents: Vec<String>,
    /// Sticker packs on disk (refreshed when the picker opens).
    pub(crate) sticker_packs: Vec<stickers::Pack>,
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
    /// The sticker pack view, when open: the surface a sticker
    /// bubble click (or a picker pack header click) opens.
    pub(crate) sticker_pack_view: Option<StickerPackView>,
    /// QA hook (--sticker-pack): open the pack view on the
    /// first local pack once the packs are read (screenshots).
    /// Consumed by the pack view's first draw.
    pub(crate) sticker_pack_arg: bool,
}

/// One open sticker pack view: a snapshot of the pack it shows,
/// taken when the view opened, so the draw path never lists
/// packs or touches the disk per frame. The snapshot carries
/// only data the app actually holds: a local pack's name and
/// its sticker files (`stickers::Pack`), plus, for a view
/// opened from a sticker bubble, that message's id and, on the
/// live path, its filehash and synced-favorite membership.
/// A received sticker carries no pack name or publisher in
/// this client's data model (the wire translation keeps only
/// its re-download reference), so a bubble whose sticker is in
/// no local pack opens with `pack_name: None`: the view then
/// shows the sticker itself and its favorite state, and no
/// pack header or grid is invented for it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StickerPackView {
    /// The local pack's display name, when the sticker (or the
    /// picker header that opened the view) belongs to one.
    pub(crate) pack_name: Option<String>,
    /// The local pack's directory, when known: the identity a
    /// grid tile's send reads its file through.
    pub(crate) pack_dir: Option<std::path::PathBuf>,
    /// The pack's sticker files, in pack order. Empty when the
    /// view was opened from a sticker in no local pack.
    pub(crate) stickers: Vec<std::path::PathBuf>,
    /// The sticker file to highlight in the grid: the tapped
    /// sticker, when it was matched to a pack file.
    pub(crate) highlight: Option<std::path::PathBuf>,
    /// The message the view was opened from, when it came from
    /// a bubble click; its decoded texture is the view's large
    /// preview. `None` for a view opened from a picker header.
    pub(crate) message_id: Option<u64>,
    /// The opened sticker's sync filehash (live path only):
    /// the identity the synced favorite set keys on.
    pub(crate) filehash: Option<String>,
    /// Whether the opened sticker is in the account's synced
    /// favorites. Only meaningful when `filehash` is `Some`;
    /// favorites are set by the phone's sync, there is no
    /// outbound favorite command in the backend contract, so
    /// the view reports this state and never offers to change
    /// it.
    pub(crate) favorite: bool,
}

impl StickerPackView {
    /// The view for one local pack, as opened from the
    /// picker's pack header: the whole pack, no single sticker
    /// highlighted, no source message.
    pub(crate) fn for_pack(pack: &stickers::Pack) -> Self {
        Self {
            pack_name: Some(pack.name.clone()),
            pack_dir: Some(pack.dir.clone()),
            stickers: pack.stickers.clone(),
            highlight: None,
            message_id: None,
            filehash: None,
            favorite: false,
        }
    }
}

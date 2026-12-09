//! Composer attachment drafts: polls, events, staged media and locations.

use super::*;

/// A poll under construction in the composer menu.
#[derive(Debug, Clone)]
pub(crate) struct PollDraft {
    /// Poll question.
    pub(crate) question: String,
    /// Option drafts (2–12 used).
    pub(crate) options: Vec<String>,
    /// Multiple-choice toggle.
    pub(crate) multiple: bool,
    /// The channel chat this poll posts to, when the builder
    /// was opened from a channel's attach menu. `None` posts
    /// to the selected chat. One builder serves both: a
    /// channel draft sends CreateChannelPoll.
    pub(crate) channel: Option<u64>,
}

/// The event builder's draft: the create form's fields, and the
/// edit form's (the same shape; an edit pre-fills it from the
/// event). Date and times are strict text (`YYYY-MM-DD`,
/// `HH:MM`) beside the calendar picker and the steppers; they
/// are parsed and validated whole
/// at send, with the error kept in the form.
#[derive(Debug, Clone, Default)]
pub(crate) struct EventDraft {
    /// Event name (required).
    pub(crate) name: String,
    /// Description (optional).
    pub(crate) description: String,
    /// Start date, `YYYY-MM-DD`.
    pub(crate) date: String,
    /// Start time, `HH:MM`.
    pub(crate) start_time: String,
    /// End date, `YYYY-MM-DD` (read only with an end time;
    /// seeded with the start date, movable past it).
    pub(crate) end_date: String,
    /// End time, `HH:MM` (optional; empty means no end).
    pub(crate) end_time: String,
    /// Location label (optional).
    pub(crate) location: String,
    /// Join link (optional).
    pub(crate) link: String,
    /// The event is a scheduled call.
    pub(crate) scheduled_call: bool,
    /// Guests may bring extra guests.
    pub(crate) extra_guests: bool,
    /// The last validation error, shown inside the form.
    pub(crate) error: Option<String>,
}

/// Which attach-menu flow staged a file: the kind decides the
/// backend media kind, the mime sniffing and the preview shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StagedKind {
    Photo,
    Video,
    Document,
}

/// A file staged in the composer, waiting to be sent: picked from
/// disk through the attach menu. Bytes are read at send time so a
/// staged file never goes stale in memory.
pub(crate) struct StagedMedia {
    pub(crate) kind: StagedKind,
    /// File name as picked (display and document file name).
    pub(crate) name: String,
    /// Absolute path on disk.
    pub(crate) path: std::path::PathBuf,
    /// MIME type derived from the extension.
    pub(crate) mime: String,
    /// View-once toggle (single photo or video only).
    pub(crate) view_once: bool,
    /// HD toggle (photos only, RIF-196): off is the native
    /// standard quality (long side capped at 1600 px, JPEG
    /// re-encode at send), on sends the original bytes.
    pub(crate) hd: bool,
    /// Decoded preview texture (photos only, lazy on first paint).
    pub(crate) thumb: Option<egui::TextureHandle>,
}

/// One staged file's read result: the bytes plus the mime
/// they actually are when the standard-quality transform
/// changed it (`None` keeps the staged item's own mime),
/// or the user-facing failure reason.
pub(crate) type StagedReadResult = Result<(Vec<u8>, Option<String>), String>;

/// One staged album in flight (see attach.rs): the worker
/// thread streams one read result per staged file through
/// `rx`, and `pending` holds the matching send descriptors in
/// the same order, so each result pairs with the file it
/// belongs to. `sent` and `failed` accumulate the outcome for
/// the summary notice shown when the worker finishes; a file
/// whose result never arrives is counted as failed, never
/// silently dropped.
pub(crate) struct StagedSendState {
    pub(crate) rx: std::sync::mpsc::Receiver<StagedReadResult>,
    pub(crate) pending: std::collections::VecDeque<crate::attach::PendingStagedSend>,
    pub(crate) sent: usize,
    pub(crate) failed: Vec<(String, String)>,
}

/// One place the location picker's search returned.
#[derive(Debug, Clone)]
pub(crate) struct LocationSearchHit {
    pub(crate) name: String,
    pub(crate) latitude: f64,
    pub(crate) longitude: f64,
}

/// Where the location picker's place search stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LocationSearchState {
    Idle,
    Searching,
    Failed,
    Empty,
}

/// One map tile the picker holds: still fetching, ready to
/// paint, or failed (the skeleton cell stays, honestly).
pub(crate) enum LocationTile {
    Loading,
    Ready(egui::TextureHandle),
    Failed,
}

/// A finished background fetch for the location picker: a map
/// tile's pixels (None when the fetch or decode failed) or a
/// place search's outcome.
pub(crate) enum LocationFetch {
    Tile { key: (u8, u32, u32), pixels: Option<(Vec<u8>, u32, u32)> },
    Search(Result<Vec<LocationSearchHit>, ()>),
}

/// The attach-menu location picker (RIF-218): an OpenStreetMap
/// map with a draggable pin, place search, and an optional
/// place name. Tiles and search results are fetched only while
/// this draft exists (the dialog is open); dropping the draft
/// drops the tile cache and the fetch channel with it, so no
/// map request outlives the picker.
pub(crate) struct LocationDraft {
    pub(crate) name: String,
    pub(crate) center_latitude: f64,
    pub(crate) center_longitude: f64,
    pub(crate) pin_latitude: f64,
    pub(crate) pin_longitude: f64,
    pub(crate) zoom: u8,
    pub(crate) search: String,
    pub(crate) results: Vec<LocationSearchHit>,
    pub(crate) search_state: LocationSearchState,
    pub(crate) tiles: std::collections::HashMap<(u8, u32, u32), LocationTile>,
    /// The scheme the cached tiles were fetched for
    /// (dark tiles are darkened on the client); a theme
    /// switch clears the cache and refetches.
    pub(crate) tiles_dark: Option<bool>,
    pub(crate) fetch_tx: std::sync::mpsc::Sender<LocationFetch>,
    pub(crate) fetch_rx: std::sync::mpsc::Receiver<LocationFetch>,
}

impl LocationDraft {
    /// A fresh picker centred on Jakarta at city zoom, pin on
    /// the centre. The user moves the pin before sending; the
    /// centre is only where the map opens, never a claim about
    /// where the user is.
    pub(crate) fn new() -> Self {
        let (fetch_tx, fetch_rx) = std::sync::mpsc::channel();
        Self {
            name: String::new(),
            center_latitude: -6.2088,
            center_longitude: 106.8456,
            pin_latitude: -6.2088,
            pin_longitude: 106.8456,
            zoom: 13,
            search: String::new(),
            results: Vec::new(),
            search_state: LocationSearchState::Idle,
            tiles: std::collections::HashMap::new(),
            tiles_dark: None,
            fetch_tx,
            fetch_rx,
        }
    }
}

/// A live camera capture session behind the attach Camera row
/// (RIF-195): a worker thread owns the camera and posts RGBA
/// preview frames through the one-slot channel (stale frames
/// dropped by the sender, so the preview never lags the camera
/// by more than a frame); the setup channel carries the open
/// result. Dropping the session stops the thread, so a session
/// abandoned without an explicit close cannot poll the camera
/// forever.
pub(crate) struct CameraCapture {
    /// The worker's frame channel: RGBA pixels plus width and
    /// height per frame.
    pub(crate) frame_rx: std::sync::mpsc::Receiver<(Vec<u8>, u32, u32)>,
    /// The setup result: Ok once the camera opened, Err with
    /// the reason when no camera could be opened.
    pub(crate) setup_rx: std::sync::mpsc::Receiver<Result<(), String>>,
    /// Tells the worker to stop; sent on drop.
    pub(crate) stop_tx: std::sync::mpsc::Sender<()>,
    /// Setup finished without error; the preview is live.
    pub(crate) ready: bool,
    /// The setup failure, when the camera could not be opened.
    pub(crate) error: Option<String>,
    /// The last preview frame's texture, rebuilt on each new
    /// frame (the call preview's load_texture per frame).
    pub(crate) preview_texture: Option<egui::TextureHandle>,
    /// The last preview frame's size, for the dialog layout.
    pub(crate) preview_size: (u32, u32),
    /// The last preview frame's pixels, kept for Take photo:
    /// the photo is written from these bytes, not from the
    /// texture (a texture cannot be read back).
    pub(crate) last_frame: Option<(Vec<u8>, u32, u32)>,
}

impl Drop for CameraCapture {
    fn drop(&mut self) {
        let _ = self.stop_tx.send(());
    }
}

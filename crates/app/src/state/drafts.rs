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

/// The attach-menu location form: a place name plus coordinates,
/// prefilled with a sample point the user can edit.
#[derive(Debug, Clone)]
pub(crate) struct LocationDraft {
    pub(crate) name: String,
    pub(crate) latitude: String,
    pub(crate) longitude: String,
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

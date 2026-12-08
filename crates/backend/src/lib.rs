//! Backend, the WhatsApp protocol boundary of whatNext.
//!
//! The app never talks to a protocol library directly. It talks to
//! this crate through two channels and a small vocabulary of
//! [`BackendCommand`]s and [`BackendEvent`]s expressed in whatNext's
//! own terms (JIDs as strings, unix timestamps, plain text). No
//! protocol-library type appears in this crate's public API, so the
//! library can be upgraded, or replaced, behind the [`Backend`]
//! trait without the app changing.
//!
//! Two implementations exist:
//!
//! - [`WhatsappBackend`] (feature `whatsapp`, on by default), the
//!   real protocol client, built on the whatsapp-rust library. The
//!   library's `SqliteStore` holds **protocol/session state only**;
//!   the chat archive is the app's own store (the `store` crate).
//! - [`FakeBackend`], a deterministic, in-process script used by
//!   tests, screenshots, and the live-mode demo. First-class, not a
//!   stub: it implements the same contract, including pair codes and
//!   scripted incoming messages.
//!
//! Threading model: a backend runs on its own thread (see
//! [`spawn_backend`]). Commands go in over an mpsc channel; events
//! come out over another. Every emitted event also fires the `wake`
//! callback the app supplies (the egui repaint hook), so the UI never
//! polls.
//!
//! Crash containment: [`spawn_backend`] supervises the worker thread.
//! If the backend panics, or its run returns an error (the startup
//! failure path, see [`Backend::run`]), the supervisor emits
//! [`BackendEvent::Crashed`] and restarts the backend from its
//! factory under a bounded restart budget: up to three restarts
//! with growing backoff, and a run that stayed up for a minute
//! resets the budget, so a long healthy session that dies once
//! is not punished for a crash loop from an hour ago. Exhausting
//! the budget produces a final `Crashed` +
//! [`BackendEvent::Error`] and the worker stops, the UI stays alive
//! and shows a persistent error state.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::panic::{catch_unwind, AssertUnwindSafe};

use std::path::PathBuf;

use std::sync::mpsc::{Receiver, Sender, SyncSender};

use std::sync::Arc;

#[cfg(feature = "calls")]
pub(crate) mod audio;

#[cfg(feature = "calls")]
pub(crate) mod callvideo;

mod contact_identity;
pub mod contract;
mod data_dir;
mod downloads;
pub mod fake;
pub(crate) mod favorites;

pub mod qr;
mod send_failure;

#[cfg(feature = "whatsapp")]
mod whatsapp;

pub use contact_identity::ContactUserInfo;
pub use contract::*;
pub use downloads::{
    downloaded_media_stem, evict_video_cache, remove_download_for_message,
    remove_downloads_for_chat, VIDEO_CACHE_CAP_BYTES,
};
pub use fake::{FakeBackend, FAKE_DM_JID, FAKE_GROUP_JID};

pub use qr::{qr_matrix, QrMatrix};
pub use send_failure::{
    AccountRestriction, AccountRestrictionKind, SendFailure, SendFailureKind, SendFailureStage,
};

#[cfg(feature = "whatsapp")]
pub use whatsapp::WhatsappBackend;

/// A wake callback: called after every event is queued, so the UI can
/// request a repaint. Must be cheap and non-blocking.
pub type WakeFn = Arc<dyn Fn() + Send + Sync>;

/// Where a backend keeps its files. All paths derive from the
/// platform data directory (see [`data_dir`]), no OS-specific path
/// is hardcoded anywhere in the workspace.
#[derive(Debug, Clone)]
pub struct BackendConfig {
    /// Root data directory for this app (platform data dir).
    pub data_dir: PathBuf,
    /// Account slot, e.g. `"default"`. The session store lives under
    /// `accounts/<account_id>/` inside `data_dir`.
    pub account_id: String,
    /// SQLCipher key for the session store, the same key
    /// that encrypts the chat archive. Held by the app, which loads
    /// it from the OS keyring; the fake backend ignores it.
    pub db_key: [u8; 32],
}

impl BackendConfig {
    /// The directory holding this account's session database.
    #[must_use]
    pub fn account_dir(&self) -> PathBuf {
        self.data_dir.join("accounts").join(&self.account_id)
    }

    /// The protocol session database path (the library's store).
    #[must_use]
    pub fn session_db_path(&self) -> PathBuf {
        self.account_dir().join("session.db")
    }
}

/// Whether a stored session exists for this account, probed synchronously and cheaply: the
/// library's session store file is present and non-empty. The store file is where the linked
/// device's identity lives, so its presence is the truthful pre-start signal that a previous link
/// exists to restore.
///
/// The probe deliberately answers nothing more. Whether the stored session still links (it may have
/// been logged out from the phone while the app was closed) is decided by the backend's own outcome
/// events once it starts; callers use this only to choose the first paint, never as proof of a
/// linked session.
#[must_use]
pub fn stored_session_exists(config: &BackendConfig) -> bool {
    std::fs::metadata(config.session_db_path()).is_ok_and(|m| m.is_file() && m.len() > 0)
}

/// The platform data directory for whatNext, via the `directories` crate
/// (XDG on Linux, AppData on Windows, Application Support on macOS). Falls back to a `.whatNext` folder under the current directory if the platform reports no data dir.
#[must_use]
pub fn data_dir() -> PathBuf {
    data_dir::resolve()
}

pub use data_dir::acquire_data_dir_lock;
pub use data_dir::set_data_dir_override;
pub use data_dir::DataDirGuard;

/// Normalizes a phone number as typed into the digit string the protocol addresses: formatting
/// characters (spaces, dashes, parentheses, a leading `+`) are stripped, and the result must be 7
/// to 15 digits (the international format's bounds) to be a number at all. Shared by every backend
/// so the fake and the real backend accept exactly the same numbers. `None` when what was typed
/// cannot be a phone number.
#[must_use]
pub fn phone_digits(raw: &str) -> Option<String> {
    let digits: String = raw.chars().filter(char::is_ascii_digit).collect();
    if (7..=15).contains(&digits.len()) {
        Some(digits)
    } else {
        None
    }
}

/// Capacity of the event channel between a backend and the UI.
///
/// The channel is bounded so a UI that stops draining (a hung
/// frame, a stalled modal) cannot accumulate events, each carrying
/// full message bodies, in memory for the life of the process.
/// The capacity is sized against the two rates it sits between:
/// the library's ordered delivery queue holds 4096 events and one
/// incoming message becomes two or more backend events, so 8192
/// absorbs a full reconnect backlog flush without the producer
/// ever waiting in practice; the UI drains up to 256 events per
/// frame into its own queue, emptying a full channel in well
/// under a second of frames. Past the capacity, `emit` blocks:
/// backpressure paces the backend (and, behind it, the library's
/// delivery worker) instead of dropping anything. No state event
/// kind is droppable (message upserts carry chat content, the
/// *Changed events carry state assertions, receipts carry read
/// state), so blocking is the only honest overflow behavior for
/// them. The two call-video frame kinds are the single carved
/// out exception: a video frame is worthless once its successor
/// exists, so those go through [`EventSink::try_emit`] and may
/// be dropped when the channel is full, exactly like a media
/// pipeline dropping a frame it cannot use in time; the video
/// decoder resyncs at the next keyframe.
const EVENT_CHANNEL_CAPACITY: usize = 8192;

/// The sending half of the event channel, with the wake hook attached.
///
/// Backends emit through this so every event wakes the UI exactly
/// once. Cloning is cheap (channel sender + `Arc`).
#[derive(Clone)]
pub struct EventSink {
    tx: SyncSender<BackendEvent>,
    wake: WakeFn,
}

impl EventSink {
    /// Queues an event and fires the wake callback. Blocks while
    /// the bounded channel is full (see [`EVENT_CHANNEL_CAPACITY`]),
    /// which in practice means the UI has stalled; a closed
    /// receiver (UI gone) silently drops the event and returns at
    /// once.
    pub fn emit(&self, event: BackendEvent) {
        if self.tx.send(event).is_ok() {
            (self.wake)();
        }
    }

    /// Queues an event only if the channel has room right now;
    /// returns whether it was queued. Reserved for the two
    /// call-video frame kinds ([`BackendEvent::CallVideoAu`],
    /// [`BackendEvent::CallVideoFrame`]): media frames may be
    /// dropped when the UI has stalled, state events may not,
    /// so nothing else may call this.
    pub fn try_emit(&self, event: BackendEvent) -> bool {
        if self.tx.try_send(event).is_ok() {
            (self.wake)();
            true
        } else {
            false
        }
    }
}

/// The protocol boundary. Implementations run on a dedicated thread
/// owned by [`spawn_backend`]; `run` blocks until
/// [`BackendCommand::Shutdown`] or until every command sender drops.
///
/// Implementations must not panic for recoverable failures. A failure
/// that ends the run is returned as `Err` from `run`; a failure the
/// session survives is reported as [`BackendEvent::Error`] and the
/// run continues. (If an implementation panics anyway, the
/// supervisor contains it; see the crate docs.)
pub trait Backend: Send {
    /// Runs the backend until shutdown. Called on the worker thread.
    ///
    /// The return value tells the supervisor how the run ended.
    /// `Ok(())` means the run ended on purpose: Shutdown was
    /// requested, the command channel closed, or the session
    /// completed on its own (a logout, a stopped connection). The
    /// supervisor does not restart after a clean exit. `Err(reason)`
    /// means the run died, typically before the session was ever
    /// established (the store would not open, the client would not
    /// build): the supervisor treats it exactly like a crash,
    /// restarting once and surfacing `reason` as the
    /// [`BackendEvent::Crashed`] summary, so a startup failure can
    /// never look like a clean exit and leave the command channel
    /// queueing into a dead backend.
    fn run(
        self: Box<Self>,
        config: &BackendConfig,
        commands: Receiver<BackendCommand>,
        events: EventSink,
    ) -> Result<(), String>;
}

/// Channels the UI holds after spawning a backend.
pub struct BackendChannels {
    /// Send commands to the backend.
    pub commands: Sender<BackendCommand>,
    /// Receive events from the backend.
    pub events: Receiver<BackendEvent>,
}

/// Spawns a supervised backend worker thread.
///
/// `factory` builds a fresh backend instance, it is called once at
/// start and again for each restart the budget allows (see the
/// crate docs).
/// The returned channels stay valid across the restart.
/// When every command sender is dropped the session ends: the
/// run's command channel closes (the same end a `Shutdown`
/// command produces), no restart follows, and the supervisor
/// joins its helper threads before it exits, so a dropped
/// backend returns all of its threads to the process.
///
/// If the operating system refuses to spawn the worker
/// thread, the returned channels carry one `Error` event
/// naming the failure instead of panicking: the UI renders
/// it in the connection status, and commands sent into the
/// dead channel fail visibly at their call sites.
pub fn spawn_backend<F>(factory: F, config: BackendConfig, wake: WakeFn) -> BackendChannels
where
    F: Fn() -> Box<dyn Backend> + Send + 'static,
{
    let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<BackendCommand>();
    let (evt_tx, evt_rx) = std::sync::mpsc::sync_channel::<BackendEvent>(EVENT_CHANNEL_CAPACITY);
    let sink = EventSink { tx: evt_tx, wake };
    let report = sink.clone();
    let spawned = std::thread::Builder::new()
        .name("whatNext-backend".to_owned())
        .spawn(move || supervise(factory, &config, cmd_rx, sink));
    if let Err(error) = spawned {
        report.emit(BackendEvent::Error {
            message: format!("The connection worker could not start: {error}"),
        });
    }
    BackendChannels { commands: cmd_tx, events: evt_rx }
}

/// The supervisor: run the backend, contain a panic or an error
/// return, restart under the budget, then give up loudly (via
/// events) rather than silently. A run that returns `Ok(())` ended on purpose and
/// is not restarted.
///
/// Commands flow UI → outer channel → pump thread → per-run channel →
/// backend. The pump exists so the outer receiver survives a crash:
/// after a restart, the pump targets the new run's channel. Commands
/// already forwarded into a crashed run's channel are lost; the
/// documented contract is that the UI re-issues its Connect command
/// when it sees [`BackendEvent::Crashed`].
/// The restart budget: how many restarts a crash loop gets, how
/// long the supervisor waits before each, and how long a run must
/// stay up for the budget to reset. Pure data plus one decision
/// function, so the policy is unit-testable without threads.
#[derive(Debug, Clone, Copy)]
struct RestartPolicy {
    max_restarts: u32,
    backoffs: [std::time::Duration; 3],
    healthy_reset: std::time::Duration,
}

impl RestartPolicy {
    const DEFAULT: Self = Self {
        max_restarts: 3,
        backoffs: [
            std::time::Duration::from_millis(100),
            std::time::Duration::from_millis(400),
            std::time::Duration::from_millis(1600),
        ],
        healthy_reset: std::time::Duration::from_secs(60),
    };

    /// Decides after a failed run: `restarts_used` restarts have
    /// already been spent in this crash loop and the run that just
    /// died stayed up for `run_lived`. Returns the backoff before
    /// the next restart, or `None` when the budget is exhausted.
    /// A run that lived past `healthy_reset` starts a fresh loop,
    /// so its failure always earns the first restart.
    fn next_backoff(
        &self,
        restarts_used: u32,
        run_lived: std::time::Duration,
    ) -> Option<std::time::Duration> {
        let used = if run_lived >= self.healthy_reset { 0 } else { restarts_used };
        if used >= self.max_restarts {
            return None;
        }
        let idx = (used as usize).min(self.backoffs.len() - 1);
        Some(self.backoffs[idx])
    }
}

fn supervise<F>(
    factory: F,
    config: &BackendConfig,
    commands: Receiver<BackendCommand>,
    sink: EventSink,
) where
    F: Fn() -> Box<dyn Backend>,
{
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Condvar, Mutex};
    // Commands are queued, never dropped: the UI may send Connect
    // before the first run registers, and a command lost in that
    // window would leave live mode stuck in "starting" forever.
    // The queue is capped; beyond the cap the oldest commands are
    // dropped (they are stale by definition at that point).
    const QUEUE_CAP: usize = 512;
    // (queue, current run target with its generation)
    type Shared =
        (Mutex<(VecDeque<BackendCommand>, Option<(u64, Sender<BackendCommand>)>)>, Condvar);
    let shared: Arc<Shared> = Arc::new((Mutex::new((VecDeque::new(), None)), Condvar::new()));
    // Set when the supervisor stops for good (the final crash, or
    // the session ending): the pump and the drainer watch it and
    // shut the shared queue down, so the outer command channel
    // closes and later sends fail visibly instead of queueing
    // into a queue nobody drains.
    let queue_dead: Arc<AtomicBool> = Arc::new(AtomicBool::new(false));
    // Set when every outer command sender is gone (the UI dropped
    // its channels): the session is over by definition, so the
    // current run's command channel is closed to end the run the
    // same way a Shutdown command would, and no restart follows.
    let ui_gone: Arc<AtomicBool> = Arc::new(AtomicBool::new(false));
    let pump_shared = shared.clone();
    let pump_dead = queue_dead.clone();
    let pump_gone = ui_gone.clone();
    let pump =
        std::thread::Builder::new().name("whatNext-backend-pump".to_owned()).spawn(move || {
            // recv_timeout, not recv: the pump must notice the dead
            // flag even while no command is arriving, so it can drop
            // the outer receiver and close the channel.
            loop {
                match commands.recv_timeout(std::time::Duration::from_millis(50)) {
                    Ok(cmd) => {
                        if pump_dead.load(Ordering::SeqCst) {
                            // Supervisor gave up: drop this command
                            // and the receiver with it. Every later
                            // send on the outer channel now errors.
                            break;
                        }
                        let (m, cv) = &*pump_shared;
                        let mut state = m.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                        if state.0.len() >= QUEUE_CAP {
                            state.0.pop_front();
                        }
                        state.0.push_back(cmd);
                        cv.notify_all();
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        if pump_dead.load(Ordering::SeqCst) {
                            break;
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        // The UI dropped its channels: close the
                        // current run's command channel (dropping
                        // its sender ends the backend's command
                        // receive exactly like a Shutdown), clear
                        // the queue, and flag the state so the
                        // supervisor ends the session instead of
                        // restarting into a channel nobody holds.
                        pump_gone.store(true, Ordering::SeqCst);
                        let (m, cv) = &*pump_shared;
                        let mut state = m.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                        state.0.clear();
                        state.1 = None;
                        cv.notify_all();
                        break;
                    }
                }
            }
        });
    let pump = match pump {
        Ok(handle) => handle,
        Err(_) => {
            sink.emit(BackendEvent::Error {
                message: "The connection could not start. Restart whatNext.".to_owned(),
            });
            return;
        }
    };

    // ONE drainer for the supervisor's whole lifetime. It pops a
    // command only while a live run target is registered, and a
    // failed send pushes the command back: a crash between attempts
    // can therefore never lose a command to a dead channel (the
    // failure mode of the earlier per-attempt drainers).
    let drain_shared = shared.clone();
    let drain_dead = queue_dead.clone();
    let drain_gone = ui_gone.clone();
    let drainer =
        std::thread::Builder::new().name("whatNext-backend-drain".to_owned()).spawn(move || {
            loop {
                if drain_dead.load(Ordering::SeqCst) || drain_gone.load(Ordering::SeqCst) {
                    // The supervisor gave up; nothing will register a
                    // new run target, so stop instead of waiting on a
                    // queue that is being shut down.
                    return;
                }
                let (cmd, gen, tx) = {
                    let (m, cv) = &*drain_shared;
                    let mut state = m.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    loop {
                        if drain_dead.load(Ordering::SeqCst) || drain_gone.load(Ordering::SeqCst) {
                            return;
                        }
                        if let (true, Some((gen, tx))) = (!state.0.is_empty(), state.1.clone()) {
                            let cmd = state.0.pop_front().expect("non-empty checked");
                            break (cmd, gen, tx);
                        }
                        // wait_timeout, not wait, so the dead flag is
                        // re-checked even when nobody notifies.
                        let waited = cv
                            .wait_timeout(state, std::time::Duration::from_millis(50))
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        state = waited.0;
                    }
                };
                if let Err(std::sync::mpsc::SendError(cmd)) = tx.send(cmd) {
                    // The run died between the check and the send:
                    // requeue at the front and clear the dead target.
                    let (m, cv) = &*drain_shared;
                    let mut state = m.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    state.0.push_front(cmd);
                    if state.1.as_ref().is_some_and(|(g, _)| *g == gen) {
                        state.1 = None;
                    }
                    cv.notify_all();
                }
            }
        });

    let policy = RestartPolicy::DEFAULT;
    let mut attempt = 0u64;
    let mut restarts_used = 0u32;
    loop {
        attempt += 1;
        let (run_tx, run_rx) = std::sync::mpsc::channel::<BackendCommand>();
        if ui_gone.load(Ordering::SeqCst) {
            // The UI went away before this attempt could start:
            // never register a run nobody can command or stop.
            break;
        }
        {
            let (m, cv) = &*shared;
            let mut state = m.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            state.1 = Some((attempt, run_tx));
            cv.notify_all();
        }
        if ui_gone.load(Ordering::SeqCst) {
            // The disconnect landed while this attempt registered:
            // take the run sender back out so the new run's
            // command channel closes and the run ends at once
            // instead of parking on a channel nobody closes.
            let (m, _cv) = &*shared;
            let mut state = m.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if state.1.as_ref().is_some_and(|(g, _)| *g == attempt) {
                state.1 = None;
            }
        }
        let run_started = std::time::Instant::now();
        let run_sink = sink.clone();
        let cfg = config.clone();
        // Construction is inside the guard too: a panicking factory
        // must surface as Crashed, not kill the supervisor silently.
        let factory_ref = &factory;
        let result = catch_unwind(AssertUnwindSafe(move || {
            let backend = factory_ref();
            backend.run(&cfg, run_rx, run_sink)
        }));
        {
            let (m, _cv) = &*shared;
            let mut state = m.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if state.1.as_ref().is_some_and(|(g, _)| *g == attempt) {
                state.1 = None;
            }
        }
        // A clean Ok(()) return ends the supervision: the run ended
        // on purpose and must not be restarted. Every other outcome
        // is a failure with a summary: a panic payload, or the Err a
        // run returns when it died before or outside a session (the
        // startup failure path). Both get the same budgeted-restart,
        // then-give-up treatment below.
        let summary = match result {
            Ok(Ok(())) => break,
            Ok(Err(reason)) => reason,
            Err(payload) => panic_summary(&payload),
        };
        // The UI dropped its channels while this run was up (the
        // run then ended because its command channel closed, or
        // died on its own): nobody is listening any more, so a
        // restart would run a session for no one. End the
        // supervision here instead.
        if ui_gone.load(Ordering::SeqCst) {
            break;
        }
        // Both summary sources are free text: a panic payload can
        // interpolate identifiers, and a startup reason is built
        // from store and filesystem errors that can carry the
        // data-dir path (the user's home path and username). The
        // app renders the summary verbatim in the connection
        // status, so scrub it here, at construction, with the
        // same display scrubber the crash report banner uses:
        // every consumer of the event receives the redacted form.
        let summary = core::crash::scrub_for_display(&summary);
        if let Some(backoff) = policy.next_backoff(restarts_used, run_started.elapsed()) {
            // A healthy-length run resets the loop (see
            // `next_backoff`); mirror that here so the count the
            // next failure sees matches the decision just made.
            if run_started.elapsed() >= policy.healthy_reset {
                restarts_used = 0;
            }
            restarts_used += 1;
            sink.emit(BackendEvent::Crashed { summary, restarted: true });
            // Back off before the restart so a deterministic crash
            // cannot spin the factory; wake in slices so a UI that
            // goes away during the wait ends the session at once
            // instead of after the full backoff.
            let deadline = std::time::Instant::now() + backoff;
            while std::time::Instant::now() < deadline {
                if ui_gone.load(Ordering::SeqCst) {
                    break;
                }
                std::thread::sleep(
                    (deadline - std::time::Instant::now())
                        .min(std::time::Duration::from_millis(25)),
                );
            }
            if ui_gone.load(Ordering::SeqCst) {
                break;
            }
        } else {
            // Giving up: shut the shared queue down first.
            // The flag makes the pump drop the outer
            // receiver (closing the command channel, so
            // later sends fail visibly instead of queueing
            // to nowhere) and the drainer stop, and any
            // commands still queued are discarded with it.
            queue_dead.store(true, Ordering::SeqCst);
            {
                let (m, cv) = &*shared;
                let mut state = m.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                state.0.clear();
                state.1 = None;
                cv.notify_all();
            }
            sink.emit(BackendEvent::Crashed { summary, restarted: false });
            sink.emit(BackendEvent::Error {
                message: "The connection kept failing and stopped. \
                          Restart whatNext to reconnect."
                    .to_owned(),
            });
            break;
        }
    }
    // Every exit path lands here: the run ended cleanly, the UI
    // went away, or the supervisor gave up. Stop the helper
    // threads and join them, so a finished session returns all
    // of its threads instead of leaving the pump and the drainer
    // parked on a queue nobody will ever drain again.
    queue_dead.store(true, Ordering::SeqCst);
    {
        let (m, cv) = &*shared;
        let mut state = m.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        state.0.clear();
        state.1 = None;
        cv.notify_all();
    }
    let _ = pump.join();
    if let Ok(drainer) = drainer {
        let _ = drainer.join();
    }
}

/// Extracts the panic message from a panic payload, verbatim.
/// The text is not redaction-safe on its own: `supervise` runs
/// every summary through the crash display scrubber before it
/// leaves in a [`BackendEvent::Crashed`].
fn panic_summary(payload: &Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".to_owned()
    }
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;

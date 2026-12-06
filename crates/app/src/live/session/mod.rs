//! Session lifecycle and the outbound path: starting and
//! ending the live session, the backend command channel, the
//! pair code, the presence watch, and sending.

use super::*;

mod lifecycle;
mod pending_waits;
mod sending;
mod session_mirrors;
mod start;

/// Whether the window is currently visible, as last
/// reported by the shell's per-frame check: the
/// backend wake hook reads it from the backend's threads,
/// where asking egui for the viewport state directly would
/// contend with the UI thread's own input lock. Starts
/// visible: before the first frame reports, visibility is
/// unknown and unknown counts as visible, today's behavior.
static WINDOW_VISIBLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Records the window's visibility for the backend wake
/// hook: the shell calls this once per frame with the same
/// answer its own expiry gate uses.
pub(crate) fn note_window_visibility(visible: bool) {
    WINDOW_VISIBLE.store(visible, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(test)]
thread_local! {
    /// Test-only dispatch failure injection for
    /// [`crate::state::App::send_backend_outcome`]: when armed
    /// with `Some(n)`, the n-th next backend send on this
    /// thread (counting from 0) reports failure without the
    /// command reaching the channel, exactly as a send on a
    /// channel whose receiver is gone does. This is the one
    /// deterministic way to fail a later send of a
    /// multi-dispatch operation: the command channel is a
    /// plain std mpsc channel, so from outside an operation
    /// nothing can drop the receiver between two back-to-back
    /// sends on the operation's own thread (the previous
    /// construction raced a spinning consumer against a 1
    /// microsecond window and could not be produced on a
    /// loaded machine in 200 attempts). The failure is
    /// injected at the send itself and then flows through
    /// the real error path (warn log, dispatch-failed
    /// notice, false return); the operation under test and
    /// its outcome gating stay fully production. Thread
    /// local, so parallel tests never consume each other's
    /// armed failure, and compiled out of release builds.
    pub(crate) static FAIL_BACKEND_SEND_AFTER: std::cell::Cell<Option<usize>> =
        const { std::cell::Cell::new(None) };
}

/// Arms the test-only dispatch failure injection (see
/// `FAIL_BACKEND_SEND_AFTER`): the send that follows
/// `successes` further successful sends on this thread
/// fails as if the backend worker were gone.
#[cfg(test)]
pub(crate) fn fail_backend_send_after(successes: usize) {
    FAIL_BACKEND_SEND_AFTER.with(|slot| slot.set(Some(successes)));
}

#[cfg(test)]
mod qr_gate_tests;

/// How long a deferred archive load may take before the poll
/// treats it as wedged and fails it (see
/// [`App::poll_archive_load`]). Real loads take seconds even on
/// a large archive; this bound exists only so a stuck worker
/// can never trap the session behind held events.
const ARCHIVE_LOAD_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

/// The most messages one staged-apply slice seeds, whatever
/// the clock says: the wall-time budget alone would let a
/// burst of trivial rows run far past a frame's share (the
/// same reasoning as the event drain's MAX_EVENTS_PER_FRAME).
const ARCHIVE_SLICE_MESSAGE_CAP: usize = 512;

mod archive_load;
pub(crate) mod passkey_link;
mod teardown;

#[cfg(test)]
mod start_fresh_tests;

pub(super) use archive_load::{archive_slice_len, load_archive_snapshot};

/// One archive snapshot's staged apply, in flight on the
/// session: stage 0 (see [`App::begin_archive_apply`])
/// has installed the store, the chat list and the per-chat
/// metadata; what remains here is the snapshot's messages,
/// seeded chat by chat across frames by
/// [`App::advance_archive_apply`]. The end state of the
/// mirrors matches a wholesale install's, spread over
/// frames so the UI paints between slices, with one deliberate
/// difference: a chat larger than the mirror
/// retention window seeds only its newest rows, and the rest
/// page back from the archive on demand.
pub(crate) struct PendingArchiveApply {
    /// Sender half of the formal pending load's channel (see
    /// `begin_archive_apply`): held, never sent on, so the
    /// channel stays open and silent for exactly the staging's
    /// lifetime and `poll_backend` keeps holding event
    /// application behind it.
    _hold: std::sync::mpsc::Sender<ArchiveLoad>,
    /// Chat JIDs in snapshot order, aligned by index with
    /// [`Self::messages`].
    chat_jids: Vec<String>,
    /// Archived messages per chat, aligned by index with
    /// [`Self::chat_jids`], consumed by cursor as the seeding
    /// advances (`next_chat` / `next_message` are the record
    /// of what has been seeded; seeded vecs are never read
    /// again).
    messages: Vec<Vec<(backend::LiveMessage, i64)>>,
    /// The snapshot's call records, merged into the Calls
    /// panel when the apply finishes.
    call_records: Vec<backend::CallRecord>,
    /// Read failures the snapshot collected, surfaced once
    /// when the apply finishes, in the load's own wording.
    problems: Vec<String>,
    /// Backend commands re-registering archived poll and
    /// event creation secrets, collected while seeding and
    /// sent when the apply finishes (they need the finished
    /// session to send commands through).
    poll_secrets: Vec<BackendCommand>,
    /// Index of the chat currently being seeded.
    next_chat: usize,
    /// Messages of the current chat already seeded.
    next_message: usize,
    /// The current chat's converted rows, accumulated until
    /// the chat completes and they land in the mirror at once.
    current_rows: Vec<(i64, Message)>,
    /// The current chat's position index, built row by row
    /// alongside `current_rows`, so completing a chat costs
    /// one map insert instead of a rebuild pass over its
    /// whole vec.
    current_index: HashMap<u64, usize>,
}

#[cfg(test)]
mod archive_apply_tests;
#[cfg(test)]
mod archive_slice_tests;

#[cfg(test)]
mod logout_tests {
    use super::*;
    use crate::state::{App, Args, Screen, UiConfirm};

    const CHAT_JID: &str = "6281234567890@s.whatsapp.net";

    /// An app in live mode on a hand-fed backend channel, the
    /// same harness shape as the other live test modules. The
    /// session starts linked on the fake backend; tests that
    /// need the real backend's end-of-run semantics flip
    /// `fake` off, which is the only difference that matters to
    /// the logout paths.
    pub(super) fn live_app() -> (
        App,
        std::sync::mpsc::Sender<BackendEvent>,
        egui::Context,
        std::sync::mpsc::Receiver<BackendCommand>,
    ) {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = App::new(Args::parse(), &ctx);
        // App::new starts a real live session against this
        // machine's data dir (Args defaults to live), and that
        // start kicks off the deferred archive load on a worker
        // thread. The harness installs its own session below, so
        // the startup session is dropped first and the load is
        // settled here, while it can only land on no session and
        // be discarded: keyed on the load's own completion state
        // (the pending load clearing), never a frame count. After
        // this the load can never land mid-test and swap the
        // harness session's store, chat list and mirror for the
        // machine archive's contents, whatever the timing.
        app.session.live = None;
        app.session.archive_reopen = None;
        for _ in 0..30_000 {
            if app.session.archive_load.is_none() {
                break;
            }
            app.poll_archive_load();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(app.session.archive_load.is_none(), "the startup archive load did not settle");
        // App::new may have attempted a real live start against
        // this machine's data dir; the harness owns the state
        // from here (the same normalization the gate tests use).
        app.session.live_start_error = None;
        app.session.logged_out = false;
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<BackendCommand>();
        let (evt_tx, evt_rx) = std::sync::mpsc::channel::<BackendEvent>();
        app.session.live = Some(LiveSession {
            saved_contacts: std::collections::HashMap::new(),
            saved_contact_forms: std::collections::HashMap::new(),
            retired_contact_forms: std::collections::HashMap::new(),
            saved_contacts_report_step: 0,
            orphaned_contact_forms: std::collections::HashSet::new(),
            sync_finishing: false,
            chat_positions: std::collections::HashMap::new(),
            roster_generation: 0,
            archive_starred_generation: 0,
            channels: BackendChannels { commands: cmd_tx, events: evt_rx },
            status: LinkStatus::Linked,
            qr: None,
            qr_expires_at: None,
            pair_code: None,
            pair_code_at: None,
            passkey: None,
            passkey_ceremony: Default::default(),
            account: "Test account".to_owned(),
            meta_ai_jid: None,
            connected_at: None,
            syncing: false,
            sync_last_activity: None,
            synced_once: false,
            sync_percent: None,
            sync_completed_at: None,
            seeded_unread: std::collections::HashSet::new(),
            msg_index: HashMap::new(),
            msg_index_complete: std::collections::HashSet::new(),
            ephemeral_index: std::collections::BTreeMap::new(),
            store: Some(store::Store::open_in_memory().unwrap()),
            pending_archive: None,
            jids: HashMap::new(),
            messages: HashMap::new(),
            times: HashMap::new(),
            fake: true,
            logout_requested: false,
            app_state_resyncing: false,
            flags: HashMap::new(),
            engaged_chats: std::collections::HashSet::new(),
            photo_refs: HashMap::new(),
            voice_refs: HashMap::new(),
            video_refs: HashMap::new(),
            video_thumbs: HashMap::new(),
            poster_refs: HashMap::new(),
            video_dims: HashMap::new(),
            document_refs: HashMap::new(),
            gif_videos: std::collections::HashSet::new(),
            sticker_anim: HashMap::new(),
            sticker_thumbs: HashMap::new(),
            document_thumbs: HashMap::new(),
            location_thumbs: HashMap::new(),
            preview_thumbs: HashMap::new(),
            view_once_ids: std::collections::HashSet::new(),
            verified_names: HashMap::new(),
            verified_levels: HashMap::new(),
            verified_checked: std::collections::HashSet::new(),
            sticker_refs: HashMap::new(),
            photo_thumbs: HashMap::new(),
            message_mentions: HashMap::new(),
            names: HashMap::new(),
            avatar_bytes: HashMap::new(),
            media_thumb_budget: crate::live::ByteBudget::default(),
            avatar_byte_budget: crate::live::ByteBudget::default(),
            avatar_missing: HashMap::new(),
            avatar_requested: std::collections::HashSet::new(),
            history: HashMap::new(),
            channel_meta: HashMap::new(),
            channel_infos: HashMap::new(),
            server_ids: HashMap::new(),
            channel_history: HashMap::new(),
            pending_channel_votes: HashMap::new(),
            channels_list_requested: false,
            channel_directory: Vec::new(),
            channel_directory_requested: false,
            channel_info_requested: std::collections::HashSet::new(),
            history_armed: std::collections::HashSet::new(),
            paged_chats: std::collections::HashSet::new(),
            paged_to_start: std::collections::HashSet::new(),
            history_boundary: std::collections::HashSet::new(),
            poll_ballots: HashMap::new(),
            event_ballots: HashMap::new(),
        });
        app.session.live_mode = true;
        (app, evt_tx, ctx, cmd_rx)
    }

    pub(super) fn drain_all(app: &mut App, ctx: &egui::Context) {
        for _ in 0..512 {
            app.poll_backend(ctx);
            // Quiescent also requires no deferred archive load in
            // flight or staging: its landing swaps the session's
            // store and chat list and seeds the mirror, so a drain
            // that returned earlier would let assertions race it.
            if app.session.archive_load.is_none()
                && app.session.live.as_ref().is_none_or(|s| s.pending_archive.is_none())
                && app.session.event_queue.is_empty()
                && !app.session.event_batch.flush_pending
            {
                return;
            }
            // Yield between polls: the deferred archive load
            // settles on a worker thread, and a tight spin can
            // starve it past the iteration cap on a slow or
            // throttled machine.
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("the event queue did not drain");
    }

    /// A push through the recording append keeps
    /// a completed index truthful: the pushed row resolves at
    /// its position, an absent ID is still proven absent by
    /// the (still complete) index, and the rows before the
    /// push keep their positions.
    #[test]
    pub(super) fn push_message_keeps_a_complete_index_truthful() {
        let (mut app, _tx, _ctx, _cmd_rx) = live_app();
        let chat_id = jid_id(CHAT_JID);
        let session = app.session.live.as_mut().unwrap();
        session.messages.insert(
            chat_id,
            vec![
                (1_700_000_000, Message::theirs(11, "Sender", "one", "10:00")),
                (1_700_000_060, Message::theirs(12, "Sender", "two", "10:01")),
            ],
        );
        session.rebuild_msg_index(chat_id);
        session.push_message(chat_id, 1_700_000_120, Message::mine(9_000_001, "echo", "…"), None);
        assert_eq!(session.message_position(chat_id, 9_000_001), Some(2));
        assert_eq!(session.message_position(chat_id, 11), Some(0));
        assert_eq!(session.message_position(chat_id, 12), Some(1));
        assert_eq!(
            session.message_position(chat_id, 424_242),
            None,
            "absence is still proven, not scanned into a duplicate-prone miss"
        );
        assert!(
            session.msg_index_complete.contains(&chat_id),
            "an append moves no row, so completeness survives it"
        );
        assert_eq!(session.messages[&chat_id].len(), 3);
    }

    /// The ephemeral index: a push registers its
    /// expiry, a re-note with a new expiry moves the entry, a
    /// drop removes it, and `take_due_ephemeral` hands out
    /// exactly the pairs whose time has come, earliest buckets
    /// first, leaving later ones indexed.
    #[test]
    pub(super) fn ephemeral_index_tracks_push_move_drop_and_due() {
        let (mut app, _tx, _ctx, _cmd_rx) = live_app();
        let chat_id = jid_id(CHAT_JID);
        let session = app.session.live.as_mut().unwrap();
        let mut timed = Message::mine(9_000_002, "timed", "10:00");
        timed.expires_at = 500;
        session.push_message(chat_id, 1_700_000_000, timed, None);
        session.push_message(
            chat_id,
            1_700_000_060,
            Message::mine(9_000_003, "plain", "10:01"),
            None,
        );
        assert_eq!(session.ephemeral_index.len(), 1, "only the timed message is indexed");
        assert!(session.take_due_ephemeral(499).is_empty(), "nothing is due before its second");
        // A re-note under a later expiry moves the entry.
        session.note_ephemeral(chat_id, 9_000_002, 500, 900);
        assert!(session.take_due_ephemeral(500).is_empty(), "the old bucket no longer holds it");
        // A drop removes the entry wherever it sits.
        session.drop_ephemeral(chat_id, 9_000_002);
        assert!(session.ephemeral_index.is_empty(), "a dropped message leaves no entry");
        // Due pairs come out at their second; later ones stay.
        session.note_ephemeral(chat_id, 9_000_002, 0, 900);
        session.note_ephemeral(chat_id, 9_000_003, 0, 1_200);
        assert_eq!(session.take_due_ephemeral(900), vec![(chat_id, 9_000_002)]);
        assert_eq!(session.ephemeral_index.len(), 1, "the later bucket stays indexed");
        assert_eq!(session.take_due_ephemeral(1_200), vec![(chat_id, 9_000_003)]);
    }

    /// Mirror paging: trimming a chat past the
    /// retention window keeps exactly the newest rows, the
    /// rebuilt index resolves every retained row at its real
    /// position and still proves a trimmed row absent, and
    /// the trimmed rows' companion state (ephemeral entries,
    /// media references) leaves with them. A chat the user
    /// paged is never trimmed.
    #[test]
    pub(super) fn trim_chat_window_keeps_newest_and_a_truthful_index() {
        let (mut app, _tx, _ctx, _cmd_rx) = live_app();
        let chat_id = jid_id(CHAT_JID);
        let total = MIRROR_RETENTION_BACKGROUND + 10;
        let session = app.session.live.as_mut().unwrap();
        let rows: Vec<(i64, Message)> = (0..total)
            .map(|i| {
                (1_700_000_000 + i as i64, Message::theirs(i as u64 + 1, "Sender", "x", "10:00"))
            })
            .collect();
        session.messages.insert(chat_id, rows);
        session.rebuild_msg_index(chat_id);
        // Companion state on the oldest row: an expiry entry
        // and a media reference, both scoped to that row.
        session.note_ephemeral(chat_id, 1, 0, 500);
        session.photo_refs.insert(
            1,
            backend::PhotoRef {
                direct_path: String::new(),
                media_key: Vec::new(),
                file_sha256: Vec::new(),
                file_enc_sha256: Vec::new(),
                file_length: 0,
            },
        );
        session.trim_chat_window(chat_id, None);
        let kept = &session.messages[&chat_id];
        assert_eq!(
            kept.len(),
            MIRROR_RETENTION_BACKGROUND,
            "exactly the background window is retained"
        );
        assert_eq!(kept.first().map(|(_, m)| m.id), Some(11), "the oldest rows left");
        assert_eq!(kept.last().map(|(_, m)| m.id), Some(total as u64), "the newest stayed");
        let kept_ids: Vec<u64> = kept.iter().map(|(_, m)| m.id).collect();
        for (pos, id) in kept_ids.iter().enumerate() {
            assert_eq!(
                session.message_position(chat_id, *id),
                Some(pos),
                "every retained row resolves at its position"
            );
        }
        assert_eq!(
            session.message_position(chat_id, 1),
            None,
            "a trimmed row is proven absent by the complete index"
        );
        assert!(session.msg_index_complete.contains(&chat_id));
        assert!(session.ephemeral_index.is_empty(), "the trimmed expiry entry is gone");
        assert!(!session.photo_refs.contains_key(&1), "the trimmed reference is gone");
        // A paged chat keeps its extended window whole.
        session.paged_chats.insert(chat_id);
        session.push_message(
            chat_id,
            1_700_100_000,
            Message::mine(9_000_009, "more", "10:09"),
            None,
        );
        assert_eq!(
            session.messages[&chat_id].len(),
            MIRROR_RETENTION_BACKGROUND + 1,
            "a user-extended window is not trimmed back"
        );
    }

    /// Harness: an app whose session has no store
    /// (it is away with a load worker that will never report),
    /// reopen coordinates pointing at a real archive file in a
    /// temp dir, and a pending load stamped as the caller asks.
    /// The load channel's sender comes back with the app: held,
    /// the load looks wedged; dropped, the worker looks dead.
    pub(super) fn app_with_doomed_load(
        expired: bool,
    ) -> (App, std::path::PathBuf, std::sync::mpsc::Sender<ArchiveLoad>) {
        let (mut app, _tx, _ctx, _cmd_rx) = live_app();
        let dir = std::env::temp_dir().join(format!(
            "whatNext-qc1642-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("archive.db");
        let key = [7u8; 32];
        // Create the archive the reopen must land on, then
        // close it: the reopen has to succeed against the real
        // file, not an in-memory stand-in.
        drop(store::Store::open(&path, &key).unwrap());
        app.session.archive_reopen = Some((path, key));
        app.session.live.as_mut().unwrap().store = None;
        let (load_tx, load_rx) = std::sync::mpsc::channel::<ArchiveLoad>();
        app.session.archive_load = Some(PendingArchiveLoad {
            rx: load_rx,
            gen: app.session.archive_load_gen,
            started: if expired {
                std::time::Instant::now()
                    - (ARCHIVE_LOAD_TIMEOUT + std::time::Duration::from_secs(1))
            } else {
                std::time::Instant::now()
            },
        });
        (app, dir, load_tx)
    }

    /// Watchdog path: a load that outlives the
    /// timeout settles as a failure, the failure stays visible
    /// as start state, and the store is reopened, so a write
    /// that would otherwise be silently skipped for the rest
    /// of the session now lands in the archive.
    #[test]
    pub(super) fn archive_load_watchdog_failure_reopens_the_store_for_writes() {
        let (mut app, dir, _load_tx) = app_with_doomed_load(true);
        app.poll_archive_load();
        assert!(app.session.archive_load.is_none(), "the doomed load is settled");
        assert!(app.session.live_start_error.is_some(), "the failure stays visible as start state");
        let store = app
            .session
            .live
            .as_ref()
            .unwrap()
            .store
            .as_ref()
            .expect("the failure path reopened a store");
        store.set_blocked_chats(&[42]).unwrap();
        assert_eq!(store.blocked_chats().unwrap(), Some(vec![42]), "the write landed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Worker-death path: the channel disconnects
    /// without a snapshot, and the same reopen restores the
    /// session's writes.
    #[test]
    pub(super) fn archive_load_worker_death_reopens_the_store_for_writes() {
        let (mut app, dir, load_tx) = app_with_doomed_load(false);
        drop(load_tx);
        app.poll_archive_load();
        assert!(app.session.archive_load.is_none(), "the dead load is settled");
        assert!(app.session.live_start_error.is_some(), "the failure stays visible as start state");
        let store = app
            .session
            .live
            .as_ref()
            .unwrap()
            .store
            .as_ref()
            .expect("the failure path reopened a store");
        store.set_blocked_chats(&[7]).unwrap();
        assert_eq!(store.blocked_chats().unwrap(), Some(vec![7]), "the write landed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    pub(super) fn sent_commands(
        cmd_rx: &std::sync::mpsc::Receiver<BackendCommand>,
    ) -> Vec<BackendCommand> {
        let mut out = Vec::new();
        while let Ok(cmd) = cmd_rx.try_recv() {
            out.push(cmd);
        }
        out
    }

    /// Parking the confirmation (what the account menu's Log out
    /// row does) sends nothing, and cancelling it (what the
    /// modal's Cancel, Escape and dim click do) sends nothing
    /// either: the disconnect exists only behind the confirm.
    #[test]
    pub(super) fn asking_and_cancelling_send_no_disconnect() {
        let (mut app, _tx, _ctx, cmd_rx) = live_app();
        assert!(app.can_log_out());
        app.shell.ui_confirm = Some(UiConfirm::LogOut);
        assert!(sent_commands(&cmd_rx).is_empty(), "asking must not send");
        app.shell.ui_confirm = None;
        assert!(sent_commands(&cmd_rx).is_empty(), "cancelling must not send");
        assert!(app.can_log_out(), "the session is untouched");
    }

    /// Confirming sends Disconnect exactly once: the request is
    /// latched on the session, so even a repeat call (a second
    /// confirm landing late) cannot send it again.
    #[test]
    pub(super) fn confirmed_log_out_sends_disconnect_exactly_once() {
        let (mut app, _tx, _ctx, cmd_rx) = live_app();
        app.log_out();
        let sent = sent_commands(&cmd_rx);
        assert_eq!(sent.len(), 1, "exactly one command: {sent:?}");
        assert!(matches!(sent[0], BackendCommand::Disconnect));
        let session = app.session.live.as_ref().unwrap();
        assert!(session.logout_requested);
        assert!(matches!(session.status, LinkStatus::LoggingOut));
        assert_eq!(app.shell.screen, Screen::Connect);
        assert!(!app.can_log_out(), "no second offer while one is in flight");
        app.log_out();
        assert!(sent_commands(&cmd_rx).is_empty(), "no second disconnect");
    }

    /// Starting a resync sends the command exactly once: the
    /// latch is claimed, so a repeat call while the run is in
    /// flight sends nothing, and the start leaves a Busy notice
    /// standing so the user sees the run begin.
    #[test]
    pub(super) fn resync_sends_once_and_latches_until_the_result() {
        let (mut app, _tx, _ctx, cmd_rx) = live_app();
        assert!(app.can_resync_app_state());
        app.start_app_state_resync();
        let sent = sent_commands(&cmd_rx);
        assert_eq!(sent.len(), 1, "exactly one command: {sent:?}");
        assert!(matches!(sent[0], BackendCommand::ResyncAppState));
        assert!(app.session.live.as_ref().unwrap().app_state_resyncing);
        assert_eq!(app.shell.notice.as_ref().map(|n| n.kind), Some(crate::state::NoticeKind::Busy));
        assert!(!app.can_resync_app_state(), "no second offer while one is running");
        app.start_app_state_resync();
        assert!(sent_commands(&cmd_rx).is_empty(), "no second command while latched");
    }

    /// A session that is not linked has no synced state to
    /// repair, and no session at all is a no-op: neither sends
    /// the resync command.
    #[test]
    pub(super) fn resync_refuses_sessions_that_are_not_linked() {
        let (mut app, _tx, _ctx, cmd_rx) = live_app();
        app.session.live.as_mut().unwrap().status = LinkStatus::WaitingQr;
        assert!(!app.can_resync_app_state());
        app.start_app_state_resync();
        assert!(sent_commands(&cmd_rx).is_empty());
        app.session.live = None;
        app.start_app_state_resync();
        assert!(app.session.live.is_none());
    }

    /// A session that lost its connection before ever
    /// linking cannot resync: it never held synced state.
    #[test]
    pub(super) fn resync_refuses_a_lost_session_that_never_linked() {
        let (mut app, _tx, _ctx, _cmd_rx) = live_app();
        app.session.live.as_mut().unwrap().status = LinkStatus::Lost("gone".to_owned());
        assert!(!app.can_resync_app_state());
    }

    /// A session that linked and then lost its connection
    /// keeps the action: the link record survives the drop.
    #[test]
    pub(super) fn resync_allows_a_lost_session_that_linked_before() {
        let (mut app, _tx, _ctx, _cmd_rx) = live_app();
        let session = app.session.live.as_mut().unwrap();
        session.status = LinkStatus::Lost("gone".to_owned());
        session.connected_at = Some(1_700_000_000);
        assert!(app.can_resync_app_state());
    }

    /// The completion event releases the latch and replaces
    /// the Busy notice with the success notice: the run the
    /// user started visibly finishes, and the action can run
    /// again.
    #[test]
    pub(super) fn resync_completion_releases_the_latch_and_reports_success() {
        let (mut app, tx, ctx, _cmd_rx) = live_app();
        app.start_app_state_resync();
        tx.send(BackendEvent::AppStateResynced).unwrap();
        drain_all(&mut app, &ctx);
        assert!(!app.session.live.as_ref().unwrap().app_state_resyncing);
        assert!(app.can_resync_app_state());
        assert_eq!(app.shell.notice.as_ref().map(|n| n.kind), Some(crate::state::NoticeKind::Info));
        assert_eq!(app.notice_str(), Some("Your account data was refreshed from the server."));
    }

    /// The failure event releases the latch too and surfaces
    /// the backend's words as an Error notice, so a failed run
    /// never leaves the action stuck disabled or the user
    /// without an answer.
    #[test]
    pub(super) fn resync_failure_releases_the_latch_and_reports_the_failure() {
        let (mut app, tx, ctx, _cmd_rx) = live_app();
        app.start_app_state_resync();
        tx.send(BackendEvent::AppStateResyncFailed {
            message: "Resyncing account data failed: connection lost".to_owned(),
        })
        .unwrap();
        drain_all(&mut app, &ctx);
        assert!(!app.session.live.as_ref().unwrap().app_state_resyncing);
        assert!(app.can_resync_app_state());
        assert_eq!(
            app.shell.notice.as_ref().map(|n| n.kind),
            Some(crate::state::NoticeKind::Error)
        );
        assert!(
            app.notice_str().is_some_and(|s| s.contains("connection lost")),
            "the failure words reach the notice: {:?}",
            app.notice_str()
        );
    }

    /// A session that is not linked has nothing to unlink, and
    /// no session at all is a no-op: neither sends a command.
    #[test]
    pub(super) fn log_out_refuses_sessions_that_are_not_linked() {
        let (mut app, _tx, _ctx, cmd_rx) = live_app();
        app.session.live.as_mut().unwrap().status = LinkStatus::WaitingQr;
        assert!(!app.can_log_out());
        app.log_out();
        assert!(sent_commands(&cmd_rx).is_empty());
        app.session.live = None;
        app.log_out();
        assert!(app.session.live.is_none());
    }

    /// The fake backend answers Disconnect with LoggedOut and
    /// keeps running: applying the event shuts the fake down and
    /// tears the session down in the same pass, leaving the app
    /// on the connect screen's logged-out state with the ended
    /// account's data no longer presented.
    #[test]
    pub(super) fn fake_logout_event_tears_the_session_down() {
        let (mut app, tx, ctx, cmd_rx) = live_app();
        tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
            "fake-1",
            CHAT_JID,
            Some("Sender".to_owned()),
            "hello".to_owned(),
            1_700_000_000,
            false,
        )))
        .unwrap();
        drain_all(&mut app, &ctx);
        assert!(!app.chatlist.chats.is_empty(), "the chat mirror is populated");
        app.log_out();
        let _ = sent_commands(&cmd_rx);
        tx.send(BackendEvent::LoggedOut).unwrap();
        drain_all(&mut app, &ctx);
        let sent = sent_commands(&cmd_rx);
        assert!(
            sent.iter().any(|c| matches!(c, BackendCommand::Shutdown)),
            "the fake is shut down so its supervisor exits: {sent:?}"
        );
        assert!(app.session.live.is_none(), "the session is dropped");
        assert!(app.session.logged_out);
        assert_eq!(app.shell.screen, Screen::Connect);
        assert!(app.chatlist.chats.is_empty(), "no stale chats presented as live");
        assert!(
            matches!(app.connect_qr(), ConnectQr::LoggedOut),
            "the connect gate shows the logged-out state, not the demo panel"
        );
    }

    /// A logout tears the new-chat panel down with the
    /// session: the panel may be open on the new-group flow
    /// with a draft built from the ended account's roster
    /// (picked participants and their contact snapshots, the
    /// group name, the picker search), and none of it may
    /// survive into the next account that links in this
    /// instance, which would otherwise see the previous
    /// account's picks and could submit their addresses
    /// under its own session.
    #[test]
    pub(super) fn logout_clears_the_new_chat_panel_and_group_draft() {
        let (mut app, tx, ctx, cmd_rx) = live_app();
        crate::rich_ui::group_create::start_new_group(&mut app);
        app.panels.groups.create_participants.push(crate::state::NewChatContact {
            name: "Sender".to_owned(),
            phone: "6281234567890".to_owned(),
            username: String::new(),
            chat_id: Some(1),
            jid: CHAT_JID.to_owned(),
            about: String::new(),
        });
        app.panels.groups.create_name = "Draft group".to_owned();
        app.panels.groups.create_search = "sen".to_owned();
        app.panels.groups.create_error = Some("stale error".to_owned());
        app.panels.new_chat.step = crate::state::NewChatStep::GroupInfo;
        app.panels.new_chat.search = "sen".to_owned();
        app.log_out();
        let _ = sent_commands(&cmd_rx);
        tx.send(BackendEvent::LoggedOut).unwrap();
        drain_all(&mut app, &ctx);
        assert!(app.session.live.is_none(), "the session is dropped");
        assert!(!app.panels.new_chat.open, "the panel is closed");
        assert_eq!(app.panels.new_chat.step, crate::state::NewChatStep::Picker);
        assert!(
            app.panels.groups.create_participants.is_empty(),
            "no picked participant survives the logout"
        );
        assert!(app.panels.groups.create_name.is_empty());
        assert!(app.panels.groups.create_search.is_empty());
        assert!(app.panels.groups.create_error.is_none());
        assert!(app.panels.new_chat.search.is_empty());
    }

    /// Logout drops the parked link with the session: a link
    /// parked for the ended account is never retried against
    /// the next one.
    #[test]
    pub(super) fn logout_drops_the_parked_link() {
        let (mut app, _tx, _ctx, _cmd_rx) = live_app();
        app.services.pending_link = Some("whatNext://chat/6281234567890@s.whatsapp.net".to_owned());
        app.end_live_session();
        assert!(app.session.live.is_none(), "the session is dropped");
        assert!(app.services.pending_link.is_none(), "logout clears the parked link");
    }

    /// A link parked while the session was still starting is
    /// dropped too: the session is already gone, so there is
    /// nothing for the retry to act on.
    #[test]
    pub(super) fn logout_drops_a_link_parked_before_the_session_started() {
        let (mut app, _tx, _ctx, _cmd_rx) = live_app();
        app.session.live = None;
        app.services.pending_link = Some("whatNext://join/AbC123xYz9876543210qWe".to_owned());
        app.end_live_session();
        assert!(app.services.pending_link.is_none(), "logout clears the parked link");
    }

    /// Logout drops the inbox files with the session: a link a
    /// second process forwarded but no poll drained yet must
    /// not be taken by the next account's first poll. The
    /// fixture runs against the machine's real data dir, so
    /// the file's presence is retried once before the logout:
    /// a parallel test's poll could consume it first, which
    /// still proves the discard either way.
    #[test]
    pub(super) fn logout_drops_the_forwarded_link_files() {
        let (mut app, _tx, _ctx, _cmd_rx) = live_app();
        let home = backend::data_dir();
        let _ =
            crate::deep_link::forward_link(&home, "whatNext://chat/6281234567890@s.whatsapp.net");
        if !crate::deep_link::inbox_has_files(&home) {
            let _ = crate::deep_link::forward_link(
                &home,
                "whatNext://chat/6281234567890@s.whatsapp.net",
            );
        }
        app.end_live_session();
        assert!(
            !crate::deep_link::inbox_has_files(&home),
            "logout discards the forwarded link files"
        );
        crate::deep_link::discard_link_inbox(&home);
    }

    /// The real backend reports a deregistration failure AFTER
    /// the LoggedOut event and then ends its run. Both events
    /// are applied before the teardown, so the failure wording
    /// reaches the notice instead of a clean "logged out" claim,
    /// and the closed channel then drops the session.
    #[test]
    pub(super) fn deregistration_failure_is_shown_before_the_teardown() {
        let (mut app, tx, ctx, _cmd_rx) = live_app();
        app.session.live.as_mut().unwrap().fake = false;
        app.log_out();
        tx.send(BackendEvent::LoggedOut).unwrap();
        tx.send(BackendEvent::Error {
            message: "Logging out did not reach the server: offline. \
                      This device may still appear linked on your phone."
                .to_owned(),
        })
        .unwrap();
        drop(tx);
        drain_all(&mut app, &ctx);
        let notice = app.notice_str().unwrap_or_default().to_owned();
        assert!(
            notice.contains("still appear linked on your phone"),
            "the deregistration failure is the visible outcome: {notice}"
        );
        assert!(app.session.live.is_none(), "the ended session is dropped");
        assert!(app.session.logged_out);
        assert_eq!(app.shell.screen, Screen::Connect);
    }

    /// A logout from the phone side carries no local request:
    /// the session stands while the backend is still reporting,
    /// and is torn down when its run ends (the channel closes).
    #[test]
    pub(super) fn phone_side_logout_tears_down_when_the_run_ends() {
        let (mut app, tx, ctx, _cmd_rx) = live_app();
        app.session.live.as_mut().unwrap().fake = false;
        tx.send(BackendEvent::LoggedOut).unwrap();
        drain_all(&mut app, &ctx);
        assert!(app.session.live.is_some(), "no teardown before the run ends");
        drop(tx);
        app.poll_backend(&ctx);
        assert!(app.session.live.is_none());
        assert!(app.session.logged_out);
        assert!(matches!(app.connect_qr(), ConnectQr::LoggedOut));
    }

    /// A closed channel with no logout behind it (the supervisor
    /// gave up after repeated crashes) must not drop the
    /// session: its failure state stays on screen.
    #[test]
    pub(super) fn channel_close_without_logout_keeps_the_session() {
        let (mut app, tx, ctx, _cmd_rx) = live_app();
        app.session.live.as_mut().unwrap().fake = false;
        app.session.live.as_mut().unwrap().status =
            LinkStatus::Failed("The connection failed twice and stopped.".to_owned());
        drop(tx);
        app.poll_backend(&ctx);
        assert!(app.session.live.is_some(), "the failure state is kept");
        assert!(!app.session.logged_out);
    }
}

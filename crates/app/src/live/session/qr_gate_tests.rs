//! The pairing gate: the connect screen may paint
//! a QR only from `ConnectQr::Live`, and that state must be
//! unreachable without a pairable session holding a current
//! server-issued payload. These tests pin the gate and the
//! payload lifecycle around it (receipt, expiry, clearing on
//! every session-ending transition). The incident they guard
//! against: a failed live start (database key unreadable) left
//! no session, and the connect screen painted a decorative
//! placeholder code with a waiting-for-scan status; WhatsApp's
//! scanner ignored it completely because it encoded nothing.

use super::*;
use crate::state::{App, Args};

/// One fresh data home per harness app, minted from a
/// process-wide counter so parallel tests never share a
/// settings file or an archive.
static TEST_HOME_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(super) fn app() -> (App, egui::Context, backend::DataDirGuard) {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    // The fixture is hermetic, like the chat-state routing
    // harness: it holds the data-dir lock for the whole test
    // (the returned guard) and pins a fresh home of its own.
    // Without that, the logged-out relink test resolved
    // whatever home a parallel fixture had pinned last, and
    // its fresh fake start opened that home's archive: a
    // locked, deleted, or differently keyed archive failed
    // the open, parked a live start error, and the gate read
    // StartFailed instead of Connecting (the parallel-only
    // flake this fixture shape fixes). The demo args keep
    // App::new from starting a real live session against the
    // home before the test owns the state.
    let mut guard = backend::acquire_data_dir_lock();
    let temp_home = std::env::temp_dir().join(format!(
        "whatNext-qr-gate-test-home-{}-{}",
        std::process::id(),
        TEST_HOME_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&temp_home);
    let _ = std::fs::create_dir_all(&temp_home);
    guard.set_home(temp_home.clone());
    backend::set_data_dir_override(Some(temp_home));
    let mut app = App::new(Args::for_test(), &ctx);
    app.session.live = None;
    app.session.live_mode = false;
    app.session.live_start_error = None;
    (app, ctx, guard)
}

pub(super) fn session(status: LinkStatus, with_payload: bool) -> LiveSession {
    let (cmd_tx, _cmd_rx) = std::sync::mpsc::channel::<BackendCommand>();
    let (_evt_tx, evt_rx) = std::sync::mpsc::channel::<BackendEvent>();
    let mut session = LiveSession {
        saved_contacts: std::collections::HashMap::new(),
        saved_contact_forms: std::collections::HashMap::new(),
        retired_contact_forms: std::collections::HashMap::new(),
        saved_contacts_report_step: 0,
        orphaned_contact_forms: std::collections::HashSet::new(),
        chat_positions: std::collections::HashMap::new(),
        roster_generation: 0,
        archive_starred_generation: 0,
        channels: BackendChannels { commands: cmd_tx, events: evt_rx },
        status,
        qr: None,
        qr_expires_at: None,
        pair_code: None,
        pair_code_at: None,
        passkey: None,
        passkey_ceremony: Default::default(),
        account: String::new(),
        meta_ai_jid: None,
        connected_at: None,
        syncing: false,
        sync_paused: false,
        sync_last_activity: None,
        synced_once: false,
        seeded_unread: std::collections::HashSet::new(),
        msg_index: HashMap::new(),
        msg_index_complete: std::collections::HashSet::new(),
        ephemeral_index: std::collections::BTreeMap::new(),
        store: None,
        pending_archive: None,
        jids: HashMap::new(),
        messages: HashMap::new(),
        times: HashMap::new(),
        fake: false,
        logout_requested: false,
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
        channel_directory_failures: 0,
        channel_directory_retry_at: None,
        channel_info_requested: std::collections::HashSet::new(),
        history_armed: std::collections::HashSet::new(),
        paged_chats: std::collections::HashSet::new(),
        paged_to_start: std::collections::HashSet::new(),
        history_boundary: std::collections::HashSet::new(),
        poll_ballots: HashMap::new(),
        event_ballots: HashMap::new(),
    };
    if with_payload {
        session.qr = Some(backend::qr_matrix("ref,noise,identity,adv,1").unwrap());
        session.qr_expires_at =
            Some(std::time::Instant::now() + std::time::Duration::from_secs(60));
    }
    session
}

#[test]
pub(super) fn no_session_and_no_error_is_demo() {
    let (app, _ctx, _guard) = app();
    assert!(matches!(app.connect_qr(), ConnectQr::Demo));
}

#[test]
pub(super) fn failed_start_is_reported_not_painted() {
    let (mut app, _ctx, _guard) = app();
    app.session.live_start_error = Some("the database key could not be read".to_owned());
    match app.connect_qr() {
        ConnectQr::StartFailed(message) => {
            assert!(message.contains("database key"));
        }
        _ => panic!("a failed start must surface as StartFailed"),
    }
}

#[test]
pub(super) fn failed_start_beats_a_leftover_session() {
    // A restart that aborts on the key leaves the previous
    // session struct in place; the newest fact is the failure,
    // and the gate must not resurrect the old payload.
    let (mut app, _ctx, _guard) = app();
    app.session.live = Some(session(LinkStatus::WaitingQr, true));
    app.session.live_start_error = Some("the database key could not be read".to_owned());
    assert!(matches!(app.connect_qr(), ConnectQr::StartFailed(_)));
}

#[test]
pub(super) fn pairable_status_without_payload_is_connecting() {
    let (mut app, _ctx, _guard) = app();
    app.session.live = Some(session(LinkStatus::Starting, false));
    assert!(matches!(app.connect_qr(), ConnectQr::Connecting));
    app.session.live = Some(session(LinkStatus::WaitingQr, false));
    assert!(matches!(app.connect_qr(), ConnectQr::Connecting));
}

#[test]
pub(super) fn pairable_status_with_payload_is_live() {
    let (mut app, _ctx, _guard) = app();
    app.session.live = Some(session(LinkStatus::WaitingQr, true));
    assert!(matches!(app.connect_qr(), ConnectQr::Live(_)));
    app.session.live = Some(session(LinkStatus::CodeReady, true));
    assert!(matches!(app.connect_qr(), ConnectQr::Live(_)));
}

#[test]
pub(super) fn down_session_holding_a_payload_is_never_live() {
    // The pin for the whole gate: whatever a session still
    // holds, a status that cannot pair must not reach the
    // painter. (The lifecycle handlers also clear the payload
    // on these transitions; the gate is the second wall.)
    let (mut app, _ctx, _guard) = app();
    for status in [
        LinkStatus::Failed("boom".to_owned()),
        LinkStatus::Lost("gone".to_owned()),
        LinkStatus::Crashed("dead".to_owned()),
        LinkStatus::LoggedOut,
        LinkStatus::Banned(401),
        LinkStatus::Linked,
    ] {
        app.session.live = Some(session(status, true));
        assert!(
            matches!(app.connect_qr(), ConnectQr::Unavailable(_)),
            "status {:?} must not be Live",
            app.session.live.as_ref().unwrap().status
        );
    }
}

#[test]
pub(super) fn qr_event_stores_payload_with_its_validity_window() {
    let (mut app, ctx, _guard) = app();
    app.session.live = Some(session(LinkStatus::Starting, false));
    let before = std::time::Instant::now();
    app.apply_event(
        &ctx,
        BackendEvent::QrCode {
            payload: "ref,noise,identity,adv,1".to_owned(),
            valid_for: std::time::Duration::from_secs(60),
        },
    );
    let live = app.session.live.as_ref().unwrap();
    assert_eq!(live.status, LinkStatus::WaitingQr);
    assert!(live.qr.is_some());
    let expires = live.qr_expires_at.expect("the window is stored");
    assert!(expires > before + std::time::Duration::from_secs(50));
    assert!(expires <= before + std::time::Duration::from_secs(61));
}

#[test]
pub(super) fn connection_loss_and_failure_clear_the_payload() {
    let (mut app, ctx, _guard) = app();
    app.session.live = Some(session(LinkStatus::WaitingQr, true));
    app.apply_event(&ctx, BackendEvent::ConnectionLost { reason: "stream ended".to_owned() });
    let live = app.session.live.as_ref().unwrap();
    assert!(matches!(live.status, LinkStatus::Lost(_)));
    assert!(live.qr.is_none() && live.qr_expires_at.is_none());

    app.session.live = Some(session(LinkStatus::WaitingQr, true));
    app.apply_event(&ctx, BackendEvent::Error { message: "socket closed".to_owned() });
    let live = app.session.live.as_ref().unwrap();
    assert!(matches!(live.status, LinkStatus::Failed(_)));
    assert!(live.qr.is_none() && live.qr_expires_at.is_none());
}

#[test]
pub(super) fn qr_expired_clears_payload_and_fails_the_attempt() {
    let (mut app, ctx, _guard) = app();
    app.session.live = Some(session(LinkStatus::WaitingQr, true));
    app.apply_event(&ctx, BackendEvent::QrExpired);
    let live = app.session.live.as_ref().unwrap();
    assert!(live.qr.is_none() && live.qr_expires_at.is_none());
    assert!(matches!(live.status, LinkStatus::Failed(_)));
}

#[test]
pub(super) fn qr_expired_keeps_a_pairing_code_flow_alive() {
    // The library leaves the connection up when a pair-code
    // flow is outstanding; the on-screen code must survive
    // the QR budget ending.
    let (mut app, ctx, _guard) = app();
    let mut s = session(LinkStatus::CodeReady, true);
    s.pair_code = Some("ABCD1234".to_owned());
    app.session.live = Some(s);
    app.apply_event(&ctx, BackendEvent::QrExpired);
    let live = app.session.live.as_ref().unwrap();
    assert!(live.qr.is_none());
    assert_eq!(live.status, LinkStatus::CodeReady);
    assert_eq!(live.pair_code.as_deref(), Some("ABCD1234"));
}

#[test]
pub(super) fn expiry_sweep_drops_only_a_past_due_payload() {
    let (mut app, _ctx, _guard) = app();
    let mut stale = session(LinkStatus::WaitingQr, true);
    stale.qr_expires_at = Some(std::time::Instant::now() - std::time::Duration::from_secs(1));
    app.session.live = Some(stale);
    app.sweep_qr_expiry();
    assert!(app.session.live.as_ref().unwrap().qr.is_none());

    app.session.live = Some(session(LinkStatus::WaitingQr, true));
    app.sweep_qr_expiry();
    assert!(app.session.live.as_ref().unwrap().qr.is_some());
}

/// Runs one frame whose only input is the
/// Ctrl+Alt+Shift+N new-group chord.
fn press_new_group_chord(app: &mut App, ctx: &egui::Context) {
    let chord =
        egui::Modifiers { command: true, ctrl: true, alt: true, shift: true, ..Default::default() };
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))),
        events: vec![
            egui::Event::ModifiersChanged(chord),
            egui::Event::Key {
                key: egui::Key::N,
                physical_key: Some(egui::Key::N),
                pressed: true,
                repeat: false,
                modifiers: chord,
            },
        ],
        ..Default::default()
    };
    let mut out = ctx.run_pass(input, |ctx| app.handle_shortcuts(ctx));
    out.textures_delta.clear();
}

/// The New Group chord switches screens (it lands on
/// Chats to open the flow), so while the connect gate
/// holds it must not fire: on the Connect screen,
/// unpaired, it would be a back door off the link flow,
/// the same bypass the gate holds FocusSearch and
/// OpenSettings for. Once linked, the same chord on the
/// same screen behaves as usual.
#[test]
pub(super) fn new_group_chord_is_held_by_the_connect_gate_until_linked() {
    let (mut app, ctx, _guard) = app();
    app.shell.screen = crate::state::Screen::Connect;
    press_new_group_chord(&mut app, &ctx);
    assert_eq!(app.shell.screen, crate::state::Screen::Connect);
    assert!(!app.panels.new_chat.open);
    app.session.live = Some(session(LinkStatus::Linked, false));
    press_new_group_chord(&mut app, &ctx);
    assert_eq!(app.shell.screen, crate::state::Screen::Chats);
    assert!(app.panels.new_chat.open);
    assert_eq!(app.panels.new_chat.step, crate::state::NewChatStep::GroupParticipants);
}

/// Runs one headless frame of the connect screen at the
/// rig viewport, so the screen's frame-driven behaviour
/// (the logged-out relink) is observable without a window.
fn draw_connect_once(app: &mut App, ctx: &egui::Context) {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))),
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.draw_connect(ui);
        });
    });
    out.textures_delta.clear();
}

/// A logged-out device returns to the plain login page: one
/// frame of the connect screen starts a fresh link on its
/// own, under the same backend kind the ended session used,
/// instead of parking on a "Link again" panel (P6-02).
#[test]
pub(super) fn logged_out_connect_screen_starts_a_fresh_link() {
    let (mut app, ctx, _guard) = app();
    app.session.live_mode = true;
    app.session.live_fake = true;
    app.session.live = None;
    app.session.logged_out = true;
    app.session.live_start_error = None;
    app.shell.screen = crate::state::Screen::Connect;
    draw_connect_once(&mut app, &ctx);
    let live = app.session.live.as_ref().expect("a fresh link starts");
    assert!(live.fake, "the relink restarts the fake backend");
    assert!(app.session.live_fake, "the backend kind is recorded");
    assert!(!app.session.logged_out, "the fresh link clears the flag");
    assert!(
        matches!(app.connect_qr(), ConnectQr::Connecting),
        "the plain login page waits for its QR, it shows no panel"
    );
}

/// The relink guard never loops: when the fresh start fails,
/// the error parks and the screen shows the retry prompt
/// instead of starting again every frame.
#[test]
pub(super) fn failed_relink_parks_instead_of_looping() {
    let (mut app, ctx, _guard) = app();
    app.session.live_mode = true;
    app.session.live_fake = true;
    app.session.live = None;
    app.session.logged_out = true;
    app.session.live_start_error = Some("the database key could not be read".to_owned());
    app.shell.screen = crate::state::Screen::Connect;
    draw_connect_once(&mut app, &ctx);
    assert!(app.session.live.is_none(), "no start is attempted over the parked error");
    assert!(
        matches!(app.connect_qr(), ConnectQr::StartFailed(_)),
        "the retry prompt owns the screen"
    );
}

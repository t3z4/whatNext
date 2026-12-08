//! Changed-state adoption tests: star, pin, mute, lock, delete and their failure restores, driven through the live harness.

use super::*;
use crate::state::{App, Args};

const GROUP_JID: &str = "120363001234567890@g.us";
const DM_JID: &str = "6281234567890@s.whatsapp.net";
const ALICE_JID: &str = "6281111111111@s.whatsapp.net";

/// An app in live mode on a hand-fed backend channel, the
/// same harness shape as the other live test modules.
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
        pending_archive: None,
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
        sync_paused: false,
        sync_last_activity: None,
        synced_once: false,
        sync_percent: None,
        sync_completed_at: None,
        seeded_unread: std::collections::HashSet::new(),
        msg_index: HashMap::new(),
        msg_index_complete: std::collections::HashSet::new(),
        ephemeral_index: std::collections::BTreeMap::new(),
        store: Some(store::Store::open_in_memory().unwrap()),
        jids: HashMap::new(),
        messages: HashMap::new(),
        times: HashMap::new(),
        fake: true,
        logout_requested: false,
        app_state_resyncing: false,
        flags: HashMap::new(),
        engaged_chats: std::collections::HashSet::new(),
        poll_ballots: HashMap::new(),
        event_ballots: HashMap::new(),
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

pub(super) fn sent_commands(
    cmd_rx: &std::sync::mpsc::Receiver<BackendCommand>,
) -> Vec<BackendCommand> {
    let mut out = Vec::new();
    while let Ok(cmd) = cmd_rx.try_recv() {
        out.push(cmd);
    }
    out
}

/// Feeds one message into the live mirror and opens its
/// chat, returning the app message ID.
pub(super) fn open_message(
    app: &mut App,
    tx: &std::sync::mpsc::Sender<BackendEvent>,
    ctx: &egui::Context,
    msg: LiveMessage,
) -> u64 {
    let chat_jid = msg.chat_jid.clone();
    let proto = msg.id.clone();
    tx.send(BackendEvent::MessageUpsert(msg)).unwrap();
    drain_all(app, ctx);
    app.chatlist.selected_chat = jid_id(&chat_jid);
    app.sync_conversation();
    message_id(&chat_jid, &proto)
}

pub(super) fn alice_group_message() -> LiveMessage {
    let mut msg = LiveMessage::text(
        "g1",
        GROUP_JID,
        Some("Alice".to_owned()),
        "hello group",
        1_700_000_000,
        false,
    );
    msg.sender_jid = Some(ALICE_JID.to_owned());
    msg
}

pub(super) fn alice_dm_message() -> LiveMessage {
    let mut msg =
        LiveMessage::text("d1", DM_JID, Some("Partner".to_owned()), "hi", 1_700_000_000, false);
    msg.sender_jid = Some(DM_JID.to_owned());
    msg
}

pub(super) fn archived_has(app: &App, chat_jid: &str, protocol_id: &str) -> bool {
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    store.messages(chat_jid).unwrap().iter().any(|(m, _)| m.id == protocol_id)
}

pub(super) fn notice_kind(app: &App) -> Option<crate::state::NoticeKind> {
    app.shell.notice.as_ref().map(|n| n.kind)
}

pub(super) fn mirror_flag(app: &App, chat_id: u64, mid: u64, pin: bool) -> bool {
    let mirror = app.session.live.as_ref().unwrap().messages.get(&chat_id).unwrap();
    let msg = &mirror.iter().find(|(_, m)| m.id == mid).unwrap().1;
    if pin {
        msg.pinned
    } else {
        msg.starred
    }
}

pub(super) fn view_flag(app: &App, mid: u64, pin: bool) -> bool {
    let msg = app.conversation.conversation.iter().find(|m| m.id == mid).unwrap();
    if pin {
        msg.pinned
    } else {
        msg.starred
    }
}

pub(super) fn archived_flags(app: &App, chat_jid: &str, protocol_id: &str) -> i64 {
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    store
        .messages(chat_jid)
        .unwrap()
        .into_iter()
        .find(|(m, _)| m.id == protocol_id)
        .expect("the message reached the archive")
        .1
}

pub(super) fn star_command(
    cmd_rx: &std::sync::mpsc::Receiver<BackendCommand>,
) -> (String, String, Option<String>, bool, bool) {
    let sent = sent_commands(cmd_rx);
    let found = sent.iter().find_map(|c| match c {
        BackendCommand::StarMessage { chat_jid, message_id, sender_jid, from_me, star } => {
            Some((chat_jid.clone(), message_id.clone(), sender_jid.clone(), *from_me, *star))
        }
        _ => None,
    });
    found.expect("a star command is sent")
}

pub(super) fn pin_command(
    cmd_rx: &std::sync::mpsc::Receiver<BackendCommand>,
) -> (String, String, Option<String>, bool, bool) {
    let sent = sent_commands(cmd_rx);
    let found = sent.iter().find_map(|c| match c {
        BackendCommand::PinMessage { chat_jid, message_id, sender_jid, from_me, pin, .. } => {
            Some((chat_jid.clone(), message_id.clone(), sender_jid.clone(), *from_me, *pin))
        }
        _ => None,
    });
    found.expect("a pin command is sent")
}

/// A group star names the participant who authored the
/// target message: the JID recorded for the message when it
/// arrived is what the command carries, not None.
#[test]
pub(super) fn group_star_names_the_message_author() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    app.toggle_star_message(mid);
    let (chat_jid, message_id, sender_jid, from_me, star) = star_command(&cmd_rx);
    assert_eq!(chat_jid, GROUP_JID);
    assert_eq!(message_id, "g1");
    assert_eq!(sender_jid.as_deref(), Some(ALICE_JID), "the author is named");
    assert!(!from_me);
    assert!(star);
    assert_eq!(
        app.conversation.pending_stars.get(&mid),
        Some(&false),
        "the change awaits settlement"
    );
}

/// A group pin follows the same author rule as the star.
#[test]
pub(super) fn group_pin_names_the_message_author() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    app.toggle_pin_message(mid, backend::PinDuration::Days7);
    let (chat_jid, message_id, sender_jid, from_me, pin) = pin_command(&cmd_rx);
    assert_eq!(chat_jid, GROUP_JID);
    assert_eq!(message_id, "g1");
    assert_eq!(sender_jid.as_deref(), Some(ALICE_JID), "the author is named");
    assert!(!from_me);
    assert!(pin);
    assert_eq!(
        app.conversation.pending_pins.get(&mid),
        Some(&false),
        "the change awaits settlement"
    );
}

/// Starring my own group message needs no sender: the
/// library resolves my group identity itself, and a sender
/// in my name could even be the wrong one (PN vs LID
/// addressing is the library's call).
#[test]
pub(super) fn own_group_star_omits_the_sender() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let msg = LiveMessage::text("g2", GROUP_JID, None, "my own", 1_700_000_000, true);
    let mid = open_message(&mut app, &tx, &ctx, msg);
    app.toggle_star_message(mid);
    let (_, _, sender_jid, from_me, _) = star_command(&cmd_rx);
    assert_eq!(sender_jid, None);
    assert!(from_me);
}

/// Direct-chat stars are unchanged: no sender is attached
/// even though the partner's JID is on record, because a DM
/// key carries no participant.
#[test]
pub(super) fn dm_star_carries_no_sender() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let mut msg =
        LiveMessage::text("d1", DM_JID, Some("Partner".to_owned()), "hi", 1_700_000_000, false);
    msg.sender_jid = Some(DM_JID.to_owned());
    let mid = open_message(&mut app, &tx, &ctx, msg);
    app.toggle_star_message(mid);
    let (chat_jid, _, sender_jid, from_me, _) = star_command(&cmd_rx);
    assert_eq!(chat_jid, DM_JID);
    assert_eq!(sender_jid, None);
    assert!(!from_me);
}

/// A star the backend reports as failed rolls the
/// optimistic state back everywhere it landed: the open
/// view, the session mirror, and the persisted archive
/// flag. The failure reaches the notice banner.
#[test]
pub(super) fn failed_group_star_rolls_back() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let chat_id = jid_id(GROUP_JID);
    let mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    app.toggle_star_message(mid);
    assert!(view_flag(&app, mid, false), "the optimistic star shows");
    assert!(mirror_flag(&app, chat_id, mid, false));
    assert_eq!(archived_flags(&app, GROUP_JID, "g1"), store::FLAG_STARRED);

    tx.send(BackendEvent::StarFailed {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "g1".to_owned(),
        message: "Starring failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(!view_flag(&app, mid, false), "the open view rolls back");
    assert!(!mirror_flag(&app, chat_id, mid, false), "the mirror rolls back");
    assert_eq!(archived_flags(&app, GROUP_JID, "g1"), 0, "the archive flag clears");
    assert!(!app.conversation.pending_stars.contains_key(&mid), "nothing stays pending");
    let notice = app.notice_str().unwrap_or_default().to_owned();
    assert!(notice.contains("Starring failed"), "the failure is surfaced: {notice}");
}

/// The pin counterpart: a refused pin restores the
/// unpinned state in the view, the mirror, and the archive.
#[test]
pub(super) fn failed_group_pin_rolls_back() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let chat_id = jid_id(GROUP_JID);
    let mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    app.toggle_pin_message(mid, backend::PinDuration::Days7);
    assert!(view_flag(&app, mid, true), "the optimistic pin shows");
    assert!(mirror_flag(&app, chat_id, mid, true));
    assert_eq!(archived_flags(&app, GROUP_JID, "g1"), store::FLAG_PINNED_MESSAGE);

    tx.send(BackendEvent::PinFailed {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "g1".to_owned(),
        message: "Pinning the message failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(!view_flag(&app, mid, true), "the open view rolls back");
    assert!(!mirror_flag(&app, chat_id, mid, true), "the mirror rolls back");
    assert_eq!(archived_flags(&app, GROUP_JID, "g1"), 0, "the archive flag clears");
    assert!(!app.conversation.pending_pins.contains_key(&mid), "nothing stays pending");
    let notice = app.notice_str().unwrap_or_default().to_owned();
    assert!(notice.contains("Pinning the message failed"), "the failure is surfaced: {notice}");
}

/// Section 24: revoking another member's group message
/// (the admin path) names the message's author in the
/// command, exactly like star and pin do; before this round
/// the revoke command carried no author at all, so the
/// library could only ever take the sender path.
#[test]
pub(super) fn admin_revoke_names_the_group_author() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    app.delete_for_everyone(mid);
    let sent = sent_commands(&cmd_rx);
    let revoke = sent.iter().find_map(|c| match c {
        BackendCommand::RevokeMessage { chat_jid, message_id, sender_jid, from_me } => {
            Some((chat_jid.clone(), message_id.clone(), sender_jid.clone(), *from_me))
        }
        _ => None,
    });
    assert_eq!(
        revoke.expect("a revoke command is sent"),
        (GROUP_JID.to_owned(), "g1".to_owned(), Some(ALICE_JID.to_owned()), false),
        "the revoke target names the author and the admin path"
    );
}

/// Section 24: delete for me removes the message from the
/// open view and the mirror at once, and the command names
/// the author and carries the archive timestamp.
#[test]
pub(super) fn delete_for_me_removes_and_sends() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let chat_id = jid_id(GROUP_JID);
    let mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    app.delete_for_me(mid);
    assert!(
        app.conversation.conversation.iter().all(|m| m.id != mid),
        "the message leaves the open view"
    );
    let mirror = app.session.live.as_ref().unwrap().messages.get(&chat_id).unwrap();
    assert!(mirror.iter().all(|(_, m)| m.id != mid), "and the session mirror");
    let sent = sent_commands(&cmd_rx);
    assert!(
        sent.iter().any(|c| matches!(
            c,
            BackendCommand::DeleteMessageForMe { chat_jid, message_id, sender_jid, message_timestamp, .. }
                if chat_jid == GROUP_JID
                    && message_id == "g1"
                    && sender_jid.as_deref() == Some(ALICE_JID)
                    && *message_timestamp == Some(1_700_000_000)
        )),
        "the command names the author and the archived timestamp: {sent:?}"
    );
}

/// The context menu's delete rows open the
/// DeleteForms choice dialog, the deletion's only
/// confirmation step: parking the dialog performs
/// nothing, and picking the everyone form in it is what
/// deletes. The pick recomputes eligibility, so this
/// test parks the account as a group admin, the state
/// the menu required to offer the form at all.
#[test]
pub(super) fn delete_for_everyone_pick_performs_the_delete() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    let _ = sent_commands(&cmd_rx);
    let chat_id = app.chatlist.selected_chat;
    app.panels.groups.own_admin.insert(chat_id, true);
    app.conversation.menu_choice = Some(crate::state::MenuChoice::DeleteForms {
        msg_id: mid,
        chat_id,
        everyone: true,
        for_me: true,
    });
    assert!(
        app.conversation.conversation.iter().find(|m| m.id == mid).is_some_and(|m| !m.deleted),
        "nothing is deleted before the pick"
    );
    assert!(sent_commands(&cmd_rx).is_empty(), "no command leaves before the pick");
    app.apply_delete_pick(mid, chat_id, true);
    assert!(
        app.conversation.conversation.iter().find(|m| m.id == mid).is_some_and(|m| m.deleted),
        "the pick performs the deletion"
    );
    let sent = sent_commands(&cmd_rx);
    assert!(
        sent.iter().any(|c| matches!(
            c,
            BackendCommand::RevokeMessage { message_id, .. } if message_id == "g1"
        )),
        "the pick sends the revoke: {sent:?}"
    );
}

/// The same one-step discipline on the for-me form:
/// the parked dialog performs nothing, and the pick
/// removes the message and sends the command.
#[test]
pub(super) fn delete_for_me_pick_performs_the_delete() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    let _ = sent_commands(&cmd_rx);
    let chat_id = app.chatlist.selected_chat;
    app.conversation.menu_choice = Some(crate::state::MenuChoice::DeleteForms {
        msg_id: mid,
        chat_id,
        everyone: true,
        for_me: true,
    });
    assert!(
        app.conversation.conversation.iter().any(|m| m.id == mid),
        "the message stands before the pick"
    );
    assert!(sent_commands(&cmd_rx).is_empty(), "no command leaves before the pick");
    app.apply_delete_pick(mid, chat_id, false);
    assert!(
        app.conversation.conversation.iter().all(|m| m.id != mid),
        "the pick removes the message"
    );
    let sent = sent_commands(&cmd_rx);
    assert!(
        sent.iter().any(|c| matches!(
            c,
            BackendCommand::DeleteMessageForMe { message_id, .. } if message_id == "g1"
        )),
        "the pick sends the delete-for-me command: {sent:?}"
    );
}

/// Section 24: keeping a disappearing message applies at
/// once (view, archive flag, command), and a KeepFailed
/// rolls all three back, the star discipline exactly.
#[test]
pub(super) fn keep_toggle_applies_and_failed_keep_rolls_back() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let mut msg = alice_group_message();
    msg.expires_at = 1_700_003_600;
    let mid = open_message(&mut app, &tx, &ctx, msg);
    app.toggle_keep_message(mid);
    assert!(
        app.conversation.conversation.iter().find(|m| m.id == mid).is_some_and(|m| m.kept),
        "the optimistic keep shows"
    );
    assert_eq!(archived_flags(&app, GROUP_JID, "g1"), store::FLAG_KEPT);
    let sent = sent_commands(&cmd_rx);
    assert!(
        sent.iter().any(|c| matches!(
            c,
            BackendCommand::KeepMessage { message_id, keep, .. } if message_id == "g1" && *keep
        )),
        "the keep command is sent: {sent:?}"
    );

    tx.send(BackendEvent::KeepFailed {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "g1".to_owned(),
        message: "Keeping the message failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        !app.conversation.conversation.iter().find(|m| m.id == mid).is_some_and(|m| m.kept),
        "the view rolls back"
    );
    assert_eq!(archived_flags(&app, GROUP_JID, "g1"), 0, "the archive flag clears");
    assert!(!app.conversation.pending_keeps.contains_key(&mid), "nothing stays pending");
}

/// Section 24: a keep made on another device arrives as a
/// MessageKept report and lands in the view and the
/// archive without any command of mine.
#[test]
pub(super) fn kept_report_from_the_server_lands() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let mut msg = alice_group_message();
    msg.expires_at = 1_700_003_600;
    let mid = open_message(&mut app, &tx, &ctx, msg);
    tx.send(BackendEvent::MessageKept {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "g1".to_owned(),
        kept: true,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        app.conversation.conversation.iter().find(|m| m.id == mid).is_some_and(|m| m.kept),
        "the reported keep shows"
    );
    assert_eq!(archived_flags(&app, GROUP_JID, "g1"), store::FLAG_KEPT);
}

/// Section 24: mark as unread raises the badge at once,
/// persists it in the archive, and sends the read-state
/// command (never a receipt).
#[test]
pub(super) fn mark_unread_raises_and_persists_the_badge() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    let _ = mid;
    let chat_id = jid_id(GROUP_JID);
    // Start from a known read state, whatever the arrival
    // itself did to the badge.
    app.apply_chat_read_changed(chat_id, true, 0);
    assert_eq!(app.chatlist.chats.iter().find(|c| c.id == chat_id).map_or(9, |c| c.unread), 0);
    app.mark_chat_unread(chat_id);
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == chat_id).map_or(0, |c| c.unread),
        1,
        "the badge floors at one"
    );
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let archived = store.chats().unwrap();
    assert_eq!(
        archived.iter().find(|c| c.jid == GROUP_JID).map_or(0, |c| c.unread),
        1,
        "the archive row carries the badge"
    );
    let sent = sent_commands(&cmd_rx);
    assert!(
        sent.iter().any(
            |c| matches!(c, BackendCommand::MarkChatUnread { chat_jid } if chat_jid == GROUP_JID)
        ),
        "the mark-unread command is sent: {sent:?}"
    );
}

/// Section 24: a timed mute carries its end in the mirror
/// and the archive, sends MuteUntil in milliseconds, and
/// lifts itself when the end passes.
#[test]
pub(super) fn timed_mute_sets_end_and_lifts_when_it_passes() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let _mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    let chat_id = jid_id(GROUP_JID);
    app.apply_mute_for(chat_id, MuteChoice::Hours8);
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert!(chat.muted);
    let until = chat.mute_until;
    let now = unix_now_secs();
    assert!(until > now && until <= now + 8 * 3_600, "the end is 8 hours out: {until} vs {now}");
    let sent = sent_commands(&cmd_rx);
    assert!(
        sent.iter().any(|c| matches!(
            c,
            BackendCommand::ChatAction { action: ChatAction::MuteUntil(ms), .. }
                if *ms == i64::try_from(until).unwrap_or(0) * 1000
        )),
        "the wire end is the mirror end in milliseconds: {sent:?}"
    );
    app.lift_expired_mutes(until);
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert!(!chat.muted && chat.mute_until == 0, "the mute lifts itself at its end");
}

/// Section 24: clearing is ack-gated. The command goes out
/// with the keep-starred choice and a Busy notice shows,
/// but nothing is removed until the server confirms; the
/// confirmation then keeps the starred message and drops
/// the rest.
#[test]
pub(super) fn clear_chat_keeps_starred_when_asked() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let mut starred = alice_group_message();
    starred.starred = true;
    let mid = open_message(&mut app, &tx, &ctx, starred);
    let mut other = alice_group_message();
    other.id = "g2".to_owned();
    let mid2 = open_message(&mut app, &tx, &ctx, other);
    let chat_id = jid_id(GROUP_JID);
    app.clear_chat(chat_id, true);
    let sent = sent_commands(&cmd_rx);
    assert!(
        sent.iter().any(|c| matches!(
            c,
            BackendCommand::ClearChat { chat_jid, keep_starred } if chat_jid == GROUP_JID && *keep_starred
        )),
        "the clear command carries the keep-starred choice: {sent:?}"
    );
    assert!(notice_kind(&app) == Some(crate::state::NoticeKind::Busy), "the wait is announced");
    assert!(
        app.conversation.conversation.iter().any(|m| m.id == mid2),
        "nothing is cleared before the server answers"
    );
    tx.send(BackendEvent::ChatCleared {
        chat_jid: GROUP_JID.to_owned(),
        delete_starred: false,
        last_message_timestamp: None,
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.conversation.conversation.iter().any(|m| m.id == mid), "the starred message stays");
    assert!(app.conversation.conversation.iter().all(|m| m.id != mid2), "the rest is cleared");
    assert!(app.conversation.pending_clears.is_empty(), "the wait is settled");
}

/// Section 24: a failed clear destroys nothing: every
/// message stays, in the view and in the archive, and the
/// failure is the notice.
#[test]
pub(super) fn clear_chat_failure_keeps_everything() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    let chat_id = jid_id(GROUP_JID);
    app.clear_chat(chat_id, false);
    tx.send(BackendEvent::ClearChatFailed {
        chat_jid: GROUP_JID.to_owned(),
        message: "Clearing the chat failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.conversation.conversation.iter().any(|m| m.id == mid), "the message survives");
    assert!(archived_has(&app, GROUP_JID, "g1"), "the archive row survives");
    assert!(notice_kind(&app) == Some(crate::state::NoticeKind::Error), "the failure is announced");
    assert!(app.conversation.pending_clears.is_empty(), "the wait is settled");
}

/// Section 24: deleting a chat is ack-gated too: the chat
/// stays in the list until the server confirms the delete.
#[test]
pub(super) fn delete_chat_removes_and_sends() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let _mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    let chat_id = jid_id(GROUP_JID);
    assert!(app.chatlist.chats.iter().any(|c| c.id == chat_id));
    app.delete_chat(chat_id);
    let sent = sent_commands(&cmd_rx);
    assert!(
        sent.iter()
            .any(|c| matches!(c, BackendCommand::DeleteChat { chat_jid } if chat_jid == GROUP_JID)),
        "the delete command is sent: {sent:?}"
    );
    assert!(
        app.chatlist.chats.iter().any(|c| c.id == chat_id),
        "the chat stays until the server confirms"
    );
    tx.send(BackendEvent::ChatDeleted {
        chat_jid: GROUP_JID.to_owned(),
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.chatlist.chats.iter().all(|c| c.id != chat_id), "the chat leaves the list");
    assert!(app.conversation.pending_chat_deletes.is_empty(), "the wait is settled");
}

/// Section 24: a failed delete keeps the chat, its
/// messages, and its archive rows.
#[test]
pub(super) fn delete_chat_failure_keeps_the_chat() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let _mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    let chat_id = jid_id(GROUP_JID);
    app.delete_chat(chat_id);
    tx.send(BackendEvent::DeleteChatFailed {
        chat_jid: GROUP_JID.to_owned(),
        message: "Deleting the chat failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.chatlist.chats.iter().any(|c| c.id == chat_id), "the chat stays");
    assert!(archived_has(&app, GROUP_JID, "g1"), "its messages stay");
    assert!(notice_kind(&app) == Some(crate::state::NoticeKind::Error), "the failure is announced");
}

/// Section 24, RIF-254: the header menu's Clear chat row,
/// the chat-list row menu and the profile dock all park the
/// same confirmation, and confirming it must send the clear
/// command: a parked confirmation that sends nothing is the
/// dead row the owner reported. Nothing goes out before the
/// confirm, and the confirmation then keeps the starred
/// message, drops the rest, and leaves the chat listed.
#[test]
pub(super) fn confirming_the_parked_clear_chat_sends_the_command() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let mut starred = alice_group_message();
    starred.starred = true;
    let mid = open_message(&mut app, &tx, &ctx, starred);
    let mut other = alice_group_message();
    other.id = "g2".to_owned();
    let mid2 = open_message(&mut app, &tx, &ctx, other);
    let chat_id = jid_id(GROUP_JID);
    // Opening the group conversation fetches its member
    // list: drain that setup command, so the parking
    // assertion below reads only what parking itself sends.
    let _ = sent_commands(&cmd_rx);
    // The menu rows' effect, exactly: park the confirmation.
    app.shell.ui_confirm =
        Some(crate::state::UiConfirm::ClearChat { chat_id, name: "Alice group".to_owned() });
    assert!(cmd_rx.try_recv().is_err(), "parking the confirmation sends nothing");
    app.shell.clear_keep_starred = true;
    app.execute_ui_confirm(&ctx);
    let sent = sent_commands(&cmd_rx);
    assert!(
        sent.iter().any(|c| matches!(
            c,
            BackendCommand::ClearChat { chat_jid, keep_starred } if chat_jid == GROUP_JID && *keep_starred
        )),
        "confirming sends the clear with the keep-starred choice: {sent:?}"
    );
    tx.send(BackendEvent::ChatCleared {
        chat_jid: GROUP_JID.to_owned(),
        delete_starred: false,
        last_message_timestamp: None,
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.chatlist.chats.iter().any(|c| c.id == chat_id), "the chat stays in the list");
    assert!(app.conversation.conversation.iter().any(|m| m.id == mid), "the starred message stays");
    assert!(app.conversation.conversation.iter().all(|m| m.id != mid2), "the rest is cleared");
}

/// Section 24, RIF-254: the same parked-confirmation rule
/// for Delete chat: confirming sends the delete command, and
/// the server's confirmation then takes the chat out of the
/// list. A parked confirmation that sends nothing is the
/// dead row the owner reported.
#[test]
pub(super) fn confirming_the_parked_delete_chat_sends_the_command() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let _mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    let chat_id = jid_id(GROUP_JID);
    assert!(app.chatlist.chats.iter().any(|c| c.id == chat_id));
    app.shell.ui_confirm =
        Some(crate::state::UiConfirm::DeleteChat { chat_id, name: "Alice group".to_owned() });
    assert!(cmd_rx.try_recv().is_err(), "parking the confirmation sends nothing");
    app.execute_ui_confirm(&ctx);
    let sent = sent_commands(&cmd_rx);
    assert!(
        sent.iter()
            .any(|c| matches!(c, BackendCommand::DeleteChat { chat_jid } if chat_jid == GROUP_JID)),
        "confirming sends the delete: {sent:?}"
    );
    assert!(
        app.chatlist.chats.iter().any(|c| c.id == chat_id),
        "the chat stays until the server confirms"
    );
    tx.send(BackendEvent::ChatDeleted {
        chat_jid: GROUP_JID.to_owned(),
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.chatlist.chats.iter().all(|c| c.id != chat_id), "the chat leaves the list");
}

/// Section 24: a failed timed mute restores the exact
/// previous state (unmuted, no end), and a failed unmute of
/// a timed mute restores the end with it.
#[test]
pub(super) fn failed_chat_action_restores_the_mute_snapshot() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let _mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    let chat_id = jid_id(GROUP_JID);
    app.apply_mute_for(chat_id, MuteChoice::Hours8);
    let until = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().mute_until;
    assert!(until > 0);
    tx.send(BackendEvent::ChatActionFailed {
        chat_jid: GROUP_JID.to_owned(),
        action: backend::ChatAction::MuteUntil(1),
        message: "Changing the chat failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert!(!chat.muted && chat.mute_until == 0, "the failed mute rolls back fully");
    assert!(notice_kind(&app) == Some(crate::state::NoticeKind::Error));
    // And the other direction: a settled timed mute whose
    // unmute fails keeps its end.
    app.apply_mute_for(chat_id, MuteChoice::Hours8);
    let until = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().mute_until;
    tx.send(BackendEvent::MuteChanged {
        chat_jid: GROUP_JID.to_owned(),
        muted: true,
        mute_until: i64::try_from(until).unwrap_or(0),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.conversation.pending_chat_actions.is_empty(), "the report settles the mute");
    app.apply_chat_action(chat_id, false, false, false);
    tx.send(BackendEvent::ChatActionFailed {
        chat_jid: GROUP_JID.to_owned(),
        action: backend::ChatAction::Unmute,
        message: "Changing the chat failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert!(chat.muted && chat.mute_until == until, "the failed unmute restores the timed mute");
}

/// Section 24: mark-as-unread rolls the badge back when
/// the server refuses it.
#[test]
pub(super) fn failed_mark_unread_restores_the_badge() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let _mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    let chat_id = jid_id(GROUP_JID);
    app.apply_chat_read_changed(chat_id, true, 0);
    app.mark_chat_unread(chat_id);
    assert_eq!(app.chatlist.chats.iter().find(|c| c.id == chat_id).map_or(0, |c| c.unread), 1);
    tx.send(BackendEvent::MarkUnreadFailed {
        chat_jid: GROUP_JID.to_owned(),
        message: "Marking the chat unread failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == chat_id).map_or(9, |c| c.unread),
        0,
        "the badge rolls back"
    );
    assert!(notice_kind(&app) == Some(crate::state::NoticeKind::Error));
}

/// Section 24: a block settles when the server's blocklist
/// confirms it (silently: the flipped state is the feedback),
/// and a failed block restores the set.
#[test]
pub(super) fn block_waits_for_the_blocklist_and_rolls_back_on_failure() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let _mid = open_message(&mut app, &tx, &ctx, alice_dm_message());
    let chat_id = jid_id(DM_JID);
    app.shell.notice = None;
    app.toggle_block_contact(chat_id);
    assert!(app.session.blocked_chats.contains(&chat_id), "the set flips at once");
    assert!(app.shell.notice.is_none(), "no success is claimed before the server answers");
    tx.send(BackendEvent::Blocklist(vec![DM_JID.to_owned()])).unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        app.shell.notice.is_none(),
        "the confirmation is silent too, the state shows it: {:?}",
        app.shell.notice
    );
    // Unblock, then fail it: the contact stays blocked.
    app.toggle_block_contact(chat_id);
    assert!(!app.session.blocked_chats.contains(&chat_id));
    tx.send(BackendEvent::BlockFailed {
        chat_jid: DM_JID.to_owned(),
        message: "Changing the block failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.session.blocked_chats.contains(&chat_id), "the failed unblock restores the block");
    assert!(notice_kind(&app) == Some(crate::state::NoticeKind::Error));
}

/// Section 24: a group info save applies its title only
/// when the backend confirms it; a failure keeps the old
/// title and says so.
#[test]
pub(super) fn group_info_save_waits_for_confirmation() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let _mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    let chat_id = jid_id(GROUP_JID);
    let old_title = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().title.clone();
    app.panels.group_subject_edit = "Renamed Group".to_owned();
    app.panels.group_desc_edit = String::new();
    app.shell.notice = None;
    app.save_group_info(chat_id);
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().title,
        old_title,
        "the title does not move at click time"
    );
    assert!(app.shell.notice.is_none(), "nothing is claimed at click time");
    tx.send(BackendEvent::GroupInfoFailed {
        chat_jid: GROUP_JID.to_owned(),
        message: "Saving the group info failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().title, old_title);
    assert!(notice_kind(&app) == Some(crate::state::NoticeKind::Error));
    app.save_group_info(chat_id);
    tx.send(BackendEvent::GroupInfoSaved { chat_jid: GROUP_JID.to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().title,
        "Renamed Group",
        "the confirmed save applies the title"
    );
    assert!(app.shell.notice.is_none(), "the confirmed save is silent, the title shows it");
}

/// Section 24: a failed leave restores the row the
/// optimistic archive took out of the archived view.
#[test]
pub(super) fn failed_leave_restores_the_row() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let _mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    let chat_id = jid_id(GROUP_JID);
    app.leave_group(chat_id);
    assert!(app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().archived);
    tx.send(BackendEvent::LeaveGroupFailed {
        chat_jid: GROUP_JID.to_owned(),
        message: "Leaving the group failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        !app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().archived,
        "the failed leave un-archives the row"
    );
    assert!(notice_kind(&app) == Some(crate::state::NoticeKind::Error));
}

/// The optimistic archive in
/// leave_group flips a filter input, so it must bump the
/// roster generation: the left group leaves the All view
/// and appears under Archived without waiting for an
/// unrelated roster change.
#[test]
pub(super) fn leave_group_bumps_the_roster_generation_and_moves_the_chat() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let _mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    let chat_id = jid_id(GROUP_JID);
    let visible_ids = |app: &App| -> Vec<u64> {
        let indices: Vec<usize> = app.visible_chats().iter().copied().collect();
        indices.iter().map(|&index| app.chatlist.chats[index].id).collect()
    };
    app.chatlist.filter = core::filter::ChatFilter::All;
    assert!(visible_ids(&app).contains(&chat_id), "the group starts in All");
    let before = app.session.live.as_ref().unwrap().roster_generation;
    app.leave_group(chat_id);
    assert_eq!(
        app.session.live.as_ref().unwrap().roster_generation,
        before + 1,
        "the optimistic archive bumps the roster generation once"
    );
    assert!(!visible_ids(&app).contains(&chat_id), "the left group leaves All");
    app.chatlist.filter = core::filter::ChatFilter::Archived;
    assert!(visible_ids(&app).contains(&chat_id), "the left group appears under Archived");
    // Leaving again does not flip the flag, so it does
    // not bump again.
    app.leave_group(chat_id);
    assert_eq!(
        app.session.live.as_ref().unwrap().roster_generation,
        before + 1,
        "a leave that flips nothing bumps nothing"
    );
}

/// Section 24: a failed timer change restores the
/// previous duration quietly.
#[test]
pub(super) fn failed_timer_restores_the_previous_duration() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let _mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    let chat_id = jid_id(GROUP_JID);
    app.set_disappearing_timer(chat_id, 86_400);
    assert_eq!(app.ephemeral_secs_of(chat_id), 86_400);
    tx.send(BackendEvent::DisappearingTimerFailed {
        chat_jid: GROUP_JID.to_owned(),
        message: "Changing the timer failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.ephemeral_secs_of(chat_id), 0, "the timer rolls back");
    assert!(notice_kind(&app) == Some(crate::state::NoticeKind::Error));
}

/// Section 24: a failed edit restores the original body,
/// and a failed revoke restores the message itself.
#[test]
pub(super) fn failed_edit_and_revoke_restore_the_message() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let mut mine = alice_group_message();
    mine.sender = None;
    mine.from_me = true;
    let mid = open_message(&mut app, &tx, &ctx, mine);
    let original = app.conversation.conversation.iter().find(|m| m.id == mid).unwrap().body.clone();
    app.apply_edit(mid, "a corrected body");
    assert_eq!(
        app.conversation.conversation.iter().find(|m| m.id == mid).unwrap().body,
        "a corrected body"
    );
    tx.send(BackendEvent::EditMessageFailed {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "g1".to_owned(),
        message: "Editing the message failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let msg = app.conversation.conversation.iter().find(|m| m.id == mid).unwrap();
    assert_eq!(msg.body, original, "the failed edit restores the body");
    assert!(!msg.edited, "and the edited mark");
    app.delete_for_everyone(mid);
    assert!(app.conversation.conversation.iter().find(|m| m.id == mid).unwrap().deleted);
    tx.send(BackendEvent::RevokeMessageFailed {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "g1".to_owned(),
        message: "Deleting the message failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        !app.conversation.conversation.iter().find(|m| m.id == mid).unwrap().deleted,
        "the failed revoke restores the message"
    );
}

/// Section 24: a failed delete-for-me restores the
/// message everywhere the optimistic removal took it
/// from: the view, the mirror, and the archive.
#[test]
pub(super) fn failed_delete_for_me_restores_the_message() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    app.delete_for_me(mid);
    assert!(
        app.conversation.conversation.iter().all(|m| m.id != mid),
        "the removal applies at once"
    );
    tx.send(BackendEvent::DeleteForMeFailed {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "g1".to_owned(),
        message: "Deleting the message failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.conversation.conversation.iter().any(|m| m.id == mid), "the view gets it back");
    assert!(archived_has(&app, GROUP_JID, "g1"), "the archive gets it back");
    assert!(notice_kind(&app) == Some(crate::state::NoticeKind::Error));
    assert!(app.conversation.pending_delete_for_me.is_empty(), "the wait is settled");
}

/// Section 24: a failed poll vote restores my previous
/// selection in the view, and the notice names the
/// failure.
#[test]
pub(super) fn failed_poll_vote_restores_my_selection() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let mut poll = alice_group_message();
    poll.kind = backend::LiveMessageKind::Poll {
        question: "Lunch?".to_owned(),
        options: vec![("Deli".to_owned(), 1), ("Sushi".to_owned(), 0)],
        multiple: false,
        my_votes: vec![0],
        correct: None,
    };
    let mid = open_message(&mut app, &tx, &ctx, poll);
    let my_votes =
        |app: &App| match &app.conversation.conversation.iter().find(|m| m.id == mid).unwrap().kind
        {
            MessageKind::Poll { ref my_votes, .. } => my_votes.clone(),
            _ => panic!("not a poll"),
        };
    app.vote_poll(mid, 1);
    assert_eq!(my_votes(&app), vec![1], "the vote applies at once");
    tx.send(BackendEvent::PollVoteFailed {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "g1".to_owned(),
        message: "Voting failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(my_votes(&app), vec![0], "the failed vote restores my selection");
    assert!(notice_kind(&app) == Some(crate::state::NoticeKind::Error));
    assert!(app.conversation.pending_poll_votes.is_empty(), "the wait is settled");
}

fn alice_event_message() -> LiveMessage {
    let mut msg = alice_group_message();
    msg.kind = backend::LiveMessageKind::Event {
        name: "Sunday hike".to_owned(),
        description: String::new(),
        start_time: 1_700_086_400,
        end_time: 0,
        location: "Trailhead".to_owned(),
        join_link: String::new(),
        scheduled_call: false,
        extra_guests: false,
        canceled: false,
        my_rsvp: None,
        going: 0,
        maybe: 0,
        not_going: 0,
    };
    msg.event_secret = Some(vec![5u8; 32]);
    msg.event_creator = Some(ALICE_JID.to_owned());
    msg
}

fn view_event(app: &App, mid: u64) -> (Option<core::model::EventRsvp>, u32, String) {
    match &app.conversation.conversation.iter().find(|m| m.id == mid).unwrap().kind {
        MessageKind::Event { my_rsvp, going, name, .. } => (*my_rsvp, *going, name.clone()),
        _ => panic!("not an event"),
    }
}

/// P7 section 27: a failed RSVP restores my previous
/// answer (here: none) and the tally that came with it.
#[test]
pub(super) fn failed_event_rsvp_restores_my_answer() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let mid = open_message(&mut app, &tx, &ctx, alice_event_message());
    app.respond_event(mid, core::model::EventRsvp::Going, None);
    assert_eq!(
        view_event(&app, mid).0,
        Some(core::model::EventRsvp::Going),
        "the answer applies at once"
    );
    assert_eq!(view_event(&app, mid).1, 1, "and counts at once");
    tx.send(BackendEvent::EventRespondFailed {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "g1".to_owned(),
        message: "Answering failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(view_event(&app, mid).0, None, "the failed RSVP restores my answer");
    assert_eq!(view_event(&app, mid).1, 0, "and the tally");
    assert!(notice_kind(&app) == Some(crate::state::NoticeKind::Error));
    assert!(app.conversation.pending_event_rsvps.is_empty(), "the wait is settled");
}

/// a poll vote whose dispatch
/// fails applies nothing, locally or durably, and arms
/// no rollback wait.
#[test]
pub(super) fn a_poll_vote_on_a_dead_channel_applies_nothing() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let mut poll = alice_group_message();
    poll.kind = backend::LiveMessageKind::Poll {
        question: "Lunch?".to_owned(),
        options: vec![("Deli".to_owned(), 1), ("Sushi".to_owned(), 0)],
        multiple: false,
        my_votes: vec![0],
        correct: None,
    };
    let mid = open_message(&mut app, &tx, &ctx, poll);
    drop(cmd_rx);
    app.vote_poll(mid, 1);
    let votes = match &app.conversation.conversation.iter().find(|m| m.id == mid).unwrap().kind {
        MessageKind::Poll { ref my_votes, .. } => my_votes.clone(),
        _ => panic!("not a poll"),
    };
    assert_eq!(votes, vec![0], "a vote that never left must not apply");
    assert!(app.conversation.pending_poll_votes.is_empty(), "and no rollback wait is armed");
}

/// an event RSVP whose dispatch
/// fails applies nothing and arms no rollback wait.
#[test]
pub(super) fn an_event_rsvp_on_a_dead_channel_applies_nothing() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let mid = open_message(&mut app, &tx, &ctx, alice_event_message());
    drop(cmd_rx);
    app.respond_event(mid, core::model::EventRsvp::Going, None);
    assert_eq!(view_event(&app, mid).0, None, "an RSVP that never left must not apply");
    assert!(app.conversation.pending_event_rsvps.is_empty(), "and no rollback wait is armed");
}

/// an event
/// edit whose dispatch fails applies nothing, in the
/// conversation, the mirror or the archive, and arms no
/// rollback wait; the cancel leg follows the same rule.
/// Both legs drive my own event through the form's Save
/// path (open_event_edit + submit_event_edit) and
/// cancel_event, the callers of apply_event_fields.
#[test]
pub(super) fn an_event_edit_on_a_dead_channel_applies_nothing() {
    let event_fields = |msg: &core::model::Message| -> (String, bool) {
        match &msg.kind {
            MessageKind::Event { name, canceled, .. } => (name.clone(), *canceled),
            _ => panic!("not an event"),
        }
    };
    let mirror_event = |app: &App, chat_id: u64, mid: u64| -> (String, bool) {
        let mirror = app.session.live.as_ref().unwrap().messages.get(&chat_id).unwrap();
        event_fields(&mirror.iter().find(|(_, m)| m.id == mid).unwrap().1)
    };
    let archived_event = |app: &App| -> (String, bool) {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        let row = store
            .messages(GROUP_JID)
            .unwrap()
            .into_iter()
            .find(|(m, _)| m.id == "g1")
            .expect("the event reached the archive");
        match &row.0.kind {
            backend::LiveMessageKind::Event { name, canceled, .. } => (name.clone(), *canceled),
            _ => panic!("not an archived event"),
        }
    };
    // Edit leg: rename my event to a phantom name.
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let mut mine = alice_event_message();
    mine.from_me = true;
    let mid = open_message(&mut app, &tx, &ctx, mine);
    let chat_id = jid_id(GROUP_JID);
    assert_eq!(archived_event(&app).0, "Sunday hike", "control: the archive holds the event");
    drop(cmd_rx);
    app.open_event_edit(mid);
    app.conversation.event_edit_draft.as_mut().unwrap().2.name = "Phantom".to_owned();
    app.submit_event_edit();
    assert_eq!(view_event(&app, mid).2, "Sunday hike", "the conversation keeps the name");
    assert_eq!(mirror_event(&app, chat_id, mid).0, "Sunday hike", "the mirror keeps the name");
    assert_eq!(archived_event(&app).0, "Sunday hike", "the archive keeps the name");
    assert!(app.conversation.pending_event_edits.is_empty(), "and no rollback wait is armed");
    // Cancel leg: cancel my event on a dead channel.
    let (mut app2, tx2, ctx2, cmd_rx2) = live_app();
    let mut mine2 = alice_event_message();
    mine2.from_me = true;
    let mid2 = open_message(&mut app2, &tx2, &ctx2, mine2);
    drop(cmd_rx2);
    app2.cancel_event(chat_id, mid2);
    let view = app2.conversation.conversation.iter().find(|m| m.id == mid2).unwrap();
    assert_eq!(event_fields(view), ("Sunday hike".to_owned(), false), "the view is not canceled");
    assert_eq!(
        mirror_event(&app2, chat_id, mid2),
        ("Sunday hike".to_owned(), false),
        "the mirror is not canceled"
    );
    assert_eq!(
        archived_event(&app2),
        ("Sunday hike".to_owned(), false),
        "the archive is not canceled"
    );
    assert!(app2.conversation.pending_event_edits.is_empty(), "and no rollback wait is armed");
}

/// P7: another participant's answer lands on the tallies.
#[test]
pub(super) fn incoming_event_response_counts_the_ballot() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let mid = open_message(&mut app, &tx, &ctx, alice_event_message());
    tx.send(BackendEvent::EventResponse {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "g1".to_owned(),
        responder_jid: "10000000007@s.whatsapp.net".to_owned(),
        from_me: false,
        response: backend::EventRsvp::Going,
        extra_guest_count: None,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(view_event(&app, mid).1, 1, "the ballot counts");
    assert_eq!(view_event(&app, mid).0, None, "it is not my answer");
}

/// P7 section 27: a failed edit restores the event's
/// previous fields in the view.
#[test]
pub(super) fn failed_event_edit_restores_the_fields() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let mut mine = alice_event_message();
    mine.from_me = true;
    let mid = open_message(&mut app, &tx, &ctx, mine);
    app.open_event_edit(mid);
    app.conversation.event_edit_draft.as_mut().unwrap().2.name = "Sunday hike (moved)".to_owned();
    app.submit_event_edit();
    assert_eq!(view_event(&app, mid).2, "Sunday hike (moved)", "the edit applies at once");
    tx.send(BackendEvent::EventEditFailed {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "g1".to_owned(),
        message: "Editing failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(view_event(&app, mid).2, "Sunday hike", "the failed edit restores the name");
    assert!(notice_kind(&app) == Some(crate::state::NoticeKind::Error));
    assert!(app.conversation.pending_event_edits.is_empty(), "the wait is settled");
}

/// A pin made on another device arrives as a
/// MessagePinChanged report and lands on the message in
/// the view, the mirror, and the archive.
#[test]
pub(super) fn server_pin_change_lands_on_the_message() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    let chat_id = jid_id(GROUP_JID);
    tx.send(BackendEvent::MessagePinChanged {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "g1".to_owned(),
        pinned: true,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(view_flag(&app, mid, true), "the view shows the pin");
    assert!(mirror_flag(&app, chat_id, mid, true), "the mirror shows the pin");
    assert_eq!(archived_flags(&app, GROUP_JID, "g1"), store::FLAG_PINNED_MESSAGE);
    tx.send(BackendEvent::MessagePinChanged {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "g1".to_owned(),
        pinned: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(!view_flag(&app, mid, true), "the unpin lands too");
}

/// The status broadcast address never becomes a chat:
/// neither a chat upsert nor a message filed under it
/// creates a fake "status" DM.
#[test]
pub(super) fn status_broadcast_never_becomes_a_chat() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::ChatUpsert(LiveChat {
        jid: "status@broadcast".to_owned(),
        title: "status".to_owned(),
        kind: LiveChatKind::Dm,
        preview: "a status".to_owned(),
        preview_sender: None,
        timestamp: 1_700_000_000,
        unread: 1,
        unread_reported: false,
        archived: false,
        locked: false,
        pinned: false,
        ephemeral_secs: 0,
        muted: false,
        mute_until: 0,
        parent_jid: None,
        is_parent: false,
        from_history: false,
    }))
    .unwrap();
    let mut status_msg = alice_dm_message();
    status_msg.chat_jid = "status@broadcast".to_owned();
    tx.send(BackendEvent::MessageUpsert(status_msg)).unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        app.chatlist.chats.iter().all(|c| c.title != "status"),
        "no status chat exists: {:?}",
        app.chatlist.chats.iter().map(|c| &c.title).collect::<Vec<_>>()
    );
    assert!(
        !app.session.live.as_ref().unwrap().messages.contains_key(&jid_id("status@broadcast")),
        "no mirror is kept under the broadcast address"
    );
}

/// A timed mute survives message-arrival upserts, which
/// report mute_until 0 without knowing better; the merged
/// row keeps the end in the view and the archive.
#[test]
pub(super) fn timed_mute_survives_arrival_upserts() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let _mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    let chat_id = jid_id(GROUP_JID);
    app.apply_mute_for(chat_id, MuteChoice::Hours8);
    let until = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().mute_until;
    tx.send(BackendEvent::ChatUpsert(LiveChat {
        jid: GROUP_JID.to_owned(),
        title: "Group".to_owned(),
        kind: LiveChatKind::Group,
        preview: "new message".to_owned(),
        preview_sender: None,
        timestamp: 1_700_000_060,
        unread: 0,
        unread_reported: false,
        archived: false,
        locked: false,
        pinned: false,
        ephemeral_secs: 0,
        muted: false,
        mute_until: 0,
        parent_jid: None,
        is_parent: false,
        from_history: false,
    }))
    .unwrap();
    drain_all(&mut app, &ctx);
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert!(chat.muted && chat.mute_until == until, "the timed mute keeps its end");
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let archived = store.chats().unwrap();
    let row = archived.iter().find(|c| c.jid == GROUP_JID).unwrap();
    assert_eq!(row.mute_until, i64::try_from(until).unwrap_or(0), "the archive keeps it too");
}

/// The dock's Report row opens the spam-report
/// confirmation for the chat's latest incoming message,
/// and refuses honestly when there is nothing to report.
#[test]
pub(super) fn report_chat_opens_the_spam_confirmation() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let mid = open_message(&mut app, &tx, &ctx, alice_dm_message());
    let chat_id = jid_id(DM_JID);
    app.report_chat(chat_id);
    assert!(
        matches!(
            app.shell.ui_confirm,
            Some(crate::state::UiConfirm::ReportSpam { chat_id: c, msg_id: m, .. })
                if c == chat_id && m == mid
        ),
        "the confirmation names the latest incoming message: {:?}",
        app.shell.ui_confirm.as_ref().map(|_| "other")
    );
    // A chat with no incoming message: an honest refusal,
    // no modal that could only fail.
    let (mut app2, tx2, ctx2, _rx2) = live_app();
    let mut mine = alice_dm_message();
    mine.sender = None;
    mine.from_me = true;
    let _ = open_message(&mut app2, &tx2, &ctx2, mine);
    app2.report_chat(chat_id);
    assert!(app2.shell.ui_confirm.is_none(), "no confirmation opens");
    assert!(notice_kind(&app2) == Some(crate::state::NoticeKind::Error), "the refusal is spoken");
}

/// A received voice note renders the waveform its payload
/// carried; a payload without one renders the neutral
/// flat form, never a shape derived from the caption.
#[test]
pub(super) fn voice_waveform_comes_from_the_wire_or_is_neutral() {
    let bars = voice_waveform_bars(Some(&[0, 128, 255]));
    assert_eq!(bars.len(), 3);
    assert!(bars[0] < bars[1] && bars[1] < bars[2], "the bars follow the bytes: {bars:?}");
    let flat = voice_waveform_bars(None);
    assert!(flat.iter().all(|b| *b == flat[0]), "no payload, one flat height");
    let mut msg = alice_dm_message();
    msg.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Voice,
        caption: String::new(),
        seconds: 3,
        size_bytes: 10,
    };
    msg.voice_waveform = Some(vec![255, 0]);
    let converted = to_message_with_flags(&msg, 0);
    match converted.kind {
        MessageKind::Voice { waveform, .. } => {
            assert_eq!(waveform.len(), 2);
            assert!(waveform[0] > waveform[1], "the wire shape survives conversion");
        }
        other => panic!("expected a voice message, got {other:?}"),
    }
}

/// Section 24: the pin command carries the duration the
/// menu picked, not a fixed one.
#[test]
pub(super) fn pin_command_carries_the_chosen_duration() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    app.toggle_pin_message(mid, backend::PinDuration::Hours24);
    let sent = sent_commands(&cmd_rx);
    assert!(
        sent.iter().any(|c| matches!(
            c,
            BackendCommand::PinMessage { duration: backend::PinDuration::Hours24, .. }
        )),
        "the 24-hour duration reaches the command: {sent:?}"
    );
}

/// Rolling back an *unstar* restores the star the server
/// had confirmed before, not an empty state.
#[test]
pub(super) fn failed_unstar_restores_the_star() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let chat_id = jid_id(GROUP_JID);
    let mut msg = alice_group_message();
    msg.starred = true;
    let mid = open_message(&mut app, &tx, &ctx, msg);
    assert!(view_flag(&app, mid, false), "the message starts starred");

    app.toggle_star_message(mid);
    assert!(!view_flag(&app, mid, false), "the optimistic unstar shows");
    assert_eq!(app.conversation.pending_stars.get(&mid), Some(&true));

    tx.send(BackendEvent::StarFailed {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "g1".to_owned(),
        message: "Starring failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(view_flag(&app, mid, false), "the confirmed star is restored");
    assert!(mirror_flag(&app, chat_id, mid, false));
    assert_eq!(archived_flags(&app, GROUP_JID, "g1"), store::FLAG_STARRED);
    assert!(!app.conversation.pending_stars.contains_key(&mid), "nothing stays pending");
}

/// A server report of the star settles the pending change:
/// the value stays, and the snapshot is gone, so a later
/// failure report for a different change starts from the
/// confirmed state.
#[test]
pub(super) fn server_star_report_confirms_the_pending_change() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let chat_id = jid_id(GROUP_JID);
    let mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    app.toggle_star_message(mid);
    assert!(app.conversation.pending_stars.contains_key(&mid));

    tx.send(BackendEvent::StarChanged {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "g1".to_owned(),
        starred: true,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(mirror_flag(&app, chat_id, mid, false), "the star stands");
    assert!(!app.conversation.pending_stars.contains_key(&mid), "the report confirms the change");
}

/// An upsert that already carries the pinned state settles
/// a pending pin (the pin has no report event of its own):
/// the value stays and the snapshot is gone.
#[test]
pub(super) fn pin_upsert_confirms_the_pending_change() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let chat_id = jid_id(GROUP_JID);
    let mid = open_message(&mut app, &tx, &ctx, alice_group_message());
    app.toggle_pin_message(mid, backend::PinDuration::Days7);
    assert!(app.conversation.pending_pins.contains_key(&mid));

    let mut confirmed = alice_group_message();
    confirmed.pinned = true;
    tx.send(BackendEvent::MessageUpsert(confirmed)).unwrap();
    drain_all(&mut app, &ctx);
    assert!(mirror_flag(&app, chat_id, mid, true), "the pin stands");
    assert!(!app.conversation.pending_pins.contains_key(&mid), "the upsert confirms the change");
}

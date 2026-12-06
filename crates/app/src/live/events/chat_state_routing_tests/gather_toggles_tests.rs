// Chat-state routing tests: gather and toggle flows (blocklist, lock, mute, media).

/// Section 25: the ZIP gather issues one fetch at a time on the item's own rail, settles the item when the
/// answering event lands, and hands the completed collection to the writer, whose ZIP holds the transcript, the gathered media, and a manifest that accounts for the item that failed.
#[test]
pub(super) fn zip_gather_fetches_settles_and_writes() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    let chat_id = jid_id(CHAT_JID);
    let photo_mid = message_id(CHAT_JID, "ph-1");
    let doc_mid = message_id(CHAT_JID, "dc-1");
    app.session.live.as_mut().unwrap().jids.insert(chat_id, CHAT_JID.to_owned());
    app.session.protocol_ids.insert(photo_mid, "ph-1".to_owned());
    app.session.protocol_ids.insert(doc_mid, "dc-1".to_owned());
    let item = |msg_id: u64, kind: ZipKind, file_name: &str| ZipItem {
        msg_id,
        kind,
        file_name: file_name.to_owned(),
        stamp: "14 November 2026 · 10:00".to_owned(),
        sender: "Ana".to_owned(),
        caption: String::new(),
        state: ZipItemState::Pending,
    };
    app.session.zip_gather = Some(ZipGather {
        chat_id,
        chat_title: "Ana".to_owned(),
        file_base: "whatNext-chat-ana.md".to_owned(),
        transcript: "# Ana\n".to_owned(),
        message_count: 2,
        items: vec![
            item(photo_mid, ZipKind::Photo, "001-photo.jpg"),
            item(doc_mid, ZipKind::Document, "002-document.pdf"),
        ],
        waiting: None,
        wait_started: 0.0,
    });
    // One fetch at a time: the photo goes first.
    app.zip_gather_advance(0.0);
    assert!(matches!(cmd_rx.try_recv(), Ok(BackendCommand::FetchPhoto { .. })));
    assert_eq!(app.session.zip_gather.as_ref().unwrap().waiting, Some(photo_mid));
    // Its bytes settle it; the document's download follows.
    tx.send(BackendEvent::PhotoBytes {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "ph-1".to_owned(),
        bytes: vec![1, 2, 3],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.zip_gather_advance(1.0);
    assert!(matches!(cmd_rx.try_recv(), Ok(BackendCommand::DownloadMedia { .. })));
    // The document's download fails with the typed
    // failure carrying its message id: the item settles as
    // missing, the export still completes, and no error notice hijacks the export's own arc.
    tx.send(BackendEvent::MediaDownloadFailed {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "dc-1".to_owned(),
        message: "media not found".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.zip_gather_advance(2.0);
    assert!(app.session.zip_gather.is_none(), "every item settled, the gather finished");
    let rx = app.session.zip_export_rx.take().expect("the writer was armed");
    let path = rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("the writer answered")
        .expect("the write succeeded");
    let file = std::fs::File::open(&path).unwrap();
    let mut archive = ::zip::ZipArchive::new(file).unwrap();
    let names: Vec<String> = archive.file_names().map(str::to_owned).collect();
    assert!(names.contains(&"chat.md".to_owned()), "{names:?}");
    assert!(names.contains(&"media/001-photo.jpg".to_owned()), "{names:?}");
    assert!(names.contains(&"manifest.txt".to_owned()), "{names:?}");
    let mut manifest = String::new();
    {
        use std::io::Read as _;
        archive.by_name("manifest.txt").unwrap().read_to_string(&mut manifest).unwrap();
    }
    assert!(manifest.contains("media/001-photo.jpg"), "{manifest}");
    assert!(manifest.contains("Not included:"), "{manifest}");
    assert!(manifest.contains("media not found"), "{manifest}");
    let _ = std::fs::remove_file(&path);
}

/// Section 25: a fetch that never answers is settled by
/// the watchdog instead of stalling the export forever.
#[test]
pub(super) fn zip_gather_watchdog_settles_a_silent_fetch() {
    let (mut app, _tx, _ctx, cmd_rx, _data_dir_guard) = live_app();
    let chat_id = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "ph-9");
    app.session.live.as_mut().unwrap().jids.insert(chat_id, CHAT_JID.to_owned());
    app.session.protocol_ids.insert(mid, "ph-9".to_owned());
    app.session.zip_gather = Some(ZipGather {
        chat_id,
        chat_title: "Ana".to_owned(),
        file_base: "whatNext-chat-ana.md".to_owned(),
        transcript: "# Ana\n".to_owned(),
        message_count: 1,
        items: vec![ZipItem {
            msg_id: mid,
            kind: ZipKind::Photo,
            file_name: "001-photo.jpg".to_owned(),
            stamp: "14 November 2026 · 10:00".to_owned(),
            sender: "Ana".to_owned(),
            caption: String::new(),
            state: ZipItemState::Pending,
        }],
        waiting: None,
        wait_started: 0.0,
    });
    app.zip_gather_advance(0.0);
    assert!(matches!(cmd_rx.try_recv(), Ok(BackendCommand::FetchPhoto { .. })));
    // Twenty-one seconds of silence: the item settles as
    // missing and the export completes without the photo.
    app.zip_gather_advance(21.0);
    assert!(app.session.zip_gather.is_none());
    let rx = app.session.zip_export_rx.take().expect("the writer was armed");
    let path = rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("the writer answered")
        .expect("the write succeeded");
    let _ = std::fs::remove_file(&path);
}

/// A ZIP fetch whose dispatch fails on a dead command channel must settle
/// its item Missing at once.
#[test]
pub(super) fn zip_fetch_on_a_dead_channel_settles_missing_at_once() {
    let gather = |chat_id: u64, mid: u64| ZipGather {
        chat_id,
        chat_title: "Ana".to_owned(),
        file_base: "whatNext-chat-ana.md".to_owned(),
        transcript: "# Ana\n".to_owned(),
        message_count: 1,
        items: vec![ZipItem {
            msg_id: mid,
            kind: ZipKind::Photo,
            file_name: "001-photo.jpg".to_owned(),
            stamp: "14 November 2026 · 10:00".to_owned(),
            sender: "Ana".to_owned(),
            caption: String::new(),
            state: ZipItemState::Pending,
        }],
        waiting: None,
        wait_started: 0.0,
    };
    let chat_id = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "ph-9");
    // Control: on a live channel the same staging issues
    // the fetch and arms the wait, exactly as the shipped
    // watchdog test constructs it.
    let (mut app, _tx, _ctx, cmd_rx, _data_dir_guard) = live_app();
    app.session.live.as_mut().unwrap().jids.insert(chat_id, CHAT_JID.to_owned());
    app.session.protocol_ids.insert(mid, "ph-9".to_owned());
    app.session.zip_gather = Some(gather(chat_id, mid));
    app.zip_gather_advance(0.0);
    assert!(matches!(cmd_rx.try_recv(), Ok(BackendCommand::FetchPhoto { .. })));
    assert_eq!(app.session.zip_gather.as_ref().unwrap().waiting, Some(mid));
    // Discriminating: the command channel is dead, so the
    // fetch never leaves. The item must settle Missing
    // immediately and the gather must finish (the writer
    // armed) with no clock advance at all.
    let (mut app, _tx, _ctx, cmd_rx, _data_dir_guard) = live_app();
    app.session.live.as_mut().unwrap().jids.insert(chat_id, CHAT_JID.to_owned());
    app.session.protocol_ids.insert(mid, "ph-9".to_owned());
    app.session.zip_gather = Some(gather(chat_id, mid));
    drop(cmd_rx);
    app.zip_gather_advance(0.0);
    assert!(
        app.session.zip_gather.is_none(),
        "a fetch that never left must not arm the gather's wait"
    );
    let rx = app.session.zip_export_rx.take().expect("the writer was armed");
    let path = rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("the writer answered")
        .expect("the write succeeded");
    // The manifest accounts for the item as not included,
    // and it must not blame the phone for a dispatch that
    // failed locally.
    let file = std::fs::File::open(&path).unwrap();
    let mut archive = ::zip::ZipArchive::new(file).unwrap();
    let mut manifest = String::new();
    {
        use std::io::Read as _;
        archive.by_name("manifest.txt").unwrap().read_to_string(&mut manifest).unwrap();
    }
    assert!(manifest.contains("Not included:"), "{manifest}");
    assert!(!manifest.contains("the phone did not answer"), "{manifest}");
    let _ = std::fs::remove_file(&path);
}

/// A participant add whose
/// follow-up member refresh fails to dispatch must not
/// strand the state armed around that refresh. The op's
/// main command is outcome-gated, but the
/// refresh goes through the discarding `send_backend` and
/// the Busy notice is set after it, so when the backend
/// dies between the two sends, the dispatch error is
/// overwritten by a Busy nothing can clear, the
/// add-awaiting flag settles only in a GroupMembers event
/// arm the failed dispatch can never produce, the cached
/// member list is already dropped, and the dock never
/// re-asks because `members_requested` still holds the
/// chat.
#[test]
pub(super) fn participant_add_refresh_dispatch_failure_strands_nothing() {
    const GROUP_JID: &str = "120363000000000002@g.us";
    const ADDR: &str = "+62000";
    let chat_id = jid_id(GROUP_JID);
    // Control: with a live channel the op dispatches the
    // participant command and then the refresh, in that
    // order, and arms the awaiting state and the Busy
    // notice the GroupMembers answer will settle.
    let (mut app, _tx, _ctx, cmd_rx, _data_dir_guard) = live_app();
    app.session.live.as_mut().unwrap().jids.insert(chat_id, GROUP_JID.to_owned());
    app.panels.groups.share_history = false;
    app.group_participant_op(chat_id, Some(ADDR.to_owned()), backend::ParticipantOp::Add);
    assert!(matches!(cmd_rx.try_recv(), Ok(BackendCommand::GroupParticipants { .. })));
    assert!(matches!(cmd_rx.try_recv(), Ok(BackendCommand::FetchGroupMembers { .. })));
    assert_eq!(
        app.panels.groups.participant_add_awaiting,
        Some((chat_id, ADDR.to_owned())),
        "control: a dispatched add arms the awaiting state"
    );
    assert_eq!(
        app.shell.notice.as_ref().map(|n| n.text.as_str()),
        Some(crate::i18n::t("notice.updating_members").as_str()),
        "control: a dispatched add shows the Busy notice"
    );
    // Discriminating: the backend dies between the op's
    // two sends, so the participant command leaves and the
    // refresh dispatch fails. The failure is injected
    // deterministically at the refresh's own send (see
    // `fail_backend_send_after` in live::session): the
    // command channel is a plain std mpsc channel, so no
    // outside thread can drop the receiver between two
    // back-to-back sends on the op's thread (the previous
    // construction raced a spinning consumer against a 1
    // microsecond window and could not be produced on a
    // loaded machine in 200 attempts). The injected send
    // fails through send_backend_outcome's real error path
    // and the op's real outcome gating decides what
    // settles, on the first attempt, every run.
    let (mut app, _tx, _ctx, cmd_rx, _data_dir_guard) = live_app();
    app.session.live.as_mut().unwrap().jids.insert(chat_id, GROUP_JID.to_owned());
    app.panels.groups.share_history = false;
    app.panels.groups.live_members.insert(
        chat_id,
        vec![crate::state::MemberRow {
            address: "6281111111111@s.whatsapp.net".to_owned(),
            label: "Alice Johnson".to_owned(),
            detail: None,
            admin: false,
            member_label: None,
        }],
    );
    app.panels.groups.members_requested.insert(chat_id);
    crate::live::session::fail_backend_send_after(1);
    app.group_participant_op(chat_id, Some(ADDR.to_owned()), backend::ParticipantOp::Add);
    // The participant command itself left; the refresh
    // never did.
    assert!(
        matches!(cmd_rx.try_recv(), Ok(BackendCommand::GroupParticipants { .. })),
        "the participant op's own command is dispatched before the failure"
    );
    assert!(cmd_rx.try_recv().is_err(), "the refresh command never leaves when its dispatch fails");
    let app = app;
    // The dispatch error the failed refresh surfaced must
    // stand: no Busy notice may overwrite it.
    let notice = app.shell.notice.as_ref().expect("a notice stands");
    assert_eq!(
        notice.text,
        crate::i18n::t("notice.dispatch_failed"),
        "the refresh's dispatch error is not replaced by a Busy notice"
    );
    assert_ne!(notice.kind, crate::state::NoticeKind::Busy);
    // The awaiting flag must not be stranded against a
    // fetch that never left.
    assert_eq!(
        app.panels.groups.participant_add_awaiting, None,
        "the add-awaiting state settles when the refresh dispatch fails"
    );
    // The member cache must not be dropped for a refresh
    // that never left, unless the dock's fetch-once mark
    // is released so the panel re-asks.
    assert!(
        app.panels.groups.live_members.contains_key(&chat_id)
            || !app.panels.groups.members_requested.contains(&chat_id),
        "the member list is kept, or the dock is free to re-ask for it"
    );
}

/// A per-participant refusal is spoken: the notice names
/// the participant, the operation and the refusal words,
/// as an error (the change did not fully land). Before the
/// backend reported refusals at all, this event did not
/// exist and a refused add settled exactly like a landed
/// one.
#[test]
pub(super) fn a_participant_refusal_is_named_in_the_notice() {
    let (mut app, _tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.apply_event(
        &ctx,
        BackendEvent::ParticipantsRefused {
            chat_jid: "120363000000000002@g.us".to_owned(),
            op: backend::ParticipantOp::Add,
            refused: vec![(
                "628000111222@s.whatsapp.net".to_owned(),
                "their privacy settings do not allow adding them directly".to_owned(),
            )],
        },
    );
    let notice = app.shell.notice.as_ref().expect("the refusal is spoken");
    assert_eq!(notice.kind, crate::state::NoticeKind::Error);
    assert_eq!(
        notice.text,
        "628000111222@s.whatsapp.net could not be added: \
             their privacy settings do not allow adding them directly."
    );
}

/// An arrival-style chat upsert: it carries no chat-action
/// state (mute least of all), exactly like the real
/// backend's message-arrival upserts.
pub(super) fn arrival_upsert() -> BackendEvent {
    BackendEvent::ChatUpsert(LiveChat {
        jid: CHAT_JID.to_owned(),
        title: "Sender".to_owned(),
        kind: LiveChatKind::Dm,
        preview: "hello".to_owned(),
        preview_sender: None,
        timestamp: BASE_TS,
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
    })
}

/// An informed chat upsert: it carries a real unread
/// count, the way the fake's initial chat list does.
pub(super) fn counted_upsert(unread: u32) -> BackendEvent {
    BackendEvent::ChatUpsert(LiveChat {
        jid: CHAT_JID.to_owned(),
        title: "Sender".to_owned(),
        kind: LiveChatKind::Dm,
        preview: "hello".to_owned(),
        preview_sender: None,
        timestamp: BASE_TS,
        unread,
        unread_reported: true,
        archived: false,
        locked: false,
        pinned: false,
        ephemeral_secs: 0,
        muted: false,
        mute_until: 0,
        parent_jid: None,
        is_parent: false,
        from_history: false,
    })
}

/// A history-sync chat upsert: it carries the server's
/// own per-conversation unread count, authoritative in
/// both directions.
pub(super) fn history_upsert(unread: u32) -> BackendEvent {
    history_upsert_varied(unread, BASE_TS, true)
}

/// A history-sync chat upsert with a chosen activity
/// stamp and count provenance: `reported: false` models
/// a payload whose conversation omitted its unread
/// count (an on-demand page), which reports 0 without
/// knowing it.
pub(super) fn history_upsert_varied(unread: u32, timestamp: i64, reported: bool) -> BackendEvent {
    BackendEvent::ChatUpsert(LiveChat {
        jid: CHAT_JID.to_owned(),
        title: "Sender".to_owned(),
        kind: LiveChatKind::Dm,
        preview: "hello".to_owned(),
        preview_sender: None,
        timestamp,
        unread,
        unread_reported: reported,
        archived: false,
        locked: false,
        pinned: false,
        ephemeral_secs: 0,
        muted: false,
        mute_until: 0,
        parent_jid: None,
        is_parent: false,
        from_history: true,
    })
}

pub(super) fn seed_chat(
    app: &mut App,
    tx: &std::sync::mpsc::Sender<BackendEvent>,
    ctx: &egui::Context,
) {
    tx.send(arrival_upsert()).unwrap();
    drain_all(app, ctx);
    assert!(
        app.chatlist.chats.iter().any(|c| c.id == jid_id(CHAT_JID)),
        "the upsert seeds the chat"
    );
}

pub(super) fn chat_muted(app: &App) -> bool {
    app.chatlist.chats.iter().find(|c| c.id == jid_id(CHAT_JID)).expect("chat exists").muted
}

pub(super) fn chat_favorite(app: &App) -> bool {
    app.chatlist.chats.iter().find(|c| c.id == jid_id(CHAT_JID)).expect("chat exists").favorite
}

pub(super) fn archived_favorites(app: &App) -> Vec<String> {
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    store.chat_favorites().unwrap()
}

/// An arrival-style upsert for a second chat, so the
/// favorites filter test can tell flagged and unflagged
/// chats apart.
pub(super) fn arrival_upsert_for(jid: &str) -> BackendEvent {
    BackendEvent::ChatUpsert(LiveChat {
        jid: jid.to_owned(),
        title: "Other".to_owned(),
        kind: LiveChatKind::Dm,
        preview: "hello".to_owned(),
        preview_sender: None,
        timestamp: BASE_TS,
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
    })
}

pub(super) fn archived_muted(app: &App) -> bool {
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    store
        .chats()
        .unwrap()
        .iter()
        .find(|c| c.jid == CHAT_JID)
        .expect("the chat reached the archive")
        .muted
}

pub(super) fn chat_pinned(app: &App) -> bool {
    app.chatlist.chats.iter().find(|c| c.id == jid_id(CHAT_JID)).expect("chat exists").pinned
}

pub(super) fn chat_archived(app: &App) -> bool {
    app.chatlist.chats.iter().find(|c| c.id == jid_id(CHAT_JID)).expect("chat exists").archived
}

pub(super) fn store_row(app: &App) -> LiveChat {
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    store
        .chats()
        .unwrap()
        .into_iter()
        .find(|c| c.jid == CHAT_JID)
        .expect("the chat reached the archive")
}

pub(super) fn archived_pinned(app: &App) -> bool {
    store_row(app).pinned
}

pub(super) fn archived_archived(app: &App) -> bool {
    store_row(app).archived
}

/// An informed chat upsert: it carries real chat-action
/// state, the way the fake's chat-action and LeaveGroup
/// echoes do (they clone the fake's full chat state).
pub(super) fn state_upsert(archived: bool, pinned: bool) -> BackendEvent {
    BackendEvent::ChatUpsert(LiveChat {
        jid: CHAT_JID.to_owned(),
        title: "Sender".to_owned(),
        kind: LiveChatKind::Dm,
        preview: "hello".to_owned(),
        preview_sender: None,
        timestamp: BASE_TS,
        unread: 0,
        unread_reported: false,
        archived,
        locked: false,
        pinned,
        ephemeral_secs: 0,
        muted: false,
        mute_until: 0,
        parent_jid: None,
        is_parent: false,
        from_history: false,
    })
}

/// The header-menu / profile-panel toggle path: both call
/// apply_chat_action with the flipped value. In live mode
/// that must put the matching ChatAction command on the
/// backend channel, flip the local mirror at once, and
/// write the state through to the archive.
#[test]
pub(super) fn mute_toggle_sends_the_backend_command() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);

    app.apply_chat_action(chat_id, false, false, true);
    assert_eq!(
        cmd_rx.try_recv(),
        Ok(BackendCommand::ChatAction { chat_jid: CHAT_JID.to_owned(), action: ChatAction::Mute }),
        "muting in live mode must reach the backend"
    );
    assert!(chat_muted(&app), "the local flip applies at once");
    assert!(archived_muted(&app), "the archive write-through carries the mute");

    app.apply_chat_action(chat_id, false, false, false);
    assert_eq!(
        cmd_rx.try_recv(),
        Ok(BackendCommand::ChatAction {
            chat_jid: CHAT_JID.to_owned(),
            action: ChatAction::Unmute
        }),
        "unmuting in live mode must reach the backend"
    );
    assert!(!chat_muted(&app));
    assert!(!archived_muted(&app));
}

pub(super) fn chat_locked(app: &App) -> bool {
    app.chatlist.chats.iter().find(|c| c.id == jid_id(CHAT_JID)).expect("chat exists").locked
}

/// Row 103: locking a chat sends the Lock command, flips
/// the mirror and the archive row at once, and the
/// LockChanged report settles the pending entry.
#[test]
pub(super) fn lock_toggle_sends_applies_and_confirms() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    app.apply_lock_chat(chat_id, true);
    assert_eq!(
        cmd_rx.try_recv(),
        Ok(BackendCommand::ChatAction { chat_jid: CHAT_JID.to_owned(), action: ChatAction::Lock }),
        "locking in live mode must reach the backend"
    );
    assert!(chat_locked(&app), "the local flip applies at once");
    assert!(store_row(&app).locked, "the archive write-through carries the lock");
    assert!(app.conversation.pending_lock_actions.contains_key(&chat_id));
    tx.send(BackendEvent::LockChanged { chat_jid: CHAT_JID.to_owned(), locked: true }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.conversation.pending_lock_actions.is_empty(), "the report settles the lock");
    assert!(chat_locked(&app));
}

/// Row 103: a failed lock restores the exact previous
/// state in the mirror and the archive.
#[test]
pub(super) fn failed_lock_rolls_back() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    app.apply_lock_chat(chat_id, true);
    assert!(chat_locked(&app));
    tx.send(BackendEvent::ChatActionFailed {
        chat_jid: CHAT_JID.to_owned(),
        action: ChatAction::Lock,
        message: "Changing the chat failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(!chat_locked(&app), "the failed lock rolls back");
    assert!(!store_row(&app).locked, "the archive row rolls back with it");
    assert!(app.conversation.pending_lock_actions.is_empty());
}

/// Row 103: a lock made on another device (a LockChanged
/// with no local pending entry) lands in the mirror and
/// the archive, and an uninformed upsert does not clear
/// the known lock afterwards.
#[test]
pub(super) fn lock_changed_from_elsewhere_lands() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    tx.send(BackendEvent::LockChanged { chat_jid: CHAT_JID.to_owned(), locked: true }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(chat_locked(&app));
    assert!(store_row(&app).locked);
    tx.send(state_upsert(false, false)).unwrap();
    drain_all(&mut app, &ctx);
    assert!(chat_locked(&app), "an uninformed upsert keeps the known lock");
}

/// A chat-list re-sync must not wipe a favorite.
/// The arrival upsert knows nothing about favorites (the
/// wire has no such field) and the merge leaves the mirror
/// flag alone; the archive flag sits in a column the sync
/// write never names, so it survives there by construction
/// too.
#[test]
pub(super) fn arrival_upsert_keeps_the_known_favorite() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    app.apply_favorite(chat_id, true);

    tx.send(arrival_upsert()).unwrap();
    drain_all(&mut app, &ctx);
    assert!(chat_favorite(&app), "an arrival upsert must not unfavorite");
    assert_eq!(archived_favorites(&app), vec![CHAT_JID.to_owned()]);
}

/// The Favorites filter chip reads the live
/// flags: over two live chats it lists exactly the flagged
/// one.
#[test]
pub(super) fn favorites_filter_lists_only_flagged_live_chats() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    const OTHER_JID: &str = "628999888777@s.whatsapp.net";
    tx.send(arrival_upsert_for(OTHER_JID)).unwrap();
    drain_all(&mut app, &ctx);
    app.apply_favorite(jid_id(CHAT_JID), true);

    let out =
        core::filter::filter_chats(&app.chatlist.chats, core::filter::ChatFilter::Favorites, "");
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].id, jid_id(CHAT_JID));
    let all = core::filter::filter_chats(&app.chatlist.chats, core::filter::ChatFilter::All, "");
    assert_eq!(all.len(), 2, "the unfiltered list still shows both chats");
}

/// The flags are durable across sessions: a new
/// session loading the same archive (the conversion plus
/// overlay start_live performs) renders the favorite the
/// previous session recorded.
#[test]
pub(super) fn favorite_survives_into_a_new_session_from_the_same_archive() {
    let dir = std::env::temp_dir()
        .join(format!("whatNext-app-favorites-restart-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("archive.db");
    let _ = std::fs::remove_file(&path);
    let key = [3u8; 32];
    {
        let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
        app.session.live.as_mut().unwrap().store = Some(store::Store::open(&path, &key).unwrap());
        seed_chat(&mut app, &tx, &ctx);
        app.apply_favorite(jid_id(CHAT_JID), true);
        assert!(chat_favorite(&app));
    }
    let (mut app, _tx, _ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.session.live.as_mut().unwrap().store = Some(store::Store::open(&path, &key).unwrap());
    // The start_live load: convert the archived rows, then
    // overlay the archive's favorite flags.
    let stored = app.session.live.as_ref().unwrap().store.as_ref().unwrap().chats().unwrap();
    app.chatlist.chats = stored.iter().map(to_chat).collect();
    assert!(!chat_favorite(&app), "the conversion alone carries no favorite");
    app.apply_stored_favorites();
    assert!(chat_favorite(&app), "the overlay restores the recorded favorite");
    let _ = std::fs::remove_file(&path);
}

/// C-5: a stored-favorites read error must not clear
/// the mirror flags: the read says nothing about which
/// chats are favorites, so the existing flags stand and
/// the failure is surfaced. A successful empty read is
/// the control: it does clear them.
#[test]
pub(super) fn stored_favorites_read_error_keeps_the_mirror_flags() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    app.apply_favorite(chat_id, true);
    assert!(chat_favorite(&app), "control: the favorite is set");
    app.shell.notice = None;
    app.apply_stored_favorites_read(Err(store::StoreError::BadSchemaVersion(999)));
    assert!(chat_favorite(&app), "a read error must not clear the favorite flag");
    assert!(app.shell.notice.is_some(), "the read error is surfaced, not swallowed");
    app.apply_stored_favorites_read(Ok(Vec::new()));
    assert!(!chat_favorite(&app), "a successful empty read still clears the flags");
}

/// Mode gating. A live session's archive starts
/// with no favorites, whatever the demo fixtures carry
/// (some demo chats are favorited); and in demo mode, with
/// no session and no archive behind it, the toggle is the
/// in-memory fixture flip only.
#[test]
pub(super) fn favorite_toggle_in_demo_mode_stays_in_memory() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    assert!(
        archived_favorites(&app).is_empty(),
        "a fresh archive has no favorites, whatever the demo fixtures carry"
    );
    app.session.live = None;
    app.session.live_mode = false;
    app.apply_favorite(jid_id(CHAT_JID), true);
    assert!(chat_favorite(&app), "the in-memory flip still lands for the demo session");
}

/// A mute change the server reports (another device, or a
/// full sync) adopts unconditionally, even over a local
/// optimistic toggle: the server value is the truth the
/// local mirror reconciles to.
#[test]
pub(super) fn server_mute_changed_overrides_local_state() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);

    tx.send(BackendEvent::MuteChanged {
        chat_jid: CHAT_JID.to_owned(),
        muted: true,
        mute_until: 0,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(chat_muted(&app), "a server mute lands in the mirror");
    assert!(archived_muted(&app), "and in the archive");

    // The user unmutes here (optimistic local flip plus the
    // backend command), then the server re-asserts the mute,
    // as it would if that command failed or another device
    // muted again: the server value wins.
    app.apply_chat_action(chat_id, false, false, false);
    assert!(!chat_muted(&app));
    tx.send(BackendEvent::MuteChanged {
        chat_jid: CHAT_JID.to_owned(),
        muted: true,
        mute_until: 0,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(chat_muted(&app), "the server value overrides the local toggle");
    assert!(archived_muted(&app));
}

/// The counterpart rule: an arrival upsert knows nothing
/// about mute, so it must not unmute a chat the mirror
/// knows is muted (the merge protection stays).
#[test]
pub(super) fn arrival_upsert_keeps_the_known_mute() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);

    tx.send(BackendEvent::MuteChanged {
        chat_jid: CHAT_JID.to_owned(),
        muted: true,
        mute_until: 0,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(chat_muted(&app));

    tx.send(arrival_upsert()).unwrap();
    drain_all(&mut app, &ctx);
    assert!(chat_muted(&app), "an arrival upsert must not unmute");
    assert!(archived_muted(&app), "nor rewrite the archive row as unmuted");
}

/// The connect-time blocklist adopts wholesale: the
/// server's set replaces the locally persisted copy, so a
/// block made on another device (or before a restart)
/// shows correctly, and an unblock elsewhere clears it
#[test]
pub(super) fn server_blocklist_replaces_the_local_set() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);

    // A stale local entry the server does not report.
    app.session.blocked_chats.insert(424_242);
    tx.send(BackendEvent::Blocklist(vec![CHAT_JID.to_owned()])).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.session.blocked_chats, std::collections::HashSet::from([chat_id]));

    tx.send(BackendEvent::Blocklist(Vec::new())).unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.session.blocked_chats.is_empty(), "an empty server list clears the set");
}

pub(super) fn own_profile(name: &str, about: &str) -> BackendEvent {
    BackendEvent::OwnProfile(backend::OwnProfile {
        name: name.to_owned(),
        about: about.to_owned(),
        photo: None,
        jid: String::new(),
        lid: String::new(),
    })
}


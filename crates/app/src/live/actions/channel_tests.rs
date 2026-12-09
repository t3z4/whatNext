use super::*;
use crate::state::{App, Args};

const CHANNEL_JID: &str = "10000000003@newsletter";
pub(super) const OWN_JID: &str = "10000000008@newsletter";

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
    let mut app = App::new(Args::from_env(), &ctx);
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

pub(super) fn channel_chat(jid: &str, title: &str) -> BackendEvent {
    BackendEvent::ChatUpsert(LiveChat {
        jid: jid.to_owned(),
        title: title.to_owned(),
        kind: LiveChatKind::Channel,
        preview: String::new(),
        preview_sender: None,
        timestamp: 1_700_000_100,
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

pub(super) fn channel_meta(jid: &str, role: backend::LiveChannelRole) -> backend::LiveChannel {
    backend::LiveChannel {
        jid: jid.to_owned(),
        name: "City News".to_owned(),
        description: "City news and events".to_owned(),
        followers: 12_483,
        verified: true,
        role,
        muted: false,
        follower_muted: false,
        invite_code: Some("CityNewsDemo".to_owned()),
        created_at: 1_680_000_000,
    }
}

/// Files the channel's chat row and opens it; returns the
/// chat id. Opening sends the watch and first history
/// page commands, which the command receiver holds.
pub(super) fn open_channel(
    app: &mut App,
    tx: &std::sync::mpsc::Sender<BackendEvent>,
    ctx: &egui::Context,
    jid: &str,
) -> u64 {
    tx.send(channel_chat(jid, "City News")).unwrap();
    drain_all(app, ctx);
    let chat_id = jid_id(jid);
    app.select_chat_now(chat_id);
    chat_id
}

pub(super) fn poll_message() -> LiveMessage {
    let mut msg = LiveMessage::text(
        "fake-ch-4",
        CHANNEL_JID,
        Some("City News".to_owned()),
        "",
        1_699_995_000,
        false,
    );
    msg.server_id = Some(104);
    msg.kind = backend::LiveMessageKind::Poll {
        question: "Should the night market run every weekend?".to_owned(),
        options: vec![("Every weekend".to_owned(), 412), ("Once a month".to_owned(), 187)],
        multiple: false,
        correct: None,
        my_votes: Vec::new(),
    };
    msg
}

pub(super) fn mirror_message(app: &App, chat_id: u64, mid: u64) -> Message {
    app.session
        .live
        .as_ref()
        .unwrap()
        .messages
        .get(&chat_id)
        .unwrap()
        .iter()
        .find(|(_, m)| m.id == mid)
        .unwrap()
        .1
        .clone()
}

/// The subscribed list caches metadata by JID, and the
/// history latch settles: an unfinished page returns the
/// chat to idle, an exhausted one latches.
#[test]
pub(super) fn channels_listed_caches_meta_and_history_latch_settles() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let chat_id = open_channel(&mut app, &tx, &ctx, CHANNEL_JID);
    assert_eq!(
        app.session.live.as_ref().unwrap().channel_history.get(&chat_id),
        Some(&HistoryFetch::Fetching),
        "opening a channel starts its first history page"
    );
    tx.send(BackendEvent::ChannelsListed {
        channels: vec![channel_meta(CHANNEL_JID, backend::LiveChannelRole::Follower)],
    })
    .unwrap();
    tx.send(BackendEvent::ChannelHistoryFetched {
        jid: CHANNEL_JID.to_owned(),
        added: 5,
        end_of_history: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert_eq!(
        session.channel_meta.get(CHANNEL_JID).map(|m| m.followers),
        Some(12_483),
        "the metadata is cached by JID"
    );
    assert!(
        !session.channel_history.contains_key(&chat_id),
        "an unfinished page returns the latch to idle"
    );
    app.fetch_channel_page(CHANNEL_JID, Some(102));
    tx.send(BackendEvent::ChannelHistoryFetched {
        jid: CHANNEL_JID.to_owned(),
        added: 1,
        end_of_history: true,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.session.live.as_ref().unwrap().channel_history.get(&chat_id),
        Some(&HistoryFetch::Exhausted),
        "the last page latches the history as exhausted"
    );
}

/// Opening a channel asks for the
/// per-channel metadata once per session, even when the
/// list-grade metadata is already cached, and the fetched
/// answer replaces the cached entry, so a list-grade
/// follower count of zero upgrades to the real count.
#[test]
pub(super) fn opening_a_channel_fetches_its_info_once_and_the_answer_upgrades_meta() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    // List-grade metadata lands first, carrying a zero
    // follower count.
    let mut stale = channel_meta(CHANNEL_JID, backend::LiveChannelRole::Follower);
    stale.followers = 0;
    tx.send(BackendEvent::ChannelsListed { channels: vec![stale] }).unwrap();
    let chat_id = open_channel(&mut app, &tx, &ctx, CHANNEL_JID);
    let sent = sent_commands(&cmd_rx);
    assert!(
        sent.contains(&BackendCommand::FetchChannelInfo { jid: CHANNEL_JID.to_owned() }),
        "the open fetches per-channel info despite the cached meta: {sent:?}"
    );
    // A second open in the same session does not ask again.
    app.open_channel(chat_id);
    let sent = sent_commands(&cmd_rx);
    assert!(
        !sent.contains(&BackendCommand::FetchChannelInfo { jid: CHANNEL_JID.to_owned() }),
        "the info fetch is once per session per channel: {sent:?}"
    );
    // The fetched answer writes into channel_meta.
    tx.send(BackendEvent::ChannelInfoFetched {
        info: backend::LiveChannelInfo {
            channel: channel_meta(CHANNEL_JID, backend::LiveChannelRole::Follower),
            admin_count: None,
            follower_names: Vec::new(),
        },
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.session.live.as_ref().unwrap().channel_meta.get(CHANNEL_JID).map(|m| m.followers),
        Some(12_483),
        "the per-channel answer replaces the list-grade count"
    );
}

/// A live counter payload resolves its update by server
/// ID and replaces the reaction counts and the poll
/// tallies (matched back to options by protocol hash).
#[test]
pub(super) fn channel_counters_apply_by_server_id() {
    use sha2::Digest as _;
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let chat_id = open_channel(&mut app, &tx, &ctx, CHANNEL_JID);
    tx.send(BackendEvent::MessageUpsert(poll_message())).unwrap();
    drain_all(&mut app, &ctx);
    let mid = message_id(CHANNEL_JID, "fake-ch-4");
    let hash = |name: &str| -> [u8; 32] { sha2::Sha256::digest(name.as_bytes()).into() };
    tx.send(BackendEvent::ChannelCountersUpdated {
        counters: backend::LiveChannelCounters {
            jid: CHANNEL_JID.to_owned(),
            server_id: 104,
            reactions: vec![("👍".to_owned(), 3)],
            poll_votes: vec![(hash("Every weekend"), 413), (hash("Once a month"), 187)],
        },
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let msg = mirror_message(&app, chat_id, mid);
    assert_eq!(msg.reactions, vec![("👍".to_owned(), 3)], "the counts are replaced");
    match &msg.kind {
        MessageKind::Poll { options, .. } => {
            assert_eq!(options[0].1, 413, "the hash-matched tally moved");
            assert_eq!(options[1].1, 187, "the other tally is untouched");
        }
        other => panic!("expected the poll, got {other:?}"),
    }
    let visible =
        app.conversation.conversation.iter().find(|m| m.id == mid).expect("the poll is open");
    assert_eq!(visible.reactions, vec![("👍".to_owned(), 3)], "the open view follows");
}

/// A channel poll vote is optimistic and keyed by server
/// ID; its failure restores the previous selection and
/// tallies, and speaks through the banner.
#[test]
pub(super) fn channel_poll_vote_failure_rolls_back() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let chat_id = open_channel(&mut app, &tx, &ctx, CHANNEL_JID);
    tx.send(BackendEvent::MessageUpsert(poll_message())).unwrap();
    drain_all(&mut app, &ctx);
    let mid = message_id(CHANNEL_JID, "fake-ch-4");
    let _ = sent_commands(&cmd_rx);
    app.vote_poll(mid, 0);
    let sent = sent_commands(&cmd_rx);
    assert!(
        sent.iter().any(|c| matches!(c, BackendCommand::VoteChannelPoll { server_id: 104, options, .. } if options == &vec!["Every weekend".to_owned()])),
        "the vote goes out as option names on the server ID: {sent:?}"
    );
    let msg = app.conversation.conversation.iter().find(|m| m.id == mid).unwrap();
    match &msg.kind {
        MessageKind::Poll { options, my_votes, .. } => {
            assert_eq!(my_votes, &vec![0], "the optimistic ballot shows");
            assert_eq!(options[0].1, 413, "the optimistic tally moved");
        }
        other => panic!("expected the poll, got {other:?}"),
    }
    tx.send(BackendEvent::ChannelPollVoteFailed {
        jid: CHANNEL_JID.to_owned(),
        server_id: 104,
        message: "That vote could not be sent: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let msg = mirror_message(&app, chat_id, mid);
    match &msg.kind {
        MessageKind::Poll { options, my_votes, .. } => {
            assert!(my_votes.is_empty(), "the ballot is restored");
            assert_eq!(options[0].1, 412, "the tally is restored");
        }
        other => panic!("expected the poll, got {other:?}"),
    }
    assert_eq!(
        app.shell.notice.as_ref().map(|n| n.kind),
        Some(crate::state::NoticeKind::Error),
        "the failure reaches the banner"
    );
}

/// A channel reaction sends the channel command with the
/// update's server ID; its failure restores the previous
/// reaction state.
#[test]
pub(super) fn channel_reaction_failure_rolls_back() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let chat_id = open_channel(&mut app, &tx, &ctx, CHANNEL_JID);
    let mut msg = LiveMessage::text(
        "fake-ch-1",
        CHANNEL_JID,
        Some("City News".to_owned()),
        "Morning briefing",
        1_699_900_000,
        false,
    );
    msg.server_id = Some(101);
    msg.reactions = vec![("👍".to_owned(), 14)];
    tx.send(BackendEvent::MessageUpsert(msg)).unwrap();
    drain_all(&mut app, &ctx);
    let mid = message_id(CHANNEL_JID, "fake-ch-1");
    let _ = sent_commands(&cmd_rx);
    app.apply_reaction(mid, "❤️");
    let sent = sent_commands(&cmd_rx);
    assert!(
        sent.iter().any(|c| matches!(c, BackendCommand::ReactToChannelUpdate { server_id: 101, emoji, .. } if emoji == "❤️")),
        "the reaction goes out on the server ID: {sent:?}"
    );
    assert_eq!(app.conversation.my_reactions.get(&mid).map(String::as_str), Some("❤️"));
    tx.send(BackendEvent::ChannelReactionFailed {
        jid: CHANNEL_JID.to_owned(),
        server_id: 101,
        message: "That reaction could not be sent: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(!app.conversation.my_reactions.contains_key(&mid), "my reaction is rolled back");
    let msg = mirror_message(&app, chat_id, mid);
    assert_eq!(msg.reactions, vec![("👍".to_owned(), 14)], "the counts are restored");
}

/// A failed channel list lands in the one banner as
/// an error, not in a private panel notice.
#[test]
pub(super) fn channel_list_failure_lands_in_the_banner() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::ChannelsListFailed {
        message: "Loading the channel list failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        app.shell.notice.as_ref().is_some_and(
            |n| n.kind == crate::state::NoticeKind::Error && n.text.contains("channel list")
        ),
        "the failure is stated in the banner: {:?}",
        app.shell.notice.as_ref().map(|n| &n.text)
    );
}

/// A failed channel list releases the ask latch, so
/// the next Channels show asks again instead of
/// leaving the list empty for the whole session; the
/// re-ask is the subscribed list only.
#[test]
pub(super) fn channel_list_failure_releases_the_ask_latch() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    app.session.live.as_mut().unwrap().channels_list_requested = true;
    tx.send(BackendEvent::ChannelsListFailed {
        message: "Loading the channel list failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        !app.session.live.as_ref().unwrap().channels_list_requested,
        "the failure releases the latch"
    );
    let _ = sent_commands(&cmd_rx);
    app.channels_request_list();
    let sent = sent_commands(&cmd_rx);
    assert!(
        sent.iter().any(|c| matches!(c, BackendCommand::FetchChannels)),
        "the next show re-asks for the subscribed list: {sent:?}"
    );
    assert!(app.session.live.as_ref().unwrap().channels_list_requested, "the re-ask latches again");
}

/// The subscribed list is the account's own channels:
/// a followed channel and an owned channel both file
/// roster rows (so both show in the Channels panel
/// even when no chat was synced for them), while a
/// Guest entry files nothing.
#[test]
pub(super) fn listed_followed_and_owned_channels_file_rows() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    app.shell.notice = None;
    let mut owned = channel_meta("10000000008@newsletter", backend::LiveChannelRole::Owner);
    owned.name = "Weekend Builds".to_owned();
    tx.send(BackendEvent::ChannelsListed {
        channels: vec![
            channel_meta(CHANNEL_JID, backend::LiveChannelRole::Follower),
            owned,
            channel_meta("10000000012@newsletter", backend::LiveChannelRole::Guest),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let titles: Vec<&str> = app
        .chatlist
        .chats
        .iter()
        .filter(|c| c.kind == core::model::ChatKind::Channel)
        .map(|c| c.title.as_str())
        .collect();
    assert!(titles.contains(&"Weekend Builds"), "the owned channel files a row: {titles:?}");
    assert!(titles.contains(&"City News"), "the followed channel files a row: {titles:?}");
    assert!(
        !app.chatlist.chats.iter().any(|c| c.id == jid_id("10000000012@newsletter")),
        "a guest entry files no row"
    );
    assert!(app.shell.notice.is_none(), "a landed list raises no banner");
    let session = app.session.live.as_ref().unwrap();
    assert_eq!(
        session.channel_meta.get("10000000008@newsletter").map(|m| m.role),
        Some(backend::LiveChannelRole::Owner),
        "the owned role is cached with the row"
    );
}

/// Rows 103/126: the folder gate. A wrong code keeps the
/// folder shut with the inline error and the prompt open
/// for another try; the right code opens it.
#[test]
pub(super) fn code_prompt_gates_the_locked_folder() {
    let (mut app, _tx, _ctx, _cmd_rx) = live_app();
    app.session.lock_code = core::lockcode::LockCode::try_new("2468");
    app.session.code_prompt = Some(crate::state::CodePrompt::OpenFolder);
    app.session.code_entry = "0000".to_owned();
    app.submit_code_prompt();
    assert!(!app.session.folder_unlocked, "a wrong code keeps the folder shut");
    assert_eq!(app.session.code_error, Some(crate::state::CodeError::Wrong));
    assert!(app.session.code_prompt.is_some(), "the prompt stays for another try");
    app.session.code_entry = "2468".to_owned();
    app.submit_code_prompt();
    assert!(app.session.folder_unlocked, "the right code opens the folder");
    assert!(app.session.code_prompt.is_none());
}

/// Row 126 (RIF-160): opening the locked folder raises
/// the code prompt over the chat list: the screen stays
/// on the list and the folder stays shut until a code
/// passes. No gate page stands in front of the prompt,
/// and cancelling it leaves the list exactly as it was.
#[test]
pub(super) fn request_locked_folder_opens_the_prompt_over_the_list() {
    let (mut app, _tx, _ctx, _cmd_rx) = live_app();
    app.session.lock_code = core::lockcode::LockCode::try_new("2468");
    app.shell.screen = crate::state::Screen::Chats;
    app.chatlist.filter = core::filter::ChatFilter::All;
    app.request_locked_folder();
    assert!(app.session.code_prompt.is_some(), "the prompt opens on the row click");
    assert_eq!(app.shell.screen, crate::state::Screen::Chats, "the list stays behind the prompt");
    assert_eq!(app.chatlist.filter, core::filter::ChatFilter::All);
    assert!(!app.session.folder_unlocked, "the folder stays shut");
    app.close_code_prompt();
    assert_eq!(
        app.shell.screen,
        crate::state::Screen::Chats,
        "cancelling the prompt leaves the list"
    );
    assert_eq!(app.chatlist.filter, core::filter::ChatFilter::All);
}

/// Row 126 (RIF-160): the right code opens the folder:
/// the screen and the filter move to Locked only once
/// the code passes.
#[test]
pub(super) fn a_passing_code_opens_the_locked_folder() {
    let (mut app, _tx, _ctx, _cmd_rx) = live_app();
    app.session.lock_code = core::lockcode::LockCode::try_new("2468");
    app.shell.screen = crate::state::Screen::Chats;
    app.chatlist.filter = core::filter::ChatFilter::All;
    app.request_locked_folder();
    app.session.code_entry = "2468".to_owned();
    app.submit_code_prompt();
    assert!(app.session.folder_unlocked, "the right code opens the folder");
    assert_eq!(app.shell.screen, crate::state::Screen::Locked, "the folder opens");
    assert_eq!(app.chatlist.filter, core::filter::ChatFilter::Locked);
    assert!(app.session.code_prompt.is_none());
}

/// Rows 103/126: creating the code from the folder prompt
/// refuses a short code inline, then sets the code and
/// opens the folder.
#[test]
pub(super) fn code_prompt_create_flow_sets_the_code() {
    let (mut app, _tx, _ctx, _cmd_rx) = live_app();
    // The rig's data home may carry a code from an
    // earlier test; start from the no-code state.
    app.session.lock_code = None;
    app.session.code_prompt = Some(crate::state::CodePrompt::CreateThenFolder);
    app.session.code_entry = "12".to_owned();
    app.session.code_entry_repeat = "12".to_owned();
    app.submit_code_prompt();
    assert_eq!(app.session.code_error, Some(crate::state::CodeError::TooShort));
    assert!(app.session.lock_code.is_none());
    app.session.code_entry = "2468".to_owned();
    app.session.code_entry_repeat = "2469".to_owned();
    app.submit_code_prompt();
    assert_eq!(app.session.code_error, Some(crate::state::CodeError::Mismatch));
    assert!(app.session.lock_code.is_none());
    app.session.code_entry_repeat = "2468".to_owned();
    app.submit_code_prompt();
    assert!(app.session.lock_code.is_some(), "the matching code is set");
    assert!(app.session.folder_unlocked, "and the folder opens");
}

/// Row 126: the lock code survives the settings
/// document round trip.
#[test]
pub(super) fn lock_settings_survive_the_round_trip() {
    let (mut app, _tx, _ctx, _cmd_rx) = live_app();
    app.session.lock_code = core::lockcode::LockCode::try_new("2468");
    let doc = app.settings_json();
    let (mut fresh, _tx2, _ctx2, _rx2) = live_app();
    fresh.apply_settings_document(&doc);
    assert!(
        fresh.session.lock_code.as_ref().is_some_and(|c| c.verify("2468")),
        "the digest round-trips and still verifies"
    );
    assert!(fresh.settings_json().get("lock_salt").is_some());
    assert!(
        fresh.settings_json().get("lock_hash").and_then(|v| v.as_str()).is_some(),
        "the document carries the digest, never the code"
    );
}

/// RIF-238: app lock end to end. Enabling with no
/// code runs the create prompt and enables on
/// completion; Lock now gates the window; a wrong
/// code keeps it shut and counts; the right code
/// opens it; disabling asks for the code first.
#[test]
pub(super) fn app_lock_enable_lock_unlock_and_disable() {
    let (mut app, _tx, _ctx, _cmd_rx) = live_app();
    // The rig's data home may carry a code from an
    // earlier test; start from the no-code state.
    app.session.lock_code = None;
    app.settings.app_lock_enabled = false;
    app.session.app_locked = false;
    app.request_enable_app_lock();
    assert!(!app.settings.app_lock_enabled, "no code yet, not enabled");
    assert_eq!(app.session.code_prompt, Some(crate::state::CodePrompt::CreateThenEnableAppLock));
    app.session.code_entry = "2468".to_owned();
    app.session.code_entry_repeat = "2468".to_owned();
    app.submit_code_prompt();
    assert!(app.settings.app_lock_enabled, "creating the code enables app lock");
    assert!(!app.session.app_locked, "enabling does not lock on the spot");
    app.lock_app_now();
    assert!(app.session.app_locked, "Lock now gates the window");
    app.session.app_lock_entry = "0000".to_owned();
    app.submit_app_unlock();
    assert!(app.session.app_locked, "a wrong code keeps the window shut");
    assert_eq!(app.session.app_lock_attempts, 1);
    assert!(app.session.app_lock_entry.is_empty(), "the field clears");
    app.session.app_lock_entry = "2468".to_owned();
    app.submit_app_unlock();
    assert!(!app.session.app_locked, "the right code opens the window");
    assert_eq!(app.session.app_lock_attempts, 0);
    app.request_disable_app_lock();
    app.session.code_entry = "0000".to_owned();
    app.submit_code_prompt();
    assert!(app.settings.app_lock_enabled, "a wrong code cannot disable the gate");
    app.session.code_entry = "2468".to_owned();
    app.submit_code_prompt();
    assert!(!app.settings.app_lock_enabled, "the right code disables app lock");
    app.lock_app_now();
    assert!(!app.session.app_locked, "a disabled gate never locks");
}

/// RIF-238: the enabled flag round-trips with its
/// code and locks at load; a stored true with no
/// verifier loads as off, never a shut window with
/// no way in.
#[test]
pub(super) fn app_lock_survives_round_trip_and_needs_a_code() {
    let (mut app, _tx, _ctx, _cmd_rx) = live_app();
    app.session.lock_code = core::lockcode::LockCode::try_new("2468");
    app.settings.app_lock_enabled = true;
    let doc = app.settings_json();
    let (mut fresh, _tx2, _ctx2, _rx2) = live_app();
    fresh.apply_settings_document(&doc);
    assert!(fresh.settings.app_lock_enabled);
    assert!(fresh.session.app_locked, "enabled app lock gates at launch");
    let (mut orphan, _tx3, _ctx3, _rx3) = live_app();
    orphan.session.lock_code = None;
    orphan.session.app_locked = false;
    orphan.apply_settings_document(&serde_json::json!({ "app_lock_enabled": true }));
    assert!(!orphan.settings.app_lock_enabled, "no code, no gate");
    assert!(!orphan.session.app_locked);
}

/// The spell check keys are live again (the native
/// client's Chats panel carries the toggle, so the
/// removal is reversed): a settings document written
/// before the removal, carrying `spell_check` and
/// `spell_personal`, applies both and the next save
/// writes them back. A document from the removal era
/// itself, which carries neither key, loads with the
/// defaults (spell check on, an empty dictionary), and
/// the chat settings keys restored alongside the toggle
/// default the same way.
#[test]
pub(super) fn spell_keys_apply_again_and_removal_era_documents_load() {
    let (mut app, _tx, _ctx, _cmd_rx) = live_app();
    let doc = serde_json::json!({
        "spell_check": false,
        "spell_personal": ["whatNext", "folk"],
        "enter_sends": false,
    });
    app.apply_settings_document(&doc);
    assert!(!app.settings.enter_sends, "the keys this build knows still apply");
    assert!(!app.settings.spell_check, "the pre-removal spell choice applies again");
    assert_eq!(app.settings.spell_personal, ["whatNext", "folk"]);
    assert_eq!(app.settings.spell_personal_text, "whatNext, folk");
    let saved = app.settings_json();
    assert_eq!(saved["spell_check"], serde_json::json!(false));
    assert_eq!(saved["spell_personal"], serde_json::json!(["whatNext", "folk"]));
    // The removal-era document: no spell keys at all.
    let (mut fresh, _tx2, _ctx2, _rx2) = live_app();
    fresh.apply_settings_document(&serde_json::json!({ "enter_sends": false }));
    assert!(fresh.settings.spell_check, "an absent spell key defaults to on");
    assert!(fresh.settings.spell_personal.is_empty());
    assert!(fresh.settings.replace_emoticons, "an absent emoticon key defaults to on");
    assert!(fresh.settings.animated_autoplay, "an absent autoplay key defaults to on");
    let saved = fresh.settings_json();
    assert_eq!(saved["spell_check"], serde_json::json!(true));
    assert_eq!(saved["replace_emoticons"], serde_json::json!(true));
    assert_eq!(saved["animated_autoplay"], serde_json::json!(true));
}

/// Mirror paging: with the archive holding 450
/// rows and the mirror only the newest 50 (the retained
/// window after a trim), each load_older call prepends one
/// bounded page in ascending order, the boundary row never
/// duplicates, and once the archive's start is reached the
/// latch is set and further calls prepend nothing.
#[test]
pub(super) fn load_older_from_store_prepends_pages_in_order() {
    let (mut app, _tx, _ctx, _cmd_rx) = live_app();
    let jid = "12345@s.whatsapp.net";
    let chat_id = jid_id(jid);
    let live_row = |i: i64| {
        LiveMessage::text(
            format!("m{i}"),
            jid,
            Some("Ana".to_owned()),
            "x",
            1_700_000_000 + i,
            false,
        )
    };
    for i in 401..=450 {
        let row = live_row(i);
        app.session.protocol_ids.insert(message_id(jid, &row.id), row.id.clone());
    }
    {
        let session = app.session.live.as_mut().unwrap();
        let store = session.store.as_ref().unwrap();
        for i in 1..=450 {
            store.upsert_message(&live_row(i), 0).unwrap();
        }
        session.jids.insert(chat_id, jid.to_owned());
        let rows: Vec<(i64, Message)> = (401..=450)
            .map(|i| {
                let row = live_row(i);
                (row.timestamp, to_message_with_flags(&row, 0))
            })
            .collect();
        session.messages.insert(chat_id, rows);
        session.rebuild_msg_index(chat_id);
    }
    assert_eq!(app.load_older_from_store(chat_id), 200, "one bounded page");
    assert_eq!(app.load_older_from_store(chat_id), 200, "the next page back");
    assert_eq!(app.load_older_from_store(chat_id), 0, "the archive is exhausted");
    let session = app.session.live.as_mut().unwrap();
    assert!(session.paged_to_start.contains(&chat_id), "exhaustion is latched");
    assert!(session.paged_chats.contains(&chat_id), "the window counts as extended");
    let rows = &session.messages[&chat_id];
    assert_eq!(rows.len(), 450, "the whole archive is mirrored, once each");
    let unique: std::collections::HashSet<u64> = rows.iter().map(|(_, m)| m.id).collect();
    assert_eq!(unique.len(), 450, "the boundary rows never duplicated");
    assert!(
        rows.windows(2).all(|w| w[0].0 < w[1].0),
        "the merged vec stays in ascending timestamp order"
    );
    assert_eq!(rows.first().map(|(_, m)| m.id), Some(message_id(jid, "m1")));
    assert_eq!(rows.last().map(|(_, m)| m.id), Some(message_id(jid, "m450")));
    let ids: Vec<u64> = rows.iter().map(|(_, m)| m.id).collect();
    for (pos, id) in ids.iter().enumerate() {
        assert_eq!(
            session.message_position(chat_id, *id),
            Some(pos),
            "the rebuilt index resolves every paged row"
        );
    }
}

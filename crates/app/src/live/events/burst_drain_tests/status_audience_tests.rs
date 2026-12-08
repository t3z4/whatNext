// Burst-drain tests: status, privacy audience and call state under a full event burst.

/// With read receipts off, viewing a status must not tell the author. The local viewed
/// mark still lands, so the UI shows the status as seen, but no MarkAsRead command leaves the app.
#[test]
fn status_view_sends_no_receipt_when_read_receipts_are_off() {
    let (mut app, _tx, _ctx, cmd_rx) = live_app();
    app.settings.read_receipts = false;
    let status = viewed_status("st-off", CHAT_JID);
    app.mark_status_viewed(&status);
    assert!(
        app.panels.updates.viewed.contains("st-off"),
        "the local viewed mark lands regardless of the toggle"
    );
    assert!(
        cmd_rx.try_recv().is_err(),
        "no command, in particular no MarkAsRead, is sent with receipts off"
    );
}

/// With read receipts on, the
/// first view sends exactly one MarkAsRead addressed to
/// the broadcast with the author as participant, and the
/// once-guard keeps a second view silent.
#[test]
fn status_view_sends_one_receipt_when_read_receipts_are_on() {
    let (mut app, _tx, _ctx, cmd_rx) = live_app();
    app.settings.read_receipts = true;
    let status = viewed_status("st-on", CHAT_JID);
    app.mark_status_viewed(&status);
    match cmd_rx.try_recv() {
        Ok(BackendCommand::MarkAsRead { chat_jid, sender_jid, message_ids }) => {
            assert_eq!(chat_jid, crate::live::STATUS_BROADCAST_JID);
            assert_eq!(sender_jid.as_deref(), Some(CHAT_JID));
            assert_eq!(message_ids, vec!["st-on".to_owned()]);
        }
        other => panic!("expected one MarkAsRead, got {other:?}"),
    }
    app.mark_status_viewed(&status);
    assert!(cmd_rx.try_recv().is_err(), "the second view sends nothing more");
}

/// `Mark_status_viewed`
/// spends its once-guard before the dispatch, inserting
/// the status id into `updates.viewed` first and only
/// then sending the MarkAsRead receipt through the
/// outcome-discarding `send_backend`. On a dead command
/// channel the receipt never leaves, the id is never
/// removed, and every later opening returns at the spent
/// guard, so the status shows viewed for the whole
/// session while the author never receives the receipt
/// and no retry is possible.
#[test]
fn a_status_view_whose_receipt_dispatch_fails_is_not_marked_viewed() {
    let (mut app, _tx, _ctx, cmd_rx) = live_app();
    app.settings.read_receipts = true;
    drop(cmd_rx);
    app.mark_status_viewed(&viewed_status("st-dead", CHAT_JID));
    assert!(
        !app.panels.updates.viewed.contains("st-dead"),
        "a view whose receipt never left must not spend the once-guard"
    );
    let notice = app.shell.notice.as_ref().expect("a notice stands");
    assert_eq!(
        notice.text,
        crate::i18n::t("notice.dispatch_failed"),
        "the standing notice is the dispatch-failed error"
    );
}

/// A status viewed on the phone reports back as a
/// read-self receipt addressed to the broadcast (the
/// library's status receipt addressing folds an own-account
/// actor to ReadSelf). The feed must file the status as
/// viewed here too, and nothing is sent back: the phone
/// already sent the author the only receipt there is.
#[test]
fn a_status_read_self_receipt_marks_the_feed_status_viewed() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    app.settings.read_receipts = true;
    app.apply_status_received(viewed_status("st-phone", CHAT_JID));
    tx.send(BackendEvent::Receipt {
        chat_jid: crate::live::STATUS_BROADCAST_JID.to_owned(),
        message_ids: vec!["st-phone".to_owned()],
        kind: ReceiptKind::ReadSelf,
        at: BASE_TS + 60,
        actor: Some("10000000001@s.whatsapp.net".to_owned()),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        app.panels.updates.viewed.contains("st-phone"),
        "a status viewed on the phone counts as viewed here"
    );
    let sent_back: Vec<BackendCommand> = std::iter::from_fn(|| cmd_rx.try_recv().ok()).collect();
    assert!(
        !sent_back.iter().any(|c| matches!(c, BackendCommand::MarkAsRead { .. })),
        "no receipt is sent back for a self view"
    );
}

/// A read receipt addressed to the broadcast names a
/// viewer of one of my statuses: the library's status
/// receipt addressing puts the viewer in the actor slot.
/// The viewer is recorded against the status, and nothing
/// is sent back.
#[test]
fn a_status_read_receipt_records_the_viewer_of_my_status() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let mut mine = viewed_status("st-mine", "10000000001@s.whatsapp.net");
    mine.from_me = true;
    app.apply_status_received(mine);
    tx.send(BackendEvent::Receipt {
        chat_jid: crate::live::STATUS_BROADCAST_JID.to_owned(),
        message_ids: vec!["st-mine".to_owned()],
        kind: ReceiptKind::Read,
        at: BASE_TS + 120,
        actor: Some(CHAT_JID.to_owned()),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let viewers = app.panels.updates.status_viewers.get("st-mine").expect("the viewer is recorded");
    assert_eq!(viewers, &vec![(CHAT_JID.to_owned(), BASE_TS + 120)]);
    let sent_back: Vec<BackendCommand> = std::iter::from_fn(|| cmd_rx.try_recv().ok()).collect();
    assert!(
        !sent_back.iter().any(|c| matches!(c, BackendCommand::MarkAsRead { .. })),
        "no receipt is sent back for a view report"
    );
}

/// A second view by the same person refreshes their
/// entry's time instead of counting them twice, a
/// replayed receipt carrying an older time does not move
/// the entry backward, and a receipt for a status I do
/// not hold records nothing.
#[test]
fn a_repeat_status_view_refreshes_instead_of_double_counting() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let mut mine = viewed_status("st-mine", "10000000001@s.whatsapp.net");
    mine.from_me = true;
    app.apply_status_received(mine);
    for (id, at) in [
        ("st-mine", BASE_TS + 60),
        ("st-mine", BASE_TS + 300),
        ("st-mine", BASE_TS + 120),
        ("st-other", BASE_TS + 400),
    ] {
        tx.send(BackendEvent::Receipt {
            chat_jid: crate::live::STATUS_BROADCAST_JID.to_owned(),
            message_ids: vec![id.to_owned()],
            kind: ReceiptKind::Read,
            at,
            actor: Some(CHAT_JID.to_owned()),
        })
        .unwrap();
    }
    drain_all(&mut app, &ctx);
    let viewers = app.panels.updates.status_viewers.get("st-mine").expect("the viewer is recorded");
    assert_eq!(
        viewers,
        &vec![(CHAT_JID.to_owned(), BASE_TS + 300)],
        "one entry per viewer, at their latest view"
    );
    assert!(
        !app.panels.updates.status_viewers.contains_key("st-other"),
        "no viewer record for a status that is not mine or not held"
    );
}

/// A revoked own status takes its viewers with it: the
/// list belongs to the post, not to the session.
#[test]
fn a_revoked_status_takes_its_viewers_with_it() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let mut mine = viewed_status("st-mine", "10000000001@s.whatsapp.net");
    mine.from_me = true;
    app.apply_status_received(mine);
    tx.send(BackendEvent::Receipt {
        chat_jid: crate::live::STATUS_BROADCAST_JID.to_owned(),
        message_ids: vec!["st-mine".to_owned()],
        kind: ReceiptKind::Read,
        at: BASE_TS + 60,
        actor: Some(CHAT_JID.to_owned()),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.panels.updates.status_viewers.contains_key("st-mine"));
    app.apply_status_revoked("st-mine");
    assert!(
        !app.panels.updates.status_viewers.contains_key("st-mine"),
        "the viewers leave with the revoked status"
    );
}

/// A status mute made on another device lands as
/// `StatusMuteChanged`: the author's row files under
/// Muted here too, an unmute files it back, and nothing
/// is sent back either way (the change is already the
/// account's state).
#[test]
fn a_status_mute_from_another_device_is_adopted() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(BackendEvent::StatusMuteChanged { author_jid: CHAT_JID.to_owned(), muted: true })
        .unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        app.panels.updates.status_muted.contains(CHAT_JID),
        "a phone-side mute files the author under Muted here"
    );
    tx.send(BackendEvent::StatusMuteChanged { author_jid: CHAT_JID.to_owned(), muted: false })
        .unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        !app.panels.updates.status_muted.contains(CHAT_JID),
        "a phone-side unmute files the author back"
    );
    let sent_back: Vec<BackendCommand> = std::iter::from_fn(|| cmd_rx.try_recv().ok()).collect();
    assert!(
        !sent_back.iter().any(|c| matches!(c, BackendCommand::SetStatusMute { .. })),
        "no status mute command is sent back for an adopted mute"
    );
}

pub(super) const SAVED_JID: &str = "6281111111111@s.whatsapp.net";
pub(super) const STRANGER_DM_JID: &str = "6289999999999@s.whatsapp.net";

pub(super) fn dm_upsert_titled(jid: &str, title: &str) -> BackendEvent {
    BackendEvent::ChatUpsert(LiveChat {
        jid: jid.to_owned(),
        title: title.to_owned(),
        kind: LiveChatKind::Dm,
        preview: String::new(),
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

pub(super) fn posted_recipients(
    cmd_rx: &std::sync::mpsc::Receiver<BackendCommand>,
) -> Vec<Vec<String>> {
    cmd_rx
        .try_iter()
        .filter_map(|cmd| match cmd {
            BackendCommand::PostTextStatus { recipients, .. } => Some(recipients),
            _ => None,
        })
        .collect()
}

pub(super) fn status_privacy_writes(
    cmd_rx: &std::sync::mpsc::Receiver<BackendCommand>,
) -> Vec<(String, Vec<String>)> {
    cmd_rx
        .try_iter()
        .filter_map(|cmd| match cmd {
            BackendCommand::SetStatusPrivacy { mode, jids, .. } => Some((mode, jids)),
            _ => None,
        })
        .collect()
}

pub(super) fn saved_contact(jid: &str, name: &str, alt_jids: &[&str]) -> backend::SavedContact {
    backend::SavedContact {
        jid: jid.to_owned(),
        name: name.to_owned(),
        alt_jids: alt_jids.iter().map(|alt| (*alt).to_owned()).collect(),
    }
}

/// A SavedContacts report replaces
/// the session's saved-contacts copy whole: a later report
/// that omits a contact removes them, it does not merge
/// over the earlier set.
#[test]
fn saved_contacts_report_replaces_the_session_copy() {
    const SAVED_LID: &str = "111111111111111@lid";
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![saved_contact(SAVED_JID, "Saved Sarah", &[SAVED_LID])],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.session.live.as_ref().unwrap().saved_contacts.get(SAVED_JID).map(String::as_str),
        Some("Saved Sarah")
    );
    assert_eq!(
        app.session.live.as_ref().unwrap().saved_contact_forms.get(SAVED_JID).map(String::as_str),
        Some(SAVED_JID),
        "the canonical form maps to itself"
    );
    assert_eq!(
        app.session.live.as_ref().unwrap().saved_contact_forms.get(SAVED_LID).map(String::as_str),
        Some(SAVED_JID),
        "the alternate form maps to the canonical JID"
    );
    tx.send(BackendEvent::SavedContacts { contacts: Vec::new() }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        app.session.live.as_ref().unwrap().saved_contacts.is_empty(),
        "the second report replaced the first, it did not merge"
    );
    assert!(
        app.session.live.as_ref().unwrap().saved_contact_forms.is_empty(),
        "the form map is replaced whole with the same report, it does not merge either"
    );
}

/// The status audience is the
/// saved contacts, never the DM partners. Both chats below
/// are DM partners; only the saved one may receive a
/// contacts-mode post, and in except mode the stranger is
/// outside the base set entirely, exception list or not.
#[test]
fn status_audience_posts_only_to_saved_contacts() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(dm_upsert_titled(SAVED_JID, "Saved Sarah")).unwrap();
    tx.send(dm_upsert_titled(STRANGER_DM_JID, "Stranger")).unwrap();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![saved_contact(SAVED_JID, "Saved Sarah", &[])],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.panels.updates.status_privacy_mode = "contacts".to_owned();
    app.panels.updates.draft = "hello contacts".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![SAVED_JID.to_owned()]],
        "contacts mode posts to the saved contact only, not to every DM partner"
    );
    app.panels.updates.status_privacy_mode = "except".to_owned();
    app.panels.updates.status_privacy_list = vec![STRANGER_DM_JID.to_owned()];
    app.panels.updates.draft = "hello except".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![SAVED_JID.to_owned()]],
        "except mode still yields only the saved contact: the stranger is outside the base set"
    );
}

/// A status post in flight is
/// session-scoped, so a post dispatched in a session
/// that ends before its outcome arrives must release
/// the posting flag at the boundary. On this tree
/// updates.posting survives end_live_session, and since
/// it clears only in the ended session's answer
/// handlers, the next session's composer stays disabled.
#[test]
fn a_status_post_in_flight_at_session_end_does_not_disable_the_next_sessions_composer() {
    let (mut app, _tx, _ctx, cmd_rx) = live_app();
    app.panels.updates.draft = "hello".to_owned();
    app.panels.updates.status_privacy_mode = "share_with".to_owned();
    app.panels.updates.status_privacy_list = vec![CHAT_JID.to_owned()];
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![CHAT_JID.to_owned()]],
        "control: a PostTextStatus command left for the DM recipient"
    );
    assert!(app.panels.updates.posting, "control: the post is in flight");
    // The session ends with the post unsettled: its
    // event channel drops with the session, so no
    // outcome for it can ever land.
    app.end_live_session();
    assert!(app.session.live.is_none(), "control: the session is gone");
    // Discriminating assert: the posting flag is
    // released at the boundary.
    assert!(
        !app.panels.updates.posting,
        "the ended session's in-flight post does not disable the next session's composer"
    );
}

/// A status
/// post in flight at a backend crash is run-scoped, so
/// the restarted run must release the posting flag at
/// the crash boundary. On this tree updates.posting
/// survives the Crashed arm, and since it clears only in
/// the dead run's answer handlers, the restarted run's
/// composer stays disabled.
#[test]
fn a_status_post_in_flight_at_a_crash_does_not_disable_the_restarted_runs_composer() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    app.panels.updates.draft = "hello".to_owned();
    app.panels.updates.status_privacy_mode = "share_with".to_owned();
    app.panels.updates.status_privacy_list = vec![CHAT_JID.to_owned()];
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![CHAT_JID.to_owned()]],
        "control: a PostTextStatus command left for the DM recipient"
    );
    assert!(app.panels.updates.posting, "control: the post is in flight");
    // The backend crashes and restarts on the same
    // session object: the dead run's outcome for the
    // post can never land.
    tx.send(BackendEvent::Crashed { summary: "worker died".to_owned(), restarted: true }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.session.live.is_some(), "control: the session survives the crash restart");
    // Discriminating assert: the posting flag is
    // released at the crash boundary.
    assert!(
        !app.panels.updates.posting,
        "the crashed run's in-flight post does not disable the restarted run's composer"
    );
}

/// An exception recorded under a
/// person's LID form excepts that person exactly as the
/// same exception recorded under their canonical PN form
/// does: the privacy list is canonicalized through the
/// saved-contact form map before it is compared against
/// the canonical base set.
#[test]
fn status_except_mode_canonicalizes_the_exception_list() {
    const PERSON_A_LID: &str = "111111111111111@lid";
    const PERSON_B_JID: &str = "6282222222222@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(SAVED_JID, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_B_JID, "Person B", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.panels.updates.status_privacy_mode = "except".to_owned();
    app.panels.updates.status_privacy_list = vec![PERSON_A_LID.to_owned()];
    app.panels.updates.draft = "hello except lid".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![PERSON_B_JID.to_owned()]],
        "the exception under the LID form excepts person A, leaving only person B"
    );
    app.panels.updates.status_privacy_list = vec![SAVED_JID.to_owned()];
    app.panels.updates.draft = "hello except pn".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![PERSON_B_JID.to_owned()]],
        "the exception under the PN form excepts person A, leaving only person B"
    );
}

/// The end-to-end close of the
/// stale form map. The privacy mirror was fetched before
/// the backend book learned person A's form mapping, so
/// the exception stands under A's LID form while the
/// first saved-contacts report (also pre-mapping) gives
/// the form map no LID edge. Once the mapping is learned,
/// the backend re-reports the set with A's alternate form;
/// the rebuilt form map canonicalizes the stale exception
/// at post time and A receives nothing.
#[test]
fn status_except_mode_excludes_once_a_late_report_teaches_the_form() {
    const PERSON_A_LID: &str = "111111111111111@lid";
    const PERSON_B_JID: &str = "6282222222222@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(SAVED_JID, "Person A", &[]),
            saved_contact(PERSON_B_JID, "Person B", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.panels.updates.status_privacy_mode = "except".to_owned();
    app.panels.updates.status_privacy_list = vec![PERSON_A_LID.to_owned()];
    assert_eq!(
        app.session.live.as_ref().unwrap().saved_contact_forms.get(PERSON_A_LID),
        None,
        "before the mapping is learned the form map has no edge for A's LID"
    );
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(SAVED_JID, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_B_JID, "Person B", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.session
            .live
            .as_ref()
            .unwrap()
            .saved_contact_forms
            .get(PERSON_A_LID)
            .map(String::as_str),
        Some(SAVED_JID),
        "the re-report teaches the form map A's LID edge"
    );
    app.panels.updates.draft = "hello except late form".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![PERSON_B_JID.to_owned()]],
        "the exception recorded under the LID form excepts person A end to end"
    );
}

/// The report the backend now
/// produces for a contact whose history record carried
/// both JID forms with no mappings-table pair: ONE entry,
/// the LID as its alternate (proven from the raw payload
/// by the backend test
/// history_inline_contact_with_both_forms_is_one_saved_
/// person_without_a_mappings_entry). Fed that report, the
/// people picker offers person A once, and an except-mode
/// post excludes A under EITHER form the exception names:
/// the person the user excepted receives nothing. Before
/// the backend fix this payload reported two entries with
/// no alternates, the picker listed both forms as
/// separate rows, and the exception removed only the form
/// it named.
#[test]
fn status_except_mode_excludes_a_both_forms_contact_under_either_form() {
    const PERSON_A_LID: &str = "111111111111111@lid";
    const PERSON_B_JID: &str = "6282222222222@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(SAVED_JID, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_B_JID, "Person B", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.privacy_contact_options(),
        vec![
            (SAVED_JID.to_owned(), "Person A".to_owned()),
            (PERSON_B_JID.to_owned(), "Person B".to_owned()),
        ],
        "one picker row per person: A's two forms are one row under the canonical JID"
    );
    app.panels.updates.status_privacy_mode = "except".to_owned();
    app.panels.updates.status_privacy_list = vec![PERSON_A_LID.to_owned()];
    app.panels.updates.draft = "hello except lid form".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![PERSON_B_JID.to_owned()]],
        "the exception under the LID form leaves person A with nothing"
    );
    app.panels.updates.status_privacy_list = vec![SAVED_JID.to_owned()];
    app.panels.updates.draft = "hello except pn form".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![PERSON_B_JID.to_owned()]],
        "the exception under the phone form leaves person A with nothing"
    );
}

/// A saved contact changes
/// numbers. The backend's re-report moves the person to
/// the new number as ONE entry (the old number's entry is
/// gone, not merely unlinked: the book's pairings stay
/// inverses across a re-point, proven from the raw
/// payloads by the backend re-point tests), the form map
/// follows, and an exception recorded under the person's
/// LID form still excepts them: the post reaches neither
/// of the person's numbers. The same holds for the
/// exception recorded against the new number's row.
#[test]
fn status_except_mode_follows_a_contact_to_their_new_number() {
    const PERSON_A_OLD: &str = "6281111111111@s.whatsapp.net";
    const PERSON_A_NEW: &str = "6289999999999@s.whatsapp.net";
    const PERSON_A_LID: &str = "111111111111111@lid";
    const PERSON_B_JID: &str = "6282222222222@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_A_OLD, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_B_JID, "Person B", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.panels.updates.status_privacy_mode = "except".to_owned();
    app.panels.updates.status_privacy_list = vec![PERSON_A_LID.to_owned()];
    // The re-point lands: one entry under the new number,
    // the LID as its alternate, no entry under the old.
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_A_NEW, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_B_JID, "Person B", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.session
            .live
            .as_ref()
            .unwrap()
            .saved_contact_forms
            .get(PERSON_A_LID)
            .map(String::as_str),
        Some(PERSON_A_NEW),
        "the form map follows the person to the new number"
    );
    assert_eq!(
        app.session.live.as_ref().unwrap().saved_contact_forms.get(PERSON_A_OLD),
        None,
        "the old number has no form edge any more"
    );
    app.panels.updates.draft = "hello except repoint".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![PERSON_B_JID.to_owned()]],
        "the LID-form exception excepts person A at the new number too: neither number receives the post"
    );
    app.panels.updates.status_privacy_list = vec![PERSON_A_NEW.to_owned()];
    app.panels.updates.draft = "hello except new row".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![PERSON_B_JID.to_owned()]],
        "the exception against the new number's row leaves person A with nothing"
    );
}

/// The placement the test
/// missed. The picker row for a both-forms contact carries
/// the canonical JID (the number), so excepting the
/// contact in the status editor stores the exception under
/// their NUMBER, through the real set_status_privacy write
/// path. When the contact then changes number, the
/// re-point report retires that number: the stored list
/// must follow the person to the new canonical key, the
/// healed list must go back to the account, and an
/// except-mode post must still leave the excepted person
/// with nothing.
#[test]
fn status_except_mode_follows_an_exception_recorded_under_the_old_number() {
    const PERSON_A_OLD: &str = "6281111111111@s.whatsapp.net";
    const PERSON_A_NEW: &str = "6289999999999@s.whatsapp.net";
    const PERSON_A_LID: &str = "111111111111111@lid";
    const PERSON_B_JID: &str = "6282222222222@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_A_OLD, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_B_JID, "Person B", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        app.privacy_contact_options().iter().any(|(jid, _)| jid == PERSON_A_OLD),
        "the picker's row for person A carries their number, the canonical JID"
    );
    app.set_status_privacy("except", vec![PERSON_A_OLD.to_owned()]);
    assert_eq!(
        app.panels.updates.status_privacy_list,
        vec![PERSON_A_OLD.to_owned()],
        "the editor stores the exception under the person's number"
    );
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("except".to_owned(), vec![PERSON_A_OLD.to_owned()])],
        "the editor's write carries the number placement"
    );
    // The re-point lands: one entry under the new number,
    // the LID as its alternate, no entry under the old.
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_A_NEW, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_B_JID, "Person B", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.updates.status_privacy_list,
        vec![PERSON_A_NEW.to_owned()],
        "the stored exception followed the person to the new number"
    );
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("except".to_owned(), vec![PERSON_A_NEW.to_owned()])],
        "the healed list is re-sent so the account record heals too"
    );
    app.panels.updates.draft = "hello except old placement".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![PERSON_B_JID.to_owned()]],
        "the excepted person receives nothing at the new number; only person B does"
    );
}

/// The share_with direction
/// of the same dangling entry. A person chosen under their
/// number keeps receiving after their number change: the
/// stored allowlist follows them, the heal goes back to
/// the account, and the backend's answer (the record as it
/// now stands) reads back as the healed list.
#[test]
fn status_share_with_mode_follows_a_choice_recorded_under_the_old_number() {
    const PERSON_A_OLD: &str = "6281111111111@s.whatsapp.net";
    const PERSON_A_NEW: &str = "6289999999999@s.whatsapp.net";
    const PERSON_A_LID: &str = "111111111111111@lid";
    const PERSON_B_JID: &str = "6282222222222@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_A_OLD, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_B_JID, "Person B", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.set_status_privacy("share_with", vec![PERSON_A_OLD.to_owned()]);
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("share_with".to_owned(), vec![PERSON_A_OLD.to_owned()])],
        "the editor's write carries the number placement"
    );
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_A_NEW, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_B_JID, "Person B", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.updates.status_privacy_list,
        vec![PERSON_A_NEW.to_owned()],
        "the stored choice followed the person to the new number"
    );
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("share_with".to_owned(), vec![PERSON_A_NEW.to_owned()])],
        "the healed list is re-sent so the account record heals too"
    );
    app.panels.updates.draft = "hello share with old placement".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![PERSON_A_NEW.to_owned()]],
        "the chosen person keeps receiving, at the new number"
    );
    // The backend's answer to the heal write re-asserts
    // the audience it now holds: a later read shows the
    // healed list, and adopting it sends nothing back.
    let mut state = std::collections::BTreeMap::new();
    state.insert("statusprivacy".to_owned(), "share_with".to_owned());
    state.insert("statusprivacy_list".to_owned(), PERSON_A_NEW.to_owned());
    tx.send(BackendEvent::PrivacyState(state)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.updates.status_privacy_list,
        vec![PERSON_A_NEW.to_owned()],
        "the read-back shows the healed list"
    );
    assert!(
        status_privacy_writes(&cmd_rx).is_empty(),
        "adopting the healed record sends nothing back"
    );
}

/// The contacts-mode side of the
/// same follow, after the backend learned to keep the
/// record's stored list in contacts mode (the list is
/// dormant there: a syncd Set replaces the record whole,
/// so a fresh action would erase it). The mirror still
/// follows the person locally, but the heal is NOT
/// re-sent: the command discards the list in this mode,
/// so the write cannot land, and the healed list reaches
/// the record with the next list-mode write instead.
#[test]
fn status_contacts_mode_heals_the_mirror_without_resending_the_list() {
    const PERSON_A_OLD: &str = "6281111111111@s.whatsapp.net";
    const PERSON_A_NEW: &str = "6289999999999@s.whatsapp.net";
    const PERSON_A_LID: &str = "111111111111111@lid";
    const PERSON_B_JID: &str = "6282222222222@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_A_OLD, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_B_JID, "Person B", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.set_status_privacy("contacts", vec![PERSON_A_OLD.to_owned()]);
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("contacts".to_owned(), vec![PERSON_A_OLD.to_owned()])],
        "control: the editor's contacts write left with the list it was given"
    );
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_A_NEW, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_B_JID, "Person B", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.updates.status_privacy_list,
        vec![PERSON_A_NEW.to_owned()],
        "the mirror still follows the person to the new number in contacts mode"
    );
    assert!(
        status_privacy_writes(&cmd_rx).is_empty(),
        "no heal write is dispatched in contacts mode: the command keeps the stored list there, so it could not land"
    );
}

/// The read-back loop the
/// contacts guard closes. The record's stored list still
/// names a person under their retired number; a privacy
/// state landing heals it in the mirror, and because the
/// backend (correctly) keeps answering with the stored
/// list in contacts mode, the same state lands again.
/// Neither landing may dispatch a heal write: the first
/// discarded write's own read-back would otherwise
/// re-trigger the heal on every state, forever, with no
/// user edit in between.
#[test]
fn status_contacts_mode_readback_of_an_unhealed_list_sends_no_heal_write() {
    const PERSON_A_OLD: &str = "6281111111111@s.whatsapp.net";
    const PERSON_A_NEW: &str = "6289999999999@s.whatsapp.net";
    const PERSON_A_LID: &str = "111111111111111@lid";
    const PERSON_B_JID: &str = "6282222222222@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_A_OLD, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_B_JID, "Person B", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_A_NEW, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_B_JID, "Person B", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let stored = || {
        let mut state = std::collections::BTreeMap::new();
        state.insert("statusprivacy".to_owned(), "contacts".to_owned());
        state.insert("statusprivacy_list".to_owned(), PERSON_A_OLD.to_owned());
        state
    };
    tx.send(BackendEvent::PrivacyState(stored())).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.updates.status_privacy_list,
        vec![PERSON_A_NEW.to_owned()],
        "the adopted list heals in the mirror even in contacts mode"
    );
    assert!(
        status_privacy_writes(&cmd_rx).is_empty(),
        "the heal is not sent back in contacts mode"
    );
    tx.send(BackendEvent::PrivacyState(stored())).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.updates.status_privacy_list,
        vec![PERSON_A_NEW.to_owned()],
        "the same stored list landing again changes nothing"
    );
    assert!(
        status_privacy_writes(&cmd_rx).is_empty(),
        "and it dispatches nothing again: no read-back heal loop"
    );
}

/// The cross-device
/// path. The re-point reports land BEFORE the account's
/// status record is fetched (the phone wrote the exception
/// under the old number; the backend's canonical rewrite
/// through the book returns a retired form unchanged, so
/// the record arrives naming the old number). The adopted
/// entry follows the person through the retired forms,
/// across two successive number changes, the heal goes
/// back to the account, and the post honors it.
#[test]
fn status_list_adopted_after_a_repoint_follows_the_person() {
    const PERSON_A_OLD: &str = "6281111111111@s.whatsapp.net";
    const PERSON_A_MID: &str = "6285555555555@s.whatsapp.net";
    const PERSON_A_NEW: &str = "6289999999999@s.whatsapp.net";
    const PERSON_A_LID: &str = "111111111111111@lid";
    const PERSON_B_JID: &str = "6282222222222@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx) = live_app();
    for number in [PERSON_A_OLD, PERSON_A_MID, PERSON_A_NEW] {
        tx.send(BackendEvent::SavedContacts {
            contacts: vec![
                saved_contact(number, "Person A", &[PERSON_A_LID]),
                saved_contact(PERSON_B_JID, "Person B", &[]),
            ],
        })
        .unwrap();
        drain_all(&mut app, &ctx);
    }
    assert!(
        status_privacy_writes(&cmd_rx).is_empty(),
        "reports landing with an empty stored list dispatch nothing"
    );
    let mut state = std::collections::BTreeMap::new();
    state.insert("statusprivacy".to_owned(), "except".to_owned());
    state.insert("statusprivacy_list".to_owned(), PERSON_A_OLD.to_owned());
    tx.send(BackendEvent::PrivacyState(state)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.updates.status_privacy_list,
        vec![PERSON_A_NEW.to_owned()],
        "the adopted entry followed the person across both number changes"
    );
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("except".to_owned(), vec![PERSON_A_NEW.to_owned()])],
        "the heal is re-sent so the account record follows too"
    );
    app.panels.updates.draft = "hello adopted exception".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![PERSON_B_JID.to_owned()]],
        "the adopted exception excepts person A at their current number"
    );
}

/// A report landing
/// with no re-point in it rewrites nothing and dispatches
/// nothing. The stored list keeps the exact forms it was
/// recorded in (here the editor's number placement), and
/// the exception still bites at post time.
#[test]
fn saved_contacts_report_without_a_repoint_leaves_the_status_list_alone() {
    const PERSON_A_OLD: &str = "6281111111111@s.whatsapp.net";
    const PERSON_A_LID: &str = "111111111111111@lid";
    const PERSON_B_JID: &str = "6282222222222@s.whatsapp.net";
    const PERSON_C_JID: &str = "6283333333333@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_A_OLD, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_B_JID, "Person B", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.set_status_privacy("except", vec![PERSON_A_OLD.to_owned()]);
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("except".to_owned(), vec![PERSON_A_OLD.to_owned()])]
    );
    // A later report with no re-point: the same persons,
    // plus one new saved contact.
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_A_OLD, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_B_JID, "Person B", &[]),
            saved_contact(PERSON_C_JID, "Person C", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.updates.status_privacy_list,
        vec![PERSON_A_OLD.to_owned()],
        "no re-point: the stored list is byte-identical"
    );
    assert!(status_privacy_writes(&cmd_rx).is_empty(), "no re-point: nothing is dispatched");
    app.panels.updates.draft = "hello no repoint".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![PERSON_B_JID.to_owned(), PERSON_C_JID.to_owned()]],
        "the exception still excepts person A; the new contact is in the audience"
    );
}

/// The atomic step. Person A
/// changes number and the old number is re-saved under a
/// new contact B inside ONE report, so the old number
/// never appears absent: the flattened form maps show it
/// present throughout, under a canonical key that is
/// string-identical for A's old entry and B's new one.
/// The entry grouping is the evidence that separates the
/// two (A's LID sits with the new number, the old number
/// sits with B's LID), and the follow is learned from
/// it: the stored exception, recorded under the old
/// number through the real set_status_privacy, follows A
/// to the new number, the heal goes back to the account,
/// and an except-mode post reaches B and C but not A.
#[test]
fn status_except_mode_follows_an_exception_when_the_number_is_resaved_in_the_same_report() {
    const PERSON_A_OLD: &str = "6281111111111@s.whatsapp.net";
    const PERSON_A_NEW: &str = "6289999999999@s.whatsapp.net";
    const PERSON_A_LID: &str = "111111111111111@lid";
    const PERSON_B_LID: &str = "222222222222222@lid";
    const PERSON_C_JID: &str = "6283333333333@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_A_OLD, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_C_JID, "Person C", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.set_status_privacy("except", vec![PERSON_A_OLD.to_owned()]);
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("except".to_owned(), vec![PERSON_A_OLD.to_owned()])],
        "the editor's write carries the old number placement"
    );
    // The atomic step lands as a single report: A under
    // the new number with the same LID, B under the old
    // number with B's own LID, C unchanged.
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_A_NEW, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_A_OLD, "Person B", &[PERSON_B_LID]),
            saved_contact(PERSON_C_JID, "Person C", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.updates.status_privacy_list,
        vec![PERSON_A_NEW.to_owned()],
        "the stored exception followed person A to the new number"
    );
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("except".to_owned(), vec![PERSON_A_NEW.to_owned()])],
        "the healed list is re-sent so the account record heals too"
    );
    app.panels.updates.draft = "hello atomic except".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![PERSON_A_OLD.to_owned(), PERSON_C_JID.to_owned()]],
        "person A receives nothing; B (the old number's new holder) and C do"
    );
}

/// The same
/// atomic step against an allowlist recorded under the
/// old number. The choice follows A to the new number,
/// and the post reaches A there and NOT B at the old
/// number.
#[test]
fn status_share_with_mode_follows_a_choice_when_the_number_is_resaved_in_the_same_report() {
    const PERSON_A_OLD: &str = "6281111111111@s.whatsapp.net";
    const PERSON_A_NEW: &str = "6289999999999@s.whatsapp.net";
    const PERSON_A_LID: &str = "111111111111111@lid";
    const PERSON_B_LID: &str = "222222222222222@lid";
    const PERSON_C_JID: &str = "6283333333333@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_A_OLD, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_C_JID, "Person C", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.set_status_privacy("share_with", vec![PERSON_A_OLD.to_owned()]);
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("share_with".to_owned(), vec![PERSON_A_OLD.to_owned()])],
        "the editor's write carries the old number placement"
    );
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_A_NEW, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_A_OLD, "Person B", &[PERSON_B_LID]),
            saved_contact(PERSON_C_JID, "Person C", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.updates.status_privacy_list,
        vec![PERSON_A_NEW.to_owned()],
        "the stored choice followed person A to the new number"
    );
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("share_with".to_owned(), vec![PERSON_A_NEW.to_owned()])],
        "the healed list is re-sent so the account record heals too"
    );
    app.panels.updates.draft = "hello atomic share with".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![PERSON_A_NEW.to_owned()]],
        "the post reaches person A at the new number, not B at the old one"
    );
}

/// H-1 vanished owner, share_with:
/// person X is removed from the saved set entirely and
/// their number is re-saved under B in the same report.
/// No follow can be learned (X stands nowhere in the new
/// report), so the stored allowlist entry naming the
/// number names nobody now: it drops out of the list
/// rather than retargeting to B, the heal goes back to
/// the account, and the post refuses with no recipients
/// instead of delivering to B.
#[test]
fn status_share_with_entry_drops_when_its_person_leaves_and_the_number_is_resaved() {
    const PERSON_X_JID: &str = "6281111111111@s.whatsapp.net";
    const PERSON_X_LID: &str = "111111111111111@lid";
    const PERSON_B_LID: &str = "222222222222222@lid";
    const PERSON_C_JID: &str = "6283333333333@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_X_JID, "Person X", &[PERSON_X_LID]),
            saved_contact(PERSON_C_JID, "Person C", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.set_status_privacy("share_with", vec![PERSON_X_JID.to_owned()]);
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("share_with".to_owned(), vec![PERSON_X_JID.to_owned()])]
    );
    // X is gone from the report entirely; the number
    // stands under B, with B's own LID.
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_X_JID, "Person B", &[PERSON_B_LID]),
            saved_contact(PERSON_C_JID, "Person C", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.updates.status_privacy_list,
        Vec::<String>::new(),
        "the entry naming the vanished person's number drops out of the list"
    );
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("share_with".to_owned(), Vec::<String>::new())],
        "the healed list is re-sent so the account record drops it too"
    );
    app.panels.updates.draft = "hello vanished share with".to_owned();
    app.post_my_status();
    assert!(
        posted_recipients(&cmd_rx).is_empty(),
        "the post delivers to nobody, in particular not to B at the recycled number"
    );
    assert!(app.panels.updates.error.is_some(), "the post refuses with the no-recipients error");
}

/// The
/// same removal and re-save against an exception list.
/// The entry was X's exception; with X gone it excludes
/// nobody new, so it drops out and B, a saved contact
/// the user never excepted, still receives the post.
#[test]
fn status_except_entry_drops_when_its_person_leaves_and_the_number_is_resaved() {
    const PERSON_X_JID: &str = "6281111111111@s.whatsapp.net";
    const PERSON_X_LID: &str = "111111111111111@lid";
    const PERSON_B_LID: &str = "222222222222222@lid";
    const PERSON_C_JID: &str = "6283333333333@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_X_JID, "Person X", &[PERSON_X_LID]),
            saved_contact(PERSON_C_JID, "Person C", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.set_status_privacy("except", vec![PERSON_X_JID.to_owned()]);
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("except".to_owned(), vec![PERSON_X_JID.to_owned()])]
    );
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_X_JID, "Person B", &[PERSON_B_LID]),
            saved_contact(PERSON_C_JID, "Person C", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.updates.status_privacy_list,
        Vec::<String>::new(),
        "the vanished person's exception drops out of the list"
    );
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("except".to_owned(), Vec::<String>::new())],
        "the healed list is re-sent so the account record drops it too"
    );
    app.panels.updates.draft = "hello vanished except".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![PERSON_X_JID.to_owned(), PERSON_C_JID.to_owned()]],
        "B (the number's new holder) and C receive the post; the dropped exception excludes nobody"
    );
}

/// The category exception
/// editor's checked state follows the person. The mirror
/// entry names person A under their old number; after a
/// mid-session re-point their editor row carries the new
/// number, and the row must display as excepted (the
/// account still excepts them) and unchecking it must
/// remove the retired-form entry. The comparison and
/// the toggle go through the session's stored-JID
/// resolution, the same one the status surfaces use;
/// the draw itself is immediate-mode egui and not
/// reachable in this harness, so the pin is on the two
/// helpers the draw calls.
#[test]
fn privacy_exception_editor_follows_a_repoint() {
    const PERSON_A_OLD: &str = "6281111111111@s.whatsapp.net";
    const PERSON_A_NEW: &str = "6289999999999@s.whatsapp.net";
    const PERSON_A_LID: &str = "111111111111111@lid";
    const PERSON_B_JID: &str = "6282222222222@s.whatsapp.net";
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_A_OLD, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_B_JID, "Person B", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.set_privacy_exceptions("last", vec![PERSON_A_OLD.to_owned()]);
    let mirror = app.session.privacy_exception_lists.get("last").unwrap().clone();
    assert!(app.privacy_exception_contains(&mirror, PERSON_A_OLD), "checked before the re-point");
    assert!(!app.privacy_exception_contains(&mirror, PERSON_B_JID), "person B is not excepted");
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_A_NEW, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_B_JID, "Person B", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        app.privacy_exception_contains(&mirror, PERSON_A_NEW),
        "the row under the new number displays as excepted"
    );
    assert_eq!(
        app.privacy_exception_toggled(&mirror, PERSON_A_NEW, true),
        Vec::<String>::new(),
        "unchecking the row removes the entry recorded under the retired number"
    );
    assert_eq!(
        app.privacy_exception_toggled(&mirror, PERSON_B_JID, false),
        vec![PERSON_A_OLD.to_owned(), PERSON_B_JID.to_owned()],
        "checking another row appends its current canonical key"
    );
}

/// A number handoff inside ONE
/// report step. B changes number (pnB to pnC) and A
/// changes into the number B just vacated (pnA to pnB),
/// so the step learns two follows in a chain: pnA -> pnB
/// (A's move) and pnB -> pnC (B's move, out of the key A
/// now stands under). The stored exception names pnA.
/// The heal must stop at pnB, the canonical key the
/// first follow lands on: that key's own outgoing edge
/// is the other person's move.
#[test]
fn status_except_mode_follows_the_first_move_of_a_same_step_number_handoff() {
    const PERSON_A_OLD: &str = "6281111111111@s.whatsapp.net";
    const SHARED_NUMBER: &str = "6282222222222@s.whatsapp.net";
    const PERSON_B_NEW: &str = "6289999999999@s.whatsapp.net";
    const PERSON_A_LID: &str = "111111111111111@lid";
    const PERSON_B_LID: &str = "222222222222222@lid";
    const PERSON_C_JID: &str = "6283333333333@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_A_OLD, "Person A", &[PERSON_A_LID]),
            saved_contact(SHARED_NUMBER, "Person B", &[PERSON_B_LID]),
            saved_contact(PERSON_C_JID, "Person C", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.set_status_privacy("except", vec![PERSON_A_OLD.to_owned()]);
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("except".to_owned(), vec![PERSON_A_OLD.to_owned()])],
        "the editor's write carries the old number placement"
    );
    // The handoff lands as a single report: B under the
    // new number with B's LID, A under B's vacated number
    // with A's LID, C unchanged.
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_B_NEW, "Person B", &[PERSON_B_LID]),
            saved_contact(SHARED_NUMBER, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_C_JID, "Person C", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.updates.status_privacy_list,
        vec![SHARED_NUMBER.to_owned()],
        "the stored exception followed person A to the number they took, not one move further"
    );
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("except".to_owned(), vec![SHARED_NUMBER.to_owned()])],
        "the healed list re-sent to the account record names person A's new number"
    );
    app.panels.updates.draft = "hello handoff chain".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![PERSON_C_JID.to_owned(), PERSON_B_NEW.to_owned()]],
        "person A receives nothing at the number they took; B (not excepted) and C receive"
    );
}

/// A
/// same-step swap. A and B exchange numbers in one
/// report step, so the two follows form a cycle
/// (pnA -> pnB, pnB -> pnA). The stored share_with
/// choice names pnA. Each follow target is a canonical
/// key of the new report, so the heal stops at the
/// first key it reaches, which is the entry's own
/// person's new key, and the post delivers to A at pnB.
#[test]
fn status_share_with_mode_follows_each_person_across_a_same_step_number_swap() {
    const PERSON_A_NUMBER: &str = "6281111111111@s.whatsapp.net";
    const PERSON_B_NUMBER: &str = "6282222222222@s.whatsapp.net";
    const PERSON_A_LID: &str = "111111111111111@lid";
    const PERSON_B_LID: &str = "222222222222222@lid";
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_A_NUMBER, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_B_NUMBER, "Person B", &[PERSON_B_LID]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.set_status_privacy("share_with", vec![PERSON_A_NUMBER.to_owned()]);
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("share_with".to_owned(), vec![PERSON_A_NUMBER.to_owned()])],
        "the editor's write carries the number placement"
    );
    // The swap lands as a single report: A under B's
    // number with A's LID, B under A's number with B's
    // LID.
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_B_NUMBER, "Person A", &[PERSON_A_LID]),
            saved_contact(PERSON_A_NUMBER, "Person B", &[PERSON_B_LID]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.updates.status_privacy_list,
        vec![PERSON_B_NUMBER.to_owned()],
        "the stored choice followed person A to the number they took in the swap"
    );
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("share_with".to_owned(), vec![PERSON_B_NUMBER.to_owned()])],
        "the healed list is re-sent so the account record heals too"
    );
    app.panels.updates.draft = "hello swap".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![PERSON_B_NUMBER.to_owned()]],
        "the post delivers to person A at their new number, not to B at A's old one"
    );
}

/// The stop rule
/// must not shorten the legitimate transitive walk.
/// Person A changes number across TWO successive steps
/// (pn1 to pn2, then pn2 to pn3) while the stored list
/// is empty; a record the phone wrote under pn1 is
/// adopted only afterwards. The intermediate pn2 is
/// absent from the current form map (it retired in the
/// second step and nobody holds it), so the heal walk
/// passes through it and lands on pn3: the adoption
/// case pinned, re-pinned against the walk that
/// now stops at canonical keys.
#[test]
fn status_list_adopted_after_two_repoints_still_walks_the_whole_chain() {
    const PERSON_A_FIRST: &str = "6281111111111@s.whatsapp.net";
    const PERSON_A_SECOND: &str = "6285555555555@s.whatsapp.net";
    const PERSON_A_THIRD: &str = "6289999999999@s.whatsapp.net";
    const PERSON_A_LID: &str = "111111111111111@lid";
    const PERSON_B_JID: &str = "6282222222222@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx) = live_app();
    for number in [PERSON_A_FIRST, PERSON_A_SECOND, PERSON_A_THIRD] {
        tx.send(BackendEvent::SavedContacts {
            contacts: vec![
                saved_contact(number, "Person A", &[PERSON_A_LID]),
                saved_contact(PERSON_B_JID, "Person B", &[]),
            ],
        })
        .unwrap();
        drain_all(&mut app, &ctx);
    }
    assert!(
        status_privacy_writes(&cmd_rx).is_empty(),
        "reports landing with an empty stored list dispatch nothing"
    );
    let mut state = std::collections::BTreeMap::new();
    state.insert("statusprivacy".to_owned(), "except".to_owned());
    state.insert("statusprivacy_list".to_owned(), PERSON_A_FIRST.to_owned());
    tx.send(BackendEvent::PrivacyState(state)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.updates.status_privacy_list,
        vec![PERSON_A_THIRD.to_owned()],
        "the adopted entry walked both retired edges and landed on the current number"
    );
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("except".to_owned(), vec![PERSON_A_THIRD.to_owned()])],
        "the heal is re-sent so the account record follows too"
    );
    app.panels.updates.draft = "hello adopted chain".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![PERSON_B_JID.to_owned()]],
        "the adopted exception excepts person A at their current number"
    );
}

/// The late-adoption two-step
/// case the stop rule misanswered. Person P moves
/// pn1 to pn2 in one report step and pn2 to pn3 in the
/// next, and pn2 is recycled to saved contact R in the
/// very step of the second move. A status record the
/// phone wrote under pn1 is first fetched only after
/// both steps. The session holds both retired edges and
/// each speaks for P: the second was learned a step
/// later than the first, so the adoption heal follows
/// both and lands on pn3, even though pn2 stands in the
/// current form map as R's key. Under the stop rule the
/// walk halted at pn2 and the heal named R in P's place,
/// in the mirror and in the account record alike.
#[test]
fn status_except_mode_follows_a_record_adopted_after_the_intermediate_number_was_recycled() {
    const PERSON_P_FIRST: &str = "6281111111111@s.whatsapp.net";
    const PERSON_P_SECOND: &str = "6285555555555@s.whatsapp.net";
    const PERSON_P_THIRD: &str = "6289999999999@s.whatsapp.net";
    const PERSON_P_LID: &str = "111111111111111@lid";
    const PERSON_R_LID: &str = "222222222222222@lid";
    const PERSON_C_JID: &str = "6283333333333@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx) = live_app();
    // First report: P under pn1, C alongside.
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_P_FIRST, "Person P", &[PERSON_P_LID]),
            saved_contact(PERSON_C_JID, "Person C", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    // Second report: P moves pn1 to pn2.
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_P_SECOND, "Person P", &[PERSON_P_LID]),
            saved_contact(PERSON_C_JID, "Person C", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    // Third report: P moves pn2 to pn3, and pn2 is
    // recycled to R in the same report.
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_P_THIRD, "Person P", &[PERSON_P_LID]),
            saved_contact(PERSON_P_SECOND, "Person R", &[PERSON_R_LID]),
            saved_contact(PERSON_C_JID, "Person C", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        status_privacy_writes(&cmd_rx).is_empty(),
        "reports landing with an empty stored list dispatch nothing"
    );
    // The record naming pn1 is first fetched only now,
    // after both moves have landed.
    let mut state = std::collections::BTreeMap::new();
    state.insert("statusprivacy".to_owned(), "except".to_owned());
    state.insert("statusprivacy_list".to_owned(), PERSON_P_FIRST.to_owned());
    tx.send(BackendEvent::PrivacyState(state)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.updates.status_privacy_list,
        vec![PERSON_P_THIRD.to_owned()],
        "the adopted entry followed both of P's moves and landed on pn3, not on pn2's new holder"
    );
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("except".to_owned(), vec![PERSON_P_THIRD.to_owned()])],
        "the heal re-sent to the account record names pn3, not R"
    );
    app.panels.updates.draft = "hello late adoption".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![PERSON_C_JID.to_owned(), PERSON_P_SECOND.to_owned()]],
        "P is excepted at pn3; R (not excepted) and C receive"
    );
}

/// The same two moves
/// and the same late adoption, with the record naming
/// pn1 as the only share_with choice. The heal follows
/// both edges to pn3, so the post delivers to P at pn3;
/// R, who merely holds the intermediate number now,
/// receives nothing. Under the stop rule the choice
/// healed to pn2 and the post delivered to R instead of
/// P.
#[test]
fn status_share_with_mode_follows_a_record_adopted_after_the_intermediate_number_was_recycled() {
    const PERSON_P_FIRST: &str = "6281111111111@s.whatsapp.net";
    const PERSON_P_SECOND: &str = "6285555555555@s.whatsapp.net";
    const PERSON_P_THIRD: &str = "6289999999999@s.whatsapp.net";
    const PERSON_P_LID: &str = "111111111111111@lid";
    const PERSON_R_LID: &str = "222222222222222@lid";
    const PERSON_C_JID: &str = "6283333333333@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_P_FIRST, "Person P", &[PERSON_P_LID]),
            saved_contact(PERSON_C_JID, "Person C", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_P_SECOND, "Person P", &[PERSON_P_LID]),
            saved_contact(PERSON_C_JID, "Person C", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(PERSON_P_THIRD, "Person P", &[PERSON_P_LID]),
            saved_contact(PERSON_P_SECOND, "Person R", &[PERSON_R_LID]),
            saved_contact(PERSON_C_JID, "Person C", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        status_privacy_writes(&cmd_rx).is_empty(),
        "reports landing with an empty stored list dispatch nothing"
    );
    let mut state = std::collections::BTreeMap::new();
    state.insert("statusprivacy".to_owned(), "share_with".to_owned());
    state.insert("statusprivacy_list".to_owned(), PERSON_P_FIRST.to_owned());
    tx.send(BackendEvent::PrivacyState(state)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.updates.status_privacy_list,
        vec![PERSON_P_THIRD.to_owned()],
        "the adopted choice followed both of P's moves and landed on pn3, not on pn2's new holder"
    );
    assert_eq!(
        status_privacy_writes(&cmd_rx),
        vec![("share_with".to_owned(), vec![PERSON_P_THIRD.to_owned()])],
        "the heal re-sent to the account record names pn3, not R"
    );
    app.panels.updates.draft = "hello late adoption".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![PERSON_P_THIRD.to_owned()]],
        "the post delivers to P at pn3, not to R at the intermediate number"
    );
}

/// A SavedContacts report
/// that omits a contact (the removal case) shrinks the
/// status audience with it: the removed contact receives
/// nothing from the next post.
#[test]
fn status_audience_shrinks_when_a_contact_is_removed() {
    const PERSON_B_JID: &str = "6282222222222@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![
            saved_contact(SAVED_JID, "Person A", &[]),
            saved_contact(PERSON_B_JID, "Person B", &[]),
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.panels.updates.status_privacy_mode = "contacts".to_owned();
    app.panels.updates.draft = "hello both".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![SAVED_JID.to_owned(), PERSON_B_JID.to_owned()]],
        "contacts mode posts to both saved contacts"
    );
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![saved_contact(PERSON_B_JID, "Person B", &[])],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.panels.updates.draft = "hello after removal".to_owned();
    app.post_my_status();
    assert_eq!(
        posted_recipients(&cmd_rx),
        vec![vec![PERSON_B_JID.to_owned()]],
        "after the removal report only the remaining contact receives the post"
    );
}

/// The people picker offers one
/// row per person: a DM chat addressed under person A's
/// LID form and A's saved-contact entry (canonical PN,
/// LID as alternate) collapse into a single option keyed
/// by the canonical PN JID.
#[test]
fn privacy_contact_options_dedup_by_person_across_jid_forms() {
    const PERSON_A_LID: &str = "111111111111111@lid";
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert_titled(PERSON_A_LID, "Saved Sarah")).unwrap();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![saved_contact(SAVED_JID, "Saved Sarah", &[PERSON_A_LID])],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.privacy_contact_options(),
        vec![(SAVED_JID.to_owned(), "Saved Sarah".to_owned())],
        "exactly one option for person A, keyed by the canonical PN JID"
    );
}

pub(super) fn stored_messages(app: &App) -> &Vec<(i64, Message)> {
    app.session
        .live
        .as_ref()
        .unwrap()
        .messages
        .get(&jid_id(CHAT_JID))
        .expect("the chat has messages")
}

pub(super) fn call_changed(
    call_id: &str,
    phase: backend::CallPhase,
    seconds: u32,
    reason: Option<&str>,
) -> BackendEvent {
    BackendEvent::CallChanged {
        call_id: call_id.to_owned(),
        chat_jid: CHAT_JID.to_owned(),
        phase,
        seconds,
        reason: reason.map(str::to_owned),
    }
}

pub(super) fn archived_calls(app: &App) -> Vec<backend::CallRecord> {
    app.session.live.as_ref().unwrap().store.as_ref().unwrap().call_history().unwrap()
}


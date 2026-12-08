// Chat-state routing tests: profile and settings events.

/// The connect-time profile read-back populates the editor:
/// the account becomes the editor's truth and the buffers
/// take its values, so the panel opens on the account's real
/// name and About, not on the settings cache.
#[test]
pub(super) fn own_profile_read_back_populates_the_editor() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    tx.send(own_profile("Real Name", "Real about")).unwrap();
    drain_all(&mut app, &ctx);
    let account = app.panels.my_profile.account.as_ref().expect("the account is adopted");
    assert_eq!(account.name, "Real Name");
    assert_eq!(app.panels.my_profile.name, "Real Name");
    assert_eq!(app.panels.my_profile.about, "Real about");
    assert!(!app.panels.my_profile.live_dirty());
    assert!(cmd_rx.try_recv().is_err(), "adopting a read-back sends nothing back");
}

/// A read-back landing mid-edit updates the account truth
/// but never the buffers: what the user typed stays theirs.
#[test]
pub(super) fn own_profile_read_back_does_not_clobber_a_dirty_editor() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(own_profile("Account Name", "Account about")).unwrap();
    drain_all(&mut app, &ctx);
    app.panels.my_profile.name = "Typed Name".to_owned();
    tx.send(own_profile("Changed Elsewhere", "Account about")).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.panels.my_profile.name, "Typed Name", "the edit buffer is untouched");
    assert_eq!(
        app.panels.my_profile.account.as_ref().unwrap().name,
        "Changed Elsewhere",
        "the account truth still advances"
    );
    assert!(app.panels.my_profile.live_dirty(), "the buffer now differs from the account");
}

/// Opening the editor asks the backend for a fresh read-back.
#[test]
pub(super) fn open_my_profile_requests_a_fresh_read_back() {
    let (mut app, _tx, _ctx, cmd_rx, _data_dir_guard) = live_app();
    app.open_my_profile();
    assert!(app.panels.my_profile_open);
    assert_eq!(cmd_rx.try_recv().unwrap(), BackendCommand::FetchOwnProfile);
}

/// A save sends exactly the changed fields, marks the save
/// in flight, and resolves when the backend's re-read lands:
/// the phase clears, the buffers adopt the re-read values,
/// and no toast speaks (the editor showing the saved values
/// is the confirmation).
#[test]
pub(super) fn own_profile_save_sends_changed_fields_and_resolves_on_the_read_back() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    tx.send(own_profile("Account Name", "Account about")).unwrap();
    drain_all(&mut app, &ctx);

    app.panels.my_profile.name = "New Name".to_owned();
    app.save_my_profile_in_place();
    assert_eq!(app.panels.my_profile.save_phase, crate::profile::SavePhase::Saving);
    assert_eq!(
        cmd_rx.try_recv().unwrap(),
        BackendCommand::UpdateOwnProfile {
            name: Some("New Name".to_owned()),
            about: None,
            photo: None,
        },
        "only the changed field is sent"
    );

    tx.send(own_profile("New Name", "Account about")).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.panels.my_profile.save_phase, crate::profile::SavePhase::Idle);
    assert_eq!(app.panels.my_profile.name, "New Name");
    assert!(app.shell.notice.is_none(), "a settled save needs no toast");
}

/// A profile save whose dispatch fails must
/// not strand the Saving phase: it clears only in the
/// read-back and save-failed event arms, which a
/// command that never left cannot produce.
#[test]
pub(super) fn an_own_profile_save_on_a_dead_channel_does_not_strand_saving() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    tx.send(own_profile("Account Name", "Account about")).unwrap();
    drain_all(&mut app, &ctx);
    app.panels.my_profile.name = "New Name".to_owned();
    drop(cmd_rx);
    app.save_my_profile_in_place();
    assert_ne!(
        app.panels.my_profile.save_phase,
        crate::profile::SavePhase::Saving,
        "the phase must settle on a dispatch failure"
    );
}

/// At the 320x480 minimum window the profile
/// panel fits: the title and the back button stay on
/// screen, and the form's Phone section is reachable by
/// scrolling the form.
#[test]
pub(super) fn the_my_profile_panel_fits_the_minimum_window() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(own_profile("Account Name", "Account about")).unwrap();
    drain_all(&mut app, &ctx);
    let tokens = app.tokens();
    let mode = app.my_profile_mode();
    let screen = eframe::egui::Rect::from_min_size(
        eframe::egui::Pos2::ZERO,
        eframe::egui::Vec2::new(320.0, 480.0),
    );
    let mut frame = 0u32;
    let mut run = |events: Vec<eframe::egui::Event>| {
        frame += 1;
        let input = eframe::egui::RawInput {
            screen_rect: Some(screen),
            time: Some(f64::from(frame) * 0.05),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            eframe::egui::CentralPanel::default().show(ui, |ui| {
                crate::profile::draw_my_profile_body(
                    ui,
                    tokens,
                    &mut app.panels.my_profile,
                    mode,
                    crate::profile::MyProfileRows { username: None, phone: Some("+10000000000") }, None,
                );
            });
        });
        out.textures_delta.clear();
        out
    };
    let mut out = run(Vec::new());
    for _ in 0..2 {
        out = run(Vec::new());
    }
    let text_rect = |out: &eframe::egui::FullOutput, needle: &str| {
        out.shapes.iter().find_map(|clipped| match &clipped.shape {
            eframe::egui::Shape::Text(t) if t.galley.job.text.contains(needle) => {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        })
    };
    let title = text_rect(&out, "Profile").expect("the title paints");
    assert!(
        title.top() >= 0.0 && title.bottom() <= 480.0,
        "the title {title:?} escapes the 320x480 window"
    );
    let close = text_rect(&out, "\u{e5c4}").expect("the back glyph paints");
    assert!(
        close.top() >= 0.0 && close.bottom() <= 480.0,
        "the back button {close:?} escapes the 320x480 window"
    );
    run(vec![eframe::egui::Event::PointerMoved(eframe::egui::pos2(160.0, 240.0))]);
    for _ in 0..8 {
        out = run(vec![
            eframe::egui::Event::PointerMoved(eframe::egui::pos2(160.0, 240.0)),
            eframe::egui::Event::MouseWheel {
                unit: eframe::egui::MouseWheelUnit::Line,
                delta: eframe::egui::vec2(0.0, -10.0),
                phase: eframe::egui::TouchPhase::Move,
                source: eframe::egui::MouseWheelSource::Unknown,
                modifiers: eframe::egui::Modifiers::NONE,
            },
        ]);
    }
    let phone = text_rect(&out, "+10000000000").expect("the Phone row paints");
    assert!(
        phone.top() >= 0.0 && phone.bottom() <= 480.0,
        "the Phone row {phone:?} is not reachable inside the 320x480 window"
    );
}

/// A failed save reports the server's reason in the panel
/// state and reverts the buffers to the account values the
/// server kept; the reconciling re-read that follows the
/// failure changes nothing.
#[test]
pub(super) fn own_profile_save_failure_reverts_and_reports() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(own_profile("Account Name", "Account about")).unwrap();
    drain_all(&mut app, &ctx);

    app.panels.my_profile.name = "Rejected Name".to_owned();
    app.save_my_profile_in_place();
    tx.send(BackendEvent::OwnProfileSaveFailed {
        message: "Profile change failed: the name cannot be empty.".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.my_profile.save_phase,
        crate::profile::SavePhase::Failed(
            "Profile change failed: the name cannot be empty.".to_owned()
        )
    );
    assert_eq!(app.panels.my_profile.name, "Account Name", "buffers revert to the account");

    tx.send(own_profile("Account Name", "Account about")).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.panels.my_profile.name, "Account Name");
    assert!(
        matches!(app.panels.my_profile.save_phase, crate::profile::SavePhase::Failed(_)),
        "the failure stays visible until the next attempt"
    );
}

/// Before the device is linked there is no account to save
/// to: the editor reports the not-linked mode and a save
/// sends nothing.
#[test]
pub(super) fn own_profile_save_is_refused_until_linked() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    tx.send(own_profile("Account Name", "Account about")).unwrap();
    drain_all(&mut app, &ctx);
    app.session.live.as_mut().unwrap().status = LinkStatus::WaitingQr;
    assert_eq!(app.my_profile_mode(), crate::profile::MyProfileMode::NotLinked);
    app.panels.my_profile.name = "New Name".to_owned();
    app.save_my_profile_in_place();
    assert!(cmd_rx.try_recv().is_err(), "no command leaves while unlinked");
    assert_eq!(app.panels.my_profile.save_phase, crate::profile::SavePhase::Idle);
}

/// The blocked set no longer persists in the plaintext
/// settings document (privacy audit A6): its ids are FNV-1a
/// hashes of phone-number JIDs, and the phone-number space
/// is small enough to dictionary-reverse, so the set's home
/// is the encrypted archive store (covered by the store
/// round-trip test). The settings JSON must not carry the
/// field at all, which also scrubs the legacy copy older
/// builds wrote on the next settings save.
#[test]
pub(super) fn settings_json_never_carries_the_blocked_set() {
    let (mut app, _tx, _ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.session.blocked_chats.insert(424_242);
    let json = app.settings_json();
    assert!(
        json.get("blocked_chats").is_none(),
        "the settings document must not hold the blocked set: {json}"
    );
    assert!(
        !json.to_string().contains("424242"),
        "no blocked id leaks into any other settings field"
    );
}

/// Each harness app gets a data home of its own: a
/// setting the first app persists must not seed the
/// second app, and the two homes must differ (the
/// shared home used to resolve both to the same
/// directory, so the second app could start from the
/// first app's saved settings). The homes compared are
/// the ones the harness gave each app, not the live
/// override: another fixture pinning between the build
/// and the read would make the override report its own
/// home for both.
#[test]
pub(super) fn each_harness_app_gets_its_own_data_home() {
    let (mut app, _tx, _ctx, _cmd_rx, first_guard) = live_app();
    app.settings.read_receipts = false;
    app.persist_settings().expect("settings persist to the harness home");
    let (app2, _tx, _ctx, _cmd_rx, second_guard) = live_app();
    assert_ne!(
        first_guard.pinned_home(),
        second_guard.pinned_home(),
        "each harness app gets its own home"
    );
    assert!(
        app2.settings.read_receipts,
        "the second app starts from the built-in defaults, not the first app's saved setting"
    );
}

/// A chat clear removes the cleared rows' media files
/// even while another harness app pins its own home:
/// this test holds the data-dir lock from its own app
/// build to its last assertion, so the parallel app's
/// pin waits until the clear has resolved this test's
/// home. Without the lock the clear resolves the other
/// app's home and the seeded files survive.
#[test]
pub(super) fn parallel_harness_app_pinning_does_not_retarget_a_clear() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "u1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "plain",
        BASE_TS,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    let (download, cache) = seed_media_files(CHAT_JID, "u1");
    assert!(download.exists() && cache.exists(), "the seeded files start out present");
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let done_flag = std::sync::Arc::clone(&done);
    let pinner = std::thread::spawn(move || {
        while !done_flag.load(std::sync::atomic::Ordering::SeqCst) {
            let _harness = live_app();
        }
    });
    std::thread::sleep(std::time::Duration::from_secs(1));
    tx.send(BackendEvent::ChatCleared {
        chat_jid: CHAT_JID.to_owned(),
        delete_starred: true,
        last_message_timestamp: None,
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    done.store(true, std::sync::atomic::Ordering::SeqCst);
    drop(_data_dir_guard);
    pinner.join().expect("the pinner thread finishes");
    assert!(!download.exists(), "the download of the cleared row is removed");
    assert!(!cache.exists(), "the cached playback file of the cleared row is removed");
}

/// A home an earlier process with this pid left behind
/// does not seed the app: the harness empties the minted
/// home before the app loads, so the app starts from the
/// built-in defaults even when the earlier process saved
/// settings there. The lock is held from the counter read
/// to the app build, so no other test can advance the
/// counter between the two and the seeded path is the one
/// the harness mints.
#[test]
pub(super) fn a_home_left_by_an_earlier_process_starts_from_defaults() {
    let _data_dir_guard = backend::acquire_data_dir_lock();
    let counter = TEST_HOME_COUNTER.load(std::sync::atomic::Ordering::SeqCst);
    let stale_home = std::env::temp_dir().join(format!(
        "whatNext-chat-state-routing-test-home-{}-{}",
        std::process::id(),
        counter
    ));
    let _ = std::fs::remove_dir_all(&stale_home);
    std::fs::create_dir_all(&stale_home).unwrap();
    std::fs::write(stale_home.join("settings.json"), r#"{"read_receipts":false}"#).unwrap();
    let (app, _tx, _ctx, _cmd_rx, _app_guard) = live_app();
    assert!(
        app.settings.read_receipts,
        "a home left by an earlier process must not seed the settings of the app"
    );
}

/// The font-size preference persists in the settings
/// document: what the Appearance chips set is what
/// persist_settings writes, at every offered step, so a
/// restart reopens at the chosen size (the loader reads
/// the same key back, clamped to the offered range).
#[test]
pub(super) fn settings_json_carries_the_font_size_preference() {
    let (mut app, _tx, _ctx, _cmd_rx, _data_dir_guard) = live_app();
    for percent in [85_u32, 100, 115] {
        app.settings.zoom_percent = percent;
        assert_eq!(
            app.settings_json()["zoom_percent"],
            serde_json::json!(percent),
            "the {percent}% step must reach the settings document"
        );
    }
}

/// The removed Custom title bar toggle leaves no trace in
/// the settings document: its field was never persisted
/// (nothing read it back either), and the field itself is
/// gone, so no key may appear here.
#[test]
pub(super) fn settings_json_has_no_custom_title_bar_key() {
    let (app, _tx, _ctx, _cmd_rx, _data_dir_guard) = live_app();
    assert!(app.settings_json().get("custom_title_bar").is_none());
}

/// The connect-time privacy fetch reconciles the local
/// read-receipts toggle with the account's setting (audit
/// finding D3): the server value is adopted into the flag
/// that gates receipt sending and into the settings document
/// persist_settings writes, in both directions. Adopting
/// sends nothing back beyond the one-time status-audience
/// ask: a state that lands without the audience
/// keys asks for them once per session.
#[test]
pub(super) fn server_read_receipts_setting_is_adopted() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    // Set the starting flag explicitly: adoption persists,
    // and a parallel test's write must not leak into this
    // one's starting state through the settings file.
    app.settings.read_receipts = true;

    // The account has receipts off (changed on the phone):
    // the fetch adopts that.
    let mut state = std::collections::BTreeMap::new();
    state.insert("last".to_owned(), "contacts".to_owned());
    state.insert("readreceipts".to_owned(), "none".to_owned());
    tx.send(BackendEvent::PrivacyState(state)).unwrap();
    drain_all(&mut app, &ctx);
    assert!(!app.settings.read_receipts, "the server value drives the toggle");
    assert_eq!(
        app.settings_json()["read_receipts"],
        serde_json::json!(false),
        "the adopted value is what persist_settings writes"
    );
    assert_eq!(app.session.privacy_state.get("last").map(String::as_str), Some("contacts"));
    // The one legitimate command: the state carried no
    // status-audience keys, so adoption asks for the
    // audience once (the ask is guarded to once per
    // session). Nothing else may be sent back.
    match cmd_rx.try_recv() {
        Ok(BackendCommand::FetchStatusPrivacy) => {}
        other => panic!("the first adoption asks for the status audience once, got {other:?}"),
    }
    assert!(cmd_rx.try_recv().is_err(), "adopting a fetched state sends nothing else back");

    // And back on, the same way.
    let mut state = std::collections::BTreeMap::new();
    state.insert("readreceipts".to_owned(), "all".to_owned());
    tx.send(BackendEvent::PrivacyState(state)).unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.settings.read_receipts);
    assert_eq!(app.settings_json()["read_receipts"], serde_json::json!(true));
}

/// A fetched readreceipts value the toggle cannot represent
/// (and a state that does not carry the category at all)
/// leaves the local flag alone.
#[test]
pub(super) fn unrecognized_server_read_receipts_value_is_not_adopted() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.settings.read_receipts = true;

    let mut state = std::collections::BTreeMap::new();
    state.insert("readreceipts".to_owned(), "contact_blacklist".to_owned());
    tx.send(BackendEvent::PrivacyState(state)).unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.settings.read_receipts, "an unrepresentable value changes nothing");

    let mut state = std::collections::BTreeMap::new();
    state.insert("last".to_owned(), "none".to_owned());
    tx.send(BackendEvent::PrivacyState(state)).unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.settings.read_receipts, "a missing category changes nothing");
}

/// The Privacy page toggle path: flipping the switch flips
/// the local gate at once and puts the matching SetPrivacy
/// command on the backend channel, so the account setting
/// follows the toggle.
#[test]
pub(super) fn read_receipts_toggle_sends_set_privacy() {
    let (mut app, _tx, _ctx, cmd_rx, _data_dir_guard) = live_app();

    app.set_read_receipts(false);
    assert!(!app.settings.read_receipts, "the local gate flips at once");
    assert_eq!(
        cmd_rx.try_recv(),
        Ok(BackendCommand::SetPrivacy {
            category: "readreceipts".to_owned(),
            value: "none".to_owned(),
        }),
        "turning receipts off must reach the account setting"
    );

    app.set_read_receipts(true);
    assert!(app.settings.read_receipts);
    assert_eq!(
        cmd_rx.try_recv(),
        Ok(BackendCommand::SetPrivacy {
            category: "readreceipts".to_owned(),
            value: "all".to_owned(),
        }),
        "turning receipts on must reach the account setting"
    );
}

/// The categories the Privacy page has no row for still
/// survive into app state: the fetched
/// map is stored whole, so the account's call-add, messages
/// and defense-mode settings are there for anything that
/// needs the account's actual state.
#[test]
pub(super) fn rowless_privacy_categories_survive_into_app_state() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let mut state = std::collections::BTreeMap::new();
    state.insert("calladd".to_owned(), "known".to_owned());
    state.insert("messages".to_owned(), "contacts".to_owned());
    state.insert("defense".to_owned(), "on_standard".to_owned());
    tx.send(BackendEvent::PrivacyState(state)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.session.privacy_state.get("calladd").map(String::as_str), Some("known"));
    assert_eq!(app.session.privacy_state.get("messages").map(String::as_str), Some("contacts"));
    assert_eq!(app.session.privacy_state.get("defense").map(String::as_str), Some("on_standard"));
}

/// The server-pushed account default timer is adopted into
/// the local control and persisted, the
/// same server-wins rule as read receipts, and adopting it
/// sends nothing back.
#[test]
pub(super) fn server_default_timer_is_adopted() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    app.settings.default_ephemeral_secs = 0;
    tx.send(BackendEvent::DefaultDisappearingTimerChanged { duration_secs: 86_400 }).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.settings.default_ephemeral_secs, 86_400);
    assert_eq!(
        app.settings_json()["default_ephemeral_secs"],
        serde_json::json!(86_400),
        "the adopted value is what persist_settings writes"
    );
    assert!(cmd_rx.try_recv().is_err(), "adopting a pushed value sends nothing back");
}

/// Setting a category away from `contact_blacklist` asks
/// first (audit finding D7): the value names an exception
/// list configured on the phone, and replacing it discards
/// the association with that list, which this client cannot
/// restore. The confirmation names the picked audience, and
/// confirming sends exactly that pick. Any other current
/// value sets at once, without asking.
#[test]
pub(super) fn leaving_contact_blacklist_asks_first() {
    let (mut app, _tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    app.session.privacy_state.insert("last".to_owned(), "contact_blacklist".to_owned());
    app.request_set_privacy("last", "none", "Last seen");
    assert!(
        matches!(
            app.shell.ui_confirm,
            Some(crate::state::UiConfirm::ReplaceExceptionList { target: Some(ref v), .. }) if v == "none"
        ),
        "leaving the exception list parks a confirmation naming the pick"
    );
    assert!(cmd_rx.try_recv().is_err(), "nothing is sent before the user confirms");
    app.execute_ui_confirm(&ctx);
    assert_eq!(
        cmd_rx.try_recv(),
        Ok(BackendCommand::SetPrivacy { category: "last".to_owned(), value: "none".to_owned() }),
        "confirming sends the picked audience"
    );

    app.session.privacy_state.insert("last".to_owned(), "contacts".to_owned());
    app.request_set_privacy("last", "none", "Last seen");
    assert!(app.shell.ui_confirm.is_none(), "an ordinary value sets without asking");
    assert_eq!(
        cmd_rx.try_recv(),
        Ok(BackendCommand::SetPrivacy { category: "last".to_owned(), value: "none".to_owned() })
    );
}

/// The Online row's cycle is exactly the set the category
/// accepts: `all` and `match_last_seen`, wrapping. The values
/// `contacts` and `none` are not in the set, and the sibling
/// rows keep their own set.
#[test]
pub(super) fn online_cycle_visits_exactly_its_valid_set_and_wraps() {
    assert_eq!(privacy_audiences("online"), ["all", "match_last_seen"]);
    assert_eq!(next_privacy_audience("online", "all"), Some("match_last_seen"));
    assert_eq!(next_privacy_audience("online", "match_last_seen"), Some("all"));

    for category in ["last", "profile", "status", "groupadd"] {
        assert_eq!(privacy_audiences(category), ["all", "contacts", "none"], "{category}");
        assert_eq!(next_privacy_audience(category, "all"), Some("contacts"));
        assert_eq!(next_privacy_audience(category, "contacts"), Some("none"));
        assert_eq!(next_privacy_audience(category, "none"), Some("all"));
    }

    // `contact_blacklist` is a real fetched value for the
    // four list categories, but it is never a cycle stop:
    // sending it bare would discard the exception list it
    // names.
    for category in ["online", "last", "profile", "status", "groupadd"] {
        assert!(
            !privacy_audiences(category).contains(&"contact_blacklist"),
            "{category} must not offer contact_blacklist"
        );
    }
    // Categories the page does not show have no cycle.
    assert_eq!(next_privacy_audience("readreceipts", "all"), None);
}

/// A fetched value the page cannot represent is shown as
/// itself and never silently presented as a neighbor, and
/// cycling away from it lands somewhere valid and predictable:
/// an exception list advances past "contacts", anything else
/// unknown restarts the cycle at its first audience.
#[test]
pub(super) fn unrecognized_privacy_value_is_not_coerced() {
    assert_eq!(privacy_value_label("all"), "Everyone");
    assert_eq!(privacy_value_label("contacts"), "My contacts");
    assert_eq!(privacy_value_label("none"), "Nobody");
    assert_eq!(privacy_value_label("match_last_seen"), "Same as last seen");
    assert_eq!(privacy_value_label("contact_blacklist"), "My contacts except…");
    // "known" is a real audience for the Call adds row
    // and labels as such; genuinely unknown
    // spellings display verbatim: the page does not pretend
    // they are an audience it knows.
    assert_eq!(privacy_value_label("known"), "Known contacts");
    assert_eq!(privacy_value_label("some_future_value"), "some_future_value");

    assert_eq!(next_privacy_audience("last", "contact_blacklist"), Some("none"));
    assert_eq!(next_privacy_audience("profile", "contact_blacklist"), Some("none"));
    assert_eq!(next_privacy_audience("online", "some_future_value"), Some("all"));
    assert_eq!(next_privacy_audience("last", "some_future_value"), Some("all"));
}

/// The Privacy page's Online row: cycling sends SetPrivacy
/// with the server's exact spelling for "same as last seen".
#[test]
pub(super) fn cycling_online_sends_match_last_seen_with_exact_spelling() {
    let (mut app, _tx, _ctx, cmd_rx, _data_dir_guard) = live_app();
    app.session.privacy_state.insert("online".to_owned(), "all".to_owned());

    app.cycle_privacy("online");
    assert_eq!(
        cmd_rx.try_recv(),
        Ok(BackendCommand::SetPrivacy {
            category: "online".to_owned(),
            value: "match_last_seen".to_owned(),
        }),
        "cycling Online from Everyone must offer same-as-last-seen"
    );
    // The displayed value does not move on its own: only the
    // backend's answering PrivacyState moves it.
    assert_eq!(app.session.privacy_state.get("online").map(String::as_str), Some("all"));

    app.session.privacy_state.insert("online".to_owned(), "match_last_seen".to_owned());
    app.cycle_privacy("online");
    assert_eq!(
        cmd_rx.try_recv(),
        Ok(BackendCommand::SetPrivacy { category: "online".to_owned(), value: "all".to_owned() }),
        "the cycle wraps back to Everyone"
    );
}

/// A pin change the server reports (another device, or a
/// full sync) adopts unconditionally, even over a local
/// optimistic toggle: the server value is the truth the
/// local mirror reconciles to.
#[test]
pub(super) fn server_pin_changed_overrides_local_state() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);

    tx.send(BackendEvent::PinChanged { chat_jid: CHAT_JID.to_owned(), pinned: true }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(chat_pinned(&app), "a server pin lands in the mirror");
    assert!(archived_pinned(&app), "and in the archive");

    // The user unpins here (optimistic local flip plus the
    // backend command), then the server re-asserts the pin,
    // as it would if that command failed or another device
    // pinned again: the server value wins.
    app.apply_chat_action(chat_id, false, false, false);
    assert!(!chat_pinned(&app));
    tx.send(BackendEvent::PinChanged { chat_jid: CHAT_JID.to_owned(), pinned: true }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(chat_pinned(&app), "the server value overrides the local toggle");
    assert!(archived_pinned(&app));

    // And an unpin from another device unpins here too.
    tx.send(BackendEvent::PinChanged { chat_jid: CHAT_JID.to_owned(), pinned: false }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(!chat_pinned(&app), "a server unpin lands in the mirror");
    assert!(!archived_pinned(&app), "and in the archive");
}

/// An archive change the server reports adopts
/// unconditionally, in both directions, exactly like pin.
#[test]
pub(super) fn server_archive_changed_overrides_local_state() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);

    tx.send(BackendEvent::ArchiveChanged { chat_jid: CHAT_JID.to_owned(), archived: true })
        .unwrap();
    drain_all(&mut app, &ctx);
    assert!(chat_archived(&app), "a server archive lands in the mirror");
    assert!(archived_archived(&app), "and in the archive");

    // The user unarchives here, then the server re-asserts
    // the archive: the server value wins.
    app.apply_chat_action(chat_id, false, false, false);
    assert!(!chat_archived(&app));
    tx.send(BackendEvent::ArchiveChanged { chat_jid: CHAT_JID.to_owned(), archived: true })
        .unwrap();
    drain_all(&mut app, &ctx);
    assert!(chat_archived(&app), "the server value overrides the local toggle");
    assert!(archived_archived(&app));

    // And an unarchive from another device restores the
    // chat to the main list here too.
    tx.send(BackendEvent::ArchiveChanged { chat_jid: CHAT_JID.to_owned(), archived: false })
        .unwrap();
    drain_all(&mut app, &ctx);
    assert!(!chat_archived(&app), "a server unarchive lands in the mirror");
    assert!(!archived_archived(&app), "and in the archive");
}

/// The counterpart rule for pin and archive: an arrival
/// upsert knows nothing about either, so it must not unpin
/// or unarchive a chat the mirror knows is pinned and
/// archived (the merge protection).
#[test]
pub(super) fn arrival_upsert_keeps_the_known_pin_and_archive() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);

    tx.send(BackendEvent::PinChanged { chat_jid: CHAT_JID.to_owned(), pinned: true }).unwrap();
    tx.send(BackendEvent::ArchiveChanged { chat_jid: CHAT_JID.to_owned(), archived: true })
        .unwrap();
    drain_all(&mut app, &ctx);
    assert!(chat_pinned(&app) && chat_archived(&app));

    tx.send(arrival_upsert()).unwrap();
    drain_all(&mut app, &ctx);
    assert!(chat_pinned(&app), "an arrival upsert must not unpin");
    assert!(chat_archived(&app), "an arrival upsert must not unarchive");
    assert!(archived_pinned(&app), "nor rewrite the archive row as unpinned");
    assert!(archived_archived(&app), "nor rewrite the archive row as unarchived");
}


/// RIF-116: Edit profile has no Remove photo button. Native
/// Edit profile only has the camera-badge disc, so the danger
/// button under the avatar is gone: with a photo set, the panel
/// paints the disc and the fields, and no "Remove photo" text
/// anywhere. On the old code the button painted, so this fails
/// there (a demo photo path is exactly the condition that gated
/// the button; the path need not decode, the sync just marks
/// the photo failed and the disc falls back to the placeholder).
#[test]
pub(super) fn edit_profile_has_no_remove_photo_button() {
    let ctx = eframe::egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let tokens = core::theme::Tokens::dark();
    let mut state = crate::profile::MyProfileState::default();
    state.photo_path = Some("demo-photo.png".to_owned());
    let screen = eframe::egui::Rect::from_min_size(
        eframe::egui::Pos2::ZERO,
        eframe::egui::Vec2::new(440.0, 800.0),
    );
    let mut out = ctx.run_ui(
        eframe::egui::RawInput { screen_rect: Some(screen), ..Default::default() },
        |ui| {
            eframe::egui::CentralPanel::default().show(ui, |ui| {
                let _ = crate::profile::draw_my_profile_body(
                    ui,
                    tokens,
                    &mut state,
                    crate::profile::MyProfileMode::Demo,
                    crate::profile::MyProfileRows { username: None, phone: None },
                    None,
                );
            });
        },
    );
    out.textures_delta.clear();
    // A second frame settles the layout the way the panel-fit
    // test does; the button, when present, paints on both.
    out = ctx.run_ui(
        eframe::egui::RawInput { screen_rect: Some(screen), ..Default::default() },
        |ui| {
            eframe::egui::CentralPanel::default().show(ui, |ui| {
                let _ = crate::profile::draw_my_profile_body(
                    ui,
                    tokens,
                    &mut state,
                    crate::profile::MyProfileMode::Demo,
                    crate::profile::MyProfileRows { username: None, phone: None },
                    None,
                );
            });
        },
    );
    out.textures_delta.clear();
    let paints = |needle: &str| {
        out.shapes.iter().any(|clipped| match &clipped.shape {
            eframe::egui::Shape::Text(text) => text.galley.job.text.contains(needle),
            _ => false,
        })
    };
    assert!(paints("Profile"), "the Edit profile panel renders");
    assert!(!paints("Remove photo"), "the Remove photo button is gone");
}

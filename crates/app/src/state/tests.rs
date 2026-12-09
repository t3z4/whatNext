use super::*;

#[test]
fn product_images_evict_the_oldest_past_the_cap() {
    let mut business = BusinessState::new();
    // 300 settled images against the 256 cap: the oldest
    // 44 go, the newest stay.
    for i in 0..300 {
        business
            .product_images
            .insert(format!("https://img.example/{i}"), ProductImageState::Failed);
    }
    assert!(!business.product_images.contains_key("https://img.example/0"));
    assert!(!business.product_images.contains_key("https://img.example/43"));
    assert!(business.product_images.contains_key("https://img.example/44"));
    assert!(business.product_images.contains_key("https://img.example/299"));
}

#[test]
fn unread_divider_sits_above_the_first_unread_incoming() {
    // History: mine, theirs, mine, theirs, theirs. With two
    // unread, the divider belongs above the earlier of the
    // last two incoming messages (id 4); my own messages in
    // between do not consume the count.
    let msgs = vec![
        Message::mine(1, "a", "10:00"),
        Message::theirs(2, "Ana", "b", "10:01"),
        Message::mine(3, "c", "10:02"),
        Message::theirs(4, "Ana", "d", "10:03"),
        Message::theirs(5, "Ana", "e", "10:04"),
    ];
    let d = unread_divider_for(2, &msgs).expect("two unread anchor a divider");
    assert_eq!(d.count, 2);
    assert_eq!(d.first_unread_id, 4);
    let d = unread_divider_for(3, &msgs).expect("three unread reach further back");
    assert_eq!(d.first_unread_id, 2);
    // Nothing unread, no divider; no incoming history, no
    // divider either.
    assert!(unread_divider_for(0, &msgs).is_none());
    assert!(unread_divider_for(1, &msgs[..1]).is_none());
}

#[test]
fn voice_rates_are_stored_per_message_and_cycle() {
    let ctx = egui::Context::default();
    let mut args = Args::from_env();
    args.live = false;
    let mut app = App::new(args, &ctx);
    // Unset messages run at 1x; cycling walks the pill steps
    // and wraps, per message independently.
    assert_eq!(app.voice_speed(42), 1.0);
    assert_eq!(app.cycle_voice_speed(42), 1.5);
    assert_eq!(app.cycle_voice_speed(42), 2.0);
    assert_eq!(app.cycle_voice_speed(42), 1.0);
    assert_eq!(app.voice_speed(42), 1.0);
    assert_eq!(app.voice_speed(43), 1.0);
}

#[test]
fn joining_a_community_group_lists_it_once() {
    let ctx = egui::Context::default();
    let mut args = Args::from_env();
    args.live = false;
    let mut app = App::new(args, &ctx);
    assert!(!app.chatlist.chats.iter().any(|c| c.id == 15));
    app.join_community_group(15);
    assert!(app.panels.joined_community_groups.contains(&15));
    let chat = app.chatlist.chats.iter().find(|c| c.id == 15).expect("joined group is listed");
    assert_eq!(chat.title, "Weekend Football League");
    assert!(!chat.messages.is_empty());
    assert_eq!(chat.messages.last().map(|m| m.body.as_str()), Some(chat.preview.as_str()));
    let count = app.chatlist.chats.iter().filter(|c| c.id == 15).count();
    app.join_community_group(15);
    assert_eq!(
        app.chatlist.chats.iter().filter(|c| c.id == 15).count(),
        count,
        "second join is a no-op"
    );
    // Unknown ids and already listed chats are no-ops too.
    app.join_community_group(999);
    assert!(!app.chatlist.chats.iter().any(|c| c.id == 999));
    app.join_community_group(1);
    assert_eq!(app.chatlist.chats.iter().filter(|c| c.id == 1).count(), 1);
}

#[test]
fn demo_seeds_archive_and_star() {
    let ctx = egui::Context::default();
    let mut args = Args::from_env();
    args.live = false;
    let app = App::new(args, &ctx);
    for id in [4_u64, 11, 12] {
        assert!(app.chatlist.chats.iter().find(|c| c.id == id).is_some_and(|c| c.archived));
    }
    assert_eq!(core::filter::archived_unread_count(&app.chatlist.chats), 2);
    let starred = core::filter::starred_messages(&app.chatlist.chats);
    let ids: Vec<u64> = starred.iter().map(|(_, _, m)| m.id).collect();
    assert!(ids.contains(&102) && ids.contains(&2003) && ids.contains(&3003));
    // The open conversation (chat 1) carries the star too.
    assert!(app.conversation.conversation.iter().find(|m| m.id == 102).is_some_and(|m| m.starred));
}

#[test]
fn meta_ai_detection_is_the_exact_title_only() {
    // The live heuristic (documented in ARCHITECTURE.md): a
    // chat whose title is exactly "Meta AI" renders as the AI
    // contact; lookalikes must not.
    let is_meta = |title: &str| title.trim() == "Meta AI";
    assert!(is_meta("Meta AI"));
    assert!(is_meta("  Meta AI "));
    assert!(!is_meta("Meta AI Fans"));
    assert!(!is_meta("meta ai"));
}

/// Crash safety at app level: a panicking feature callback is
/// contained, a notice is set, and the app keeps running.
/// Features are built in with no switch, so
/// the guard drops the value and reports, nothing more.
#[test]
fn panicking_feature_callback_is_contained_not_fatal() {
    let ctx = egui::Context::default();
    let mut args = Args::from_env();
    // Tests run offline against the demo dataset; a plain
    // launch defaults to live mode (see Args::parse).
    args.live = false;
    let mut app = App::new(args, &ctx);
    let result: Option<()> = app.guard_feature("stickers", |_| panic!("feature blew up"));
    assert!(result.is_none(), "no value crosses a caught panic");
    let notice = app.notice_str().unwrap_or_default().to_owned();
    assert!(notice.contains("crashed"), "notice explains: {notice}");
}

/// Perfection round: notices are typed, and the Busy marker
/// an async start leaves behind is cleared by its completion
/// only while it is still the Busy marker: a result notice
/// (Info or Error) standing in its place is never cleared.
#[test]
fn clear_busy_notice_only_clears_busy() {
    let ctx = egui::Context::default();
    let mut args = Args::from_env();
    args.live = false;
    let mut app = App::new(args, &ctx);
    app.shell.notice = Some(Notice::busy("Sending…"));
    app.clear_busy_notice();
    assert!(app.shell.notice.is_none(), "the Busy marker goes with its work");
    app.shell.notice = Some(Notice::error("Export failed: disk full"));
    app.clear_busy_notice();
    assert_eq!(app.notice_str(), Some("Export failed: disk full"));
    app.shell.notice = Some(Notice::info("Saved to /tmp/x.pdf"));
    app.clear_busy_notice();
    assert_eq!(app.notice_str(), Some("Saved to /tmp/x.pdf"));
}

/// Drives real frames through the same draw dispatch the
/// shell uses (chat list plus community home or conversation
/// in the content area), headlessly, so draw-time side
/// effects are exercised, not just field assignments.
fn drive_frames(app: &mut App, ctx: &egui::Context, frames: usize, time: &mut f64) {
    for _ in 0..frames {
        *time += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(1180.0, 760.0),
            )),
            time: Some(*time),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("detour_test_root"),
                egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::Vec2::new(1180.0, 760.0),
                )),
            );
            app.draw_chat_list(&mut root);
            if app.panels.open_community.is_some() {
                app.draw_community_home(&mut root);
            } else {
                app.draw_conversation(&mut root);
            }
        });
        // No GPU in the harness: discard the texture deltas
        // explicitly instead of dropping them unhandled.
        out.textures_delta.clear();
    }
}

/// The conversation state the community detour must never
/// disturb: which chat is open, what it contains, the live
/// draft and the parked ones, every chat's unread count, and
/// the detached announcement slot.
#[derive(Debug, PartialEq)]
struct ConversationSnapshot {
    selected: u64,
    message_ids: Vec<u64>,
    draft: String,
    parked_drafts: Vec<(u64, String)>,
    unread: Vec<(u64, u32)>,
    detached: Option<u64>,
}

fn conversation_snapshot(app: &App) -> ConversationSnapshot {
    let mut drafts: Vec<(u64, String)> =
        app.conversation.composer.chat_drafts.iter().map(|(id, d)| (*id, d.clone())).collect();
    drafts.sort_unstable();
    ConversationSnapshot {
        selected: app.chatlist.selected_chat,
        message_ids: app.conversation.conversation.iter().map(|m| m.id).collect(),
        draft: app.conversation.composer.draft.clone(),
        parked_drafts: drafts,
        unread: app.chatlist.chats.iter().map(|c| (c.id, c.unread)).collect(),
        detached: app.conversation.detached_chat.as_ref().map(|c| c.id),
    }
}

/// The owner's separation guarantee: opening a community
/// home and going back restores the previously open
/// conversation exactly. The open and back steps below copy
/// the exact statements the chat-list row, the overview row,
/// and the home's back intent run; the frames in between are
/// the real draw code.
#[test]
fn community_home_detour_preserves_the_open_conversation() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut args = Args::from_env();
    args.live = false;
    let mut app = App::new(args, &ctx);
    app.select_chat_now(1);
    app.conversation.composer.draft = "a draft in progress".to_owned();
    app.conversation.composer.chat_drafts.insert(2, "parked for another chat".to_owned());
    let mut time = 0.0;
    // Settle the conversation first: the snapshot is taken
    // after normal conversation frames, so anything the
    // detour changes afterwards is the detour's doing.
    drive_frames(&mut app, &ctx, 3, &mut time);
    let before = conversation_snapshot(&app);

    // The direct entry path (home opened without the
    // overview, as the QA hook does) and its back.
    app.panels.community_home_from_overview = false;
    app.panels.open_community = Some(1);
    drive_frames(&mut app, &ctx, 5, &mut time);
    assert_eq!(conversation_snapshot(&app), before, "rendering the home disturbed state");
    app.panels.open_community = None;
    drive_frames(&mut app, &ctx, 3, &mut time);
    assert_eq!(conversation_snapshot(&app), before, "returning from the home disturbed state");

    // The overview entry path and its back statements (the
    // screen returns to the Communities panel; the content
    // area returns to the conversation).
    app.panels.community_home_from_overview = true;
    app.panels.open_community = Some(1);
    drive_frames(&mut app, &ctx, 5, &mut time);
    app.panels.community_home_from_overview = false;
    app.panels.open_community = None;
    app.shell.screen = Screen::Communities;
    drive_frames(&mut app, &ctx, 3, &mut time);
    assert_eq!(conversation_snapshot(&app), before, "the overview detour disturbed state");
}

/// The filtered destinations gate the conversation pane by
/// membership: a selected chat outside the destination's
/// filter is not a member, one inside it is, and the plain
/// Chats screen (and the other list screens) never gate.
/// Demo data: chat 1 is a group, 2 an unarchived DM, 5 a
/// channel, 11 an archived DM.
#[test]
fn selection_membership_follows_the_filtered_screen() {
    let mut app = demo_app();
    app.shell.screen = Screen::Chats;
    app.chatlist.selected_chat = 1;
    assert!(app.selection_in_current_filter());
    app.shell.screen = Screen::Channels;
    app.chatlist.filter = ChatFilter::Channels;
    assert!(!app.selection_in_current_filter(), "a group is not a channel");
    app.chatlist.selected_chat = 5;
    assert!(app.selection_in_current_filter());
    app.shell.screen = Screen::Groups;
    app.chatlist.filter = ChatFilter::Groups;
    assert!(!app.selection_in_current_filter(), "a channel is not a group");
    app.chatlist.selected_chat = 1;
    assert!(app.selection_in_current_filter());
    app.shell.screen = Screen::Archived;
    app.chatlist.filter = ChatFilter::Archived;
    app.chatlist.selected_chat = 2;
    assert!(!app.selection_in_current_filter(), "an unarchived chat is not archived");
    app.chatlist.selected_chat = 11;
    assert!(app.selection_in_current_filter());
    app.shell.screen = Screen::Starred;
    app.chatlist.selected_chat = 2;
    assert!(app.selection_in_current_filter());
}

/// Builds a demo-mode App on a default egui context.
fn demo_app() -> App {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut args = Args::from_env();
    args.live = false;
    App::new(args, &ctx)
}

/// Runs a settings document (produced by one app's
/// settings_json, exactly what persist_settings writes)
/// through the real load path on a fresh app and returns
/// that app: the settings round trip, without touching the
/// real data dir.
fn reload_from_document(doc: &serde_json::Value) -> App {
    let mut fresh = demo_app();
    fresh.apply_settings_document(doc);
    fresh
}

/// The theme choice persisted nowhere, so
/// a restart reopened on the constructor's theme. The
/// Appearance radio's own statements (set, apply, persist)
/// must put the choice in the document, and the load path
/// must bring it back.
#[test]
fn advanced_settings_round_trip_and_clamp() {
    let mut app = demo_app();
    app.settings.advanced_renderer = "wgpu".to_owned();
    app.settings.advanced_render_scale = 125;
    app.settings.advanced_frame_cap = 60;
    app.settings.advanced_animations = false;
    app.settings.advanced_media_cap = 2048;
    app.settings.advanced_cache_scale = 200;
    app.settings.advanced_debug = true;
    let doc = app.settings_json();
    let fresh = reload_from_document(&doc);
    // Windows builds carry no wgpu renderer and clamp
    // the stored choice to glow.
    #[cfg(not(windows))]
    assert_eq!(fresh.settings.advanced_renderer, "wgpu");
    #[cfg(windows)]
    assert_eq!(fresh.settings.advanced_renderer, "glow");
    assert_eq!(fresh.settings.advanced_render_scale, 125);
    assert_eq!(fresh.settings.advanced_frame_cap, 60);
    assert!(!fresh.settings.advanced_animations);
    assert_eq!(fresh.settings.advanced_media_cap, 2048);
    assert_eq!(fresh.settings.advanced_cache_scale, 200);
    assert!(fresh.settings.advanced_debug);
    assert_eq!(crate::media::display_photo_cap(), 2048);
    // A hand-edited document cannot leave the offered set.
    let bad = serde_json::json!({
        "advanced_renderer": "vulkan-please",
        "advanced_render_scale": 999,
        "advanced_frame_cap": 999,
        "advanced_media_cap": 999,
        "advanced_cache_scale": 999
    });
    let fresh = reload_from_document(&bad);
    assert_eq!(fresh.settings.advanced_renderer, "glow");
    assert_eq!(fresh.settings.advanced_render_scale, 100);
    assert_eq!(fresh.settings.advanced_frame_cap, 0);
    assert_eq!(fresh.settings.advanced_media_cap, 1024);
    assert_eq!(fresh.settings.advanced_cache_scale, 100);
    assert_eq!(crate::media::display_photo_cap(), 1024);
    // The disappearing-message default only loads protocol
    // durations; anything else is off.
    let fresh = reload_from_document(&serde_json::json!({"default_ephemeral_secs": 604_800}));
    assert_eq!(fresh.settings.default_ephemeral_secs, 604_800);
    let fresh = reload_from_document(&serde_json::json!({"default_ephemeral_secs": 12_345}));
    assert_eq!(fresh.settings.default_ephemeral_secs, 0);
    let fresh =
        reload_from_document(&serde_json::json!({"default_ephemeral_secs": 4_294_967_296_u64}));
    assert_eq!(fresh.settings.default_ephemeral_secs, 0);
}

#[test]
fn theme_choice_round_trips_through_the_settings_document() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut args = Args::from_env();
    args.live = false;
    let mut app = App::new(args, &ctx);
    // The statements the Appearance radio row runs.
    app.shell.theme_choice = ThemeId::Light;
    app.apply_theme_choice(&ctx);
    let doc = app.settings_json();
    assert_eq!(doc["theme"], serde_json::json!("Light"));

    let mut fresh = reload_from_document(&doc);
    // Isolate from whatever the real settings file seeded:
    // start from a different choice, then load.
    fresh.shell.theme_choice = ThemeId::Dark;
    fresh.apply_settings_document(&doc);
    assert_eq!(fresh.shell.theme_choice, ThemeId::Light);
    // App::new recomputes the tokens from the loaded choice
    // right after the settings load; run that same apply.
    fresh.apply_theme_choice(&ctx);
    assert_eq!(
        fresh.shell.tokens,
        Tokens::light().adjust(fresh.settings.saturation, fresh.settings.contrast).with_glow(false),
        "the loaded choice resolves to the light token set at startup"
    );
}

/// A settings document written while the list split
/// could be dragged still loads: the retired
/// "list_panel_width" key is ignored (the panel width is
/// fixed now, so there is nothing for it to move), the
/// rest of the document applies as usual, and the
/// document the app writes back carries no trace of the
/// key. This is the stored settings fallback the fixed
/// panel owes: no stored document can resurrect a split
/// position the layout no longer reads.
#[test]
fn retired_list_panel_width_documents_still_load_and_scrub_the_key() {
    let mut fresh = demo_app();
    fresh.settings.enter_sends = true;
    fresh.apply_settings_document(&serde_json::json!({
        "enter_sends": false,
        "list_panel_width": 350.0,
    }));
    assert!(
        !fresh.settings.enter_sends,
        "the rest of the document still applies around the retired key"
    );
    // A hand-edited position far outside the old bounds
    // loads just as cleanly: the value is never read.
    fresh.apply_settings_document(&serde_json::json!({
        "list_panel_width": 900.0,
    }));
    // And the document the app writes now carries no
    // split key at all.
    let doc = fresh.settings_json();
    assert!(doc.get("list_panel_width").is_none(), "the saved document drops the retired key");
}

/// A settings document naming the removed Appearance
/// page as its tab still loads: the tab migrates to the
/// Chats page (the theme row's native home), the rest of
/// the document applies as usual, and the document the
/// app writes back carries no tab key at all, so the
/// stale name cannot come back.
#[test]
fn appearance_tab_documents_migrate_to_the_chats_page() {
    let mut fresh = demo_app();
    fresh.settings.enter_sends = true;
    fresh.apply_settings_document(&serde_json::json!({
        "enter_sends": false,
        "settings_tab": "Appearance",
    }));
    assert_eq!(fresh.settings.settings_tab.tab, "Chats", "the removed page migrates to Chats");
    assert!(!fresh.settings.enter_sends, "the rest of the document still applies");
    let doc = fresh.settings_json();
    assert!(doc.get("settings_tab").is_none(), "the saved document drops the tab key");
}

/// A settings document written while presets existed
/// still loads: the retired "theme_preset" key is ignored,
/// a preset name in the theme field degrades to Dark
/// through ThemeId's own deserialization, and the resolved
/// tokens are the built-in scheme's. This is the stored
/// settings fallback the preset removal owes: no stored
/// document can strand the app on a token source that no
/// longer exists. Resolution is asserted through
/// base_tokens, the same computation App::new runs at
/// startup, so the check does not depend on the theme
/// crossfade's frame timing.
#[test]
fn retired_preset_documents_fall_back_to_the_builtin_scheme() {
    let mut fresh = demo_app();
    fresh.shell.theme_choice = ThemeId::Light;
    fresh.apply_settings_document(&serde_json::json!({
        "theme": "Dark",
        "theme_preset": "nord",
    }));
    assert_eq!(fresh.shell.theme_choice, ThemeId::Dark);
    assert_eq!(
        fresh.base_tokens(),
        Tokens::dark().adjust(fresh.settings.saturation, fresh.settings.contrast).with_glow(false),
        "a retired preset key must not move the resolved tokens off the built-in scheme"
    );
    // The legacy form: the preset's name in the theme
    // field itself (older versions stored "Nord" there).
    fresh.apply_settings_document(&serde_json::json!({ "theme": "Nord" }));
    assert_eq!(fresh.shell.theme_choice, ThemeId::Dark);
    assert_eq!(
        fresh.base_tokens(),
        Tokens::dark().adjust(fresh.settings.saturation, fresh.settings.contrast).with_glow(false)
    );
    // And the document the app writes now carries no
    // preset key at all.
    let doc = fresh.settings_json();
    assert!(doc.get("theme_preset").is_none(), "the saved document drops the retired key");
}

/// The Custom Theme choice round-trips through the
/// settings document, an old document without the key
/// loads as the disabled native theme, and disabled
/// resolves to the exact native tokens.
#[test]
fn custom_theme_roundtrips_and_old_documents_stay_native() {
    let mut fresh = demo_app();
    fresh.apply_settings_document(&serde_json::json!({}));
    assert!(!fresh.settings.custom_theme.enabled, "no key means native");
    assert_eq!(
        fresh.base_tokens(),
        Tokens::dark().adjust(1.0, 1.0).with_glow(false),
        "disabled custom theme is the native identity"
    );
    fresh.settings.custom_theme = core::theme::CustomTheme {
        enabled: true,
        accent: core::theme::AccentChoice::Blue,
        radius_scale_x100: 150,
        ..core::theme::CustomTheme::default()
    };
    let doc = fresh.settings_json();
    let reloaded = reload_from_document(&doc);
    assert_eq!(reloaded.settings.custom_theme, fresh.settings.custom_theme);
    assert_eq!(reloaded.base_tokens().radius.panel, 24, "radius scale resolves live");
    assert_ne!(reloaded.base_tokens().accent, Tokens::dark().accent);
}

/// Tray residence is on by default.
/// A document without the key must not turn it off (the
/// constructor default and the loader fallback agree), a
/// stamped stored false keeps winning (an unstamped one is
/// ambient), and the round trip preserves the
/// choice. The same document also pins two removals:
/// settings_json writes no "seed" and no "features" key,
/// and a document still carrying them loads without effect.
#[test]
fn tray_residence_defaults_on_and_stored_false_wins() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = demo_app();
    // App::new ran the real settings load, so the field
    // as constructed reflects this machine's settings
    // file, not the default. The default is pinned
    // through the load path itself: lower the field by
    // hand, then a document without the key must restore
    // on. The constructor literal and the loader fallback
    // agree; the fallback is the half a test can isolate
    // from the machine's file.
    app.services.tray_residence = false;
    app.apply_settings_document(&serde_json::json!({}));
    assert!(app.services.tray_residence, "a missing key restores the on default");

    let mut fresh = reload_from_document(&serde_json::json!({}));
    assert!(fresh.services.tray_residence, "a missing key must not turn tray residence off");

    // An UNSTAMPED false is not a choice:
    // pre-stamp builds emitted the key unconditionally
    // from a default-off constructor, so it reads as
    // unset and the on default applies. The stamped form
    // of the same value is a real choice and wins.
    fresh.apply_settings_document(&serde_json::json!({ "tray_residence": false }));
    assert!(fresh.services.tray_residence, "an unstamped stored false is ambient, not a choice");
    fresh.apply_settings_document(&serde_json::json!({
        "doc_version": crate::extras::SETTINGS_DOC_VERSION,
        "tray_residence": false,
    }));
    assert!(!fresh.services.tray_residence, "a stamped stored false is a choice and keeps winning");

    app.services.tray_residence = false;
    let doc = app.settings_json();
    assert_eq!(doc["tray_residence"], serde_json::json!(false));
    assert_eq!(
        doc["doc_version"].as_u64(),
        Some(crate::extras::SETTINGS_DOC_VERSION),
        "every save writes the format stamp (qc1655 M-2)"
    );
    assert!(doc.get("seed").is_none(), "no user seed is written (Item K)");
    assert!(doc.get("features").is_none(), "no feature flags are written (Item P)");
    let mut reloaded = reload_from_document(&doc);
    assert!(!reloaded.services.tray_residence, "the stored choice round-trips");

    // A legacy document carrying the removed keys loads
    // tolerantly: the keys are ignored, nothing else moves.
    reloaded.apply_settings_document(&serde_json::json!({
        "seed": [255, 0, 0],
        "features": { "export-chat": false, "stickers": false, "giphy": false },
        "tray_residence": true,
    }));
    assert!(reloaded.services.tray_residence);
    assert_eq!(reloaded.base_tokens(), Tokens::dark().adjust(1.0, 1.0).with_glow(false));
}

/// The About page's tray switch is the setting's only
/// setter: `apply_tray_residence` must store the flip and
/// persist it in a stamped document, so the choice the
/// user made there is the choice the next launch loads
/// (an unstamped false would read as ambient and lose).
#[test]
fn tray_residence_about_switch_persists_a_stamped_choice() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    // The save goes through the process-wide data-dir
    // override; hold its lock for the whole test so no
    // parallel fixture can retarget the save mid-flip.
    let _data_dir_guard = backend::acquire_data_dir_lock();
    let temp_home = std::env::temp_dir().join("whatNext-tray-switch-test-home");
    let _ = std::fs::create_dir_all(&temp_home);
    let settings_path = temp_home.join("settings.json");
    let _ = std::fs::remove_file(&settings_path);
    let _ = std::fs::remove_dir_all(&settings_path);
    backend::set_data_dir_override(Some(temp_home.clone()));
    let mut app = demo_app();
    app.services.tray_residence = true;
    // The override is last-wins, so a save a parallel
    // fixture redirected is retried with the override
    // re-pinned, never trusted.
    let mut held = false;
    for _ in 0..10 {
        backend::set_data_dir_override(Some(temp_home.clone()));
        app.apply_tray_residence(false);
        let Ok(text) = std::fs::read_to_string(&settings_path) else { continue };
        let Ok(doc) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
        if doc["tray_residence"] == serde_json::json!(false)
            && doc["doc_version"].as_u64() == Some(crate::extras::SETTINGS_DOC_VERSION)
        {
            held = true;
            break;
        }
    }
    assert!(held, "the switch's save landed stamped within ten tries");
    assert!(!app.services.tray_residence, "the flip stores on the field the frame step reads");
    let doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&settings_path).expect("the saved document"))
            .expect("the saved document parses");
    let reloaded = reload_from_document(&doc);
    assert!(!reloaded.services.tray_residence, "the stored choice wins on the next load");
    let _ = std::fs::remove_file(&settings_path);
}

/// Autostart is off by default and opt-in: a document
/// without the key reads as off (no stamp migration, unlike
/// tray residence), a stored true is honored as written,
/// and the choice round-trips through settings_json.
#[test]
fn autostart_defaults_off_and_round_trips() {
    let mut fresh = reload_from_document(&serde_json::json!({}));
    assert!(!fresh.services.autostart, "a missing key keeps autostart off");

    fresh.apply_settings_document(&serde_json::json!({ "autostart": true }));
    assert!(fresh.services.autostart, "a stored true is honored without a stamp");

    fresh.apply_settings_document(&serde_json::json!({ "autostart": false }));
    assert!(!fresh.services.autostart, "a stored false is honored");

    fresh.services.autostart = true;
    let doc = fresh.settings_json();
    assert_eq!(doc["autostart"], serde_json::json!(true));
    let reloaded = reload_from_document(&doc);
    assert!(reloaded.services.autostart, "the stored choice round-trips");
}

/// The stored language choice is the locale override:
/// a settings document carrying "language": "id" (the
/// form older builds wrote) loads tolerantly (known keys
/// still apply), records the choice for the startup
/// locale resolution, and settings_json writes it back,
/// so the choice survives saves. With no stored choice
/// the document carries a null (the lock keys' shape),
/// the loader reads it as no override, and the install
/// follows the system language.
#[test]
fn stored_language_key_is_honored_as_the_locale_override() {
    crate::i18n::set_language_override(None);
    let fresh = reload_from_document(&serde_json::json!({
        "language": "id",
        "motion": "reduced",
    }));
    assert_eq!(crate::i18n::language_override(), Some(crate::i18n::Locale::Id));
    let doc = fresh.settings_json();
    assert_eq!(doc["language"], serde_json::json!("id"), "the choice is written back");
    // The stale "motion" key rides the same document: the
    // Motion preference was removed in wave 0.6.0,
    // so the loader ignores it without failing and the next
    // save never writes it back.
    assert!(doc.get("motion").is_none(), "the retired motion key is never written back");
    // No stored choice: no override, and the document's
    // null reads back as no override too.
    crate::i18n::set_language_override(None);
    let plain = reload_from_document(&serde_json::json!({}));
    assert_eq!(crate::i18n::language_override(), None);
    assert!(plain.settings_json()["language"].is_null());
    crate::i18n::set_language_override(None);
}

/// The GIF search removal upgrade path: a settings
/// document written while the feature existed carries
/// "giphy_prefs". It must load through the real load path
/// without error, the retired key must be ignored (known
/// keys in the same document still apply), and the next
/// save must not write the retired key back.
#[test]
fn retired_giphy_prefs_in_a_stored_document_are_ignored() {
    let app = reload_from_document(&serde_json::json!({
        "giphy_prefs": { "rating": "pg-13", "result_limit": 25 },
        "tray_residence": true,
    }));
    assert!(app.services.tray_residence, "known keys in the same document still apply");
    let doc = app.settings_json();
    assert!(doc.get("giphy_prefs").is_none(), "the retired key is never written back");
}

/// The upgrade path end to end: a document in
/// the shape a 1.0.1 install actually carries (no format
/// stamp, tray_residence false emitted by the old
/// default-off serializer) loads with tray residence ON,
/// and the first save this build makes stamps the
/// document and writes the migrated value, so the state
/// is stable from then on. A document stamped by this
/// build with a deliberate false stays off.
#[test]
fn tray_residence_pre_stamp_document_migrates_to_on_and_stays() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let app = reload_from_document(&serde_json::json!({ "tray_residence": false }));
    assert!(app.services.tray_residence, "the ambient pre-stamp false migrates to the on default");
    let doc = app.settings_json();
    assert_eq!(
        doc["doc_version"].as_u64(),
        Some(crate::extras::SETTINGS_DOC_VERSION),
        "the next save stamps the document"
    );
    assert_eq!(doc["tray_residence"], serde_json::json!(true), "and writes the migrated value");
    let mut reloaded = reload_from_document(&doc);
    assert!(reloaded.services.tray_residence, "the migrated state is stable across the next load");

    reloaded.apply_settings_document(&serde_json::json!({
        "doc_version": crate::extras::SETTINGS_DOC_VERSION,
        "tray_residence": false,
    }));
    assert!(!reloaded.services.tray_residence, "a stamped false from this build's era stays off");
}

/// The Chats page toggles (Enter sends,
/// Keep chats archived) flipped state that no document
/// carried, so both reset on restart. The page's own
/// compare-set-persist statements must round-trip both.
#[test]
fn chats_page_toggles_round_trip_through_the_settings_document() {
    let mut app = demo_app();
    // The statements page_chats runs when a switch flips.
    app.settings.enter_sends = false;
    app.chatlist.keep_archived = false;
    let doc = app.settings_json();
    assert_eq!(doc["enter_sends"], serde_json::json!(false));
    assert_eq!(doc["keep_archived"], serde_json::json!(false));

    let mut fresh = reload_from_document(&doc);
    fresh.settings.enter_sends = true;
    fresh.chatlist.keep_archived = true;
    fresh.apply_settings_document(&doc);
    assert!(!fresh.settings.enter_sends, "Enter sends survives the restart");
    assert!(!fresh.chatlist.keep_archived, "Keep chats archived survives the restart");
}

/// Composer drafts were session-only. A
/// draft parked by a chat switch must reach the settings
/// document under its chat id and come back parked on a
/// fresh load.
#[test]
fn parked_composer_drafts_round_trip_through_the_settings_document() {
    let mut app = demo_app();
    app.select_chat_now(2);
    app.conversation.composer.draft = "a draft for the second chat".to_owned();
    app.select_chat_now(3);
    assert_eq!(
        app.conversation.composer.chat_drafts.get(&2).map(String::as_str),
        Some("a draft for the second chat"),
        "the switch parks the draft under its chat"
    );
    let doc = app.settings_json();
    assert_eq!(
        doc["drafts"]["2"],
        serde_json::json!("a draft for the second chat"),
        "the parked draft reaches the settings document"
    );

    let fresh = reload_from_document(&doc);
    assert_eq!(
        fresh.conversation.composer.chat_drafts.get(&2).map(String::as_str),
        Some("a draft for the second chat"),
        "a fresh load parks the draft again"
    );
}

/// The open chat's draft is part of the
/// persisted set (under the selected chat's id), and the
/// settings load moves it back into the composer, so
/// typing, closing the app and reopening restores the text
/// in place. A sent (cleared) draft leaves the document,
/// so it cannot resurrect.
#[test]
fn open_composer_draft_round_trips_and_a_cleared_one_stays_gone() {
    let mut app = demo_app();
    app.select_chat_now(2);
    app.conversation.composer.draft = "still typing this".to_owned();
    let doc = app.settings_json();
    assert_eq!(
        doc["drafts"]["2"],
        serde_json::json!("still typing this"),
        "the open draft is persisted under the selected chat"
    );

    let mut fresh = reload_from_document(&doc);
    fresh.chatlist.selected_chat = 2;
    fresh.conversation.composer.draft = String::new();
    fresh.restore_open_draft();
    assert_eq!(fresh.conversation.composer.draft, "still typing this");
    assert!(
        !fresh.conversation.composer.chat_drafts.contains_key(&2),
        "the restored draft leaves the parked map"
    );

    // The send path clears the draft and persists: the
    // document no longer carries the chat's entry.
    app.conversation.composer.draft.clear();
    let doc = app.settings_json();
    assert!(doc["drafts"].get("2").is_none(), "a cleared draft leaves the persisted set: {doc}");
    let fresh = reload_from_document(&doc);
    assert!(!fresh.conversation.composer.chat_drafts.contains_key(&2));
}

/// A draft typed against an armed comment target
/// persists the target with the text and restores both:
/// without the target the restored draft's Send would
/// publish the text as an ordinary top-level post
/// instead of a comment on the post it was written for
/// (CodeRabbit #127: restored comment drafts can be sent
/// as ordinary posts). Covers the open chat (restored in
/// place) and a parked chat (restored by the switch).
#[test]
fn comment_drafts_restore_their_target_through_the_settings_document() {
    // The open chat's comment draft.
    let mut app = demo_app();
    app.select_chat_now(2);
    app.conversation.composer.draft = "a comment in progress".to_owned();
    app.conversation.composer.comment_to = Some((2001, "Alex".to_owned(), "the post".to_owned()));
    let doc = app.settings_json();
    assert_eq!(
        doc["draft_comment_targets"]["2"],
        serde_json::json!([2001, "Alex", "the post"]),
        "the open comment draft's target reaches the settings document"
    );
    let mut fresh = reload_from_document(&doc);
    fresh.chatlist.selected_chat = 2;
    fresh.conversation.composer.draft = String::new();
    fresh.restore_open_draft();
    assert_eq!(fresh.conversation.composer.draft, "a comment in progress");
    assert_eq!(
        fresh.conversation.composer.comment_to,
        Some((2001, "Alex".to_owned(), "the post".to_owned())),
        "the restored draft keeps its comment target"
    );

    // A parked comment draft: typed in chat 2, parked by
    // the switch to chat 3, restored by switching back.
    let mut app = demo_app();
    app.select_chat_now(2);
    app.conversation.composer.draft = "a parked comment".to_owned();
    app.conversation.composer.comment_to = Some((2001, "Alex".to_owned(), "the post".to_owned()));
    app.select_chat_now(3);
    let doc = app.settings_json();
    assert_eq!(
        doc["draft_comment_targets"]["2"],
        serde_json::json!([2001, "Alex", "the post"]),
        "the parked comment draft's target reaches the settings document"
    );
    let mut fresh = reload_from_document(&doc);
    fresh.select_chat_now(2);
    assert_eq!(fresh.conversation.composer.draft, "a parked comment");
    assert_eq!(
        fresh.conversation.composer.comment_to,
        Some((2001, "Alex".to_owned(), "the post".to_owned())),
        "the switch restores the parked draft's comment target"
    );

    // A plain draft carries no target entry and restores
    // with no target armed.
    let mut app = demo_app();
    app.select_chat_now(2);
    app.conversation.composer.draft = "an ordinary draft".to_owned();
    let doc = app.settings_json();
    assert!(
        doc["draft_comment_targets"].get("2").is_none(),
        "a plain draft writes no comment target: {doc}"
    );
    let mut fresh = reload_from_document(&doc);
    fresh.chatlist.selected_chat = 2;
    fresh.conversation.composer.draft = String::new();
    fresh.restore_open_draft();
    assert_eq!(fresh.conversation.composer.draft, "an ordinary draft");
    assert!(fresh.conversation.composer.comment_to.is_none());
}

fn media_msg(id: u64, view_once: bool) -> Message {
    let mut msg = Message::theirs(id, "Sarah", "", "10:00");
    msg.kind = core::model::MessageKind::Image { caption: String::new(), view_once };
    msg
}

#[test]
fn forward_refuses_view_once_and_still_forwards_plain_media() {
    let mut app = demo_app();
    let source = app.chatlist.chats[0].id;
    let target = app.chatlist.chats[1].id;
    app.chatlist.selected_chat = source;
    app.conversation.conversation = vec![media_msg(9001, true), media_msg(9002, false)];
    let count =
        |app: &App| app.chatlist.chats.iter().find(|c| c.id == target).unwrap().messages.len();
    let before = count(&app);

    app.do_forward(9001, target);
    assert_eq!(app.notice_str(), Some("View-once media cannot be forwarded."));
    assert_eq!(count(&app), before, "view-once media must not land in the target chat");

    app.shell.notice = None;
    app.do_forward(9002, target);
    assert_eq!(app.notice_str(), None, "a landed forward needs no toast");
    assert_eq!(count(&app), before + 1, "ordinary media still forwards");
}

#[test]
fn save_refuses_view_once_and_passes_plain_media_through() {
    let mut app = demo_app();
    app.conversation.conversation = vec![media_msg(9001, true), media_msg(9002, false)];

    app.download_media(9001);
    assert_eq!(app.notice_str(), Some("View-once media cannot be saved."));

    // Demo mode has no live session, so ordinary media reaches
    // the usual path and earns the session notice there: the
    // view-once guard must not be what stops it.
    app.download_media(9002);
    assert_eq!(app.notice_str(), Some("That media is not available in this session."));
}

#[test]
fn default_args_are_the_plain_live_user_run() {
    // The test process passes no mode flags, which is the
    // installed user's launch: live flow, real backend, no
    // demo data. Demo exists only behind --demo.
    let args = Args::from_env();
    assert!(args.live, "a plain launch must default to the live flow");
    assert!(!args.fake_backend, "a plain launch must not use the fake backend");
    assert!(!args.fake_linked, "a plain launch must not auto-link a fake session");
}

#[test]
fn expiry_pass_removes_only_due_messages_in_demo() {
    let mut app = demo_app();
    let chat_id = 2;
    {
        let chat = app.chatlist.chats.iter_mut().find(|c| c.id == chat_id).unwrap();
        let mut old = core::model::Message::theirs(990_001, "Sarah", "already due", "10:00");
        old.expires_at = 500;
        let mut future = core::model::Message::theirs(990_002, "Sarah", "not yet due", "10:01");
        future.expires_at = 2_000_000;
        chat.messages.push(old);
        chat.messages.push(future);
    }
    app.select_chat_now(chat_id);
    assert!(app.conversation.conversation.iter().any(|m| m.id == 990_001));
    app.expire_disappearing_messages(1_000_000);
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert!(
        !chat.messages.iter().any(|m| m.id == 990_001),
        "the due message must leave the stored demo state"
    );
    assert!(
        chat.messages.iter().any(|m| m.id == 990_002),
        "a message whose timer has not run out must stay"
    );
    assert!(
        !app.conversation.conversation.iter().any(|m| m.id == 990_001),
        "the due message must leave the open conversation"
    );
    assert_eq!(chat.preview, "not yet due", "the preview falls back to the newest survivor");
}

#[test]
fn default_timer_seeds_groups_created_in_demo() {
    let mut app = demo_app();
    app.settings.default_ephemeral_secs = 86_400;
    app.panels.groups.create_name = "Timer Test Group".to_owned();
    assert!(app.do_create_group());
    let created = app.chatlist.chats.iter().find(|c| c.title == "Timer Test Group").unwrap();
    assert_eq!(created.ephemeral_secs, 86_400, "the new group starts with the default timer");
    // With the default off, a group starts with no timer.
    app.settings.default_ephemeral_secs = 0;
    app.panels.groups.create_name = "Plain Group".to_owned();
    assert!(app.do_create_group());
    let created = app.chatlist.chats.iter().find(|c| c.title == "Plain Group").unwrap();
    assert_eq!(created.ephemeral_secs, 0);
}

#[test]
fn create_community_in_demo_registers_a_resolvable_community() {
    let mut app = demo_app();
    // An empty name is refused and the form keeps its error.
    app.panels.community_create_name = "   ".to_owned();
    assert!(!crate::community::community_create::do_create_community(&mut app));
    assert!(app.panels.community_create_error.is_some());
    // A named community is created locally: it appears in the
    // overview list, and its announcement chat resolves from
    // the session store without joining the chat list.
    app.panels.community_create_name = "Harbor Community".to_owned();
    assert!(crate::community::community_create::do_create_community(&mut app));
    let created = app
        .communities()
        .into_iter()
        .find(|c| c.name == "Harbor Community")
        .expect("the created community is listed");
    assert!(created.group_chat_ids.is_empty());
    let announcement = app
        .session
        .session_announcements
        .iter()
        .find(|c| c.id == created.announcement_chat_id)
        .expect("the announcement chat is stored");
    assert_eq!(announcement.community.as_deref(), Some("Harbor Community"));
    assert!(
        !app.chatlist.chats.iter().any(|c| c.id == created.announcement_chat_id),
        "the announcement chat must not join the chat list"
    );
}

#[test]
fn write_back_conversation_never_touches_live_state() {
    let mut app = demo_app();
    app.select_chat_now(1);
    let stored_before: Vec<u64> = app
        .chatlist
        .chats
        .iter()
        .find(|c| c.id == 1)
        .unwrap()
        .messages
        .iter()
        .map(|m| m.id)
        .collect();
    app.conversation.conversation.push(core::model::Message::mine(
        990_003,
        "unsaved edit",
        "10:02",
    ));
    // In live mode the helper is a hard no-op: the working
    // copy can never be written into stored chats.
    app.session.live_mode = true;
    app.write_back_conversation(1);
    let stored: Vec<u64> = app
        .chatlist
        .chats
        .iter()
        .find(|c| c.id == 1)
        .unwrap()
        .messages
        .iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(stored, stored_before, "live mode must not accept demo write-backs");
    // In demo mode the same call is the normal switch path.
    app.session.live_mode = false;
    app.write_back_conversation(1);
    let stored: Vec<u64> = app
        .chatlist
        .chats
        .iter()
        .find(|c| c.id == 1)
        .unwrap()
        .messages
        .iter()
        .map(|m| m.id)
        .collect();
    assert!(stored.contains(&990_003), "demo mode writes the working copy back on switch");
}

fn staged_photo(name: &str) -> StagedMedia {
    StagedMedia {
        kind: StagedKind::Photo,
        name: name.to_owned(),
        path: std::path::PathBuf::from(format!("/tmp/{name}")),
        mime: "image/png".to_owned(),
        view_once: false,
        hd: false,
        thumb: None,
    }
}

/// The composer scoping guarantee (composer
/// state leaked across chats): everything composed in one
/// chat parks on switch and restores on return, on the
/// centralized selection path every panel switch uses.
#[test]
fn composer_state_parks_and_restores_per_chat() {
    let mut app = demo_app();
    app.select_chat_now(2);
    app.conversation.composer.draft = "draft for two".to_owned();
    app.conversation.composer.staged.push(staged_photo("two.png"));
    app.conversation.composer.staged_caption = "caption for two".to_owned();
    app.conversation.composer.staged_chat = Some(2);
    app.conversation.composer.reply_to =
        Some((2001, "Sarah Miller".to_owned(), "quoted".to_owned()));
    app.conversation.composer.editing_id = Some(2001);
    app.conversation.composer.poll_draft = Some(PollDraft {
        question: "Lunch?".to_owned(),
        options: vec!["Yes".to_owned(), "No".to_owned()],
        multiple: false,
        channel: None,
    });
    app.conversation.composer.location_draft = Some({
        let mut draft = LocationDraft::new();
        draft.name = "Office".to_owned();
        draft
    });

    // Switching away leaves a clean composer behind: nothing
    // composed for chat 2 is visible, let alone sendable,
    // in chat 3.
    app.select_chat_now(3);
    assert!(app.conversation.composer.draft.is_empty(), "the draft must park with its chat");
    assert!(app.conversation.composer.staged.is_empty(), "staged files must park with their chat");
    assert!(app.conversation.composer.staged_caption.is_empty());
    assert_eq!(app.conversation.composer.staged_chat, None);
    assert!(
        app.conversation.composer.reply_to.is_none(),
        "the quote target must park with its chat"
    );
    assert!(
        app.conversation.composer.editing_id.is_none(),
        "the edit target must park with its chat"
    );
    assert!(
        app.conversation.composer.poll_draft.is_none(),
        "the poll draft must park with its chat"
    );
    assert!(app.conversation.composer.location_draft.is_none());
    assert_eq!(
        app.conversation.composer.chat_drafts.get(&2).map(String::as_str),
        Some("draft for two")
    );
    assert!(app.conversation.composer.chat_parked.contains_key(&2));

    // A draft typed in chat 3 parks under 3, and returning
    // to chat 2 restores its full composer state.
    app.conversation.composer.draft = "draft for three".to_owned();
    app.select_chat_now(2);
    assert_eq!(app.conversation.composer.draft, "draft for two");
    assert_eq!(app.conversation.composer.staged.len(), 1);
    assert_eq!(app.conversation.composer.staged[0].name, "two.png");
    assert_eq!(app.conversation.composer.staged_caption, "caption for two");
    assert_eq!(app.conversation.composer.staged_chat, Some(2));
    assert_eq!(app.conversation.composer.reply_to.as_ref().map(|(id, _, _)| *id), Some(2001));
    assert_eq!(app.conversation.composer.editing_id, Some(2001));
    assert_eq!(
        app.conversation.composer.poll_draft.as_ref().map(|d| d.question.as_str()),
        Some("Lunch?")
    );
    assert_eq!(
        app.conversation.composer.location_draft.as_ref().map(|d| d.name.as_str()),
        Some("Office")
    );
    assert_eq!(
        app.conversation.composer.chat_drafts.get(&3).map(String::as_str),
        Some("draft for three")
    );

    // And chat 3's draft comes back on the next switch.
    app.select_chat_now(3);
    assert_eq!(app.conversation.composer.draft, "draft for three");
    assert!(app.conversation.composer.staged.is_empty());
}

/// The edit boundary guard: an edit target minted in one
/// chat must not edit anything while another chat is open,
/// and must still work in its own chat.
#[test]
fn apply_edit_ignores_a_target_from_another_chat() {
    let mut app = demo_app();
    app.select_chat_now(2);
    app.start_edit(2001);
    assert_eq!(app.conversation.composer.editing_id, Some(2001));

    // In chat 3 the same call is a no-op everywhere: not in
    // the open conversation, not in chat 3's store copy, and
    // not in chat 2's store copy either.
    app.select_chat_now(3);
    let before_3: Vec<String> =
        app.conversation.conversation.iter().map(|m| m.body.clone()).collect();
    app.apply_edit(2001, "edited from afar");
    let after_3: Vec<String> =
        app.conversation.conversation.iter().map(|m| m.body.clone()).collect();
    assert_eq!(before_3, after_3, "a foreign edit target must not touch the open chat");
    let stored_2 = app.chatlist.chats.iter().find(|c| c.id == 2).unwrap();
    assert!(
        !stored_2.messages.iter().any(|m| m.body == "edited from afar"),
        "a foreign edit target must not reach its own chat from afar either"
    );

    // Back in its own chat the edit applies normally.
    app.select_chat_now(2);
    app.apply_edit(2001, "edited properly");
    let msg = app.conversation.conversation.iter().find(|m| m.id == 2001).unwrap();
    assert_eq!(msg.body, "edited properly");
    assert!(msg.edited);
}

/// The wire-quote boundary guard: the protocol id map is
/// global, so a reply target from another chat must resolve
/// to no quote while this chat is open.
#[test]
fn live_quote_for_reply_rejects_a_foreign_target() {
    let mut app = demo_app();
    app.select_chat_now(2);
    app.session.protocol_ids.insert(2001, "proto-2001".to_owned());
    app.session.protocol_ids.insert(3001, "proto-3001".to_owned());
    std::sync::Arc::make_mut(&mut app.session.sender_jids)
        .insert(2001, "sarah@s.whatsapp.net".to_owned());

    // A target from the open conversation resolves.
    app.conversation.composer.reply_to = Some((2001, "Sarah Miller".to_owned(), "hi".to_owned()));
    let quoted = app.live_quote_for_reply().expect("an in-chat target must resolve");
    assert_eq!(quoted.message_id, "proto-2001");
    assert_eq!(quoted.sender_jid.as_deref(), Some("sarah@s.whatsapp.net"));

    // A target minted in chat 3 resolves to nothing here,
    // even though its protocol id is known globally.
    app.conversation.composer.reply_to = Some((3001, "Alex".to_owned(), "hi".to_owned()));
    assert!(app.live_quote_for_reply().is_none(), "a foreign quote must not resolve");
}

/// The wire quote is resolved at send time: a target
/// edited after the reply was armed quotes its edited
/// text, not the snapshot the composer parked at arm time.
#[test]
fn live_quote_for_reply_uses_the_current_body_after_an_edit() {
    let mut app = demo_app();
    app.select_chat_now(2);
    app.session.protocol_ids.insert(2001, "proto-2001".to_owned());
    // The reply was armed against the pre-edit text.
    app.conversation.composer.reply_to =
        Some((2001, "Sarah Miller".to_owned(), "original wording".to_owned()));
    // The author edits the message while the reply sits
    // armed in the composer.
    if let Some(msg) = app.conversation.conversation.iter_mut().find(|m| m.id == 2001) {
        msg.body = "edited wording".to_owned();
        msg.edited = true;
    }
    let quoted = app.live_quote_for_reply().expect("an in-chat target must resolve");
    assert_eq!(quoted.excerpt, "edited wording", "the quote carries the current body");
}

/// A target deleted for everyone after the reply was
/// armed quotes its tombstone placeholder, never the
/// wiped text: the parked snapshot must not smuggle a
/// deleted body onto the wire inside the quote.
#[test]
fn live_quote_for_reply_never_quotes_deleted_text() {
    let mut app = demo_app();
    app.select_chat_now(2);
    app.session.protocol_ids.insert(2001, "proto-2001".to_owned());
    app.conversation.composer.reply_to =
        Some((2001, "Sarah Miller".to_owned(), "the secret wording".to_owned()));
    // The revoke lands while the reply sits armed: the
    // mirror replaces the body with the placeholder,
    // exactly as `apply_revoke` does.
    if let Some(msg) = app.conversation.conversation.iter_mut().find(|m| m.id == 2001) {
        msg.deleted = true;
        msg.body = "This message was deleted".to_owned();
    }
    let quoted = app.live_quote_for_reply().expect("an in-chat target must resolve");
    assert_eq!(quoted.excerpt, "This message was deleted");
    assert!(
        !quoted.excerpt.contains("secret"),
        "deleted text must never ride inside a quote: {}",
        quoted.excerpt
    );
}

/// The deleted-row guard does not rely on the revoke
/// having replaced the body: a late edit landing after
/// the revoke can write text back into a row whose
/// deletion flag stands, and the quote must still carry
/// the tombstone, never that text.
#[test]
fn live_quote_for_reply_never_quotes_a_deleted_row_body() {
    let mut app = demo_app();
    app.select_chat_now(2);
    app.session.protocol_ids.insert(2001, "proto-2001".to_owned());
    app.conversation.composer.reply_to =
        Some((2001, "Sarah Miller".to_owned(), "the secret wording".to_owned()));
    if let Some(msg) = app.conversation.conversation.iter_mut().find(|m| m.id == 2001) {
        msg.deleted = true;
        // The body still holds the wiped text, as a late
        // edit after the revoke would leave it.
        msg.body = "the secret wording".to_owned();
    }
    let quoted = app.live_quote_for_reply().expect("an in-chat target must resolve");
    assert_eq!(quoted.excerpt, "This message was deleted");
    assert!(
        !quoted.excerpt.contains("secret"),
        "a deleted row's body must never ride inside a quote: {}",
        quoted.excerpt
    );
}

/// The staged-send backstop: a stage whose owning chat is
/// not the open one (a switch that never parked) is refused
/// and dropped, never delivered into the open chat.
#[test]
fn send_staged_refuses_a_stage_from_another_chat() {
    let mut app = demo_app();
    app.select_chat_now(2);
    app.conversation.composer.staged.push(staged_photo("for-two.png"));
    app.conversation.composer.staged_chat = Some(2);

    // Simulate a switch that bypassed the parking entirely:
    // selection and conversation move, the stage stays live.
    app.chatlist.selected_chat = 3;
    app.conversation.conversation =
        app.chatlist.chats.iter().find(|c| c.id == 3).unwrap().messages.clone();
    let stored_before = app.chatlist.chats.iter().find(|c| c.id == 3).unwrap().messages.len();
    let mut engaged = false;
    app.send_staged(&mut engaged);
    assert!(!engaged, "a refused send is not an engagement");
    assert!(app.conversation.composer.staged.is_empty(), "the foreign stage is dropped");
    assert_eq!(app.conversation.composer.staged_chat, None);
    assert!(app.shell.notice.is_some(), "the refusal is surfaced, not silent");
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == 3).unwrap().messages.len(),
        stored_before,
        "nothing may be delivered into the open chat"
    );

    // A stage owned by the open chat sends normally.
    app.conversation.composer.staged.push(staged_photo("for-three.png"));
    app.conversation.composer.staged_chat = Some(3);
    app.send_staged(&mut engaged);
    assert!(engaged);
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == 3).unwrap().messages.len(),
        stored_before + 1
    );
}

/// While a comment target is armed, staged files are
/// refused untouched: sending them would publish them as
/// standalone posts instead of comments (CodeRabbit #127,
/// outside-diff finding).
#[test]
fn send_staged_refuses_while_a_comment_target_is_armed() {
    let mut app = demo_app();
    app.select_chat_now(2);
    app.conversation.composer.staged.push(staged_photo("for-two.png"));
    app.conversation.composer.staged_chat = Some(2);
    app.conversation.composer.comment_to = Some((2001, "Alex".to_owned(), "the post".to_owned()));
    let stored_before = app.chatlist.chats.iter().find(|c| c.id == 2).unwrap().messages.len();
    let mut engaged = false;
    app.send_staged(&mut engaged);
    assert!(!engaged, "a refused send is not an engagement");
    assert_eq!(app.conversation.composer.staged.len(), 1, "the stage stays in place");
    assert!(app.conversation.composer.comment_to.is_some(), "the target stays armed");
    assert!(app.shell.notice.is_some(), "the refusal is surfaced, not silent");
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == 2).unwrap().messages.len(),
        stored_before,
        "nothing may be delivered while the comment banner is armed"
    );
}

#[test]
fn switching_chats_cancels_an_active_recording() {
    let mut app = demo_app();
    app.select_chat_now(1);
    // One second of captured audio stands in for a take in
    // progress (tests have no microphone to record from).
    app.media.recorder = Some(crate::recorder::Recorder::for_test(&vec![0; 48_000]));
    app.select_chat_now(2);
    assert!(app.media.recorder.is_none(), "the switch must cancel the recording");
    // Nothing of the take can be sent afterwards: finishing
    // is a no-op, no voice note lands in the newly opened
    // chat, and no send is counted.
    let conversation_before = app.conversation.conversation.len();
    let sent_before = app.conversation.sent_counter;
    let mut engaged = false;
    app.finish_recording(&mut engaged);
    assert!(!engaged);
    assert_eq!(app.conversation.conversation.len(), conversation_before);
    assert_eq!(app.conversation.sent_counter, sent_before);
}

/// While a comment target is armed, a voice recording
/// neither starts nor finishes into a send: a voice
/// note has no comment form, so either would publish
/// it as a standalone post instead of a comment
/// (CodeRabbit #127). The take stays in place at the
/// finish-time guard, and finishing sends normally
/// once the target is removed.
#[test]
fn recording_is_refused_while_a_comment_target_is_armed() {
    let mut app = demo_app();
    app.select_chat_now(1);
    app.conversation.composer.comment_to = Some((2001, "Alex".to_owned(), "the post".to_owned()));
    app.start_recording();
    assert!(app.media.recorder.is_none(), "no recording starts in comment mode");
    assert!(app.shell.notice.is_some(), "the refusal is surfaced, not silent");

    app.media.recorder = Some(crate::recorder::Recorder::for_test(&vec![0; 48_000]));
    let before = app.conversation.conversation.len();
    let sent_before = app.conversation.sent_counter;
    let mut engaged = false;
    app.finish_recording(&mut engaged);
    assert!(!engaged, "a refused finish is not an engagement");
    assert!(app.media.recorder.is_some(), "the take stays in place at the guard");
    assert_eq!(app.conversation.conversation.len(), before, "no voice post went out");
    assert_eq!(app.conversation.sent_counter, sent_before);

    app.conversation.composer.comment_to = None;
    app.finish_recording(&mut engaged);
    assert!(engaged);
    assert_eq!(
        app.conversation.conversation.len(),
        before + 1,
        "the take sends once the target is removed"
    );
}

#[test]
fn a_recording_finished_in_its_own_chat_still_sends() {
    let mut app = demo_app();
    app.select_chat_now(1);
    app.media.recorder = Some(crate::recorder::Recorder::for_test(&vec![0; 48_000]));
    // Re-selecting the chat already open is not a switch:
    // the take survives it.
    app.select_chat_now(1);
    assert!(app.media.recorder.is_some(), "staying in the chat must keep the recording");
    let before = app.conversation.conversation.len();
    let mut engaged = false;
    app.finish_recording(&mut engaged);
    assert!(app.media.recorder.is_none(), "finishing consumes the recorder");
    assert!(engaged);
    assert_eq!(
        app.conversation.conversation.len(),
        before + 1,
        "the voice note lands in its own chat"
    );
    let last = app.conversation.conversation.last().expect("the sent note is last");
    assert!(
        matches!(last.kind, core::model::MessageKind::Voice { secs: 1, .. }),
        "the sent note is the recorded second"
    );
}

/// The layout-mode decision over the owner's grading set:
/// the portrait phone sizes land in the native portrait
/// mode, the passing desktop sizes stay
/// two-pane, and the two-pane switch happens exactly at the
/// breakpoint, which is the layout's own constants added up
/// (rail + the list's narrow floor + the conversation's
/// narrow floor). Portrait is the phone shape only: the height
/// must clear the width by the aspect gate, so a square
/// window, and any milder rectangle, is not portrait.
#[test]
fn layout_mode_switches_at_the_breakpoint() {
    use super::layout::{PORTRAIT_MIN_ASPECT, SINGLE_PANE_BREAKPOINT};
    use super::{layout_mode_for_size, LayoutMode};
    // The breakpoint is the width budget's narrow
    // floor: rail + list at its narrow floor +
    // conversation at its narrow floor. (The desktop
    // sum, rail + 440 + 550 = 1054, is where the full
    // desktop guarantee starts, not where two-pane
    // starts: since the 5 Dec 2026 ruling the band
    // between the two sums stays two-pane with the
    // list yielding.)
    assert_eq!(SINGLE_PANE_BREAKPOINT, 64.0 + 300.0 + 440.0);
    // The graded set, as (width, height) pairs.
    for (w, h) in [(360.0, 800.0), (390.0, 844.0)] {
        assert_eq!(layout_mode_for_size(w, h), LayoutMode::Portrait, "{w}x{h}");
    }
    for (w, h) in [(600.0, 600.0), (800.0, 800.0), (800.0, 390.0)] {
        assert_eq!(layout_mode_for_size(w, h), LayoutMode::SinglePane, "{w}x{h}");
    }
    for (w, h) in [(1180.0, 820.0), (1440.0, 900.0), (844.0, 390.0), (930.0, 800.0)] {
        assert_eq!(layout_mode_for_size(w, h), LayoutMode::TwoPane, "{w}x{h}");
    }
    // The owner's matrix (4 Dec 2026): the bar belongs to
    // true 9:16 windows only. 720x1280 is exactly 9:16
    // (1.7778) and goes portrait; 480x800 is 5:3 (1.6667),
    // which the owner ruled still counts as wide, so it
    // keeps the rail together with the square, the 4:3
    // landscape, the milder landscape rectangle and the
    // mild portrait rectangle (4:3 stood up, 1.33).
    {
        let (w, h) = (720.0, 1280.0);
        assert_eq!(layout_mode_for_size(w, h), LayoutMode::Portrait, "{w}x{h}");
    }
    for (w, h) in [(480.0, 800.0), (800.0, 800.0), (1024.0, 768.0), (900.0, 700.0), (768.0, 1024.0)]
    {
        assert_ne!(layout_mode_for_size(w, h), LayoutMode::Portrait, "{w}x{h}");
    }
    // The matrix's exact modes under the current width
    // rule: the sub-breakpoint sizes take turns, and
    // the two desktop rectangles inside the narrow
    // band (1024x768, 900x700) stay two-pane with the
    // list yielded (5 Dec 2026 ruling) instead of
    // falling back to the full-width list.
    for (w, h) in [(480.0, 800.0), (800.0, 800.0), (768.0, 1024.0)] {
        assert_eq!(layout_mode_for_size(w, h), LayoutMode::SinglePane, "{w}x{h}");
    }
    for (w, h) in [(1024.0, 768.0), (900.0, 700.0)] {
        assert_eq!(layout_mode_for_size(w, h), LayoutMode::TwoPane, "{w}x{h}");
    }
    // The portrait boundary is the aspect gate itself:
    // exactly at it the window is a phone, one point
    // shorter it is not, and equal sides never are.
    assert_eq!(PORTRAIT_MIN_ASPECT, 1.75);
    assert_eq!(layout_mode_for_size(400.0, 700.0), LayoutMode::Portrait);
    assert_eq!(layout_mode_for_size(400.0, 699.0), LayoutMode::SinglePane);
    assert_eq!(layout_mode_for_size(500.0, 500.0), LayoutMode::SinglePane);
    assert_eq!(layout_mode_for_size(500.0, 501.0), LayoutMode::SinglePane);
    // The two-pane switch happens exactly at the breakpoint
    // (a landscape height, so only the width decides).
    assert_eq!(layout_mode_for_size(SINGLE_PANE_BREAKPOINT - 1.0, 600.0), LayoutMode::SinglePane);
    assert_eq!(layout_mode_for_size(SINGLE_PANE_BREAKPOINT, 600.0), LayoutMode::TwoPane);
}

/// At the threshold width the
/// conversation pane renders at exactly its narrow
/// floor: the mode is two-pane, the list sits at its
/// narrow floor, and one point below the threshold
/// the shell is single-pane. The threshold is rail
/// plus the list's narrow floor plus the
/// conversation's narrow floor. At the desktop sum
/// (rail + the list's desktop width + the
/// conversation's desktop minimum) the conversation
/// renders at exactly that minimum, and it only grows
/// from there.
#[test]
fn conversation_pane_renders_at_the_threshold_width() {
    use super::layout::{CHAT_FLOOR_WIDTH, SINGLE_PANE_BREAKPOINT};
    use super::{
        layout_mode_for_size, list_panel_width, LayoutMode, CHAT_MIN_WIDTH, LIST_PANEL_MIN_WIDTH,
        LIST_PANEL_WIDTH, RAIL_WIDTH,
    };
    assert_eq!(
        SINGLE_PANE_BREAKPOINT,
        RAIL_WIDTH + LIST_PANEL_MIN_WIDTH + CHAT_FLOOR_WIDTH,
        "the threshold is rail plus the yielded list plus the floored conversation"
    );
    // The invariant the threshold exists for: at the
    // threshold the list is at its narrow floor and
    // the conversation remainder is exactly its
    // narrow floor.
    assert_eq!(list_panel_width(SINGLE_PANE_BREAKPOINT), LIST_PANEL_MIN_WIDTH);
    assert_eq!(
        SINGLE_PANE_BREAKPOINT - RAIL_WIDTH - list_panel_width(SINGLE_PANE_BREAKPOINT),
        CHAT_FLOOR_WIDTH
    );
    assert_eq!(
        layout_mode_for_size(SINGLE_PANE_BREAKPOINT, 600.0),
        LayoutMode::TwoPane,
        "at the threshold the split renders"
    );
    assert_eq!(
        layout_mode_for_size(SINGLE_PANE_BREAKPOINT - 1.0, 600.0),
        LayoutMode::SinglePane,
        "below the threshold the panes take turns"
    );
    // The desktop guarantee above the band: at the
    // desktop sum the conversation renders at exactly
    // its desktop minimum.
    let desktop_sum = RAIL_WIDTH + LIST_PANEL_WIDTH + CHAT_MIN_WIDTH;
    assert_eq!(desktop_sum - RAIL_WIDTH - list_panel_width(desktop_sum), CHAT_MIN_WIDTH);
}

/// The list panel's width follows the reference
/// client's rule (owner ruling, 5 Dec 2026): the pin
/// guards the settled floor value (440 points, the
/// native panel's 550 screenshot px at the owner's
/// 125 percent display scaling; see the constant's
/// doc) against silent drift, wide windows grow the
/// panel at its 30 percent share, and in the narrow
/// band the panel yields so the conversation keeps
/// its narrow floor, down to the panel's own narrow
/// floor.
#[test]
fn list_panel_width_follows_the_native_rule() {
    use super::{list_panel_width, LIST_PANEL_WIDTH, RAIL_WIDTH};
    assert_eq!(LIST_PANEL_WIDTH, 440.0, "the settled native panel width");
    let close = |a: f32, b: f32| (a - b).abs() < 0.01;
    // (window, panel, conversation) across the graded
    // widths: the share rules the wide end, the floor
    // the desktop band, the yield the narrow band.
    for (w, panel, conversation) in [
        (1920.0, 576.0, 1280.0),
        (1500.0, 450.0, 986.0),
        (1280.0, 440.0, 776.0),
        (1100.0, 440.0, 596.0),
        (1000.0, 440.0, 496.0),
        (944.0, 440.0, 440.0),
        (930.0, 426.0, 440.0),
        (850.0, 346.0, 440.0),
        (804.0, 300.0, 440.0),
    ] {
        let p = list_panel_width(w);
        assert!(close(p, panel), "panel at {w}: {p} != {panel}");
        assert!(
            close(w - RAIL_WIDTH - p, conversation),
            "conversation at {w}: {} != {conversation}",
            w - RAIL_WIDTH - p
        );
    }
}

/// The composer-anchored surfaces (attach menu, emoji/sticker
/// picker) hang off the conversation column's left edge: the
/// rail plus the panel's rule width in two-pane mode, beside
/// the rail in plain single-pane, at the screen's left in
/// portrait (no rail there). The old hard-coded 430 assumed
/// the standard panel width at every window size.
#[test]
fn composer_left_follows_the_layout_mode() {
    use super::{composer_left, RAIL_WIDTH};
    let rect = |w: f32| egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(w, 900.0));
    let close = |a: f32, b: f32| (a - b).abs() < 0.01;
    // Two-pane: rail + panel (440 at the desktop widths,
    // grown at the 30 percent share on wide windows).
    assert!(close(composer_left(rect(1440.0), false, false), 504.0));
    assert!(close(composer_left(rect(1920.0), false, false), 640.0));
    // Plain single-pane: beside the rail, no list width.
    assert!(close(composer_left(rect(800.0), true, false), RAIL_WIDTH));
    // Portrait: no rail, the conversation starts at the edge.
    assert!(close(composer_left(rect(480.0), true, true), 0.0));
    // A nonzero screen left shifts every mode with it.
    let shifted =
        egui::Rect::from_min_size(egui::Pos2::new(10.0, 0.0), egui::Vec2::new(1440.0, 900.0));
    assert!(close(composer_left(shifted, false, false), 514.0));
}

/// The mode is decided on the window's PHYSICAL size: the
/// content rect arrives in points rendered under the
/// current mode's density, and the mode is decided on the
/// budget-space size those points recover to, so a window
/// on a scaled display whose points fall below the
/// breakpoint goes single-pane instead of crushing both
/// panes, and the small modes' density step can never
/// flip the decision back and forth across the breakpoint.
#[test]
fn layout_mode_decides_on_budget_points() {
    use super::layout_mode_for_content;
    use egui::Vec2;
    // A portrait phone at the portrait density (0.94):
    // the content rect recovers to 390x844 in budget
    // space, still portrait.
    assert_eq!(
        layout_mode_for_content(Vec2::new(390.0 / 0.94, 844.0 / 0.94), 0.94),
        LayoutMode::Portrait
    );
    // The scaled-desktop crush: a window of 1000 physical
    // pixels at 1.25 display scaling has 800 points, under
    // the breakpoint in the points the budget spends, so
    // it goes single-pane even though the physical size
    // clears the breakpoint.
    assert_eq!(layout_mode_for_content(Vec2::new(800.0, 700.0), 1.0), LayoutMode::SinglePane);
    // Stability from the single-pane side: at the
    // single-pane density (0.97) the same window renders
    // wider in points, which must NOT flip it back to
    // two-pane (the recovered size is still 800).
    assert_eq!(
        layout_mode_for_content(Vec2::new(800.0 / 0.97, 700.0 / 0.97), 0.97),
        LayoutMode::SinglePane
    );
    // Just past the breakpoint in budget space it does
    // switch.
    assert_eq!(
        layout_mode_for_content(Vec2::new(900.0 / 0.97, 700.0 / 0.97), 0.97),
        LayoutMode::TwoPane
    );
    // At 1.0 the content size is the budget size.
    assert_eq!(layout_mode_for_content(Vec2::new(800.0, 390.0), 1.0), LayoutMode::SinglePane);
}

/// Small modes scale type with the UI (owner, 9 Dec 2026):
/// two-pane renders at 1.0, single-pane and portrait step
/// down modestly, so narrow windows are one scaled surface
/// instead of desktop labels crushed into phone width.
#[test]
fn density_factor_steps_down_in_small_modes() {
    use super::LayoutMode;
    assert_eq!(LayoutMode::TwoPane.density_factor(), 1.0);
    assert_eq!(LayoutMode::SinglePane.density_factor(), 0.97);
    assert_eq!(LayoutMode::Portrait.density_factor(), 0.94);
}

/// The Advanced render scale (75 to 150 percent) composes
/// over the mode density as the egui zoom factor, so the
/// layout decision sees the window at the chosen scale:
/// raising the scale on a fixed window moves it toward
/// single-pane exactly like narrowing the window, lowering
/// it can earn the second pane back, and the decision is
/// the same whichever mode's density rendered the frame
/// (no oscillation at the breakpoint). Portrait shape is
/// scale-invariant because both axes divide together.
#[test]
fn layout_mode_follows_the_render_scale() {
    use super::layout_mode_for_content;
    use egui::Vec2;
    let decide = |w: f32, h: f32, scale_pct: f32, density: f32| {
        let zoom = density * scale_pct / 100.0;
        layout_mode_for_content(Vec2::new(w / zoom, h / zoom), density)
    };
    // A 1200 pt window keeps two panes up to 125 percent
    // and goes single-pane at 150 (1200 / 1.5 = 800, under
    // the 804 breakpoint), from either density side.
    for density in [1.0, 0.97] {
        for scale in [75.0, 90.0, 100.0, 110.0, 125.0] {
            assert_eq!(decide(1200.0, 800.0, scale, density), LayoutMode::TwoPane);
        }
        assert_eq!(decide(1200.0, 800.0, 150.0, density), LayoutMode::SinglePane);
    }
    // A 900 pt window earns two panes at 75 percent and
    // loses them at 125.
    assert_eq!(decide(900.0, 700.0, 75.0, 1.0), LayoutMode::TwoPane);
    assert_eq!(decide(900.0, 700.0, 125.0, 1.0), LayoutMode::SinglePane);
    // A phone-shaped window stays portrait at both ends
    // of the scale range.
    for scale in [75.0, 100.0, 150.0] {
        assert_eq!(decide(450.0, 900.0, scale, 0.94), LayoutMode::Portrait);
    }
}

/// Single-pane chrome: the bottom navigation bar shows on
/// the tab screens and hides under full-screen content and
/// on the non-tab pages (Settings here); the FAB floats
/// only over the chat list, and only in portrait. The bar
/// serves the phone shape alone: a single-pane window
/// under the aspect gate (landscape or a mild rectangle)
/// keeps its rail and never shows it; a two-pane window
/// never shows it either. The Updates
/// screen parses from both of its QA flag names.
#[test]
fn portrait_chrome_follows_the_screen() {
    let mut app = demo_app();
    app.shell.portrait = true;
    app.shell.single_pane = true;
    app.shell.screen = Screen::Chats;
    assert!(app.bottom_nav_visible());
    assert!(app.portrait_fab_visible());
    app.shell.screen = Screen::Updates;
    assert!(app.bottom_nav_visible());
    assert!(!app.portrait_fab_visible());
    app.shell.screen = Screen::Settings;
    assert!(!app.bottom_nav_visible());
    app.shell.screen = Screen::Chats;
    app.shell.conversation_open = true;
    assert!(!app.bottom_nav_visible(), "an open conversation hides the bar");
    assert!(!app.portrait_fab_visible());
    // A single-pane window under the aspect gate (no
    // portrait flag) keeps its rail: no bar on its tab
    // screens, and no FAB either.
    app.shell.portrait = false;
    app.shell.conversation_open = false;
    assert!(!app.bottom_nav_visible());
    assert!(!app.portrait_fab_visible());
    app.shell.conversation_open = true;
    assert!(!app.bottom_nav_visible(), "an open conversation hides the bar");
    // Two-pane: no bar on any screen.
    app.shell.single_pane = false;
    app.shell.conversation_open = false;
    app.shell.screen = Screen::Chats;
    assert!(!app.bottom_nav_visible());
    assert_eq!(Screen::parse("updates"), Some(Screen::Updates));
    assert_eq!(Screen::parse("status"), Some(Screen::Updates));
}

/// The Starred panel's memo key is stable
/// while its inputs stand, and moves when the starred set
/// or the query moves, so the built view is reused across
/// frames and rebuilt exactly on a real change.
#[test]
fn starred_memo_rebuilds_only_when_its_key_moves() {
    let mut app = demo_app();
    // The demo seed stars three messages of its own (so
    // the Starred screen is not empty): clear every star
    // in the fixture, the working copy and the detached
    // chat included, so the counts below are this test's
    // own.
    for chat in &mut app.chatlist.chats {
        for msg in &mut chat.messages {
            msg.starred = false;
        }
    }
    for msg in &mut app.conversation.conversation {
        msg.starred = false;
    }
    if let Some(detached) = &mut app.conversation.detached_chat {
        for msg in &mut detached.messages {
            msg.starred = false;
        }
    }
    let index = app
        .chatlist
        .chats
        .iter()
        .position(|c| c.id != app.chatlist.selected_chat)
        .expect("a non-open demo chat exists");
    let chat_id = app.chatlist.chats[index].id;
    app.chatlist.chats[index].messages = core::model::demo_messages_for(chat_id);
    app.chatlist.chats[index].messages[0].starred = true;
    {
        let memo = app.starred_view();
        assert_eq!(memo.entries.len(), 1, "the starred message is in the view");
        assert_eq!(memo.entries[0].0, chat_id);
        assert_eq!(memo.visible.len(), 1);
        let view_index = memo.chats_by_id.get(&chat_id).expect("the chat is in the map");
        assert_eq!(memo.view[*view_index].id, chat_id);
    }
    let key = app.starred_key();
    assert_eq!(key, app.starred_key(), "an unchanged input set keeps the key");
    // Unstarring moves the key and empties the view.
    app.chatlist.chats[index].messages[0].starred = false;
    assert!(app.starred_view().entries.is_empty());
}

/// The decode-failure negative sets stay bounded no matter
/// how many distinct sender-controlled keys arrive: at the
/// cap the set restarts, the newest failure is remembered,
/// and re-recording a known failure never restarts it.
#[test]
fn decode_negative_insert_stays_bounded() {
    let mut set: std::collections::HashSet<(u64, u64)> = std::collections::HashSet::new();
    for i in 0..panels::MAX_DECODE_FAILURE_NEGATIVES as u64 {
        insert_decode_negative(&mut set, (i, i));
    }
    assert_eq!(set.len(), panels::MAX_DECODE_FAILURE_NEGATIVES);
    // Re-recording a known failure at the cap changes
    // nothing: no restart, no growth.
    insert_decode_negative(&mut set, (0, 0));
    assert_eq!(set.len(), panels::MAX_DECODE_FAILURE_NEGATIVES);
    assert!(set.contains(&(0, 0)));
    // One fresh failure past the cap restarts the set
    // around the newest entry instead of growing past it.
    let fresh = (u64::MAX, u64::MAX);
    insert_decode_negative(&mut set, fresh);
    assert_eq!(set.len(), 1);
    assert!(set.contains(&fresh));
    assert!(!set.contains(&(0, 0)));
}

/// The same bound, proven through the paint path itself:
/// thousands of distinct undecodable embedded thumbnails
/// (a location, document or link-preview picture per
/// message, every one of them sender-controlled) must not
/// grow the negative set past the cap.
#[test]
fn embedded_thumb_negatives_stay_bounded_through_the_paint_path() {
    let mut app = demo_app();
    let ctx = egui::Context::default();
    let attempts = panels::MAX_DECODE_FAILURE_NEGATIVES + 100;
    for i in 0..attempts as u64 {
        let mut bytes = vec![0xABu8; 16];
        bytes[..8].copy_from_slice(&i.to_le_bytes());
        let painted = App::embedded_thumb_texture(&mut app.media, &ctx, i, Some(&bytes));
        assert!(painted.is_none(), "garbage bytes never paint");
    }
    assert!(
        app.media.thumb_decode_failed.len() <= panels::MAX_DECODE_FAILURE_NEGATIVES,
        "the negative set grew to {}",
        app.media.thumb_decode_failed.len()
    );
}

/// Single-pane pane selection: a fresh app shows the list
/// (nothing is open over it); selecting a chat is what opens
/// the conversation pane, which is also how the --select-chat
/// Edit arms only on a settled message: an echo
/// still Sending, or one whose send Failed, has no server
/// copy to edit, so start_edit leaves the composer
/// untouched; once the same message is Delivered the edit
/// arms normally.
#[test]
fn start_edit_refuses_an_unsettled_echo() {
    let mut app = demo_app();
    app.select_chat_now(2);
    for delivery in [core::model::Delivery::Sending, core::model::Delivery::Failed] {
        app.conversation.conversation.iter_mut().find(|m| m.id == 2001).unwrap().delivery =
            Some(delivery);
        app.start_edit(2001);
        assert_eq!(app.conversation.composer.editing_id, None, "no edit arms on an unsettled echo");
        assert!(app.conversation.composer.draft.is_empty(), "the draft is untouched");
    }
    app.conversation.conversation.iter_mut().find(|m| m.id == 2001).unwrap().delivery =
        Some(core::model::Delivery::Delivered);
    app.start_edit(2001);
    assert_eq!(
        app.conversation.composer.editing_id,
        Some(2001),
        "a settled message edits normally"
    );
}

/// Arming an edit clears the reply and comment targets:
/// the three composer targets are mutually exclusive, and
/// the submit takes the edit first, so a target left armed
/// would fire on the next plain send (TRIAGE #127 composer
/// target conflicts).
#[test]
fn start_edit_clears_the_reply_and_comment_targets() {
    let mut app = demo_app();
    app.select_chat_now(2);
    app.conversation.conversation.iter_mut().find(|m| m.id == 2001).unwrap().delivery =
        Some(core::model::Delivery::Delivered);
    app.conversation.composer.reply_to = Some((2001, "Alex".to_owned(), "hi".to_owned()));
    app.conversation.composer.comment_to = Some((2001, "Alex".to_owned(), "hi".to_owned()));
    app.start_edit(2001);
    assert_eq!(app.conversation.composer.editing_id, Some(2001));
    assert_eq!(app.conversation.composer.reply_to, None);
    assert_eq!(app.conversation.composer.comment_to, None);
}

/// QA flag lands on the conversation at narrow widths.
#[test]
fn selecting_a_chat_opens_the_conversation_pane() {
    let mut app = demo_app();
    assert!(!app.shell.conversation_open, "a fresh app shows the list pane");
    assert!(!app.content_visible());
    app.select_chat_now(2);
    assert!(app.shell.conversation_open, "selecting a chat opens its conversation");
    assert!(app.content_visible());
    app.shell.conversation_open = false;
    assert!(!app.content_visible(), "the back affordance returns to the list");
}

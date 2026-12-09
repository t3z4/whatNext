//! Tests for the debug inspector (split from debug_ui.rs).
use super::*;
use crate::state::Args;
use backend::{LiveChat, LiveChatKind, LiveMessage};

fn debug_app() -> App {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::from_env(), &ctx);
    app.shell.debug.mode = true;
    app
}

/// Trace summaries are mirrored to the
/// debug log file and exported in bundles, so they must not
/// carry contact names or group titles. Chats and senders
/// are identified by JID only, and the ring's redaction
/// removes a JID whole, domain included.
#[test]
fn frame_stats_and_byte_formatting_are_measured_not_invented() {
    assert_eq!(frame_stats(&[]), (0.0, 0.0));
    let (fps, p95) = frame_stats(&[10.0; 20]);
    assert!((fps - 100.0).abs() < 0.01, "{fps}");
    assert_eq!(p95, 10.0);
    let (_, p95) = frame_stats(&(1..=100).map(|n| n as f32).collect::<Vec<_>>());
    assert_eq!(p95, 95.0);
    assert_eq!(format_bytes(512), "512 B");
    assert_eq!(format_bytes(1536), "1.5 KiB");
    assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MiB");
    assert_eq!(parse_vmrss("Name:\tx\nVmRSS:\t  2048 kB\n"), Some(2048 * 1024));
    assert_eq!(parse_vmrss("Name:\tx\n"), None);
    assert_eq!(count_heading("Live logs", 0, 0), "Live logs (0)");
    assert_eq!(count_heading("Live logs", 12, 12), "Live logs (12)");
    assert_eq!(
        count_heading("Live logs", 100, 342),
        "Live logs (showing 100 of 342)"
    );
}

#[test]
fn trace_summaries_carry_no_names() {
    let mut app = debug_app();
    app.trace_event(&BackendEvent::ChatUpsert(LiveChat {
        jid: "6281234567890@s.whatsapp.net".to_owned(),
        title: "Alice Johnson".to_owned(),
        kind: LiveChatKind::Dm,
        preview: "hi".to_owned(),
        preview_sender: None,
        timestamp: 1_700_000_000,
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
    }));
    let mut msg = LiveMessage::text(
        "m1",
        "6281234567890@s.whatsapp.net",
        Some("Alice Johnson".to_owned()),
        "hello".to_owned(),
        1_700_000_000,
        false,
    );
    msg.sender_jid = Some("6281234567890@s.whatsapp.net".to_owned());
    app.trace_event(&BackendEvent::MessageUpsert(msg));

    let entries = app.shell.debug.trace.entries();
    assert_eq!(entries.len(), 2);
    for entry in &entries {
        assert!(
            !entry.summary.contains("Alice Johnson"),
            "a display name reached the trace: {}",
            entry.summary
        );
        assert!(
            !entry.summary.contains("6281234567890"),
            "an unmasked phone number reached the trace: {}",
            entry.summary
        );
    }
    assert_eq!(entries[0].summary, "ChatUpsert ***");
    assert!(entries[1].summary.ends_with("from ***"), "{}", entries[1].summary);
    for entry in &entries {
        assert!(
            !entry.summary.contains('@'),
            "a JID domain reached the trace: {}",
            entry.summary
        );
    }
}

/// Group titles and saved-media paths are free text the
/// redactor cannot mask, so the summaries must never carry
/// them in the first place; counts stay, content goes.
#[test]
fn trace_summaries_carry_no_titles_or_paths() {
    let mut app = debug_app();
    app.trace_event(&BackendEvent::GroupInviteInfo {
        link: "https://chat.whatsapp.com/secretcode".to_owned(),
        group_jid: "120363000000000000@g.us".to_owned(),
        title: "Family Group".to_owned(),
        member_count: 7,
        description: Some("private words".to_owned()),
        creator_jid: Some("6281234567890@s.whatsapp.net".to_owned()),
    });
    app.trace_event(&BackendEvent::MediaSaved {
        chat_jid: "6281234567890@s.whatsapp.net".to_owned(),
        message_id: "m2".to_owned(),
        path: "/home/alice/Pictures/family-photo.jpg".to_owned(),
    });
    app.trace_event(&BackendEvent::VideoReady {
        chat_jid: "6281234567890@s.whatsapp.net".to_owned(),
        message_id: "m3".to_owned(),
        path: "/home/alice/.cache/video.mp4".to_owned(),
    });

    let entries = app.shell.debug.trace.entries();
    assert_eq!(entries.len(), 3);
    for entry in &entries {
        for leaked in ["Family Group", "private words", "secretcode", "/home/alice", "family-photo"] {
            assert!(
                !entry.summary.contains(leaked),
                "{leaked} reached the trace: {}",
                entry.summary
            );
        }
    }
    assert!(entries[0].summary.contains("7 members"), "{}", entries[0].summary);
}

/// The state dump is counts and mode only: no chat title
/// from the demo dataset may appear in it, and it must
/// parse as JSON with the documented schema fields.
#[test]
fn state_dump_carries_counts_not_content() {
    let app = debug_app();
    let dump = app.state_dump_json();
    let value: serde_json::Value = serde_json::from_str(&dump).expect("dump is JSON");
    assert_eq!(value["schema"], 1);
    assert_eq!(value["screen"], app.shell.screen.name());
    assert!(value["chats"].as_u64().is_some());
    assert!(value["surfaces"].as_array().is_some_and(|s| !s.is_empty()));
    for chat in &app.chatlist.chats {
        if chat.title.len() > 3 {
            assert!(!dump.contains(&chat.title), "chat title leaked: {}", chat.title);
        }
    }
}

/// Protocol actions navigate and reject unknown input
/// with a named error instead of panicking.
#[test]
fn dev_actions_navigate_and_reject_unknown() {
    let mut app = debug_app();
    let ctx = egui::Context::default();
    let ok = app
        .dev_action(&ctx, "navigate", &serde_json::json!({"screen": "settings"}))
        .expect("navigate works");
    assert_eq!(ok["screen"], "settings");
    assert_eq!(app.shell.screen, Screen::Settings);
    assert!(app.dev_action(&ctx, "navigate", &serde_json::json!({"screen": "nope"})).is_err());
    assert!(app.dev_action(&ctx, "bogus", &serde_json::json!({})).is_err());
    assert!(app.dev_action(&ctx, "select_chat", &serde_json::json!({"chat_id": 999_999})).is_err());
    let state = app.dev_action(&ctx, "state", &serde_json::json!({})).expect("state works");
    assert_eq!(state["screen"], "settings");
}

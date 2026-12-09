//! The shortcut table and handler tests, split out of
//! [`super`] so the handler file stays under the module
//! fence ceiling.

use super::*;

#[test]
fn the_table_matches_the_native_set() {
    // The bound native chords, in dialog order. A chord
    // the reference client lists but this app cannot back
    // with a real action stays out on purpose (see the
    // module doc); a chord in this list must never drift.
    let chords: Vec<&str> = SHORTCUTS.iter().map(|s| s.chord).collect();
    assert_eq!(
        chords,
        [
            "Ctrl+Alt+Shift+U",
            "Ctrl+Alt+Shift+M",
            "Ctrl+Alt+Shift+E",
            "Ctrl+Alt+Shift+P",
            "Ctrl+Alt+/",
            "Ctrl+Shift+F",
            "Ctrl+Alt+N",
            "Ctrl+Alt+Shift+]",
            "Ctrl+Alt+Shift+[",
            "Escape",
            "Ctrl+Alt+Shift+N",
            "Ctrl+Alt+P",
            "Shift+.",
            "Shift+,",
            "Ctrl+Alt+,",
            "Ctrl+Alt+E",
            "Ctrl+Alt+S",
            "Alt+I",
            "Ctrl+Shift+B",
            "Alt+A",
            "Ctrl+Enter",
            "Ctrl+ArrowUp",
            "Ctrl+Alt+V",
            "Ctrl+Alt+M",
            "Ctrl+Alt+H",
            "Ctrl+Alt+W",
        ]
    );
}

#[test]
fn the_table_is_in_native_row_major_order() {
    // The native dialog fills row by row: the left entry
    // of a row, then its right entry. Only bound rows are
    // listed, so unbound native neighbours (Add chat to
    // list, GIF panel, Reply, Forward, Star message, the
    // PTT star and pause rows, Reaction, Share screen)
    // leave no gap; the pairs below are what is left of
    // the native rows in order.
    let ids: Vec<&str> = SHORTCUTS.iter().map(|s| s.id).collect();
    assert_eq!(
        ids,
        [
            "shortcut_mark_unread",
            "shortcut_mute",
            "shortcut_archive",
            "shortcut_pin",
            "shortcut_search",
            "shortcut_search_chat",
            "shortcut_new_chat",
            "shortcut_next_chat",
            "shortcut_prev_chat",
            "shortcut_close_chat",
            "shortcut_new_group",
            "shortcut_profile_about",
            "shortcut_voice_speed_up",
            "shortcut_voice_speed_down",
            "shortcut_open_settings",
            "shortcut_emoji_panel",
            "shortcut_sticker_panel",
            "shortcut_chat_info",
            "shortcut_block",
            "shortcut_attach_options",
            "shortcut_send_ptt",
            "shortcut_edit_last",
            "shortcut_call_camera",
            "shortcut_call_mute",
            "shortcut_call_hand",
            "shortcut_call_end",
        ]
    );
}

#[test]
fn no_two_rows_share_a_chord_shape() {
    // One key press must resolve to at most one action:
    // the handler takes the first match, so a duplicated
    // shape would silently shadow the second row.
    for (i, a) in SHORTCUTS.iter().enumerate() {
        for b in &SHORTCUTS[i + 1..] {
            assert!(
                (a.key, a.command, a.alt, a.shift) != (b.key, b.command, b.alt, b.shift),
                "rows {} and {} share a chord shape",
                a.id,
                b.id
            );
        }
    }
}

#[test]
fn retired_homegrown_chords_stay_out() {
    // Chords this app used to answer that the native set
    // does not carry: plain Ctrl+N for new chat, Ctrl+K
    // for search, Ctrl+, for settings, Ctrl+F in chat,
    // Ctrl+E archive, and the Ctrl+B sidebar toggle.
    for retired in ["Ctrl+N", "Ctrl+K", "Ctrl+,", "Ctrl+F", "Ctrl+E", "Ctrl+B"] {
        assert!(
            !SHORTCUTS.iter().any(|s| s.chord == retired),
            "retired chord {retired} is back in the table"
        );
    }
}

#[test]
fn calls_rows_live_in_the_calls_section() {
    let calls: Vec<&str> =
        SHORTCUTS.iter().filter(|s| s.section == ShortcutSection::Calls).map(|s| s.id).collect();
    assert_eq!(
        calls,
        ["shortcut_call_camera", "shortcut_call_mute", "shortcut_call_hand", "shortcut_call_end"]
    );
}

/// Builds a plain demo-mode app for the handler tests:
/// the demo roster loaded, no live session behind it.
fn handler_app(ctx: &egui::Context) -> App {
    crate::theme::install_fonts(ctx);
    let mut app = App::new(crate::state::Args::from_env(), ctx);
    // App::new may have attempted a real live start against
    // this machine's data dir; the test owns the state from
    // here and wants the plain demo shell.
    app.session.live = None;
    app.session.live_mode = false;
    app.chatlist.chats = core::model::demo_chats();
    app
}

/// Runs one frame whose only input is the Ctrl+Shift+B
/// block chord.
fn press_block_chord(app: &mut App, ctx: &egui::Context) {
    let chord = egui::Modifiers { command: true, ctrl: true, shift: true, ..Default::default() };
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))),
        events: vec![
            egui::Event::ModifiersChanged(chord),
            egui::Event::Key {
                key: egui::Key::B,
                physical_key: Some(egui::Key::B),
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

#[test]
fn block_chord_needs_an_open_conversation() {
    let ctx = egui::Context::default();
    let mut app = handler_app(&ctx);
    let dm = app
        .chatlist
        .chats
        .iter()
        .find(|c| c.kind == core::model::ChatKind::Dm)
        .expect("the demo roster has a DM chat")
        .id;
    app.chatlist.selected_chat = dm;
    // The conversation is closed (the state Escape leaves
    // behind): the chord must not block the contact.
    app.shell.conversation_open = false;
    press_block_chord(&mut app, &ctx);
    assert!(!app.session.blocked_chats.contains(&dm), "no block while the conversation is closed");
    // With the conversation open the same chord blocks.
    app.shell.conversation_open = true;
    press_block_chord(&mut app, &ctx);
    assert!(
        app.session.blocked_chats.contains(&dm),
        "the chord blocks the open conversation's contact"
    );
}

/// The New Group chord fired while another screen is
/// active lands on Chats, where the new-chat panel
/// lives, instead of opening the flow hidden behind
/// that screen.
#[test]
fn new_group_chord_from_calls_lands_on_chats_with_the_flow_open() {
    let ctx = egui::Context::default();
    let mut app = handler_app(&ctx);
    app.shell.screen = crate::state::Screen::Calls;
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
    assert_eq!(app.shell.screen, crate::state::Screen::Chats);
    assert!(app.panels.new_chat.open);
    assert_eq!(app.panels.new_chat.step, crate::state::NewChatStep::GroupParticipants);
}
fn press_chord(app: &mut App, ctx: &egui::Context, key: egui::Key, chord: egui::Modifiers) {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))),
        focused: true,
        events: vec![
            egui::Event::ModifiersChanged(chord),
            egui::Event::Key {
                key,
                physical_key: Some(key),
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

/// Runs one frame whose only input is Escape.
fn press_escape(app: &mut App, ctx: &egui::Context) {
    press_chord(app, ctx, egui::Key::Escape, egui::Modifiers::NONE);
}

#[test]
fn search_chord_from_archived_lands_on_the_plain_list() {
    let ctx = egui::Context::default();
    let mut app = handler_app(&ctx);
    app.shell.screen = crate::state::Screen::Archived;
    app.chatlist.filter = core::filter::ChatFilter::Archived;
    let chord = egui::Modifiers { command: true, ctrl: true, alt: true, ..Default::default() };
    press_chord(&mut app, &ctx, egui::Key::Slash, chord);
    assert_eq!(app.shell.screen, crate::state::Screen::Chats);
    assert_eq!(
        app.chatlist.filter,
        core::filter::ChatFilter::All,
        "no stranded archived-only list under the search pill"
    );
}

#[test]
fn escape_with_search_focused_keeps_the_conversation_open() {
    let ctx = egui::Context::default();
    let mut app = handler_app(&ctx);
    app.shell.screen = crate::state::Screen::Chats;
    app.shell.conversation_open = true;
    app.chatlist.search = "emma".to_owned();
    // Focus the field the way the drawn pill holds it:
    // a frame with the editor present, then the chord.
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))),
        focused: true,
        ..Default::default()
    };
    let mut query = app.chatlist.search.clone();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0));
    let mut out = ctx.run_ui(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("search_focus_test_root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        let resp =
            root.add(egui::TextEdit::singleline(&mut query).id(egui::Id::unique("chat_search")));
        resp.request_focus();
    });
    out.textures_delta.clear();
    assert!(
        ctx.memory(|m| m.has_focus(egui::Id::unique("chat_search"))),
        "the field holds focus before Escape"
    );
    press_chord(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);
    assert!(app.shell.conversation_open, "the search field answers Escape first");
    assert!(app.chatlist.search.is_empty(), "Escape clears the live query");
}

#[test]
fn escape_closes_one_layer_at_a_time() {
    let ctx = egui::Context::default();
    let mut app = handler_app(&ctx);
    app.shell.conversation_open = true;
    // A message menu standing over the conversation
    // answers Escape first: the chat stays open.
    app.conversation.bubble_menu = Some(1);
    press_escape(&mut app, &ctx);
    assert!(app.shell.conversation_open, "the menu layer takes the press");
    app.conversation.bubble_menu = None;
    // A chat-row menu standing over the list does the
    // same, even though it paints outside the
    // conversation pane.
    app.chatlist.row_menu = Some(crate::state::RowMenuState {
        chat_id: 1,
        anchor: egui::Pos2::ZERO,
        opened_frame: 0,
        mute_submenu: false,
    });
    press_escape(&mut app, &ctx);
    assert!(app.shell.conversation_open, "the row menu layer takes the press");
    app.chatlist.row_menu = None;
    // Nothing above the conversation: Escape closes it.
    press_escape(&mut app, &ctx);
    assert!(!app.shell.conversation_open, "the bare conversation closes");
}

#[test]
fn escape_cancels_a_recording_before_closing_the_chat() {
    let ctx = egui::Context::default();
    let mut app = handler_app(&ctx);
    app.shell.conversation_open = true;
    app.media.recorder = Some(crate::recorder::Recorder::for_test(&vec![0; 48_000]));
    // A menu above the conversation still takes the press:
    // the recording survives it.
    app.conversation.bubble_menu = Some(1);
    press_escape(&mut app, &ctx);
    assert!(app.media.recorder.is_some(), "the menu layer takes the press");
    assert!(app.shell.conversation_open);
    app.conversation.bubble_menu = None;
    // The next press cancels the take instead of closing
    // the chat over a hot microphone.
    press_escape(&mut app, &ctx);
    assert!(app.media.recorder.is_none(), "Escape cancels the recording");
    assert!(app.shell.conversation_open, "the chat stays open for the next press");
    press_escape(&mut app, &ctx);
    assert!(!app.shell.conversation_open, "the bare conversation then closes");
}

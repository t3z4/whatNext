use super::*;
use crate::state::Args;

/// A demo-mode app with popup motion off, at the default
/// window size the real binary opens with (1180x760, so the
/// shell is in its two-pane arrangement with the rail).
#[test]
fn ui_panic_budget_contains_three_frames_then_surfaces() {
    assert!(!ui_panic_budget_exhausted(0));
    assert!(!ui_panic_budget_exhausted(2));
    assert!(ui_panic_budget_exhausted(3));
    assert!(ui_panic_budget_exhausted(10));
}

fn shell_app(ctx: &egui::Context) -> (App, backend::DataDirGuard) {
    crate::theme::install_fonts(ctx);
    // The fixture builds against a throwaway data home,
    // never the machine's real profile: the demo
    // constructor keeps App::new from starting a live
    // session at all, and the backend's data-dir
    // override points every data-dir read or write the
    // constructor still makes (settings, crash state)
    // at a temp directory instead of the user's own, on
    // every platform and without mutating the process
    // environment. The fixture holds the data-dir lock
    // for the whole test (the returned guard keeps it
    // until the test ends), so no other fixture can
    // pin the override mid-test and retarget this
    // app's reads.
    let mut guard = backend::acquire_data_dir_lock();
    let temp_home = std::env::temp_dir().join("whatNext-shell-test-home");
    let _ = std::fs::create_dir_all(&temp_home);
    guard.set_home(temp_home.clone());
    backend::set_data_dir_override(Some(temp_home));
    let mut app = App::new(Args::for_test(), ctx);
    app.session.live = None;
    app.session.live_mode = false;
    app.shell.screen = crate::state::Screen::Chats;
    app.shell.account_menu_open = false;
    (app, guard)
}

/// One real frame through the shell's root draw entry
/// (`eframe::App::ui`), with synthetic input.
fn run_frame(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>, time: f64) {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1180.0, 760.0),
        )),
        time: Some(time),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        let mut frame = eframe::Frame::_new_kittest();
        <App as eframe::App>::ui(app, ui, &mut frame);
    });
    out.textures_delta.clear();
}

fn run_empty(app: &mut App, ctx: &egui::Context, frames: usize, time: &mut f64) {
    for _ in 0..frames {
        *time += 0.05;
        run_frame(app, ctx, Vec::new(), *time);
    }
}

/// A full click (move, press in one frame, release in the
/// next) at `at`, the same split the context-menu tests use:
/// egui reports `clicked()` on the release frame.
fn click_at(app: &mut App, ctx: &egui::Context, at: egui::Pos2, time: &mut f64) {
    *time += 0.05;
    run_frame(
        app,
        ctx,
        vec![
            egui::Event::PointerMoved(at),
            egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        *time,
    );
    *time += 0.05;
    run_frame(
        app,
        ctx,
        vec![egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
        *time,
    );
}

/// Clicks the rail avatar for real and returns the avatar
/// position the rail recorded.
fn click_avatar(app: &mut App, ctx: &egui::Context, time: &mut f64) -> egui::Pos2 {
    run_empty(app, ctx, 3, time);
    let avatar = app.shell.profile_anchor.expect("the rail records the avatar centre");
    click_at(app, ctx, avatar, time);
    avatar
}

/// Opens the account menu in the state its remaining door
/// leaves it in: the Settings home's profile header sets
/// the open flag (with the opening frame recorded; here the
/// marker is cleared so the dismissal checks below read
/// the test's clicks, not an opening one).
fn open_account_menu(app: &mut App, ctx: &egui::Context, time: &mut f64) {
    app.shell.account_menu_open = true;
    app.shell.account_menu_open_frame = None;
    run_empty(app, ctx, 2, time);
    assert!(app.shell.account_menu_open, "precondition: the menu is open");
}

/// The rail avatar is the account popup's door (owner's
/// ruling, 6 Dec 2026): the click opens the popup anchored
/// at the rail, and the screen does not change. The
/// profile surface no longer rides through Settings.
#[test]
fn avatar_click_opens_the_account_popup_not_settings() {
    let ctx = egui::Context::default();
    let (mut app, _data_dir_guard) = shell_app(&ctx);
    let mut time = 0.0;
    click_avatar(&mut app, &ctx, &mut time);
    assert!(app.shell.account_menu_open, "the avatar click opens the account popup");
    assert_ne!(app.shell.screen, Screen::Settings, "the avatar click never opens Settings");
    run_empty(&mut app, &ctx, 3, &mut time);
    assert!(app.shell.account_menu_open, "the account popup stays open on later frames");
    assert_ne!(app.shell.screen, Screen::Settings, "Settings never appears");
}

/// A genuine outside click (well away from the anchored
/// popup) still dismisses the account menu.
#[test]
fn outside_click_closes_the_account_menu() {
    let ctx = egui::Context::default();
    let (mut app, _data_dir_guard) = shell_app(&ctx);
    let mut time = 0.0;
    open_account_menu(&mut app, &ctx, &mut time);
    click_at(&mut app, &ctx, egui::pos2(1000.0, 650.0), &mut time);
    assert!(!app.shell.account_menu_open, "an outside click closes the account menu");
}

/// Escape still dismisses the menu.
#[test]
fn escape_closes_the_account_menu() {
    let ctx = egui::Context::default();
    let (mut app, _data_dir_guard) = shell_app(&ctx);
    let mut time = 0.0;
    open_account_menu(&mut app, &ctx, &mut time);
    time += 0.05;
    run_frame(
        &mut app,
        &ctx,
        vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: Some(egui::Key::Escape),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        time,
    );
    assert!(!app.shell.account_menu_open, "Escape closes the account menu");
}

/// On a filtered destination the conversation pane shows
/// the placeholder while the selection is outside the
/// filter: frames run, the selection is never moved, and a
/// member selection takes the conversation back.
#[test]
fn filtered_screen_keeps_a_foreign_selection_untouched() {
    let ctx = egui::Context::default();
    let (mut app, _data_dir_guard) = shell_app(&ctx);
    // The membership assertions below are about the demo
    // dataset (chat 1 a group, chat 5 a channel); the shell
    // fixture's own chat list depends on the machine's data
    // dir, so load the dataset explicitly.
    app.chatlist.chats = core::model::demo_chats();
    app.shell.screen = Screen::Channels;
    app.chatlist.filter = core::filter::ChatFilter::Channels;
    // The shell app starts on chat 1, a group: foreign here.
    assert_eq!(app.chatlist.selected_chat, 1);
    assert!(!app.selection_in_current_filter());
    let mut time = 0.0;
    run_empty(&mut app, &ctx, 3, &mut time);
    assert_eq!(app.chatlist.selected_chat, 1, "the placeholder never moves the selection");
    app.chatlist.selected_chat = 5;
    assert!(app.selection_in_current_filter(), "chat 5 is a channel");
    run_empty(&mut app, &ctx, 3, &mut time);
    assert_eq!(app.chatlist.selected_chat, 5);
}

/// A second avatar click toggles the popup closed: the
/// avatar is a toggle, not a one-way door.
#[test]
fn avatar_click_again_toggles_the_account_popup_closed() {
    let ctx = egui::Context::default();
    let (mut app, _data_dir_guard) = shell_app(&ctx);
    let mut time = 0.0;
    let avatar = click_avatar(&mut app, &ctx, &mut time);
    assert!(app.shell.account_menu_open, "precondition: the popup is open");
    click_at(&mut app, &ctx, avatar, &mut time);
    assert!(!app.shell.account_menu_open, "a second avatar click closes the popup");
}

/// A link the second process left in the inbox drains from
/// the hidden-window pass (`logic`), not only from a visible
/// frame: the file is gone after one logic call. The file
/// assertion is the load-bearing one: a parallel shell
/// test's frame could consume the file first, which still
/// leaves it gone.
#[test]
fn logic_drains_a_forwarded_link_while_hidden() {
    let ctx = egui::Context::default();
    let (mut app, _data_dir_guard) = shell_app(&ctx);
    let home = std::env::temp_dir().join("whatNext-shell-test-home");
    let _ = std::fs::remove_dir_all(crate::deep_link::inbox_dir(&home));
    assert!(crate::deep_link::forward_link(
        &home,
        "whatNext://chat/6281234567890@s.whatsapp.net"
    ));
    let mut frame = eframe::Frame::_new_kittest();
    <App as eframe::App>::logic(&mut app, &ctx, &mut frame);
    assert!(
        crate::deep_link::inbox_dir(&home)
            .read_dir()
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(true),
        "the logic pass consumed the inbox file"
    );
}

/// A parked link retries from the hidden-window pass too:
/// the slot is empty after one logic call, and the demo
/// notice answers the link instead of dropping it.
#[test]
fn logic_retries_the_parked_link() {
    let ctx = egui::Context::default();
    let (mut app, _data_dir_guard) = shell_app(&ctx);
    app.services.pending_link = Some("whatNext://chat/6281234567890@s.whatsapp.net".to_owned());
    let mut frame = eframe::Frame::_new_kittest();
    <App as eframe::App>::logic(&mut app, &ctx, &mut frame);
    assert!(app.services.pending_link.is_none(), "the logic pass took the parked link");
    assert!(app.shell.notice.is_some(), "the link is answered, not dropped");
}

/// The inbox watcher wakes the app for a forwarded link:
/// with the watcher registered on a settled context, a
/// link written into the data dir's inbox requests a
/// repaint without any frame running, which is what lets
/// the hidden-window pass take it. The context is settled
/// first (egui's own initial repaint requests run out), so
/// the flag afterwards can only come from the watcher. The
/// registration is re-pinned each round: another test's
/// `App::new` may have refreshed the watcher to its own
/// context.
#[test]
fn inbox_watcher_wakes_the_app_for_a_forwarded_link() {
    let ctx = egui::Context::default();
    for _ in 0..10 {
        if !ctx.has_requested_repaint() {
            break;
        }
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
    }
    assert!(!ctx.has_requested_repaint(), "the settled context starts quiet");
    let mut woken = false;
    for _ in 0..20 {
        crate::deep_link::start_inbox_watcher(&ctx);
        let home = backend::data_dir();
        if !crate::deep_link::inbox_has_files(&home) {
            let _ = crate::deep_link::forward_link(
                &home,
                "whatNext://chat/6281234567890@s.whatsapp.net",
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
        if ctx.has_requested_repaint() {
            woken = true;
            break;
        }
    }
    crate::deep_link::discard_link_inbox(&backend::data_dir());
    assert!(woken, "the watcher wakes the app for a forwarded link");
}

/// The hidden-window pass and the visible pass share one
/// frame's inbox budget: logic drains eight files, the
/// visible pass in the same frame takes nothing more, and
/// the next frame's logic pass takes the rest, so a
/// visible window never processes sixteen files per frame.
/// The data-dir override is process-wide and last-wins, so
/// a try redirected by a parallel fixture is retried with
/// the override re-pinned, never trusted.
#[test]
fn logic_and_ui_share_one_inbox_budget_per_frame() {
    let ctx = egui::Context::default();
    let (mut app, _data_dir_guard) = shell_app(&ctx);
    let home = std::env::temp_dir().join("whatNext-shell-budget-test-home");
    let _ = std::fs::create_dir_all(&home);
    let count = |home: &std::path::Path| {
        std::fs::read_dir(crate::deep_link::inbox_dir(home))
            .map(|entries| entries.count())
            .unwrap_or(0)
    };
    let mut time = 0.0;
    let mut held = false;
    for _ in 0..10 {
        backend::set_data_dir_override(Some(home.clone()));
        let inbox = crate::deep_link::inbox_dir(&home);
        let _ = std::fs::remove_dir_all(&inbox);
        std::fs::create_dir_all(&inbox).expect("inbox dir");
        for i in 0..12 {
            std::fs::write(
                inbox.join(format!("link-{i:02}.link")),
                "whatNext://chat/6281234567890@s.whatsapp.net",
            )
            .expect("write a link file");
        }
        let mut frame = eframe::Frame::_new_kittest();
        <App as eframe::App>::logic(&mut app, &ctx, &mut frame);
        if count(&home) != 4 {
            continue;
        }
        run_frame(&mut app, &ctx, Vec::new(), time);
        time += 0.05;
        if count(&home) != 4 {
            continue;
        }
        <App as eframe::App>::logic(&mut app, &ctx, &mut frame);
        if count(&home) != 0 {
            continue;
        }
        held = true;
        break;
    }
    assert!(held, "the frame budget is shared between logic and ui within ten tries");
    let _ = std::fs::remove_dir_all(crate::deep_link::inbox_dir(&home));
}

/// One real frame through the shell's root draw entry,
/// keeping the painted shapes instead of discarding
/// them, so a test can prove a modal actually painted.
fn run_frame_shapes(
    app: &mut App,
    ctx: &egui::Context,
    time: f64,
) -> Vec<egui::epaint::ClippedShape> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1180.0, 760.0),
        )),
        time: Some(time),
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        let mut frame = eframe::Frame::_new_kittest();
        <App as eframe::App>::ui(app, ui, &mut frame);
    });
    out.textures_delta.clear();
    out.shapes
}

/// The row-menu Clear chat parks its confirm with no
/// conversation open, so the house modal must paint from
/// the shell's own draw, not from a conversation popup
/// pass: with no chat open the parked confirm still dims
/// the frame and paints its 400 pt card. On the old code
/// the modal lived in draw_conversation_popups, which the
/// placeholder never runs, so no foreground shape
/// appeared at all and the row looked dead.
#[test]
fn parked_clear_chat_confirm_paints_with_no_conversation_open() {
    let ctx = egui::Context::default();
    let (mut app, _guard) = shell_app(&ctx);
    let mut time = 0.0;
    assert!(!app.shell.conversation_open, "precondition: no chat is open");
    app.shell.ui_confirm = Some(crate::state::UiConfirm::ClearChat {
        chat_id: 2,
        name: "Sarah Miller".to_string(),
    });
    let mut shapes = Vec::new();
    for _ in 0..5 {
        time += 0.05;
        shapes = run_frame_shapes(&mut app, &ctx, time);
    }
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1180.0, 760.0));
    // egui 0.37 flattens layers out of the painted shapes,
    // so a shape carries no layer id: the dim is found by
    // its geometry (the whole frame) plus its wash (the
    // modal backdrop is translucent, unlike any opaque
    // panel fill), and the card by its 400 pt width. A
    // frame with a shadow paints as a Shape::Vec holding
    // the shadow plus the fill rect, so the scan recurses
    // into Vec shapes instead of matching top-level Rects
    // only; the shadow rect itself is wider than the card,
    // so it cannot false-match the 400 pt width.
    let mut rects: Vec<(egui::Rect, egui::Color32)> = Vec::new();
    let mut stack: Vec<&egui::Shape> = shapes.iter().map(|s| &s.shape).collect();
    while let Some(shape) = stack.pop() {
        match shape {
            egui::Shape::Rect(r) => rects.push((r.rect, r.fill)),
            egui::Shape::Vec(inner) => stack.extend(inner.iter()),
            _ => {}
        }
    }
    assert!(
        rects.iter().any(|(r, fill)| *r == screen && (100..255).contains(&fill.a())),
        "the parked Clear chat confirm must dim the whole frame with no conversation open"
    );
    assert!(
        rects.iter().any(|(r, _)| {
            (398.0..=402.0).contains(&r.width())
                && (588.0..=592.0).contains(&r.center().x)
        }),
        "the parked Clear chat confirm must paint its centred 400 pt card with no conversation open"
    );
}
#[test]
fn demo_banner_button_stays_inside_the_right_edge() {
    for width in [1440.0, 800.0, 420.0, 320.0] {
        let banner = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(width, 34.0));
        let button = super::demo_banner_button_rect(banner, 110.0);
        assert_eq!(button.right(), width - 12.0, "right inset at {width}");
        assert!(button.left() >= 12.0, "left inset at {width}: {button:?}");
        assert_eq!(button.height(), 26.0);
    }
}

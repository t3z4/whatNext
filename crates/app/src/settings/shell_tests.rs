use super::shell::settings_sync_paused_row;
use super::*;
use crate::state::Args;

#[test]
fn settings_home_has_no_pinned_log_out_row() {
    // the native S4 row list carries no Log out
    // row, so the red 52pt row pinned to the panel bottom
    // is gone: the panel paints its rows and no "Log out"
    // text anywhere. On the old code the row painted, so
    // this fails there. Log out itself stays reachable
    // from the account menu.
    let ctx = egui::Context::default();
    let mut args = Args::from_env();
    args.live = false;
    let mut app = App::new(args, &ctx);
    let t = app.tokens();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(440.0, 800.0));
    let mut out =
        ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    egui::Vec2::new(440.0, 800.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| app.settings_panel_body(ui, t),
                );
            });
        });
    out.textures_delta.clear();
    let paints = |needle: &str| {
        out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => text.galley.job.text.contains(needle),
            _ => false,
        })
    };
    assert!(paints("Profile"), "the settings panel renders");
    assert!(!paints("Log out"), "the pinned Log out row is gone");
}

#[test]
fn privacy_page_paints_one_native_header() {
    // The Privacy page carries its own native header
    // (back arrow plus "Privacy"), the Chats and
    // Notifications anatomy. The shell must not stack its
    // shared "Privacy & Security" header over it: on the
    // old code both titles painted, one under the other.
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::for_test(), &ctx);
    app.session.live = None;
    app.session.live_mode = false;
    app.settings.settings_tab.tab = "Privacy & Security";
    app.shell.settings_dest_open = true;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1440.0, 900.0));
    let mut out =
        ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
            app.draw_settings(ui);
        });
    out.textures_delta.clear();
    let paints_exact = |needle: &str| {
        out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => text.galley.job.text == needle,
            _ => false,
        })
    };
    assert!(paints_exact("Privacy"), "the native Privacy title paints");
    assert!(
        !paints_exact("Privacy & Security"),
        "the shared shell header does not stack over the page"
    );
    assert!(paints_exact("Who can see my personal information"), "the page body paints");
}

#[test]
fn sync_paused_row_paints_the_warning_lines() {
    // The native conditional row: yellow triangle plus
    // the two lines. On the old code no such row existed
    // and a paused sync was invisible on this surface.
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut args = Args::for_test();
    args.live = false;
    let app = App::new(args, &ctx);
    let t = app.tokens();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(440.0, 200.0));
    let mut out =
        ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                settings_sync_paused_row(ui, t);
            });
        });
    out.textures_delta.clear();
    let paints = |needle: &str| {
        out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => text.galley.job.text.contains(needle),
            _ => false,
        })
    };
    assert!(paints("Sync paused"), "the warning title paints");
    assert!(paints("not finished syncing"), "the warning line paints");
}
#[test]
fn settings_back_returns_to_the_parent_page() {
    // Owner, 9 Dec 2026: back from Custom Theme
    // returned to the settings home instead of
    // Advanced. The drill stack pops each parent in
    // order, and only the last back closes to home.
    let ctx = egui::Context::default();
    let mut app = App::new(Args::for_test(), &ctx);
    // Panel pick: Advanced from home, no parent.
    app.settings.settings_tab.parents.clear();
    app.settings.settings_tab.tab = "Advanced";
    app.shell.settings_dest_open = true;
    app.shell.settings_page_open = true;
    app.open_settings_page("Custom Theme");
    assert_eq!(app.settings.settings_tab.tab, "Custom Theme");
    app.settings_back();
    assert_eq!(app.settings.settings_tab.tab, "Advanced", "back lands on the parent");
    assert!(app.shell.settings_dest_open, "the parent page stays open");
    app.settings_back();
    assert!(!app.shell.settings_dest_open, "the last back closes to home");
    assert!(!app.shell.settings_page_open);
    // A chain pops in reverse drill order:
    // Privacy -> Advanced -> Custom Theme.
    app.settings.settings_tab.tab = "Privacy & Security";
    app.shell.settings_dest_open = true;
    app.shell.settings_page_open = true;
    app.open_settings_page("Advanced");
    app.open_settings_page("Custom Theme");
    app.settings_back();
    assert_eq!(app.settings.settings_tab.tab, "Advanced");
    app.settings_back();
    assert_eq!(app.settings.settings_tab.tab, "Privacy & Security");
    app.settings_back();
    assert!(!app.shell.settings_dest_open);
    // Drilling to the page already showing pushes
    // no parent, so back still closes to home.
    app.settings.settings_tab.tab = "Advanced";
    app.shell.settings_dest_open = true;
    app.open_settings_page("Advanced");
    assert!(app.settings.settings_tab.parents.is_empty());
}

#[test]
fn save_failed_text_names_the_error() {
    let text = super::shell::settings_save_failed_text("disk full");
    assert!(text.contains("disk full"), "{text}");
    assert!(!text.contains("{error}"), "the placeholder is filled: {text}");
}

#[test]
fn open_setting_for_shortcuts_opens_only_the_dialog() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::from_env(), &ctx);
    app.session.live = None;
    app.session.live_mode = false;
    app.settings.settings_tab.tab = "Chats";
    app.shell.settings_dest_open = false;
    app.shell.settings_page_open = false;
    app.settings.settings_search = "keyboard".to_owned();
    app.open_setting("Shortcuts", "shortcuts.open");
    assert!(app.shell.shortcuts_open);
    assert!(!app.shell.settings_dest_open, "no stale page opens behind the dialog");
    assert!(!app.shell.settings_page_open);
    assert_eq!(app.settings.settings_tab.tab, "Chats");
    assert!(app.settings.settings_search.is_empty());
}

#[test]
fn panel_row_lands_on_the_page_home() {
    let ctx = egui::Context::default();
    let mut app = App::new(Args::for_test(), &ctx);
    // A previous visit wandered into sub-pages.
    app.panels.notify_subpage = Some("groups");
    app.panels.privacy_subpage = Some("last_seen");
    app.panels.help_subpage = Some("github");
    app.panels.settings_blocked_open = true;
    app.panels.block_picker_open = true;
    app.open_settings_panel_tab("Notifications");
    assert_eq!(app.settings.settings_tab.tab, "Notifications");
    assert_eq!(app.panels.notify_subpage, None);
    assert_eq!(app.panels.privacy_subpage, None);
    assert_eq!(app.panels.help_subpage, None);
    assert!(!app.panels.settings_blocked_open);
    assert!(!app.panels.block_picker_open);
    assert!(app.shell.settings_dest_open);
    assert!(app.shell.settings_page_open);
}

#[test]
fn leaving_a_page_clears_its_subpage_for_the_next_visit() {
    // The shared back header sits above the Privacy
    // subpages, so one back step can leave Privacy from
    // inside About; the next Privacy visit must land on
    // the Privacy home, not resurrect About. The same
    // holds for a panel row pick while Help shows a
    // subpage, and for a jump to a Notifications row
    // while a category page is open.
    let ctx = egui::Context::default();
    let mut app = App::new(Args::for_test(), &ctx);
    app.open_settings_panel_tab("Privacy & Security");
    app.panels.privacy_subpage = Some("about");
    app.settings_back();
    assert!(!app.shell.settings_dest_open);
    assert_eq!(app.panels.privacy_subpage, None);
    app.open_settings_panel_tab("Privacy & Security");
    assert_eq!(app.panels.privacy_subpage, None, "the revisit lands on the page home");

    app.open_settings_panel_tab("Help");
    app.panels.help_subpage = Some("whatsapp");
    app.open_settings_panel_tab("Chats");
    assert_eq!(app.panels.help_subpage, None);
    app.open_settings_panel_tab("Help");
    assert_eq!(app.panels.help_subpage, None, "Help reopens at its home");

    app.open_settings_panel_tab("Notifications");
    app.panels.notify_subpage = Some("calls");
    app.open_setting("Notifications", "notifications.preview");
    assert_eq!(app.panels.notify_subpage, None, "the jump lands on the home switches");
    // A jump that names a subpage row still opens it.
    app.open_setting("Privacy & Security", "privacy.lock_code");
    assert_eq!(app.panels.privacy_subpage, Some("app_lock"));
}

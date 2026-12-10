//! Tests for the settings panel (split from mod.rs).
use super::*;
use crate::state::Args;

#[test]
fn nav_and_switch_rows_keep_their_allocated_pitch() {
    // consecutive nav_rows overlapped on the
    // Help index (the project and WhatsApp rows shared
    // 9 px) because the invisible label scope re-advanced
    // the page cursor to the label block's bottom, which
    // is shorter than the row. A row must consume its
    // full allocated height plus the theme's item spacing,
    // so the next row starts exactly one row height and
    // one divider below: no overlap, no compressed pitch.
    // The same shape (allocate, then a scope shorter
    // than the row) lived in switch_row too, so both
    // are pinned here. choice_row had the same shape
    // but is gone: deleted it as dead code
    // (zero callers) before this merge, so no pin for it.
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let t = core::theme::Tokens::dark();
    let mut steps: Vec<f32> = Vec::new();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.allocate_ui_with_layout(
                egui::Vec2::new(720.0, 600.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    let gap = ui.spacing().item_spacing.y;
                    let y0 = ui.cursor().min.y;
                    let h_about = row_height(ui, "About", "0.2.0", 512.0);
                    nav_row(ui, "help.about", t, "About", "0.2.0");
                    steps.push(ui.cursor().min.y - y0 - h_about - gap);
                    divider(ui, t);
                    let y1 = ui.cursor().min.y;
                    let h_wa = row_height(ui, "WhatsApp help", "", 512.0);
                    nav_row(ui, "help.whatsapp", t, "WhatsApp help", "");
                    steps.push(ui.cursor().min.y - y1 - h_wa - gap);
                    steps.push(y1 - (y0 + h_about + gap + SP_2));
                    divider(ui, t);
                    let y2 = ui.cursor().min.y;
                    let h_sw = row_height(ui, "Automatic checks", "", 512.0);
                    let mut on = false;
                    switch_row(ui, "about.auto_check", t, "Automatic checks", "", &mut on);
                    steps.push(ui.cursor().min.y - y2 - h_sw - gap);
                },
            );
        });
    });
    out.textures_delta.clear();
    // Every step is the cursor overshoot past the
    // row's own advance: zero when the row consumes
    // exactly its allocated height plus spacing (the
    // divider step is zero when the divider is exactly
    // SP_2 after the first row). On the old code the
    // nav steps read about -11 and -18: the rows sat
    // that far too high, and consecutive rects
    // overlapped.
    for (i, step) in steps.iter().enumerate() {
        assert!(step.abs() < 0.5, "row step {i} overshoots by {step} px");
    }
}

#[test]
fn switch_label_rect_uses_the_floored_label_width() {
    let narrow = egui::Rect::from_min_max(Pos2::new(44.0, 32.0), Pos2::new(276.0, 112.0));
    let label_w = (narrow.width() - 208.0).max(120.0);
    assert_eq!(switch_label_rect(narrow, label_w).width(), 120.0);
    let wide = egui::Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(680.0, 80.0));
    let label_w = (wide.width() - 208.0).max(120.0);
    assert_eq!(switch_label_rect(wide, label_w).width(), 472.0);
}

#[test]
fn single_control_row_stacks_when_the_control_reaches_the_title() {
    // The About version-check row at the minimum
    // window: title 101.4 + gap 8 + button 134 over a
    // 232 row.
    assert!(single_control_row_stacks(232.0, 101.4, 134.0));
    assert!(!single_control_row_stacks(592.0, 101.4, 134.0));
}

#[test]
fn wrapped_text_stacks_below_the_column_fit() {
    assert!(wrapped_text_stacks(232.0));
    assert!(wrapped_text_stacks(419.0));
    assert!(!wrapped_text_stacks(420.0));
    assert!(!wrapped_text_stacks(592.0));
}

#[test]
fn open_setting_switches_the_page_and_clears_the_search() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::from_env(), &ctx);
    // App::new may have attempted a real live start against
    // this machine's data dir; the test owns the state from
    // here and wants the plain demo shell.
    app.session.live = None;
    app.session.live_mode = false;
    app.settings.settings_search = "gelap".to_owned();
    app.open_setting("Chats", "chats.theme");
    assert_eq!(app.settings.settings_tab.tab, "Chats");
    assert!(app.shell.settings_page_open);
    assert!(app.settings.settings_search.is_empty(), "the search field clears after a jump");
}

#[test]
fn open_setting_for_the_lock_code_opens_the_app_lock_subpage() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::from_env(), &ctx);
    app.session.live = None;
    app.session.live_mode = false;
    // The lock code lives inside the app lock subpage,
    // so the jump has to open it.
    app.open_setting("Privacy & Security", "privacy.lock_code");
    assert_eq!(app.panels.privacy_subpage, Some("app_lock"));
    // A jump to a top-level row clears a stale subpage.
    app.open_setting("Privacy & Security", "privacy.last_seen");
    assert_eq!(app.panels.privacy_subpage, None);
}

#[test]
fn panel_rows_carry_the_native_order_and_real_destinations() {
    // The native panel's rows, in its order: Profile
    // opens the profile editor and Keyboard shortcuts
    // opens the shortcuts dialog (neither is a page, so
    // neither carries a tab), Privacy lands on the
    // Privacy & Security page, then Chats, Notifications
    // and Help and feedback on their pages. There is no
    // Account row: the page it opened was a read-only
    // dead end.
    // No two rows share a tab, so a selected state names
    // exactly one row.
    let ids: Vec<&str> = SETTINGS_PANEL_ROWS.iter().map(|r| r.id).collect();
    assert_eq!(
        ids,
        ["profile", "privacy", "chats", "notifications", "shortcuts", "advanced", "help"]
    );
    let tabs: Vec<Option<&str>> = SETTINGS_PANEL_ROWS.iter().map(|r| r.tab).collect();
    assert_eq!(
        tabs,
        [
            None,
            Some("Privacy & Security"),
            Some("Chats"),
            Some("Notifications"),
            None,
            Some("Advanced"),
            Some("Help"),
        ]
    );
    let mut distinct: Vec<&str> = tabs.iter().flatten().copied().collect();
    distinct.sort_unstable();
    distinct.dedup();
    assert_eq!(distinct.len(), 5, "each destination tab is carried by exactly one row");
    // Every destination is a page the settings shell can
    // actually render.
    for row in SETTINGS_PANEL_ROWS {
        if let Some(tab) = row.tab {
            assert!(panel_items("Settings").contains(&tab), "{} is not a settings page", row.id);
        }
    }
}

#[test]
fn panel_search_filters_rows_by_title_and_subtitle() {
    assert_eq!(panel_rows_for_query("").len(), SETTINGS_PANEL_ROWS.len());
    assert_eq!(panel_rows_for_query("   ").len(), SETTINGS_PANEL_ROWS.len());
    let ids = |q: &str| -> Vec<&str> { panel_rows_for_query(q).iter().map(|r| r.id).collect() };
    // By title.
    assert_eq!(ids("keyboard"), ["shortcuts"]);
    assert_eq!(ids("profile"), ["profile"]);
    // By subtitle only: "blocked" appears in no title.
    assert_eq!(ids("blocked"), ["privacy"]);
    // The Chats subtitle no longer promises wallpaper:
    // the native Chat page carries no wallpaper row, so
    // the subtitle names what the page really holds.
    assert!(ids("wallpaper").is_empty());
    // Every token must match, and matching ignores case.
    assert_eq!(ids("Help Center"), ["help"]);
    assert!(ids("profile zzznomatch").is_empty());
    // No second level: a row inside a page (the theme
    // row, the spell-check row) surfaces no result of
    // its own; only panel rows can match, through their
    // own title or subtitle.
    assert_eq!(ids("theme"), ["chats"], "only the Chats panel row matches its subtitle");
    assert!(ids("spell check").is_empty(), "page rows are not indexed");
    assert!(ids("wallpaper").is_empty());
}

#[test]
fn version_label_is_the_release_version_only() {
    // No build code folded into the patch slot, no hash:
    // the label is exactly the workspace version the
    // updater compares against.
    assert_eq!(version_label(), env!("CARGO_PKG_VERSION"));
}

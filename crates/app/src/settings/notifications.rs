//! The Notifications settings page, sliced to the native
//! WhatsApp anatomy: the four category rows (Messages,
//! Groups, Status, Calls) with their icons, state sublines
//! and chevrons drilling into per-category pages, then the
//! preview, notification-sound and outgoing-sound
//! switches,
//! the test-notification row and the permission footnote.
//! Every control is wired: the category toggles gate the
//! OS popups in `crate::notify`, preview controls the popup
//! body text, the outgoing sound plays on MessageSent, and
//! the test button fires a real desktop notification. Tray
//! residence is this app's own desktop behaviour, not a
//! WhatsApp notification setting, so its one switch lives
//! with the other app-level switches on the About page and
//! is not duplicated here under a second name.

use super::*;
use crate::icons::Icon;
use crate::tokens;

impl App {
    pub(crate) fn page_notifications(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        let sub = self.panels.notify_subpage;
        let (key, depth) = match sub {
            Some(name) => (crate::shell::panel_key_str(name), 1),
            None => (0, 0),
        };
        self.with_subpanel_slide(ui, key, depth, |this, ui| {
            if let Some(sub) = sub {
                this.notify_category_page(ui, t, sub);
            } else {
                this.notifications_home(ui, t);
            }
        });
        self.persist_notify_toggles();
    }

    /// Persist-on-change for every notification toggle,
    /// whichever page flipped it.
    fn persist_notify_toggles(&mut self) {
        let snapshot = (
            self.settings.notify_messages,
            self.settings.notify_groups,
            self.settings.notify_status,
            self.settings.notify_calls,
            self.settings.notify_sound,
            self.settings.notify_outgoing_sound,
            self.settings.notify_preview,
        );
        if self.settings.notify_snapshot != Some(snapshot) {
            self.settings.notify_snapshot = Some(snapshot);
            self.persist_settings_or_notice();
        }
    }

    fn state_word(on: bool) -> String {
        if on {
            crate::i18n::t("notifications.on")
        } else {
            crate::i18n::t("notifications.off")
        }
    }

    /// The Notifications row list: category rows, divider,
    /// the two switches, the test row, the footnote.
    fn notifications_home(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        self.notifications_header(ui, t);
        let open = self.notifications_categories(ui, t);
        self.notifications_switches(ui, t);
        if let Some(sub) = open {
            self.panels.notify_subpage = Some(sub);
        }
    }

    fn notifications_header(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        ui.horizontal(|ui| {
            if crate::widgets::icon_button(
                ui,
                t,
                Icon::ArrowBack,
                32.0,
                &crate::i18n::t("common.back"),
                None,
            )
            .clicked()
            {
                self.settings_back();
            }
            ui.add_space(SP_1);
            ui.label(
                RichText::new(crate::i18n::t("settings.notifications"))
                    .font(crate::theme::semibold(crate::theme::TEXT_HEADING)),
            );
        });
        ui.add_space(SP_4);
    }

    fn notifications_categories(
        &mut self,
        ui: &mut egui::Ui,
        t: core::theme::Tokens,
    ) -> Option<&'static str> {
        let categories: [(&'static str, Icon, String, bool); 4] = [
            (
                "messages",
                Icon::Chat,
                crate::i18n::t("notifications.messages_row"),
                self.settings.notify_messages,
            ),
            (
                "groups",
                Icon::Group,
                crate::i18n::t("notifications.groups_row"),
                self.settings.notify_groups,
            ),
            (
                "status",
                Icon::Status,
                crate::i18n::t("notifications.status_row"),
                self.settings.notify_status,
            ),
            (
                "calls",
                Icon::Phone,
                crate::i18n::t("notifications.calls_row"),
                self.settings.notify_calls,
            ),
        ];
        let mut open: Option<&'static str> = None;
        for (key, icon, title, on) in categories {
            if notify_category_row(ui, t, key, icon, &title, &Self::state_word(on)) {
                open = Some(key);
            }
        }
        ui.add_space(SP_2);
        crate::widgets::soft_separator(ui, t);
        ui.add_space(SP_2);
        open
    }

    fn notifications_switches(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        let mut v = self.settings.notify_preview;
        switch_row_with(
            ui,
            t,
            &crate::i18n::t("notifications.preview"),
            &crate::i18n::t("notifications.preview_caption"),
            &mut v,
        );
        self.settings.notify_preview = v;
        divider(ui, t);
        // The sound gate is one global switch in
        // crate::notify, so it lives here once: shown on
        // every category page it read as a per-category
        // choice, and flipping it under Messages silently
        // changed Groups, Status and Calls too.
        let mut v = self.settings.notify_sound;
        switch_row_with(
            ui,
            t,
            &crate::i18n::t("notifications.sound"),
            &crate::i18n::t("notifications.sound_caption"),
            &mut v,
        );
        self.settings.notify_sound = v;
        divider(ui, t);
        let mut v = self.settings.notify_outgoing_sound;
        switch_row_with(
            ui,
            t,
            &crate::i18n::t("notifications.outgoing_sound"),
            &crate::i18n::t("notifications.outgoing_sound_caption"),
            &mut v,
        );
        self.settings.notify_outgoing_sound = v;
        divider(ui, t);
        // The test row stacks its button under the label
        // when the two would meet, the About page's rule
        // for a wide control beside a long title.
        let mut send_test = false;
        let title = crate::i18n::t("notifications.test");
        let title_w = ui.fonts_mut(|f| {
            f.layout_no_wrap(title.clone(), FontId::proportional(16.0), egui::Color32::WHITE)
                .size()
                .x
        });
        let button_w = crate::widgets::button_width(ui, &crate::i18n::t("notifications.test_send"));
        let control = |ui: &mut egui::Ui| {
            if crate::widgets::button(
                ui,
                t,
                &crate::i18n::t("notifications.test_send"),
                crate::widgets::Btn::Quiet,
            )
            .clicked()
            {
                send_test = true;
            }
        };
        if super::single_control_row_stacks(ui.available_width(), title_w, button_w) {
            super::row_stacked(ui, t, &title, "", control);
        } else {
            row_with(ui, t, &title, "", control);
        }
        if send_test {
            crate::notify::fire_os_notification(
                "whatNext".to_owned(),
                crate::i18n::t("notifications.test_body"),
                self.settings.notify_sound,
            );
        }
        ui.add_space(SP_4);
        ui.label(
            RichText::new(crate::i18n::t("notifications.permission_note"))
                .size(tokens::settings::META_SIZE)
                .color(rgb(t.text_secondary)),
        );
    }

    /// One category's page: back arrow, title, the category
    /// switch and its caption. The switch is the same state
    /// the row subline reads; the sound gate is global and
    /// stays on the home page, not repeated here.
    fn notify_category_page(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens, sub: &str) {
        let (title, caption) = match sub {
            "messages" => (
                crate::i18n::t("notifications.messages_row"),
                crate::i18n::t("notifications.messages_caption"),
            ),
            "groups" => (
                crate::i18n::t("notifications.groups_row"),
                crate::i18n::t("notifications.groups_caption"),
            ),
            "status" => (
                crate::i18n::t("notifications.status_row"),
                crate::i18n::t("notifications.status_caption"),
            ),
            "calls" => (
                crate::i18n::t("notifications.calls_row"),
                crate::i18n::t("notifications.calls_caption"),
            ),
            _ => {
                self.panels.notify_subpage = None;
                return;
            }
        };
        ui.horizontal(|ui| {
            if crate::widgets::icon_button(
                ui,
                t,
                Icon::ArrowBack,
                32.0,
                &crate::i18n::t("common.back"),
                None,
            )
            .clicked()
            {
                self.panels.notify_subpage = None;
            }
            ui.add_space(SP_1);
            ui.label(RichText::new(title).font(crate::theme::semibold(crate::theme::TEXT_HEADING)));
        });
        ui.add_space(SP_4);
        let mut v = match sub {
            "messages" => self.settings.notify_messages,
            "groups" => self.settings.notify_groups,
            "status" => self.settings.notify_status,
            _ => self.settings.notify_calls,
        };
        switch_row_with(ui, t, &crate::i18n::t("notifications.show"), &caption, &mut v);
        match sub {
            "messages" => self.settings.notify_messages = v,
            "groups" => self.settings.notify_groups = v,
            "status" => self.settings.notify_status = v,
            _ => self.settings.notify_calls = v,
        }
    }

    /// Applies an autostart flip: writes the OS entry first and
    /// persists the setting only on success, so the stored value
    /// never claims autostart is on when the OS entry was not
    /// written. A failed save rolls the OS entry back to the
    /// previous value and leaves the switch showing it: the
    /// stored value still says the previous value, so without
    /// the rollback the next launch would recreate the entry
    /// the user just turned off. If the rollback itself fails,
    /// the switch keeps the flipped value, which is the state
    /// the OS entry is actually in, and the notice says the
    /// entry could not be restored. On failure the error
    /// surfaces as a notice.
    pub(crate) fn apply_autostart(&mut self, v: bool) {
        let previous = self.services.autostart;
        if let Err(error) = crate::autostart::sync_autostart(v) {
            self.shell.notice = Some(Notice::error(crate::i18n::tf(
                "notifications.autostart_change_failed",
                "error",
                &error.to_string(),
            )));
            return;
        }
        self.services.autostart = v;
        if let Err(error) = self.persist_settings() {
            // The save failed, so the stored value still says
            // `previous`: roll the OS entry back to match.
            match crate::autostart::sync_autostart(previous) {
                Ok(()) => {
                    self.services.autostart = previous;
                    self.shell.notice = Some(Notice::error(crate::i18n::tf(
                        "notifications.autostart_save_failed",
                        "error",
                        &error.to_string(),
                    )));
                }
                Err(rollback_error) => {
                    // The OS entry still holds the flipped
                    // value: the switch keeps showing it, and
                    // the notice reports both failures instead
                    // of claiming the restore landed.
                    self.shell.notice = Some(Notice::error(
                        crate::i18n::tf(
                            "notifications.autostart_save_failed_unrestored",
                            "error",
                            &error.to_string(),
                        )
                        .replace("{rollback_error}", &rollback_error.to_string()),
                    ));
                }
            }
        }
    }
}

/// One notification category row: leading icon, title over
/// the state subline, chevron at the right edge. The whole
/// row drills into the category page.
fn notify_category_row(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    id: &str,
    icon: Icon,
    title: &str,
    state: &str,
) -> bool {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 56.0), Sense::click());
    // Keyboard focus answers with the same wash as hover,
    // so tabbing through the categories is visible.
    let hov = crate::anim::hover_factor(
        ui,
        ("notify_category", id),
        response.hovered() || response.has_focus(),
    );
    if hov > 0.001 {
        let fill = core::theme::mix(t.bg_panel, t.bg_search, hov);
        ui.painter().rect_filled(rect, crate::theme::RADIUS_MICRO, rgb(fill));
    }
    let cy = rect.center().y;
    crate::icons::draw(
        ui.painter(),
        icon,
        Pos2::new(rect.left() + 12.0, cy),
        24.0,
        rgb(t.text_secondary),
        rgb(t.bg_panel),
    );
    // Both lines ellipsize inside the space left of the
    // chevron: a long localized title must not paint under
    // it on a narrow panel.
    let budget = (rect.right() - 28.0 - (rect.left() + 44.0)).max(0.0);
    let shown_title =
        crate::widgets::ellipsize(ui, title, FontId::proportional(tokens::TEXT_BODY), budget);
    ui.painter().text(
        Pos2::new(rect.left() + 44.0, cy - 11.0),
        egui::Align2::LEFT_CENTER,
        shown_title,
        FontId::proportional(tokens::TEXT_BODY),
        rgb(t.text_primary),
    );
    let shown_state =
        crate::widgets::ellipsize(ui, state, FontId::proportional(tokens::TEXT_BODY2), budget);
    ui.painter().text(
        Pos2::new(rect.left() + 44.0, cy + 12.0),
        egui::Align2::LEFT_CENTER,
        shown_state,
        FontId::proportional(tokens::TEXT_BODY2),
        rgb(t.text_secondary),
    );
    crate::icons::draw(
        ui.painter(),
        Icon::ChevronRight,
        Pos2::new(rect.right() - 14.0, cy),
        crate::icons::SIZE_TAB,
        rgb(t.text_secondary),
        rgb(t.bg_panel),
    );
    let label = format!("{title}, {state}");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{App, Args};

    /// Restores an environment variable on drop, so a test that
    /// redirects a home directory cannot leak the redirection
    /// into another test on a panic.
    #[cfg(target_os = "linux")]
    struct EnvGuard {
        key: &'static str,
        previous: Option<String>,
    }

    #[cfg(target_os = "linux")]
    impl EnvGuard {
        fn set(key: &'static str, value: &str) -> Self {
            let previous = std::env::var(key).ok();
            std::env::set_var(key, value);
            Self { key, previous }
        }
    }

    #[cfg(target_os = "linux")]
    impl Drop for EnvGuard {
        fn drop(&mut self) {
            match &self.previous {
                Some(value) => std::env::set_var(self.key, value),
                None => std::env::remove_var(self.key),
            }
        }
    }

    /// Serializes the tests that redirect `XDG_CONFIG_HOME`:
    /// the variable is process-wide, so two tests pointing it
    /// at different homes (one of them also chmodding its
    /// autostart directory read-only) must not run at the same
    /// time, or one test's sync lands in the other's home.
    #[cfg(target_os = "linux")]
    static AUTOSTART_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// A flip whose save fails rolls the OS entry back: the
    /// switch stays off, the failure surfaces as a notice, and
    /// no autostart entry survives. The same flip with a working
    /// save turns the entry on and records it. Linux only: the
    /// entry path asserted here is the XDG `.desktop` file;
    /// macOS and Windows write their native login entry under
    /// the real home, which this test must not touch.
    #[cfg(target_os = "linux")]
    #[test]
    fn failed_save_rolls_the_autostart_flip_back() {
        let _env_lock = AUTOSTART_ENV_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        // This test pins the process-wide data-dir override
        // below; hold the data-dir lock for the whole test so
        // no parallel fixture can retarget the pin mid-flip.
        // The retry loop below then only guards the save
        // itself, not the pin.
        let _data_dir_guard = backend::acquire_data_dir_lock();
        // The autostart entry lives under the XDG config home:
        // point it at a throwaway dir, never the real home.
        let config_home = std::env::temp_dir()
            .join(format!("whatNext-autostart-notifications-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&config_home);
        let _guard = EnvGuard::set("XDG_CONFIG_HOME", &config_home.to_string_lossy());
        // The settings save goes to the same throwaway home the
        // shell fixture uses, so every test's data-dir override
        // agrees on one path.
        let temp_home = std::env::temp_dir().join("whatNext-shell-test-home");
        let _ = std::fs::create_dir_all(&temp_home);
        backend::set_data_dir_override(Some(temp_home.clone()));
        let settings_path = temp_home.join("settings.json");
        let _ = std::fs::remove_file(&settings_path);
        let _ = std::fs::remove_dir_all(&settings_path);
        let mut app = App::new(Args::for_test(), &ctx);
        // Normalize the starting state: a settings document a
        // parallel test left behind could have seeded the switch
        // on, and this test owns the flip from off.
        app.services.autostart = false;
        let _ = crate::autostart::sync_autostart(false);
        let entry = config_home.join("autostart").join("whatNext.desktop");
        // Block the save: the flip must roll back. The data-dir
        // override is process-wide and last-wins, so a parallel
        // fixture can redirect the save into another home
        // mid-flip and the flip would land: a flip that lands
        // despite the block is undone and retried with the
        // override re-pinned, never trusted.
        std::fs::create_dir(&settings_path).expect("block settings.json with a directory");
        let mut held = false;
        for _ in 0..10 {
            backend::set_data_dir_override(Some(temp_home.clone()));
            app.apply_autostart(true);
            if !app.services.autostart {
                held = true;
                break;
            }
            let _ = crate::autostart::sync_autostart(false);
            app.services.autostart = false;
            app.shell.notice = None;
        }
        assert!(held, "the settings block held the save within ten tries");
        assert!(!app.services.autostart, "a failed save leaves the switch off");
        assert!(app.shell.notice.is_some(), "a failed save reports its error");
        assert!(!entry.exists(), "a failed save leaves no autostart entry behind");
        // Unblocked, the same flip lands on disk and in the OS.
        std::fs::remove_dir(&settings_path).expect("unblock settings.json");
        app.shell.notice = None;
        backend::set_data_dir_override(Some(temp_home.clone()));
        app.apply_autostart(true);
        assert!(app.services.autostart, "a saved flip turns the switch on");
        assert!(entry.exists(), "a saved flip writes the autostart entry");
        assert!(app.shell.notice.is_none(), "a saved flip reports no error");
        let _ = std::fs::remove_dir_all(&config_home);
        let _ = std::fs::remove_file(&settings_path);
    }

    /// A rollback that fails leaves the switch in step with the
    /// OS entry: the entry file already exists, the autostart
    /// directory is read-only, and the save is blocked. Writing
    /// the existing entry file needs no directory write, so the
    /// flip lands; removing it for the rollback does, so the
    /// rollback fails. The switch keeps the flipped value (the
    /// entry's real state), and the notice says the entry could
    /// not be restored. Linux only, for the same reason as the
    /// rollback test above.
    #[cfg(target_os = "linux")]
    #[test]
    fn failed_rollback_leaves_the_switch_with_the_os_entry() {
        use std::os::unix::fs::PermissionsExt;
        let _env_lock = AUTOSTART_ENV_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        // This test pins the process-wide data-dir override
        // below; hold the data-dir lock for the whole test so
        // no parallel fixture can retarget the pin mid-flip.
        let _data_dir_guard = backend::acquire_data_dir_lock();
        let config_home = std::env::temp_dir()
            .join(format!("whatNext-autostart-rollback-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&config_home);
        let _guard = EnvGuard::set("XDG_CONFIG_HOME", &config_home.to_string_lossy());
        let temp_home = std::env::temp_dir().join("whatNext-rollback-test-home");
        let _ = std::fs::create_dir_all(&temp_home);
        let settings_path = temp_home.join("settings.json");
        let _ = std::fs::remove_file(&settings_path);
        let _ = std::fs::remove_dir_all(&settings_path);
        let mut app = App::new(Args::for_test(), &ctx);
        let autostart_dir = config_home.join("autostart");
        let entry = autostart_dir.join("whatNext.desktop");
        std::fs::create_dir(&settings_path).expect("block settings.json with a directory");
        // The data-dir override is process-wide and last-wins,
        // so a try redirected by a parallel fixture is retried
        // with the override re-pinned, never trusted.
        let mut held = false;
        let mut notice_text = String::new();
        for _ in 0..10 {
            backend::set_data_dir_override(Some(temp_home.clone()));
            std::fs::create_dir_all(&autostart_dir).expect("autostart dir");
            // Seed the exact entry the flip would write, so the
            // flip itself is a compare-first no-op in the
            // read-only directory and only the rollback removal
            // needs the directory write that fails.
            let seeded = crate::autostart::linux_autostart_entry(
                &std::env::current_exe().expect("current exe"),
            );
            std::fs::write(&entry, seeded).expect("seed the current entry");
            std::fs::set_permissions(&autostart_dir, std::fs::Permissions::from_mode(0o555))
                .expect("make the autostart dir read-only");
            app.services.autostart = false;
            app.shell.notice = None;
            app.apply_autostart(true);
            std::fs::set_permissions(&autostart_dir, std::fs::Permissions::from_mode(0o755))
                .expect("restore the autostart dir");
            if app.services.autostart
                && entry.exists()
                && app
                    .shell
                    .notice
                    .as_ref()
                    .is_some_and(|notice| notice.text.contains("could not be restored"))
            {
                notice_text =
                    app.shell.notice.as_ref().map(|notice| notice.text.clone()).unwrap_or_default();
                held = true;
                break;
            }
        }
        assert!(held, "the rollback failure held within ten tries");
        assert!(app.services.autostart, "the switch matches the entry that is still there");
        assert!(entry.exists(), "the entry stays when the rollback fails");
        assert!(
            notice_text.contains("could not be restored"),
            "the notice reports the failed restore: {notice_text}"
        );
        let _ = std::fs::remove_dir_all(&config_home);
        let _ = std::fs::remove_dir_all(&settings_path);
        let _ = std::fs::remove_file(&settings_path);
    }

    #[test]
    fn sound_switch_lives_once_on_the_home_page() {
        // The sound gate is global, so its switch renders
        // exactly once (the home page), never once per
        // category page where it read as per-category.
        let src = include_str!("notifications.rs");
        assert_eq!(src.matches(concat!("notifications", ".sound\"")).count(), 1);
        let en = include_str!("../../locales/settings.toml");
        let id = include_str!("../../locales/id/settings.toml");
        assert!(en.contains("\"notifications.sound_caption\""));
        assert!(id.contains("\"notifications.sound_caption\""));
    }

    /// A failed settings save returns its error at the shared
    /// boundary: callers that ignore the return still leave the
    /// logged diagnostic `persist_settings` emits, and the
    /// error itself is what the autostart rollback keys on.
    #[test]
    fn persist_settings_returns_the_save_error() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        // This test pins the process-wide data-dir override
        // below; hold the data-dir lock for the whole test so
        // no parallel fixture can retarget the pin mid-save.
        let _data_dir_guard = backend::acquire_data_dir_lock();
        let temp_home = std::env::temp_dir().join("whatNext-persist-test-home");
        let _ = std::fs::create_dir_all(&temp_home);
        let settings_path = temp_home.join("settings.json");
        let _ = std::fs::remove_file(&settings_path);
        let _ = std::fs::remove_dir_all(&settings_path);
        let app = App::new(Args::for_test(), &ctx);
        std::fs::create_dir(&settings_path).expect("block settings.json with a directory");
        // The data-dir override is process-wide and last-wins:
        // a try whose save landed in another home is retried
        // with the override re-pinned, never trusted.
        let mut held = false;
        for _ in 0..10 {
            backend::set_data_dir_override(Some(temp_home.clone()));
            if app.persist_settings().is_err() {
                held = true;
                break;
            }
        }
        assert!(held, "the blocked save returned its error within ten tries");
        let _ = std::fs::remove_dir_all(&settings_path);
    }

    #[test]
    fn notifications_page_carries_no_tray_switch() {
        // Tray residence is app-level desktop behaviour:
        // its one switch lives on the About page. This
        // WhatsApp surface must not grow a second switch
        // for the same value under another name.
        let src = include_str!("notifications.rs");
        assert!(
            !src.contains(concat!("background", "_sync")),
            "no background-sync row on the notifications page"
        );
        assert!(
            !src.contains(concat!("apply_tray", "_residence")),
            "the tray flip is not wired from this page"
        );
    }
}

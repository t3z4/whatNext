//! The theme chooser dialog: the native client's only
//! theme surface. There is no Appearance page (the native
//! Settings panel has no such destination): the theme
//! choice is the single Theme row inside Chat settings,
//! and this dialog is what that row opens. The font-size
//! and motion preferences have no native settings
//! counterpart, so their controls are gone too, and the
//! in-app render zoom itself is gone with them: zoom
//! belongs to the OS. The chat doodle switch lives on the
//! Chat settings page, with the theme row family.

use super::*;

/// The theme dialog's card width at a window width: the
/// reference 320 where the window offers it, shrinking
/// with a 16 px margin each side below that, so at the
/// minimum window the card and its shadow stay inside
/// the window instead of touching both edges.
fn theme_dialog_width(window_w: f32) -> f32 {
    (window_w - 32.0).clamp(240.0, 320.0)
}

impl App {
    /// Opens the theme chooser dialog with the current
    /// choice staged. The native client offers this choice
    /// as a popup dialog (title, radios, Cancel and OK),
    /// never as a page, from the Chats panel's theme rows.
    pub(crate) fn open_theme_dialog(&mut self) {
        self.shell.theme_dialog_pick = self.shell.theme_choice;
        self.shell.theme_dialog_open = true;
    }

    /// Commits the dialog's staged pick through the same
    /// store path the choice has always used, and closes
    /// the dialog.
    fn commit_theme_dialog(&mut self, ctx: &egui::Context) {
        let pick = self.shell.theme_dialog_pick;
        self.shell.theme_dialog_open = false;
        if pick != self.shell.theme_choice {
            self.shell.theme_choice = pick;
            self.apply_theme_choice(ctx);
            self.persist_settings_or_notice();
        }
    }

    /// The theme chooser dialog: a centered card over the
    /// shared tinted backdrop, on the one centered-dialog
    /// shell (dialog radius, modal shadow, 24 pt padding)
    /// every generic dialog wears, the title, one radio per
    /// theme in the native order (Light, Dark, System
    /// default), and the shared action row, Cancel as the
    /// quiet outline and OK as the accent filled pill. The
    /// card rises the modal family's last stretch on the
    /// same spring that fades the backdrop. The radios only
    /// stage the pick; OK commits it, and Cancel, Escape
    /// and a click on the backdrop discard it.
    pub(crate) fn draw_theme_dialog(&mut self, ctx: &egui::Context) {
        let t = self.shell.tokens;
        let Some(p) = crate::anim::modal_phase(ctx, "theme_dialog", self.shell.theme_dialog_open)
        else {
            return;
        };
        let exiting = !self.shell.theme_dialog_open;
        if !exiting && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.shell.theme_dialog_open = false;
        }
        if !exiting && crate::widgets::dialog_backdrop(ctx, "theme_dialog", t, p) {
            self.shell.theme_dialog_open = false;
        } else if exiting {
            let _ = crate::widgets::dialog_backdrop(ctx, "theme_dialog", t, p);
        }
        let mut commit = false;
        let mut cancel = false;
        egui::Area::new(egui::Id::unique("theme_dialog"))
            .order(egui::Order::Tooltip)
            .anchor(
                egui::Align2::CENTER_CENTER,
                egui::Vec2::new(0.0, (1.0 - p) * crate::motion::MODAL_RISE_PX),
            )
            .show(ctx, |ui| {
                ui.set_opacity(p);
                let width = theme_dialog_width(ui.ctx().content_rect().width());
                ui.set_width(width);
                crate::widgets::dialog_frame(t).show(ui, |ui| {
                    ui.set_width(width - 48.0);
                    crate::widgets::dialog_title(ui, &crate::i18n::t("appearance.theme"));
                    ui.add_space(8.0);
                    for id in [ThemeId::Light, ThemeId::Dark, ThemeId::Auto] {
                        let label = match id {
                            ThemeId::Auto => crate::i18n::t("chats_page.theme_system_default"),
                            choice => choice.label().to_owned(),
                        };
                        if radio_row(ui, t, self.shell.theme_dialog_pick == id, None, &label, "") {
                            self.shell.theme_dialog_pick = id;
                        }
                    }
                    let (cancel_hit, commit_hit) = crate::widgets::dialog_actions(
                        ui,
                        t,
                        &crate::i18n::t("common.cancel"),
                        &crate::i18n::t("common.ok"),
                        crate::widgets::Btn::Primary,
                    );
                    cancel = cancel_hit;
                    commit = commit_hit;
                });
            });
        if commit {
            self.commit_theme_dialog(ctx);
        } else if cancel {
            self.shell.theme_dialog_open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo_app() -> App {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = App::new(crate::state::Args::from_env(), &ctx);
        // App::new may have attempted a real live start against
        // this machine's data dir; the test owns the state from
        // here and wants the plain demo shell.
        app.session.live = None;
        app.session.live_mode = false;
        app
    }

    /// Opening the dialog stages the current choice, and
    /// closing it without OK leaves the choice untouched:
    /// the dialog commits on OK only, like the native one.
    #[test]
    fn theme_dialog_stages_pick_and_discard_keeps_choice() {
        let mut app = demo_app();
        app.shell.theme_choice = ThemeId::Dark;
        app.open_theme_dialog();
        assert!(app.shell.theme_dialog_open);
        assert_eq!(app.shell.theme_dialog_pick, ThemeId::Dark);
        app.shell.theme_dialog_pick = ThemeId::Light;
        app.shell.theme_dialog_open = false;
        assert_eq!(app.shell.theme_choice, ThemeId::Dark);
    }

    /// OK commits the staged pick into the stored choice.
    /// The commit persists, like production, so the test
    /// commits the previous choice back before it ends:
    /// the suite shares one settings store on disk, and a
    /// theme left behind here would leak into other tests.
    #[test]
    fn theme_dialog_ok_commits_the_pick() {
        let mut app = demo_app();
        let ctx = egui::Context::default();
        let before = app.shell.theme_choice;
        let other = if before == ThemeId::Light { ThemeId::Dark } else { ThemeId::Light };
        app.open_theme_dialog();
        app.shell.theme_dialog_pick = other;
        app.commit_theme_dialog(&ctx);
        assert!(!app.shell.theme_dialog_open);
        assert_eq!(app.shell.theme_choice, other);
        app.open_theme_dialog();
        app.shell.theme_dialog_pick = before;
        app.commit_theme_dialog(&ctx);
        assert_eq!(app.shell.theme_choice, before);
    }

    #[test]
    fn theme_dialog_width_fits_the_minimum_window() {
        assert_eq!(theme_dialog_width(320.0), 288.0);
        assert_eq!(theme_dialog_width(352.0), 320.0);
        assert_eq!(theme_dialog_width(1280.0), 320.0);
    }
}

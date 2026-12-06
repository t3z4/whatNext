//! The theme chooser dialog: the native client's only
//! theme surface. There is no Appearance page (the native
//! Settings panel has no such destination): the theme
//! choice is the single Theme row inside Chat settings,
//! and this dialog is what that row opens. The font-size
//! and motion preferences have no native settings
//! counterpart, so their controls are gone too; the
//! stored values still load and apply exactly as before
//! (the render zoom and the motion system read the same
//! fields), they simply have no settings page editing
//! them any more. The chat doodle switch lives on the
//! Chat settings page, with the theme row family.

use super::*;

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
            let _ = self.persist_settings();
        }
    }

    /// The theme chooser dialog: a centered card over the
    /// shared dim, the title, one radio per theme in the
    /// native order (Light, Dark, System default), and the
    /// actions at the bottom right, Cancel as an accent
    /// text action and OK as the accent filled pill. The
    /// radios only stage the pick; OK commits it, and
    /// Cancel, Escape and a click on the dim discard it.
    pub(crate) fn draw_theme_dialog(&mut self, ctx: &egui::Context) {
        let t = self.shell.tokens;
        let Some(p) = crate::anim::modal_phase(
            ctx,
            "theme_dialog",
            self.shell.theme_dialog_open,
            self.settings.motion,
        ) else {
            return;
        };
        let exiting = !self.shell.theme_dialog_open;
        if !exiting && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.shell.theme_dialog_open = false;
        }
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::unique("theme_dialog_dim"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                ui.set_opacity(p);
                let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(rect, 0.0, crate::theme::modal_dim(p));
                if !exiting && resp.clicked() {
                    self.shell.theme_dialog_open = false;
                }
            });
        let mut commit = false;
        let mut cancel = false;
        egui::Area::new(egui::Id::unique("theme_dialog"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_opacity(p);
                ui.set_width(320.0);
                let frame = crate::theme::popup_frame(t).fill(crate::theme::popup_fill(t));
                frame.show(ui, |ui| {
                    ui.set_width(296.0);
                    ui.label(
                        egui::RichText::new(crate::i18n::t("appearance.theme"))
                            .font(crate::theme::semibold(20.0))
                            .color(rgb(t.text_primary)),
                    );
                    ui.add_space(8.0);
                    for id in [ThemeId::Light, ThemeId::Dark, ThemeId::Auto] {
                        let label = match id {
                            ThemeId::Auto => crate::i18n::t("chats_page.theme_system_default"),
                            choice => choice.label().to_owned(),
                        };
                        if radio_row(
                            ui,
                            t,
                            self.shell.theme_dialog_pick == id,
                            None,
                            &label,
                            "",
                        ) {
                            self.shell.theme_dialog_pick = id;
                        }
                    }
                    ui.add_space(10.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::widgets::button(
                            ui,
                            t,
                            &crate::i18n::t("common.ok"),
                            crate::widgets::Btn::Primary,
                        )
                        .clicked()
                        {
                            commit = true;
                        }
                        ui.add_space(16.0);
                        let cancel_resp = ui
                            .add(
                                egui::Label::new(
                                    egui::RichText::new(crate::i18n::t("common.cancel"))
                                        .font(crate::theme::medium(15.0))
                                        .color(rgb(t.accent)),
                                )
                                .sense(egui::Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if cancel_resp.clicked() {
                            cancel = true;
                        }
                    });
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
        let mut app = App::new(crate::state::Args::parse(), &ctx);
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
}

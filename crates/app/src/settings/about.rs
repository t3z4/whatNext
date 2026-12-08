//! The About settings page: version, updates and people.

use super::*;

impl App {
    /// The status row's sentence: the phase, nothing more. A
    /// staged Windows installer is not installed yet, so its
    /// Ready sentence says the installer still has to run.
    fn update_status_text(&self) -> String {
        use crate::update::UpdatePhase;
        match &self.services.update.phase {
            UpdatePhase::Idle => crate::i18n::t("about_page.status_not_checked"),
            UpdatePhase::Checking => crate::i18n::t("about_page.status_checking"),
            UpdatePhase::UpToDate => crate::i18n::t("about_page.status_up_to_date"),
            UpdatePhase::Available => match &self.services.update.release {
                Some(r) => {
                    let version = r.version.to_string();
                    crate::i18n::tf("about_page.status_available", "version", &version)
                }
                None => crate::i18n::t("about_page.status_available_generic"),
            },
            UpdatePhase::Downloading => crate::i18n::t("about_page.status_downloading"),
            UpdatePhase::Ready => crate::i18n::t(ready_status_key(
                crate::update::target_is_installer(self.services.update.target.as_deref()),
            )),
            UpdatePhase::Failed(e) => e.user_message(),
        }
    }

    /// The Updates group on the About page: current status, a
    /// manual check button, and the one-click update offer. System
    /// package installs get a link to the release page instead of a
    /// swap button, because the app cannot (and must not) overwrite
    /// files owned by the system package manager.
    fn updates_section(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        use crate::update::UpdatePhase;
        let ctx = ui.ctx().clone();
        let (_, install_kind) = crate::update::install_location();
        let busy =
            matches!(self.services.update.phase, UpdatePhase::Checking | UpdatePhase::Downloading);
        let mut check_now = false;
        group_label(ui, t, &crate::i18n::t("about_page.updates"));
        settings_card(ui, t, |ui| {
            let status: String = self.update_status_text();
            // The busy phases render through the shared loading
            // row, so a check or download in flight reads as
            // waiting like every other wait in the app instead of
            // as static status text.
            let waiting = matches!(
                self.services.update.phase,
                UpdatePhase::Checking | UpdatePhase::Downloading
            );
            // A failure speaks in the danger token like every
            // other failure in the app, not in the secondary voice
            // of an ordinary status.
            let failed = matches!(self.services.update.phase, UpdatePhase::Failed(_));
            if waiting {
                // The loading row is spinner plus text at
                // natural width: with the downloading text it
                // reaches the title at the minimum window, so
                // there it stacks under the label.
                let title_w = text_w(ui, &crate::i18n::t("about_page.status"), 15.0);
                let control_w = 14.0 + ui.spacing().item_spacing.x + text_w(ui, &status, 14.0);
                let control = |ui: &mut egui::Ui| {
                    crate::widgets::loading_row(ui, &status, 14.0, t.text_secondary);
                };
                if super::single_control_row_stacks(ui.available_width(), title_w, control_w) {
                    super::row_hl_stacked(
                        ui,
                        &mut self.settings.settings_highlight,
                        "about.status",
                        t,
                        &crate::i18n::t("about_page.status"),
                        "",
                        control,
                    );
                } else {
                    row_hl(
                        ui,
                        &mut self.settings.settings_highlight,
                        "about.status",
                        t,
                        &crate::i18n::t("about_page.status"),
                        "",
                        control,
                    );
                }
            } else {
                row_hl_wrapped_text(
                    ui,
                    &mut self.settings.settings_highlight,
                    "about.status",
                    t,
                    &crate::i18n::t("about_page.status"),
                    "",
                    &status,
                    15.0,
                    if failed { t.danger } else { t.text_secondary },
                );
            }
            if failed {
                self.draw_error_actions(ui, &status, None, "settings: check for updates");
            }
            divider(ui, t);
            // The check button is wide: at the minimum
            // window it would paint over the title's tail
            // sitting beside it, so there it stacks under
            // the label like the privacy rows do.
            let title_w = ui.fonts_mut(|f| {
                f.layout_no_wrap(
                    crate::i18n::t("about_page.version_check").into(),
                    egui::FontId::proportional(15.0),
                    egui::Color32::WHITE,
                )
                .size()
                .x
            });
            let button_w =
                crate::widgets::button_width(ui, &crate::i18n::t("about_page.check_updates"));
            let control = |ui: &mut egui::Ui| {
                if crate::widgets::button_enabled(
                    ui,
                    t,
                    &crate::i18n::t("about_page.check_updates"),
                    crate::widgets::Btn::Secondary,
                    !busy,
                )
                .clicked()
                {
                    check_now = true;
                }
            };
            if super::single_control_row_stacks(ui.available_width(), title_w, button_w) {
                super::row_hl_stacked(
                    ui,
                    &mut self.settings.settings_highlight,
                    "about.check_updates",
                    t,
                    &crate::i18n::t("about_page.version_check"),
                    "",
                    control,
                );
            } else {
                row_hl(
                    ui,
                    &mut self.settings.settings_highlight,
                    "about.check_updates",
                    t,
                    &crate::i18n::t("about_page.version_check"),
                    "",
                    control,
                );
            }
            divider(ui, t);
            let mut auto = self.services.update.auto_check;
            switch_row_hl(
                ui,
                &mut self.settings.settings_highlight,
                "about.auto_check",
                t,
                &crate::i18n::t("about_page.auto_check"),
                "",
                &mut auto,
            );
            if auto != self.services.update.auto_check {
                self.services.update.auto_check = auto;
                let _ = self.persist_settings();
            }
            self.update_offer_rows(ui, t, install_kind, &ctx);
        });
        if check_now {
            self.start_update_check(&ctx, true);
        }
    }

    /// The offer rows under the Updates card: when a release is
    /// available, the one-click update (or, for system package
    /// installs, the release page link), and when the swap is
    /// staged, the restart that finishes it. A method of its
    /// own so `updates_section` stays inside its size ceiling.
    fn update_offer_rows(
        &mut self,
        ui: &mut egui::Ui,
        t: core::theme::Tokens,
        install_kind: core::update::InstallKind,
        ctx: &egui::Context,
    ) {
        use crate::update::UpdatePhase;
        let mut update_now = false;
        let mut restart_now = false;
        {
            if self.services.update.phase == UpdatePhase::Available {
                divider(ui, t);
                if install_kind == core::update::InstallKind::SystemPackage {
                    // The link is vertically centred on the
                    // wrapped text block, and at the minimum
                    // window its left edge lands on the
                    // description's glyphs: there it stacks
                    // under the text instead. The
                    // text extent the predicate wants is the
                    // label column's cap, the widest a wrapped
                    // line can be.
                    let link_w = text_w(ui, &crate::i18n::t("about_page.release_page"), 15.0);
                    let control = |ui: &mut egui::Ui| {
                        ui.hyperlink_to(
                            crate::i18n::t("about_page.release_page"),
                            crate::update::release_page_url(),
                        );
                    };
                    if super::single_control_row_stacks(ui.available_width(), 120.0, link_w) {
                        row_with_stacked(
                            ui,
                            t,
                            &crate::i18n::t("about_page.system_package"),
                            &crate::i18n::t("about_page.system_package_body"),
                            control,
                        );
                    } else {
                        row_with(
                            ui,
                            t,
                            &crate::i18n::t("about_page.system_package"),
                            &crate::i18n::t("about_page.system_package_body"),
                            control,
                        );
                    }
                } else {
                    row_with(ui, t, &crate::i18n::t("about_page.update"), "", |ui| {
                        if crate::widgets::button(
                            ui,
                            t,
                            &crate::i18n::t("about_page.update_now"),
                            crate::widgets::Btn::Primary,
                        )
                        .clicked()
                        {
                            update_now = true;
                        }
                    });
                }
            }
            if self.services.update.phase == UpdatePhase::Ready {
                divider(ui, t);
                row_with(ui, t, &crate::i18n::t("about_page.finish"), "", |ui| {
                    if crate::widgets::button(
                        ui,
                        t,
                        &crate::i18n::t(
                            if crate::update::target_is_installer(
                                self.services.update.target.as_deref(),
                            ) {
                                "about_page.install_now"
                            } else {
                                "about_page.restart_now"
                            },
                        ),
                        crate::widgets::Btn::Primary,
                    )
                    .clicked()
                    {
                        restart_now = true;
                    }
                });
            }
        }
        if update_now {
            self.start_update_download(ctx);
        }
        if restart_now {
            self.restart_into_update();
        }
    }

    /// Applies a tray-residence flip from the About page's
    /// switch: stores the choice and persists it, so the
    /// stamped settings document carries it and the choice
    /// wins on the next launch (see the loader's stamp rule
    /// in extras.rs). The shell's per-frame tray step reads
    /// the field every frame, so the tray starts or stops
    /// to match on the next frame with no further wiring.
    pub(crate) fn apply_tray_residence(&mut self, v: bool) {
        self.services.tray_residence = v;
        let _ = self.persist_settings();
    }

    pub(crate) fn page_about(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        page_header(ui, &crate::i18n::t("settings.about"));
        let repo = core::crash::GITHUB_REPO;
        let repo_url = format!("https://github.com/{repo}");
        let mut report_bug = false;
        group_label(ui, t, &crate::i18n::t("about_page.app"));
        settings_card(ui, t, |ui| {
            // The mode label paints at natural width from
            // the right edge: the test-mode string is long
            // enough to reach the title at the minimum
            // window, so there the control stacks under the
            // label instead.
            let mode_label = if self.session.live_mode {
                if self.session.live.as_ref().is_some_and(|s| s.fake) {
                    crate::i18n::t("about_page.live_mode_test")
                } else {
                    crate::i18n::t("about_page.live_mode")
                }
            } else {
                crate::i18n::t("about_page.demo_mode")
            };
            let title_w = text_w(ui, "whatNext", 15.0);
            let control_w = crate::icons::SIZE_ROW
                + ui.spacing().item_spacing.x
                + text_w(ui, &mode_label, 15.0);
            let control = |ui: &mut egui::Ui| {
                if let Some(tex) = crate::widgets::brand_texture(ui.ctx(), t) {
                    ui.image((tex, egui::Vec2::splat(crate::icons::SIZE_ROW)));
                }
                ui.label(RichText::new(mode_label).color(rgb(t.text_secondary)));
            };
            if super::single_control_row_stacks(ui.available_width(), title_w, control_w) {
                row_with_stacked(ui, t, "whatNext", "", control);
            } else {
                row_with_text_control(ui, t, "whatNext", "", control);
            }
            divider(ui, t);
            row_hl(
                ui,
                &mut self.settings.settings_highlight,
                "about.version",
                t,
                &crate::i18n::t("about_page.version"),
                "",
                |ui| {
                    ui.label(RichText::new(version_label()).color(rgb(t.text_secondary)));
                },
            );
            divider(ui, t);
            row_hl(
                ui,
                &mut self.settings.settings_highlight,
                "about.license",
                t,
                &crate::i18n::t("about_page.license"),
                "",
                |ui| {
                    ui.label(RichText::new("MIT").color(rgb(t.text_secondary)));
                },
            );
            divider(ui, t);
            // The link is wider than the title at the
            // minimum window, so there it stacks under the
            // label instead of painting over it.
            let link_text = format!("github.com/{repo}");
            let title_w = text_w(ui, &crate::i18n::t("about_page.repository"), 15.0);
            let link_w = text_w(ui, &link_text, 15.0);
            let control = |ui: &mut egui::Ui| {
                ui.hyperlink_to(link_text.clone(), &repo_url);
            };
            if super::single_control_row_stacks(ui.available_width(), title_w, link_w) {
                super::row_hl_stacked(
                    ui,
                    &mut self.settings.settings_highlight,
                    "about.repository",
                    t,
                    &crate::i18n::t("about_page.repository"),
                    "",
                    control,
                );
            } else {
                row_hl(
                    ui,
                    &mut self.settings.settings_highlight,
                    "about.repository",
                    t,
                    &crate::i18n::t("about_page.repository"),
                    "",
                    control,
                );
            }
            divider(ui, t);
            // The two desktop-behaviour switches live in
            // this app-level group: they are this app's own
            // behaviour, not WhatsApp settings, so they do
            // not sit on a WhatsApp page (they used to sit
            // on Notifications, which is a WhatsApp surface).
            // They cannot live in the tray icon's own menu
            // either: that menu exists only while tray
            // residence is on and a tray host is present, so
            // the residence switch's only home would vanish
            // exactly when the switch is off, and the menu
            // could never turn it back on.
            let mut start_at_login = self.services.autostart;
            switch_row_hl(
                ui,
                &mut self.settings.settings_highlight,
                "about.autostart",
                t,
                &crate::i18n::t("about_page.autostart"),
                &crate::i18n::t("about_page.autostart_caption"),
                &mut start_at_login,
            );
            if start_at_login != self.services.autostart {
                self.apply_autostart(start_at_login);
            }
            divider(ui, t);
            let mut tray_residence = self.services.tray_residence;
            switch_row_hl(
                ui,
                &mut self.settings.settings_highlight,
                "about.tray",
                t,
                &crate::i18n::t("about_page.tray"),
                &crate::i18n::t("about_page.tray_caption"),
                &mut tray_residence,
            );
            if tray_residence != self.services.tray_residence {
                self.apply_tray_residence(tray_residence);
            }
        });
        self.updates_section(ui, t);
        group_label(ui, t, &crate::i18n::t("about_page.people"));
        settings_card(ui, t, |ui| {
            // The creator is a fact, not a link farm: the
            // name stands as plain text (the Repository row
            // above is the page's one GitHub link), the
            // Contributors row that repeated the same repo
            // is gone, and the bug report keeps its function
            // at secondary weight instead of a primary call
            // to action.
            row_hl(
                ui,
                &mut self.settings.settings_highlight,
                "about.created_by",
                t,
                &crate::i18n::t("about_page.created_by"),
                "",
                |ui| {
                    ui.label(RichText::new("t3z4").color(rgb(t.text_secondary)));
                },
            );
            divider(ui, t);
            row_hl(
                ui,
                &mut self.settings.settings_highlight,
                "about.report_bug",
                t,
                &crate::i18n::t("about_page.report_bug"),
                "",
                |ui| {
                    if crate::widgets::button(
                        ui,
                        t,
                        &crate::i18n::t("about_page.report_bug"),
                        crate::widgets::Btn::Secondary,
                    )
                    .clicked()
                    {
                        report_bug = true;
                    }
                },
            );
        });
        built_with_and_legal(ui, t);
        if report_bug {
            let url = core::crash::bug_issue_url();
            crate::crash_ui::open_or_copy(self, ui, &url);
        }
    }
}

/// The Built with and Legal groups at the foot of the About
/// page. A free function so `page_about` stays inside its
/// size ceiling; neither group touches app state.
fn built_with_and_legal(ui: &mut egui::Ui, t: core::theme::Tokens) {
    group_label(ui, t, &crate::i18n::t("about_page.built_with"));
    settings_card(ui, t, |ui| {
        // The main libraries whatNext stands on, named
        // plainly: the protocol library does the WhatsApp
        // wire work, everything on screen is the app's own.
        // The library names are proper nouns and stay as
        // they are; their roles come from the locale files.
        let built_with: [(&str, String); 7] = [
            ("egui and eframe", crate::i18n::t("about_page.built_egui")),
            ("whatsapp-rust", crate::i18n::t("about_page.built_whatsapp_rust")),
            ("rusqlite and SQLCipher", crate::i18n::t("about_page.built_rusqlite")),
            ("tokio", crate::i18n::t("about_page.built_tokio")),
            ("keyring", crate::i18n::t("about_page.built_keyring")),
            ("image", crate::i18n::t("about_page.built_image")),
            ("ureq", crate::i18n::t("about_page.built_ureq")),
        ];
        let last = built_with.len() - 1;
        for (i, (name, role)) in built_with.iter().enumerate() {
            row_with(ui, t, name, role, |_| {});
            if i != last {
                divider(ui, t);
            }
        }
    });
    group_label(ui, t, &crate::i18n::t("about_page.legal"));
    settings_card(ui, t, |ui| {
        row_with(
            ui,
            t,
            &crate::i18n::t("about_page.unofficial"),
            &crate::i18n::t("about_page.unofficial_body"),
            |_| {},
        );
    });
}

/// The natural single-line width of `text` at `size`, for
/// the stacking predicates: a settings row's control paints
/// left from the row's right edge at its natural width, so
/// that width decides whether it would reach the label
/// (items 96-100).
fn text_w(ui: &mut egui::Ui, text: &str, size: f32) -> f32 {
    ui.fonts_mut(|f| {
        f.layout_no_wrap(text.into(), egui::FontId::proportional(size), egui::Color32::WHITE)
            .size()
            .x
    })
}

/// The Ready status sentence's key. A staged Windows
/// installer is downloaded and verified but not installed,
/// so its sentence says the installer still has to run; a
/// swapped-in binary is installed and only waits on the
/// restart. A free function so the choice is pinned by a
/// test without an App.
fn ready_status_key(staged_installer: bool) -> &'static str {
    if staged_installer {
        "about_page.status_ready_installer"
    } else {
        "about_page.status_ready"
    }
}

#[cfg(test)]
mod tests {
    use super::ready_status_key;

    #[test]
    fn ready_status_says_the_installer_still_has_to_run() {
        let installer = crate::i18n::t(ready_status_key(true));
        assert!(installer.contains("installer is downloaded and verified"), "{installer}");
        assert!(installer.contains("Run it to finish"), "{installer}");
        assert!(!installer.contains("is installed"), "{installer}");
        let binary = crate::i18n::t(ready_status_key(false));
        assert!(binary.contains("The update is installed"), "{binary}");
    }
}

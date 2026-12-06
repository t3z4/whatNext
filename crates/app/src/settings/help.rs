//! The Help and feedback page: the project presented in
//! the content area, not drilled into the settings panel.
//! In the two-pane layout the panel keeps the settings menu
//! (the Help row shows selected) and this page takes the
//! conversation area; in the single-pane layout the settings
//! dispatch swaps the panel for it like every other page.
//!
//! Two groups keep two owners apart. The whatNext group is
//! this project's own: the bug report (a prefilled GitHub
//! issue), the GitHub repository and its releases, and the
//! app facts (version, license, creator, built with, the
//! unofficial-client note). The WhatsApp group is WhatsApp's
//! own help: the Help Center and the Privacy Policy are
//! WhatsApp's and Meta's pages, for the WhatsApp service and
//! the reader's WhatsApp account, not this app's support.
//! The About page still exists behind settings search (its
//! update rows live there); the version, license and
//! creator rows below are the same rows, painted with the
//! same registry ids.

use super::*;

/// The WhatsApp Help Center the WhatsApp group's row opens.
const HELP_CENTER_URL: &str = "https://faq.whatsapp.com";
/// The WhatsApp Privacy Policy the WhatsApp group's row opens.
const PRIVACY_POLICY_URL: &str = "https://www.whatsapp.com/legal/privacy-policy";

impl App {
    /// The page body, painted by the settings dispatch where
    /// the shared header already carries the title (the
    /// single-pane layout). The two-pane layout presents the
    /// same body through `draw_help_page` instead.
    pub(crate) fn page_help(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        self.help_page_body(ui, t);
    }

    /// The page in the two-pane content area: the page's own
    /// header over a scrolled column centred in the area,
    /// the presentation the other full-pane surfaces use.
    pub(crate) fn draw_help_page(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        ui.add_space(SP_4);
        ui.horizontal(|ui| {
            ui.add_space(28.0);
            ui.label(
                RichText::new(crate::i18n::t("settings.panel_help"))
                    .font(crate::theme::semibold(19.0)),
            );
        });
        ui.add_space(SP_4);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let width = (ui.available_width() - 56.0).clamp(280.0, 720.0);
                let offset = ((ui.available_width() - width) / 2.0).max(0.0);
                ui.horizontal(|ui| {
                    ui.add_space(offset);
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        self.help_page_body(ui, t);
                    });
                });
                ui.add_space(SP_4);
            });
    }

    /// The page itself: the identity block, then the two
    /// owner groups. The bug report keeps the existing flow
    /// exactly: the prefilled issue page, opened (or copied,
    /// when no opener answers) as the About page's row opens
    /// it; nothing is submitted from inside the app.
    fn help_page_body(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        let mut report_bug = false;
        // The identity block: the app's own mark, its name
        // and the one-line description the README leads with.
        ui.horizontal(|ui| {
            if let Some(tex) = crate::widgets::brand_texture(ui.ctx(), t) {
                ui.image((tex, egui::Vec2::splat(44.0)));
            }
            ui.add_space(SP_2);
            ui.vertical(|ui| {
                ui.label(RichText::new("whatNext").font(crate::theme::semibold(20.0)));
                ui.label(
                    RichText::new(crate::i18n::t("help_page.tagline"))
                        .font(FontId::proportional(14.0))
                        .color(rgb(t.text_secondary)),
                );
            });
        });
        ui.add_space(SP_4);
        ui.add_space(SP_2);
        group_label(ui, t, &crate::i18n::t("help_page.group_project"));
        settings_card(ui, t, |ui| {
            self.github_row(ui, t);
            divider(ui, t);
            self.releases_row(ui, t);
            divider(ui, t);
            row_hl(
                ui,
                &mut self.settings.settings_highlight,
                self.settings.motion,
                "help.contact_us",
                t,
                &crate::i18n::t("help_page.contact_us"),
                "",
                |ui| {
                    let label = crate::i18n::t("about_page.report_bug");
                    if crate::widgets::button(ui, t, &label, crate::widgets::Btn::Secondary)
                        .clicked()
                    {
                        report_bug = true;
                    }
                },
            );
            divider(ui, t);
            row_hl(
                ui,
                &mut self.settings.settings_highlight,
                self.settings.motion,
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
                self.settings.motion,
                "about.license",
                t,
                &crate::i18n::t("about_page.license"),
                "",
                |ui| {
                    ui.label(RichText::new("MIT").color(rgb(t.text_secondary)));
                },
            );
            divider(ui, t);
            row_hl(
                ui,
                &mut self.settings.settings_highlight,
                self.settings.motion,
                "about.created_by",
                t,
                &crate::i18n::t("about_page.created_by"),
                "",
                |ui| {
                    ui.label(RichText::new("t3z4").color(rgb(t.text_secondary)));
                },
            );
            divider(ui, t);
            row_with(
                ui,
                t,
                &crate::i18n::t("about_page.built_with"),
                &crate::i18n::t("about_page.built_with_summary"),
                |_| {},
            );
            divider(ui, t);
            row_with(
                ui,
                t,
                &crate::i18n::t("about_page.unofficial"),
                &crate::i18n::t("about_page.unofficial_body"),
                |_| {},
            );
        });
        if report_bug {
            let url = core::crash::bug_issue_url();
            crate::crash_ui::open_or_copy(self, ui, &url);
        }
        ui.add_space(SP_4);
        group_label(ui, t, &crate::i18n::t("help_page.group_whatsapp"));
        // The note that keeps the two owners apart: these
        // pages are WhatsApp's, and they cover the WhatsApp
        // service and account, not this app.
        ui.label(
            RichText::new(crate::i18n::t("help_page.whatsapp_note"))
                .font(FontId::proportional(14.0))
                .color(rgb(t.text_secondary)),
        );
        ui.add_space(SP_2);
        settings_card(ui, t, |ui| {
            row_hl(
                ui,
                &mut self.settings.settings_highlight,
                self.settings.motion,
                "help.help_center",
                t,
                &crate::i18n::t("help_page.help_center"),
                "",
                |ui| {
                    ui.hyperlink_to("faq.whatsapp.com", HELP_CENTER_URL);
                },
            );
            divider(ui, t);
            row_hl(
                ui,
                &mut self.settings.settings_highlight,
                self.settings.motion,
                "help.privacy_policy",
                t,
                &crate::i18n::t("help_page.privacy_policy"),
                "",
                |ui| {
                    ui.hyperlink_to("whatsapp.com/legal/privacy-policy", PRIVACY_POLICY_URL);
                },
            );
        });
    }

    /// The GitHub row: the GitHub mark beside the repository
    /// link. The mark and the link together are wider than
    /// the title at narrow widths, so there the control
    /// stacks under the label, the About page's rule for its
    /// wide rows.
    fn github_row(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        let repo = core::crash::GITHUB_REPO;
        let repo_url = format!("https://github.com/{repo}");
        let link_text = format!("github.com/{repo}");
        let title_w = text_w(ui, "GitHub", 15.0);
        let control_w = crate::icons::SIZE_ROW
            + ui.spacing().item_spacing.x
            + text_w(ui, &link_text, 15.0);
        let mark = crate::widgets::github_texture(ui.ctx(), t);
        let control = |ui: &mut egui::Ui| {
            if let Some(tex) = mark {
                ui.image((tex, egui::Vec2::splat(crate::icons::SIZE_ROW)));
            }
            ui.hyperlink_to(link_text.clone(), &repo_url);
        };
        if super::single_control_row_stacks(ui.available_width(), title_w, control_w) {
            super::row_hl_stacked(
                ui,
                &mut self.settings.settings_highlight,
                self.settings.motion,
                "help.github",
                t,
                "GitHub",
                "",
                control,
            );
        } else {
            row_hl(
                ui,
                &mut self.settings.settings_highlight,
                self.settings.motion,
                "help.github",
                t,
                "GitHub",
                "",
                control,
            );
        }
    }

    /// The Releases row: the repository's release page,
    /// where the builds this page's version names live.
    fn releases_row(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        let repo = core::crash::GITHUB_REPO;
        let releases_url = format!("https://github.com/{repo}/releases");
        let link_text = format!("github.com/{repo}/releases");
        let title = crate::i18n::t("help_page.releases");
        let title_w = text_w(ui, &title, 15.0);
        let link_w = text_w(ui, &link_text, 15.0);
        let control = |ui: &mut egui::Ui| {
            ui.hyperlink_to(link_text.clone(), &releases_url);
        };
        if super::single_control_row_stacks(ui.available_width(), title_w, link_w) {
            super::row_hl_stacked(
                ui,
                &mut self.settings.settings_highlight,
                self.settings.motion,
                "help.releases",
                t,
                &title,
                "",
                control,
            );
        } else {
            row_hl(
                ui,
                &mut self.settings.settings_highlight,
                self.settings.motion,
                "help.releases",
                t,
                &title,
                "",
                control,
            );
        }
    }
}

/// The natural single-line width of `text` at `size`, for
/// the stacking predicates (the About page keeps the same
/// helper for the same rows).
fn text_w(ui: &mut egui::Ui, text: &str, size: f32) -> f32 {
    ui.fonts_mut(|f| {
        f.layout_no_wrap(text.into(), egui::FontId::proportional(size), egui::Color32::WHITE)
            .size()
            .x
    })
}

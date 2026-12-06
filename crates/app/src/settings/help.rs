//! The Help and feedback settings page: the three actions
//! its panel row promises (Help Center, Contact us, Privacy
//! Policy) as real rows, and the app info the native client
//! keeps under Help below them. The About page still exists
//! behind settings search (its update rows live there); the
//! version, license and creator rows below are the same
//! rows, painted with the same registry ids.

use super::*;

/// The WhatsApp Help Center the native Help row opens.
const HELP_CENTER_URL: &str = "https://faq.whatsapp.com";
/// The WhatsApp Privacy Policy the native Help row opens.
const PRIVACY_POLICY_URL: &str = "https://www.whatsapp.com/legal/privacy-policy";

impl App {
    pub(crate) fn page_help(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        page_header(ui, &crate::i18n::t("settings.panel_help"));
        let mut report_bug = false;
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
                "help.privacy_policy",
                t,
                &crate::i18n::t("help_page.privacy_policy"),
                "",
                |ui| {
                    ui.hyperlink_to("whatsapp.com/legal/privacy-policy", PRIVACY_POLICY_URL);
                },
            );
        });
        if report_bug {
            // Contact us is the existing Report a bug flow:
            // the prefilled issue page, opened (or copied,
            // when no opener answers) exactly as About's row
            // opens it.
            let url = core::crash::bug_issue_url();
            crate::crash_ui::open_or_copy(self, ui, &url);
        }
        ui.add_space(SP_4);
        group_label(ui, t, &crate::i18n::t("settings.about"));
        settings_card(ui, t, |ui| {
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
    }
}

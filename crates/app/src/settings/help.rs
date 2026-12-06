//! The Help and feedback settings page: the three rows
//! its panel row promises (Help Center, Contact us,
//! Privacy Policy) as native full rows. No app-info block
//! is duplicated under them; the About page carries the
//! version, license and creator rows on its own surface.

use super::*;

/// The WhatsApp Help Center the native Help row opens.
const HELP_CENTER_URL: &str = "https://faq.whatsapp.com";
/// The WhatsApp Privacy Policy the native Help row opens.
const PRIVACY_POLICY_URL: &str = "https://www.whatsapp.com/legal/privacy-policy";

impl App {
    pub(crate) fn page_help(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        page_header(ui, &crate::i18n::t("settings.panel_help"));
        // The three rows the panel row promises, as native
        // full rows: the whole row is the click target and
        // the action fires from the row itself, instead of
        // a hyperlink or button parked in a value column.
        // (Contact us keeps its existing destination, the
        // prefilled bug-report issue; changing that
        // destination is a separate decision.) The app
        // info block that used to duplicate the About page
        // under these rows is gone: app info lives on the
        // About page only.
        let mut open_help_center = false;
        let mut report_bug = false;
        let mut open_privacy_policy = false;
        settings_card(ui, t, |ui| {
            if nav_row(
                ui,
                &mut self.settings.settings_highlight,
                self.settings.motion,
                "help.help_center",
                t,
                &crate::i18n::t("help_page.help_center"),
                "",
            ) {
                open_help_center = true;
            }
            divider(ui, t);
            if nav_row(
                ui,
                &mut self.settings.settings_highlight,
                self.settings.motion,
                "help.contact_us",
                t,
                &crate::i18n::t("help_page.contact_us"),
                "",
            ) {
                report_bug = true;
            }
            divider(ui, t);
            if nav_row(
                ui,
                &mut self.settings.settings_highlight,
                self.settings.motion,
                "help.privacy_policy",
                t,
                &crate::i18n::t("help_page.privacy_policy"),
                "",
            ) {
                open_privacy_policy = true;
            }
        });
        if open_help_center {
            ui.ctx().open_url(egui::OpenUrl::new_tab(HELP_CENTER_URL));
        }
        if report_bug {
            let url = core::crash::bug_issue_url();
            crate::crash_ui::open_or_copy(self, ui, &url);
        }
        if open_privacy_policy {
            ui.ctx().open_url(egui::OpenUrl::new_tab(PRIVACY_POLICY_URL));
        }
    }
}

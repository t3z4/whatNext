//! The Account settings page: the native Account
//! anatomy, a list of full rows. None of the rows has a
//! backing control in this app (the real controls live
//! on the phone), so each row states where the real
//! control lives in its second line instead of faking a
//! toggle or a flow. The account's identity read-back
//! (name, phone, About) is not this page's content: it
//! lives on the Profile page, so it does not render here
//! as value rows or prose notes.

use super::*;

impl App {
    pub(crate) fn page_account(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        page_header(ui, &crate::i18n::t("settings.panel_account"));
        // The native Account page is a list of full rows
        // (security notifications, two-step verification,
        // change number, request account info, delete
        // account), not a read-back of identity values:
        // the identity lives on the Profile page, so no
        // Name / Phone / About value rows render here.
        // Every row below is a full-width row in the
        // shared settings grammar, and every row is
        // backed by no control in this app (the real
        // controls live on the phone), so each row states
        // that plainly in its own second line instead of
        // carrying a fake toggle or opening a fake flow.
        group_label(ui, t, &crate::i18n::t("account_page.security"));
        settings_card(ui, t, |ui| {
            row_hl(
                ui,
                &mut self.settings.settings_highlight,
                self.settings.motion,
                "account.security_notifications",
                t,
                &crate::i18n::t("account_page.security_notifications"),
                &crate::i18n::t("account_page.security_note"),
                |_| {},
            );
            divider(ui, t);
            row_hl(
                ui,
                &mut self.settings.settings_highlight,
                self.settings.motion,
                "account.two_step",
                t,
                &crate::i18n::t("account_page.two_step"),
                &crate::i18n::t("privacy.two_step_note"),
                |_| {},
            );
        });
        ui.add_space(SP_4);
        group_label(ui, t, &crate::i18n::t("account_page.account"));
        settings_card(ui, t, |ui| {
            row_hl(
                ui,
                &mut self.settings.settings_highlight,
                self.settings.motion,
                "account.change_number",
                t,
                &crate::i18n::t("account_page.change_number"),
                &crate::i18n::t("account_page.change_number_note"),
                |_| {},
            );
            divider(ui, t);
            row_hl(
                ui,
                &mut self.settings.settings_highlight,
                self.settings.motion,
                "account.request_info",
                t,
                &crate::i18n::t("account_page.request_info"),
                &crate::i18n::t("account_page.request_info_note"),
                |_| {},
            );
            divider(ui, t);
            row_hl(
                ui,
                &mut self.settings.settings_highlight,
                self.settings.motion,
                "account.delete_account",
                t,
                &crate::i18n::t("account_page.delete_account"),
                &crate::i18n::t("account_page.delete_account_note"),
                |_| {},
            );
        });
    }

    /// The account's own phone number in display form
    /// ("+<digits>"), from the own-profile read-back's
    /// phone-number JID: the user part before the server,
    /// with any device suffix dropped. None before a
    /// read-back lands (demo mode, or a live session that
    /// has not adopted one yet).
    pub(crate) fn own_phone_number(&self) -> Option<String> {
        self.own_jids().into_iter().find_map(|jid| {
            if !jid.ends_with("@s.whatsapp.net") {
                return None;
            }
            let user = jid.split('@').next().unwrap_or("");
            let digits = user.split(':').next().unwrap_or("");
            if digits.is_empty() {
                None
            } else {
                Some(format!("+{digits}"))
            }
        })
    }
}

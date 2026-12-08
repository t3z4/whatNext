//! The group settings page's permission rows. Who may do a
//! thing in the group is a native Everyone / Only admins
//! radio choice; the three boolean restrictions stay
//! switches. Drawn for admins only, on the group settings
//! page, never in the info dock body.

use eframe::egui::{self, RichText};

use crate::theme::rgb;

/// The admins-only value a radio pick asks for, or None
/// when the pick restates the current value: a restated
/// pick sends nothing, so opening the page and tapping the
/// standing choice cannot churn the server.
fn admins_only_pick(picked_admins_only: bool, current: bool) -> Option<bool> {
    (picked_admins_only != current).then_some(picked_admins_only)
}

/// One Everyone / Only admins choice under its title.
/// Returns the new admins-only value when the other side
/// was picked.
fn admins_only_radios(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    title_key: &'static str,
    current: bool,
) -> Option<bool> {
    ui.label(
        RichText::new(crate::i18n::t(title_key)).size(12.0).color(rgb(t.text_secondary)),
    );
    let mut pick = None;
    if crate::widgets::radio_row(ui, t, !current, None, &crate::i18n::t("profile.everyone"), "")
    {
        pick = admins_only_pick(false, current);
    }
    if crate::widgets::radio_row(
        ui,
        t,
        current,
        None,
        &crate::i18n::t("profile.only_admins"),
        "",
    ) {
        pick = admins_only_pick(true, current);
    }
    pick
}

/// One boolean restriction switch row. Returns the new
/// value when flipped.
fn restriction_switch(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    label_key: &'static str,
    current: bool,
) -> Option<bool> {
    let mut picked = None;
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), 28.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            let mut on = current;
            crate::widgets::switch(ui, &mut on, t);
            if on != current {
                picked = Some(on);
            }
            ui.label(
                RichText::new(crate::i18n::t(label_key))
                    .size(12.0)
                    .color(rgb(t.text_primary)),
            );
        },
    );
    picked
}

/// Draws the group permission choices for one group on the
/// group settings page. Each pick sends its setter command;
/// the backend's `GroupPermissionsState` answer is what
/// moves the choice on screen.
pub(crate) fn draw_group_permission_rows(
    app: &mut crate::state::App,
    chat_id: u64,
    t: core::theme::Tokens,
    ui: &mut egui::Ui,
) {
    // Admin-only: the rows follow the same gate as the
    // reported-messages page, so a non-admin is never
    // offered a choice the server would reject.
    if app.panels.groups.own_admin.get(&chat_id).copied().unwrap_or(false) {
        let perms = app.panels.groups.permissions.get(&chat_id).copied().unwrap_or_default();
        if let Some(admins_only) =
            admins_only_radios(ui, t, "profile.add_members_permission", perms.member_add_admins_only)
        {
            if let Some(jid) = app.live_jid(chat_id) {
                app.send_backend(backend::BackendCommand::SetGroupMemberAddMode {
                    chat_jid: jid,
                    admins_only,
                });
            }
        }
        if let Some(admins_only) = admins_only_radios(
            ui,
            t,
            "profile.share_link_permission",
            perms.member_link_admins_only,
        ) {
            if let Some(jid) = app.live_jid(chat_id) {
                app.send_backend(backend::BackendCommand::SetGroupMemberLinkMode {
                    chat_jid: jid,
                    admins_only,
                });
            }
        }
        if let Some(restrict) =
            restriction_switch(ui, t, "profile.no_frequently_forwarded", perms.no_frequently_forwarded)
        {
            if let Some(jid) = app.live_jid(chat_id) {
                app.send_backend(backend::BackendCommand::SetGroupNoFrequentlyForwarded {
                    chat_jid: jid,
                    restrict,
                });
            }
        }
        if let Some(allow) =
            restriction_switch(ui, t, "profile.admin_reports", perms.allow_admin_reports)
        {
            if let Some(jid) = app.live_jid(chat_id) {
                app.send_backend(backend::BackendCommand::SetGroupAllowAdminReports {
                    chat_jid: jid,
                    allow,
                });
            }
        }
        if let Some(enabled) =
            restriction_switch(ui, t, "profile.limit_sharing", perms.limit_sharing)
        {
            if let Some(jid) = app.live_jid(chat_id) {
                app.send_backend(backend::BackendCommand::SetGroupLimitSharing {
                    chat_jid: jid,
                    enabled,
                });
            }
        }
    }
    ui.add_space(crate::theme::SP_3);
}

/// Draws the group's announcement and locked choices on
/// the group settings page: who can send messages and who
/// can edit the group info, as Everyone / Only admins
/// radios. Each pick sends its setter command; the
/// backend's `GroupModesState` answer is what moves the
/// choice on screen.
pub(crate) fn draw_group_mode_rows(
    app: &mut crate::state::App,
    chat_id: u64,
    t: core::theme::Tokens,
    ui: &mut egui::Ui,
) {
    let (announce_on, locked_on) =
        app.panels.groups.modes.get(&chat_id).copied().unwrap_or((false, false));
    if let Some(announce) =
        admins_only_radios(ui, t, "profile.send_messages_permission", announce_on)
    {
        if let Some(jid) = app.live_jid(chat_id) {
            app.send_backend(backend::BackendCommand::SetGroupAnnounce {
                chat_jid: jid,
                announce,
            });
        }
    }
    if let Some(locked) =
        admins_only_radios(ui, t, "profile.edit_group_info_permission", locked_on)
    {
        if let Some(jid) = app.live_jid(chat_id) {
            app.send_backend(backend::BackendCommand::SetGroupLocked {
                chat_jid: jid,
                locked,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::admins_only_pick;

    #[test]
    fn restating_the_standing_choice_sends_nothing() {
        assert_eq!(admins_only_pick(true, true), None);
        assert_eq!(admins_only_pick(false, false), None);
        assert_eq!(admins_only_pick(true, false), Some(true));
        assert_eq!(admins_only_pick(false, true), Some(false));
    }
}

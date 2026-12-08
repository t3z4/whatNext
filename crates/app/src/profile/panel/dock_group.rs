//! The group-variant body of the profile dock, and the live group
//! management sections. All helpers here are moves of the
//! `ProfileKind::Group` arm of `draw_profile_dock`; the arm's
//! dispatcher below only calls them in the original order.

use super::super::dock::{
    dock_card_section, dock_info_row, dock_prose, dock_row, dock_separator, ephemeral_value,
    info_bottom_rows, on_off, InfoDanger, DOCK_LABEL_X,
};
use super::super::group_permissions::{draw_group_mode_rows, draw_group_permission_rows};
use super::dock_parts::ProfileDockCtx;
use crate::icons::Icon;
use crate::state::{App, Notice, UiConfirm};
use crate::theme::{rgb, SP_1, SP_2, SP_3};
use crate::widgets::{button, text_field, Btn};
use core::model::ChatKind;
use eframe::egui::{self, RichText};

/// The group-variant body: description and settings rows, the member
/// list, the bottom action group, the community card, and the live
/// group management blocks, in the native order.
pub(crate) fn draw_profile_dock_group_body(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
) {
    if dock.chat.kind == ChatKind::Group {
        draw_profile_group_description(app, ui, dock);
        draw_profile_group_rows(ui, dock);
    }
    if dock.chat.kind == ChatKind::Group
        && super::super::members_panel::members_section(
            app,
            ui,
            dock.t,
            &dock.chat,
            &dock.live_members,
            &dock.members,
            dock.extra_members,
            &dock.egui_ctx,
        )
    {
        dock.close = true;
    }
    // Groups close with the native bottom action group.
    dock_separator(ui, dock.t);
    info_bottom_rows(
        ui,
        dock.t,
        dock.chat.favorite,
        InfoDanger::ExitGroup,
        None,
        &mut dock.intents,
    );
    draw_profile_group_community(ui, dock);
    if dock.chat.kind == ChatKind::Group {
        draw_profile_group_management(app, ui, dock);
    }
}

pub(crate) fn draw_profile_group_description(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
) {
    ui.add_space(SP_3);
    let desc = if app.panels.group_desc_edit.is_empty() {
        crate::i18n::t("profile.no_description")
    } else {
        app.panels.group_desc_edit.clone()
    };
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), 28.0),
        egui::Layout::left_to_right(egui::Align::Min),
        |ui| {
            ui.label(RichText::new(desc).size(13.0).color(rgb(dock.t.text_primary)));
            if app.session.live.is_some() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    if crate::widgets::icon_button(
                        ui,
                        dock.t,
                        Icon::Edit,
                        28.0,
                        &crate::i18n::t("profile.description"),
                        None,
                    )
                    .clicked()
                    {
                        app.panels.group_desc_edit_open = !app.panels.group_desc_edit_open;
                    }
                });
            }
        },
    );
    if app.panels.group_desc_edit_open && app.session.live.is_some() {
        ui.add_space(SP_1);
        let w = ui.available_width();
        text_field(ui, dock.t, &mut app.panels.group_desc_edit, "", w);
        if button(ui, dock.t, &crate::i18n::t("profile.save_group_info"), Btn::Secondary).clicked()
        {
            app.save_group_description(dock.chat.id);
            app.panels.group_desc_edit_open = false;
        }
    }
}

pub(crate) fn draw_profile_group_rows(ui: &mut egui::Ui, dock: &mut ProfileDockCtx) {
    ui.add_space(SP_2);
    dock_separator(ui, dock.t);
    let total = dock.media_count + dock.link_count + dock.doc_count;
    if dock_info_row(
        ui,
        dock.t,
        Some((Icon::Image, dock.t.text_secondary)),
        &crate::i18n::t("profile.media"),
        None,
        Some(&total.to_string()),
        dock.t.text_primary,
    )
    .clicked()
    {
        dock.intents.gallery = Some(crate::state::GallerySection::Media);
    }
    super::super::dock::media_thumb_strip(ui, dock.t, &dock.strip_tiles, &mut dock.intents);
    dock_separator(ui, dock.t);
    if dock_info_row(
        ui,
        dock.t,
        Some((Icon::Star, dock.t.text_secondary)),
        &crate::i18n::t("profile.starred_messages"),
        None,
        None,
        dock.t.text_primary,
    )
    .clicked()
    {
        dock.intents.open_starred = true;
    }
    // The notifications row is a mute
    // toggle, presented the way the
    // native business contact panel
    // presents it (bell + switch): this
    // client has no per-dock.chat
    // notification settings surface for
    // it to open, so it wears no
    // "settings" label.
    let bell_icon = if dock.chat.muted { Icon::BellOff } else { Icon::Bell };
    if super::super::dock::dock_toggle_row(
        ui,
        dock.t,
        Some((bell_icon, dock.t.text_secondary)),
        &crate::i18n::t("profile.mute_notifications"),
        dock.chat.muted,
    ) && !dock.exiting
    {
        dock.toggle_mute = true;
    }
    if dock_info_row(
        ui,
        dock.t,
        Some((Icon::Schedule, dock.t.text_secondary)),
        &crate::i18n::t("profile.disappearing"),
        Some(&ephemeral_value(dock.chat.ephemeral_secs)),
        None,
        dock.t.text_primary,
    )
    .clicked()
    {
        dock.intents.open_disappearing = true;
    }
    if dock_info_row(
        ui,
        dock.t,
        Some((Icon::Shield, dock.t.text_secondary)),
        &crate::i18n::t("profile.chat_lock"),
        Some(&on_off(dock.chat.locked)),
        None,
        dock.t.text_primary,
    )
    .clicked()
    {
        dock.intents.open_chat_lock = true;
    }
    if dock_info_row(
        ui,
        dock.t,
        Some((Icon::Lock, dock.t.text_secondary)),
        &crate::i18n::t("profile.encryption"),
        Some(&crate::i18n::t("profile.encryption_more")),
        None,
        dock.t.text_primary,
    )
    .clicked()
    {
        dock.intents.open_verify = true;
    }
    dock_separator(ui, dock.t);
}

pub(crate) fn draw_profile_group_community(ui: &mut egui::Ui, dock: &mut ProfileDockCtx) {
    if let Some(name) = &dock.chat.community {
        let name = name.clone();
        dock_card_section(ui, dock.t, &crate::i18n::t("profile.community"), None, |ui| {
            dock_prose(ui, |ui| {
                ui.label(
                    RichText::new(format!("Community · {name}"))
                        .size(12.0)
                        .color(rgb(dock.t.text_secondary)),
                );
            });
            ui.add_space(SP_1);
            for (i, (id, title)) in dock.siblings.iter().enumerate() {
                if i > 0 {
                    dock_separator(ui, dock.t);
                }
                if dock_row(
                    ui,
                    dock.t,
                    Some((Icon::Group, dock.t.text_secondary)),
                    title,
                    dock.t.text_primary,
                    true,
                )
                .clicked()
                {
                    dock.open_sibling = Some(*id);
                }
            }
        });
    }
}

/// Live group management entry rows (live chats only): the
/// management blocks themselves live on drilled sub-pages of
/// the dock (group settings, invite link, reported messages,
/// member requests), the native placement, instead of
/// stacking as cards in the info body.
pub(crate) fn draw_profile_group_management(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
) {
    if app.session.live.is_none() {
        ui.add_space(SP_3);
        ui.label(
            RichText::new(crate::i18n::t("profile.group_management_live_only"))
                .size(12.0)
                .color(rgb(dock.t.text_faint)),
        );
        return;
    }
    let approval_on = app.panels.groups.approval.get(&dock.chat.id).copied().unwrap_or(false);
    let own_admin = app.panels.groups.own_admin.get(&dock.chat.id).copied().unwrap_or(false);
    dock_separator(ui, dock.t);
    if dock_info_row(
        ui,
        dock.t,
        Some((Icon::Settings, dock.t.text_secondary)),
        &crate::i18n::t("profile.group_settings"),
        None,
        None,
        dock.t.text_primary,
    )
    .clicked()
    {
        dock.intents.open_group_page = Some("settings");
    }
    if dock_info_row(
        ui,
        dock.t,
        Some((Icon::Link, dock.t.text_secondary)),
        &crate::i18n::t("profile.invite_link"),
        None,
        None,
        dock.t.text_primary,
    )
    .clicked()
    {
        dock.intents.open_group_page = Some("invite");
    }
    if own_admin
        && dock_info_row(
            ui,
            dock.t,
            Some((Icon::Shield, dock.t.text_secondary)),
            &crate::i18n::t("profile.reported_messages"),
            None,
            None,
            dock.t.text_primary,
        )
        .clicked()
    {
        dock.intents.open_group_page = Some("reported");
    }
    if approval_on
        && dock_info_row(
            ui,
            dock.t,
            Some((Icon::PersonAdd, dock.t.text_secondary)),
            &crate::i18n::t("profile.member_requests"),
            None,
            None,
            dock.t.text_primary,
        )
        .clicked()
    {
        dock.intents.open_group_page = Some("requests");
    }
}

/// One drilled group management page of the dock. The header
/// (back arrow and title) is the dock header's; this draws
/// only the page body.
pub(crate) fn draw_profile_group_page(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
    page: &'static str,
) {
    let approval_on = app.panels.groups.approval.get(&dock.chat.id).copied().unwrap_or(false);
    match page {
        "invite" => draw_profile_group_invite_page(app, ui, dock),
        "reported" => draw_profile_group_reported(app, ui, dock),
        "requests" => draw_profile_group_requests(app, ui, dock, approval_on),
        _ => {
            dock_card_section(ui, dock.t, &crate::i18n::t("profile.group_settings"), None, |ui| {
                draw_profile_group_settings_card(app, ui, dock, approval_on);
            });
        }
    }
}

/// The invite link page: the link the backend last reported
/// for this group as a QR code and as text, with copy (the
/// share action on desktop), share-history-free reset, and
/// an honest loading state until the fetch lands. Opening
/// the page fetches the link; reset asks for a fresh one.
pub(crate) fn draw_profile_group_invite_page(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
) {
    let invite = app
        .panels
        .groups
        .invite_link
        .as_ref()
        .filter(|(id, _)| *id == dock.chat.id)
        .map(|(_, link)| link.clone());
    ui.add_space(SP_3);
    match invite {
        Some(link) => {
            if let Ok(matrix) = backend::qr_matrix(&link) {
                let size = 208.0_f32.min(ui.available_width());
                ui.vertical_centered(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
                    crate::connect::draw_qr_matrix(ui.painter(), rect, &matrix);
                });
                ui.add_space(SP_3);
            }
            dock_prose(ui, |ui| {
                ui.label(RichText::new(link.clone()).size(12.0).color(rgb(dock.t.text_primary)));
            });
            ui.add_space(SP_2);
            ui.horizontal(|ui| {
                if button(ui, dock.t, &crate::i18n::t("profile.copy_link"), Btn::Primary).clicked()
                {
                    ui.ctx().copy_text(link.clone());
                    app.shell.notice = Some(Notice::info(crate::i18n::t("profile.link_copied")));
                }
                if button(ui, dock.t, &crate::i18n::t("profile.reset_link"), Btn::Secondary)
                    .clicked()
                {
                    if let Some(jid) = app.live_jid(dock.chat.id) {
                        app.send_backend(backend::BackendCommand::FetchGroupInviteLink {
                            chat_jid: jid,
                            reset: true,
                        });
                    }
                }
            });
            ui.add_space(SP_2);
            dock_prose(ui, |ui| {
                ui.label(
                    RichText::new(crate::i18n::t("profile.invite_link_caption"))
                        .size(12.0)
                        .color(rgb(dock.t.text_secondary)),
                );
            });
        }
        None => {
            dock_prose(ui, |ui| {
                ui.label(
                    RichText::new(crate::i18n::t("profile.invite_link_loading"))
                        .size(12.0)
                        .color(rgb(dock.t.text_secondary)),
                );
            });
            ui.add_space(SP_2);
            if button(ui, dock.t, &crate::i18n::t("profile.show_link"), Btn::Secondary).clicked()
            {
                if let Some(jid) = app.live_jid(dock.chat.id) {
                    app.send_backend(backend::BackendCommand::FetchGroupInviteLink {
                        chat_jid: jid,
                        reset: false,
                    });
                }
            }
        }
    }
}

/// The group settings card, in order: photo, name and description,
/// add participant, share history, invite link, membership approval
/// and mode rows, and the member label.
pub(crate) fn draw_profile_group_settings_card(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
    approval_on: bool,
) {
    draw_profile_group_photo(app, ui, dock);
    draw_profile_group_name_desc(app, ui, dock);
    draw_profile_group_add_member(app, ui, dock);
    draw_profile_group_share_history(app, ui, dock);
    ui.add_space(SP_3);
    if dock_info_row(
        ui,
        dock.t,
        Some((Icon::Link, dock.t.text_secondary)),
        &crate::i18n::t("profile.invite_link"),
        None,
        None,
        dock.t.text_primary,
    )
    .clicked()
    {
        dock.intents.open_group_page = Some("invite");
    }
    draw_profile_group_approval(app, ui, dock, approval_on);
    draw_profile_group_member_label(app, ui, dock);
}

pub(crate) fn draw_profile_group_photo(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
) {
    ui.label(
        RichText::new(crate::i18n::t("profile.group_photo"))
            .size(12.0)
            .color(rgb(dock.t.text_secondary)),
    );
    ui.horizontal(|ui| {
        if button(ui, dock.t, &crate::i18n::t("profile.change_photo"), Btn::Secondary).clicked() {
            dock.group_photo_pick = true;
        }
        if dock.header_photo.is_some()
            && button(ui, dock.t, &crate::i18n::t("profile.remove_photo"), Btn::Secondary).clicked()
        {
            app.shell.ui_confirm = Some(UiConfirm::RemoveGroupPhoto {
                chat_id: dock.chat.id,
                name: dock.chat.title.clone(),
            });
        }
    });
}

pub(crate) fn draw_profile_group_name_desc(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
) {
    ui.add_space(SP_2);
    ui.label(
        RichText::new(crate::i18n::t("profile.name_label"))
            .size(12.0)
            .color(rgb(dock.t.text_secondary)),
    );
    text_field(ui, dock.t, &mut app.panels.group_subject_edit, "", ui.available_width());
    ui.label(
        RichText::new(crate::i18n::t("profile.description_label"))
            .size(12.0)
            .color(rgb(dock.t.text_secondary)),
    );
    text_field(ui, dock.t, &mut app.panels.group_desc_edit, "", ui.available_width());
    ui.label(
        RichText::new("Leave the description empty to keep the current one.")
            .size(10.0)
            .color(rgb(dock.t.text_faint)),
    );
    ui.add_space(SP_2);
    ui.horizontal(|ui| {
        if button(ui, dock.t, &crate::i18n::t("profile.save_group_info"), Btn::Secondary).clicked()
        {
            app.save_group_info(dock.chat.id);
        }
    });
}

pub(crate) fn draw_profile_group_add_member(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
) {
    ui.add_space(SP_3);
    ui.label(
        RichText::new(crate::i18n::t("profile.add_participant"))
            .size(12.0)
            .color(rgb(dock.t.text_secondary)),
    );
    // The button keeps its natural size on
    // the right; the field flexes into the
    // width that remains.
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), 40.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if button(ui, dock.t, "Add", Btn::Secondary).clicked() {
                app.group_participant_op(dock.chat.id, None, backend::ParticipantOp::Add);
            }
            let w = ui.available_width();
            text_field(
                ui,
                dock.t,
                &mut app.panels.add_participant_input,
                "Phone number or address",
                w,
            );
        },
    );
}

pub(crate) fn draw_profile_group_share_history(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
) {
    ui.add_space(SP_3);
    // Share recent messages with new
    // dock.members (row 64): the switch arms
    // the add above; the records ride
    // the add command itself.
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), 28.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            let mut on = app.panels.groups.share_history;
            crate::widgets::switch(ui, &mut on, dock.t);
            if on != app.panels.groups.share_history {
                app.panels.groups.share_history = on;
            }
            ui.label(
                RichText::new(crate::i18n::t("profile.share_history"))
                    .size(12.0)
                    .color(rgb(dock.t.text_primary)),
            );
        },
    );
    ui.label(
        RichText::new(crate::i18n::t("profile.share_history_caption"))
            .size(10.0)
            .color(rgb(dock.t.text_faint)),
    );
    if app.panels.groups.history_retry_chat == Some(dock.chat.id) {
        ui.add_space(SP_2);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(crate::i18n::t("profile.history_failed"))
                    .size(12.0)
                    .color(rgb(dock.t.text_secondary)),
            );
            if button(ui, dock.t, &crate::i18n::t("profile.history_retry"), Btn::Secondary)
                .clicked()
            {
                if let Some(jid) = app.live_jid(dock.chat.id) {
                    app.send_backend(backend::BackendCommand::RetryGroupHistoryShare {
                        chat_jid: jid,
                    });
                }
            }
        });
    }
}

pub(crate) fn draw_profile_group_approval(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
    approval_on: bool,
) {
    ui.add_space(SP_3);
    // Membership approval switch (the
    // requests themselves get their own
    // section below, when approval is on).
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), 28.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            let mut on = approval_on;
            crate::widgets::switch(ui, &mut on, dock.t);
            if on != approval_on {
                if let Some(jid) = app.live_jid(dock.chat.id) {
                    app.send_backend(backend::BackendCommand::SetMembershipApproval {
                        chat_jid: jid,
                        enabled: on,
                    });
                }
            }
            ui.label(
                RichText::new(crate::i18n::t("profile.approve_members"))
                    .size(12.0)
                    .color(rgb(dock.t.text_primary)),
            );
        },
    );
    draw_group_mode_rows(app, dock.chat.id, dock.t, ui);
    draw_group_permission_rows(app, dock.chat.id, dock.t, ui);
}

pub(crate) fn draw_profile_group_member_label(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
) {
    // Your member label in this group
    // (row 65): the label other dock.members
    // see on your roster row. The draft
    // seeds from the label the backend
    // last reported for this group;
    // saving an empty field clears it.
    if app.panels.groups.member_label_draft_chat != Some(dock.chat.id) {
        app.panels.groups.member_label_draft =
            app.panels.groups.own_member_labels.get(&dock.chat.id).cloned().unwrap_or_default();
        app.panels.groups.member_label_draft_chat = Some(dock.chat.id);
    }
    ui.label(
        RichText::new(crate::i18n::t("profile.member_label"))
            .size(12.0)
            .color(rgb(dock.t.text_secondary)),
    );
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), 40.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            let pending = app.panels.groups.member_label_pending == Some(dock.chat.id);
            let unchanged = app.panels.groups.member_label_draft.trim()
                == app
                    .panels
                    .groups
                    .own_member_labels
                    .get(&dock.chat.id)
                    .map_or("", String::as_str);
            ui.add_enabled_ui(!pending && !unchanged, |ui| {
                if button(ui, dock.t, &crate::i18n::t("profile.member_label_save"), Btn::Secondary)
                    .clicked()
                {
                    app.set_own_member_label(dock.chat.id);
                }
            });
            let w = ui.available_width();
            text_field(
                ui,
                dock.t,
                &mut app.panels.groups.member_label_draft,
                &crate::i18n::t("profile.member_label_hint"),
                w,
            );
        },
    );
}

pub(crate) fn draw_profile_group_reported(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
) {
    if app.panels.groups.own_admin.get(&dock.chat.id).copied().unwrap_or(false) {
        if !app.panels.groups.reported_requested.contains(&dock.chat.id) {
            app.panels.groups.reported_requested.insert(dock.chat.id);
            if let Some(jid) = app.live_jid(dock.chat.id) {
                // The fetch-once mark stands
                // only when the command
                // actually left:
                // a dead channel removes it
                // and records the failure, so
                // the section's Retry
                // affordance renders.
                if !app.send_backend_outcome(backend::BackendCommand::FetchReportedMessages {
                    chat_jid: jid,
                }) {
                    app.panels.groups.reported_requested.remove(&dock.chat.id);
                    app.panels.groups.reported_error =
                        Some((dock.chat.id, crate::i18n::t("notice.dispatch_failed")));
                }
            }
        }
        let reported_rows = app
            .panels
            .groups
            .reported
            .as_ref()
            .filter(|(id, _)| *id == dock.chat.id)
            .map(|(_, rows)| rows.clone());
        let reported_error = app
            .panels
            .groups
            .reported_error
            .as_ref()
            .filter(|(id, _)| *id == dock.chat.id)
            .map(|(_, message)| message.clone());
        dock_card_section(ui, dock.t, &crate::i18n::t("profile.reported_messages"), None, |ui| {
            draw_profile_group_reported_card(app, ui, dock, &reported_rows, &reported_error);
        });
    }
}

pub(crate) fn draw_profile_group_reported_card(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
    reported_rows: &Option<Vec<crate::state::ReportedRow>>,
    reported_error: &Option<String>,
) {
    if let Some(message) = &reported_error {
        ui.label(RichText::new(message.clone()).size(12.0).color(rgb(dock.t.text_secondary)));
        if button(ui, dock.t, &crate::i18n::t("profile.reported_retry"), Btn::Secondary).clicked() {
            app.panels.groups.reported_error = None;
            app.panels.groups.reported_requested.remove(&dock.chat.id);
        }
    } else if let Some(rows) = &reported_rows {
        if rows.is_empty() {
            ui.label(
                RichText::new(crate::i18n::t("profile.reported_empty"))
                    .size(12.0)
                    .color(rgb(dock.t.text_faint)),
            );
        }
        for row in rows {
            match &row.snippet {
                Some((sender, body)) => {
                    ui.label(
                        RichText::new(format!("{sender}: {body}"))
                            .size(12.0)
                            .color(rgb(dock.t.text_primary)),
                    );
                }
                None => {
                    ui.label(
                        RichText::new(crate::i18n::t("profile.reported_not_on_device"))
                            .size(12.0)
                            .color(rgb(dock.t.text_secondary)),
                    );
                }
            }
            if !row.reporters.is_empty() {
                ui.label(
                    RichText::new(crate::i18n::tf(
                        "profile.reported_by",
                        "names",
                        &row.reporters.join(", "),
                    ))
                    .size(10.0)
                    .color(rgb(dock.t.text_faint)),
                );
            }
            ui.add_space(SP_1);
        }
    } else {
        ui.label(
            RichText::new(crate::i18n::t("profile.reported_loading"))
                .size(12.0)
                .color(rgb(dock.t.text_faint)),
        );
    }
}

pub(crate) fn draw_profile_group_requests(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
    approval_on: bool,
) {
    if approval_on {
        dock_card_section(ui, dock.t, &crate::i18n::t("profile.member_requests"), None, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(DOCK_LABEL_X);
                if button(ui, dock.t, &crate::i18n::t("profile.review_requests"), Btn::Secondary)
                    .clicked()
                {
                    if let Some(jid) = app.live_jid(dock.chat.id) {
                        app.send_backend(backend::BackendCommand::FetchJoinRequests {
                            chat_jid: jid,
                        });
                    }
                }
            });
            let requests = app
                .panels
                .groups
                .join_requests
                .as_ref()
                .filter(|(id, _)| *id == dock.chat.id)
                .map(|(_, rows)| rows.clone());
            if let Some(rows) = requests {
                if rows.is_empty() {
                    ui.label(
                        RichText::new(crate::i18n::t("profile.no_requests"))
                            .size(10.0)
                            .color(rgb(dock.t.text_faint)),
                    );
                }
                for (jid, name) in rows {
                    ui.horizontal(|ui| {
                        draw_profile_group_request_row(app, ui, dock, &jid, &name);
                    });
                }
            }
        });
    }
}

pub(crate) fn draw_profile_group_request_row(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
    jid: &str,
    name: &str,
) {
    // The name is a truncating
    // galley bounded by both
    // buttons' reserve: an
    // unbounded
    // label pushes Reject off
    // the dock row.
    let approve_label = crate::i18n::t("profile.approve");
    let reject_label = crate::i18n::t("profile.reject");
    let spacing = ui.spacing().item_spacing.x;
    let name_max = (ui.available_width()
        - crate::widgets::button_width(ui, &approve_label)
        - spacing
        - crate::widgets::button_width(ui, &reject_label)
        - spacing)
        .max(0.0);
    let mut job = egui::text::LayoutJob::single_section(
        name.to_string(),
        egui::TextFormat {
            font_id: egui::FontId::proportional(12.0),
            color: rgb(dock.t.text_primary),
            ..Default::default()
        },
    );
    job.wrap =
        egui::text::TextWrapping::from_wrap_mode_and_width(egui::TextWrapMode::Truncate, name_max);
    let galley = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    ui.painter().galley(rect.min, galley, rgb(dock.t.text_primary));
    if button(ui, dock.t, &approve_label, Btn::Primary).clicked() {
        if let Some(gjid) = app.live_jid(dock.chat.id) {
            app.send_backend(backend::BackendCommand::ReviewJoinRequest {
                chat_jid: gjid,
                participant: jid.to_string(),
                approve: true,
            });
        }
    }
    if button(ui, dock.t, &reject_label, Btn::Secondary).clicked() {
        if let Some(gjid) = app.live_jid(dock.chat.id) {
            app.send_backend(backend::BackendCommand::ReviewJoinRequest {
                chat_jid: gjid,
                participant: jid.to_string(),
                approve: false,
            });
        }
    }
}

//! The info dock's drilled sub-pages that are not shared
//! panels: this chat's starred messages and the chat lock
//! page. Native drills both inside the dock (a back arrow
//! returns to the info body); they used to leave the dock
//! entirely (the global starred screen) or flip in place
//! with no page at all (chat lock). The group info panel's
//! settings rows live here too, as `group_settings_rows`,
//! so the dock draw stays under its legacy line ceiling.

use super::dock::{
    dock_info_row, dock_prose, dock_separator, dock_toggle_row, ephemeral_value, on_off,
};
use crate::empty_states::composed as empty;
use crate::icons::Icon;
use crate::theme::{rgb, SP_2, SP_3, SP_SECTION, TEXT_BODY};
use core::theme::Tokens;
use eframe::egui::{self, RichText};

/// What a dock sub-page asks the panel to do after it draws.
#[derive(Default)]
pub(super) struct DockSubpageActions {
    /// A starred entry was clicked: locate this message in
    /// the conversation and close the dock onto it.
    pub open_message: Option<u64>,
}

/// The starred-messages page of the dock: the starred
/// entries of this chat only, newest first, from the same
/// source the profile body counts. A click lands in
/// `actions.open_message`; the panel locates the message
/// and closes the dock, the way the global starred panel's
/// rows behave for the already-open chat.
pub(super) fn starred_dock_body(
    ui: &mut egui::Ui,
    t: Tokens,
    messages: &[core::model::Message],
    actions: &mut DockSubpageActions,
) {
    let entries: Vec<&core::model::Message> = core::filter::starred_in_messages(messages);
    if entries.is_empty() {
        empty(ui, t, Icon::Star, "profile.starred_empty", "starred.empty_caption");
        return;
    }
    ui.add_space(SP_2);
    for (i, msg) in entries.iter().enumerate() {
        if i > 0 {
            dock_separator(ui, t);
        }
        if starred_entry_row(ui, t, msg) {
            actions.open_message = Some(msg.id);
        }
    }
}

/// One starred entry: the sender and date line, then the
/// message text. Returns whether the row was clicked.
fn starred_entry_row(ui: &mut egui::Ui, t: Tokens, msg: &core::model::Message) -> bool {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 58.0), egui::Sense::click());
    let base = super::dock::dock_card_fill(t);
    let hov = crate::anim::hover_factor(ui, ("dock_starred", msg.id), resp.hovered());
    let press =
        crate::anim::press_factor(ui, ("dock_starred", msg.id), resp.is_pointer_button_down_on());
    if hov > 0.001 || press > 0.001 {
        let fill = crate::widgets::wash_fill(
            base,
            core::theme::hover_step(base),
            core::theme::pressed_step(base),
            hov,
            press,
        );
        ui.painter().rect_filled(rect, egui::CornerRadius::same(t.radius.small), rgb(fill));
    }
    let sender = msg.sender.clone().unwrap_or_else(|| crate::i18n::t("profile.you"));
    let meta = format!("{}  ·  {}", sender, crate::starred::compact_date(msg));
    // The meta line truncates inside the row like the
    // snippet below it: a long sender name must not paint
    // past the dock edge.
    let mut meta_job = egui::text::LayoutJob::single_section(
        meta.clone(),
        egui::TextFormat {
            font_id: egui::FontId::proportional(11.5),
            color: rgb(t.text_secondary),
            ..Default::default()
        },
    );
    meta_job.wrap = egui::text::TextWrapping::from_wrap_mode_and_width(
        egui::TextWrapMode::Truncate,
        (width - 32.0).max(0.0),
    );
    let meta_galley = ui.painter().layout_job(meta_job);
    let meta_y = rect.top() + 12.0 - meta_galley.size().y / 2.0;
    ui.painter().galley(egui::pos2(rect.left() + 16.0, meta_y), meta_galley, rgb(t.text_secondary));
    // The row's text is the global Starred panel's snippet,
    // not the raw body: a deleted or view-once message keeps
    // its surviving body in the field, and painting it here
    // would undo the redaction the panel applies.
    let mut job = egui::text::LayoutJob::single_section(
        crate::starred::snippet(msg),
        egui::TextFormat {
            font_id: crate::theme::medium(TEXT_BODY),
            color: rgb(t.text_primary),
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::from_wrap_mode_and_width(
        egui::TextWrapMode::Truncate,
        (width - 32.0).max(0.0),
    );
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        egui::pos2(rect.left() + 16.0, rect.top() + 24.0),
        galley,
        rgb(t.text_primary),
    );
    let row_label = format!("{}, {}", meta, crate::starred::snippet(msg));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, row_label.clone()));
    if resp.has_focus() {
        crate::widgets::paint_row_focus_ring(ui, t, rect);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The chat lock page of the dock: the explanation of what
/// the lock does in this client, then the switch row. The
/// switch flips through `intents.toggle_lock`, the same lock
/// entry point every surface uses (it runs the create-code
/// prompt first when no lock code exists).
pub(super) fn chat_lock_body(
    ui: &mut egui::Ui,
    t: Tokens,
    locked: bool,
    intents: &mut super::ProfileIntents,
) {
    ui.add_space(SP_3);
    dock_prose(ui, |ui| {
        ui.label(
            RichText::new(crate::i18n::t("profile.chat_lock_body"))
                .size(12.5)
                .color(rgb(t.text_secondary)),
        );
    });
    ui.add_space(SP_SECTION);
    if dock_toggle_row(
        ui,
        t,
        Some((Icon::Shield, t.text_secondary)),
        &crate::i18n::t("profile.chat_lock"),
        locked,
    ) {
        intents.toggle_lock = true;
    }
}

/// The group info panel's settings rows, in native order:
/// Starred messages, Notification settings, Encryption,
/// Disappearing messages, Chat lock. The chat theme row
/// native puts second is deferred by the owner, so it stays
/// absent. The notification entry is a settings row, not a
/// switch: it opens the notifications page, and the mute
/// toggle lives on that page.
pub(super) fn group_settings_rows(
    ui: &mut egui::Ui,
    t: Tokens,
    ephemeral_secs: u32,
    locked: bool,
    muted: bool,
    intents: &mut super::ProfileIntents,
) {
    if dock_info_row(
        ui,
        t,
        Some((Icon::Star, t.text_secondary)),
        &crate::i18n::t("profile.starred_messages"),
        None,
        None,
        t.text_primary,
    )
    .clicked()
    {
        intents.open_starred = true;
    }
    let bell_icon = if muted { Icon::BellOff } else { Icon::Bell };
    if dock_info_row(
        ui,
        t,
        Some((bell_icon, t.text_secondary)),
        &crate::i18n::t("profile.notification_settings"),
        None,
        None,
        t.text_primary,
    )
    .clicked()
    {
        intents.open_notifications = true;
    }
    if dock_info_row(
        ui,
        t,
        Some((Icon::Lock, t.text_secondary)),
        &crate::i18n::t("profile.encryption"),
        Some(&crate::i18n::t("profile.encryption_more")),
        None,
        t.text_primary,
    )
    .clicked()
    {
        intents.open_verify = true;
    }
    if dock_info_row(
        ui,
        t,
        Some((Icon::Schedule, t.text_secondary)),
        &crate::i18n::t("profile.disappearing"),
        Some(&ephemeral_value(ephemeral_secs)),
        None,
        t.text_primary,
    )
    .clicked()
    {
        intents.open_disappearing = true;
    }
    if dock_info_row(
        ui,
        t,
        Some((Icon::Shield, t.text_secondary)),
        &crate::i18n::t("profile.chat_lock"),
        Some(&on_off(locked)),
        None,
        t.text_primary,
    )
    .clicked()
    {
        intents.open_chat_lock = true;
    }
}

/// The notifications page of the dock: the explanation of
/// what muting does in this client, then the switch row. The
/// switch flips through `intents.toggle_mute`, the same mute
/// entry point every surface uses (the backend mute is a
/// plain on/off, so the page carries no duration picker).
pub(super) fn notifications_body(
    ui: &mut egui::Ui,
    t: Tokens,
    muted: bool,
    intents: &mut super::ProfileIntents,
) {
    ui.add_space(SP_3);
    dock_prose(ui, |ui| {
        ui.label(
            RichText::new(crate::i18n::t("profile.notifications_body"))
                .size(12.5)
                .color(rgb(t.text_secondary)),
        );
    });
    ui.add_space(SP_SECTION);
    let bell_icon = if muted { Icon::BellOff } else { Icon::Bell };
    if dock_toggle_row(
        ui,
        t,
        Some((bell_icon, t.text_secondary)),
        &crate::i18n::t("profile.mute_notifications"),
        muted,
    ) {
        intents.toggle_mute = true;
    }
}

/// The verify-security-code panel body. It paints only real
/// safety-number material: the backend exposes no safety
/// number for any chat in demo or live mode today, so the
/// caller passes `None` and the panel carries the honest
/// empty state below instead of an invented code or QR. When
/// the backend learns to report a safety number, pass its 60
/// digits here and the panel renders the native layout: the
/// code in three lines of four five-digit groups under a
/// white disc. Latent gap, recorded: the disc's QR paint is
/// NOT implemented yet, so a future `Some` renders the digits
/// over an empty disc until QR drawing lands with real
/// material; never claim the panel complete from digits
/// alone.
pub(crate) fn verify_body(
    ui: &mut egui::Ui,
    t: Tokens,
    chat_title: &str,
    own_chat: bool,
    code: Option<&[String; 12]>,
) {
    ui.add_space(SP_SECTION);
    match code {
        Some(groups) => {
            // The white disc the QR sits in on the native panel.
            ui.vertical_centered(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(208.0, 208.0), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 104.0, egui::Color32::WHITE);
            });
            ui.add_space(SP_3);
            ui.vertical_centered(|ui| {
                for line in 0..3 {
                    let text = groups[line * 4..line * 4 + 4].join("  ");
                    ui.label(RichText::new(text).size(15.0).color(rgb(t.text_primary)));
                }
            });
        }
        None => {
            ui.vertical_centered(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(96.0, 96.0), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 48.0, rgb(t.bg_panel_alt));
                crate::icons::draw(
                    ui.painter(),
                    Icon::Lock,
                    rect.center(),
                    32.0,
                    rgb(t.text_secondary),
                    rgb(t.bg_panel_alt),
                );
            });
        }
    }
    ui.add_space(SP_3);
    // The prose matches what is actually on the panel: with
    // material, the native scan-and-compare text; without it,
    // the pending text, which never points at numbers or a
    // code that are not there.
    let text = match (code.is_some(), own_chat) {
        (true, true) => crate::i18n::t("profile.verify_self"),
        (true, false) => crate::i18n::tf("profile.verify_other", "name", chat_title),
        (false, true) => crate::i18n::t("profile.verify_self_pending"),
        (false, false) => crate::i18n::tf("profile.verify_other_pending", "name", chat_title),
    };
    dock_prose(ui, |ui| {
        ui.label(RichText::new(text).size(12.0).color(rgb(t.text_secondary)));
    });
}

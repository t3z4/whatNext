//! Conversation menus and dialogs: the message context menu, the reaction picker, message info, and the rich-message menu.

/// Where the message context menu hangs from its anchor
/// bubble: the pivot corner for the menu's area and the point
/// that corner lands on. The menu prefers to hang below the
/// bubble's top-right corner; when the space below cannot
/// hold it, it flips above the bubble; when neither side
/// fits whole, it hangs below with its bottom clamped to the
/// window. The horizontal edge stays inside the window with
/// an 8 px margin on both sides.
fn menu_placement(
    anchor: egui::Rect,
    content: egui::Rect,
    size: egui::Vec2,
) -> (Align2, egui::Pos2) {
    let mut x = anchor.right() - 4.0;
    if x - size.x < content.left() + 8.0 {
        x = content.left() + 8.0 + size.x;
    }
    if x > content.right() - 8.0 {
        x = content.right() - 8.0;
    }
    let below_y = anchor.top() + 4.0;
    if below_y + size.y <= content.bottom() - 8.0 {
        (Align2::RIGHT_TOP, egui::pos2(x, below_y))
    } else if anchor.top() - 4.0 - size.y >= content.top() + 8.0 {
        (Align2::RIGHT_BOTTOM, egui::pos2(x, anchor.top() - 4.0))
    } else {
        let y = (content.bottom() - 8.0 - size.y).max(content.top() + 8.0);
        (Align2::RIGHT_TOP, egui::pos2(x, y))
    }
}

/// The attach menu's bottom-left anchor point: the
/// composer's left edge, one gap above the measured
/// composer stack's top (screen bottom minus the lift
/// minus the stack height). The menu is bottom-pivoted on
/// this point, so its own height never needs estimating
/// and a multi-line draft pushes it up clear of the text.
/// Pure, so the anchoring rule is testable without a frame.
fn attach_menu_anchor(left: f32, screen_bottom: f32, stack_h: f32) -> egui::Pos2 {
    egui::pos2(
        left,
        screen_bottom
            - crate::conversation::COMPOSER_LIFT
            - stack_h
            - crate::tokens::attach::MENU_COMPOSER_GAP,
    )
}

/// Where the reaction pill hangs from its bubble: centred
/// on the bubble, directly above it; when the space above
/// cannot hold the pill it flips directly below the bubble.
/// The horizontal centre stays inside the window with an
/// 8 px margin on both sides. Pure, so the anchoring rule
/// is testable without a frame.
fn reaction_pill_placement(
    anchor: egui::Rect,
    content: egui::Rect,
    size: egui::Vec2,
) -> (Align2, egui::Pos2) {
    let half = size.x / 2.0;
    let lo = content.left() + 8.0 + half;
    let hi = content.right() - 8.0 - half;
    // On a window narrower than the pill (the expanded grid
    // on a very small window) the clamp range inverts and
    // clamp would panic: centre the pill on the window
    // instead, it overflows both margins equally.
    let x = if lo <= hi { anchor.center().x.clamp(lo, hi) } else { content.center().x };
    if anchor.top() - 6.0 - size.y >= content.top() + 8.0 {
        (Align2::CENTER_BOTTOM, egui::pos2(x, anchor.top() - 6.0))
    } else {
        (Align2::CENTER_TOP, egui::pos2(x, anchor.bottom() + 6.0))
    }
}

/// One level of leaving inside the new-chat panel: from the
/// picker step the panel closes, from any sub-step it goes
/// back to the picker. The Escape key and the header's back
/// button mean the same thing and share this.
fn panel_back_or_close(step: crate::state::NewChatStep, close: &mut bool, back: &mut bool) {
    if step == crate::state::NewChatStep::Picker {
        *close = true;
    } else {
        *back = true;
    }
}

use super::*;
use crate::conversation::{mute_apply, mute_sheet, pin_sheet};
use crate::state::MenuChoice;

mod menu_rows;
mod new_chat;
pub(crate) use new_chat::{new_chat_section_key, new_chat_seed};

/// One message-info state row: the receipt's glyph from the
/// shared icon font beside its word, never a text checkmark.
fn receipt_state_row(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    icon: crate::icons::Icon,
    color: core::theme::Rgb,
    text: &str,
) {
    ui.horizontal(|ui| {
        let (rect, _) = ui
            .allocate_exact_size(egui::Vec2::splat(crate::icons::SIZE_BADGE), egui::Sense::hover());
        crate::icons::draw(
            ui.painter(),
            icon,
            rect.center(),
            crate::icons::SIZE_BADGE,
            rgb(color),
            rgb(t.bg_panel),
        );
        ui.label(RichText::new(text).size(tokens::TEXT_CAPTION).color(rgb(t.text_secondary)));
    });
}

// The message-info receipt sections (Read by / Played by /
// Delivered to, then the message-level status rows) for the
// centred message-info popup. Returns whether anything was
// painted, so the caller knows whether the delivery fallback
// is still owed.

/// The message-info popup header: the title row with its
/// close button, then the message itself as a mini bubble,
/// the way the native popup heads the info with the message
/// it describes. Sets `close` when the button is clicked.
fn message_info_header(ui: &mut egui::Ui, t: core::theme::Tokens, msg: &Message, close: &mut bool) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(crate::i18n::t("menu.message_info"))
                .font(crate::theme::semibold(tokens::rich::ROW_SIZE))
                .color(rgb(t.text_primary)),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if crate::widgets::icon_button(
                ui,
                t,
                crate::icons::Icon::X,
                24.0,
                &crate::i18n::t("common.close"),
                None,
            )
            .clicked()
            {
                *close = true;
            }
        });
    });
    ui.add_space(SP_2);
    // The message preview: the message
    // itself as a mini bubble, the way the
    // native popup heads the info with the
    // message it describes.
    egui::Frame::new()
        .fill(rgb(t.bubble_out))
        .corner_radius(CornerRadius::same(t.radius.micro))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.label(
                RichText::new(msg.preview_text())
                    .size(tokens::rich::BODY_SIZE)
                    .color(rgb(t.text_primary)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                ui.label(
                    RichText::new(msg.time.clone())
                        .size(tokens::rich::META_SIZE)
                        .color(rgb(t.text_faint)),
                );
            });
        });
    ui.add_space(SP_2);
}

fn message_info_receipt_sections(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    sections: &MessageInfoSections,
) -> bool {
    let mut any_section = false;
    for (key, rows, icon, color) in [
        ("menu.read_by", &sections.read_by, crate::icons::Icon::DoneAll, t.tick_read),
        ("menu.played_by", &sections.played_by, crate::icons::Icon::Play, t.text_faint),
        ("menu.delivered_to", &sections.delivered_to, crate::icons::Icon::DoneAll, t.text_faint),
    ] {
        if rows.is_empty() {
            continue;
        }
        any_section = true;
        ui.label(
            RichText::new(crate::i18n::t(key))
                .size(tokens::TEXT_CAPTION)
                .strong()
                .color(rgb(t.text_secondary)),
        );
        ui.add_space(SP_1);
        for row in rows {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(row.label.clone())
                            .size(tokens::rich::BODY_SIZE)
                            .color(rgb(t.text_primary)),
                    );
                    ui.label(
                        RichText::new(row.at.clone())
                            .size(tokens::rich::META_SIZE)
                            .color(rgb(t.text_faint)),
                    );
                });
                let _ = (icon, color);
            });
            ui.add_space(SP_1);
        }
        ui.add_space(SP_2);
    }
    if !sections.status.is_empty() {
        any_section = true;
        for (kind, at) in &sections.status {
            let (icon, color, word) = match kind {
                backend::ReceiptKind::Sent => {
                    (crate::icons::Icon::Done, t.text_faint, crate::i18n::t("menu.status_sent"))
                }
                backend::ReceiptKind::Delivered => (
                    crate::icons::Icon::DoneAll,
                    t.text_faint,
                    crate::i18n::t("menu.status_delivered"),
                ),
                backend::ReceiptKind::Read | backend::ReceiptKind::ReadSelf => {
                    (crate::icons::Icon::DoneAll, t.tick_read, crate::i18n::t("menu.status_read"))
                }
                backend::ReceiptKind::Played | backend::ReceiptKind::PlayedSelf => {
                    (crate::icons::Icon::Play, t.text_faint, crate::i18n::t("menu.status_played"))
                }
            };
            receipt_state_row(ui, t, icon, color, &format!("{word} \u{b7} {at}"));
        }
        ui.add_space(SP_1);
    }
    any_section
}

/// The message-info fallback: when no receipt sections exist,
/// the delivery state of the message itself as a single row
/// (or the live-only note when even that is unknown).
fn message_info_delivery_fallback(ui: &mut egui::Ui, t: core::theme::Tokens, msg: &Message) {
    let state = match msg.delivery {
        Some(core::model::Delivery::Failed) => {
            Some((crate::icons::Icon::X, t.danger, crate::i18n::t("menu.status_failed")))
        }
        Some(core::model::Delivery::Sending) => Some((
            crate::icons::Icon::Schedule,
            t.text_faint,
            crate::i18n::t("menu.status_sending"),
        )),
        Some(core::model::Delivery::Sent) => {
            Some((crate::icons::Icon::Done, t.text_faint, crate::i18n::t("menu.status_sent")))
        }
        Some(core::model::Delivery::Delivered) => Some((
            crate::icons::Icon::DoneAll,
            t.text_faint,
            crate::i18n::t("menu.status_delivered"),
        )),
        Some(core::model::Delivery::Read) => {
            Some((crate::icons::Icon::DoneAll, t.tick_read, crate::i18n::t("menu.status_read")))
        }
        None => None,
    };
    match state {
        Some((icon, color, word)) => receipt_state_row(ui, t, icon, color, &word),
        None => {
            ui.label(RichText::new("-").size(tokens::TEXT_CAPTION).color(rgb(t.text_secondary)));
        }
    }
    ui.label(
        RichText::new(crate::i18n::t("menu.message_info_live_only"))
            .size(tokens::TEXT_CAPTION)
            .color(rgb(t.text_faint)),
    );
}

/// One per-person row of a message-info section: who, and
/// the receipt's formatted time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InfoPersonRow {
    pub(crate) label: String,
    pub(crate) at: String,
}

/// The message-info sections derived from one message's
/// receipt history. A person row is built only from a
/// receipt entry that carries an actor identity: in a
/// group that is the entry's actor JID, resolved to a
/// display label by the caller; in a direct chat an
/// actor-less entry can only name the chat's one other
/// person, so it takes the peer label the caller passes.
/// Actor-less group entries and every Sent entry carry no
/// per-person identity the data supports, so they stay in
/// `status` as aggregate lines. A person who read (or
/// played) a message is not also listed as merely
/// delivered to.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct MessageInfoSections {
    pub(crate) read_by: Vec<InfoPersonRow>,
    pub(crate) delivered_to: Vec<InfoPersonRow>,
    pub(crate) played_by: Vec<InfoPersonRow>,
    pub(crate) status: Vec<(backend::ReceiptKind, String)>,
}

fn info_push(rows: &mut Vec<InfoPersonRow>, label: String, at: &str) {
    if let Some(row) = rows.iter_mut().find(|r| r.label == label) {
        row.at = at.to_owned();
    } else {
        rows.push(InfoPersonRow { label, at: at.to_owned() });
    }
}

pub(crate) fn derive_info_sections(
    entries: &[crate::state::ReceiptEntry],
    kind: core::model::ChatKind,
    peer_label: Option<&str>,
    resolve: impl Fn(&str) -> String,
) -> MessageInfoSections {
    let mut out = MessageInfoSections::default();
    for entry in entries {
        // The peer fallback names the chat's one other
        // person, which only a direct chat has: requiring
        // Dm explicitly (not merely not-Group) keeps a
        // channel's actor-less receipts from ever being
        // labelled with the channel's own title.
        let person: Option<String> = match &entry.actor {
            Some(actor) => Some(resolve(actor)),
            None if kind == core::model::ChatKind::Dm => peer_label.map(str::to_owned),
            None => None,
        };
        match (entry.kind, person) {
            (backend::ReceiptKind::Read | backend::ReceiptKind::ReadSelf, Some(label)) => {
                info_push(&mut out.read_by, label, &entry.at);
            }
            (backend::ReceiptKind::Played | backend::ReceiptKind::PlayedSelf, Some(label)) => {
                info_push(&mut out.played_by, label, &entry.at);
            }
            (backend::ReceiptKind::Delivered, Some(label)) => {
                info_push(&mut out.delivered_to, label, &entry.at);
            }
            (kind, _) => out.status.push((kind, entry.at.clone())),
        }
    }
    let settled: Vec<String> =
        out.read_by.iter().chain(out.played_by.iter()).map(|r| r.label.clone()).collect();
    out.delivered_to.retain(|r| !settled.contains(&r.label));
    out
}

impl App {
    pub(crate) fn draw_context_menu(&mut self, ctx: &egui::Context) {
        let t = self.shell.tokens;
        // While the menu is open, snapshot its message into temp
        // data: the exit animation keeps drawing the menu for a
        // few frames after `bubble_menu` clears, and by then the
        // id alone no longer says what the menu was for.
        if let Some(msg_id) = self.conversation.bubble_menu {
            if let Some(msg) =
                self.conversation.conversation.iter().find(|m| m.id == msg_id).cloned()
            {
                ctx.data_mut(|d| d.insert_temp(egui::Id::unique("bubble_menu_snap"), msg));
            } else {
                self.conversation.bubble_menu = None;
            }
        }
        let Some(menu_p) =
            crate::anim::popup_phase(ctx, "bubble_menu", self.conversation.bubble_menu.is_some())
        else {
            return;
        };
        let exiting = self.conversation.bubble_menu.is_none();
        let Some(msg) = ctx.data(|d| d.get_temp::<Message>(egui::Id::unique("bubble_menu_snap")))
        else {
            return;
        };
        let mine = msg.sender.is_none();
        let is_text = msg.kind == MessageKind::Text;
        // An edit can only name a message the server already
        // holds: an echo still Sending has not landed yet and
        // a Failed one never did, so neither offers Edit (the
        // edit command is not routed through the chat's send
        // queue; it would race the queued original or name a
        // message that does not exist). `start_edit` refuses
        // the same states as the backstop behind this gate.
        let edit_settled = !matches!(
            msg.delivery,
            Some(core::model::Delivery::Sending | core::model::Delivery::Failed)
        );
        // An event message carries its own actions (edit and
        // cancel for its creator) below; a canceled event
        // offers neither, it can only be read.
        let event_state = match &msg.kind {
            MessageKind::Event { name, canceled, .. } => Some((name.clone(), *canceled)),
            _ => None,
        };
        // A channel update's menu is the subset the channel
        // contract backs: react, copy, and (for the channel's
        // own posts) edit and delete for everyone, plus media
        // save. Reply, forward, star, pin, report and
        // delete-for-me have no channel command behind them,
        // so they are not offered here instead of failing
        // after the click.
        let in_channel = self
            .chatlist
            .chats
            .iter()
            .find(|c| c.id == self.chatlist.selected_chat)
            .is_some_and(|c| c.kind == core::model::ChatKind::Channel);
        // Admin delete (design standard section 24): in a group
        // where my account is an admin, another member's message
        // can be deleted for everyone. The role comes from the
        // backend's own computation over the group metadata;
        // unknown (metadata not fetched yet) never offers it.
        let admin_can_delete = !mine
            && self.live_jid(self.chatlist.selected_chat).is_some_and(|j| j.ends_with("@g.us"))
            && self.panels.groups.own_admin.get(&self.chatlist.selected_chat) == Some(&true);
        // The menu hangs from its message: the stream stores
        // the anchor bubble's rect in temp data beside the
        // snapshot, refreshed every frame the message paints.
        // A menu whose message has not painted since it opened
        // (a programmatic open) has no anchor yet and falls
        // back to the screen centre for that frame.
        let anchor_rect: Option<egui::Rect> = ctx
            .data(|d| d.get_temp::<(u64, egui::Rect)>(egui::Id::unique("bubble_menu_anchor")))
            .filter(|(id, _)| *id == msg.id)
            .map(|(_, rect)| rect);
        // The menu's last painted rect, its own record from
        // the previous frame: it sizes the placement (the flip
        // decision needs the height before this frame paints)
        // and it is the hit area for click-away dismissal.
        let menu_rect_key = egui::Id::unique("bubble_menu_rect");
        let last_rect: Option<egui::Rect> = ctx
            .data(|d| d.get_temp::<(u64, egui::Rect)>(menu_rect_key))
            .filter(|(id, _)| *id == msg.id)
            .map(|(_, rect)| rect);
        let mut close = false;
        // Placement: below the anchor bubble's top-right
        // corner, flipped above it when the space below runs
        // out, clamped inside the window either way. Without
        // an anchor, the historical centre placement.
        let content = ctx.content_rect();
        let menu_size = last_rect.map_or(egui::vec2(244.0, 320.0), |r| r.size());
        let (pivot, anchor_pt) = match anchor_rect {
            Some(anchor) => menu_placement(anchor, content, menu_size),
            None => (Align2::CENTER_CENTER, content.center()),
        };
        // The one menu popup shell draws the menu (fading
        // and scaling in from the anchor point it hangs
        // from, on the house curve; the exit is the same
        // motion, shorter and reversed) and reports Escape
        // and click-away dismissal; the rows below only
        // record the pick. Click-away reads the menu's last
        // painted rect, the way the official client's menus
        // dismiss on an outside tap. The opening click
        // cannot trip it: it landed before the menu
        // existed, and presses on the menu itself are
        // inside the rect. The shell sizes the menu to its
        // content (A1-18), no fixed width.
        let dismiss = last_rect
            .map_or(crate::widgets::MenuDismiss::None, crate::widgets::MenuDismiss::OutsideRect);
        let ((), shown) = crate::widgets::menu_popup(
            ctx,
            t,
            "bubble_menu",
            menu_p,
            exiting,
            crate::widgets::MenuAnchor::Pivot(pivot, anchor_pt),
            anchor_pt,
            dismiss,
            |ui| {
                // The native menu opens with the quick
                // reaction strip, not a React row: a pick
                // applies through the same machinery the
                // anchored picker uses and closes the
                // menu, and the expand affordance hands
                // over to that picker on its full grid.
                // (A failed own message carries no Resend
                // row here: resending lives on the failure
                // notice's Retry action, which calls the
                // same `resend_failed_message`.)
                match menu_rows::reaction_strip(ui, t) {
                    Some(menu_rows::StripPick::React(emoji)) => {
                        self.apply_reaction(msg.id, &emoji);
                        close = true;
                    }
                    Some(menu_rows::StripPick::Expand) => {
                        self.open_reaction_picker(ctx, msg.id);
                        self.conversation.reaction_picker_expanded = true;
                        close = true;
                    }
                    None => {}
                }
                ui.add_space(SP_1);
                if menu_rows::reply_row(self, ui, t, &msg, in_channel) {
                    close = true;
                }
                // The React row opens the same anchored
                // picker the strip's expand affordance
                // opens, on its full grid: the native menu
                // carries both the quick strip and the row.
                if crate::widgets::menu_item_text(ui, t, &crate::i18n::t("menu.react")).clicked() {
                    self.open_reaction_picker(ctx, msg.id);
                    self.conversation.reaction_picker_expanded = true;
                    close = true;
                }
                if is_text
                    && crate::widgets::menu_item_text(ui, t, &crate::i18n::t("menu.copy_text"))
                        .clicked()
                {
                    ui.ctx().copy_text(msg.body.clone());
                    close = true;
                }
                if mine
                    && is_text
                    && edit_settled
                    && crate::widgets::menu_item_text(ui, t, &crate::i18n::t("common.edit"))
                        .clicked()
                {
                    self.start_edit(msg.id);
                    close = true;
                }
                if mine && !in_channel {
                    if let Some((event_name, false)) = &event_state {
                        if crate::widgets::menu_item_text(ui, t, &crate::i18n::t("event.edit"))
                            .clicked()
                        {
                            self.open_event_edit(msg.id);
                            close = true;
                        }
                        if crate::widgets::menu_item_text_danger(
                            ui,
                            t,
                            &crate::i18n::t("event.cancel"),
                        )
                        .clicked()
                        {
                            self.shell.ui_confirm = Some(crate::state::UiConfirm::CancelEvent {
                                chat_id: self.chatlist.selected_chat,
                                msg_id: msg.id,
                                name: event_name.clone(),
                            });
                            close = true;
                        }
                    }
                }
                let is_media = matches!(
                    msg.kind,
                    MessageKind::Image { .. }
                        | MessageKind::Video { .. }
                        | MessageKind::Voice { .. }
                        | MessageKind::Document { .. }
                );
                // View-once media gets neither Forward nor
                // Save: it is viewed once, in place, and the
                // client never offers a way to keep or relay
                // it (the actions refuse as a backstop). An
                // undecryptable placeholder has no content
                // to relay either, so it gets no Forward.
                let view_once = msg.is_view_once();
                if !view_once
                    && msg.kind != MessageKind::Unavailable
                    && !in_channel
                    && crate::widgets::menu_item_text(ui, t, &crate::i18n::t("menu.forward"))
                        .clicked()
                {
                    self.open_forward_picker(msg.id);
                    close = true;
                }
                if !in_channel && msg.starred {
                    if crate::widgets::menu_item_text(ui, t, &crate::i18n::t("menu.unstar"))
                        .clicked()
                    {
                        self.toggle_star_message(msg.id);
                        close = true;
                    }
                } else if !in_channel
                    && crate::widgets::menu_item_text(ui, t, &crate::i18n::t("menu.star")).clicked()
                {
                    self.toggle_star_message(msg.id);
                    close = true;
                }
                if !in_channel && msg.pinned {
                    if crate::widgets::menu_item_text(ui, t, &crate::i18n::t("menu.unpin_message"))
                        .clicked()
                    {
                        self.toggle_pin_message(msg.id, backend::PinDuration::Days7);
                        close = true;
                    }
                } else if !in_channel {
                    // Pinning takes one direct row here:
                    // the row closes the menu and the
                    // follow-up dialog (draw_menu_choice)
                    // offers the three durations the wire
                    // carries, chosen there at pin time.
                    if crate::widgets::menu_item_text(ui, t, &crate::i18n::t("menu.pin_message"))
                        .clicked()
                    {
                        self.conversation.menu_choice =
                            Some(crate::state::MenuChoice::PinDuration {
                                msg_id: msg.id,
                                chat_id: self.chatlist.selected_chat,
                            });
                        close = true;
                    }
                }
                if mine
                    && !in_channel
                    && crate::widgets::menu_item_text(ui, t, &crate::i18n::t("menu.message_info"))
                        .clicked()
                {
                    self.open_message_info(msg.id);
                    close = true;
                }
                if !mine
                    && !in_channel
                    && self.session.live.is_some()
                    && crate::widgets::menu_item_text_danger(ui, t, &crate::i18n::t("menu.report"))
                        .clicked()
                {
                    self.shell.ui_confirm = Some(crate::state::UiConfirm::ReportSpam {
                        chat_id: self.chatlist.selected_chat,
                        msg_id: msg.id,
                        name: msg
                            .sender
                            .clone()
                            .unwrap_or_else(|| crate::i18n::t("menu.this_contact")),
                    });
                    close = true;
                }
                if is_media
                    && !view_once
                    && self.session.live.is_some()
                    && crate::widgets::menu_item_text(ui, t, &crate::i18n::t("menu.save_to_device"))
                        .clicked()
                {
                    self.download_media(msg.id);
                    close = true;
                }
                // One direct Delete row, last in the menu,
                // the official client's shape: the row
                // closes the menu and the follow-up dialog
                // (draw_menu_choice) names each applicable
                // form, and picking one performs it. That
                // dialog is the deletion's only confirmation
                // step: when both forms apply the row is the
                // plain Delete row, and when only one form
                // exists the row names it, but either way the
                // pick in the dialog is what deletes.
                let can_delete_everyone = mine || admin_can_delete;
                let can_delete_for_me = !in_channel;
                if can_delete_everyone && can_delete_for_me {
                    if crate::widgets::menu_item_text_danger(
                        ui,
                        t,
                        &crate::i18n::t("common.delete"),
                    )
                    .clicked()
                    {
                        self.open_delete_forms(msg.id, true, true);
                        close = true;
                    }
                } else if can_delete_everyone
                    && crate::widgets::menu_item_text_danger(
                        ui,
                        t,
                        &crate::i18n::t("menu.delete_for_everyone"),
                    )
                    .clicked()
                {
                    self.open_delete_forms(msg.id, true, false);
                    close = true;
                } else if can_delete_for_me
                    && crate::widgets::menu_item_text_danger(
                        ui,
                        t,
                        &crate::i18n::t("menu.delete_for_me"),
                    )
                    .clicked()
                {
                    self.open_delete_forms(msg.id, false, true);
                    close = true;
                }
                // No trailing Close row: the menu
                // dismisses on Escape or a click away,
                // the native way (both handled by the shell).
            },
        );
        // Record the painted rect for the next frame's
        // placement and click-away dismissal.
        ctx.data_mut(|d| d.insert_temp(menu_rect_key, (msg.id, shown.rect)));
        if close || shown.dismissed {
            self.conversation.bubble_menu = None;
        }
    }

    /// The failed-send disc menu: the two rows the
    /// native error disc offers in place, Resend and Delete,
    /// on the shared menu popup shell. It mirrors the context
    /// menu's shape (snapshot, anchor, last-rect dismissal)
    /// at a smaller size: two rows, no reaction strip, no
    /// other rows. Resend re-dispatches the failed echo
    /// through `resend_failed_message`; a refused resend (no
    /// live session, no bound protocol id) keeps the failure
    /// and its disc, the banner's rule applied here too.
    /// Delete parks the for-me-only delete form: a failed
    /// message never landed on the server, so Delete for
    /// everyone is not offered.
    pub(crate) fn draw_failed_menu(&mut self, ctx: &egui::Context) {
        let t = self.shell.tokens;
        // While the menu is open, snapshot its message into temp
        // data: the exit animation keeps drawing the menu for a
        // few frames after `failed_menu` clears, and by then the
        // id alone no longer says what the menu was for.
        if let Some(msg_id) = self.conversation.failed_menu {
            if let Some(msg) =
                self.conversation.conversation.iter().find(|m| m.id == msg_id).cloned()
            {
                ctx.data_mut(|d| d.insert_temp(egui::Id::unique("failed_menu_snap"), msg));
            } else {
                self.conversation.failed_menu = None;
            }
        }
        let Some(menu_p) =
            crate::anim::popup_phase(ctx, "failed_menu", self.conversation.failed_menu.is_some())
        else {
            return;
        };
        let exiting = self.conversation.failed_menu.is_none();
        let Some(msg) = ctx.data(|d| d.get_temp::<Message>(egui::Id::unique("failed_menu_snap")))
        else {
            return;
        };
        // The menu hangs from its disc: the bubble records the
        // disc rect in temp data, keyed by the message, every
        // frame it paints. A menu whose message has not painted
        // since it opened (a programmatic open) falls back to
        // the bubble anchor, then to the screen centre.
        let anchor_rect: Option<egui::Rect> = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("failed_disc_anchor").with(msg.id)))
            .or_else(|| {
                ctx.data(|d| {
                    d.get_temp::<(u64, egui::Rect)>(egui::Id::unique("bubble_menu_anchor"))
                })
                .filter(|(id, _)| *id == msg.id)
                .map(|(_, rect)| rect)
            });
        let menu_rect_key = egui::Id::unique("failed_menu_rect");
        let last_rect: Option<egui::Rect> = ctx
            .data(|d| d.get_temp::<(u64, egui::Rect)>(menu_rect_key))
            .filter(|(id, _)| *id == msg.id)
            .map(|(_, rect)| rect);
        let mut close = false;
        let content = ctx.content_rect();
        // Two short rows: the placement estimate is the small
        // two-row size, not the context menu's tall default.
        let menu_size = last_rect.map_or(egui::vec2(200.0, 96.0), |r| r.size());
        let (pivot, anchor_pt) = match anchor_rect {
            Some(anchor) => menu_placement(anchor, content, menu_size),
            None => (Align2::CENTER_CENTER, content.center()),
        };
        let dismiss = last_rect
            .map_or(crate::widgets::MenuDismiss::None, crate::widgets::MenuDismiss::OutsideRect);
        let ((), shown) = crate::widgets::menu_popup(
            ctx,
            t,
            "failed_menu",
            menu_p,
            exiting,
            crate::widgets::MenuAnchor::Pivot(pivot, anchor_pt),
            anchor_pt,
            dismiss,
            |ui| {
                if crate::widgets::menu_item_text(ui, t, &crate::i18n::t("menu.resend")).clicked() {
                    self.resend_failed_message(msg.id);
                    close = true;
                }
                if crate::widgets::menu_item_text_danger(ui, t, &crate::i18n::t("common.delete"))
                    .clicked()
                {
                    self.open_delete_forms(msg.id, false, true);
                    close = true;
                }
                // No trailing Close row: the menu dismisses on
                // Escape or a click away, the native way (both
                // handled by the shell).
            },
        );
        ctx.data_mut(|d| d.insert_temp(menu_rect_key, (msg.id, shown.rect)));
        if close || shown.dismissed {
            self.conversation.failed_menu = None;
        }
    }

    /// Parks the DeleteForms choice dialog for one message,
    /// bound to the chat the menu opened in. The dialog is
    /// the deletion's only confirmation step: picking one of
    /// its forms performs it (see `apply_delete_pick`).
    pub(crate) fn open_delete_forms(&mut self, msg_id: u64, everyone: bool, for_me: bool) {
        self.conversation.menu_choice = Some(crate::state::MenuChoice::DeleteForms {
            msg_id,
            chat_id: self.chatlist.selected_chat,
            everyone,
            for_me,
        });
    }

    /// Performs the delete form the DeleteForms choice dialog
    /// picked. That dialog is the deletion's only confirmation
    /// step, the native shape: the menu's Delete row opens it
    /// and picking a form performs it, with no second modal
    /// behind the pick. The pick stays bound to the chat the
    /// dialog opened in, and the everyone form recomputes its
    /// eligibility at pick time with the menu's own rule, so a
    /// pick after a chat switch, or after the account's admin
    /// status was revoked while the dialog was parked,
    /// dispatches nothing.
    pub(crate) fn apply_delete_pick(&mut self, msg_id: u64, chat_id: u64, everyone: bool) {
        if chat_id != self.chatlist.selected_chat {
            return;
        }
        if everyone {
            let eligible =
                self.conversation.conversation.iter().find(|m| m.id == msg_id).is_some_and(|m| {
                    let mine = m.sender.is_none();
                    mine || (!mine
                        && self.live_jid(chat_id).is_some_and(|j| j.ends_with("@g.us"))
                        && self.panels.groups.own_admin.get(&chat_id) == Some(&true))
                });
            if eligible {
                self.delete_for_everyone(msg_id);
            }
        } else {
            self.delete_for_me(msg_id);
        }
    }

    /// The context menu's follow-up choice dialog: the
    /// Delete, Pin and Mute rows park here to offer their
    /// forms and durations; picking one performs it, and
    /// Cancel and the dim around the card walk away. It
    /// wears the confirmation modal's frame language (dim,
    /// elevated card) because it carries the same weight.
    /// The Delete form is the native alert inside that
    /// frame: its choices stack as plain text buttons
    /// under the title, Cancel among them.
    pub(crate) fn draw_menu_choice(&mut self, ctx: &egui::Context) {
        let t = self.shell.tokens;
        // Snapshot the choice while it is open, like the other
        // popups: the exit animation outlives the state.
        if let Some(choice) = self.conversation.menu_choice {
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("menu_choice_snap"), choice));
            // A list pick draws the message's own sections,
            // which the choice enum does not carry: snapshot
            // them alongside, so the exit animation still has
            // the rows after the state clears.
            if let crate::state::MenuChoice::ListPick { msg_id, .. } = choice {
                let data =
                    self.conversation.conversation.iter().find(|m| m.id == msg_id).and_then(|m| {
                        match &m.kind {
                            core::model::MessageKind::ListMsg { sections, .. } => {
                                Some((m.body.clone(), sections.clone()))
                            }
                            _ => None,
                        }
                    });
                if let Some(data) = data {
                    ctx.data_mut(|d| {
                        d.insert_temp(egui::Id::unique("menu_choice_list"), data);
                    });
                }
            }
        }
        let Some(p) =
            crate::anim::popup_phase(ctx, "menu_choice", self.conversation.menu_choice.is_some())
        else {
            return;
        };
        let exiting = self.conversation.menu_choice.is_none();
        let Some(choice) = ctx
            .data(|d| d.get_temp::<crate::state::MenuChoice>(egui::Id::unique("menu_choice_snap")))
        else {
            return;
        };
        let mut cancel = false;
        // Set when a choice branch paints its own Cancel
        // among its rows (the delete alert does): the
        // shared Cancel row below stays off for it.
        let mut cancel_in_branch = false;
        let mut delete_pick: Option<bool> = None;
        let mut pin_pick: Option<backend::PinDuration> = None;
        let mut mute_pick: Option<crate::live::MuteChoice> = None;
        let list_data = ctx.data(|d| {
            d.get_temp::<(String, Vec<core::model::MsgListSection>)>(egui::Id::unique(
                "menu_choice_list",
            ))
        });
        if !exiting && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        }
        if crate::widgets::dialog_backdrop(ctx, "menu_choice", t, p) && !exiting {
            cancel = true;
        }
        // A list pick is not a menu choice dialog: it draws
        // as its own bottom sheet (the native selection
        // sheet), not the centered card the delete, pin and
        // mute choices share.
        if let crate::state::MenuChoice::ListPick { msg_id, chat_id } = choice {
            let pick = self.draw_list_sheet(ctx, t, p, exiting, &list_data, &mut cancel);
            if let Some((row_id, row_title)) = pick {
                self.conversation.menu_choice = None;
                // Bound to the chat the sheet opened in, and
                // revalidated against the live message: the
                // sheet renders from a snapshot, and a message
                // revoked or edited meanwhile must not be
                // answered with a row it no longer offers.
                if chat_id == self.chatlist.selected_chat
                    && self.conversation.conversation.iter().any(|m| {
                        m.id == msg_id
                            && matches!(
                                &m.kind,
                                core::model::MessageKind::ListMsg { sections, .. }
                                    if sections
                                        .iter()
                                        .flat_map(|s| &s.rows)
                                        .any(|r| r.id == row_id)
                            )
                    })
                {
                    self.answer_interactive(msg_id, true, row_id, row_title);
                }
            } else if cancel {
                self.conversation.menu_choice = None;
            }
            return;
        }
        egui::Area::new(egui::Id::unique("menu_choice"))
            .pivot(Align2::CENTER_CENTER)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                if p < 0.999 {
                    ui.set_opacity(p);
                }
                let frame = self.dialog_frame();
                show_popup(frame, t, ui, |ui| {
                    ui.set_width(crate::widgets::dialog_content_width(ctx));
                    ui.add_enabled_ui(!exiting, |ui| match choice {
                        crate::state::MenuChoice::DeleteForms { everyone, for_me, .. } => {
                            crate::widgets::dialog_title(ui, &crate::i18n::t("menu.delete_title"));
                            ui.add_space(SP_2);
                            // The native delete alert is one
                            // dialog whose choices stack as
                            // plain text buttons under the
                            // title, Cancel among them: no
                            // trash glyphs, no separate Cancel
                            // row with an X. Only the
                            // for-everyone form is destructive.
                            if everyone
                                && crate::widgets::menu_item_text_danger(
                                    ui,
                                    t,
                                    &crate::i18n::t("menu.delete_for_everyone"),
                                )
                                .clicked()
                            {
                                delete_pick = Some(true);
                            }
                            if for_me
                                && crate::widgets::menu_item_text(
                                    ui,
                                    t,
                                    &crate::i18n::t("menu.delete_for_me"),
                                )
                                .clicked()
                            {
                                delete_pick = Some(false);
                            }
                            if crate::widgets::menu_item_text(
                                ui,
                                t,
                                &crate::i18n::t("common.cancel"),
                            )
                            .clicked()
                            {
                                cancel = true;
                            }
                            cancel_in_branch = true;
                        }
                        MenuChoice::PinDuration { .. } => pin_sheet(ui, t, &mut pin_pick),
                        MenuChoice::MuteDuration { .. } => mute_sheet(ui, t, &mut mute_pick),
                        MenuChoice::ListPick { .. } => {}
                    });
                    // The delete alert carries its own
                    // Cancel button among the stacked
                    // choices, so the shared Cancel row
                    // below stays off for it; the other
                    // choice dialogs still use it.
                    if !cancel_in_branch {
                        ui.add_space(SP_1);
                        ui.add_enabled_ui(!exiting, |ui| {
                            if crate::widgets::menu_item_icon(
                                ui,
                                t,
                                Some(crate::icons::Icon::X),
                                &crate::i18n::t("common.cancel"),
                                None,
                            )
                            .clicked()
                            {
                                cancel = true;
                            }
                        });
                    }
                });
            });
        match choice {
            crate::state::MenuChoice::DeleteForms { msg_id, chat_id, .. } => {
                if let Some(everyone) = delete_pick {
                    self.conversation.menu_choice = None;
                    self.apply_delete_pick(msg_id, chat_id, everyone);
                } else if cancel {
                    self.conversation.menu_choice = None;
                }
            }
            crate::state::MenuChoice::ListPick { .. } => {}
            crate::state::MenuChoice::PinDuration { msg_id, chat_id } => {
                if let Some(duration) = pin_pick {
                    self.conversation.menu_choice = None;
                    // The intent is pinning, never a blind
                    // toggle: if the message has been pinned
                    // meanwhile (another device) or is gone,
                    // the pick is stale and dispatches nothing
                    // rather than unpinning it.
                    if chat_id == self.chatlist.selected_chat
                        && self
                            .conversation
                            .conversation
                            .iter()
                            .any(|m| m.id == msg_id && !m.pinned)
                    {
                        self.toggle_pin_message(msg_id, duration);
                    }
                } else if cancel {
                    self.conversation.menu_choice = None;
                }
            }
            MenuChoice::MuteDuration { chat_id } => mute_apply(self, chat_id, mute_pick, cancel),
        }
    }

    /// The list message's selection sheet: a bottom-anchored
    /// sheet of its own, the native construction, instead of
    /// the centered choice card. The title heads the sheet
    /// with a close button, each section's rows stack under
    /// the section's heading, and one tap answers. Dismissal
    /// is the close button, the backdrop or Escape; there is
    /// no Cancel row. Returns the picked row, if any.
    fn draw_list_sheet(
        &mut self,
        ctx: &egui::Context,
        t: core::theme::Tokens,
        p: f32,
        exiting: bool,
        list_data: &Option<(String, Vec<core::model::MsgListSection>)>,
        cancel: &mut bool,
    ) -> Option<(String, String)> {
        let mut pick: Option<(String, String)> = None;
        let screen = ctx.content_rect();
        let width = (screen.width() - 32.0).clamp(220.0, 520.0);
        egui::Area::new(egui::Id::unique("list_sheet"))
            .pivot(Align2::CENTER_BOTTOM)
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -16.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                if p < 0.999 {
                    ui.set_opacity(p);
                }
                let frame = self.dialog_frame();
                show_popup(frame, t, ui, |ui| {
                    ui.set_width(width);
                    ui.add_enabled_ui(!exiting, |ui| {
                        if let Some((title, sections)) = list_data {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(title).size(tokens::rich::ROW_SIZE).strong(),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if crate::widgets::icon_button(
                                            ui,
                                            t,
                                            crate::icons::Icon::X,
                                            28.0,
                                            &crate::i18n::t("common.cancel"),
                                            None,
                                        )
                                        .clicked()
                                        {
                                            *cancel = true;
                                        }
                                    },
                                );
                            });
                            ui.add_space(SP_2);
                            egui::ScrollArea::vertical()
                                .max_height((screen.height() * 0.6).max(160.0))
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    for section in sections {
                                        if !section.title.is_empty() {
                                            ui.label(
                                                RichText::new(&section.title)
                                                    .size(tokens::TEXT_CAPTION)
                                                    .color(rgb(t.text_faint)),
                                            );
                                            ui.add_space(SP_1);
                                        }
                                        for row in &section.rows {
                                            if crate::widgets::menu_item_stacked(
                                                ui,
                                                t,
                                                &row.title,
                                                &row.description,
                                            )
                                            .clicked()
                                            {
                                                pick = Some((row.id.clone(), row.title.clone()));
                                            }
                                        }
                                        ui.add_space(SP_1);
                                    }
                                });
                        }
                    });
                });
            });
        pick
    }

    pub(crate) fn draw_reaction_picker(&mut self, ctx: &egui::Context) {
        let t = self.shell.tokens;
        // Snapshot the target while open, like the context
        // menu: the exit animation outlives the state. While
        // the picker is open the stream keeps refreshing the
        // live anchor for its message as the bubble moves
        // (scroll), so adopt that rect into the stored anchor
        // first: the pill tracks its bubble instead of
        // hanging from the rect captured at open time.
        if let Some(id) = self.conversation.reaction_picker_id {
            let live_anchor = ctx
                .data(|d| d.get_temp::<(u64, egui::Rect)>(egui::Id::unique("bubble_menu_anchor")))
                .filter(|(anchor_id, _)| *anchor_id == id)
                .map(|(_, rect)| rect);
            if let Some(rect) = live_anchor {
                self.conversation.reaction_picker_anchor = Some(rect);
            }
            ctx.data_mut(|d| {
                d.insert_temp(egui::Id::unique("reaction_snap"), id);
                d.insert_temp(
                    egui::Id::unique("reaction_anchor_snap"),
                    self.conversation.reaction_picker_anchor,
                );
                d.insert_temp(
                    egui::Id::unique("reaction_expanded_snap"),
                    self.conversation.reaction_picker_expanded,
                );
            });
        }
        let Some(pick_p) = crate::anim::popup_phase(
            ctx,
            "reaction_picker",
            self.conversation.reaction_picker_id.is_some(),
        ) else {
            return;
        };
        let exiting = self.conversation.reaction_picker_id.is_none();
        let Some(msg_id) = ctx.data(|d| d.get_temp::<u64>(egui::Id::unique("reaction_snap")))
        else {
            return;
        };
        let anchor_rect: Option<egui::Rect> = ctx
            .data(|d| d.get_temp::<Option<egui::Rect>>(egui::Id::unique("reaction_anchor_snap")))
            .flatten()
            .or_else(|| {
                // No rect was captured at open time (a
                // programmatic open, e.g. the QA hook): the
                // stream refreshes the same temp anchor for
                // the picker's message while it is open, so
                // adopt the live one.
                ctx.data(|d| {
                    d.get_temp::<(u64, egui::Rect)>(egui::Id::unique("bubble_menu_anchor"))
                })
                .filter(|(id, _)| *id == msg_id)
                .map(|(_, rect)| rect)
            });
        let expanded = ctx
            .data(|d| d.get_temp::<bool>(egui::Id::unique("reaction_expanded_snap")))
            .unwrap_or(false);
        let mut picked: Option<String> = None;
        let mut close = false;
        let mut expand = false;
        if !exiting && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        // Click-away dismissal, the native pill's only close
        // affordance besides picking: a primary press outside
        // the pill's last painted rect closes it. There is no
        // close button in the pill.
        let rect_key = egui::Id::unique("reaction_picker_rect");
        let last_rect: Option<egui::Rect> = ctx.data(|d| d.get_temp::<egui::Rect>(rect_key));
        if !exiting {
            if let Some(rect) = last_rect {
                let pressed_outside = ctx.input(|i| {
                    i.pointer.primary_pressed()
                        && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p))
                });
                if pressed_outside {
                    close = true;
                }
            }
        }
        let content = ctx.content_rect();
        let est_size = if expanded { egui::vec2(336.0, 380.0) } else { egui::vec2(292.0, 52.0) };
        let pill_size = last_rect.map_or(est_size, |r| r.size());
        let (pivot, anchor_pt, transform_origin) = match anchor_rect {
            Some(anchor) => {
                let (pivot, pt) = reaction_pill_placement(anchor, content, pill_size);
                (pivot, pt, pt)
            }
            None => (Align2::CENTER_CENTER, content.center(), content.center()),
        };
        let mut area = egui::Area::new(egui::Id::unique("reaction_picker"))
            .pivot(pivot)
            .order(egui::Order::Foreground);
        area = match anchor_rect {
            Some(_) => area.fixed_pos(anchor_pt),
            None => area.anchor(Align2::CENTER_CENTER, Vec2::ZERO),
        };
        let area_out = area.show(ctx, |ui| {
            if pick_p < 0.999 {
                ui.set_opacity(pick_p);
            }
            show_popup(self.popup_frame(), self.shell.tokens, ui, |ui| {
                ui.add_enabled_ui(!exiting, |ui| {
                    if expanded {
                        ui.set_width(320.0);
                        crate::widgets::show_scroll_area(
                            ui,
                            "reaction_emoji_grid",
                            egui::ScrollArea::vertical().max_height(320.0),
                            |ui| {
                                for group in crate::rich_ui::emoji::GROUPS {
                                    ui.horizontal_wrapped(|ui| {
                                        for (emoji, _name) in group.emoji {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new(*emoji)
                                                            .size(tokens::rich::HEADING_SIZE),
                                                    )
                                                    .frame(false),
                                                )
                                                .clicked()
                                            {
                                                picked = Some((*emoji).to_owned());
                                            }
                                        }
                                    });
                                    ui.add_space(SP_1);
                                }
                            },
                        );
                    } else {
                        ui.horizontal(|ui| {
                            for emoji in QUICK_REACTIONS {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(emoji).size(tokens::rich::HEADING_SIZE),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    picked = Some(emoji.to_owned());
                                }
                            }
                            if crate::widgets::icon_button(
                                ui,
                                t,
                                crate::icons::Icon::Plus,
                                26.0,
                                &crate::i18n::t("menu.react_more"),
                                None,
                            )
                            .clicked()
                            {
                                expand = true;
                            }
                        });
                    }
                });
            });
        });
        ctx.data_mut(|d| d.insert_temp(rect_key, area_out.response.rect));
        crate::anim::menu_transform(
            ctx,
            egui::Id::unique("reaction_picker"),
            transform_origin,
            pick_p,
        );
        if let Some(emoji) = picked {
            self.apply_reaction(msg_id, &emoji);
        } else if expand && !exiting {
            self.conversation.reaction_picker_expanded = true;
        } else if close {
            self.close_reaction_picker();
        }
    }

    /// Opens the message-info popup for a message. The
    /// popup is its own surface: it never takes the dock
    /// slot (owner ruling, 7 Dec 2026: the info is minimal
    /// and does not belong in the profile drawer), so the
    /// profile dock and the in-chat search keep whatever
    /// state they hold.
    pub(crate) fn open_message_info(&mut self, msg_id: u64) {
        self.conversation.message_info_id = Some(msg_id);
    }

    /// Draws the message-info popup: a centred dialog over
    /// the modal backdrop, the surface WA Web presents
    /// Message info on. The anatomy is the native one: the
    /// message itself at the top (a mini bubble carrying its
    /// text and time), then the per-person receipt sections
    /// the receipt log supports. Sections derive from
    /// `derive_info_sections`: a person row exists only for
    /// a receipt entry that named its actor (or, in a direct
    /// chat, the chat's one other person); actor-less group
    /// receipts stay aggregate status lines, never invented
    /// people. Escape, the header X, or a click on the
    /// backdrop closes it.
    pub(crate) fn draw_message_info(&mut self, ctx: &egui::Context) {
        let t = self.shell.tokens;
        // Snapshot the message while the popup is open: the
        // phase machine keeps drawing through the exit after
        // the id clears, and by then the id alone no longer
        // says which message the info was for.
        if let Some(msg_id) = self.conversation.message_info_id {
            if let Some(msg) =
                self.conversation.conversation.iter().find(|m| m.id == msg_id).cloned()
            {
                ctx.data_mut(|d| d.insert_temp(egui::Id::unique("message_info_snap"), msg));
            } else {
                self.conversation.message_info_id = None;
            }
        }
        let Some(p) = crate::anim::modal_phase(
            ctx,
            "message_info",
            self.conversation.message_info_id.is_some(),
        ) else {
            return;
        };
        let exiting = self.conversation.message_info_id.is_none();
        let Some(msg) = ctx.data(|d| d.get_temp::<Message>(egui::Id::unique("message_info_snap")))
        else {
            return;
        };
        let msg_id = msg.id;
        let mut close = false;
        if !exiting && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        egui::Area::new(egui::Id::unique("message_info_dim"))
            .order(egui::Order::Middle)
            .fixed_pos(egui::Pos2::ZERO)
            .show(ctx, |ui| {
                let screen = ui.ctx().content_rect();
                let resp = ui.allocate_rect(screen, egui::Sense::click());
                ui.painter().rect_filled(screen, 0.0, crate::theme::modal_backdrop(t, p));
                if resp.clicked() && !exiting {
                    close = true;
                }
            });
        let entries = self.session.receipt_log.get(&msg_id).cloned().unwrap_or_default();
        let chat = self.chatlist.chats.iter().find(|c| c.id == self.chatlist.selected_chat);
        let kind = chat.map_or(core::model::ChatKind::Dm, |c| c.kind);
        let peer_label = chat.map(|c| c.title.clone());
        let known = if self.session.live.is_some() {
            self.known_person_names()
        } else {
            std::collections::HashMap::new()
        };
        let sections = derive_info_sections(&entries, kind, peer_label.as_deref(), |actor| {
            crate::live::resolve_person_label("", actor, &known).0
        });
        egui::Area::new(egui::Id::unique("message_info"))
            .pivot(Align2::CENTER_CENTER)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                if p < 0.999 {
                    ui.set_opacity(p);
                }
                let frame = crate::theme::dialog_frame(t).fill(crate::theme::popup_fill(t));
                show_popup(frame, t, ui, |ui| {
                    ui.set_width(272.0);
                    ui.add_enabled_ui(!exiting, |ui| {
                        message_info_header(ui, t, &msg, &mut close);
                        crate::widgets::show_scroll_area(
                            ui,
                            "message_info_scroll",
                            egui::ScrollArea::vertical().max_height(300.0),
                            |ui| {
                                let any_section = message_info_receipt_sections(ui, t, &sections);
                                if !any_section {
                                    message_info_delivery_fallback(ui, t, &msg);
                                }
                            },
                        );
                    });
                });
            });
        if close {
            self.conversation.message_info_id = None;
        }
    }

    /// The attach menu's rows in native order (frag-a2 §24):
    /// disc icon, disc colour, label key, and whether a channel
    /// offers the row. The loop in draw_rich_menu paints them
    /// and dispatches on the icon; the order here is the order
    /// on screen.
    const ATTACH_ROWS: [(crate::icons::Icon, core::theme::Rgb, &str, bool); 8] = [
        (
            crate::icons::Icon::Document,
            crate::tokens::attach::DOCUMENT_DISC,
            "attach.document",
            true,
        ),
        (crate::icons::Icon::Image, crate::tokens::attach::PHOTOS_DISC, "attach.photo_video", true),
        (
            crate::icons::Icon::PhotoCamera,
            crate::tokens::attach::CAMERA_DISC,
            "attach.camera",
            true,
        ),
        (crate::icons::Icon::Headphones, crate::tokens::attach::AUDIO_DISC, "attach.audio", true),
        (crate::icons::Icon::Person, crate::tokens::attach::CONTACT_DISC, "attach.contact", false),
        (crate::icons::Icon::Poll, crate::tokens::attach::POLL_DISC, "attach.poll", true),
        (
            crate::icons::Icon::CalendarMonth,
            crate::tokens::attach::EVENT_DISC,
            "attach.event",
            false,
        ),
        (
            crate::icons::Icon::LocationOn,
            crate::tokens::attach::LOCATION_DISC,
            "attach.location",
            false,
        ),
    ];

    /// One attach menu row: a white glyph on its coloured disc
    /// . Returns true when the row is picked; the
    /// caller runs the row's action. A helper rather than a
    /// repeated six-line widget call, so draw_rich_menu stays
    /// inside its legacy ceiling.
    fn attach_menu_row(
        ui: &mut egui::Ui,
        t: core::theme::Tokens,
        icon: crate::icons::Icon,
        disc: core::theme::Rgb,
        key: &str,
    ) -> bool {
        crate::widgets::menu_item_icon_disc(ui, t, icon, disc, &crate::i18n::t(key)).clicked()
    }

    pub(crate) fn draw_rich_menu(&mut self, ctx: &egui::Context) {
        let t = self.shell.tokens;
        let Some(menu_p) =
            crate::anim::popup_phase(ctx, "rich_menu", self.conversation.composer.rich_menu_open)
        else {
            return;
        };
        let exiting = !self.conversation.composer.rich_menu_open;
        let screen = ctx.content_rect();
        let mut close = false;
        // Fake-frost underlay behind the menu, from the rect the
        // menu occupied last frame (its height varies with the
        // feature rows, so the first frame of an entrance simply
        // has none yet). It fades with the menu and pads the rect
        // a little on every side, like the picker's.
        if let Some(last) =
            ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("rich_menu_rect")))
        {
            let under = crate::theme::glass_underlay(t);
            let faded = egui::Color32::from_rgba_unmultiplied(
                under.r(),
                under.g(),
                under.b(),
                (f32::from(under.a()) * menu_p) as u8,
            );
            ctx.layer_painter(egui::LayerId::background()).rect_filled(
                last.expand(10.0),
                CornerRadius::same(t.radius.panel),
                faded,
            );
        }
        // The one menu popup shell draws the menu (fading and
        // scaling in from its own top-left, the corner nearest
        // the composer button that opens it; the exit is the
        // same motion, shorter and reversed) and reports Escape
        // dismissal; the rows below only record the pick. No
        // outside-click rule: the menu closes on Escape and row
        // picks, as before. The shell sizes the menu to its
        // content (A1-18), no fixed width.
        // In a channel, the attach menu keeps the items the
        // channel contract backs (media, documents, polls):
        // location, contact and event posts have no channel
        // command behind them. Camera captures a photo
        // (media) and Audio stages as a document, so both
        // stay.
        let in_channel = self
            .chatlist
            .chats
            .iter()
            .find(|c| c.id == self.chatlist.selected_chat)
            .is_some_and(|c| c.kind == core::model::ChatKind::Channel);
        // The native eight rows in the native order (frag-a2
        // §24), five in a channel. The menu anchors to the
        // composer's left edge (the conversation column's
        // left edge, never a hard-coded screen offset) and
        // is bottom-pivoted one gap above the measured
        // composer stack, so neither its row count nor a
        // multi-line draft lets it cover the composer.
        let left = crate::state::composer_left(screen, self.shell.single_pane, self.shell.portrait);
        let anchor = attach_menu_anchor(left, screen.bottom(), self.conversation.composer.stack_h);
        let ((), shown) = crate::widgets::menu_popup(
            ctx,
            t,
            "rich_menu",
            menu_p,
            exiting,
            crate::widgets::MenuAnchor::Pivot(Align2::LEFT_BOTTOM, anchor),
            anchor,
            crate::widgets::MenuDismiss::Catcher,
            |ui| {
                for (icon, disc, key, in_channel_row) in Self::ATTACH_ROWS {
                    if in_channel && !in_channel_row {
                        continue;
                    }
                    if Self::attach_menu_row(ui, t, icon, disc, key) {
                        match icon {
                            crate::icons::Icon::Document => self.pick_document(ctx),
                            crate::icons::Icon::Image => self.pick_photos(ctx),
                            crate::icons::Icon::PhotoCamera => self.open_camera_capture(ctx),
                            crate::icons::Icon::Headphones => self.pick_audio(ctx),
                            crate::icons::Icon::Person => {
                                self.panels.contact_picker_open = true;
                            }
                            crate::icons::Icon::Poll => {
                                // One poll builder for chats and
                                // channels alike; a channel draft
                                // carries its target chat and
                                // sends through the channel
                                // contract.
                                let channel = in_channel.then_some(self.chatlist.selected_chat);
                                self.conversation.composer.poll_draft =
                                    Some(super::poll::new_poll_draft(channel));
                            }
                            crate::icons::Icon::CalendarMonth => {
                                // Events live in DM and group chats;
                                // channels have no library event
                                // support, so the item is not offered
                                // there (no dead controls).
                                // Opens on the next whole local hour (local grid,
                                // so half-hour zones do not open at :30).
                                let (date, start_time) = crate::live::fmt_event_form_fields(
                                    crate::live::next_local_round_hour(
                                        crate::state::now_unix() as i64
                                    ),
                                );
                                self.conversation.composer.event_draft =
                                    Some(crate::state::EventDraft {
                                        end_date: date.clone(),
                                        date,
                                        start_time,
                                        ..Default::default()
                                    });
                            }
                            crate::icons::Icon::LocationOn => {
                                // The picker opens on the map;
                                // the pin starts at the map
                                // centre and the user drops or
                                // drags it to the place they mean
                                // to send .
                                self.conversation.composer.location_draft =
                                    Some(crate::state::LocationDraft::new());
                            }
                            _ => {}
                        }
                        close = true;
                    }
                }
            },
        );
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::unique("rich_menu_rect"), shown.rect);
        });
        if close || shown.dismissed {
            self.conversation.composer.rich_menu_open = false;
        }
    }

    /// The join dialog's action. The first press fetches the
    /// invite preview (what the link points at, like the
    /// official client shows before a join) and keeps the
    /// dialog open; pressing again with the preview for this
    /// exact link showing sends the join. Returns true when
    /// the dialog can close (the joined group arrives as a
    /// chat upsert; failures surface as backend error
    /// notices).
    pub(crate) fn do_join_group(&mut self) -> bool {
        super::group_join::do_join_group(self)
    }

    /// The "Join group" dialog: one invite link field. Joining
    /// needs a live session, so demo mode shows the honest note
    /// instead of a Join button.
    pub(crate) fn draw_join_group_dialog(&mut self, ctx: &egui::Context) {
        let Some(grp_p) =
            crate::anim::popup_phase(ctx, "join_group", self.panels.groups.join_link_open)
        else {
            return;
        };
        let exiting = !self.panels.groups.join_link_open;
        let t = self.shell.tokens;
        let mut join = false;
        let mut close = false;
        let backdrop_hit = crate::widgets::dialog_backdrop(ctx, "join_group", t, grp_p);
        if !exiting && (ctx.input(|i| i.key_pressed(egui::Key::Escape)) || backdrop_hit) {
            close = true;
        }
        egui::Area::new(egui::Id::unique("join_group"))
            .pivot(Align2::CENTER_CENTER)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                if grp_p < 0.999 {
                    ui.set_opacity(grp_p);
                }
                show_popup(self.dialog_frame(), self.shell.tokens, ui, |ui| {
                    ui.set_width(352.0);
                    ui.add_enabled_ui(!exiting, |ui| {
                        crate::widgets::dialog_title(ui, &crate::i18n::t("groups.join_title"));
                        ui.add_space(SP_2);
                        ui.label(
                            RichText::new(crate::i18n::t("groups.join_label"))
                                .size(tokens::TEXT_CAPTION)
                                .color(rgb(t.text_secondary)),
                        );
                        crate::widgets::text_field(
                            ui,
                            t,
                            &mut self.panels.groups.join_link_input,
                            "https://chat.whatsapp.com/...",
                            crate::widgets::dialog_content_width(ui.ctx()),
                        );
                        if !self.session.live_mode {
                            ui.label(
                                RichText::new(crate::i18n::t("groups.join_live_only"))
                                    .size(tokens::TEXT_MICRO)
                                    .color(rgb(t.text_faint)),
                            );
                        }
                        super::group_join::draw_join_preview(self, t, ui);
                        if let Some(error) = &self.panels.groups.join_link_error {
                            ui.add_space(SP_1);
                            ui.label(
                                RichText::new(error.clone())
                                    .size(tokens::TEXT_CAPTION)
                                    .color(rgb(t.danger)),
                            );
                        }
                        ui.add_space(SP_6);
                        ui.horizontal(|ui| {
                            if crate::widgets::button(
                                ui,
                                t,
                                &crate::i18n::t("common.cancel"),
                                crate::widgets::Btn::Quiet,
                            )
                            .clicked()
                            {
                                close = true;
                            }
                            if self.session.live_mode {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if crate::widgets::button(
                                            ui,
                                            t,
                                            &crate::i18n::t(
                                                if super::group_join::join_preview_showing(self) {
                                                    "groups.join"
                                                } else {
                                                    "groups.join_preview_action"
                                                },
                                            ),
                                            crate::widgets::Btn::Primary,
                                        )
                                        .clicked()
                                        {
                                            join = true;
                                        }
                                    },
                                );
                            }
                        });
                    });
                });
            });
        crate::anim::popup_transform(
            ctx,
            egui::Id::unique("join_group"),
            ctx.content_rect().center(),
            grp_p,
        );
        self.finish_join_group_dialog(join, close);
    }
    /// Applies the join dialog's join/close outcome, split
    /// from `draw_join_group_dialog`.
    fn finish_join_group_dialog(&mut self, join: bool, mut close: bool) {
        if join && self.do_join_group() {
            close = true;
        }
        if close {
            self.panels.groups.join_link_open = false;
            self.panels.groups.join_link_error = None;
            self.panels.groups.join_preview = None;
        }
    }

    /// The "New chat" left panel: the native client's
    /// replacement for the old unified new-chat popup. It
    /// occupies the chat list's panel slot (the shell draws it
    /// instead of the chat list while `new_chat.open` holds)
    /// and carries the contact search, the New group, New
    /// contact and New community action rows, the self-chat
    /// entry, and the contact list in alphabetical sections
    /// (the saved contacts merged with the roster's direct
    /// chats; see `App::new_chat_contacts`). New group routes
    /// into the existing create-group dialog; New contact
    /// opens the new-contact form as the panel's second step;
    /// New community routes to the Communities screen's
    /// existing create flow. The header's grid button opens
    /// the phone-number dialpad step.
    pub(crate) fn draw_new_chat_panel(&mut self, root: &mut egui::Ui) {
        let t = self.tokens();
        let mut back = false;
        let mut close = false;
        let mut open_group = false;
        let mut open_form = false;
        let mut open_community = false;
        let mut open_dialpad = false;
        let mut open_self = false;
        let mut picked: Option<crate::state::NewChatContact> = None;
        let mut save = false;
        let mut open_country = false;
        let mut country_picked = false;
        let mut dial_start = false;
        let mut lookup_username = false;
        let mut group_next = false;
        let mut group_create = false;
        if root.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
            // Escape leaves one level at a time.
            panel_back_or_close(self.panels.new_chat.step, &mut close, &mut back);
        }
        let step = self.panels.new_chat.step;
        // The drill key for the panel slide, the settings
        // shell's scheme on the shared panel family: the
        // picker is this panel's landing at depth 1 (it
        // drills in over the chat list's root), and the
        // dialpad and the contact form sit one step deeper.
        let (page_key, page_depth) = match step {
            crate::state::NewChatStep::Picker => (crate::shell::panel_key_str("new_chat"), 1),
            crate::state::NewChatStep::Dialpad => {
                (crate::shell::panel_key_str("new_chat_dialpad"), 2)
            }
            crate::state::NewChatStep::ContactForm => {
                (crate::shell::panel_key_str("new_chat_form"), 2)
            }
            crate::state::NewChatStep::GroupParticipants => {
                (crate::shell::panel_key_str("new_chat_group"), 2)
            }
            crate::state::NewChatStep::GroupInfo => {
                (crate::shell::panel_key_str("new_chat_group_info"), 3)
            }
            crate::state::NewChatStep::CountryPicker => {
                (crate::shell::panel_key_str("new_chat_country"), 3)
            }
        };
        let panel = self
            .list_panel(root)
            .frame(
                egui::Frame::new()
                    .fill(rgb(t.bg_panel))
                    .inner_margin(egui::Margin::symmetric(crate::theme::LIST_PANEL_INSET_X, 8)),
            )
            .show(root, |ui| {
                self.with_panel_slide(ui, page_key, page_depth, |this, ui| {
                    // Header: back arrow, the step's title, and on
                    // the picker step the dialpad grid button at
                    // the top-right, the native construction.
                    ui.horizontal(|ui| {
                        if crate::widgets::icon_button(
                            ui,
                            t,
                            crate::icons::Icon::ArrowBack,
                            28.0,
                            &crate::i18n::t("common.back"),
                            None,
                        )
                        .clicked()
                        {
                            if step == crate::state::NewChatStep::Picker {
                                close = true;
                            } else {
                                back = true;
                            }
                        }
                        let title = match step {
                            crate::state::NewChatStep::Picker => {
                                crate::i18n::t("chats.new_chat_title")
                            }
                            crate::state::NewChatStep::ContactForm => {
                                crate::i18n::t("chats.new_contact_title")
                            }
                            crate::state::NewChatStep::Dialpad => {
                                crate::i18n::t("chats.phone_number")
                            }
                            crate::state::NewChatStep::GroupParticipants => {
                                crate::i18n::t("groups.add_participants")
                            }
                            crate::state::NewChatStep::GroupInfo => {
                                crate::i18n::t("groups.new_title")
                            }
                            crate::state::NewChatStep::CountryPicker => {
                                crate::i18n::t("chats.select_country")
                            }
                        };
                        crate::widgets::panel_title(ui, t, &title);
                        if step == crate::state::NewChatStep::Picker {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    // The dialpad button: a 3x3 dot grid,
                                    // painted (the bundled icon font has
                                    // no dialpad glyph in its subset).
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::splat(32.0),
                                        egui::Sense::click(),
                                    );
                                    let hov = crate::anim::hover_factor(
                                        ui,
                                        "new_chat_dialpad",
                                        resp.hovered(),
                                    );
                                    if hov > 0.001 {
                                        ui.painter().circle_filled(
                                            rect.center(),
                                            16.0,
                                            crate::theme::glass_wash(
                                                t,
                                                t.bg_panel_alt,
                                                (hov * 115.0) as u8,
                                            ),
                                        );
                                    }
                                    let c = rect.center();
                                    for row in 0..3 {
                                        for col in 0..3 {
                                            ui.painter().circle_filled(
                                                egui::pos2(
                                                    c.x + (col as f32 - 1.0) * 7.0,
                                                    c.y + (row as f32 - 1.0) * 7.0,
                                                ),
                                                1.8,
                                                rgb(t.text_primary),
                                            );
                                        }
                                    }
                                    if resp
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .on_hover_text(crate::i18n::t("chats.phone_number"))
                                        .clicked()
                                    {
                                        open_dialpad = true;
                                    }
                                },
                            );
                        }
                    });
                    ui.add_space(SP_2);
                    match step {
                        crate::state::NewChatStep::Picker => this.new_chat_picker_body(
                            ui,
                            t,
                            &mut open_group,
                            &mut open_form,
                            &mut open_community,
                            &mut open_self,
                            &mut picked,
                            &mut lookup_username,
                        ),
                        crate::state::NewChatStep::ContactForm => {
                            let width = ui.available_width() + 20.0;
                            this.new_chat_form_body(ui, t, width, &mut open_country, &mut save);
                        }
                        crate::state::NewChatStep::CountryPicker => {
                            new_chat::country_picker_body(
                                ui,
                                t,
                                &mut this.panels.new_chat,
                                &mut country_picked,
                            );
                        }
                        crate::state::NewChatStep::Dialpad => {
                            this.new_chat_dialpad_body(ui, t, &mut dial_start);
                        }
                        crate::state::NewChatStep::GroupParticipants => {
                            super::group_create::draw_participants_page(
                                this,
                                ui,
                                t,
                                &mut group_next,
                            );
                        }
                        crate::state::NewChatStep::GroupInfo => {
                            super::group_create::draw_info_page(this, ui, t, &mut group_create);
                        }
                    }
                });
            });
        let _ = panel;
        if open_group {
            // The group flow is two more pages of this same
            // panel (see rich_ui::group_create): the panel
            // stays open and the step moves, so the flow
            // renders with no conversation open.
            super::group_create::start_new_group(self);
        }
        if open_form {
            // The form's number starts from the picker search
            // when what was typed there is a number: the user
            // searched a number that is not a contact yet and
            // chose New contact for exactly that number.
            let digits: String =
                self.panels.new_chat.search.chars().filter(char::is_ascii_digit).collect();
            if digits.len() >= 7 {
                self.panels.new_chat.phone = self.panels.new_chat.search.trim().to_owned();
            }
            // A fresh entry re-seeds the form's country and
            // national split from the number it was handed.
            self.panels.new_chat.form_dirty = false;
            self.panels.new_chat.step = crate::state::NewChatStep::ContactForm;
        }
        if open_country {
            self.panels.new_chat.step = crate::state::NewChatStep::CountryPicker;
        }
        if country_picked || (back && step == crate::state::NewChatStep::CountryPicker) {
            // The country list sits over the form, not over
            // the picker: picking a country and Back both
            // return to the form, so the generic outcome pass
            // must not also consume this Back.
            self.panels.new_chat.step = crate::state::NewChatStep::ContactForm;
            back = false;
        }
        if open_community {
            self.close_new_chat();
            self.shell.screen = crate::state::Screen::Communities;
            self.panels.community_create_open = true;
        }
        if open_dialpad {
            self.panels.new_chat.step = crate::state::NewChatStep::Dialpad;
        }
        if open_self {
            self.open_new_chat_self();
        }
        if let Some(contact) = picked {
            self.open_new_chat_contact(&contact);
        }
        // The group flow's transitions and Back, applied by
        // the flow's own module; on the group pages it owns
        // Back, so the generic outcome pass must not also
        // consume it.
        if matches!(
            step,
            crate::state::NewChatStep::GroupParticipants | crate::state::NewChatStep::GroupInfo
        ) {
            super::group_create::apply_panel_actions(self, step, back, group_next, group_create);
            back = false;
        }
        new_chat::apply_new_chat_outcomes(self, lookup_username, save, dial_start, back, close);
    }

    /// The profile photo for one picker contact row,
    /// resolved through the same funnels the rest of the app
    /// paints from: a roster row resolves its chat's photo
    /// ([`App::chat_avatar_state`], the chat list's own path),
    /// and a saved contact with no chat yet resolves by its
    /// number JID ([`App::member_avatar_state`]). A contact
    /// with no photo anywhere resolves to `None`, and its row
    /// keeps the painted initials fallback.
    pub(crate) fn new_chat_contact_photo(
        &mut self,
        ctx: &egui::Context,
        contact: &crate::state::NewChatContact,
    ) -> crate::widgets::AvatarPhoto {
        if let Some(id) = contact.chat_id {
            let Some(chat) = self.chatlist.chats.iter().find(|c| c.id == id).cloned() else {
                return crate::widgets::AvatarPhoto::Loading;
            };
            return self.chat_avatar_state(ctx, &chat);
        }
        if contact.phone.is_empty() {
            return crate::widgets::AvatarPhoto::Absent;
        }
        let jid = format!("{}@s.whatsapp.net", contact.phone);
        self.member_avatar_state(ctx, &jid, &contact.name)
    }

    /// The new-chat panel's picker step: the contact search,
    /// then one scroll area whose first rows are the New
    /// group, New contact and New community action rows and
    /// the self-chat entry, followed by the merged contact
    /// list in alphabetical sections. Clicks are reported
    /// through the out flags and applied by the caller after
    /// the panel has painted.
    #[allow(clippy::too_many_arguments)]
    fn new_chat_picker_body(
        &mut self,
        ui: &mut egui::Ui,
        t: core::theme::Tokens,
        open_group: &mut bool,
        open_form: &mut bool,
        open_community: &mut bool,
        open_self: &mut bool,
        picked: &mut Option<crate::state::NewChatContact>,
        lookup_username: &mut bool,
    ) {
        crate::widgets::search_pill(
            ui,
            t,
            egui::Id::unique("new_chat_search"),
            &crate::i18n::t("chats.search_name_number_username"),
            &crate::i18n::t("search.clear"),
            &mut self.panels.new_chat.search,
        );
        ui.add_space(SP_1_5);
        new_chat::username_lookup_block(ui, t, &mut self.panels.new_chat, lookup_username);
        let contacts = crate::live::filter_new_chat_contacts(
            &self.new_chat_contacts(),
            &self.panels.new_chat.search,
        );
        self.ensure_picker_abouts(&contacts);
        // The rows' photos resolve up front, before the
        // scroll area paints: the resolver needs the app
        // mutably (its ensure pass starts fetches and
        // decodes into the shared texture caches), which
        // the paint closure cannot give it.
        let photos: Vec<crate::widgets::AvatarPhoto> =
            contacts.iter().map(|contact| self.new_chat_contact_photo(ui.ctx(), contact)).collect();
        // The number-lookup states the list flow paints
        // between the action rows and the self entry,
        // snapshotted before the area: the paint closure
        // cannot read the app.
        let checking = self.panels.new_chat.checking.is_some();
        let not_found = self.panels.new_chat.not_found.clone();
        let lookup_error = self.panels.new_chat.error.clone();
        // The self-chat entry's title: the native "@username
        // (You)" form when the account carries a username
        // (the live read-back or the demo seed, see
        // `App::own_username`), else the
        // account's own name with the (You) suffix, else its
        // own number, over the line.
        let own_name = self.own_display_name();
        let own_username = self.own_username();
        let own_jids = self.own_jids();
        let you_suffix = crate::i18n::t("chat.you_suffix");
        let self_title = if !own_username.is_empty() {
            crate::chat_list::self_chat_title("", &format!("@{own_username}"), &you_suffix)
        } else if !own_name.is_empty() {
            crate::chat_list::self_chat_title("", &own_name, &you_suffix)
        } else if let Some(pn) = own_jids
            .iter()
            .find(|j| j.ends_with("@s.whatsapp.net"))
            .map(|j| j.split('@').next().unwrap_or(""))
        {
            crate::chat_list::self_chat_title("", &format!("+{pn}"), &you_suffix)
        } else {
            // No identity has landed yet (a live session whose
            // profile read-back is still in flight): the row
            // still renders, under the profile editor's
            // default name for the unnamed account.
            crate::i18n::t("profile.my_default_name")
        };
        // QA hook (--new-chat-scroll): the rig opens the
        // picker already scrolled; applied only when the
        // hook named an offset, so a plain run's area keeps
        // egui's own scroll state untouched.
        let mut area = egui::ScrollArea::vertical();
        if self.panels.qa_new_chat_scroll > 0.0 {
            area = area.vertical_scroll_offset(self.panels.qa_new_chat_scroll);
        }
        crate::widgets::show_scroll_area_at_panel_edge(ui, "new_chat_contacts", area, |ui| {
            // One scroll for the whole list: the action rows
            // and the self-chat entry are the list's first
            // rows, as in the native panel, so they scroll
            // away with the contacts instead of standing over
            // them. Only the search (and its username states)
            // stays pinned above the area.
            if new_chat_action_row(
                ui,
                t,
                crate::icons::Icon::GroupAdd,
                24.0,
                &crate::i18n::t("chats.new_group"),
            ) {
                *open_group = true;
            }
            if new_chat_action_row(
                ui,
                t,
                crate::icons::Icon::PersonAdd,
                24.0,
                &crate::i18n::t("chats.new_contact_row"),
            ) {
                *open_form = true;
            }
            // The communities trio fills its disc in the native panel: measured on
            // the native frame, the trio's ink spans 35 px of the 58 px disc (0.60),
            // and the vector construction spans 0.87 of its draw size, so the trio
            // draws at 34 (ink 29.6 of the 48 pt disc, 0.62); the font glyphs draw
            // at 24, the same 0.5-of-disc proportion the 40 pt disc carried at 20.
            if new_chat_action_row(
                ui,
                t,
                crate::icons::Icon::Communities,
                34.0,
                &crate::i18n::t("community.new"),
            ) {
                *open_community = true;
            }
            // A lookup in flight for a contact whose chat does not exist yet runs
            // with the panel open; its answer (the chat opens, or the number is
            // not on WhatsApp, or the lookup failed) lands here, in the list
            // flow between the action rows and the self entry.
            if checking {
                ui.add_space(SP_1);
                crate::widgets::loading_row(
                    ui,
                    &crate::i18n::t("chats.checking_number"),
                    14.0,
                    t.text_secondary,
                );
            }
            if let Some(phone) = &not_found {
                ui.add_space(SP_1);
                ui.label(
                    RichText::new(crate::i18n::tf("chats.not_on_whatsapp", "phone", phone))
                        .size(tokens::TEXT_CAPTION)
                        .color(rgb(t.text_secondary)),
                );
            }
            if let Some(error) = &lookup_error {
                ui.add_space(SP_1);
                ui.label(
                    RichText::new(error.clone()).size(tokens::TEXT_CAPTION).color(rgb(t.danger)),
                );
            }
            // The self-chat entry: always present, as in the
            // native panel.
            let row = crate::widgets::list_row_std(
                ui,
                t,
                ("new_chat_self", self_title.clone()),
                false,
                egui::Sense::click(),
            );
            crate::widgets::paint_own_avatar_new_chat(ui.painter(), row.avatar_center(), 25.0);
            crate::widgets::paint_row_title(
                ui,
                &row,
                &self_title,
                crate::theme::medium(tokens::rich::TITLE_SIZE),
                rgb(t.text_primary),
                row.rect.width() - 86.0,
            );
            crate::widgets::paint_row_snippet(
                ui,
                &row,
                &crate::i18n::t("chats.message_yourself"),
                egui::FontId::proportional(tokens::TEXT_BODY2),
                rgb(t.text_secondary),
                row.rect.right() - 14.0,
            );
            if row.response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *open_self = true;
            }
            if contacts.is_empty() && self.session.live.as_ref().is_some_and(|s| s.syncing) {
                ui.add_space(SP_2);
                crate::widgets::loading_rows(ui, t, 6, 64.0, 25.0);
                ui.add_space(SP_1);
            } else if contacts.is_empty() {
                ui.add_space(SP_2);
                crate::empty_states::inline(
                    ui,
                    t,
                    crate::empty_states::Pictogram::Person,
                    &crate::i18n::t("chats.no_contacts"),
                );
                ui.add_space(SP_1);
            } else {
                // Alphabetical sections: '#' first (names
                // starting with a digit or symbol, including
                // a raw-number contact), then one section per
                // initial letter. The list arrives sorted by
                // name, so sections emerge in order.
                let mut section: Option<char> = None;
                for (contact, photo) in contacts.iter().zip(photos.iter()) {
                    let key = new_chat_section_key(&contact.name);
                    if section != Some(key) {
                        section = Some(key);
                        ui.add_space(SP_2);
                        ui.label(
                            RichText::new(key.to_string())
                                .size(tokens::rich::BODY_SIZE)
                                .color(rgb(t.text_secondary)),
                        );
                        ui.add_space(SP_1);
                    }
                    if new_chat_contact_row(ui, t, contact, *photo) {
                        *picked = Some(contact.clone());
                    }
                }
            }
        });
    }

    /// The new-chat panel's dialpad step: the shared dialpad
    /// body (ui-kit) over the panel's number and lookup state.
    /// Enter starts the chat through the same number lookup
    /// the contact form's Message action runs, reported
    /// through `start`; keypad keys append to the number.
    fn new_chat_dialpad_body(
        &mut self,
        ui: &mut egui::Ui,
        t: core::theme::Tokens,
        start: &mut bool,
    ) {
        let not_found = self
            .panels
            .new_chat
            .not_found
            .as_ref()
            .map(|phone| crate::i18n::tf("chats.not_on_whatsapp", "phone", phone));
        let action = crate::widgets::dialpad_body(
            ui,
            t,
            "new_chat_dialpad",
            &mut self.panels.new_chat.phone,
            self.panels.new_chat.checking.is_some(),
            &crate::widgets::DialpadLabels {
                hint: &crate::i18n::t("chats.phone_number"),
                subtitle: &crate::i18n::t("chats.enter_phone_start"),
                checking: &crate::i18n::t("chats.checking_number"),
                not_found: not_found.as_deref(),
                error: self.panels.new_chat.error.as_deref(),
            },
        );
        if let Some(key) = action.pressed {
            crate::live::dialpad_press(&mut self.panels.new_chat.phone, key);
        }
        if action.enter && crate::live::dialpad_can_submit(&self.panels.new_chat.phone) {
            *start = true;
        }
    }

    /// The new-chat popup's new-contact form step, the native
    /// construction: no intro paragraph; the labeled fields
    /// in WhatsApp's order (First name, Last name, the Country
    /// selector row, the Phone field the selected dial code
    /// leads), the "Sync contact to phone" switch, and the
    /// one Save action spanning the form's width at the
    /// panel's bottom, disabled until the form can save.
    /// Messaging an unsaved number is not a form action: it
    /// lives on the panel's dialpad step, as in WhatsApp.
    /// Lookup and save outcomes show inline under the fields.
    /// The form edits the country and national parts; Save
    /// composes them into the shared `phone` the save action
    /// reads.
    fn new_chat_form_body(
        &mut self,
        ui: &mut egui::Ui,
        t: core::theme::Tokens,
        width: f32,
        open_country: &mut bool,
        save: &mut bool,
    ) {
        // Until the user edits the form, its country and
        // national split re-seeds from the composed number on
        // every frame, so every entry path (the picker's
        // number handoff, the profile panel, the launch args)
        // opens the form on the number it was handed.
        if !self.panels.new_chat.form_dirty {
            let (country, national) = crate::live::split_international(&self.panels.new_chat.phone);
            self.panels.new_chat.form_country_iso = country.iso.to_owned();
            self.panels.new_chat.form_phone = national;
        }
        let country = crate::countries::by_iso(&self.panels.new_chat.form_country_iso)
            .unwrap_or_else(crate::countries::default_country);
        let busy = self.panels.new_chat.checking.is_some() || self.panels.new_chat.saving.is_some();
        let field_w = width - 20.0;
        // The Save is laid out first (bottom-up) so it pins
        // to the panel's bottom, the group pages' footer
        // scheme; the fields fill the space above it.
        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            let can_save = !busy
                && crate::live::new_contact_can_save(
                    &self.panels.new_chat.first_name,
                    country.dial,
                    &self.panels.new_chat.form_phone,
                );
            if crate::widgets::button_wide(
                ui,
                t,
                &crate::i18n::t("common.save"),
                crate::widgets::Btn::Primary,
                can_save,
                field_w,
            )
            .clicked()
            {
                self.panels.new_chat.phone = crate::countries::compose_number(
                    country.dial,
                    &self.panels.new_chat.form_phone,
                );
                *save = true;
            }
            ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                ui.set_width(field_w);
                ui.add_enabled_ui(!busy, |ui| {
                    new_chat::labeled_field(
                        ui,
                        t,
                        &crate::i18n::t("chats.first_name"),
                        &mut self.panels.new_chat.first_name,
                        field_w,
                    );
                    ui.add_space(SP_2);
                    new_chat::labeled_field(
                        ui,
                        t,
                        &crate::i18n::t("chats.last_name"),
                        &mut self.panels.new_chat.last_name,
                        field_w,
                    );
                    ui.add_space(SP_2);
                    // Country: the label over a selector row
                    // (flag, name, the dial code and a
                    // chevron) on the fields' baseline rule;
                    // the row drills into the country list.
                    let (label_rect, _) =
                        ui.allocate_exact_size(Vec2::new(field_w, 15.0), egui::Sense::hover());
                    ui.painter().text(
                        egui::pos2(label_rect.left() + 2.0, label_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        crate::i18n::t("chats.country"),
                        egui::FontId::proportional(tokens::TEXT_CAPTION),
                        rgb(t.text_secondary),
                    );
                    let (row_rect, row_resp) =
                        ui.allocate_exact_size(Vec2::new(field_w, 38.0), egui::Sense::click());
                    ui.painter().text(
                        egui::pos2(row_rect.left() + 2.0, row_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        crate::countries::flag_emoji(country.iso),
                        egui::FontId::proportional(tokens::rich::DISPLAY_SIZE),
                        rgb(t.text_primary),
                    );
                    ui.painter().text(
                        egui::pos2(row_rect.left() + 36.0, row_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        country.name,
                        crate::theme::medium(tokens::rich::ROW_SIZE),
                        rgb(t.text_primary),
                    );
                    crate::icons::draw(
                        ui.painter(),
                        crate::icons::Icon::ChevronDown,
                        egui::pos2(row_rect.right() - 10.0, row_rect.center().y),
                        crate::icons::SIZE_MENU,
                        rgb(t.text_secondary),
                        rgb(t.bg_panel),
                    );
                    ui.painter().text(
                        egui::pos2(row_rect.right() - 36.0, row_rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        format!("+{}", country.dial),
                        egui::FontId::proportional(tokens::TEXT_BODY2),
                        rgb(t.text_secondary),
                    );
                    ui.painter().hline(
                        row_rect.x_range(),
                        row_rect.bottom() + 1.0,
                        egui::Stroke::new(1.0, rgb(t.text_faint)),
                    );
                    if row_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *open_country = true;
                    }
                    ui.add_space(SP_2);
                    // Phone: the label over the dial code as a
                    // fixed prefix and the national input, on
                    // the same baseline rule as the name
                    // fields.
                    let (label_rect, _) =
                        ui.allocate_exact_size(Vec2::new(field_w, 15.0), egui::Sense::hover());
                    let prefix = format!("+{}", country.dial);
                    let prefix_w = ui.ctx().fonts_mut(|f| {
                        f.layout_no_wrap(
                            prefix.clone(),
                            egui::FontId::proportional(tokens::rich::ROW_SIZE),
                            egui::Color32::WHITE,
                        )
                        .size()
                        .x
                    });
                    let frame = egui::Frame::new().inner_margin(egui::Margin::symmetric(2, 6));
                    let shown = frame.show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&prefix)
                                    .font(egui::FontId::proportional(tokens::rich::ROW_SIZE))
                                    .color(rgb(t.text_primary)),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut self.panels.new_chat.form_phone)
                                    .frame(egui::Frame::NONE)
                                    .desired_width((field_w - prefix_w - 16.0).max(0.0)),
                            )
                        })
                        .inner
                    });
                    let focused = shown.inner.has_focus();
                    ui.painter().text(
                        egui::pos2(label_rect.left() + 2.0, label_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        crate::i18n::t("chats.phone"),
                        egui::FontId::proportional(tokens::TEXT_CAPTION),
                        rgb(if focused { t.accent } else { t.text_secondary }),
                    );
                    let rect = shown.response.rect;
                    let (color, weight) =
                        if focused { (rgb(t.accent), 2.0) } else { (rgb(t.text_faint), 1.0) };
                    ui.painter().hline(
                        rect.x_range(),
                        rect.bottom() + 1.0,
                        egui::Stroke::new(weight, color),
                    );
                    if shown.inner.changed() {
                        self.panels.new_chat.form_dirty = true;
                    }
                    ui.add_space(SP_2);
                    // The sync switch: the label at the left,
                    // the switch at the right edge.
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(crate::i18n::t("chats.sync_contact_to_phone"))
                                .font(egui::FontId::proportional(tokens::rich::ROW_SIZE))
                                .color(rgb(t.text_primary)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            crate::widgets::switch(ui, &mut self.panels.new_chat.sync_to_phone, t);
                        });
                    });
                });
                if self.panels.new_chat.saving.is_some() {
                    ui.add_space(SP_1);
                    crate::widgets::loading_row(
                        ui,
                        &crate::i18n::t("chats.saving_contact"),
                        14.0,
                        t.text_secondary,
                    );
                }
                if self.panels.new_chat.checking.is_some() {
                    ui.add_space(SP_1);
                    crate::widgets::loading_row(
                        ui,
                        &crate::i18n::t("chats.checking_number"),
                        14.0,
                        t.text_secondary,
                    );
                }
                if let Some(phone) = &self.panels.new_chat.not_found {
                    ui.add_space(SP_1);
                    ui.label(
                        RichText::new(crate::i18n::tf("chats.not_on_whatsapp", "phone", phone))
                            .size(tokens::TEXT_CAPTION)
                            .color(rgb(t.text_secondary)),
                    );
                }
                if let Some(error) = &self.panels.new_chat.error {
                    ui.add_space(SP_1);
                    ui.label(
                        RichText::new(error.clone())
                            .size(tokens::TEXT_CAPTION)
                            .color(rgb(t.danger)),
                    );
                }
                if let Some(error) = &self.panels.new_chat.save_error {
                    ui.add_space(SP_1);
                    ui.label(
                        RichText::new(error.clone())
                            .size(tokens::TEXT_CAPTION)
                            .color(rgb(t.danger)),
                    );
                }
            });
        });
    }

    /// The attach-menu location picker (redesigned
    /// 9 Dec 2026): a wide landscape dialog because the map
    /// is the content. Header (title, close), the map filling
    /// the middle with its floating search and zoom layers,
    /// and one footer bar: the pin's coordinates and hint on
    /// the left, the optional place name, then Cancel and
    /// Send location. On a narrow window the footer stacks
    /// (name full width, coordinates and actions under it)
    /// instead of squeezing. Tiles and search still happen
    /// only while this dialog is open.
    pub(super) fn draw_location_dialog(&mut self, ctx: &egui::Context) {
        let open = self.conversation.composer.location_draft.is_some();
        let Some(p) = crate::anim::popup_phase(ctx, "location_dialog", open) else {
            return;
        };
        let t = self.shell.tokens;
        if open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.conversation.composer.location_draft = None;
        }
        if crate::widgets::dialog_backdrop(ctx, "location_dialog", t, p) && open {
            self.conversation.composer.location_draft = None;
        }
        let mut cancel = false;
        let mut send = false;
        egui::Area::new(egui::Id::unique("location_dialog"))
            .pivot(Align2::CENTER_CENTER)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                if p < 0.999 {
                    ui.set_opacity(p);
                }
                // The map dialog wears the WDS panel radius
                // (16), not the form-dialog step: it is a
                // wide surface carrying a map, and its
                // corners match the map's own.
                let frame = self
                    .dialog_frame()
                    .corner_radius(egui::CornerRadius::same(t.radius.panel))
                    .shadow(crate::theme::modal_shadow(t));
                show_popup(frame, t, ui, |ui| {
                    let content_w = super::location_map::location_dialog_content_width(
                        ctx.content_rect().width(),
                    );
                    ui.set_width(content_w);
                    let Some(draft) = self.conversation.composer.location_draft.as_mut() else {
                        return;
                    };
                    ui.horizontal(|ui| {
                        crate::widgets::dialog_title(ui, &crate::i18n::t("attach.location"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::splat(36.0), egui::Sense::click());
                            let hov = crate::anim::hover_factor(
                                ui,
                                "location_dialog_close",
                                resp.hovered(),
                            );
                            if hov > 0.001 {
                                ui.painter().circle_filled(
                                    rect.center(),
                                    18.0,
                                    crate::theme::glass_wash(
                                        t,
                                        t.bg_panel_alt,
                                        (hov * 160.0) as u8,
                                    ),
                                );
                            }
                            crate::icons::draw(
                                ui.painter(),
                                crate::icons::Icon::X,
                                rect.center(),
                                20.0,
                                rgb(t.text_secondary),
                                rgb(t.bg_panel),
                            );
                            if resp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(crate::i18n::t("common.close"))
                                .clicked()
                            {
                                cancel = true;
                            }
                        });
                    });
                    ui.add_space(SP_2);
                    super::location_map::draw_location_map(ui, t, draft);
                    ui.add_space(SP_3);
                    let (c, s) = super::location_footer::location_footer(ui, t, draft, content_w);
                    cancel |= c;
                    send |= s;
                });
            });
        if cancel {
            self.conversation.composer.location_draft = None;
        }
        if send {
            self.send_location_draft();
        }
    }
}

/// One action row of the new-chat popup's picker step: an accent disc
/// carrying the action's glyph in the avatar slot, its label in the text
/// column, on the shared list row wash. Returns true when clicked.
/// The disc is 48 across: the native action discs measure 60 px in
/// the owner's 125%-scale frames (the new-chat references
/// image-661899f6.png and image-293b9dba.png), which is 48 pt, the
/// size the contact avatars beside them also carry.
fn new_chat_action_row(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    icon: crate::icons::Icon,
    glyph_size: f32,
    label: &str,
) -> bool {
    let row = crate::widgets::list_row(
        ui,
        t,
        ("new_chat_action", label.to_owned()),
        56.0,
        false,
        egui::Sense::click(),
    );
    let center = row.avatar_center();
    ui.painter().circle_filled(center, 24.0, rgb(t.accent));
    // Native person_add and group_add are filled silhouettes, so those rows
    // take the filled draw; the WDS trio keeps its measured resting draw.
    let draw = if matches!(icon, crate::icons::Icon::PersonAdd | crate::icons::Icon::GroupAdd) {
        crate::icons::draw_filled
    } else {
        crate::icons::draw
    };
    draw(ui.painter(), icon, center, glyph_size, rgb(t.on_accent()), rgb(t.accent));
    ui.painter().text(
        egui::Pos2::new(row.text_left(), row.rect.center().y),
        Align2::LEFT_CENTER,
        label,
        crate::theme::medium(tokens::rich::ROW_SIZE),
        rgb(t.text_primary),
    );
    row.response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// One contact row of the new-chat popup's picker step: the
/// contact's profile photo when one resolves (see
/// [`App::new_chat_contact_photo`]), else the initials
/// avatar, then the name with the person's About as its
/// second line when the session's About cache holds one
/// (the native row's second line; the row never carries
/// the number under the name, the number still searches
/// and dials), on the shared standard list row. Returns
/// true when clicked.
fn new_chat_contact_row(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    contact: &crate::state::NewChatContact,
    photo: crate::widgets::AvatarPhoto,
) -> bool {
    let row = crate::widgets::list_row_std(
        ui,
        t,
        ("new_chat_contact", contact.name.clone(), contact.phone.clone()),
        false,
        egui::Sense::click(),
    );
    crate::widgets::paint_person_avatar_state(
        ui.painter(),
        row.avatar_center(),
        25.0,
        &contact.name,
        new_chat_seed(&contact.name, &contact.phone),
        photo,
    );
    crate::widgets::paint_row_title(
        ui,
        &row,
        &contact.name,
        crate::theme::medium(tokens::rich::TITLE_SIZE),
        rgb(t.text_primary),
        row.rect.width() - 86.0,
    );
    if !contact.about.is_empty() {
        crate::widgets::paint_row_snippet(
            ui,
            &row,
            &contact.about,
            egui::FontId::proportional(tokens::TEXT_BODY2),
            rgb(t.text_secondary),
            row.rect.right() - 14.0,
        );
    }
    row.response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Args;

    /// A demo-mode app with the popup motion off, so the
    /// context menu paints at its final geometry on the
    /// first frame.
    fn menu_app(ctx: &egui::Context) -> App {
        crate::theme::install_fonts(ctx);
        let mut app = App::new(Args::from_env(), ctx);
        // App::new may have attempted a real live start against
        // this machine's data dir; the test owns the state from
        // here and wants the plain demo shell.
        app.session.live = None;
        app.session.live_mode = false;
        app
    }

    fn run_menu(
        app: &mut App,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        time: f64,
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 700.0),
            )),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_pass(input, |ctx| app.draw_context_menu(ctx));
        // No renderer will ever apply this frame's texture
        // deltas; clear them so dropping the output is quiet.
        out.textures_delta.clear();
        out
    }

    /// The centre of the painted label `label` in a frame's
    /// output shapes: where a user's pointer would land.
    fn label_centre(out: &egui::FullOutput, label: &str) -> Option<egui::Pos2> {
        out.shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.job.text == label => {
                let size = text.galley.size();
                Some(egui::pos2(text.pos.x + size.x / 2.0, text.pos.y + size.y / 2.0))
            }
            _ => None,
        })
    }

    fn copied_texts(out: &egui::FullOutput) -> Vec<&str> {
        out.platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                egui::OutputCommand::CopyText(s) => Some(s.as_str()),
                _ => None,
            })
            .collect()
    }

    /// The attach menu hangs above the measured composer:
    /// at the default one-line stack (84) its bottom edge
    /// sits where the old fixed 108 gap put it, and a
    /// five-line stack pushes the anchor up by exactly the
    /// growth, so the menu never overlaps the draft text.
    #[test]
    fn attach_menu_anchor_tracks_the_measured_composer() {
        let one_line = attach_menu_anchor(504.0, 900.0, 84.0);
        assert_eq!(one_line, egui::pos2(504.0, 900.0 - 108.0));
        let five_line = attach_menu_anchor(504.0, 900.0, 84.0 + 4.0 * 17.0);
        assert_eq!(five_line.y, one_line.y - 68.0);
        assert_eq!(five_line.x, one_line.x);
    }

    /// The Copy text row of the message context menu, clicked
    /// for real: the frame paints the menu, the test reads
    /// the row's painted position back out of the frame,
    /// presses and releases the pointer there, and the
    /// clipboard boundary must receive the message's exact
    /// body as a copy command.
    #[test]
    fn copy_text_menu_item_copies_the_exact_message_body() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        let body = "kopi tubruk, no sugar, 100% exact";
        app.conversation.conversation = vec![Message::theirs(4242, "Alice", body, "09:41")];
        app.conversation.bubble_menu = Some(4242);

        // The first frame only sizes the popup area (its shapes
        // are culled until the area has a stored rect), so the
        // menu becomes readable on the second frame.
        let _ = run_menu(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_menu(&mut app, &ctx, Vec::new(), 0.05);
        let at = label_centre(&painted, "Copy text")
            .expect("a text message's menu paints a Copy text row");

        let press = vec![
            egui::Event::PointerMoved(at),
            egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        run_menu(&mut app, &ctx, press, 0.10);
        let release = vec![egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }];
        let clicked = run_menu(&mut app, &ctx, release, 0.15);

        assert_eq!(copied_texts(&clicked), [body], "the click copies the body verbatim");
        assert_eq!(app.conversation.bubble_menu, None, "the action closes the menu");
        assert!(app.conversation.composer.reply_to.is_none(), "the click did not land on Reply");
        assert_eq!(app.conversation.reaction_picker_id, None, "the click did not land on React");
        assert_eq!(app.conversation.forward_from, None, "the click did not land on Forward");
    }

    /// The message context menu sizes to its content through
    /// the shared shell:
    /// the painted menu is as wide as its longest row inside
    /// the native 200-280 pt family, never the egui default
    /// area width (~600 pt) the old hand-rolled shell let
    /// through. The width is read back from the rect the
    /// menu records for its own placement, after the sizing
    /// frame.
    #[test]
    fn message_menu_width_is_content_sized_not_the_egui_default() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        app.conversation.conversation =
            vec![Message::theirs(4242, "Alice", "kopi tubruk", "09:41")];
        app.conversation.bubble_menu = Some(4242);

        let _ = run_menu(&mut app, &ctx, Vec::new(), 0.0);
        let _ = run_menu(&mut app, &ctx, Vec::new(), 0.05);
        let rect = ctx
            .data(|d| d.get_temp::<(u64, egui::Rect)>(egui::Id::unique("bubble_menu_rect")))
            .expect("the menu records its painted rect");
        assert_eq!(rect.0, 4242);
        assert!(
            (200.0..=280.0).contains(&rect.1.width()),
            "menu width {} pt is outside the native 200-280 pt family",
            rect.1.width()
        );
    }

    /// Runs the follow-up choice dialog for a frame, the
    /// `run_menu` twin for `draw_menu_choice`.
    fn run_choice(
        app: &mut App,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        time: f64,
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 700.0),
            )),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_pass(input, |ctx| app.draw_menu_choice(ctx));
        out.textures_delta.clear();
        out
    }

    /// Presses and releases the primary button at `at` over
    /// two frames of the given draw pass.
    fn click(
        app: &mut App,
        ctx: &egui::Context,
        draw: fn(&mut App, &egui::Context, Vec<egui::Event>, f64) -> egui::FullOutput,
        at: egui::Pos2,
        time: f64,
    ) {
        let press = vec![
            egui::Event::PointerMoved(at),
            egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        draw(app, ctx, press, time);
        let release = vec![egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }];
        draw(app, ctx, release, time + 0.05);
    }

    /// The frame's painted word rows, top to bottom: every
    /// text shape whose job text starts with a letter (the
    /// icon glyphs are private-use codepoints and fall out),
    /// sorted by vertical position.
    fn rows_in_order(out: &egui::FullOutput) -> Vec<String> {
        let mut texts: Vec<(f32, String)> = out
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text)
                    if text.galley.job.text.chars().next().is_some_and(|c| c.is_alphabetic()) =>
                {
                    Some((text.pos.y, text.galley.job.text.clone()))
                }
                _ => None,
            })
            .collect();
        texts.sort_by(|a, b| a.0.total_cmp(&b.0));
        texts.into_iter().map(|(_, s)| s).collect()
    }

    /// A received text message's menu is the native menu,
    /// row for row in order: the reaction strip paints
    /// above the rows (its emoji are not word rows, so the
    /// word list below does not show it; the strip has its
    /// own test), then Reply, React, Copy text, Forward…,
    /// Star, Pin message, and Delete for me last (direct,
    /// not behind a submenu), with no shortcut chip
    /// anywhere and no trailing Close row. The live-only
    /// Report row cannot paint in this demo harness; its
    /// place in the row sequence is fixed by the same draw
    /// order this list pins.
    #[test]
    fn received_text_menu_rows_match_the_official_menu() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        app.conversation.conversation =
            vec![Message::theirs(4242, "Alice", "hello there", "09:41")];
        app.conversation.bubble_menu = Some(4242);

        let _ = run_menu(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_menu(&mut app, &ctx, Vec::new(), 0.05);
        assert_eq!(
            rows_in_order(&painted),
            [
                "Reply",
                "React",
                "Copy text",
                "Forward\u{2026}",
                "Star",
                "Pin message",
                "Delete for me",
            ]
        );
    }

    /// The React row opens the anchored picker on its full
    /// grid and closes the menu, the same handover the
    /// strip's expand affordance performs: the native menu
    /// carries both the quick strip and the row.
    #[test]
    fn react_row_opens_the_full_picker_and_closes_the_menu() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        app.conversation.conversation =
            vec![Message::theirs(4242, "Alice", "hello there", "09:41")];
        app.conversation.bubble_menu = Some(4242);

        let _ = run_menu(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_menu(&mut app, &ctx, Vec::new(), 0.05);
        let at = label_centre(&painted, "React").expect("the React row painted");
        click(&mut app, &ctx, run_menu, at, 0.10);
        assert_eq!(app.conversation.bubble_menu, None, "the pick closed the menu");
        assert_eq!(
            app.conversation.reaction_picker_id,
            Some(4242),
            "the row opened the anchored picker"
        );
        assert!(app.conversation.reaction_picker_expanded, "the row opens the picker's full grid");
    }

    /// The delete dialog is the native alert: the title,
    /// then the two forms and Cancel stacked as plain text
    /// buttons in that order, and picking Cancel walks
    /// away without deleting anything.
    #[test]
    fn delete_dialog_stacks_the_forms_with_cancel_and_cancel_walks_away() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        app.conversation.conversation = vec![Message::mine(4244, "my own words", "09:43")];
        app.conversation.bubble_menu = Some(4244);

        let _ = run_menu(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_menu(&mut app, &ctx, Vec::new(), 0.05);
        let at = label_centre(&painted, "Delete").expect("the Delete row painted");
        click(&mut app, &ctx, run_menu, at, 0.10);
        assert!(app.conversation.menu_choice.is_some(), "the choice dialog is parked");

        let _ = run_choice(&mut app, &ctx, Vec::new(), 0.20);
        let dialog = run_choice(&mut app, &ctx, Vec::new(), 0.25);
        assert_eq!(
            rows_in_order(&dialog),
            ["Delete message?", "Delete for everyone", "Delete for me", "Cancel"]
        );
        let at = label_centre(&dialog, "Cancel").expect("the alert names Cancel");
        click(&mut app, &ctx, run_choice, at, 0.30);
        assert_eq!(app.conversation.menu_choice, None, "the dialog closed");
        assert!(
            app.conversation.conversation.iter().any(|m| m.id == 4244),
            "cancel deleted nothing"
        );
    }

    /// A single-form delete opens the same alert with only
    /// that form stacked above Cancel: a received message
    /// names Delete for me and nothing else.
    #[test]
    fn single_form_delete_dialog_names_only_that_form() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        app.conversation.conversation =
            vec![Message::theirs(4242, "Alice", "hello there", "09:41")];
        app.conversation.bubble_menu = Some(4242);

        let _ = run_menu(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_menu(&mut app, &ctx, Vec::new(), 0.05);
        let at = label_centre(&painted, "Delete for me").expect("the direct form row painted");
        click(&mut app, &ctx, run_menu, at, 0.10);
        assert!(app.conversation.menu_choice.is_some(), "the choice dialog is parked");

        let _ = run_choice(&mut app, &ctx, Vec::new(), 0.20);
        let dialog = run_choice(&mut app, &ctx, Vec::new(), 0.25);
        assert_eq!(rows_in_order(&dialog), ["Delete message?", "Delete for me", "Cancel"]);
    }

    /// The menu's top strip paints the whole quick set, and
    /// picking one from the strip applies it through the
    /// shared reaction path and closes the menu, the native
    /// strip behaviour (no separate picker opens).
    #[test]
    fn menu_reaction_strip_paints_the_quick_set_and_a_pick_applies_and_closes() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        app.conversation.conversation =
            vec![Message::theirs(4242, "Alice", "hello there", "09:41")];
        app.conversation.bubble_menu = Some(4242);

        let _ = run_menu(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_menu(&mut app, &ctx, Vec::new(), 0.05);
        for emoji in QUICK_REACTIONS {
            assert!(label_centre(&painted, emoji).is_some(), "the strip paints {emoji}");
        }
        let at = label_centre(&painted, "\u{1f44d}").expect("the strip paints the thumbs up");
        click(&mut app, &ctx, run_menu, at, 0.10);
        assert_eq!(app.conversation.bubble_menu, None, "the pick closed the menu");
        assert_eq!(app.conversation.reaction_picker_id, None, "no separate picker opened");
        assert_eq!(
            app.conversation.my_reactions.get(&4242).map(String::as_str),
            Some("\u{1f44d}"),
            "the pick applied through the shared apply path"
        );
    }

    /// An own message's menu carries one direct Delete row;
    /// the two forms live in the follow-up dialog it opens,
    /// and picking Delete for me there performs it.
    #[test]
    fn own_message_delete_row_opens_the_delete_choice_dialog() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        app.conversation.conversation = vec![Message::mine(4244, "my own words", "09:43")];
        app.conversation.bubble_menu = Some(4244);

        let _ = run_menu(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_menu(&mut app, &ctx, Vec::new(), 0.05);
        assert!(label_centre(&painted, "Delete").is_some(), "one direct Delete row");
        assert!(label_centre(&painted, "Delete for me").is_none(), "the forms are not menu rows");
        assert!(label_centre(&painted, "Delete for everyone").is_none());

        let chat_id = app.chatlist.selected_chat;
        let at = label_centre(&painted, "Delete").expect("the Delete row painted");
        click(&mut app, &ctx, run_menu, at, 0.10);
        assert_eq!(app.conversation.bubble_menu, None, "the menu closed");
        assert_eq!(
            app.conversation.menu_choice,
            Some(crate::state::MenuChoice::DeleteForms {
                msg_id: 4244,
                chat_id,
                everyone: true,
                for_me: true
            }),
            "the choice dialog is parked"
        );

        let _ = run_choice(&mut app, &ctx, Vec::new(), 0.20);
        let dialog = run_choice(&mut app, &ctx, Vec::new(), 0.25);
        let at = label_centre(&dialog, "Delete for me").expect("the dialog names the form");
        click(&mut app, &ctx, run_choice, at, 0.30);
        assert_eq!(app.conversation.menu_choice, None, "the dialog closed");
        assert!(
            app.conversation.conversation.iter().all(|m| m.id != 4244),
            "delete for me removed the message"
        );
    }

    /// Runs the failed-send disc menu for a frame, the
    /// `run_menu` twin for `draw_failed_menu`.
    fn run_failed_menu(
        app: &mut App,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        time: f64,
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 700.0),
            )),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_pass(input, |ctx| app.draw_failed_menu(ctx));
        out.textures_delta.clear();
        out
    }

    /// A failed own message, staged for the disc menu tests.
    fn failed_own_message() -> Message {
        let mut msg = Message::mine(4246, "this never went out", "09:45");
        msg.delivery = Some(core::model::Delivery::Failed);
        msg
    }

    /// The failed-send disc menu is exactly two
    /// rows, Resend then Delete: the native error disc's
    /// in-place remedy, nothing else. Clicking Resend closes
    /// the menu; with no live session behind the test app
    /// the resend is refused and the message stays Failed.
    #[test]
    fn failed_disc_menu_offers_resend_then_delete() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        app.conversation.conversation = vec![failed_own_message()];
        app.conversation.failed_menu = Some(4246);

        let _ = run_failed_menu(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_failed_menu(&mut app, &ctx, Vec::new(), 0.05);
        assert_eq!(rows_in_order(&painted), ["Resend", "Delete"]);

        let at = label_centre(&painted, "Resend").expect("the Resend row painted");
        click(&mut app, &ctx, run_failed_menu, at, 0.10);
        assert_eq!(app.conversation.failed_menu, None, "the pick closed the menu");
        assert_eq!(app.conversation.menu_choice, None, "resend parks no dialog");
        assert!(
            app.conversation
                .conversation
                .iter()
                .any(|m| m.id == 4246 && m.delivery == Some(core::model::Delivery::Failed)),
            "a refused resend keeps the failure and its disc"
        );
    }

    /// The disc menu's Delete parks the for-me-only delete
    /// form: a failed message never landed on the server, so
    /// Delete for everyone is not offered.
    #[test]
    fn failed_disc_menu_delete_parks_for_me_only_forms() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        app.conversation.conversation = vec![failed_own_message()];
        app.conversation.failed_menu = Some(4246);

        let _ = run_failed_menu(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_failed_menu(&mut app, &ctx, Vec::new(), 0.05);
        let chat_id = app.chatlist.selected_chat;
        let at = label_centre(&painted, "Delete").expect("the Delete row painted");
        click(&mut app, &ctx, run_failed_menu, at, 0.10);
        assert_eq!(app.conversation.failed_menu, None, "the menu closed");
        assert_eq!(
            app.conversation.menu_choice,
            Some(crate::state::MenuChoice::DeleteForms {
                msg_id: 4246,
                chat_id,
                everyone: false,
                for_me: true
            }),
            "only the for-me form is offered for a message that never sent"
        );
    }

    /// The Pin row is direct too: it opens the duration
    /// dialog, and picking a duration pins the message.
    #[test]
    fn pin_row_opens_the_duration_choice_and_picking_one_pins() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        app.conversation.conversation = vec![Message::theirs(4245, "Alice", "pin me", "09:44")];
        app.conversation.bubble_menu = Some(4245);

        let _ = run_menu(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_menu(&mut app, &ctx, Vec::new(), 0.05);
        let chat_id = app.chatlist.selected_chat;
        let at = label_centre(&painted, "Pin message").expect("the Pin row painted");
        click(&mut app, &ctx, run_menu, at, 0.10);
        assert_eq!(
            app.conversation.menu_choice,
            Some(crate::state::MenuChoice::PinDuration { msg_id: 4245, chat_id })
        );

        let _ = run_choice(&mut app, &ctx, Vec::new(), 0.20);
        let dialog = run_choice(&mut app, &ctx, Vec::new(), 0.25);
        let at = label_centre(&dialog, "Pin for 7 days").expect("the dialog names the durations");
        click(&mut app, &ctx, run_choice, at, 0.30);
        assert_eq!(app.conversation.menu_choice, None);
        assert!(app.conversation.conversation[0].pinned, "the picked duration pinned the message");
    }

    /// The delete choice is bound to the chat it opened in:
    /// if the selected chat changes behind the dialog (the
    /// next/previous chat shortcuts stay live), picking a
    /// form closes the dialog and deletes nothing.
    #[test]
    fn delete_choice_does_not_apply_after_the_chat_changes() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        app.conversation.conversation = vec![Message::mine(4246, "do not lose me", "09:45")];
        app.conversation.bubble_menu = Some(4246);

        let _ = run_menu(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_menu(&mut app, &ctx, Vec::new(), 0.05);
        let at = label_centre(&painted, "Delete").expect("the Delete row painted");
        click(&mut app, &ctx, run_menu, at, 0.10);
        assert!(app.conversation.menu_choice.is_some(), "the choice dialog is parked");

        app.chatlist.selected_chat += 999;
        let _ = run_choice(&mut app, &ctx, Vec::new(), 0.20);
        let dialog = run_choice(&mut app, &ctx, Vec::new(), 0.25);
        let at = label_centre(&dialog, "Delete for me").expect("the dialog names the form");
        click(&mut app, &ctx, run_choice, at, 0.30);
        assert_eq!(app.conversation.menu_choice, None, "the dialog closed");
        assert!(
            app.conversation.conversation.iter().any(|m| m.id == 4246),
            "nothing was deleted in the wrong chat"
        );
    }

    /// The everyone form recomputes eligibility at pick
    /// time (an admin demotion while the dialog is parked
    /// closes it); the eligible path still performs: an own
    /// message picked as Delete for everyone tombstones.
    #[test]
    fn delete_for_everyone_pick_still_performs_for_an_eligible_message() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        app.conversation.conversation = vec![Message::mine(4248, "revoke me", "09:47")];
        app.conversation.bubble_menu = Some(4248);

        let _ = run_menu(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_menu(&mut app, &ctx, Vec::new(), 0.05);
        let at = label_centre(&painted, "Delete").expect("the Delete row painted");
        click(&mut app, &ctx, run_menu, at, 0.10);
        assert!(app.conversation.menu_choice.is_some(), "the choice dialog is parked");

        let _ = run_choice(&mut app, &ctx, Vec::new(), 0.20);
        let dialog = run_choice(&mut app, &ctx, Vec::new(), 0.25);
        let at = label_centre(&dialog, "Delete for everyone").expect("the dialog names the form");
        click(&mut app, &ctx, run_choice, at, 0.30);
        assert_eq!(app.conversation.menu_choice, None, "the dialog closed");
        assert!(app.conversation.conversation[0].deleted, "the revoke tombstoned the message");
    }

    /// The pin choice means pin, never a blind toggle: if
    /// the message has been pinned while the dialog was
    /// open (another device), picking a duration leaves it
    /// pinned instead of unpinning it.
    #[test]
    fn pin_choice_does_not_unpin_a_message_pinned_meanwhile() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        app.conversation.conversation =
            vec![Message::theirs(4247, "Alice", "pin me later", "09:46")];
        app.conversation.bubble_menu = Some(4247);

        let _ = run_menu(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_menu(&mut app, &ctx, Vec::new(), 0.05);
        let at = label_centre(&painted, "Pin message").expect("the Pin row painted");
        click(&mut app, &ctx, run_menu, at, 0.10);
        assert!(app.conversation.menu_choice.is_some(), "the choice dialog is parked");

        app.conversation.conversation[0].pinned = true;
        let _ = run_choice(&mut app, &ctx, Vec::new(), 0.20);
        let dialog = run_choice(&mut app, &ctx, Vec::new(), 0.25);
        let at = label_centre(&dialog, "Pin for 7 days").expect("the dialog names the durations");
        click(&mut app, &ctx, run_choice, at, 0.30);
        assert_eq!(app.conversation.menu_choice, None, "the dialog closed");
        assert!(app.conversation.conversation[0].pinned, "the message stayed pinned");
    }

    /// With an anchor bubble stored by the stream, the menu
    /// hangs from the bubble's top-right corner instead of
    /// the screen centre, and flips above the bubble when
    /// the space below runs out.
    #[test]
    fn menu_hangs_from_the_anchor_bubble_and_flips_at_the_bottom() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        app.conversation.conversation =
            vec![Message::theirs(4242, "Alice", "hello there", "09:41")];
        app.conversation.bubble_menu = Some(4242);
        let anchor = egui::Rect::from_min_max(egui::pos2(600.0, 200.0), egui::pos2(760.0, 260.0));
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::unique("bubble_menu_anchor"), (4242u64, anchor));
        });
        let _ = run_menu(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_menu(&mut app, &ctx, Vec::new(), 0.05);
        let at = label_centre(&painted, "Reply").expect("the menu painted");
        assert!(
            at.x > 520.0 && (205.0..280.0).contains(&at.y),
            "the menu hangs below the anchor's top-right corner, got {at:?}"
        );

        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        app.conversation.conversation =
            vec![Message::theirs(4242, "Alice", "hello there", "09:41")];
        app.conversation.bubble_menu = Some(4242);
        let anchor = egui::Rect::from_min_max(egui::pos2(600.0, 600.0), egui::pos2(760.0, 660.0));
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::unique("bubble_menu_anchor"), (4242u64, anchor));
        });
        let _ = run_menu(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_menu(&mut app, &ctx, Vec::new(), 0.05);
        let at = label_centre(&painted, "Reply").expect("the menu painted");
        assert!(
            at.x > 520.0 && (280.0..420.0).contains(&at.y),
            "the menu flipped above the anchor bubble, got {at:?}"
        );
    }

    /// A press outside the menu's painted rect dismisses
    /// it; a press on the menu itself does not.
    #[test]
    fn clicking_away_dismisses_the_menu() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        app.conversation.conversation =
            vec![Message::theirs(4242, "Alice", "hello there", "09:41")];
        app.conversation.bubble_menu = Some(4242);

        let _ = run_menu(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_menu(&mut app, &ctx, Vec::new(), 0.05);
        let at = label_centre(&painted, "Reply").expect("the menu painted");
        let press_on_menu = vec![
            egui::Event::PointerMoved(at),
            egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let _ = run_menu(&mut app, &ctx, press_on_menu, 0.10);
        assert_eq!(app.conversation.bubble_menu, Some(4242), "a press on the menu keeps it open");

        let away = egui::pos2(850.0, 650.0);
        let press_away = vec![
            egui::Event::PointerMoved(away),
            egui::Event::PointerButton {
                pos: away,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let _ = run_menu(&mut app, &ctx, press_away, 0.15);
        assert_eq!(app.conversation.bubble_menu, None, "a press outside dismisses the menu");
    }

    /// The placement rule itself: below preferred, above
    /// when below cannot fit, clamped inside the window.
    #[test]
    fn placement_prefers_below_then_flips_then_clamps() {
        let content = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0));
        let size = egui::vec2(244.0, 300.0);
        let (pivot, pt) = menu_placement(
            egui::Rect::from_min_max(egui::pos2(600.0, 200.0), egui::pos2(760.0, 260.0)),
            content,
            size,
        );
        assert_eq!(pivot, egui::Align2::RIGHT_TOP);
        assert_eq!(pt, egui::pos2(756.0, 204.0));

        let (pivot, pt) = menu_placement(
            egui::Rect::from_min_max(egui::pos2(600.0, 600.0), egui::pos2(760.0, 660.0)),
            content,
            size,
        );
        assert_eq!(pivot, egui::Align2::RIGHT_BOTTOM);
        assert_eq!(pt, egui::pos2(756.0, 596.0));

        let (_, pt) = menu_placement(
            egui::Rect::from_min_max(egui::pos2(10.0, 200.0), egui::pos2(120.0, 260.0)),
            content,
            size,
        );
        assert_eq!(pt.x, 252.0, "the menu's left edge clamps to the 8 px margin");
    }

    /// The reaction pill's placement rule: centred above
    /// the bubble, flipped below when the space above runs
    /// out, clamped inside the window horizontally.
    #[test]
    fn reaction_pill_placement_prefers_above_then_flips_then_clamps() {
        let content = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0));
        let size = egui::vec2(292.0, 52.0);
        let (pivot, pt) = reaction_pill_placement(
            egui::Rect::from_min_max(egui::pos2(600.0, 200.0), egui::pos2(760.0, 260.0)),
            content,
            size,
        );
        assert_eq!(pivot, egui::Align2::CENTER_BOTTOM);
        assert_eq!(
            pt,
            egui::pos2(680.0, 194.0),
            "the pill hangs 6 px above the bubble, centred on it"
        );

        let (pivot, pt) = reaction_pill_placement(
            egui::Rect::from_min_max(egui::pos2(600.0, 20.0), egui::pos2(760.0, 80.0)),
            content,
            size,
        );
        assert_eq!(pivot, egui::Align2::CENTER_TOP);
        assert_eq!(pt, egui::pos2(680.0, 86.0), "no room above: the pill flips below the bubble");

        let (_, pt) = reaction_pill_placement(
            egui::Rect::from_min_max(egui::pos2(10.0, 200.0), egui::pos2(60.0, 260.0)),
            content,
            size,
        );
        assert_eq!(pt.x, 154.0, "the pill's left edge clamps to the 8 px margin");
    }

    /// On a window narrower than the expanded pill the
    /// clamp range inverts: placement must centre the pill
    /// on the window instead of panicking in clamp.
    #[test]
    fn reaction_pill_placement_centres_when_the_clamp_range_inverts() {
        let content = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 700.0));
        let size = egui::vec2(336.0, 380.0);
        let (_, pt) = reaction_pill_placement(
            egui::Rect::from_min_max(egui::pos2(60.0, 300.0), egui::pos2(140.0, 360.0)),
            content,
            size,
        );
        assert_eq!(pt.x, 100.0, "the pill centres on the narrow window");
    }

    fn run_picker(
        app: &mut App,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        time: f64,
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 700.0),
            )),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_pass(input, |ctx| app.draw_reaction_picker(ctx));
        out.textures_delta.clear();
        out
    }

    /// Opening the picker from the context menu captures the
    /// bubble's rect, and the pill paints above that bubble,
    /// not at the screen centre; picking a quick reaction
    /// applies it and dismisses the pill.
    #[test]
    fn reaction_picker_anchors_above_the_bubble_and_pick_dismisses() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        app.conversation.conversation =
            vec![Message::theirs(4242, "Alice", "hello there", "09:41")];
        let anchor = egui::Rect::from_min_max(egui::pos2(600.0, 300.0), egui::pos2(760.0, 360.0));
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::unique("bubble_menu_anchor"), (4242u64, anchor));
        });
        app.open_reaction_picker(&ctx, 4242);
        assert_eq!(
            app.conversation.reaction_picker_anchor,
            Some(anchor),
            "the open captured the bubble rect"
        );

        let _ = run_picker(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_picker(&mut app, &ctx, Vec::new(), 0.05);
        let at = label_centre(&painted, "\u{1f44d}").expect("the quick reactions painted");
        assert!(at.x > 560.0 && at.y < 300.0, "the pill sits above the anchor bubble, got {at:?}");
        assert!(label_centre(&painted, "Close").is_none(), "the pill carries no close row");

        click(&mut app, &ctx, run_picker, at, 0.10);
        assert_eq!(app.conversation.reaction_picker_id, None, "picking dismissed the pill");
        assert_eq!(
            app.conversation.my_reactions.get(&4242).map(String::as_str),
            Some("\u{1f44d}"),
            "picking applied the reaction through the shared apply path"
        );
    }

    /// While the picker is open the stream refreshes the
    /// live anchor as the bubble scrolls: the stored anchor
    /// (and so the pill) must follow the moved bubble, not
    /// stay on the rect captured at open time.
    #[test]
    fn reaction_picker_anchor_tracks_the_bubble_on_scroll() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        app.conversation.conversation =
            vec![Message::theirs(4242, "Alice", "hello there", "09:41")];
        let anchor = egui::Rect::from_min_max(egui::pos2(600.0, 300.0), egui::pos2(760.0, 360.0));
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::unique("bubble_menu_anchor"), (4242u64, anchor));
        });
        app.open_reaction_picker(&ctx, 4242);
        let _ = run_picker(&mut app, &ctx, Vec::new(), 0.0);

        // The bubble scrolled up: the stream's refreshed
        // live anchor names the new rect.
        let moved = egui::Rect::from_min_max(egui::pos2(600.0, 140.0), egui::pos2(760.0, 200.0));
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::unique("bubble_menu_anchor"), (4242u64, moved));
        });
        let painted = run_picker(&mut app, &ctx, Vec::new(), 0.05);
        assert_eq!(
            app.conversation.reaction_picker_anchor,
            Some(moved),
            "the stored anchor follows the live bubble rect while the picker is open"
        );
        let at = label_centre(&painted, "\u{1f44d}").expect("the quick reactions painted");
        assert!(at.y < 140.0, "the pill hangs above the moved bubble, got {at:?}");
    }

    /// Opening search or the profile dock while the
    /// message-info popup stands closes the popup, so it
    /// cannot stay floating over the surface that took the
    /// screen over.
    #[test]
    fn search_and_profile_open_clear_the_message_info_popup() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        app.open_message_info(4242);
        assert_eq!(app.conversation.message_info_id, Some(4242));
        app.open_chat_search();
        assert_eq!(app.conversation.message_info_id, None, "search clears the info id");
        assert!(app.conversation.chat_search.open, "the search panel is open");

        app.open_message_info(4242);
        app.open_profile_dock();
        assert_eq!(app.conversation.message_info_id, None, "profile clears the info id");
        assert!(app.panels.profile_open, "the profile dock is open");
    }

    /// Opening message info is the popup's own act: it does
    /// not take the dock slot over, so a profile dock that
    /// stands open keeps standing (the popup floats over
    /// the window and closes on its own chrome).
    #[test]
    fn opening_message_info_leaves_the_dock_alone() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        app.panels.profile_open = true;
        app.open_message_info(4242);
        assert_eq!(app.conversation.message_info_id, Some(4242));
        assert!(app.panels.profile_open, "the profile dock is untouched");
    }

    /// The info sections derive only from identity the
    /// receipt entries actually carry: named actors in a
    /// group become per-person rows, a reader is not also
    /// listed as delivered-to, and an actor-less group
    /// receipt stays an aggregate status line.
    #[test]
    fn info_sections_derive_from_the_actors_the_receipts_carry() {
        let entry = |kind, at: &str, actor: Option<&str>| crate::state::ReceiptEntry {
            kind,
            at: at.to_owned(),
            actor: actor.map(str::to_owned),
        };
        let resolve = |actor: &str| match actor {
            "111@s.whatsapp.net" => "Alice".to_owned(),
            "222@s.whatsapp.net" => "Bob".to_owned(),
            other => other.to_owned(),
        };
        let entries = vec![
            entry(backend::ReceiptKind::Sent, "09:00", None),
            entry(backend::ReceiptKind::Delivered, "09:01", Some("111@s.whatsapp.net")),
            entry(backend::ReceiptKind::Delivered, "09:02", Some("222@s.whatsapp.net")),
            entry(backend::ReceiptKind::Read, "09:05", Some("111@s.whatsapp.net")),
            entry(backend::ReceiptKind::Read, "09:06", None),
        ];
        let sections =
            derive_info_sections(&entries, core::model::ChatKind::Group, Some("Group"), resolve);
        assert_eq!(sections.read_by.len(), 1, "only the named reader is a person row");
        assert_eq!(sections.read_by[0].label, "Alice");
        assert_eq!(sections.read_by[0].at, "09:05");
        assert_eq!(sections.delivered_to.len(), 1, "the reader is not also delivered-to");
        assert_eq!(sections.delivered_to[0].label, "Bob");
        assert_eq!(sections.status.len(), 2, "Sent and the actor-less group Read stay aggregate");
    }

    /// In a direct chat an actor-less receipt can only name
    /// the chat's one other person, and a played receipt on
    /// a voice message lands in Played by.
    #[test]
    fn info_sections_use_the_peer_for_actorless_dm_receipts() {
        let entry =
            |kind, at: &str| crate::state::ReceiptEntry { kind, at: at.to_owned(), actor: None };
        let entries = vec![
            entry(backend::ReceiptKind::Delivered, "09:01"),
            entry(backend::ReceiptKind::Played, "09:03"),
        ];
        let sections =
            derive_info_sections(&entries, core::model::ChatKind::Dm, Some("Alice"), |a| {
                a.to_owned()
            });
        assert_eq!(sections.played_by.len(), 1);
        assert_eq!(sections.played_by[0].label, "Alice");
        assert!(sections.delivered_to.is_empty(), "the player is not also delivered-to");
        assert!(sections.status.is_empty(), "nothing is left unattributed in a DM");
    }

    /// In a channel an actor-less receipt must never take
    /// the peer fallback: the fallback label would be the
    /// channel's own title, not a person. Channel receipts
    /// stay aggregate status lines.
    #[test]
    fn info_sections_never_label_channel_receipts_with_the_channel_title() {
        let entry =
            |kind, at: &str| crate::state::ReceiptEntry { kind, at: at.to_owned(), actor: None };
        let entries = vec![
            entry(backend::ReceiptKind::Delivered, "09:01"),
            entry(backend::ReceiptKind::Read, "09:03"),
        ];
        let sections = derive_info_sections(
            &entries,
            core::model::ChatKind::Channel,
            Some("Some Channel"),
            |a| a.to_owned(),
        );
        assert!(sections.read_by.is_empty(), "no person row is invented for a channel");
        assert!(sections.delivered_to.is_empty(), "no person row is invented for a channel");
        assert_eq!(sections.status.len(), 2, "channel receipts stay aggregate");
    }

    /// The info popup paints the derived per-person section
    /// for a receipt whose actor the log recorded, headed by
    /// the message preview.
    #[test]
    fn message_info_popup_paints_read_by_for_a_named_actor() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        let mut msg = Message::mine(4242, "see you at nine", "09:41");
        msg.delivery = Some(core::model::Delivery::Read);
        app.conversation.conversation = vec![msg];
        app.chatlist.chats = vec![{
            let mut chat = core::model::demo_chats().remove(0);
            chat.kind = core::model::ChatKind::Group;
            chat.title = "Weekend Crew".to_owned();
            chat
        }];
        app.chatlist.selected_chat = app.chatlist.chats[0].id;
        app.session.receipt_log.insert(
            4242,
            vec![crate::state::ReceiptEntry {
                kind: backend::ReceiptKind::Read,
                at: "09:45".to_owned(),
                actor: Some("6281234567890@s.whatsapp.net".to_owned()),
            }],
        );
        app.open_message_info(4242);
        let run_popup = |app: &mut App, time: f64| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 700.0),
                )),
                time: Some(time),
                ..Default::default()
            };
            let mut out = ctx.run_pass(input, |ctx| app.draw_message_info(ctx));
            out.textures_delta.clear();
            out
        };
        let _ = run_popup(&mut app, 0.0);
        let out = run_popup(&mut app, 0.05);
        assert!(
            label_centre(&out, "Read by").is_some(),
            "the Read by section painted; painted texts: {:?}",
            out.shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(text) => Some(text.galley.job.text.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        );
        assert!(label_centre(&out, "+6281234567890").is_some(), "the actor's row painted under it");
        assert!(
            label_centre(&out, "see you at nine").is_some(),
            "the message preview heads the popup"
        );
    }

    /// Copy text is a text-message action: a media message's
    /// menu paints its other rows but no Copy text row.
    #[test]
    fn media_message_menu_paints_no_copy_text_row() {
        let ctx = egui::Context::default();
        let mut app = menu_app(&ctx);
        let mut msg = Message::theirs(4243, "Alice", "", "09:42");
        msg.kind = MessageKind::Image { caption: String::new(), view_once: false };
        app.conversation.conversation = vec![msg];
        app.conversation.bubble_menu = Some(4243);

        let _ = run_menu(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_menu(&mut app, &ctx, Vec::new(), 0.05);
        assert!(label_centre(&painted, "Star").is_some(), "the menu itself painted");
        assert!(label_centre(&painted, "Copy text").is_none(), "no copy row for media");
    }

    /// A demo-mode app carrying the demo dataset's chats, in
    /// the state a `--demo` launch builds: `App::new` under a
    /// plain launch starts live and discards the dataset, so
    /// the test installs it the same way the demo branch of
    /// `App::new` does.
    fn picker_app(ctx: &egui::Context) -> App {
        let mut app = menu_app(ctx);
        app.chatlist.chats = core::model::demo_chats();
        app
    }

    fn picker_contact(app: &App, name: &str) -> crate::state::NewChatContact {
        app.new_chat_contacts()
            .into_iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("the demo picker lists {name}"))
    }

    /// A demo chat retitled to a name no portrait table
    /// knows: a roster contact with no photo anywhere.
    fn photo_less_chat(app: &App) -> core::model::Chat {
        let mut chat = app
            .chatlist
            .chats
            .iter()
            .find(|c| c.title == "Mom")
            .expect("the demo set has Mom")
            .clone();
        chat.id = 900;
        chat.title = "Aaron Novak".to_owned();
        chat
    }

    /// The owner's screenshot: Liam Walker's picker row
    /// painted his initials while the chat list behind the
    /// popup painted his portrait. The picker must resolve
    /// the same texture the chat list resolves for the same
    /// chat, for every roster row that has one (David Kim,
    /// the other row in that screenshot, included).
    #[test]
    fn picker_rows_resolve_the_chat_list_photo() {
        let ctx = egui::Context::default();
        let mut app = picker_app(&ctx);
        for name in ["Liam Walker", "David Kim"] {
            let contact = picker_contact(&app, name);
            let chat = app
                .chatlist
                .chats
                .iter()
                .find(|c| Some(c.id) == contact.chat_id)
                .unwrap_or_else(|| panic!("{name} is a roster row"))
                .clone();
            let list_photo = app.chat_avatar_state(&ctx, &chat);
            assert!(list_photo.photo().is_some(), "the chat list paints {name}'s portrait");
            assert_eq!(
                app.new_chat_contact_photo(&ctx, &contact),
                list_photo,
                "the picker row resolves the same photo as the chat list for {name}"
            );
        }
    }

    /// A roster contact with no photo anywhere keeps the
    /// fallback: the picker resolver invents nothing for a
    /// chat the chat list itself paints without a photo.
    #[test]
    fn picker_photos_invent_nothing_the_list_lacks() {
        let ctx = egui::Context::default();
        let mut app = picker_app(&ctx);
        let chat = photo_less_chat(&app);
        app.chatlist.chats.push(chat.clone());
        assert_eq!(app.chat_avatar_state(&ctx, &chat), crate::widgets::AvatarPhoto::Absent);
        let contact = picker_contact(&app, "Aaron Novak");
        assert_eq!(app.new_chat_contact_photo(&ctx, &contact), crate::widgets::AvatarPhoto::Absent);
    }

    /// A saved contact with no chat resolves by its number
    /// JID through the member funnel: in demo mode that
    /// funnel serves the name-keyed portrait table, so a
    /// persona's saved row resolves her portrait, a
    /// stranger's resolves nothing, and a row with no number
    /// has no JID to resolve at all.
    #[test]
    fn picker_saved_rows_resolve_by_number_jid() {
        let ctx = egui::Context::default();
        let mut app = picker_app(&ctx);
        let mom = crate::state::NewChatContact {
            name: "Mom".to_owned(),
            phone: "15550101010".to_owned(),
            username: String::new(),
            chat_id: None,
            jid: String::new(),
            about: String::new(),
        };
        assert_eq!(
            app.new_chat_contact_photo(&ctx, &mom),
            app.demo_avatar(&ctx, "Mom").into(),
            "a saved row resolves the portrait the member funnel serves"
        );
        assert!(app.new_chat_contact_photo(&ctx, &mom).photo().is_some());
        let stranger = crate::state::NewChatContact {
            name: "Aaron Novak".to_owned(),
            phone: "15559999999".to_owned(),
            username: String::new(),
            chat_id: None,
            jid: String::new(),
            about: String::new(),
        };
        assert_eq!(
            app.new_chat_contact_photo(&ctx, &stranger),
            crate::widgets::AvatarPhoto::Absent
        );
        let no_number = crate::state::NewChatContact {
            name: "Mom".to_owned(),
            phone: String::new(),
            username: String::new(),
            chat_id: None,
            jid: String::new(),
            about: String::new(),
        };
        assert_eq!(
            app.new_chat_contact_photo(&ctx, &no_number),
            crate::widgets::AvatarPhoto::Absent
        );
    }

    fn run_new_chat(app: &mut App, ctx: &egui::Context, time: f64) -> egui::FullOutput {
        run_new_chat_events(app, ctx, Vec::new(), time)
    }

    fn run_new_chat_events(
        app: &mut App,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        time: f64,
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 700.0),
            )),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("new_chat_test_root"),
                egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::Vec2::new(900.0, 700.0),
                )),
            );
            app.draw_new_chat_panel(&mut root);
        });
        // No renderer will ever apply this frame's texture
        // deltas; clear them so dropping the output is quiet.
        out.textures_delta.clear();
        out
    }

    fn frame_has_text(out: &egui::FullOutput, text: &str) -> bool {
        out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) => shape.galley.job.text == text,
            _ => false,
        })
    }

    fn frame_photo_textures(out: &egui::FullOutput) -> Vec<egui::TextureId> {
        out.shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Mesh(mesh) => Some(mesh.texture_id),
                _ => None,
            })
            .collect()
    }

    /// The painted picker itself, over the demo roster:
    /// Liam Walker's row paints his portrait mesh (the
    /// chat list's texture), not the "DM" initials, David
    /// Kim's row paints no "DK" either, and a roster contact
    /// with no portrait paints the silhouette fallback.
    #[test]
    fn picker_paints_photos_and_keeps_the_silhouette_fallback() {
        let ctx = egui::Context::default();
        let mut app = picker_app(&ctx);
        let extra = photo_less_chat(&app);
        app.chatlist.chats.push(extra);
        app.panels.new_chat.open = true;
        let liam_tex = app.demo_avatar(&ctx, "Liam Walker").expect("Liam has a demo portrait");
        // The first frames size the popup area and lay the
        // scroll area out; the third paints the settled rows.
        let _ = run_new_chat(&mut app, &ctx, 0.0);
        let _ = run_new_chat(&mut app, &ctx, 0.05);
        let painted = run_new_chat(&mut app, &ctx, 0.10);
        assert!(
            frame_photo_textures(&painted).contains(&liam_tex),
            "Liam's row paints his portrait"
        );
        assert!(!frame_has_text(&painted, "LW"), "no initials disc for Liam");
        assert!(!frame_has_text(&painted, "DK"), "no initials disc for David Kim");
        assert!(!frame_has_text(&painted, "AN"), "the photo-less row paints no initials");
    }

    /// The self entry always renders in the picker: in demo
    /// mode the demo account's seed gives it the native
    /// "@username (You)" title over the message-yourself
    /// line, where the row used to vanish whenever no own
    /// identity had loaded.
    #[test]
    fn picker_always_paints_the_self_entry() {
        let ctx = egui::Context::default();
        let mut app = picker_app(&ctx);
        app.panels.new_chat.open = true;
        let _ = run_new_chat(&mut app, &ctx, 0.0);
        let _ = run_new_chat(&mut app, &ctx, 0.05);
        let painted = run_new_chat(&mut app, &ctx, 0.10);
        assert!(frame_has_text(&painted, "@t3z4 (You)"), "the self row shows the @username form");
        assert!(frame_has_text(&painted, "Message yourself"), "the self row's subtitle paints");
    }

    /// The panel header title wears the large panel-title
    /// step (22 pt semibold, the other panels' header),
    /// not the 15 pt medium row step.
    #[test]
    fn new_chat_title_wears_the_panel_title_step() {
        let ctx = egui::Context::default();
        let mut app = picker_app(&ctx);
        app.panels.new_chat.open = true;
        let _ = run_new_chat(&mut app, &ctx, 0.0);
        let painted = run_new_chat(&mut app, &ctx, 0.05);
        let size = painted.shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text == "New chat" => {
                shape.galley.job.sections.first().map(|section| section.format.font_id.size)
            }
            _ => None,
        });
        assert_eq!(size, Some(22.0), "the header title is the panel-title step");
    }

    /// The regression this flow fix exists for: with NO
    /// conversation open, clicking the picker's New group row
    /// used to close the panel and arm a dialog flag that only
    /// the conversation's popup pass ever rendered, so the
    /// click landed on the plain chat list (a dead end, and
    /// the dialog then surfaced uninvited when any chat was
    /// opened later). The row now moves the panel itself to
    /// the participant-picker page.
    #[test]
    fn new_group_row_opens_the_participant_picker_with_no_conversation_open() {
        let ctx = egui::Context::default();
        let mut app = picker_app(&ctx);
        assert!(!app.shell.conversation_open, "the test runs with no conversation open");
        app.panels.new_chat.open = true;
        let _ = run_new_chat(&mut app, &ctx, 0.0);
        let _ = run_new_chat(&mut app, &ctx, 0.05);
        let painted = run_new_chat(&mut app, &ctx, 0.10);
        let at = label_centre(&painted, "New group").expect("the picker paints the New group row");
        let press = vec![
            egui::Event::PointerMoved(at),
            egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let _ = run_new_chat_events(&mut app, &ctx, press, 0.15);
        let release = vec![egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }];
        let _ = run_new_chat_events(&mut app, &ctx, release, 0.20);
        assert!(app.panels.new_chat.open, "the panel stays open for the group flow");
        assert_eq!(
            app.panels.new_chat.step,
            crate::state::NewChatStep::GroupParticipants,
            "the click lands on the participant picker page"
        );
        // The drill into the participant page runs the
        // panel slide at its stated span (300 ms), so the
        // settled frame must come after it completes:
        // with no motion setting left to make it instant,
        // the frame right after the click is still
        // mid-slide.
        let mut settled = run_new_chat(&mut app, &ctx, 0.30);
        for t in [0.40, 0.50, 0.55, 0.60] {
            settled = run_new_chat(&mut app, &ctx, t);
        }
        assert!(
            frame_has_text(&settled, "Add participants"),
            "the participant picker page paints its title"
        );
    }

    /// The flow's plumbing end to end in demo mode: enter the
    /// flow, pick a participant (a second tap unpicks), name
    /// the group on the info page, and the create carries the
    /// picked participant and clears the draft.
    #[test]
    fn group_flow_creates_a_group_from_the_picked_participants() {
        let ctx = egui::Context::default();
        let mut app = picker_app(&ctx);
        let mom = picker_contact(&app, "Mom");
        crate::rich_ui::group_create::start_new_group(&mut app);
        assert!(app.panels.new_chat.open);
        assert_eq!(app.panels.new_chat.step, crate::state::NewChatStep::GroupParticipants);
        crate::rich_ui::group_create::toggle_participant(&mut app, &mom);
        assert_eq!(app.panels.groups.create_participants.len(), 1);
        crate::rich_ui::group_create::toggle_participant(&mut app, &mom);
        assert!(app.panels.groups.create_participants.is_empty(), "a second tap unpicks");
        crate::rich_ui::group_create::toggle_participant(&mut app, &mom);
        app.panels.new_chat.step = crate::state::NewChatStep::GroupInfo;
        app.panels.groups.create_name = "Family".to_owned();
        assert!(app.do_create_group());
        let created =
            app.chatlist.chats.iter().find(|c| c.title == "Family").expect("the group exists");
        assert_eq!(created.kind, core::model::ChatKind::Group);
        assert!(created.subtitle.contains("Mom"), "the picked participant rides the create");
        assert!(app.panels.groups.create_participants.is_empty(), "the draft clears after create");
    }

    /// The dialpad step paints the native content only: the
    /// homegrown linked-session line is gone from the frame.
    #[test]
    fn dialpad_paints_no_linked_session_line() {
        let ctx = egui::Context::default();
        let mut app = picker_app(&ctx);
        app.panels.new_chat.open = true;
        app.panels.new_chat.step = crate::state::NewChatStep::Dialpad;
        let _ = run_new_chat(&mut app, &ctx, 0.0);
        let _ = run_new_chat(&mut app, &ctx, 0.05);
        let painted = run_new_chat(&mut app, &ctx, 0.10);
        assert!(frame_has_text(&painted, "Enter a phone number to start a chat"));
        assert!(
            !frame_has_text(&painted, "Starting a chat by number needs a linked session."),
            "no homegrown line on the dialpad"
        );
    }
}

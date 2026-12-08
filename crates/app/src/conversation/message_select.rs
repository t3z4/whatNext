//! Message multi-select: the header menu's Select messages
//! mode. While it stands, every bubble carries a checkbox
//! and a click toggles it instead of acting on the message;
//! the selection bar under the header carries the count and
//! the bulk actions (copy, star, delete for me), each riding
//! the same per-message path the message menu uses.

use crate::state::App;
use crate::theme::rgb;
use core::theme::Tokens;
use eframe::egui::{self, RichText};

/// The text a bulk copy puts on the clipboard: the selected
/// messages' visible text in conversation order, one per
/// line, deleted and view-once bodies already redacted by
/// the visible-text rule. Empty selections copy nothing.
fn selected_copy_text(
    conversation: &[core::model::Message],
    selected: &std::collections::HashSet<u64>,
) -> String {
    conversation
        .iter()
        .filter(|m| selected.contains(&m.id))
        .map(core::filter::visible_text)
        .filter(|text| !text.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

impl App {
    /// Enters multi-select for the open chat with an empty
    /// selection.
    pub(crate) fn start_message_selection(&mut self, chat_id: u64) {
        self.conversation.selecting_messages = true;
        self.conversation.selected_messages.clear();
        self.conversation.selection_chat_id = chat_id;
    }

    /// Leaves multi-select and drops the selection.
    pub(crate) fn end_message_selection(&mut self) {
        self.conversation.selecting_messages = false;
        self.conversation.selected_messages.clear();
    }

    /// The selection bar under the conversation header while
    /// multi-select stands: close, the live count, and the
    /// bulk actions. Delete arms on the first click and
    /// fires on the second, the house confirmation
    /// discipline for a destructive bulk action with no
    /// modal of its own.
    pub(crate) fn draw_message_selection_bar(&mut self, ui: &mut egui::Ui, t: Tokens) {
        if !self.conversation.selecting_messages {
            return;
        }
        if self.conversation.selection_chat_id != self.chatlist.selected_chat {
            self.end_message_selection();
            return;
        }
        let count = self.conversation.selected_messages.len();
        let armed_id = egui::Id::unique("message_selection_delete_armed");
        let mut armed = ui.ctx().data(|d| d.get_temp::<bool>(armed_id)).unwrap_or(false);
        let mut close = false;
        let mut copy = false;
        let mut star = false;
        let mut delete = false;
        egui::Frame::new()
            .fill(rgb(t.bg_panel_alt))
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if crate::widgets::icon_button(
                        ui,
                        t,
                        crate::icons::Icon::X,
                        28.0,
                        &crate::i18n::t("common.close"),
                        None,
                    )
                    .clicked()
                    {
                        close = true;
                    }
                    ui.label(
                        RichText::new(crate::i18n::tf(
                            "conversation.selected_count",
                            "count",
                            &count.to_string(),
                        ))
                        .size(13.0)
                        .color(rgb(t.text_primary)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let delete_label = crate::i18n::t(if armed {
                            "conversation.delete_selected_confirm"
                        } else {
                            "conversation.delete_selected"
                        });
                        if crate::widgets::button_enabled(
                            ui,
                            t,
                            &delete_label,
                            crate::widgets::Btn::Danger,
                            count > 0,
                        )
                        .clicked()
                        {
                            if armed {
                                delete = true;
                            } else {
                                armed = true;
                            }
                        }
                        if crate::widgets::button_enabled(
                            ui,
                            t,
                            &crate::i18n::t("conversation.star_selected"),
                            crate::widgets::Btn::Secondary,
                            count > 0,
                        )
                        .clicked()
                        {
                            star = true;
                        }
                        if crate::widgets::button_enabled(
                            ui,
                            t,
                            &crate::i18n::t("conversation.copy_selected"),
                            crate::widgets::Btn::Secondary,
                            count > 0,
                        )
                        .clicked()
                        {
                            copy = true;
                        }
                    });
                });
            });
        if close {
            armed = false;
            self.end_message_selection();
        }
        armed = self.apply_selection_bar_actions(ui, armed, copy, star, delete);
        ui.ctx().data_mut(|d| d.insert_temp(armed_id, armed));
    }

    /// Applies the selection bar's bulk actions after the
    /// bar draws. Returns the delete-arm state to carry to
    /// the next frame.
    fn apply_selection_bar_actions(
        &mut self,
        ui: &mut egui::Ui,
        mut armed: bool,
        copy: bool,
        star: bool,
        delete: bool,
    ) -> bool {
        if copy {
            let text = selected_copy_text(
                &self.conversation.conversation,
                &self.conversation.selected_messages,
            );
            if !text.is_empty() {
                ui.ctx().copy_text(text);
                self.shell.notice =
                    Some(crate::state::Notice::info(crate::i18n::t("conversation.copied")));
            }
        }
        if star {
            // Star the unstarred selected messages through
            // the message menu's own toggle; an already
            // starred message keeps its star, so the bulk
            // action never unstars by accident.
            let ids: Vec<u64> = self
                .conversation
                .conversation
                .iter()
                .filter(|m| self.conversation.selected_messages.contains(&m.id) && !m.starred)
                .map(|m| m.id)
                .collect();
            for id in ids {
                self.toggle_star_message(id);
            }
            self.end_message_selection();
        }
        if delete {
            armed = false;
            let ids: Vec<u64> = self
                .conversation
                .conversation
                .iter()
                .filter(|m| self.conversation.selected_messages.contains(&m.id))
                .map(|m| m.id)
                .collect();
            for id in ids {
                self.delete_for_me(id);
            }
            self.end_message_selection();
        }
        armed
    }

    /// The multi-select overlay on one painted bubble: a
    /// wash over a selected bubble, its checkbox at the
    /// bubble's top-left, and a click anywhere on the
    /// bubble toggling the selection. The caller suppresses
    /// the bubble's own actions while this stands.
    pub(crate) fn message_selection_overlay(
        ui: &mut egui::Ui,
        t: Tokens,
        msg_id: u64,
        bubble_rect: egui::Rect,
        selected_messages: &mut std::collections::HashSet<u64>,
    ) {
        let selected = selected_messages.contains(&msg_id);
        if selected {
            let wash = rgb(t.accent);
            let wash =
                egui::Color32::from_rgba_unmultiplied(wash.r(), wash.g(), wash.b(), 36);
            ui.painter().rect_filled(
                bubble_rect.expand(3.0),
                egui::CornerRadius::same(crate::bubble::BUBBLE_RADIUS + 2),
                wash,
            );
        }
        let center = egui::pos2(bubble_rect.left() + 2.0, bubble_rect.top() + 2.0);
        ui.painter().circle_filled(
            center,
            10.0,
            rgb(if selected { t.accent } else { t.bg_panel }),
        );
        ui.painter().circle_stroke(
            center,
            10.0,
            egui::Stroke::new(1.6_f32, rgb(if selected { t.accent } else { t.text_faint })),
        );
        if selected {
            crate::icons::draw(
                ui.painter(),
                crate::icons::Icon::Check,
                center,
                13.0,
                rgb(t.on_accent()),
                rgb(t.accent),
            );
        }
        let response = ui.interact(
            bubble_rect,
            egui::Id::unique(("message_select", msg_id)),
            egui::Sense::click(),
        );
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            if selected {
                selected_messages.remove(&msg_id);
            } else {
                selected_messages.insert(msg_id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::selected_copy_text;
    use std::collections::HashSet;

    #[test]
    fn bulk_copy_keeps_conversation_order_and_skips_unselected() {
        let mut msgs = core::model::demo_chats()
            .into_iter()
            .find(|chat| chat.messages.len() >= 2)
            .expect("a demo chat with messages")
            .messages;
        assert!(msgs.len() >= 2, "the demo chat carries messages");
        msgs[0].body = "first".to_owned();
        msgs[1].body = "second".to_owned();
        let selected: HashSet<u64> = [msgs[1].id, msgs[0].id].into_iter().collect();
        assert_eq!(selected_copy_text(&msgs, &selected), "first\nsecond");
        assert_eq!(selected_copy_text(&msgs, &HashSet::new()), "");
    }
}

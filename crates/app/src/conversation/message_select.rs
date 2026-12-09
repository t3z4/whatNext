//! Message multi-select: the header menu's Select messages
//! mode. While it stands, every bubble carries a checkbox
//! and a click toggles it instead of acting on the message;
//! the selection bar under the header carries the count and
//! the bulk actions (copy, star, delete for me), each riding
//! the same per-message path the message menu uses. The
//! selection itself is transient UI state in egui's temp
//! data (the delete-arm flag's own home), not app state:
//! it never outlives the chat it was made in.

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

/// The standing multi-selection: its chat and the picked
/// message ids. Stored in egui temp data, keyed by
/// [`selection_id`].
#[derive(Clone, Default)]
struct MessageSelection {
    chat_id: u64,
    selected: std::collections::HashSet<u64>,
}

fn selection_id() -> egui::Id {
    egui::Id::unique("message_selection")
}

/// The selection rides in temp data behind an `Arc`: the
/// stream asks whether the mode stands once per painted
/// message and the overlay asks once more, and temp data
/// clones what it hands out, so a plain struct was
/// deep-cloned (set included) per message per frame.
fn load_selection(ctx: &egui::Context) -> Option<std::sync::Arc<MessageSelection>> {
    ctx.data(|d| d.get_temp::<std::sync::Arc<MessageSelection>>(selection_id()))
}

fn store_selection(ctx: &egui::Context, selection: Option<std::sync::Arc<MessageSelection>>) {
    ctx.data_mut(|d| match selection {
        Some(selection) => {
            d.insert_temp(selection_id(), selection);
        }
        None => d.remove::<std::sync::Arc<MessageSelection>>(selection_id()),
    });
}

/// Enters multi-select for the open chat with an empty
/// selection.
pub(crate) fn start_message_selection(ctx: &egui::Context, chat_id: u64) {
    store_selection(
        ctx,
        Some(std::sync::Arc::new(MessageSelection {
            chat_id,
            selected: std::collections::HashSet::new(),
        })),
    );
}

/// Leaves multi-select and drops the selection.
fn end_message_selection(ctx: &egui::Context) {
    store_selection(ctx, None);
}

/// Whether multi-select stands for this chat, so the
/// stream suppresses bubble actions and paints the
/// checkboxes instead.
pub(crate) fn message_selection_active(ctx: &egui::Context, chat_id: u64) -> bool {
    load_selection(ctx).is_some_and(|selection| selection.chat_id == chat_id)
}

/// The selection bar under the conversation header while
/// multi-select stands: close, the live count, and the
/// bulk actions. Delete arms on the first click and
/// fires on the second, the house confirmation
/// discipline for a destructive bulk action with no
/// modal of its own.
pub(crate) fn draw_message_selection_bar(app: &mut App, ui: &mut egui::Ui, t: Tokens) {
    let Some(selection) = load_selection(ui.ctx()) else {
        return;
    };
    if selection.chat_id != app.chatlist.selected_chat {
        end_message_selection(ui.ctx());
        return;
    }
    let selected = &selection.selected;
    let count = selected.len();
    let armed_id = egui::Id::unique("message_selection_delete_armed");
    let mut armed = ui.ctx().data(|d| d.get_temp::<bool>(armed_id)).unwrap_or(false);
    let mut close = false;
    let mut copy = false;
    let mut star = false;
    let mut delete = false;
    egui::Frame::new().fill(rgb(t.bg_panel_alt)).inner_margin(egui::Margin::symmetric(12, 6)).show(
        ui,
        |ui| {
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
        },
    );
    if close {
        armed = false;
        end_message_selection(ui.ctx());
    }
    armed = apply_selection_bar_actions(app, ui, armed, copy, star, delete, selected);
    ui.ctx().data_mut(|d| d.insert_temp(armed_id, armed));
}

/// Applies the selection bar's bulk actions after the
/// bar draws. Returns the delete-arm state to carry to
/// the next frame.
fn apply_selection_bar_actions(
    app: &mut App,
    ui: &mut egui::Ui,
    mut armed: bool,
    copy: bool,
    star: bool,
    delete: bool,
    selected: &std::collections::HashSet<u64>,
) -> bool {
    if copy {
        let text = selected_copy_text(&app.conversation.conversation, selected);
        if !text.is_empty() {
            ui.ctx().copy_text(text);
            app.shell.notice =
                Some(crate::state::Notice::info(crate::i18n::t("conversation.copied")));
        }
    }
    if star {
        // Star the unstarred selected messages through
        // the message menu's own toggle; an already
        // starred message keeps its star, so the bulk
        // action never unstars by accident.
        let ids: Vec<u64> = app
            .conversation
            .conversation
            .iter()
            .filter(|m| selected.contains(&m.id) && !m.starred)
            .map(|m| m.id)
            .collect();
        for id in ids {
            app.toggle_star_message(id);
        }
        end_message_selection(ui.ctx());
    }
    if delete {
        armed = false;
        let ids: Vec<u64> = app
            .conversation
            .conversation
            .iter()
            .filter(|m| selected.contains(&m.id))
            .map(|m| m.id)
            .collect();
        for id in ids {
            app.delete_for_me(id);
        }
        end_message_selection(ui.ctx());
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
) {
    let Some(selection) = load_selection(ui.ctx()) else {
        return;
    };
    let selected = selection.selected.contains(&msg_id);
    if selected {
        let wash = rgb(t.accent);
        let wash = egui::Color32::from_rgba_unmultiplied(wash.r(), wash.g(), wash.b(), 36);
        ui.painter().rect_filled(
            bubble_rect.expand(3.0),
            egui::CornerRadius::same(crate::bubble::BUBBLE_RADIUS + 2),
            wash,
        );
    }
    let center = egui::pos2(bubble_rect.left() + 2.0, bubble_rect.top() + 2.0);
    ui.painter().circle_filled(center, 10.0, rgb(if selected { t.accent } else { t.bg_panel }));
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
    let select_label = crate::i18n::t("conversation.select_messages");
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, true, selected, select_label.clone())
    });
    if response.has_focus() {
        ui.painter().rect_stroke(
            bubble_rect.expand(3.0),
            egui::CornerRadius::same(crate::bubble::BUBBLE_RADIUS + 2),
            egui::Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        let mut selection = (*selection).clone();
        if selected {
            selection.selected.remove(&msg_id);
        } else {
            selection.selected.insert(msg_id);
        }
        store_selection(ui.ctx(), Some(std::sync::Arc::new(selection)));
    }
}

#[cfg(test)]
mod tests {
    use super::selected_copy_text;
    use std::collections::HashSet;

    #[test]
    fn bulk_copy_keeps_conversation_order_and_skips_unselected() {
        let msgs = vec![
            core::model::Message::mine(1, "first", "10:00"),
            core::model::Message::theirs(2, "Sarah", "second", "10:01"),
            core::model::Message::mine(3, "third", "10:02"),
        ];
        let selected: HashSet<u64> = [2, 1].into_iter().collect();
        assert_eq!(selected_copy_text(&msgs, &selected), "first\nsecond");
        assert_eq!(selected_copy_text(&msgs, &HashSet::new()), "");
    }
}

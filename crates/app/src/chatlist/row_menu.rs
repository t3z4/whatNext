//! The chat-row context menu: a hand-drawn anchored popup at
//! the native menu's measured metrics (owner frame S7).
//! The stock egui context
//! popup cannot carry these numbers: its width falls back to
//! egui's default area size (~600 pt) and its fill is the
//! generic popup tone, so the menu is drawn here like every
//! other floating surface in the app, in an `Area` with its
//! own frame, dismissal and placement.

use super::rows::RowPick;
use crate::state::RowMenuState;
use core::theme::Tokens;
use egui::{Pos2, Rect, Vec2};

/// The menu's widest box (S7: 305 px at the owner's 125%
/// display scale = 244 pt, measured with the Export rows the
/// owner has since deleted). The live width hugs the longest
/// label actually shown (owner, 9 Dec 2026: compact vertical,
/// width by content), capped at the measured native box.
pub(super) const ROW_MENU_W: f32 = 244.0;
/// The narrowest the row menu may hug to, so a short-label
/// locale still reads as a menu, not a sliver.
const ROW_MENU_MIN_W: f32 = 184.0;

/// The menu width for this chat's labels: label inset (52 pt)
/// plus the longest label plus a 20 pt trailing inset, clamped
/// to the compact floor and the measured native cap.
fn row_menu_width(ctx: &egui::Context, chat: &core::model::Chat, blocked: bool) -> f32 {
    let labels = [
        crate::i18n::t(if chat.archived { "chats.unarchive_chat" } else { "chats.archive_chat" }),
        crate::i18n::t(if chat.muted { "chats.unmute_chat" } else { "chats.mute_chat" }),
        crate::i18n::t(if chat.pinned { "conversation.unpin" } else { "conversation.pin" }),
        crate::i18n::t(if chat.unread == 0 {
            "conversation.mark_unread"
        } else {
            "chats.mark_read"
        }),
        crate::i18n::t(if chat.favorite {
            "profile.remove_favorite"
        } else {
            "profile.add_favorite"
        }),
        crate::i18n::t("lists.change_list"),
        crate::i18n::t("lists.add_to_list"),
        crate::i18n::t(if blocked { "common.unblock" } else { "conversation.safety_block" }),
        crate::i18n::t("chat.clear_menu"),
        crate::i18n::t("chat.delete_menu"),
    ];
    let longest = labels
        .iter()
        .map(|label| {
            ctx.fonts_mut(|fonts| {
                fonts
                    .layout_no_wrap(
                        label.clone(),
                        egui::FontId::proportional(14.0),
                        egui::Color32::WHITE,
                    )
                    .size()
                    .x
            })
        })
        .fold(0.0_f32, f32::max);
    // Submenu chevrons reserve their slot past the label.
    (52.0 + longest + 36.0).clamp(ROW_MENU_MIN_W, ROW_MENU_W)
}

/// The menu's corner radius is the panel step of the radius
/// ladder (`t.radius.panel`, WDS 16 at native scale; owner
/// decision of 7 Dec 01:54 aligns menu radius to the WDS
/// value, not the old house 20), so a custom radius scale
/// moves this menu with every other popup.
///
/// One row's height (S7 pitch 51.5 px = 41.2 pt).
const ROW_MENU_ROW_H: f32 = 41.0;

/// The menu's vertical padding, top and bottom (S7: the first
/// row's centre sits ~28.5 pt from the top = 9 + 41 / 2).
const ROW_MENU_PAD_Y: i8 = 9;

/// How many rows the menu shows for this chat, in the native
/// order the owner named (9 Dec 2026): Archive, Mute, Pin,
/// Mark unread/read, Favorite, List, Block (DM only), Clear,
/// Delete. Groups and channels carry no Block row.
fn row_menu_rows(chat: &core::model::Chat) -> usize {
    if chat.kind == core::model::ChatKind::Dm {
        9
    } else {
        8
    }
}

/// The menu's total height for this chat: rows plus the
/// frame's vertical padding.
pub(super) fn row_menu_height(chat: &core::model::Chat) -> f32 {
    row_menu_rows(chat) as f32 * ROW_MENU_ROW_H + 2.0 * f32::from(ROW_MENU_PAD_Y)
}

/// Where the menu goes: its top-left at the click point,
/// shifted back inside the screen when the box would spill
/// past the right or bottom edge (opening upward from the
/// anchor when it would spill below).
pub(super) fn row_menu_pos(anchor: Pos2, size: Vec2, screen: Rect) -> Pos2 {
    let mut pos = anchor;
    if pos.x + size.x > screen.right() - 4.0 {
        pos.x = (screen.right() - 4.0 - size.x).max(screen.left() + 4.0);
    }
    if pos.y + size.y > screen.bottom() - 4.0 {
        pos.y = (anchor.y - size.y).max(screen.top() + 4.0);
    }
    pos
}

/// Draws the open row menu, if any, and applies its dismissal
/// rules: a pick (recorded in `row_action`), Escape, or a
/// click outside the menu closes it; the frame it opened on
/// is exempt, because the click that opened it is still in
/// that frame's input. A right-click on another row re-anchors
/// instead: the list loop rewrites the state (and its frame)
/// before this runs. The entrance is the shared menu motion
/// (fade, rise, scale from the anchor, `popup_phase` plus
/// `menu_transform`), the same one the message menu wears;
/// this menu used to pop in at full opacity while its sibling
/// morphed. Dismissal still clears the state at once, so
/// there is no exit run: the caller stops calling once the
/// state is gone, and `draw_chat_list_qa_menus` resets the
/// phase while no menu stands so the next open replays it.
pub(super) fn draw_row_menu_popup(
    ctx: &egui::Context,
    t: Tokens,
    menu: &mut Option<RowMenuState>,
    chat: &core::model::Chat,
    blocked: bool,
    has_list: bool,
    row_action: &std::cell::Cell<Option<(u64, RowPick)>>,
) {
    let Some(open) = *menu else { return };
    if open.chat_id != chat.id {
        *menu = None;
        return;
    }
    let size = Vec2::new(row_menu_width(ctx, chat, blocked), row_menu_height(chat));
    let pos = row_menu_pos(open.anchor, size, ctx.content_rect());
    let rect = Rect::from_min_size(pos, size);
    // The Mute submenu flyout stands beside the menu (right
    // when it fits, left otherwise), aligned to the Mute row.
    let fly_w = 216.0;
    let fly_h = 3.0 * ROW_MENU_ROW_H + 2.0 * f32::from(ROW_MENU_PAD_Y);
    let screen = ctx.content_rect();
    let fly_x = if rect.right() + 4.0 + fly_w <= screen.right() - 4.0 {
        rect.right() + 4.0
    } else {
        (rect.left() - 4.0 - fly_w).max(screen.left() + 4.0)
    };
    let fly_y = (rect.top() + f32::from(ROW_MENU_PAD_Y) + ROW_MENU_ROW_H)
        .min(screen.bottom() - 4.0 - fly_h)
        .max(screen.top() + 4.0);
    let fly_rect = Rect::from_min_size(Pos2::new(fly_x, fly_y), Vec2::new(fly_w, fly_h));
    let frame_nr = ctx.cumulative_frame_nr();
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        // Escape steps out one layer at a time: with focus
        // in the Mute flyout it closes the flyout and
        // returns focus to the Mute row, and only a bare
        // menu closes outright.
        let flyout_focused = ctx
            .data(|d| d.get_temp::<bool>(egui::Id::unique("chat_row_mute_flyout_focused")))
            .unwrap_or(false);
        if open.mute_submenu && flyout_focused {
            ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
            });
            if let Some(state) = menu {
                state.mute_submenu = false;
            }
            if let Some(mute_row) =
                ctx.data(|d| d.get_temp::<egui::Id>(egui::Id::unique("chat_row_mute_row")))
            {
                ctx.memory_mut(|m| m.request_focus(mute_row));
            }
            return;
        }
        *menu = None;
        crate::widgets::menu_scope_close(ctx, "chat_row_menu", None);
        crate::widgets::menu_scope_close(ctx, "chat_row_mute_submenu", None);
        return;
    }
    if open.opened_frame != frame_nr
        && ctx.input(|i| i.pointer.any_click())
        && ctx
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|p| !rect.contains(p) && !(open.mute_submenu && fly_rect.contains(p)))
    {
        *menu = None;
        crate::widgets::menu_scope_close(ctx, "chat_row_menu", None);
        crate::widgets::menu_scope_close(ctx, "chat_row_mute_submenu", None);
        return;
    }
    let Some(phase) = crate::anim::popup_phase(ctx, "chat_row_menu", true) else {
        return;
    };
    let mute_open = std::cell::Cell::new(open.mute_submenu);
    let menu_anchor =
        ctx.data(|d| d.get_temp::<egui::Id>(egui::Id::unique("chat_row_menu_anchor_id")));
    crate::widgets::menu_scope_begin(ctx, "chat_row_menu", menu_anchor);
    egui::Area::new(egui::Id::unique("chat_row_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            if phase < 0.999 {
                ui.set_opacity(phase);
            }
            egui::Frame::new()
                .fill(crate::theme::context_menu_fill(t))
                .corner_radius(egui::CornerRadius::same(t.radius.panel))
                .stroke(egui::Stroke::new(1.0_f32, crate::theme::rgb(t.border)))
                .shadow(crate::theme::overlay_shadow(t))
                .inner_margin(egui::Margin::symmetric(0, ROW_MENU_PAD_Y))
                .show(ui, |ui| {
                    ui.set_width(size.x);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    row_context_menu(ui, chat, blocked, has_list, rect, &mute_open, row_action, t);
                });
        });
    crate::widgets::menu_scope_end(ctx, "chat_row_menu");
    crate::anim::menu_transform(ctx, egui::Id::unique("chat_row_menu"), open.anchor, phase);
    if mute_open.get() && !chat.muted {
        let mute_row =
            ctx.data(|d| d.get_temp::<egui::Id>(egui::Id::unique("chat_row_mute_row")));
        crate::widgets::menu_scope_begin(ctx, "chat_row_mute_submenu", mute_row);
        egui::Area::new(egui::Id::unique("chat_row_mute_submenu"))
            .order(egui::Order::Foreground)
            .fixed_pos(fly_rect.min)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(crate::theme::context_menu_fill(t))
                    .corner_radius(egui::CornerRadius::same(t.radius.panel))
                    .stroke(egui::Stroke::new(1.0_f32, crate::theme::rgb(t.border)))
                    .shadow(crate::theme::overlay_shadow(t))
                    .inner_margin(egui::Margin::symmetric(0, ROW_MENU_PAD_Y))
                    .show(ui, |ui| {
                        ui.set_width(fly_w);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let mut flyout_focused = false;
                        for (label, choice) in [
                            (
                                crate::i18n::t("conversation.mute_8_hours"),
                                crate::live::MuteChoice::Hours8,
                            ),
                            (
                                crate::i18n::t("conversation.mute_1_week"),
                                crate::live::MuteChoice::Week,
                            ),
                            (
                                crate::i18n::t("conversation.mute_always"),
                                crate::live::MuteChoice::Always,
                            ),
                        ] {
                            let resp = crate::widgets::menu_item_context(
                                ui,
                                t,
                                crate::icons::Icon::BellOff,
                                &label,
                                false,
                            );
                            // ArrowRight on the Mute row asked
                            // to enter the flyout: its first
                            // row takes focus as it paints.
                            let enter = ui.ctx().data_mut(|d| {
                                let id = egui::Id::unique("chat_row_mute_enter");
                                let enter = d.get_temp::<bool>(id).unwrap_or(false);
                                if enter {
                                    d.insert_temp(id, false);
                                }
                                enter
                            });
                            if enter {
                                resp.request_focus();
                            }
                            if resp.has_focus() {
                                flyout_focused = true;
                                // ArrowLeft steps back to the
                                // Mute row and drops the flyout,
                                // the native submenu exit.
                                if ui.ctx().input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                                    ui.ctx().input_mut(|i| {
                                        i.consume_key(
                                            egui::Modifiers::NONE,
                                            egui::Key::ArrowLeft,
                                        );
                                    });
                                    mute_open.set(false);
                                    if let Some(mute_row) = ui.ctx().data(|d| {
                                        d.get_temp::<egui::Id>(egui::Id::unique(
                                            "chat_row_mute_row",
                                        ))
                                    }) {
                                        ui.ctx().memory_mut(|m| m.request_focus(mute_row));
                                    }
                                }
                            }
                            if resp.clicked() {
                                row_action.set(Some((chat.id, RowPick::Mute(choice))));
                            }
                        }
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(
                                egui::Id::unique("chat_row_mute_flyout_focused"),
                                flyout_focused,
                            );
                        });
                    });
            });
    }
    if mute_open.get() && !chat.muted {
        crate::widgets::menu_scope_end(ctx, "chat_row_mute_submenu");
    }
    if let Some(state) = menu {
        state.mute_submenu = mute_open.get();
    }
    if row_action.get().is_some() {
        *menu = None;
        crate::widgets::menu_scope_close(ctx, "chat_row_menu", None);
        crate::widgets::menu_scope_close(ctx, "chat_row_mute_submenu", None);
    }
}

/// One plain menu row: hovering it closes the Mute flyout,
/// the way the native menu drops a submenu once the pointer
/// moves to a sibling row, and a click records the pick.
/// The Mute row itself is drawn by the caller, because
/// hovering it opens the flyout instead.
#[allow(clippy::too_many_arguments)]
fn menu_row(
    ui: &mut egui::Ui,
    t: Tokens,
    icon: crate::icons::Icon,
    label: &str,
    danger: bool,
    mute_open: &std::cell::Cell<bool>,
    row_action: &std::cell::Cell<Option<(u64, RowPick)>>,
    chat_id: u64,
    pick: RowPick,
) {
    let resp = crate::widgets::menu_item_context(ui, t, icon, label, danger);
    if resp.hovered() {
        mute_open.set(false);
    }
    if resp.clicked() {
        row_action.set(Some((chat_id, pick)));
    }
}

/// The menu body, in the native order the owner named
/// (9 Dec 2026): Archive/Unarchive, Mute (submenu flyout) or
/// Unmute, Pin/Unpin, Mark unread/read, Add/Remove favorite,
/// Add to list / Change list (the list checklist submenu),
/// Block/Unblock (DM only), Clear chat, Delete chat. Every
/// row is wired to its real path in `apply_chat_row_action`;
/// the body only records the pick in `row_action`.
#[allow(clippy::too_many_arguments)]
fn row_context_menu(
    ui: &mut egui::Ui,
    chat: &core::model::Chat,
    blocked: bool,
    has_list: bool,
    menu_rect: Rect,
    mute_open: &std::cell::Cell<bool>,
    row_action: &std::cell::Cell<Option<(u64, RowPick)>>,
    t: Tokens,
) {
    use crate::icons::Icon;
    let row = |ui: &mut egui::Ui, icon: Icon, label: &str, danger: bool, pick: RowPick| {
        menu_row(ui, t, icon, label, danger, mute_open, row_action, chat.id, pick);
    };
    let archive_label =
        crate::i18n::t(if chat.archived { "chats.unarchive_chat" } else { "chats.archive_chat" });
    row(ui, Icon::Archive, &archive_label, false, RowPick::SetArchived(!chat.archived));
    if chat.muted {
        row(ui, Icon::Bell, &crate::i18n::t("chats.unmute_chat"), false, RowPick::Unmute);
    } else {
        let resp = crate::widgets::menu_item_context_submenu(
            ui,
            t,
            Icon::BellOff,
            &crate::i18n::t("chats.mute_chat"),
        );
        ui.ctx().data_mut(|d| {
            d.insert_temp(egui::Id::unique("chat_row_mute_row"), resp.id);
        });
        if resp.hovered() || resp.clicked() {
            mute_open.set(true);
        }
        // ArrowRight on the focused submenu row opens the
        // flyout and enters it, the native submenu step;
        // the flyout's first row takes focus as it paints.
        if resp.has_focus() && ui.ctx().input(|i| i.key_pressed(egui::Key::ArrowRight)) {
            mute_open.set(true);
            ui.ctx().data_mut(|d| {
                d.insert_temp(egui::Id::unique("chat_row_mute_enter"), true);
            });
        }
    }
    let pin_label =
        crate::i18n::t(if chat.pinned { "conversation.unpin" } else { "conversation.pin" });
    row(ui, Icon::Pin, &pin_label, false, RowPick::SetPinned(!chat.pinned));
    if chat.unread == 0 {
        row(
            ui,
            Icon::Chat,
            &crate::i18n::t("conversation.mark_unread"),
            false,
            RowPick::MarkUnread,
        );
    } else {
        row(ui, Icon::Chat, &crate::i18n::t("chats.mark_read"), false, RowPick::MarkRead);
    }
    let favorite_label = crate::i18n::t(if chat.favorite {
        "profile.remove_favorite"
    } else {
        "profile.add_favorite"
    });
    row(ui, Icon::Heart, &favorite_label, false, RowPick::SetFavorite(!chat.favorite));
    let list_label =
        crate::i18n::t(if has_list { "lists.change_list" } else { "lists.add_to_list" });
    let list_resp =
        crate::widgets::menu_item_context_submenu(ui, t, Icon::ListBulleted, &list_label);
    if list_resp.hovered() {
        mute_open.set(false);
    }
    // ArrowRight steps into the list submenu the same way
    // a click opens it.
    let list_step = list_resp.has_focus()
        && ui.ctx().input(|i| i.key_pressed(egui::Key::ArrowRight));
    if list_resp.clicked() || list_step {
        row_action.set(Some((
            chat.id,
            RowPick::LabelPicker(Pos2::new(menu_rect.right() + 4.0, list_resp.rect.top())),
        )));
    }
    if chat.kind == core::model::ChatKind::Dm {
        let block_label =
            crate::i18n::t(if blocked { "common.unblock" } else { "conversation.safety_block" });
        row(ui, Icon::Block, &block_label, true, RowPick::ToggleBlock);
    }
    row(ui, Icon::Delete, &crate::i18n::t("chat.clear_menu"), true, RowPick::ClearChat);
    row(ui, Icon::Delete, &crate::i18n::t("chat.delete_menu"), true, RowPick::DeleteChat);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(unread: u32) -> core::model::Chat {
        let mut chat = core::model::demo_chats().remove(0);
        chat.unread = unread;
        chat
    }

    #[test]
    fn menu_height_counts_the_rows_each_state_shows() {
        // Demo chat 0 is a DM: nine native rows, Block included,
        // read or unread (the mark row flips its label).
        assert_eq!(row_menu_height(&chat(0)), 9.0 * 41.0 + 18.0);
        assert_eq!(row_menu_height(&chat(3)), 9.0 * 41.0 + 18.0);
        // A group carries no Block row.
        let mut group = chat(0);
        group.kind = core::model::ChatKind::Group;
        assert_eq!(row_menu_height(&group), 8.0 * 41.0 + 18.0);
    }

    #[test]
    fn menu_pos_keeps_the_box_on_screen() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0));
        let size = Vec2::new(ROW_MENU_W, 428.0);
        // Room to spare: the box sits at the anchor.
        assert_eq!(row_menu_pos(Pos2::new(100.0, 100.0), size, screen), Pos2::new(100.0, 100.0));
        // Bottom-right anchor: shifted left, opened upward.
        let pos = row_menu_pos(Pos2::new(1400.0, 850.0), size, screen);
        assert_eq!(pos.x, 1440.0 - 4.0 - ROW_MENU_W);
        assert_eq!(pos.y, 850.0 - 428.0);
    }
}

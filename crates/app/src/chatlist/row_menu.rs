//! The chat-row context menu: a hand-drawn anchored popup at
//! the native menu's measured metrics (owner frame S7; audit in
//! the internal program evidence:
//! ~/workspace/zaprust-scratch/whatnext-program/evidence/rif-49-row-menu/AUDIT.md).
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

/// The menu's total width (S7: 305 px at the owner's 125%
/// display scale = 244 pt). Fixed, like the native menu: the
/// longest label (Export as ZIP with media) ends well inside
/// it, and shorter state variants keep the same box.
pub(super) const ROW_MENU_W: f32 = 244.0;

/// The menu's corner radius. S7 (WhatsApp Windows native)
/// measures 25 px at the owner's 125% display scale = 20 pt,
/// but the owner decision of 7 Dec 01:54 (RIF-235) aligns
/// menu radius to the WDS value 16, not the old house 20;
/// the WDS number governs, so the menu uses 16.
const ROW_MENU_RADIUS: u8 = 16;

/// One row's height (S7 pitch 51.5 px = 41.2 pt).
const ROW_MENU_ROW_H: f32 = 41.0;

/// The menu's vertical padding, top and bottom (S7: the first
/// row's centre sits ~28.5 pt from the top = 9 + 41 / 2).
const ROW_MENU_PAD_Y: i8 = 9;

/// How many rows the menu shows for this chat: the nine
/// standing rows plus Mark as unread while the chat is read
/// (the native menu offers no Mark-as-read inverse). The
/// two Export rows S7 shows are gone: the owner deleted the
/// Export Chat feature (RIF-87, nightly merge 7c3489e), so
/// the rows have no backend to call.
fn row_menu_rows(chat: &core::model::Chat) -> usize {
    if chat.unread == 0 {
        10
    } else {
        9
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
    row_action: &std::cell::Cell<Option<(u64, RowPick)>>,
) {
    let Some(open) = *menu else { return };
    if open.chat_id != chat.id {
        *menu = None;
        return;
    }
    let size = Vec2::new(ROW_MENU_W, row_menu_height(chat));
    let pos = row_menu_pos(open.anchor, size, ctx.content_rect());
    let rect = Rect::from_min_size(pos, size);
    let frame_nr = ctx.cumulative_frame_nr();
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        *menu = None;
        return;
    }
    if open.opened_frame != frame_nr
        && ctx.input(|i| i.pointer.any_click())
        && ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| !rect.contains(p))
    {
        *menu = None;
        return;
    }
    let Some(phase) = crate::anim::popup_phase(ctx, "chat_row_menu", true) else {
        return;
    };
    egui::Area::new(egui::Id::unique("chat_row_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            if phase < 0.999 {
                ui.set_opacity(phase);
            }
            egui::Frame::new()
                .fill(crate::theme::context_menu_fill(t))
                .corner_radius(egui::CornerRadius::same(ROW_MENU_RADIUS))
                .shadow(crate::theme::overlay_shadow(t))
                .inner_margin(egui::Margin::symmetric(0, ROW_MENU_PAD_Y))
                .show(ui, |ui| {
                    ui.set_width(ROW_MENU_W);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    row_context_menu(ui, chat, row_action, t);
                });
        });
    crate::anim::menu_transform(ctx, egui::Id::unique("chat_row_menu"), open.anchor, phase);
    if row_action.get().is_some() {
        *menu = None;
    }
}

/// The menu body, in the native order (S7): View profile,
/// Pin, Lock, Labels, the three Mute durations, Mark as
/// unread (read chats only), and the red Clear/Delete tail.
/// The two Export rows S7 shows are not here: the owner
/// deleted the Export Chat feature (RIF-87), so there is no
/// export to offer. Archive is not a row-menu item in native (the only
/// remaining door is the ToggleArchive keyboard shortcut, and
/// the filtered Archived view's own rows use this same menu,
/// so it offers no archive door either). The body only records
/// the pick in `row_action`; the list applies it after
/// rendering.
fn row_context_menu(
    ui: &mut egui::Ui,
    chat: &core::model::Chat,
    row_action: &std::cell::Cell<Option<(u64, RowPick)>>,
    t: Tokens,
) {
    use crate::icons::Icon;
    if crate::widgets::menu_item_context(
        ui,
        t,
        Icon::Person,
        &crate::i18n::t("conversation.view_profile"),
        false,
    )
    .clicked()
    {
        row_action.set(Some((chat.id, RowPick::ViewProfile)));
    }
    let pin_label = if chat.pinned {
        crate::i18n::t("conversation.unpin")
    } else {
        crate::i18n::t("conversation.pin")
    };
    if crate::widgets::menu_item_context(ui, t, Icon::Pin, &pin_label, false).clicked() {
        row_action.set(Some((chat.id, RowPick::SetPinned(!chat.pinned))));
    }
    let lock_label = if chat.locked {
        crate::i18n::t("conversation.unlock_chat")
    } else {
        crate::i18n::t("conversation.lock_chat")
    };
    if crate::widgets::menu_item_context(ui, t, Icon::Lock, &lock_label, false).clicked() {
        row_action.set(Some((chat.id, RowPick::SetLocked(!chat.locked))));
    }
    if crate::widgets::menu_item_context(ui, t, Icon::Label, &crate::i18n::t("labels.menu"), false)
        .clicked()
    {
        row_action.set(Some((chat.id, RowPick::LabelPicker)));
    }
    if chat.muted {
        if crate::widgets::menu_item_context(
            ui,
            t,
            Icon::Bell,
            &crate::i18n::t("conversation.unmute_notifications"),
            false,
        )
        .clicked()
        {
            row_action.set(Some((chat.id, RowPick::Unmute)));
        }
    } else {
        for (label, choice) in [
            (crate::i18n::t("conversation.mute_8_hours"), crate::live::MuteChoice::Hours8),
            (crate::i18n::t("conversation.mute_1_week"), crate::live::MuteChoice::Week),
            (crate::i18n::t("conversation.mute_always"), crate::live::MuteChoice::Always),
        ] {
            if crate::widgets::menu_item_context(ui, t, Icon::BellOff, &label, false).clicked() {
                row_action.set(Some((chat.id, RowPick::Mute(choice))));
            }
        }
    }
    if chat.unread == 0
        && crate::widgets::menu_item_context(
            ui,
            t,
            Icon::Chat,
            &crate::i18n::t("conversation.mark_unread"),
            false,
        )
        .clicked()
    {
        row_action.set(Some((chat.id, RowPick::MarkUnread)));
    }
    if crate::widgets::menu_item_context(
        ui,
        t,
        Icon::Delete,
        &crate::i18n::t("chat.clear_menu"),
        true,
    )
    .clicked()
    {
        row_action.set(Some((chat.id, RowPick::ClearChat)));
    }
    if crate::widgets::menu_item_context(
        ui,
        t,
        Icon::Delete,
        &crate::i18n::t("chat.delete_menu"),
        true,
    )
    .clicked()
    {
        row_action.set(Some((chat.id, RowPick::DeleteChat)));
    }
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
        // Read chat: all ten rows (Mark as unread stands).
        assert_eq!(row_menu_height(&chat(0)), 10.0 * 41.0 + 18.0);
        // Unread chat: nine rows, no Mark-as-read inverse.
        assert_eq!(row_menu_height(&chat(3)), 9.0 * 41.0 + 18.0);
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

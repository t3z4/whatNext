//! Chat-list multi-select: the header kebab's Select chats
//! mode . While it stands, a row click toggles the
//! chat instead of opening it, each avatar carries a check
//! disc, and the bar under the header carries the count and
//! the bulk actions (archive, mute, mark as read, delete),
//! each riding the same per-chat path the row menu uses.
//! The selection is transient UI state in egui's temp data,
//! the message multi-select's own home: it never outlives
//! the list it was made in.

use super::*;
use std::collections::HashSet;

fn selection_id() -> egui::Id {
    egui::Id::unique("chat_selection")
}

fn delete_armed_id() -> egui::Id {
    egui::Id::unique("chat_selection_delete_armed")
}

/// The delete arm belongs to one standing selection: it is
/// cleared whenever the mode is entered or left, so a delete
/// armed in an earlier selection can never fire unconfirmed
/// on the next one.
fn clear_delete_arm(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<bool>(delete_armed_id()));
}

/// The selection rides in temp data behind an `Arc`: the
/// row strip asks whether the mode stands once per painted
/// row and the overlay asks once more, and temp data clones
/// what it hands out, so a plain set was deep-cloned per row
/// per frame to answer a yes/no question.
fn load_selection(ctx: &egui::Context) -> Option<std::sync::Arc<HashSet<u64>>> {
    ctx.data(|d| d.get_temp::<std::sync::Arc<HashSet<u64>>>(selection_id()))
}

fn store_selection(ctx: &egui::Context, selection: Option<std::sync::Arc<HashSet<u64>>>) {
    ctx.data_mut(|d| match selection {
        Some(selection) => {
            d.insert_temp(selection_id(), selection);
        }
        None => d.remove::<std::sync::Arc<HashSet<u64>>>(selection_id()),
    });
}

/// Enters Select chats with an empty selection.
pub(crate) fn start_chat_selection(ctx: &egui::Context) {
    clear_delete_arm(ctx);
    store_selection(ctx, Some(std::sync::Arc::new(HashSet::new())));
}

/// Leaves Select chats and drops the selection.
pub(crate) fn end_chat_selection(ctx: &egui::Context) {
    clear_delete_arm(ctx);
    store_selection(ctx, None);
}

/// Whether Select chats stands, so the rows toggle instead
/// of opening and the row menu stays shut.
pub(crate) fn chat_selection_active(ctx: &egui::Context) -> bool {
    load_selection(ctx).is_some()
}

/// Toggles one chat in the standing selection; a toggle
/// outside the mode is a no-op.
pub(crate) fn toggle_chat_selection(ctx: &egui::Context, chat_id: u64) {
    let Some(selection) = load_selection(ctx) else {
        return;
    };
    let mut selection = (*selection).clone();
    if !selection.remove(&chat_id) {
        selection.insert(chat_id);
    }
    store_selection(ctx, Some(std::sync::Arc::new(selection)));
}

/// The check disc over one row's avatar while Select chats
/// stands, plus the wash over a picked row. Painted after
/// the row; the row's own click toggles (the caller routes
/// it), so this only paints.
pub(crate) fn chat_selection_overlay(ui: &egui::Ui, t: Tokens, chat_id: u64, rect: egui::Rect) {
    let Some(selection) = load_selection(ui.ctx()) else {
        return;
    };
    let picked = selection.contains(&chat_id);
    if picked {
        let wash = rgb(t.accent);
        let wash = egui::Color32::from_rgba_unmultiplied(wash.r(), wash.g(), wash.b(), 28);
        ui.painter().rect_filled(rect, egui::CornerRadius::same(t.radius.small), wash);
    }
    let center = egui::pos2(rect.left() + AVATAR_CX + 15.0, rect.center().y + 15.0);
    ui.painter().circle_filled(center, 11.0, rgb(if picked { t.accent } else { t.bg_panel }));
    ui.painter().circle_stroke(
        center,
        11.0,
        egui::Stroke::new(1.6_f32, rgb(if picked { t.accent } else { t.text_faint })),
    );
    if picked {
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Check,
            center,
            14.0,
            rgb(t.on_accent()),
            rgb(t.accent),
        );
    }
}

/// The selection narrowed to the chats the list
/// currently shows.
fn retain_visible(selection: HashSet<u64>, visible: &HashSet<u64>) -> HashSet<u64> {
    selection.into_iter().filter(|id| visible.contains(id)).collect()
}

/// The archive bulk action's label key: a selection
/// that is already all archived unarchives instead, and
/// the button says so.
fn archive_label_key(all_archived: bool) -> &'static str {
    if all_archived {
        "chats.unarchive_selected"
    } else {
        "chats.archive_selected"
    }
}

/// Which bulk action the bar asked for this frame.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BulkPick {
    None,
    Archive,
    Mute,
    MarkRead,
    Delete,
}

/// The selection bar under the list header while Select
/// chats stands: close, the live count, and the bulk
/// actions as icon buttons. Delete arms on the first click
/// and fires on the second, the message selection bar's
/// confirmation discipline for a destructive bulk action
/// with no modal of its own. Escape leaves the mode.
pub(crate) fn draw_chat_selection_bar(app: &mut App, ui: &mut egui::Ui, t: Tokens) {
    let Some(selection) = load_selection(ui.ctx()) else {
        return;
    };
    if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
        end_chat_selection(ui.ctx());
        return;
    }
    // A picked chat that left the roster (deleted on
    // another device, say) or left the visible list (a
    // filter, list, search or destination change while
    // selecting) leaves the selection with it, so the
    // count never names a chat the bar cannot act on and
    // a bulk action never reaches a chat the user can no
    // longer see picked.
    let visible: HashSet<u64> = app
        .visible_chats()
        .iter()
        .filter_map(|&i| app.chatlist.chats.get(i))
        .map(|c| c.id)
        .collect();
    let selection = if selection.iter().all(|id| visible.contains(id)) {
        selection
    } else {
        let pruned = std::sync::Arc::new(retain_visible((*selection).clone(), &visible));
        store_selection(ui.ctx(), Some(pruned.clone()));
        pruned
    };
    let count = selection.len();
    let armed_id = delete_armed_id();
    // An emptied selection disarms delete: re-picking chats
    // after unpicking every one is a new decision and earns
    // its own confirmation click.
    let mut armed = count > 0 && ui.ctx().data(|d| d.get_temp::<bool>(armed_id)).unwrap_or(false);
    let mut close = false;
    let mut pick = BulkPick::None;
    egui::Frame::new()
        .fill(rgb(t.bg_panel_alt))
        .corner_radius(egui::CornerRadius::same(t.radius.small))
        .inner_margin(egui::Margin::symmetric(8, 4))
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
                    let all_archived = count > 0
                        && selection.iter().all(|id| {
                            app.chatlist
                                .chats
                                .iter()
                                .find(|c| c.id == *id)
                                .is_some_and(|c| c.archived)
                        });
                    pick = selection_bar_actions(ui, t, count, armed, all_archived);
                });
            });
        });
    if close {
        armed = false;
        end_chat_selection(ui.ctx());
    }
    armed = apply_bulk_pick(app, ui, armed, pick, &selection);
    ui.ctx().data_mut(|d| d.insert_temp(armed_id, armed));
}

/// The bar's bulk action buttons, right-aligned by the
/// caller; returns the pick this frame, if any.
fn selection_bar_actions(
    ui: &mut egui::Ui,
    t: Tokens,
    count: usize,
    armed: bool,
    all_archived: bool,
) -> BulkPick {
    let mut pick = BulkPick::None;
    if count == 0 {
        return pick;
    }
    let delete_label = crate::i18n::t(if armed {
        "chats.delete_selected_confirm"
    } else {
        "chats.delete_selected"
    });
    if crate::widgets::icon_button(ui, t, crate::icons::Icon::Delete, 28.0, &delete_label, None)
        .clicked()
    {
        pick = BulkPick::Delete;
    }
    if crate::widgets::icon_button(
        ui,
        t,
        crate::icons::Icon::CheckCircle,
        28.0,
        &crate::i18n::t("chats.mark_read_selected"),
        None,
    )
    .clicked()
    {
        pick = BulkPick::MarkRead;
    }
    if crate::widgets::icon_button(
        ui,
        t,
        crate::icons::Icon::BellOff,
        28.0,
        &crate::i18n::t("chats.mute_selected"),
        None,
    )
    .clicked()
    {
        pick = BulkPick::Mute;
    }
    if crate::widgets::icon_button(
        ui,
        t,
        crate::icons::Icon::Archive,
        28.0,
        &crate::i18n::t(archive_label_key(all_archived)),
        None,
    )
    .clicked()
    {
        pick = BulkPick::Archive;
    }
    pick
}

/// Applies the bar's bulk action through the per-chat
/// paths, then leaves the mode. Returns the delete-arm
/// state to carry to the next frame.
fn apply_bulk_pick(
    app: &mut App,
    ui: &egui::Ui,
    mut armed: bool,
    pick: BulkPick,
    selection: &HashSet<u64>,
) -> bool {
    // Roster order, so the commands leave in the order the
    // user read the list in.
    let ids: Vec<u64> =
        app.chatlist.chats.iter().filter(|c| selection.contains(&c.id)).map(|c| c.id).collect();
    match pick {
        BulkPick::None => {}
        BulkPick::Archive => {
            // Archive the picked chats; a selection that is
            // already all archived unarchives instead, the
            // one toggle the Archived panel needs.
            let target = ids.iter().any(|id| {
                app.chatlist.chats.iter().find(|c| c.id == *id).is_some_and(|c| !c.archived)
            });
            for id in ids {
                if let Some(c) = app.chatlist.chats.iter().find(|c| c.id == id) {
                    let (pinned, muted) = (c.pinned, c.muted);
                    app.apply_chat_action(id, target, pinned, muted);
                }
            }
            end_chat_selection(ui.ctx());
        }
        BulkPick::Mute => {
            // Mute the unmuted picked chats for good, the
            // row menu's Always choice; an already muted
            // chat keeps its mute end.
            for id in ids {
                let muted = app.chatlist.chats.iter().find(|c| c.id == id).is_some_and(|c| c.muted);
                if !muted {
                    app.apply_mute_for(id, crate::live::MuteChoice::Always);
                }
            }
            end_chat_selection(ui.ctx());
        }
        BulkPick::MarkRead => {
            for id in ids {
                let unread = app.chatlist.chats.iter().find(|c| c.id == id).map_or(0, |c| c.unread);
                if unread > 0 {
                    crate::live::readmarks::mark_chat_read(app, id);
                }
            }
            end_chat_selection(ui.ctx());
        }
        BulkPick::Delete => {
            if armed {
                armed = false;
                for id in ids {
                    app.delete_chat(id);
                }
                end_chat_selection(ui.ctx());
            } else {
                armed = true;
            }
        }
    }
    armed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_picks_and_unpicks_inside_the_mode_only() {
        let ctx = egui::Context::default();
        // Outside the mode a toggle does nothing.
        toggle_chat_selection(&ctx, 7);
        assert!(!chat_selection_active(&ctx));
        start_chat_selection(&ctx);
        assert!(chat_selection_active(&ctx));
        toggle_chat_selection(&ctx, 7);
        toggle_chat_selection(&ctx, 9);
        assert_eq!(load_selection(&ctx).as_deref(), Some(&HashSet::from([7, 9])));
        toggle_chat_selection(&ctx, 7);
        assert_eq!(load_selection(&ctx).as_deref(), Some(&HashSet::from([9])));
        end_chat_selection(&ctx);
        assert!(!chat_selection_active(&ctx));
    }

    #[test]
    fn selection_narrows_to_the_visible_list() {
        let selection = HashSet::from([7, 9, 11]);
        let visible = HashSet::from([9, 11, 13]);
        assert_eq!(retain_visible(selection, &visible), HashSet::from([9, 11]));
        assert_eq!(archive_label_key(true), "chats.unarchive_selected");
        assert_eq!(archive_label_key(false), "chats.archive_selected");
    }

    #[test]
    fn delete_arm_never_survives_the_mode() {
        let ctx = egui::Context::default();
        start_chat_selection(&ctx);
        ctx.data_mut(|d| d.insert_temp(delete_armed_id(), true));
        // Leaving by any path (close, Escape, a bulk action)
        // clears the arm, and entering again starts unarmed
        // even if a stale arm somehow stands.
        end_chat_selection(&ctx);
        assert_eq!(ctx.data(|d| d.get_temp::<bool>(delete_armed_id())), None);
        ctx.data_mut(|d| d.insert_temp(delete_armed_id(), true));
        start_chat_selection(&ctx);
        assert_eq!(ctx.data(|d| d.get_temp::<bool>(delete_armed_id())), None);
    }
}

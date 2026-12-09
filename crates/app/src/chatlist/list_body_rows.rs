//! Helpers for `draw_chat_list_body`: the visible rows, the row strip,
//! the clicked chat, the QA menus, the row-action dispatch and the
//! empty state, split out so the orchestrator stays small. Pure moves,
//! no behavior change.

use super::*;

/// What the visible-rows preparation hands to the row strip.
pub(crate) struct ChatListRows {
    pub(crate) visible_idx: Vec<usize>,
    pub(crate) row_heights: Vec<f32>,
    pub(crate) scroll: egui::ScrollArea,
    pub(crate) no_visible: bool,
    pub(crate) community_avatars:
        std::collections::HashMap<String, (u8, crate::widgets::AvatarPhoto)>,
}

pub(crate) fn chat_list_community_avatars(
    app: &mut App,
    ui: &mut egui::Ui,
    visible_idx: &[usize],
) -> std::collections::HashMap<String, (u8, crate::widgets::AvatarPhoto)> {
    let community_avatars: std::collections::HashMap<String, (u8, crate::widgets::AvatarPhoto)> =
        if visible_idx.iter().any(|&i| app.chatlist.chats.get(i).is_some_and(chat_has_parent_line))
        {
            app.communities()
                .into_iter()
                .map(|c| {
                    let photo = app.chat_avatar_state_for(
                        ui.ctx(),
                        c.announcement_chat_id,
                        ChatKind::Group,
                        &c.name,
                    );
                    (c.name, (c.avatar_seed, photo))
                })
                .collect()
        } else {
            std::collections::HashMap::new()
        };
    community_avatars
}

pub(crate) fn draw_chat_list_visible(
    app: &mut App,
    ui: &mut egui::Ui,
    _searching: bool,
) -> ChatListRows {
    let visible = app.visible_chats();
    // Per-row heights: a row carrying a community
    // parent line stands taller than the standard
    // row (PARENT_ROW_H), so the scroll code below
    // works from this table instead of one shared
    // height. The row painter and this table read
    // the same condition (`chat_has_parent_line`),
    // so they cannot disagree about a row's height.
    let row_heights: Vec<f32> = visible
        .iter()
        .map(|&i| {
            if app.chatlist.chats.get(i).is_some_and(chat_has_parent_line) {
                PARENT_ROW_H
            } else {
                ROW_H
            }
        })
        .collect();
    // The bottom content margin is the portrait nav
    // inset plus an end runway (SP_6, 24pt): empty
    // scroll extent after the last row, so at full
    // scroll the last row rests above the panel's
    // bottom edge with air under it instead of sitting
    // flush on the edge (and, before the pinned footer
    // was removed, under its filled strip, which
    // clipped the last row's tail).
    let mut scroll =
        egui::ScrollArea::vertical().auto_shrink([false, false]).content_margin(egui::Margin {
            bottom: (app.nav_scroll_inset() + SP_6) as i8,
            ..Default::default()
        });
    if visible.is_empty() {
        // No rows: collapse the area to nothing, so
        // the empty label drawn after it lands at the
        // top of the panel. At full height the label
        // was pushed under the empty area and only
        // its top sliver stayed visible at the
        // window's bottom edge (archived and filtered
        // lists with no matches).
        scroll = scroll.auto_shrink([false, true]).max_height(0.0);
    }
    let no_visible = visible.is_empty();
    // Row indices into the roster, copied out
    // before the row closure so the closure can
    // hold the app mutably (its avatar pass ensures
    // pictures) while it paints: the memo's own
    // indices, cloned once, instead of a vector of
    // chat references that would keep the roster
    // borrowed for the whole call.
    let visible_idx: Vec<usize> = visible.iter().copied().collect();
    drop(visible);
    // The community avatar inputs for parent-line
    // rows, resolved once per frame from the
    // community entities themselves: each
    // community's own seed, and its photo through
    // the same funnel the community home resolves
    // its picture through (the announcement chat's
    // avatar). Keyed by community name, the tag the
    // group chats carry. A row whose community is
    // not in this map (it cannot happen for a
    // listed group: `communities()` derives from
    // the same tags) falls back to its plain avatar.
    let community_avatars = chat_list_community_avatars(app, ui, &visible_idx);
    ChatListRows { visible_idx, row_heights, scroll, no_visible, community_avatars }
}

/// Keyboard navigation state for the chat list, kept in egui
/// temp data: the chat an arrow key asked to focus (applied
/// on the frame its row paints, which for a row outside the
/// virtualized range is the frame after the scroll lands),
/// and the last painted viewport, which the scroll offset
/// for an off-screen target is computed from.
#[derive(Clone, Default)]
struct ChatListNav {
    pending: Option<u64>,
    viewport_h: f32,
    offset: f32,
}

fn chat_list_nav_id() -> egui::Id {
    egui::Id::unique("chat_list_nav")
}

/// The keys the chat list answers while a row holds focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChatNavKey {
    Down,
    Up,
    Home,
    End,
    PageDown,
    PageUp,
}

/// Where one navigation key lands in a list of `len` rows
/// from row `current`, a page being `page` rows. The list
/// clamps at both ends instead of wrapping: it is a roster
/// the user walks, not a menu, and the native list rests on
/// its first and last rows the same way.
fn chat_nav_target(len: usize, current: usize, key: ChatNavKey, page: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let last = len - 1;
    let page = page.max(1);
    match key {
        ChatNavKey::Down => (current + 1).min(last),
        ChatNavKey::Up => current.saturating_sub(1),
        ChatNavKey::Home => 0,
        ChatNavKey::End => last,
        ChatNavKey::PageDown => (current + page).min(last),
        ChatNavKey::PageUp => current.saturating_sub(page),
    }
}

/// The scroll offset that brings row `target` of the height
/// table into a viewport of `viewport_h` resting at
/// `offset`, or `None` while the row already stands inside
/// it. Rows stack with the theme's item spacing between
/// them, the same prefix walk the virtualized strip paints
/// by, so the offset lands on the row the strip then draws.
fn chat_nav_scroll_offset(
    row_heights: &[f32],
    spacing_y: f32,
    target: usize,
    viewport_h: f32,
    offset: f32,
) -> Option<f32> {
    if viewport_h <= 0.0 || target >= row_heights.len() {
        return None;
    }
    let top: f32 = row_heights[..target].iter().map(|h| h + spacing_y).sum();
    let bottom = top + row_heights[target];
    if top < offset {
        Some(top)
    } else if bottom > offset + viewport_h {
        Some((bottom - viewport_h).max(0.0))
    } else {
        None
    }
}

/// What the row strip hands back to the orchestrator: the clicked
/// chat, the row-menu action cell, and whether no row was visible.
pub(crate) struct ChatListRowStrip {
    pub(crate) clicked: Option<u64>,
    pub(crate) row_action: std::cell::Cell<Option<(u64, RowPick)>>,
    pub(crate) no_visible: bool,
}

pub(crate) fn draw_chat_list_row_strip(
    app: &mut App,
    ui: &mut egui::Ui,
    t: Tokens,
    rows: ChatListRows,
    photos: &mut std::collections::HashMap<u64, crate::widgets::AvatarPhoto>,
) -> ChatListRowStrip {
    let mut clicked: Option<u64> = None;
    // A row context-menu pick (chat id, what it asks
    // for), applied after the list renders. Archiving
    // lives on the left, on the rows themselves (the
    // WhatsApp Web pattern): the conversation header
    // menu carries no archive item, and the Archived
    // entry row above the rows is the way back into
    // the archived list.
    let row_action = std::cell::Cell::new(None::<(u64, RowPick)>);
    let search_query = app.chatlist.search.trim().to_owned();
    let ChatListRows { visible_idx, row_heights, mut scroll, no_visible, community_avatars } = rows;
    // Keyboard navigation: a pending focus target from the
    // last arrow key scrolls into the viewport first when
    // it stands outside it, then takes focus on the frame
    // its row paints.
    let nav =
        ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<ChatListNav>(chat_list_nav_id()).clone());
    if let Some(pending) = nav.pending {
        if let Some(target) = visible_idx
            .iter()
            .position(|&i| app.chatlist.chats.get(i).is_some_and(|chat| chat.id == pending))
        {
            if let Some(offset) = chat_nav_scroll_offset(
                &row_heights,
                ui.spacing().item_spacing.y,
                target,
                nav.viewport_h,
                nav.offset,
            ) {
                scroll = scroll.vertical_scroll_offset(offset);
            }
        }
    }
    let mut drawn_rows: Vec<(usize, u64, egui::Id)> = Vec::new();
    let mut pending_applied = false;
    let strip = crate::widgets::show_scroll_rows_variable_at_panel_edge(
        ui,
        "chat_rows",
        scroll,
        &row_heights,
        |ui, range| {
            // The avatar pass runs for exactly the
            // rows about to be painted:
            // ensuring the whole roster decoded
            // pictures for chats far off screen on
            // every frame, and a texture miss
            // decodes on this thread. Painted rows
            // still resolve their picture before
            // they draw, so a row scrolled into view
            // wears its avatar on the same frame as
            // before; the pipeline dedups and caches,
            // so a row already resolved costs a map
            // lookup.
            if app.session.live.is_some() {
                for &row in &visible_idx[range.clone()] {
                    let Some(chat) = app.chatlist.chats.get(row) else { continue };
                    let chat_id = chat.id;
                    let jid = app.session.live.as_ref().and_then(|s| s.jids.get(&chat_id)).cloned();
                    if let Some(jid) = jid {
                        app.ensure_avatar(ui.ctx(), &jid);
                        let state = app.avatar_state(&jid);
                        photos.insert(chat_id, state);
                    }
                }
            }
            for idx in range {
                let Some(chat) = app.chatlist.chats.get(visible_idx[idx]) else {
                    continue;
                };
                let state = app.row_state_for(chat);
                let tags = app.chat_tags(chat.id);
                let row_title = app.display_chat_title(chat);
                let outcome = chat_row_impl(
                    ui,
                    chat,
                    &row_title,
                    chat.id == app.chatlist.selected_chat,
                    t,
                    state,
                    None,
                    photos.get(&chat.id).copied().unwrap_or_default(),
                    app.is_own_chat(chat),
                    &tags,
                    true,
                    chat.community.as_ref().and_then(|name| community_avatars.get(name).copied()),
                    true,
                    app.chatlist.qa_row_menu == crate::state::RowMenuQa::Hover && idx == 0,
                    &search_query,
                );
                let resp = outcome.response;
                drawn_rows.push((idx, chat.id, resp.id));
                if nav.pending == Some(chat.id) {
                    resp.request_focus();
                    pending_applied = true;
                }
                if super::select::chat_selection_active(ui.ctx()) {
                    super::select::chat_selection_overlay(ui, t, chat.id, resp.rect);
                    if resp.clicked() {
                        super::select::toggle_chat_selection(ui.ctx(), chat.id);
                    }
                    continue;
                }
                // The hover chevron opens the row menu
                // without opening the chat: a chevron click
                // is not a row click, even though the row
                // response also reports it.
                if let Some(anchor) = outcome.menu_anchor {
                    app.chatlist.row_menu = Some(crate::state::RowMenuState {
                        chat_id: chat.id,
                        anchor,
                        opened_frame: ui.ctx().cumulative_frame_nr(),
                        mute_submenu: false,
                    });
                } else if resp.clicked() {
                    clicked = Some(chat.id);
                }
                // A right-click opens the row's context
                // menu: the hand-drawn popup in row_menu.rs
                // (the stock egui popup cannot carry the
                // native menu's width or fill). The popup
                // itself is drawn after the list, below.
                if resp.secondary_clicked() {
                    if let Some(anchor) = resp.interact_pointer_pos() {
                        app.chatlist.row_menu = Some(crate::state::RowMenuState {
                            chat_id: chat.id,
                            anchor,
                            opened_frame: ui.ctx().cumulative_frame_nr(),
                            mute_submenu: false,
                        });
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(egui::Id::unique("chat_row_menu_anchor_id"), resp.id);
                        });
                    }
                }
                // The keyboard door to the same menu: the
                // Menu key or Shift+F10 on the focused row
                // opens it under the row, and the menu's
                // arrows enter from the row that opened it.
                if resp.has_focus()
                    && ui.ctx().input(|i| {
                        i.key_pressed(egui::Key::Menu)
                            || i.events.iter().any(|event| {
                                matches!(
                                    event,
                                    egui::Event::Key {
                                        key: egui::Key::F10,
                                        pressed: true,
                                        modifiers,
                                        ..
                                    } if modifiers.shift
                                )
                            })
                    })
                {
                    app.chatlist.row_menu = Some(crate::state::RowMenuState {
                        chat_id: chat.id,
                        anchor: egui::pos2(resp.rect.left() + 52.0, resp.rect.bottom()),
                        opened_frame: ui.ctx().cumulative_frame_nr(),
                        mute_submenu: false,
                    });
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(egui::Id::unique("chat_row_menu_anchor_id"), resp.id);
                    });
                }
            }
        },
    );
    // Record the painted viewport for the next arrow key's
    // scroll arithmetic, clear a pending target that just
    // took focus, and answer this frame's navigation keys
    // against the rows that painted. ArrowDown also enters
    // the list from the search field, the native walk from
    // searching to picking a result.
    let focused = ui.ctx().memory(|m| m.focused());
    let current = focused.and_then(|id| {
        drawn_rows.iter().find(|(_, _, row_id)| *row_id == id).map(|(idx, _, _)| *idx)
    });
    let from_search = focused == Some(egui::Id::unique("chat_search"));
    let page = (strip.inner_rect.height() / ROW_H).floor().max(1.0) as usize;
    // A pending target the current filter no longer lists
    // expires instead of taking focus whenever the chat
    // happens to reappear.
    let pending_listed = nav.pending.is_some_and(|pending| {
        visible_idx
            .iter()
            .any(|&i| app.chatlist.chats.get(i).is_some_and(|chat| chat.id == pending))
    });
    let mut next_pending = if pending_applied || !pending_listed { None } else { nav.pending };
    // While the row menu stands open its arrows belong to
    // the menu, not to the list behind it.
    if !visible_idx.is_empty()
        && app.chatlist.row_menu.is_none()
        && (current.is_some() || from_search)
    {
        let pressed = ui.ctx().input(|i| {
            [
                (egui::Key::ArrowDown, ChatNavKey::Down),
                (egui::Key::ArrowUp, ChatNavKey::Up),
                (egui::Key::Home, ChatNavKey::Home),
                (egui::Key::End, ChatNavKey::End),
                (egui::Key::PageDown, ChatNavKey::PageDown),
                (egui::Key::PageUp, ChatNavKey::PageUp),
            ]
            .into_iter()
            .find(|(key, _)| {
                i.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Key { key: pressed, pressed: true, modifiers, .. }
                            if pressed == key && modifiers.matches_logically(egui::Modifiers::NONE)
                    )
                })
            })
        });
        if let Some((key, nav_key)) = pressed {
            let target = match current {
                Some(idx) => Some(chat_nav_target(visible_idx.len(), idx, nav_key, page)),
                None if nav_key == ChatNavKey::Down => Some(0),
                None => None,
            };
            if let Some(target) = target {
                ui.ctx().input_mut(|i| {
                    i.consume_key(egui::Modifiers::NONE, key);
                });
                // egui read the same key as a spatial focus
                // move at the start of the pass; the list
                // owns the landing, so cancel the spatial
                // move and focus the target row next frame.
                ui.ctx().memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                next_pending = app.chatlist.chats.get(visible_idx[target]).map(|chat| chat.id);
                ui.ctx().request_repaint();
            }
        }
    }
    ui.ctx().data_mut(|d| {
        *d.get_temp_mut_or_default::<ChatListNav>(chat_list_nav_id()) = ChatListNav {
            pending: next_pending,
            viewport_h: strip.inner_rect.height(),
            offset: strip.state.clamped_offset().y,
        };
    });
    ChatListRowStrip { clicked, row_action, no_visible }
}

pub(crate) fn open_clicked_chat(app: &mut App, id: u64) {
    // Picking a chat leaves the community home: the
    // conversation takes the content area back, and
    // the chat was not entered through a community,
    // so the header's way back to one goes away.
    app.panels.open_community = None;
    app.panels.community_home_from_overview = false;
    app.panels.community_origin = None;
    // In single-pane mode the click must present
    // the conversation: this
    // application keeps its own switch sequence
    // instead of routing through select_chat_now
    // because two of its effects differ from that
    // path (the demo branch below clears the
    // listed chat's unread badge, which
    // select_chat_now's demo branch does not, and
    // its unread-at-open capture predates the
    // detached-slot fallback), so the pane flag is
    // set here directly.
    app.shell.conversation_open = true;
    let previous = app.chatlist.selected_chat;
    if id != previous {
        // Per-chat composer state: park
        // everything the composer holds for the
        // chat being left (draft, staged files,
        // quote and edit targets), restore the
        // target chat's. The same helper runs on
        // every switch path (see state.rs).
        app.switch_composer_chat(previous, id);
    }
    // The unread count at open time, captured
    // before the demo branch below clears the
    // badge: the divider snapshot is taken from
    // it once the conversation is loaded.
    let unread_at_open = app.chatlist.chats.iter().find(|c| c.id == id).map_or(0, |c| c.unread);
    app.chatlist.selected_chat = id;
    if app.session.live_mode {
        app.sync_conversation();
        // Read-by-action: merely opening a chat no
        // longer marks anything read. Receipts and
        // the badge wait for a real action inside
        // the conversation (scroll to the newest
        // messages, use the composer, send a reply);
        // see live.rs `note_read_engagement`.
    } else {
        // Demo mode: ONE state machine, the
        // rendered conversation is a working copy.
        // Write it back into the chat being left,
        // then load the newly selected chat.
        if previous != id {
            // The detached case is the announcement
            // view: its working copy goes back to
            // the detached slot, never to the list.
            app.write_back_conversation(previous);
        }
        // Opening a chat clears its unread badge;
        // receipt semantics live in the demo
        // data itapp.
        if let Some(chat) = app.chatlist.chats.iter_mut().find(|c| c.id == id) {
            chat.unread = 0;
        }
        app.conversation.conversation = app
            .chatlist
            .chats
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.messages.clone())
            .unwrap_or_default();
    }
    app.conversation.unread_divider =
        crate::state::unread_divider_for(unread_at_open, &app.conversation.conversation);
}

pub(crate) fn draw_chat_list_qa_menus(
    app: &mut App,
    ui: &mut egui::Ui,
    t: Tokens,
    row_action: &std::cell::Cell<Option<(u64, RowPick)>>,
) {
    if app.chatlist.qa_row_menu == crate::state::RowMenuQa::Menu {
        // QA hook (--row-menu): stage the first chat's row
        // menu open, so the screenshot rig can capture the
        // surface a right-click opens (the rig cannot
        // right-click). It opens the same popup state a
        // right-click sets, re-asserted every frame (which
        // also keeps the dismissal exemption live), so the
        // staged surface is the real one by construction.
        if app.chatlist.row_menu.is_none() {
            if let Some(chat) = app.chatlist.chats.first() {
                app.chatlist.row_menu = Some(crate::state::RowMenuState {
                    chat_id: chat.id,
                    anchor: Pos2::new(84.0, 236.0),
                    opened_frame: ui.ctx().cumulative_frame_nr(),
                    mute_submenu: false,
                });
            }
        }
    }
    if let Some(open) = app.chatlist.row_menu {
        // The menu's chat may have left the roster (a
        // filter change, a delete): a menu whose chat is
        // gone closes instead of drawing stale rows.
        match app.chatlist.chats.iter().find(|c| c.id == open.chat_id).cloned() {
            Some(chat) => {
                let blocked = app.session.blocked_chats.contains(&chat.id);
                let has_list = app.live_jid(chat.id).is_some_and(|jid| {
                    app.panels.business.chat_labels.get(&jid).is_some_and(|set| !set.is_empty())
                });
                row_menu::draw_row_menu_popup(
                    ui.ctx(),
                    t,
                    &mut app.chatlist.row_menu,
                    &chat,
                    blocked,
                    has_list,
                    row_action,
                );
            }
            None => app.chatlist.row_menu = None,
        }
    } else {
        // No menu stands: reset the entrance phase so the
        // next open morphs in instead of inheriting the
        // settled run of the last one.
        let _ = crate::anim::popup_phase(ui.ctx(), "chat_row_menu", false);
    }
    if app.chatlist.qa_list_menu {
        // QA hook (--list-menu): stage the chat-list
        // kebab menu open in an area, so the screenshot
        // rig can capture the surface the kebab opens
        // (the rig cannot click it). The body is the
        // kebab menu's own, drawn through the same
        // helper the popup uses; a pick here goes
        // nowhere, the staging is for capture only.
        egui::Area::new(egui::Id::unique("qa_list_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(272.0, 92.0))
            .show(ui.ctx(), |ui| {
                crate::theme::glass_panel_frame(t, crate::theme::RADIUS_PANEL).show(ui, |ui| {
                    let _ = kebab::list_kebab_menu(
                        ui,
                        t,
                        matches!(app.panels.business.own_profile, Some(Some(_))),
                    );
                });
            });
    }
}

pub(crate) fn apply_chat_row_action(app: &mut App, row_action: Option<(u64, RowPick)>) {
    let Some((id, pick)) = row_action else {
        return;
    };
    match pick {
        RowPick::SetArchived(target_archived) => {
            if let Some(c) = app.chatlist.chats.iter().find(|c| c.id == id) {
                let (pinned, muted) = (c.pinned, c.muted);
                app.apply_chat_action(id, target_archived, pinned, muted);
            }
        }
        RowPick::SetPinned(target_pinned) => {
            if let Some(c) = app.chatlist.chats.iter().find(|c| c.id == id) {
                let (archived, muted) = (c.archived, c.muted);
                app.apply_chat_action(id, archived, target_pinned, muted);
            }
        }
        RowPick::Mute(choice) => {
            app.apply_mute_for(id, choice);
        }
        RowPick::Unmute => {
            if let Some(c) = app.chatlist.chats.iter().find(|c| c.id == id) {
                let (archived, pinned) = (c.archived, c.pinned);
                app.apply_chat_action(id, archived, pinned, false);
            }
        }
        RowPick::MarkUnread => {
            app.mark_chat_unread(id);
        }
        RowPick::MarkRead => {
            crate::live::readmarks::mark_chat_read(app, id);
        }
        RowPick::SetFavorite(favorite) => {
            app.apply_favorite(id, favorite);
        }
        RowPick::ToggleBlock => {
            app.toggle_block_contact(id);
        }
        RowPick::ClearChat => {
            if let Some(c) = app.chatlist.chats.iter().find(|c| c.id == id) {
                app.shell.ui_confirm =
                    Some(crate::state::UiConfirm::ClearChat { chat_id: id, name: c.title.clone() });
            }
        }
        RowPick::LabelPicker(anchor) => {
            app.panels.business.label_picker = Some(crate::state::LabelPickerTarget::Chat(id));
            app.panels.business.label_picker_anchor = Some((anchor.x, anchor.y));
        }
        RowPick::DeleteChat => {
            if let Some(c) = app.chatlist.chats.iter().find(|c| c.id == id) {
                app.shell.ui_confirm = Some(crate::state::UiConfirm::DeleteChat {
                    chat_id: id,
                    name: c.title.clone(),
                });
            }
        }
    }
}

pub(crate) fn draw_chat_list_empty(app: &mut App, ui: &mut egui::Ui, t: Tokens, searching: bool) {
    // A fresh account with zero chats and no
    // filter or search active gets its own
    // honest state: nothing was matched
    // against anything, so "no match" would lie.
    // While the live session is still syncing and no roster
    // has landed, the list is loading, not empty: loading
    // chat rows, never the composed empty state.
    if app.chatlist.chats.is_empty() && app.session.live.as_ref().is_some_and(|s| s.syncing) {
        crate::widgets::loading_rows(ui, t, 8, 72.0, 26.0);
        return;
    }
    let roster_empty = app.chatlist.chats.is_empty() && !searching;
    // A search with no result and the plain All
    // list both take the composed empty state
    // below; only a named filter gets the
    // filter-naming form with its link back.
    let label_name = app.panels.business.label_filter.as_ref().and_then(|id| {
        app.panels.business.labels.iter().find(|l| &l.id == id).map(|l| l.name.clone())
    });
    let filter_name = filters::filter_empty_name(app.chatlist.filter, label_name.as_deref());
    let mut show_all = false;
    if roster_empty || searching || filter_name.is_none() {
        // The composed native anatomy: glyph disc,
        // title, caption. A search names the search
        // glyph; an empty roster the chat glyph.
        // Each cause names itself: an empty roster has
        // nothing to search yet, so the search caption would
        // mislead there; a search that found nothing is not
        // a filter mismatch and must not say it is.
        let (title_key, caption_key) = if roster_empty {
            ("chats.none_yet", "chats.none_yet_caption")
        } else if searching {
            ("chats.no_search_match", "chats.no_search_match_caption")
        } else {
            ("chats.no_match", "chats.no_match_caption")
        };
        crate::empty_states::composed_icon(
            ui,
            t,
            if searching { crate::icons::Icon::Search } else { crate::icons::Icon::Chat },
            &crate::i18n::t(title_key),
            &crate::i18n::t(caption_key),
        );
    } else {
        // The native filter empty state: the
        // message names the filter and centers in
        // the panel, with the green link back to
        // All under it. The link is `ui.link`, so
        // it wears the accent green the theme sets
        // for hyperlinks, the native link color.
        ui.add_space((ui.available_height() * 0.30).max(0.0));
        crate::empty_states::composed_icon(
            ui,
            t,
            match app.chatlist.filter {
                ChatFilter::Archived => crate::icons::Icon::Archive,
                ChatFilter::Favorites => crate::icons::Icon::Star,
                ChatFilter::Groups => crate::icons::Icon::Group,
                ChatFilter::Channels => crate::icons::Icon::Channel,
                ChatFilter::Locked => crate::icons::Icon::Shield,
                _ => crate::icons::Icon::Chat,
            },
            &crate::i18n::tf(
                "chats.no_chats_in_filter",
                "filter",
                filter_name.as_deref().unwrap_or_default(),
            ),
            "",
        );
        ui.vertical_centered(|ui| {
            ui.add_space(SP_1);
            if ui.link(crate::i18n::t("chats.view_all_chats")).clicked() {
                show_all = true;
            }
        });
    }
    if show_all {
        app.panels.business.label_filter = None;
        app.shell.screen = crate::state::Screen::Chats;
        app.chatlist.filter = ChatFilter::All;
    }
}

#[cfg(test)]
mod nav_tests {
    use super::{chat_nav_scroll_offset, chat_nav_target, ChatNavKey};

    #[test]
    fn chat_arrows_clamp_and_page_by_the_viewport() {
        assert_eq!(chat_nav_target(10, 0, ChatNavKey::Down, 4), 1);
        assert_eq!(chat_nav_target(10, 9, ChatNavKey::Down, 4), 9);
        assert_eq!(chat_nav_target(10, 0, ChatNavKey::Up, 4), 0);
        assert_eq!(chat_nav_target(10, 5, ChatNavKey::Home, 4), 0);
        assert_eq!(chat_nav_target(10, 5, ChatNavKey::End, 4), 9);
        assert_eq!(chat_nav_target(10, 5, ChatNavKey::PageDown, 4), 9);
        assert_eq!(chat_nav_target(10, 5, ChatNavKey::PageUp, 4), 1);
        assert_eq!(chat_nav_target(10, 5, ChatNavKey::PageDown, 0), 6);
        assert_eq!(chat_nav_target(0, 0, ChatNavKey::Down, 4), 0);
    }

    #[test]
    fn chat_scroll_offset_only_moves_for_offscreen_rows() {
        // Four 64 pt rows with 4 pt spacing: tops at 0, 68,
        // 136, 204; a 200 pt viewport at rest shows rows 0
        // to 2 whole and row 3 not at all.
        let heights = [64.0, 64.0, 64.0, 64.0];
        assert_eq!(chat_nav_scroll_offset(&heights, 4.0, 1, 200.0, 0.0), None);
        assert_eq!(
            chat_nav_scroll_offset(&heights, 4.0, 3, 200.0, 0.0),
            Some(68.0),
            "the last row's bottom rests on the viewport edge"
        );
        assert_eq!(
            chat_nav_scroll_offset(&heights, 4.0, 0, 200.0, 68.0),
            Some(0.0),
            "walking back up rests the first row on the top edge"
        );
        assert_eq!(chat_nav_scroll_offset(&heights, 4.0, 9, 200.0, 0.0), None);
        assert_eq!(chat_nav_scroll_offset(&heights, 4.0, 1, 0.0, 0.0), None);
    }
}

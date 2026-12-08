//! Helpers for `draw_chat_list_body`: the chat list's header, search,
//! sync banner, filter chips, entry rows and search preparation, split
//! out so the orchestrator stays small. Pure moves, no behavior change.

use super::*;

/// The filter-chips drag state, tracked by hand across frames.
pub(crate) struct FilterChipsDrag {
    pub(crate) drag_id: egui::Id,
    pub(crate) offset_x: f32,
    pub(crate) drag_moved: bool,
    pub(crate) drag_origin: Option<egui::Pos2>,
    pub(crate) primary_down: bool,
    pub(crate) strip_w: f32,
}

pub(crate) fn draw_chat_list_header(app: &mut App, ui: &mut egui::Ui, t: Tokens, filtered: bool) {
    // Header row: the product name as the big
    // title, then the header actions on the right
    // (kebab, new chat), the reference client's
    // construction. The kebab carries the native
    // chat-list menu (New group, Starred messages,
    // Select chats, App lock, Log out); Select chats
    // is the one member not drawn, because this
    // client has no chat-list multi-select mode for
    // it to enter. No profile
    // avatar here: the rail's bottom avatar is the
    // single profile entry (owner's ruling: a second
    // one above the search was redundant).
    // Single-pane mode swaps the whole row for the
    // phone header (app name + kebab, or the archived
    // page's back header); see the helper below.
    if app.shell.single_pane {
        app.draw_chat_list_header_portrait(ui, t);
    } else if filtered {
        draw_chat_list_back_row(app, ui, t);
    } else {
        draw_chat_list_kebab_header(app, ui, t);
    }
}

pub(crate) fn draw_chat_list_back_row(app: &mut App, ui: &mut egui::Ui, t: Tokens) {
    // The filtered construction: a back chevron
    // returning to the plain Chats list and the
    // destination's own title, in the same header
    // frame the Chats title occupies. No actions
    // ride along: the list actions (new group,
    // collapse) belong to the Chats list itself,
    // not to a narrowed view of it.
    let mut back = false;
    ui.horizontal(|ui| {
        if crate::widgets::icon_button(
            ui,
            t,
            crate::icons::Icon::ChevronLeft,
            28.0,
            &crate::i18n::t("common.back"),
            None,
        )
        .clicked()
        {
            back = true;
        }
        ui.label(
            RichText::new(crate::i18n::t(app.shell.screen.filtered_title_key()))
                .font(crate::theme::medium(tokens::chatlist::FILTERED_TITLE_SIZE))
                .color(rgb(t.text_primary)),
        );
    });
    if back {
        app.shell.screen = crate::state::Screen::Chats;
        app.chatlist.filter = ChatFilter::All;
    }
}

pub(crate) fn draw_chat_list_kebab_header(app: &mut App, ui: &mut egui::Ui, t: Tokens) {
    let mut pick = kebab::KebabPick::None;
    // The App lock row exists only while a
    // lock code is set: with no code there is
    // nothing to lock behind, and the row
    // would be dead.
    let has_lock_code = app.session.lock_code.is_some();
    // The business variant of the list menu
    // keys off the account's own business
    // profile; ask for it here so the answer
    // is on hand when the menu opens (the
    // ask latches: one fetch per session,
    // live sessions only).
    app.ensure_own_business_profile();
    let is_business = matches!(app.panels.business.own_profile, Some(Some(_)));
    ui.horizontal(|ui| {
        // The brand is the title, not a localized
        // string: the reference client's panel
        // leads with the product name, in the
        // shared panel-title treatment.
        crate::widgets::panel_title(ui, t, "whatNext");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // The new-chat action: the shared
            // full green circle, the FAB's fill
            // language at header size, flat on
            // the panel.
            if crate::widgets::green_circle_button(
                ui,
                t,
                "header_new_chat",
                crate::icons::Icon::ChatPlus,
                &crate::i18n::t("chats.new_chat"),
            ) {
                app.panels.new_chat.open = true;
            }
            ui.add_space(SP_1);
            pick = kebab::list_kebab(ui, t, has_lock_code, is_business);
        });
    });
    match pick {
        kebab::KebabPick::None => {}
        kebab::KebabPick::NewGroup => {
            // The same flow the New Chat
            // picker's New group row opens: one
            // entry point, one flow behind it.
            crate::rich_ui::group_create::start_new_group(app);
        }
        kebab::KebabPick::Starred => {
            app.shell.screen = crate::state::Screen::Starred;
            if app.shell.screen.is_list_screen() {
                app.chatlist.filter = app.shell.screen.filter();
            }
        }
        kebab::KebabPick::Labels => {
            // The labels entry row's own
            // destination: the labels panel.
            app.shell.screen = crate::state::Screen::Labels;
        }
        kebab::KebabPick::LockApp => {
            if app.session.lock_code.is_some() {
                // The Lock app shortcut's own
                // move: engage the lock and
                // clear the code entry state
                // behind it.
                app.session.app_locked_now = true;
                app.session.code_entry.clear();
                app.session.code_error = None;
            }
        }
        kebab::KebabPick::LogOut => {
            app.shell.ui_confirm = Some(crate::state::UiConfirm::LogOut);
        }
    }
}

pub(crate) fn draw_chat_list_search_pill(app: &mut App, ui: &mut egui::Ui, t: Tokens) {
    // The Archived panel carries no search pill: the
    // native panel opens with its back header, the
    // explainer and the rows. Archived chats are still
    // findable by title: a typed query on the plain
    // list matches them (see `filter_chats`), so no
    // search control is needed here. The pill's entry
    // points already gate on an empty query, so no
    // typed search can be stranded by its absence here.
    if app.shell.screen != crate::state::Screen::Archived {
        ui.add_space(SP_2);
        // Search owns its own row below the title: the
        // field sizes from the full row width now that the
        // title row no longer shares it. The pill itapp
        // is the shared list-panel search component.
        crate::widgets::search_pill(
            ui,
            t,
            egui::Id::unique("chat_search"),
            &crate::i18n::t("chats.search_hint"),
            &mut app.chatlist.search,
        );
        ui.add_space(SP_1_5);
    }
}

pub(crate) fn draw_chat_list_syncing_row(
    ui: &mut egui::Ui,
    t: Tokens,
    session: &crate::live::LiveSession,
) {
    // The percentage is honest or absent: it
    // shows only a number the library actually
    // reported for this episode (max-clamped in
    // the session, never extrapolated), and
    // phases that report no number stay
    // indeterminate. The repaint tick keeps the
    // quiet-window fallback in poll_backend
    // timely while the row is up. While the
    // window is not visible the tick stops:
    // nobody can see the row,
    // and an occluded window must not keep
    // waking the frame loop for it.
    if window_visible(ui.ctx()) {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
    }
    let label = if session.sync_finishing {
        // The finishing phase reports no
        // number of its own: the last history
        // percent would sit frozen on the row
        // and read as a stall, so the row
        // names the phase instead.
        crate::i18n::t("sync.finishing")
    } else {
        match session.sync_percent {
            Some(percent) => {
                crate::i18n::tf("chats.syncing_history", "percent", &percent.to_string())
            }
            None => crate::i18n::t("chats.syncing"),
        }
    };
    crate::widgets::loading_row(ui, &label, 14.0, t.text_secondary);
    ui.add_space(SP_2);
}

pub(crate) fn draw_chat_list_sync_banner(app: &mut App, ui: &mut egui::Ui, t: Tokens) {
    // Session state row: while linked, the list says what
    // the session is doing, so an empty or stale list
    // never reads as silently broken. Sync progress
    // rides the shared loading row; a lost connection
    // is a plain label in the same slot.
    if let Some(session) = &app.session.live {
        if matches!(session.status, crate::live::LinkStatus::Crashed(_)) {
            // Terminal states win over the transient
            // ones below: a crashed or banned session
            // is not coming back on its own, and the
            // row says so in the danger voice instead
            // of leaving the list silently stale.
            ui.label(
                RichText::new(crate::i18n::t("chats.connection_stopped"))
                    .size(tokens::TEXT_LABEL)
                    .color(rgb(t.danger)),
            );
            ui.add_space(SP_2);
        } else if matches!(session.status, crate::live::LinkStatus::Banned(_)) {
            ui.label(
                RichText::new(crate::i18n::t("chats.account_banned"))
                    .size(tokens::TEXT_LABEL)
                    .color(rgb(t.danger)),
            );
            ui.add_space(SP_2);
        } else if matches!(session.status, crate::live::LinkStatus::Lost(_)) {
            ui.label(
                RichText::new(crate::i18n::t("chats.connection_lost"))
                    .size(tokens::TEXT_LABEL)
                    .color(rgb(t.text_secondary)),
            );
            ui.add_space(SP_2);
        } else if session.syncing {
            draw_chat_list_syncing_row(ui, t, session);
        } else if session
            .sync_completed_at
            .is_some_and(|at| at.elapsed() < std::time::Duration::from_millis(1500))
        {
            // A real completion just landed: the row
            // holds its completed state (the only place
            // 100 ever shows) briefly, then clears. The
            // repaint tick drives the clear, under the
            // same visibility gate as the syncing tick
            // above: hidden, the row simply clears on
            // the next visible frame instead.
            if window_visible(ui.ctx()) {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
            ui.label(
                RichText::new(crate::i18n::tf("chats.sync_complete", "percent", "100"))
                    .size(tokens::TEXT_LABEL)
                    .color(rgb(t.text_secondary)),
            );
            ui.add_space(SP_2);
        }
    }
}

pub(crate) fn track_filter_chips_drag(ui: &mut egui::Ui) -> FilterChipsDrag {
    let drag_id = ui.scope_id().with("chat_filter_chips_drag");
    let (mut offset_x, mut drag_moved, mut drag_origin) = ui.ctx().data_mut(|d| {
        (
            d.get_temp::<f32>(drag_id).unwrap_or(0.0),
            d.get_temp::<bool>(drag_id.with("moved")).unwrap_or(false),
            d.get_temp::<Option<egui::Pos2>>(drag_id.with("origin")).unwrap_or(None),
        )
    });
    // The strip's width: the row's full
    // width minus the labels button and its
    // gap; the button is a sibling of the
    // strip, so it never scrolls away.
    let strip_w = (ui.available_width() - 36.0).max(0.0);
    let row_rect = egui::Rect::from_min_size(ui.cursor().min, egui::Vec2::new(strip_w, 28.0));
    let (primary_down, pointer_delta, pointer_pos) =
        ui.ctx().input(|i| (i.pointer.primary_down(), i.pointer.delta(), i.pointer.latest_pos()));
    // The gesture's origin is tracked here, not
    // read from the pointer state: on some
    // backends the recorded press origin is the
    // window corner, which silently killed the
    // first version of this tracking.
    if primary_down {
        if drag_origin.is_none() {
            drag_origin = pointer_pos;
        }
        if let (Some(origin), Some(pos)) = (drag_origin, pointer_pos) {
            if row_rect.contains(origin) {
                if (pos.x - origin.x).abs() > 6.0 {
                    drag_moved = true;
                }
                if drag_moved {
                    offset_x = (offset_x - pointer_delta.x).max(0.0);
                }
            }
        }
    } else {
        drag_origin = None;
    }
    FilterChipsDrag { drag_id, offset_x, drag_moved, drag_origin, primary_down, strip_w }
}

pub(crate) fn draw_filter_chip(
    app: &mut App,
    ui: &mut egui::Ui,
    t: Tokens,
    counts: &filters::RosterCounts,
    f: ChatFilter,
    suppress_click: bool,
) {
    let selected = app.chatlist.filter == f;
    // Unread, Favorites
    // and Groups carry
    // counts (Unread 12,
    // Favorites 1, Groups
    // 4 in the owner's WA
    // Web reference); All
    // is a plain label.
    // The counted filters
    // exclude archived
    // and locked chats
    // like the lists they
    // label do (that rule
    // lives in
    // `roster_counts`).
    let count = match f {
        ChatFilter::Unread => counts.unread,
        ChatFilter::Favorites => counts.favorites,
        ChatFilter::Groups => counts.groups,
        _ => 0,
    };
    let name = crate::i18n::t(filter_label_key(f));
    let label = if count > 0 {
        format!("{name} {}", core::filter::format_count(count as u64))
    } else {
        name
    };
    let resp = chip(ui, &label, selected, t);
    if resp.clicked() && !suppress_click {
        app.chatlist.filter = f;
    }
}

pub(crate) fn draw_filter_chips_strip(
    app: &mut App,
    ui: &mut egui::Ui,
    t: Tokens,
    counts: &filters::RosterCounts,
    drag: &FilterChipsDrag,
    suppress_click: bool,
) -> filters::FilterLabelPick {
    let mut label_pick = filters::FilterLabelPick::None;
    let output = ui
        .horizontal(|ui| {
            let strip = ui.allocate_ui_with_layout(
                Vec2::new(drag.strip_w, 28.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    egui::ScrollArea::horizontal()
                        .id_salt("chat_filter_chips")
                        .scroll_source(egui::scroll_area::ScrollSource {
                            drag: egui::scroll_area::DragScroll::Never,
                            ..Default::default()
                        })
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .max_height(28.0)
                        .scroll_offset(egui::Vec2::new(drag.offset_x, 0.0))
                        .show(ui, |ui| {
                            // Centered at the strip's
                            // full height: a plain
                            // horizontal row sizes to
                            // the 20 pt interact height
                            // and centers that shorter
                            // row inside the strip,
                            // which drops the chips
                            // 4 pt under the labels
                            // disc at the row's end.
                            ui.horizontal_centered(|ui| {
                                for f in [
                                    ChatFilter::All,
                                    ChatFilter::Unread,
                                    ChatFilter::Favorites,
                                    ChatFilter::Groups,
                                ] {
                                    draw_filter_chip(app, ui, t, counts, f, suppress_click);
                                }
                            });
                        })
                },
            );
            ui.add_space(SP_2);
            // The labels button at the row's
            // fixed right end (filters module);
            // its pick is applied below.
            label_pick = filters::filter_labels_button(
                ui,
                t,
                &app.panels.business,
                app.chatlist.labels_menu_open,
            );
            strip.inner
        })
        .inner;
    ui.ctx().data_mut(|d| {
        d.insert_temp(drag.drag_id, output.state.clamped_offset().x);
        d.insert_temp(drag.drag_id.with("origin"), drag.drag_origin);
        if !drag.primary_down {
            d.insert_temp(drag.drag_id.with("moved"), false);
        } else {
            d.insert_temp(drag.drag_id.with("moved"), drag.drag_moved);
        }
    });
    label_pick
}

pub(crate) fn draw_chat_list_filter_chips(
    app: &mut App,
    ui: &mut egui::Ui,
    t: Tokens,
    counts: &filters::RosterCounts,
    filtered: bool,
) {
    // The filter chips live on ONE row that scrolls
    // horizontally when the panel is too narrow for
    // them (the owner's ruling: the row must never
    // wrap; the v1.6.24 wrapping flow row and the
    // clipped strip before it are both superseded).
    // A chip resting half-visible at the row's edge
    // is the scroll affordance; every chip is
    // reachable by scrolling. Only chat-intrinsic
    // filters are chips: Groups and Channels are
    // separate destinations now (their rail views
    // preset the same filter), so they no longer
    // appear here. Filtered destinations show no
    // chip row at all: the destination itself is
    // the filter, and its header above already
    // says which one.
    if !filtered {
        // A selection pointing at a filter with no
        // chip of its own (a Channels preset left in
        // memory, or the retired Personal chip's
        // Private filter) falls back to All instead
        // of stranding the list on a filter no chip
        // shows as selected. Groups keeps its chip
        // here, so a Groups preset stays selected.
        if matches!(app.chatlist.filter, ChatFilter::Channels | ChatFilter::Private) {
            app.chatlist.filter = ChatFilter::All;
        }
        // Drag scrolling is hand-driven: egui's own
        // drag-to-scroll never engages here because
        // a press on a chip is claimed by the chip,
        // so the row tracks the gesture itapp. A
        // press that starts on the row and travels
        // more than 6 px sideways scrolls instead of
        // selecting, and the release that ends it
        // does not fire the chip under it. The offset
        // round-trips through the area's state so
        // the wheel path below keeps working on the
        // same value.
        let drag = track_filter_chips_drag(ui);
        let suppress_click = drag.drag_moved;
        let label_pick = draw_filter_chips_strip(app, ui, t, counts, &drag, suppress_click);
        // The labels button's pick: a label
        // pick filters the list by that label
        // over the All base (the Labels panel's
        // row-click contract); the create door
        // opens the lists create flow.
        match label_pick {
            filters::FilterLabelPick::Filter(id) => {
                app.panels.business.label_filter = Some(id);
                app.chatlist.filter = ChatFilter::All;
            }
            filters::FilterLabelPick::Create => {
                app.open_lists_create();
            }
            filters::FilterLabelPick::None => {}
        }
    }
}

pub(crate) fn draw_chat_list_label_chip(app: &mut App, ui: &mut egui::Ui, t: Tokens) {
    // The active label filter, as a chip under
    // the filter row: the label's name on a
    // selected chip; clicking it clears the
    // filter. Shown whenever a filter is set, so
    // it can always be undone from here.
    if let Some(label_id) = app.panels.business.label_filter.clone() {
        if let Some(label) = app.panels.business.labels.iter().find(|l| l.id == label_id).cloned() {
            ui.add_space(SP_1);
            ui.horizontal(|ui| {
                let resp = chip(ui, &label.name, true, t);
                if resp.clicked() {
                    app.panels.business.label_filter = None;
                }
                ui.label(
                    RichText::new(crate::i18n::t("labels.clear_filter"))
                        .size(tokens::TEXT_LABEL)
                        .color(rgb(t.text_faint)),
                );
            });
        }
    }
}

pub(crate) fn draw_chat_list_archived_row(
    app: &mut App,
    ui: &mut egui::Ui,
    t: Tokens,
    counts: &filters::RosterCounts,
) {
    // The archived entry row, pinned at the top
    // of the list in every layout (the native
    // pattern: the row is the one door into the
    // Archived panel, in desktop and single-pane
    // alike; there is no archived filter chip and
    // no rail destination for it). Shown on the
    // unfiltered, unsearched list while archived
    // chats exist, and it carries the archived
    // count at its right edge.
    if app.shell.screen != crate::state::Screen::Archived
        && app.chatlist.filter == ChatFilter::All
        && app.chatlist.search.trim().is_empty()
    {
        let archived_count = counts.archived;
        if archived_count > 0 {
            ui.add_space(SP_1);
            let resp = crate::widgets::entry_row(
                ui,
                t,
                "archived_entry_row",
                crate::icons::Icon::Archive,
                &crate::i18n::t("nav.archived"),
                &archived_count.to_string(),
            );
            if resp.clicked() {
                app.shell.screen = crate::state::Screen::Archived;
                app.chatlist.filter = ChatFilter::Archived;
            }
        }
    }
}

pub(crate) fn draw_chat_list_archived_explainer(app: &mut App, ui: &mut egui::Ui, t: Tokens) {
    // The Archived panel's explainer: the native
    // panel opens with the official note on what
    // archiving does, above its rows, and that is
    // the panel's whole header: the native record
    // (owner frame S2) is the back header, this
    // explainer and the rows, nothing else. The
    // explainer itself says where the keep-archived
    // choice lives: Settings > Chats on the phone.
    // No switch for it exists on this client, in
    // this panel or in the Chat settings panel
    // (the vendored WA Web chats settings drawer
    // and settings hierarchy carry no archive row);
    // the persisted keep_archived value and the
    // unarchive-on-message behavior it drives stay
    // exactly as they were, only the non-native
    // switch row is gone.
    if app.shell.screen == crate::state::Screen::Archived {
        ui.add_space(SP_1);
        ui.label(
            RichText::new(crate::i18n::t("chats.archived_explainer"))
                .size(tokens::chatlist::META_SIZE)
                .color(rgb(t.text_secondary)),
        );
        ui.add_space(SP_1);
    }
}

pub(crate) fn draw_chat_list_locked_row(
    app: &mut App,
    ui: &mut egui::Ui,
    t: Tokens,
    counts: &filters::RosterCounts,
) {
    // The locked-chats entry row, in every layout:
    // shown on the unfiltered, unsearched list
    // while locked chats exist or a lock code is
    // set. It carries the locked count and never a
    // preview: what is inside stays behind the code
    // prompt its click raises. No rail entry exists
    // for the folder; this row is the way in.
    if app.shell.screen != crate::state::Screen::Locked
        && app.chatlist.filter == ChatFilter::All
        && app.chatlist.search.trim().is_empty()
    {
        let locked_count = counts.locked;
        if locked_count > 0 || app.session.lock_code.is_some() {
            ui.add_space(SP_1);
            let resp = crate::widgets::entry_row(
                ui,
                t,
                "locked_entry_row",
                crate::icons::Icon::Lock,
                &crate::i18n::t("nav.locked"),
                &locked_count.to_string(),
            );
            if resp.clicked() {
                app.request_locked_folder();
            }
        }
    }
}

pub(crate) fn draw_chat_list_labels_row(app: &mut App, ui: &mut egui::Ui, t: Tokens) {
    // The labels entry row, beside the locked
    // folder's: shown on the unfiltered, unsearched
    // list while the account has labels. It carries
    // the label count; the panel it opens is the
    // way to manage them and to filter by one.
    if app.chatlist.filter == ChatFilter::All
        && app.chatlist.search.trim().is_empty()
        && !app.panels.business.labels.is_empty()
    {
        ui.add_space(SP_1);
        let resp = crate::widgets::entry_row(
            ui,
            t,
            "labels_entry_row",
            crate::icons::Icon::Label,
            &crate::i18n::t("nav.labels"),
            &app.panels.business.labels.len().to_string(),
        );
        if resp.clicked() {
            app.shell.screen = crate::state::Screen::Labels;
        }
    }
}

pub(crate) fn draw_chat_list_search_prep(
    app: &mut App,
    ui: &mut egui::Ui,
) -> (std::collections::HashMap<u64, egui::TextureId>, bool) {
    // Demo portraits are computed only where demo
    // fixtures may stand in as content: in
    // a real live session the map is empty by
    // construction, and building it cloned every DM
    // title on every frame for nothing. Live rows
    // wear their real profile pictures instead,
    // ensured per painted row in the row closure
    // below, where the landed textures overlay this
    // map.
    let photos = if app.demo_fixtures_allowed() {
        app.demo_photos(ui.ctx())
    } else {
        std::collections::HashMap::new()
    };
    // Global message search (section 25): while a
    // query is typed, the panel also carries the
    // message matches across every chat, in a
    // Messages section below the chat rows. The
    // results refresh once per query change, and
    // the chat rows' scroll area shrinks to make
    // room: matched sets are bounded (the roster,
    // and the 100-result cap), so the section split
    // stays stable while searching. The unsearched
    // list keeps its full-height area untouched.
    // The refresh runs before the row filter: the
    // filter borrows the roster for its result list.
    let searching = !app.chatlist.search.trim().is_empty();
    if searching {
        app.refresh_global_search();
    }
    // Verified badges: settle the flags from the
    // session's book, and ask (once per identity)
    // for the DM roster's verified names. The work
    // is generation-driven: while the
    // session's roster generation stands, the memo
    // above is still the answer and both the JID
    // rebuild and the badge scan are skipped.
    let badge_id = ui.scope_id().with("verified_badge_memo");
    let badge_key = app
        .session
        .live
        .as_ref()
        .map(|s| (s.roster_generation, s.verified_names.len(), s.verified_levels_fold()));
    let mut memo =
        ui.ctx().data_mut(|d| d.get_temp::<VerifiedBadgeMemo>(badge_id).unwrap_or_default());
    if memo.key != badge_key {
        memo.key = badge_key;
        memo.applied.clear();
        memo.dm_jids = if app.session.live.is_some() {
            app.chatlist
                .chats
                .iter()
                .filter(|c| c.kind == ChatKind::Dm)
                .filter_map(|c| app.session.live.as_ref().and_then(|s| s.jids.get(&c.id)).cloned())
                .collect()
        } else {
            Vec::new()
        };
        app.apply_verified_badges_into(&mut memo.applied);
        for jid in &memo.dm_jids {
            app.ensure_verified_name(jid);
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(badge_id, memo));
    (photos, searching)
}

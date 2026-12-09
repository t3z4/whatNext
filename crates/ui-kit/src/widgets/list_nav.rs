//! Arrow-key navigation for panel lists and picker grids,
//! the list counterpart of the popup-menu navigation in
//! [`super::menus`]: a scope collects the rows its content
//! registers, and the next frame's keys answer against that
//! registry. Unlike a menu, a list clamps at both ends
//! instead of wrapping: it is a roster the user walks, and
//! the native lists rest on their first and last rows.
//!
//! A virtualized list registers only its painted range, so
//! the scope also carries the full row count and a pending
//! target index: a key that lands outside the painted range
//! records the target, the caller scrolls it into the
//! viewport (see [`list_nav_pending`]), and the row takes
//! focus on the frame it paints.

/// One registered row: its place in the full list, the
/// widget that takes focus, and where it painted (the grid
/// column count and the page size are read off the rects).
#[derive(Clone, Copy)]
struct ListNavRow {
    index: usize,
    id: egui::Id,
    rect: egui::Rect,
}

/// Navigation state for one list scope, kept in egui temp
/// data under the scope's nav id: the rows the last painted
/// frame registered, the target a key asked for that has
/// not painted yet, and the last viewport height (the page
/// keys move a viewport at a time).
#[derive(Clone, Default)]
struct ListNavState {
    rows: Vec<ListNavRow>,
    pending: Option<usize>,
    viewport_h: f32,
}

/// The stack of list scopes currently painting, innermost
/// last, each collecting the rows its content registers in
/// paint order. A list inside a list (the community rows
/// and their inline groups are one walk, so they share a
/// scope; a picker grid inside a panel does not) lands its
/// rows in the innermost scope.
#[derive(Clone, Default)]
struct ListNavStack {
    scopes: Vec<(egui::Id, Vec<ListNavRow>)>,
}

fn list_nav_stack_id() -> egui::Id {
    egui::Id::unique("list_nav_stack")
}

fn list_nav_id(key: &str) -> egui::Id {
    egui::Id::unique(("list_nav", key))
}

/// The keys a list or grid answers while a row holds focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ListNavKey {
    Down,
    Up,
    Left,
    Right,
    Home,
    End,
    PageDown,
    PageUp,
}

/// Where one navigation key lands in a list of `len` rows
/// from row `current`, a grid of `cols` columns (1 for a
/// plain list) and a page of `page` rows. Every key clamps
/// at the ends. Left and Right only move in a grid: in a
/// plain list they keep their surface meaning (the caret in
/// a search field, the submenu step in a menu). A grid
/// ArrowDown that would land past the last row rests on the
/// last row instead of refusing, so the walk always ends
/// somewhere visible.
fn list_nav_target(
    len: usize,
    current: usize,
    key: ListNavKey,
    cols: usize,
    page: usize,
) -> Option<usize> {
    if len == 0 || current >= len {
        return None;
    }
    let last = len - 1;
    let cols = cols.max(1);
    let page = page.max(1);
    let target = match key {
        ListNavKey::Down => (current + cols).min(last),
        ListNavKey::Up => current.saturating_sub(cols),
        ListNavKey::Left if cols > 1 => current.saturating_sub(1),
        ListNavKey::Right if cols > 1 => (current + 1).min(last),
        ListNavKey::Left | ListNavKey::Right => return None,
        ListNavKey::Home => 0,
        ListNavKey::End => last,
        ListNavKey::PageDown => (current + page * cols).min(last),
        ListNavKey::PageUp => current.saturating_sub(page * cols),
    };
    Some(target)
}

/// The grid column count the painted rects describe: how
/// many of the first rows share the first row's top edge.
/// A plain list's rows stack, so the count is 1. Sections
/// below the first (the emoji categories) keep the first
/// section's pitch, so one count serves the whole grid.
fn list_nav_cols(rows: &[ListNavRow]) -> usize {
    let Some(first) = rows.first() else {
        return 1;
    };
    rows.iter().take_while(|row| (row.rect.top() - first.rect.top()).abs() < 1.0).count().max(1)
}

/// Opens one list scope for this frame: it answers the
/// navigation keys against the rows the previous frame
/// registered (the current frame's rows are not painted
/// yet), records a pending target for the row the key
/// lands on, and pushes the collecting scope the rows
/// paint into. `entry` is the search field the list hangs
/// under: ArrowDown from it enters at the first row, the
/// native walk from searching to picking a result, while
/// every other key stays the field's. `total` is the full
/// row count for a virtualized list whose painted range is
/// a window on it; `None` reads the count off the painted
/// rows themselves. `viewport_h` sizes the page keys.
pub fn list_nav_begin(
    ctx: &egui::Context,
    key: &str,
    entry: Option<egui::Id>,
    total: Option<usize>,
    viewport_h: f32,
) {
    let nav_id = list_nav_id(key);
    let focused = ctx.memory(|m| m.focused());
    let rows = ctx.data_mut(|d| {
        let state = d.get_temp_mut_or_default::<ListNavState>(nav_id);
        state.viewport_h = viewport_h;
        state.rows.clone()
    });
    let len = total.unwrap_or_else(|| rows.iter().map(|row| row.index + 1).max().unwrap_or(0));
    // A pending target the list no longer reaches (a
    // search filter shrank it under the target) expires
    // instead of taking focus whenever the row happens to
    // reappear.
    ctx.data_mut(|d| {
        let state = d.get_temp_mut_or_default::<ListNavState>(nav_id);
        if state.pending.is_some_and(|pending| pending >= len) {
            state.pending = None;
        }
    });
    if len > 0 {
        let current = focused.and_then(|id| rows.iter().find(|row| row.id == id).map(|r| r.index));
        let from_entry = entry.is_some() && focused == entry;
        if current.is_some() || from_entry {
            // Peek first and consume only a key that lands
            // somewhere: a key the list does not answer
            // (ArrowLeft in a plain list, Home in the search
            // field) keeps its surface meaning.
            let pressed = ctx.input(|i| {
                [
                    (egui::Key::ArrowDown, ListNavKey::Down),
                    (egui::Key::ArrowUp, ListNavKey::Up),
                    (egui::Key::ArrowLeft, ListNavKey::Left),
                    (egui::Key::ArrowRight, ListNavKey::Right),
                    (egui::Key::Home, ListNavKey::Home),
                    (egui::Key::End, ListNavKey::End),
                    (egui::Key::PageDown, ListNavKey::PageDown),
                    (egui::Key::PageUp, ListNavKey::PageUp),
                ]
                .into_iter()
                .find(|(key, _)| {
                    i.events.iter().any(|event| {
                        matches!(
                            event,
                            egui::Event::Key { key: pressed, pressed: true, modifiers, .. }
                                if pressed == key
                                    && modifiers.matches_logically(egui::Modifiers::NONE)
                        )
                    })
                })
            });
            if let Some((key, nav)) = pressed {
                let cols = list_nav_cols(&rows);
                // The median painted height sizes the page:
                // a tall lead row (the settings avatar
                // block) or a short tail row (a See all
                // strip) must not skew it.
                let mut heights: Vec<f32> = rows.iter().map(|row| row.rect.height()).collect();
                heights.sort_by(f32::total_cmp);
                let row_h = heights.get(heights.len() / 2).copied().unwrap_or(64.0).max(1.0);
                let page = (viewport_h / row_h).floor().max(1.0) as usize;
                let target = match current {
                    Some(index) => list_nav_target(len, index, nav, cols, page),
                    None if nav == ListNavKey::Down => Some(0),
                    None => None,
                };
                if let Some(target) = target {
                    ctx.input_mut(|i| {
                        i.consume_key(egui::Modifiers::NONE, key);
                    });
                    // egui read the same key as a spatial
                    // focus move at the start of the pass; the
                    // list owns the landing, so cancel the
                    // spatial move and let the target row
                    // take focus as it paints.
                    ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                    ctx.data_mut(|d| {
                        d.get_temp_mut_or_default::<ListNavState>(nav_id).pending = Some(target);
                    });
                    ctx.request_repaint();
                }
            }
        }
    }
    ctx.data_mut(|d| {
        let stack = d.get_temp_mut_or_default::<ListNavStack>(list_nav_stack_id());
        stack.scopes.push((nav_id, Vec::new()));
    });
}

/// [`list_nav_begin`] for a list or grid under a search
/// field, with no virtualized total: ArrowDown from the
/// field enters at the first row.
pub fn list_nav_begin_search(ctx: &egui::Context, key: &str, search: &str, viewport_h: f32) {
    list_nav_begin(ctx, key, Some(egui::Id::unique(search)), None, viewport_h);
}

/// The target index a navigation key asked for that has
/// not painted yet, for a virtualized list's caller to
/// scroll into its viewport before the rows paint. `None`
/// while no key is waiting on a scroll.
pub fn list_nav_pending(ctx: &egui::Context, key: &str) -> Option<usize> {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<ListNavState>(list_nav_id(key)).pending)
}

/// The scroll offset that brings the pending target of a
/// virtualized list into a viewport of `viewport_h`, for
/// rows of `row_h` on a `row_h + spacing_y` pitch whose
/// first row stands at index `index_offset` in the scope
/// (the rows a section above the virtualized strip already
/// registered). `None` while no target waits, while the
/// target stands in the strip above the scroll area, or
/// while it already painted inside the viewport: the
/// painted row's own scroll-into-view covers that case.
/// A target below the painted range lands on the
/// viewport's bottom edge and one above it on the top
/// edge, the chat list's landing rule.
pub fn list_nav_pending_offset(
    ctx: &egui::Context,
    key: &str,
    row_h: f32,
    spacing_y: f32,
    viewport_h: f32,
    index_offset: usize,
) -> Option<f32> {
    let (pending, painted) = ctx.data_mut(|d| {
        let state = d.get_temp_mut_or_default::<ListNavState>(list_nav_id(key));
        let painted: Vec<usize> =
            state.rows.iter().map(|row| row.index).filter(|index| *index >= index_offset).collect();
        (state.pending, painted)
    });
    let pending = pending?;
    if pending < index_offset || painted.contains(&pending) {
        return None;
    }
    let local = (pending - index_offset) as f32;
    let top = local * (row_h + spacing_y);
    let below = painted.iter().max().is_none_or(|max| pending > *max);
    if below {
        Some((top + row_h - viewport_h).max(0.0))
    } else {
        Some(top)
    }
}

/// Registers one painted row with the innermost open list
/// scope, at the next index in paint order. Rows painted
/// outside a scope register nowhere and keep plain Tab
/// order. A row a navigation key targeted takes focus
/// here and scrolls just enough to stand inside the
/// viewport.
pub fn list_nav_register(ui: &egui::Ui, resp: &egui::Response) {
    list_nav_register_at(ui, resp, None);
}

/// [`list_nav_register`] for a virtualized list, whose
/// painted rows carry their place in the full list.
pub fn list_nav_register_at(ui: &egui::Ui, resp: &egui::Response, index: Option<usize>) {
    if !ui.is_enabled() {
        return;
    }
    let nav_id = ui.ctx().data_mut(|d| {
        let stack = d.get_temp_mut_or_default::<ListNavStack>(list_nav_stack_id());
        let (nav_id, rows) = stack.scopes.last_mut()?;
        let index = index.unwrap_or(rows.len());
        if !rows.iter().any(|row| row.id == resp.id) {
            rows.push(ListNavRow { index, id: resp.id, rect: resp.rect });
        }
        Some((*nav_id, index))
    });
    let Some((nav_id, index)) = nav_id else {
        return;
    };
    let targeted = ui.ctx().data_mut(|d| {
        let state = d.get_temp_mut_or_default::<ListNavState>(nav_id);
        if state.pending == Some(index) {
            state.pending = None;
            true
        } else {
            false
        }
    });
    if targeted {
        resp.request_focus();
        resp.scroll_to_me(None);
    }
}

/// Closes the scope [`list_nav_begin`] pushed and keeps
/// its rows as the set the next frame's keys answer
/// against. An empty collection (the list filtered to
/// nothing, or a frame that painted no rows) clears the
/// set and any pending target with it, so a stale row
/// never takes focus when it happens to reappear.
pub fn list_nav_end(ctx: &egui::Context, key: &str) {
    let nav_id = list_nav_id(key);
    let collected = ctx.data_mut(|d| {
        let stack = d.get_temp_mut_or_default::<ListNavStack>(list_nav_stack_id());
        match stack.scopes.iter().rposition(|(id, _)| *id == nav_id) {
            Some(pos) => stack.scopes.remove(pos).1,
            None => Vec::new(),
        }
    });
    ctx.data_mut(|d| {
        let state = d.get_temp_mut_or_default::<ListNavState>(nav_id);
        if collected.is_empty() {
            state.pending = None;
        }
        state.rows = collected;
    });
}

#[cfg(test)]
mod tests {
    use super::{list_nav_begin, list_nav_end, list_nav_register, list_nav_target, ListNavKey};

    #[test]
    fn list_arrows_clamp_home_end_and_page() {
        assert_eq!(list_nav_target(10, 0, ListNavKey::Down, 1, 4), Some(1));
        assert_eq!(list_nav_target(10, 9, ListNavKey::Down, 1, 4), Some(9));
        assert_eq!(list_nav_target(10, 0, ListNavKey::Up, 1, 4), Some(0));
        assert_eq!(list_nav_target(10, 5, ListNavKey::Home, 1, 4), Some(0));
        assert_eq!(list_nav_target(10, 5, ListNavKey::End, 1, 4), Some(9));
        assert_eq!(list_nav_target(10, 5, ListNavKey::PageDown, 1, 4), Some(9));
        assert_eq!(list_nav_target(10, 5, ListNavKey::PageUp, 1, 4), Some(1));
        assert_eq!(list_nav_target(10, 5, ListNavKey::PageDown, 1, 0), Some(6));
        // Left and Right are not list keys.
        assert_eq!(list_nav_target(10, 5, ListNavKey::Left, 1, 4), None);
        assert_eq!(list_nav_target(10, 5, ListNavKey::Right, 1, 4), None);
        assert_eq!(list_nav_target(0, 0, ListNavKey::Down, 1, 4), None);
        assert_eq!(list_nav_target(10, 10, ListNavKey::Down, 1, 4), None);
    }

    #[test]
    fn grid_arrows_walk_by_column_and_clamp() {
        // Ten cells in four columns: rows of 4, 4, 2.
        assert_eq!(list_nav_target(10, 1, ListNavKey::Down, 4, 2), Some(5));
        assert_eq!(list_nav_target(10, 5, ListNavKey::Up, 4, 2), Some(1));
        assert_eq!(list_nav_target(10, 5, ListNavKey::Right, 4, 2), Some(6));
        assert_eq!(list_nav_target(10, 5, ListNavKey::Left, 4, 2), Some(4));
        assert_eq!(list_nav_target(10, 0, ListNavKey::Left, 4, 2), Some(0));
        // Down from the middle row's third column rests on
        // the last cell, the short final row's end.
        assert_eq!(list_nav_target(10, 6, ListNavKey::Down, 4, 2), Some(9));
        assert_eq!(list_nav_target(10, 9, ListNavKey::Right, 4, 2), Some(9));
        // A page is page rows of columns.
        assert_eq!(list_nav_target(40, 0, ListNavKey::PageDown, 4, 2), Some(8));
        assert_eq!(list_nav_target(40, 9, ListNavKey::PageUp, 4, 2), Some(1));
    }

    fn key_event(key: egui::Key) -> Vec<egui::Event> {
        vec![
            egui::Event::ModifiersChanged(egui::Modifiers::NONE),
            egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    }

    /// One frame of the rig: a search field over a list
    /// scope of `rows` plain buttons. Returns the search
    /// field's id and the row ids in paint order.
    fn list_frame(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        rows: usize,
    ) -> (egui::Id, Vec<egui::Id>) {
        let mut search = egui::Id::NULL;
        let mut ids = Vec::new();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ctx| {
            egui::Area::new(egui::Id::unique("list_nav_test_bg"))
                .fixed_pos(egui::pos2(10.0, 10.0))
                .show(ctx, |ui| {
                    let mut query = String::new();
                    search = ui
                        .add(
                            egui::TextEdit::singleline(&mut query)
                                .id(egui::Id::unique("list_nav_search")),
                        )
                        .id;
                    list_nav_begin(ctx, "list_nav_test", Some(search), None, 200.0);
                    for i in 0..rows {
                        let resp = ui.button(format!("Row {i}"));
                        list_nav_register(ui, &resp);
                        ids.push(resp.id);
                    }
                    list_nav_end(ctx, "list_nav_test");
                });
        });
        out.textures_delta.clear();
        (search, ids)
    }

    fn focused(ctx: &egui::Context) -> Option<egui::Id> {
        ctx.memory(|m| m.focused())
    }

    #[test]
    fn list_walk_enters_from_search_clamps_and_jumps() {
        let ctx = egui::Context::default();
        let (search, rows) = list_frame(&ctx, Vec::new(), 4);
        ctx.memory_mut(|m| m.request_focus(search));
        list_frame(&ctx, Vec::new(), 4);
        // Home in the search field stays the caret key.
        list_frame(&ctx, key_event(egui::Key::Home), 4);
        assert_eq!(focused(&ctx), Some(search));
        // ArrowDown enters at the first row and walks,
        // clamping on the last instead of wrapping.
        list_frame(&ctx, key_event(egui::Key::ArrowDown), 4);
        assert_eq!(focused(&ctx), Some(rows[0]));
        list_frame(&ctx, key_event(egui::Key::ArrowDown), 4);
        assert_eq!(focused(&ctx), Some(rows[1]));
        list_frame(&ctx, key_event(egui::Key::End), 4);
        assert_eq!(focused(&ctx), Some(rows[3]));
        list_frame(&ctx, key_event(egui::Key::ArrowDown), 4);
        assert_eq!(focused(&ctx), Some(rows[3]), "Down clamps on the last row");
        list_frame(&ctx, key_event(egui::Key::Home), 4);
        assert_eq!(focused(&ctx), Some(rows[0]));
        list_frame(&ctx, key_event(egui::Key::ArrowUp), 4);
        assert_eq!(focused(&ctx), Some(rows[0]), "Up clamps on the first row");
    }
}

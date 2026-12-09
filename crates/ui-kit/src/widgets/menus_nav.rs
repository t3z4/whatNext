//! Keyboard navigation for the popup menu shells in
//! [`super`]: the row registry, the key answers and the
//! focus return, split out so the row painters and shells
//! stay readable in one file.

/// Keyboard navigation state for one menu shell instance,
/// kept in egui temp data under the shell's nav id: the row
/// ids the last painted frame registered, the widget focus
/// returns to when the menu closes, and whether the menu
/// stood open on the previous frame (the transition the
/// capture and the return hang on).
#[derive(Clone, Default)]
pub(super) struct MenuNavState {
    rows: Vec<egui::Id>,
    return_focus: Option<egui::Id>,
    was_open: bool,
}

/// The stack of menu scopes currently painting, innermost
/// last, each collecting the row ids its content registers.
/// A submenu flyout paints inside its parent menu's content,
/// so rows must land in the innermost scope, not the first
/// one that opened.
#[derive(Clone, Default)]
pub(super) struct MenuNavStack {
    scopes: Vec<(egui::Id, Vec<egui::Id>)>,
}

pub(super) fn menu_nav_stack_id() -> egui::Id {
    egui::Id::unique("menu_nav_stack")
}

/// Registers one painted menu row with the innermost open
/// menu scope, in paint order. Rows painted outside a shell
/// (a sheet that borrows the row style) register nowhere
/// and keep plain Tab order. Disabled rows (the exit
/// animation) never register: they cannot take focus.
pub(super) fn menu_nav_register(ui: &egui::Ui, resp: &egui::Response) {
    if !ui.is_enabled() {
        return;
    }
    ui.ctx().data_mut(|d| {
        let stack = d.get_temp_mut_or_default::<MenuNavStack>(menu_nav_stack_id());
        if let Some((_, rows)) = stack.scopes.last_mut() {
            if !rows.contains(&resp.id) {
                rows.push(resp.id);
            }
        }
    });
}

/// The keys a menu answers while it stands open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MenuNavKey {
    Down,
    Up,
    Right,
    Home,
    End,
    Next,
    Previous,
}

/// Where one navigation key lands in a menu of `len` rows
/// whose focused row is `current` (`None` while focus still
/// stands on the trigger or nowhere). Arrows wrap at both
/// ends, the native menu behaviour; ArrowDown from the
/// trigger enters at the first row and ArrowUp at the last.
/// Home, End and Tab only move a focus already inside the
/// menu: Home in a text field behind a mouse-opened menu
/// stays the field's caret key, and Tab from outside keeps
/// the surface order until the keyboard enters the menu.
pub(super) fn menu_nav_target(
    len: usize,
    current: Option<usize>,
    key: MenuNavKey,
) -> Option<usize> {
    if len == 0 {
        return None;
    }
    match key {
        MenuNavKey::Down => Some(current.map_or(0, |i| (i + 1) % len)),
        MenuNavKey::Up => Some(current.map_or(len - 1, |i| (i + len - 1) % len)),
        MenuNavKey::Right => current.map_or(Some(0), |_| None),
        MenuNavKey::Home => current.map(|_| 0),
        MenuNavKey::End => current.map(|_| len - 1),
        MenuNavKey::Next => current.map(|i| (i + 1) % len),
        MenuNavKey::Previous => current.map(|i| (i + len - 1) % len),
    }
}

/// Opens one menu scope for this frame: on the opening
/// transition it records where focus returns to, it answers
/// the navigation keys against the rows the previous frame
/// registered (the current frame's rows are not painted
/// yet), and it pushes the collecting scope the rows paint
/// into. `anchor` is the trigger widget when the shell has
/// one; arrows enter the menu from the anchor, from inside
/// it, or from no focus, never from a text field the menu
/// merely floats over. `active` is false on exit-animation
/// frames, which paint rows but answer no keys and capture
/// no return target.
pub(super) fn menu_nav_begin(
    ctx: &egui::Context,
    nav_id: egui::Id,
    anchor: Option<egui::Id>,
    active: bool,
) {
    let focused = ctx.memory(|m| m.focused());
    let rows = ctx.data_mut(|d| {
        let state = d.get_temp_mut_or_default::<MenuNavState>(nav_id);
        if active && !state.was_open {
            state.was_open = true;
            state.return_focus = focused.or(anchor);
        }
        state.rows.clone()
    });
    if active && !rows.is_empty() {
        let current = focused.and_then(|id| rows.iter().position(|row| *row == id));
        let may_enter = current.is_some() || focused.is_none() || focused == anchor;
        if may_enter {
            // Peek first and consume only a key that lands
            // somewhere: a key the menu does not answer
            // (ArrowRight on a plain row) keeps its surface
            // meaning instead of dying inside the menu.
            let pressed = ctx.input(|i| {
                [
                    (egui::Modifiers::NONE, egui::Key::ArrowDown, MenuNavKey::Down),
                    (egui::Modifiers::NONE, egui::Key::ArrowUp, MenuNavKey::Up),
                    (egui::Modifiers::NONE, egui::Key::ArrowRight, MenuNavKey::Right),
                    (egui::Modifiers::NONE, egui::Key::Home, MenuNavKey::Home),
                    (egui::Modifiers::NONE, egui::Key::End, MenuNavKey::End),
                    (egui::Modifiers::SHIFT, egui::Key::Tab, MenuNavKey::Previous),
                    (egui::Modifiers::NONE, egui::Key::Tab, MenuNavKey::Next),
                ]
                .into_iter()
                .find(|(modifiers, key, _)| {
                    i.events.iter().any(|event| {
                        matches!(
                            event,
                            egui::Event::Key { key: pressed, pressed: true, modifiers: held, .. }
                                if pressed == key && held.matches_logically(*modifiers)
                        )
                    })
                })
            });
            if let Some((modifiers, key, nav)) = pressed {
                if let Some(target) = menu_nav_target(rows.len(), current, nav) {
                    ctx.input_mut(|i| {
                        i.consume_key(modifiers, key);
                    });
                    // egui read the same key at the start of
                    // the pass as a spatial focus move, which
                    // would override the wrap at the menu's
                    // ends; cancel it and land on the row.
                    ctx.memory_mut(|m| {
                        m.move_focus(egui::FocusDirection::None);
                        m.request_focus(rows[target]);
                    });
                }
            }
        }
    }
    ctx.data_mut(|d| {
        let stack = d.get_temp_mut_or_default::<MenuNavStack>(menu_nav_stack_id());
        stack.scopes.push((nav_id, Vec::new()));
    });
}

/// Closes the scope [`menu_nav_begin`] pushed and keeps its
/// rows as the set the next frame's keys answer against. An
/// empty collection (the exit animation, or content with no
/// menu rows) keeps the previous set, so focus return can
/// still tell whether focus stands inside the menu.
pub(super) fn menu_nav_end(ctx: &egui::Context, nav_id: egui::Id) {
    let collected = ctx.data_mut(|d| {
        let stack = d.get_temp_mut_or_default::<MenuNavStack>(menu_nav_stack_id());
        match stack.scopes.iter().rposition(|(id, _)| *id == nav_id) {
            Some(pos) => stack.scopes.remove(pos).1,
            None => Vec::new(),
        }
    });
    if !collected.is_empty() {
        ctx.data_mut(|d| {
            d.get_temp_mut_or_default::<MenuNavState>(nav_id).rows = collected;
        });
    }
}

/// The menu closed: focus returns to the widget that held
/// it when the menu opened (the trigger, for a keyboard
/// open), but only while focus still stands inside the
/// menu or nowhere. A close caused by clicking another
/// control leaves that control's focus alone.
pub(super) fn menu_nav_close(ctx: &egui::Context, nav_id: egui::Id, anchor: Option<egui::Id>) {
    let focused = ctx.memory(|m| m.focused());
    let restore = ctx.data_mut(|d| {
        let state = d.get_temp_mut_or_default::<MenuNavState>(nav_id);
        if !state.was_open {
            return None;
        }
        state.was_open = false;
        let inside = focused.is_none() || focused.is_some_and(|id| state.rows.contains(&id));
        state.rows.clear();
        if inside {
            state.return_focus.or(anchor)
        } else {
            None
        }
    });
    if let Some(id) = restore {
        ctx.memory_mut(|m| m.request_focus(id));
    }
}

#[cfg(test)]
mod tests {
    use super::super::{menu_item_text, menu_popup, MenuAnchor, MenuDismiss};
    use super::{menu_nav_target, MenuNavKey};

    #[test]
    fn menu_arrows_enter_wrap_and_home_end_stay_inside() {
        // From the trigger, Down enters at the first row and
        // Up at the last; inside, both wrap.
        assert_eq!(menu_nav_target(3, None, MenuNavKey::Down), Some(0));
        assert_eq!(menu_nav_target(3, None, MenuNavKey::Up), Some(2));
        assert_eq!(menu_nav_target(3, Some(2), MenuNavKey::Down), Some(0));
        assert_eq!(menu_nav_target(3, Some(0), MenuNavKey::Up), Some(2));
        assert_eq!(menu_nav_target(3, Some(1), MenuNavKey::Down), Some(2));
        // Home, End and Tab move only a focus already inside.
        assert_eq!(menu_nav_target(3, None, MenuNavKey::Home), None);
        assert_eq!(menu_nav_target(3, None, MenuNavKey::End), None);
        assert_eq!(menu_nav_target(3, None, MenuNavKey::Next), None);
        assert_eq!(menu_nav_target(3, Some(2), MenuNavKey::Home), Some(0));
        assert_eq!(menu_nav_target(3, Some(0), MenuNavKey::End), Some(2));
        assert_eq!(menu_nav_target(3, Some(2), MenuNavKey::Next), Some(0));
        assert_eq!(menu_nav_target(3, Some(0), MenuNavKey::Previous), Some(2));
        assert_eq!(menu_nav_target(0, None, MenuNavKey::Down), None);
    }

    /// One frame of the navigation rig: a trigger button and,
    /// while `open`, a three-row menu under it. Returns the
    /// labels Enter or Space activated this frame.
    fn nav_frame(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        open: bool,
        trigger: &mut Option<egui::Id>,
    ) -> Vec<&'static str> {
        let mut clicked = Vec::new();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ctx| {
            egui::Area::new(egui::Id::unique("menu_nav_test_bg"))
                .fixed_pos(egui::pos2(10.0, 10.0))
                .show(ctx, |ui| {
                    *trigger = Some(ui.button("Trigger").id);
                });
            if open {
                let t = core::theme::Tokens::dark();
                menu_popup(
                    ctx,
                    t,
                    "menu_nav_test_menu",
                    1.0,
                    false,
                    MenuAnchor::At(egui::pos2(10.0, 60.0)),
                    egui::pos2(10.0, 60.0),
                    MenuDismiss::None,
                    |ui| {
                        for label in ["One", "Two", "Three"] {
                            if menu_item_text(ui, t, label).clicked() {
                                clicked.push(label);
                            }
                        }
                    },
                );
            }
        });
        out.textures_delta.clear();
        clicked
    }

    fn key_event(key: egui::Key) -> Vec<egui::Event> {
        key_event_mods(key, egui::Modifiers::NONE)
    }

    fn key_event_mods(key: egui::Key, modifiers: egui::Modifiers) -> Vec<egui::Event> {
        vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers,
            },
        ]
    }

    fn focused(ctx: &egui::Context) -> Option<egui::Id> {
        ctx.memory(|m| m.focused())
    }

    #[test]
    fn menu_keyboard_walk_enters_wraps_activates_and_returns_focus() {
        let ctx = egui::Context::default();
        let mut trigger = None;
        nav_frame(&ctx, Vec::new(), false, &mut trigger);
        let trigger = trigger.expect("the trigger painted");
        ctx.memory_mut(|m| m.request_focus(trigger));
        // The menu opens with focus still on the trigger.
        nav_frame(&ctx, Vec::new(), true, &mut Some(trigger));
        assert_eq!(focused(&ctx), Some(trigger));
        // ArrowDown enters at the first row, then walks and
        // wraps; each landing is a different row until the
        // wrap returns to the first.
        nav_frame(&ctx, key_event(egui::Key::ArrowDown), true, &mut Some(trigger));
        let first = focused(&ctx).expect("a row holds focus");
        assert_ne!(first, trigger);
        nav_frame(&ctx, key_event(egui::Key::ArrowDown), true, &mut Some(trigger));
        let second = focused(&ctx).expect("a row holds focus");
        assert_ne!(second, first);
        nav_frame(&ctx, key_event(egui::Key::ArrowDown), true, &mut Some(trigger));
        let third = focused(&ctx).expect("a row holds focus");
        assert_ne!(third, second);
        assert_ne!(third, first);
        nav_frame(&ctx, key_event(egui::Key::ArrowDown), true, &mut Some(trigger));
        assert_eq!(focused(&ctx), Some(first), "Down wraps to the first row");
        nav_frame(&ctx, key_event(egui::Key::ArrowUp), true, &mut Some(trigger));
        assert_eq!(focused(&ctx), Some(third), "Up wraps to the last row");
        nav_frame(&ctx, key_event(egui::Key::Home), true, &mut Some(trigger));
        assert_eq!(focused(&ctx), Some(first));
        nav_frame(&ctx, key_event(egui::Key::End), true, &mut Some(trigger));
        assert_eq!(focused(&ctx), Some(third));
        // Tab cycles inside the menu instead of leaving it.
        nav_frame(&ctx, key_event(egui::Key::Tab), true, &mut Some(trigger));
        assert_eq!(focused(&ctx), Some(first), "Tab wraps inside the menu");
        nav_frame(
            &ctx,
            key_event_mods(egui::Key::Tab, egui::Modifiers::SHIFT),
            true,
            &mut Some(trigger),
        );
        assert_eq!(focused(&ctx), Some(third), "Shift+Tab wraps inside the menu");
        // Enter activates the focused row.
        let clicked = nav_frame(&ctx, key_event(egui::Key::Enter), true, &mut Some(trigger));
        assert_eq!(clicked, ["Three"], "Enter activates the focused row");
        // Escape dismisses and focus returns to the trigger.
        nav_frame(&ctx, key_event(egui::Key::Escape), true, &mut Some(trigger));
        assert_eq!(focused(&ctx), Some(trigger), "focus returns to the trigger");
    }
}

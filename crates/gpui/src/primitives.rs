//! Floating-surface primitives for the GPUI rewrite: menu, context
//! menu, dialog, combobox, slider, popover, tooltip and toast.
//!
//! Discipline, following GPUI's entity model: every primitive is
//! split into a pure state struct the caller entity owns
//! ([`MenuState`], [`DialogState`], and friends: keyboard logic,
//! highlight movement, expiry, all testable without a window) and
//! a render helper that builds a fresh `Div` tree from that state
//! each frame. Render helpers never own state and never spawn
//! entities; the one callback each takes is a plain function
//! pointer into the caller entity, wired through
//! `Context::listener`, so ownership stays in one place.
//!
//! Metrics and behaviour port the settled egui widgets, not new
//! inventions: menu rows 32 pt (context rows 41 pt, label at
//! 52 pt), menu width clamped 168..=256, dialog radius 32 with
//! 24 pt padding and a 400 pt card class, slider track 4 pt with
//! a 20 pt thumb, tooltip delay 500 ms with a 200 ms grace
//! window, toast TTLs 5 s info / 10 s error / busy never expires
//! (the WA Web snackbar rhythm the egui notice already keeps).
//! Placement is the caller's job: helpers render the surface,
//! the caller anchors it (absolute positioning today,
//! `anchored`/`deferred` when the shell lands) and clamps with
//! [`clamp_origin`].
//!
//! Known approximations, stated plainly: GPUI preset shadows
//! (`shadow_lg`) stand in for the exact two-layer native shadow
//! recorded in `theme::Shadow`; font weights are not applied yet
//! (the WDS medium/semibold steps need the bundled font families
//! registered first); the toast surface wears the popup fill,
//! UNVERIFIED against a native snackbar capture.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    canvas, div, point, prelude::*, px, AnyElement, Bounds, Context, Div, MouseButton, PathBuilder,
    Pixels, ScrollHandle, Stateful,
};

use crate::a11y::{self, A11y, Axis, NumericValue};
use crate::icons::{self, Icon};
use crate::theme::{Color, Theme};

// ----------------------------------------------------------------
// Shared keyboard vocabulary
// ----------------------------------------------------------------

/// The keys every primitive answers, mapped by the caller from
/// GPUI key events so the state logic stays window-free.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavKey {
    /// Arrow up.
    Up,
    /// Arrow down.
    Down,
    /// Arrow left.
    Left,
    /// Arrow right.
    Right,
    /// Home.
    Home,
    /// End.
    End,
    /// Page up.
    PageUp,
    /// Page down.
    PageDown,
    /// Enter or Space: activate the highlighted row.
    Activate,
    /// Escape: dismiss without picking.
    Escape,
    /// Tab: move focus forward (dialog trap, menu cycle).
    Tab,
    /// Shift+Tab: move focus backward.
    BackTab,
    /// A printable character: menu typeahead.
    Char(char),
}

// ----------------------------------------------------------------
// Menu and context menu
// ----------------------------------------------------------------

/// Narrowest a popup menu may be; it hugs its longest label.
pub const MENU_MIN_W: f32 = 168.0;
/// Widest a standard popup menu may be; longer labels truncate.
pub const MENU_MAX_W: f32 = 256.0;
/// Standard menu row height.
pub const MENU_ROW_H: f32 = 32.0;
/// Context menu row height, measured from the native frame.
pub const CONTEXT_ROW_H: f32 = 41.0;
/// Context menu vertical frame padding (9 pt, native frame).
pub const CONTEXT_PAD_Y: f32 = 9.0;

/// One menu row. Build with [`MenuItem::new`] and the builder
/// methods; separators and disabled rows are never highlighted
/// or picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    /// Row label.
    pub label: String,
    /// Optional glyph rendered in the icon gutter. The caller
    /// supplies the WDS glyph string; this module draws no icons
    /// of its own.
    pub icon: Option<String>,
    /// A facade icon for the gutter, painted through the
    /// shared `icons` paths in the row ink. Stands beside
    /// the glyph string form; the facade icon wins when
    /// both stand.
    pub glyph_icon: Option<Icon>,
    /// Right-aligned shortcut hint. Only for shortcuts that
    /// really exist.
    pub hint: Option<String>,
    /// Destructive tail row: danger ink.
    pub danger: bool,
    /// Visible but not pickable.
    pub disabled: bool,
    /// Hairline divider instead of a row.
    pub separator: bool,
    /// Trailing chevron: a flyout opens beside this row.
    pub submenu: bool,
    /// Whether the submenu flyout stands open now, for
    /// the expanded state beside the chevron.
    pub submenu_expanded: bool,
    /// A label color dot in the gutter, the label
    /// checklist row's identity seat.
    pub dot: Option<Color>,
    /// Checkable row state: the label checklist paints
    /// its check at the right edge and carries the
    /// checkbox node instead of a plain menu item.
    pub checked: Option<bool>,
}

impl MenuItem {
    /// A plain pickable row.
    #[must_use]
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            glyph_icon: None,
            hint: None,
            danger: false,
            disabled: false,
            separator: false,
            submenu: false,
            submenu_expanded: false,
            dot: None,
            checked: None,
        }
    }

    /// A destructive row.
    #[must_use]
    pub fn danger(label: impl Into<String>) -> Self {
        Self { danger: true, ..Self::new(label) }
    }

    /// A divider between row groups.
    #[must_use]
    pub fn separator() -> Self {
        Self { separator: true, ..Self::new("") }
    }

    /// This row with an icon-gutter glyph.
    #[must_use]
    pub fn icon(mut self, glyph: impl Into<String>) -> Self {
        self.icon = Some(glyph.into());
        self
    }

    /// This row with a facade icon in the gutter.
    #[must_use]
    pub fn with_icon(mut self, icon: Icon) -> Self {
        self.glyph_icon = Some(icon);
        self
    }

    /// This row with a shortcut hint.
    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// This row disabled.
    #[must_use]
    pub fn disabled(mut self) -> Self {
        self.disabled = true;
        self
    }

    /// This row opening a submenu flyout.
    #[must_use]
    pub fn submenu(mut self) -> Self {
        self.submenu = true;
        self
    }

    /// This submenu row with its flyout standing open.
    #[must_use]
    pub fn submenu_expanded(mut self, expanded: bool) -> Self {
        self.submenu_expanded = expanded;
        self
    }

    /// This row with a label color dot in the gutter.
    #[must_use]
    pub fn with_dot(mut self, dot: Color) -> Self {
        self.dot = Some(dot);
        self
    }

    /// This row as a checkable checklist row.
    #[must_use]
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    /// Whether keyboard navigation may land on this row.
    #[must_use]
    pub fn pickable(&self) -> bool {
        !self.separator && !self.disabled
    }
}

/// What one key did to a menu, so the caller can react (run the
/// picked action, return focus to the trigger) without diffing
/// state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuOutcome {
    /// Nothing changed.
    None,
    /// The highlight moved.
    Highlighted,
    /// A row was picked; the menu is now closed.
    Picked(usize),
    /// Dismissed without picking; the menu is now closed.
    Closed,
}

/// Menu open/highlight state, owned by the caller entity. The
/// item list itself stays with the caller and is passed to each
/// call, so rows can be rebuilt per frame without stale copies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MenuState {
    /// Whether the menu stands open.
    pub open: bool,
    /// Highlighted row index, always pickable when `Some`.
    pub highlighted: Option<usize>,
}

impl MenuState {
    /// A closed menu.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Open with the first pickable row highlighted (keyboard
    /// entry from the trigger).
    pub fn open_first(&mut self, items: &[MenuItem]) {
        self.open = true;
        self.highlighted = items.iter().position(MenuItem::pickable);
    }

    /// Open with the last pickable row highlighted (ArrowUp
    /// entry from the trigger).
    pub fn open_last(&mut self, items: &[MenuItem]) {
        self.open = true;
        self.highlighted = items.iter().rposition(MenuItem::pickable);
    }

    /// Open with nothing highlighted (pointer entry: the hover
    /// wash is the highlight until the keyboard speaks).
    pub fn open_pointer(&mut self) {
        self.open = true;
        self.highlighted = None;
    }

    /// Close and clear the highlight. The caller returns focus
    /// to the trigger; this state holds no focus handle.
    pub fn close(&mut self) {
        self.open = false;
        self.highlighted = None;
    }

    /// Move the highlight by `delta` pickable rows, wrapping at
    /// both ends, skipping separators and disabled rows.
    pub fn move_highlight(&mut self, items: &[MenuItem], delta: i32) {
        let pickable: Vec<usize> = items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.pickable())
            .map(|(index, _)| index)
            .collect();
        if pickable.is_empty() {
            self.highlighted = None;
            return;
        }
        let current = self.highlighted.and_then(|index| pickable.iter().position(|&i| i == index));
        let next = match current {
            Some(position) => {
                let len = pickable.len() as i32;
                ((position as i32 + delta).rem_euclid(len)) as usize
            }
            None if delta < 0 => pickable.len() - 1,
            None => 0,
        };
        self.highlighted = Some(pickable[next]);
    }

    /// Typeahead: highlight the next pickable row whose label
    /// starts with `ch` (case-insensitive), cycling past the
    /// current row so repeated presses walk the matches.
    pub fn typeahead(&mut self, items: &[MenuItem], ch: char) {
        let start = self.highlighted.map_or(0, |index| index + 1);
        let found = (0..items.len()).map(|offset| (start + offset) % items.len()).find(|&index| {
            items[index].pickable()
                && items[index]
                    .label
                    .chars()
                    .next()
                    .is_some_and(|first| first.eq_ignore_ascii_case(&ch))
        });
        if let Some(index) = found {
            self.highlighted = Some(index);
        }
    }

    /// Pick a row by index (pointer click). Returns the index
    /// and closes, or `None` for a separator/disabled row, which
    /// leaves the menu open.
    pub fn pick(&mut self, items: &[MenuItem], index: usize) -> Option<usize> {
        if items.get(index).is_some_and(MenuItem::pickable) {
            self.close();
            Some(index)
        } else {
            None
        }
    }

    /// One keyboard step. Tab and Shift+Tab cycle inside
    /// the menu, the egui `menus_nav` rule; Escape closes;
    /// Activate picks the highlight.
    pub fn handle_key(&mut self, items: &[MenuItem], key: NavKey) -> MenuOutcome {
        if !self.open {
            return MenuOutcome::None;
        }
        match key {
            NavKey::Down => {
                self.move_highlight(items, 1);
                MenuOutcome::Highlighted
            }
            NavKey::Up => {
                self.move_highlight(items, -1);
                MenuOutcome::Highlighted
            }
            NavKey::Home => {
                self.highlighted = items.iter().position(MenuItem::pickable);
                MenuOutcome::Highlighted
            }
            NavKey::End => {
                self.highlighted = items.iter().rposition(MenuItem::pickable);
                MenuOutcome::Highlighted
            }
            NavKey::Activate => match self.highlighted {
                Some(index) => match self.pick(items, index) {
                    Some(picked) => MenuOutcome::Picked(picked),
                    None => MenuOutcome::None,
                },
                None => MenuOutcome::None,
            },
            NavKey::Tab => {
                self.move_highlight(items, 1);
                MenuOutcome::Highlighted
            }
            NavKey::BackTab => {
                self.move_highlight(items, -1);
                MenuOutcome::Highlighted
            }
            NavKey::Escape => {
                self.close();
                MenuOutcome::Closed
            }
            NavKey::Char(ch) => {
                self.typeahead(items, ch);
                MenuOutcome::Highlighted
            }
            NavKey::Left | NavKey::Right | NavKey::PageUp | NavKey::PageDown => MenuOutcome::None,
        }
    }
}

/// A context menu: menu state plus the point it opened at. The
/// caller clamps the origin into the window with
/// [`clamp_origin`] before rendering.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ContextMenuState {
    /// The shared menu state.
    pub menu: MenuState,
    /// Open point, window coordinates.
    pub origin: (f32, f32),
}

impl ContextMenuState {
    /// A closed context menu.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Open at a point (right-click), pointer entry.
    pub fn open_at(&mut self, x: f32, y: f32) {
        self.origin = (x, y);
        self.menu.open_pointer();
    }

    /// Close.
    pub fn close(&mut self) {
        self.menu.close();
    }
}

// ----------------------------------------------------------------
// Dialog
// ----------------------------------------------------------------

/// How a dialog ended. The caller runs the confirmed action;
/// cancel and confirm are the only exits, never a silent close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogOutcome {
    /// Still open.
    None,
    /// The confirming action was chosen.
    Confirmed,
    /// Cancel, Escape or backdrop click.
    Cancelled,
}

/// Centered-dialog state: open flag plus the focus trap. Focus
/// indices run over the dialog's focusable controls in tab
/// order; the caller maps the index to its focus handles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DialogState {
    /// Whether the dialog stands open.
    pub open: bool,
    /// Focused control index inside the trap.
    pub focus_index: usize,
    /// How many controls the trap cycles through.
    pub focus_count: usize,
}

impl DialogState {
    /// A closed dialog trapping `focus_count` controls.
    #[must_use]
    pub fn new(focus_count: usize) -> Self {
        Self { open: false, focus_index: 0, focus_count }
    }

    /// Open with focus on the safe action (index 0, the cancel
    /// side), the native confirmation rule.
    pub fn open(&mut self) {
        self.open = true;
        self.focus_index = 0;
    }

    /// Close without an outcome (the caller already has one).
    pub fn close(&mut self) {
        self.open = false;
    }

    /// A pointer click on one trapped control moves the
    /// trap to it, so the ring, the next Enter and the
    /// next Tab all agree with the control just touched,
    /// the egui focus-follows-click rule. An index the
    /// trap does not hold changes nothing.
    pub fn focus_click(&mut self, index: usize) {
        if self.open && index < self.focus_count {
            self.focus_index = index;
        }
    }

    /// One keyboard step inside the trap: Tab and Shift+Tab
    /// cycle and never leave, Escape cancels.
    pub fn handle_key(&mut self, key: NavKey) -> DialogOutcome {
        if !self.open {
            return DialogOutcome::None;
        }
        match key {
            NavKey::Escape => {
                self.close();
                DialogOutcome::Cancelled
            }
            NavKey::Tab if self.focus_count > 0 => {
                self.focus_index = (self.focus_index + 1) % self.focus_count;
                DialogOutcome::None
            }
            NavKey::BackTab if self.focus_count > 0 => {
                self.focus_index = (self.focus_index + self.focus_count - 1) % self.focus_count;
                DialogOutcome::None
            }
            _ => DialogOutcome::None,
        }
    }

    /// A click on the scrim cancels; a click on the card never
    /// reaches this (the card sits a layer above).
    pub fn backdrop_click(&mut self) -> DialogOutcome {
        if self.open {
            self.close();
            DialogOutcome::Cancelled
        } else {
            DialogOutcome::None
        }
    }

    /// The confirming action was chosen.
    pub fn confirm(&mut self) -> DialogOutcome {
        if self.open {
            self.close();
            DialogOutcome::Confirmed
        } else {
            DialogOutcome::None
        }
    }

    /// The content width for the 400 pt dialog class (352 of
    /// content inside 24 pt padding), yielding on narrow windows
    /// so the card keeps a 16 pt margin from each edge.
    #[must_use]
    pub fn content_width(window_width: f32) -> f32 {
        352.0_f32.min((window_width - 80.0).max(0.0))
    }

    /// The card width that content sits in: the 400 pt class,
    /// yielding to a 16 pt margin on each side of a narrow
    /// window instead of overflowing it.
    #[must_use]
    pub fn card_width(window_width: f32) -> f32 {
        Self::content_width(window_width) + 48.0
    }
}

// ----------------------------------------------------------------
// Combobox
// ----------------------------------------------------------------

/// Combobox state: query text, open flag, highlight over the
/// filtered options. Unlike the menu, arrow movement clamps at
/// both ends instead of wrapping (the country-picker rule the
/// egui shell already ships).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ComboboxState {
    /// Whether the option list stands open.
    pub open: bool,
    /// Filter text.
    pub query: String,
    /// Highlighted position inside the filtered list.
    pub highlighted: usize,
    /// Selected option index in the caller's full list.
    pub selected: Option<usize>,
}

impl ComboboxState {
    /// A closed combobox with no selection.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Indices of the options matching the query
    /// (case-insensitive substring), in caller order.
    #[must_use]
    pub fn filtered(&self, options: &[String]) -> Vec<usize> {
        let query = self.query.to_lowercase();
        options
            .iter()
            .enumerate()
            .filter(|(_, option)| query.is_empty() || option.to_lowercase().contains(&query))
            .map(|(index, _)| index)
            .collect()
    }

    /// Replace the query: the list opens and the highlight
    /// returns to the first match.
    pub fn set_query(&mut self, query: impl Into<String>) {
        self.query = query.into();
        self.open = true;
        self.highlighted = 0;
    }

    /// Move the highlight by `delta`, clamped to the filtered
    /// list: it rests on the first/last match, never wraps.
    pub fn move_highlight(&mut self, options: &[String], delta: i32) {
        let len = self.filtered(options).len();
        if len == 0 {
            self.highlighted = 0;
            return;
        }
        let next = self.highlighted as i32 + delta;
        self.highlighted = next.clamp(0, len as i32 - 1) as usize;
    }

    /// Pick the highlighted option: records the selection,
    /// closes, clears the query, returns the caller's index.
    pub fn pick_highlighted(&mut self, options: &[String]) -> Option<usize> {
        let index = *self.filtered(options).get(self.highlighted)?;
        self.selected = Some(index);
        self.open = false;
        self.query.clear();
        self.highlighted = 0;
        Some(index)
    }

    /// One keyboard step. Returns the picked index on Activate,
    /// `None` otherwise (Escape closes, arrows move or open).
    pub fn handle_key(&mut self, options: &[String], key: NavKey) -> Option<usize> {
        match key {
            NavKey::Down => {
                if self.open {
                    self.move_highlight(options, 1);
                } else {
                    self.open = true;
                }
                None
            }
            NavKey::Up => {
                if self.open {
                    self.move_highlight(options, -1);
                } else {
                    self.open = true;
                }
                None
            }
            NavKey::Activate if self.open => self.pick_highlighted(options),
            NavKey::Escape => {
                self.open = false;
                None
            }
            _ => None,
        }
    }
}

// ----------------------------------------------------------------
// Slider
// ----------------------------------------------------------------

/// Slider state: a snapped value inside a range. Pointer
/// position enters as a fraction of the track, so the geometry
/// stays with the render helper and the logic stays pure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SliderState {
    /// Range low end.
    pub min: f32,
    /// Range high end.
    pub max: f32,
    /// Snap step; `0.0` means continuous.
    pub step: f32,
    /// Current value, always inside the range and on a step.
    pub value: f32,
    /// Whether a drag is in flight.
    pub dragging: bool,
}

impl SliderState {
    /// A slider over `min..=max` resting at `value`, snapped.
    #[must_use]
    pub fn new(min: f32, max: f32, step: f32, value: f32) -> Self {
        let mut state =
            Self { min, max: max.max(min), step: step.max(0.0), value: min, dragging: false };
        state.set_value(value);
        state
    }

    /// Set the value, clamped to the range and snapped to the
    /// step grid anchored at `min`. Non-finite input is ignored:
    /// a broken pointer read must not slam the thumb to an end.
    pub fn set_value(&mut self, value: f32) {
        if !value.is_finite() {
            return;
        }
        let clamped = value.clamp(self.min, self.max);
        self.value = if self.step > 0.0 {
            let snapped = self.min + ((clamped - self.min) / self.step).round() * self.step;
            snapped.clamp(self.min, self.max)
        } else {
            clamped
        };
    }

    /// The value as a fraction of the track, `0.0..=1.0`.
    #[must_use]
    pub fn fraction(&self) -> f32 {
        if self.max <= self.min {
            return 0.0;
        }
        ((self.value - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
    }

    /// Set from a pointer fraction of the track (tap or drag).
    pub fn set_fraction(&mut self, fraction: f32) {
        if fraction.is_finite() {
            self.set_value(self.min + fraction.clamp(0.0, 1.0) * (self.max - self.min));
        }
    }

    /// Step by `count` steps (keyboard arrows); a continuous
    /// slider steps by a hundredth of its range.
    pub fn step_by(&mut self, count: i32) {
        let unit = if self.step > 0.0 { self.step } else { (self.max - self.min) / 100.0 };
        self.set_value(self.value + unit * count as f32);
    }

    /// One keyboard step: arrows step, Home/End jump,
    /// PageUp/PageDown step by ten. Returns whether the value
    /// moved, so the caller only notifies on a real change.
    pub fn handle_key(&mut self, key: NavKey) -> bool {
        let before = self.value;
        match key {
            NavKey::Right | NavKey::Up => self.step_by(1),
            NavKey::Left | NavKey::Down => self.step_by(-1),
            NavKey::PageUp => self.step_by(10),
            NavKey::PageDown => self.step_by(-10),
            NavKey::Home => self.set_value(self.min),
            NavKey::End => self.set_value(self.max),
            _ => {}
        }
        self.value != before
    }
}

// ----------------------------------------------------------------
// Popover, tooltip, toast
// ----------------------------------------------------------------

/// Which side of its anchor a popover hangs from. The caller
/// flips the placement when the preferred side has no room;
/// [`clamp_origin`] is the final guard either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Placement {
    /// Below the anchor, left edges aligned.
    #[default]
    Below,
    /// Above the anchor, left edges aligned.
    Above,
    /// Below the anchor, right edges aligned (kebab menus).
    BelowEnd,
    /// Above the anchor, right edges aligned.
    AboveEnd,
}

/// Popover open state. Content and anchoring stay with the
/// caller; this is the toggle/dismiss logic only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PopoverState {
    /// Whether the popover stands open.
    pub open: bool,
    /// Preferred placement.
    pub placement: Placement,
}

impl PopoverState {
    /// A closed popover with the default placement.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Toggle from the trigger.
    pub fn toggle(&mut self) {
        self.open = !self.open;
    }

    /// Dismiss (Escape or outside click).
    pub fn close(&mut self) {
        self.open = false;
    }

    /// One keyboard step: Escape dismisses, everything else is
    /// the content's business.
    pub fn handle_key(&mut self, key: NavKey) -> bool {
        if self.open && key == NavKey::Escape {
            self.close();
            true
        } else {
            false
        }
    }
}

/// Clamp a floating surface's origin so the whole surface stays
/// inside the viewport with `margin` to spare. A surface larger
/// than the viewport pins to the margin instead of going
/// negative.
#[must_use]
pub fn clamp_origin(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    viewport: (f32, f32),
    margin: f32,
) -> (f32, f32) {
    let clamp_axis = |origin: f32, size: f32, extent: f32| {
        let max = (extent - size - margin).max(margin);
        origin.clamp(margin, max)
    };
    (clamp_axis(x, width, viewport.0), clamp_axis(y, height, viewport.1))
}

/// How long the pointer must rest before a tooltip shows.
pub const TOOLTIP_DELAY: Duration = Duration::from_millis(500);
/// How long a shown tooltip survives crossing to a neighbour.
pub const TOOLTIP_GRACE: Duration = Duration::from_millis(200);

/// Tooltip timing state across neighbouring controls,
/// driven by the caller's clock in milliseconds, porting
/// the egui interaction contract whole: a bubble shows
/// only after the pointer rests still on one control for
/// [`TOOLTIP_DELAY`] (moving within the control restarts
/// the stillness clock, egui's
/// `show_tooltips_only_when_still`), and crossing to a
/// neighbour inside [`TOOLTIP_GRACE`] of the last bubble
/// closing shows the neighbour's bubble at once instead
/// of charging the delay again. GPUI's built-in tooltip
/// carries the delay but no grace across stops, so the
/// rail owns this state and paints the shared bubble
/// itself.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TooltipState {
    pending: Option<(String, u64)>,
    shown: Option<String>,
    grace_until_ms: Option<u64>,
}

impl TooltipState {
    /// No hover, nothing shown, no grace standing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The pointer entered `target`. A bubble already
    /// standing, or one that closed inside the grace
    /// window, hands over at once; otherwise the
    /// stillness clock starts.
    pub fn enter(&mut self, target: &str, now_ms: u64) {
        if self.shown.as_deref() == Some(target) {
            return;
        }
        let in_grace = self.grace_until_ms.is_some_and(|until| now_ms <= until);
        if self.shown.is_some() || in_grace {
            self.shown = Some(target.to_owned());
            self.pending = None;
        } else {
            self.pending = Some((target.to_owned(), now_ms));
        }
        self.grace_until_ms = None;
    }

    /// The pointer moved within `target`: while no bubble
    /// stands for it the stillness clock restarts, so the
    /// bubble waits for the pointer to settle.
    pub fn move_within(&mut self, target: &str, now_ms: u64) {
        if self.shown.as_deref() != Some(target) {
            self.pending = Some((target.to_owned(), now_ms));
        }
    }

    /// The pointer left `target`. A standing bubble
    /// closes and leaves the grace window behind; a
    /// pending one simply never shows.
    pub fn leave(&mut self, target: &str, now_ms: u64) {
        if self.shown.as_deref() == Some(target) {
            self.shown = None;
            self.grace_until_ms = Some(now_ms + TOOLTIP_GRACE.as_millis() as u64);
        }
        if self.pending.as_ref().is_some_and(|(pending, _)| pending == target) {
            self.pending = None;
        }
    }

    /// When the pending bubble comes due, for the caller
    /// to arm its wake; `None` when nothing is pending.
    #[must_use]
    pub fn pending_deadline_ms(&self) -> Option<u64> {
        self.pending.as_ref().map(|(_, since)| since + TOOLTIP_DELAY.as_millis() as u64)
    }

    /// The target whose bubble paints at `now_ms`,
    /// settling a due pending bubble into the shown one.
    pub fn visible_target(&mut self, now_ms: u64) -> Option<&str> {
        if self.shown.is_none()
            && self.pending_deadline_ms().is_some_and(|deadline| now_ms >= deadline)
        {
            self.shown = self.pending.take().map(|(target, _)| target);
        }
        self.shown.as_deref()
    }

    /// Drop every trace: no bubble, no pending clock, no
    /// grace carried into the next surface.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// What a toast is doing, in the egui notice's voice: an
/// ordinary result, work in flight, or a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    /// Ordinary result; dismisses itself after 5 s.
    Info,
    /// Work in flight; never expires, replaced by its result.
    Busy,
    /// Failure; dismisses itself after 10 s.
    Error,
}

impl ToastKind {
    /// Self-dismiss delay, `None` for busy.
    #[must_use]
    pub const fn ttl(self) -> Option<Duration> {
        match self {
            Self::Info => Some(Duration::from_secs(5)),
            Self::Busy => None,
            Self::Error => Some(Duration::from_secs(10)),
        }
    }
}

/// One standing toast. A new toast replaces the old wholesale,
/// so a busy toast never outlives the result that ends it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    /// Voice of the toast.
    pub kind: ToastKind,
    /// The message.
    pub text: String,
    /// The one action label, when the operation genuinely
    /// supports it (the native snackbar's single action).
    pub action_label: Option<String>,
    /// When it was raised, caller clock in milliseconds.
    pub created_ms: u64,
}

impl Toast {
    /// Whether the card carries its own close button:
    /// a busy or error toast stands until dismissed or
    /// replaced, while an info toast dismisses itself
    /// at its TTL and carries none, the egui notice rule.
    #[must_use]
    pub const fn dismissible(&self) -> bool {
        !matches!(self.kind, ToastKind::Info)
    }

    /// Whether the TTL has elapsed by `now_ms`.
    #[must_use]
    pub fn expired_at(&self, now_ms: u64) -> bool {
        self.kind
            .ttl()
            .is_some_and(|ttl| now_ms.saturating_sub(self.created_ms) >= ttl.as_millis() as u64)
    }
}

/// The standing toast, if any. One at a time, centered: the
/// toast discipline the shell already keeps (not every event
/// earns one).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ToastState {
    current: Option<Toast>,
}

impl ToastState {
    /// No toast standing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Raise a toast, replacing whatever stands.
    pub fn push(
        &mut self,
        kind: ToastKind,
        text: impl Into<String>,
        action_label: Option<String>,
        now_ms: u64,
    ) {
        self.current = Some(Toast { kind, text: text.into(), action_label, created_ms: now_ms });
    }

    /// The standing toast.
    #[must_use]
    pub fn current(&self) -> Option<&Toast> {
        self.current.as_ref()
    }

    /// Dismiss now (action taken, or the surface it belonged to
    /// closed).
    pub fn dismiss(&mut self) {
        self.current = None;
    }

    /// Clear a busy toast only: the in-flight marker whose
    /// completion landed without a result of its own. A standing
    /// info/error result is never cleared by this.
    pub fn clear_busy(&mut self) {
        if self.current.as_ref().is_some_and(|t| t.kind == ToastKind::Busy) {
            self.current = None;
        }
    }

    /// Per-frame expiry: clears and returns `true` when the
    /// standing toast just dismissed itself.
    pub fn tick(&mut self, now_ms: u64) -> bool {
        if self.current.as_ref().is_some_and(|t| t.expired_at(now_ms)) {
            self.current = None;
            true
        } else {
            false
        }
    }
}

// ----------------------------------------------------------------
// Accessibility nodes
// ----------------------------------------------------------------
//
// Every interactive primitive stamps its node through these
// constructors, so role, label and state cannot be forgotten
// at a render call site. They are pure data, validated in
// tests without a window.

/// The node for one menu row: highlighted is the active
/// descendant, disabled and submenu state ride along, and a
/// shortcut hint becomes the description.
#[must_use]
pub fn menu_item_node(item: &MenuItem, highlighted: bool) -> A11y {
    if let Some(checked) = item.checked {
        return a11y::checkbox(
            item.label.clone(),
            if checked { a11y::TriState::On } else { a11y::TriState::Off },
        )
        .with_disabled(item.disabled);
    }
    let mut node = a11y::menu_item(item.label.clone(), highlighted).with_disabled(item.disabled);
    if item.submenu {
        node = node.with_expanded(item.submenu_expanded);
    }
    if let Some(hint) = &item.hint {
        node = node.with_description(hint.clone());
    }
    node
}

/// The node for a centered dialog: a destructive confirmation
/// is an alert dialog, anything else a plain modal dialog.
#[must_use]
pub fn dialog_node(title: &str, confirm_danger: bool) -> A11y {
    if confirm_danger {
        a11y::alert_dialog(title.to_owned())
    } else {
        a11y::dialog(title.to_owned())
    }
}

/// The node for the standing toast: failures announce
/// assertively, everything else politely.
#[must_use]
pub fn toast_node(toast: &Toast) -> A11y {
    if toast.kind == ToastKind::Error {
        a11y::alert(toast.text.clone())
    } else {
        a11y::status(toast.text.clone())
    }
}

/// The node for a slider, carrying its full range so the
/// value announces as a proportion.
#[must_use]
pub fn slider_node(state: &SliderState, label: &str) -> A11y {
    a11y::slider(
        label.to_owned(),
        NumericValue {
            value: f64::from(state.value),
            min: f64::from(state.min),
            max: f64::from(state.max),
            step: (state.step > 0.0).then(|| f64::from(state.step)),
        },
        Axis::Horizontal,
    )
}

// ----------------------------------------------------------------
// Render helpers
// ----------------------------------------------------------------

/// Callback into the caller entity when a row is picked. A plain
/// function pointer, so render helpers stay stateless and the
/// entity keeps sole ownership of the resulting mutation.
pub type PickHandler<T> = fn(&mut T, usize, &mut Context<T>);

/// The shared floating surface: popup fill, hairline edge,
/// overlay shadow, panel radius. Menus, popovers, combobox
/// lists and toasts frame through here so they cannot drift
/// into per-surface dialects.
pub fn surface(theme: Theme) -> Div {
    div()
        .bg(theme.colors.popup.gpui())
        .border_1()
        .border_color(theme.colors.hairline.gpui())
        .rounded(px(theme.radius.panel))
        .shadow_lg()
        .text_color(theme.colors.text_primary.gpui())
}

/// One menu row at the measured metrics. Context rows
/// are the native anatomy the egui shell measured: 41 pt
/// row, wash inset 6 pt, 20 pt icon centred 30 pt from
/// the surface edge, label at 52 pt truncating before
/// the submenu chevron (the WDS ChevronRight centred
/// 18 pt from the right edge). The label checklist row
/// is its own egui anatomy: dot centred 18 pt, name at
/// 40 pt truncating before the 16 pt check centred
/// 16 pt from the right edge, wash full width. Standard
/// rows are the egui `menu_item_row`: 32 pt, icon
/// centred 19 pt in the secondary ink, label at 38 pt
/// (16 pt for a text-only row), hint at the right edge.
#[allow(clippy::too_many_arguments)]
fn menu_row<T: 'static>(
    theme: Theme,
    item: &MenuItem,
    index: usize,
    highlighted: bool,
    context: bool,
    id_prefix: &'static str,
    cx: &mut Context<T>,
    on_pick: PickHandler<T>,
    on_hover: Option<PickHandler<T>>,
) -> gpui::Stateful<Div> {
    if item.separator {
        return div()
            .id((id_prefix, index))
            .h(px(theme.spacing.s2 + 1.0))
            .flex()
            .items_center()
            .child(div().w(px(theme.spacing.s4)))
            .child(div().flex_1().h(px(1.0)).bg(theme.colors.hairline.gpui()))
            .child(div().w(px(theme.spacing.s4)));
    }
    let colors = theme.colors;
    let ink = if item.disabled {
        colors.text_faint
    } else if item.danger {
        if context {
            colors.context_menu_danger
        } else {
            colors.danger
        }
    } else {
        colors.text_primary
    };
    let wash = if context { colors.context_menu_hover() } else { colors.menu_hover() };
    // The checklist row is the one carrying a label dot;
    // it keeps the egui label-picker anatomy instead of
    // the context row's.
    let checklist = context && item.dot.is_some();
    let has_gutter = item.dot.is_some() || item.glyph_icon.is_some() || item.icon.is_some();
    // Gutter width and the padding around it, summing to
    // the measured label inset per family: context
    // 6 + 6 + 36 + 4 = 52 (icon centre 30), checklist
    // 36 + 4 = 40 (dot centre 18), standard 38 + 0 = 38
    // (icon centre 19), text-only 16.
    let (margin_x, pad_left, gutter_w, gap) = if checklist {
        (0.0, 0.0, 36.0, 4.0)
    } else if context {
        (6.0, 6.0, 36.0, 4.0)
    } else if has_gutter {
        (0.0, 0.0, 38.0, 0.0)
    } else {
        (0.0, 16.0, 0.0, 0.0)
    };
    let pad_right = if checklist || item.submenu {
        0.0
    } else if context || item.hint.is_some() {
        10.0
    } else {
        16.0
    };
    let row = menu_item_node(item, highlighted).apply(
        div()
            .id((id_prefix, index))
            .h(px(if context { CONTEXT_ROW_H } else { MENU_ROW_H }))
            .mx(px(margin_x))
            .pl(px(pad_left))
            .pr(px(pad_right))
            .flex()
            .items_center()
            .gap(px(gap))
            .rounded(px(theme.radius.micro))
            .text_color(ink.gpui())
            .text_size(px(if context { theme.type_scale.body2 } else { theme.type_scale.caption }))
            .when(highlighted, |row| row.bg(wash.gpui()))
            // A surface reporting hovers washes the row
            // under the pointer at once, the egui menu row
            // rule; the hover report then moves the one
            // keyboard highlight onto the same row, so
            // the two never stand apart.
            .when(item.pickable() && on_hover.is_some(), |row| {
                row.hover(move |style| style.bg(wash.gpui()))
            })
            .when(item.pickable(), |row| row.cursor_pointer()),
    );
    let row = if gutter_w > 0.0 {
        let gutter = div().w(px(gutter_w)).flex_none().flex().justify_center();
        let gutter = match (&item.dot, &item.glyph_icon, &item.icon) {
            (Some(dot), _, _) => gutter.child(
                div()
                    .size(px(24.0))
                    .rounded_full()
                    .bg(colors.context_menu.mix(*dot, 0.22).gpui())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().size(px(12.0)).rounded_full().bg(dot.gpui())),
            ),
            (None, Some(icon), _) => {
                // Standard rows paint the glyph in the
                // secondary ink, the egui menu_item_icon
                // rule; context rows carry the row ink.
                let glyph_ink = if context || item.disabled || item.danger {
                    ink
                } else {
                    colors.text_secondary
                };
                gutter.child(icons::element_resting(*icon, icons::SIZE_MENU, glyph_ink))
            }
            (None, None, Some(glyph)) => gutter.child(glyph.clone()),
            (None, None, None) => gutter,
        };
        row.child(gutter)
    } else {
        row
    };
    // The label truncates inside its budget, never
    // wrapping or painting under the trailing seat.
    let row = row.child(
        div().flex_1().min_w(px(0.0)).overflow_hidden().truncate().child(item.label.clone()),
    );
    let row = match &item.hint {
        Some(hint) => row.child(
            div()
                .flex_none()
                .ml(px(24.0))
                .text_color(colors.text_secondary.gpui())
                .text_size(px(theme.type_scale.caption))
                .child(hint.clone()),
        ),
        None => row,
    };
    // The trailing seats reserve exactly the egui label
    // budget after the label, flex gap counted once:
    // submenu gap 4 + seat margin 2 + seat 24 + row
    // margin 6 = 36 (chevron centre right less 18), and
    // checklist gap 4 + seat margin -4 + seat 32 = 32
    // (check centre right less 16). The seat stays
    // right-anchored; the margin only moves where the
    // label truncates.
    let row =
        if item.submenu {
            row.child(div().w(px(24.0)).ml(px(2.0)).flex_none().flex().justify_center().child(
                icons::element_resting(Icon::ChevronRight, icons::SIZE_ROW, colors.text_faint),
            ))
        } else {
            row
        };
    let row = match item.checked {
        Some(checked) => {
            row.child(div().w(px(32.0)).ml(px(-4.0)).flex_none().flex().justify_center().when(
                checked,
                |seat| {
                    seat.child(icons::element_resting(Icon::Check, icons::SIZE_ROW, colors.accent))
                },
            ))
        }
        None => row,
    };
    if item.pickable() {
        let row = row.on_click(cx.listener(move |this, _event, _window, cx| {
            on_pick(this, index, cx);
        }));
        match on_hover {
            // Hovering a row reports its index, the
            // submenu rule: the Mute row opens its flyout
            // and a sibling row drops it.
            Some(on_hover) => {
                row.on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                    if *hovered {
                        on_hover(this, index, cx);
                    }
                }))
            }
            None => row,
        }
    } else {
        row
    }
}

/// A popup menu surface at the native metrics: 8 pt vertical
/// frame padding, rows edge to edge, width clamped to
/// [`MENU_MIN_W`]..=[`MENU_MAX_W`]. The caller anchors it and
/// owns dismissal (Escape/outside click through [`MenuState`]).
#[allow(clippy::too_many_arguments)]
pub fn menu<T: 'static>(
    theme: Theme,
    state: &MenuState,
    items: &[MenuItem],
    width: f32,
    id_prefix: &'static str,
    label: &str,
    cx: &mut Context<T>,
    on_pick: PickHandler<T>,
) -> Stateful<Div> {
    menu_full(theme, state, items, width, id_prefix, label, cx, on_pick, None)
}

/// [`menu`] reporting row hovers, so the pointer washes
/// its row and the one highlight follows it, the egui
/// popup menu rule.
#[allow(clippy::too_many_arguments)]
pub fn menu_with_hover<T: 'static>(
    theme: Theme,
    state: &MenuState,
    items: &[MenuItem],
    width: f32,
    id_prefix: &'static str,
    label: &str,
    cx: &mut Context<T>,
    on_pick: PickHandler<T>,
    on_hover: PickHandler<T>,
) -> Stateful<Div> {
    menu_full(theme, state, items, width, id_prefix, label, cx, on_pick, Some(on_hover))
}

#[allow(clippy::too_many_arguments)]
fn menu_full<T: 'static>(
    theme: Theme,
    state: &MenuState,
    items: &[MenuItem],
    width: f32,
    id_prefix: &'static str,
    label: &str,
    cx: &mut Context<T>,
    on_pick: PickHandler<T>,
    on_hover: Option<PickHandler<T>>,
) -> Stateful<Div> {
    let rows: Vec<gpui::Stateful<Div>> = items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            menu_row(
                theme,
                item,
                index,
                state.highlighted == Some(index),
                false,
                id_prefix,
                cx,
                on_pick,
                on_hover,
            )
        })
        .collect();
    a11y::menu(label.to_owned())
        .apply(surface(theme).id(id_prefix))
        .w(px(width.clamp(MENU_MIN_W, MENU_MAX_W)))
        .py(px(theme.layout.menu_pad_y))
        .flex()
        .flex_col()
        .children(rows)
}

/// A context menu surface: the measured context fill, 9 pt
/// vertical padding, 41 pt rows. Same state and handler contract
/// as [`menu`].
#[allow(clippy::too_many_arguments)]
pub fn context_menu<T: 'static>(
    theme: Theme,
    state: &ContextMenuState,
    items: &[MenuItem],
    width: f32,
    id_prefix: &'static str,
    label: &str,
    cx: &mut Context<T>,
    on_pick: PickHandler<T>,
) -> Stateful<Div> {
    context_menu_with_header(theme, state, items, width, id_prefix, label, cx, on_pick, None)
}

/// A context menu with a header row standing above its
/// rows inside the same surface: the message menu's
/// quick-reaction strip rides here, so strip and rows
/// share one anchored surface and one dismiss.
#[allow(clippy::too_many_arguments)]
pub fn context_menu_with_header<T: 'static>(
    theme: Theme,
    state: &ContextMenuState,
    items: &[MenuItem],
    width: f32,
    id_prefix: &'static str,
    label: &str,
    cx: &mut Context<T>,
    on_pick: PickHandler<T>,
    header: Option<Div>,
) -> Stateful<Div> {
    context_menu_full(
        theme, state, items, width, 520.0, None, id_prefix, label, cx, on_pick, None, header,
    )
}

/// [`context_menu`] reporting row hovers, for a menu
/// whose submenu flyout opens on hover and drops when
/// the pointer moves to a sibling row.
#[allow(clippy::too_many_arguments)]
pub fn context_menu_with_hover<T: 'static>(
    theme: Theme,
    state: &ContextMenuState,
    items: &[MenuItem],
    width: f32,
    id_prefix: &'static str,
    label: &str,
    cx: &mut Context<T>,
    on_pick: PickHandler<T>,
    on_hover: PickHandler<T>,
) -> Stateful<Div> {
    context_menu_full(
        theme,
        state,
        items,
        width,
        520.0,
        None,
        id_prefix,
        label,
        cx,
        on_pick,
        Some(on_hover),
        None,
    )
}

/// [`context_menu`] capped to the caller's height and
/// tracked by the caller's scroll handle, so keyboard
/// highlight can scroll its row into view: the label
/// checklist, whose cap follows the viewport, the egui
/// label menu rule.
#[allow(clippy::too_many_arguments)]
pub fn context_menu_capped<T: 'static>(
    theme: Theme,
    state: &ContextMenuState,
    items: &[MenuItem],
    width: f32,
    max_height: f32,
    scroll: &ScrollHandle,
    id_prefix: &'static str,
    label: &str,
    cx: &mut Context<T>,
    on_pick: PickHandler<T>,
    on_hover: PickHandler<T>,
    header: Option<Div>,
) -> Stateful<Div> {
    context_menu_full(
        theme,
        state,
        items,
        width,
        max_height,
        Some(scroll),
        id_prefix,
        label,
        cx,
        on_pick,
        Some(on_hover),
        header,
    )
}

#[allow(clippy::too_many_arguments)]
fn context_menu_full<T: 'static>(
    theme: Theme,
    state: &ContextMenuState,
    items: &[MenuItem],
    width: f32,
    max_height: f32,
    scroll: Option<&ScrollHandle>,
    id_prefix: &'static str,
    label: &str,
    cx: &mut Context<T>,
    on_pick: PickHandler<T>,
    on_hover: Option<PickHandler<T>>,
    header: Option<Div>,
) -> Stateful<Div> {
    let rows: Vec<gpui::Stateful<Div>> = items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            menu_row(
                theme,
                item,
                index,
                state.menu.highlighted == Some(index),
                true,
                id_prefix,
                cx,
                on_pick,
                on_hover,
            )
        })
        .collect();
    a11y::menu(label.to_owned())
        .apply(div().id(id_prefix))
        .w(px(width.clamp(MENU_MIN_W, MENU_MAX_W)))
        // A long checklist scrolls inside the capped
        // surface instead of running off the window foot,
        // the egui label menu rule.
        .max_h(px(max_height))
        .overflow_y_scroll()
        .when_some(scroll, |menu, scroll| menu.track_scroll(scroll))
        .py(px(CONTEXT_PAD_Y))
        .flex()
        .flex_col()
        .bg(theme.colors.context_menu.gpui())
        .border_1()
        .border_color(theme.colors.hairline.gpui())
        .rounded(px(theme.radius.panel))
        .shadow_lg()
        .text_color(theme.colors.text_primary.gpui())
        .when_some(header, |menu, header| menu.child(header))
        .children(rows)
}

/// The dialog action row's two exits, reported to the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogAction {
    /// The quiet safe action, first.
    Cancel,
    /// The confirming action, last.
    Confirm,
    /// The dialog's checkbox row flipped; the dialog
    /// stays open and the caller owns the standing value.
    ToggleCheckbox,
}

/// A centered dialog over the tinted WDS scrim: radius 32,
/// 24 pt padding, 20 pt title, 15 pt body, the quiet
/// Cancel at the left and the confirming action at the
/// right in the accent (danger only when the action
/// itself is destructive), the egui modal anatomy. A
/// backdrop click cancels; the trapped focus index
/// paints its ring on the control Enter will run, so
/// the trap is never invisible. Fills its parent; the
/// caller renders it as the top layer and feeds Escape
/// through [`DialogState`].
#[allow(clippy::too_many_arguments)]
pub fn dialog<T: 'static>(
    theme: Theme,
    title: &str,
    body: &str,
    cancel_label: &str,
    confirm_label: &str,
    confirm_danger: bool,
    cx: &mut Context<T>,
    on_action: fn(&mut T, DialogAction, &mut Context<T>),
) -> Stateful<Div> {
    dialog_with_checkbox(
        theme,
        title,
        body,
        None,
        cancel_label,
        confirm_label,
        confirm_danger,
        0,
        cx,
        on_action,
    )
}

/// [`dialog`] with one checkbox row between body and
/// actions, the clear-chat dialog's keep-starred choice:
/// a themed box and label, flipped through
/// [`DialogAction::ToggleCheckbox`] without closing. An
/// empty body paints no body row, the native dialog's
/// title-alone form.
#[allow(clippy::too_many_arguments)]
pub fn dialog_with_checkbox<T: 'static>(
    theme: Theme,
    title: &str,
    body: &str,
    checkbox: Option<(&str, bool)>,
    cancel_label: &str,
    confirm_label: &str,
    confirm_danger: bool,
    focus_index: usize,
    cx: &mut Context<T>,
    on_action: fn(&mut T, DialogAction, &mut Context<T>),
) -> Stateful<Div> {
    // Trap order: Cancel, the checkbox when it stands,
    // Confirm. The ring marks the trapped control.
    let confirm_focus = if checkbox.is_some() { 2 } else { 1 };
    let colors = theme.colors;
    let confirm_bg = if confirm_danger { colors.danger } else { colors.accent };
    let confirm_ink = if confirm_danger { colors.on_danger } else { colors.on_accent };
    let card = dialog_node(title, confirm_danger)
        .apply(
            div()
                .id("dialog-card")
                .w_full()
                .max_w(px(400.0))
                .p(px(theme.layout.dialog_padding))
                .flex()
                .flex_col()
                .gap(px(theme.spacing.s3))
                .bg(colors.popup.gpui())
                .border_1()
                .border_color(colors.hairline.gpui())
                .rounded(px(theme.radius.dialog))
                .shadow_lg()
                .child(
                    div()
                        .text_color(colors.text_primary.gpui())
                        .text_size(px(theme.type_scale.dialog_title))
                        .child(title.to_string()),
                )
                .when(!body.is_empty(), |card| {
                    card.child(
                        div()
                            .text_color(colors.text_secondary.gpui())
                            .text_size(px(theme.type_scale.dialog_body))
                            .child(body.to_string()),
                    )
                })
                .when_some(checkbox, |card, (label, checked)| {
                    let label = label.to_owned();
                    card.child(
                        a11y::checkbox(
                            label.clone(),
                            if checked { a11y::TriState::On } else { a11y::TriState::Off },
                        )
                        .apply(
                            div()
                                .id("dialog-checkbox")
                                .flex()
                                .items_center()
                                .gap(px(theme.spacing.s2_5))
                                .px(px(theme.spacing.s2))
                                .py(px(theme.spacing.s1_5))
                                .rounded(px(theme.radius.small))
                                .border_2()
                                .border_color(
                                    if focus_index == 1 { colors.accent } else { colors.popup }
                                        .gpui(),
                                )
                                .cursor_pointer()
                                .child(
                                    div()
                                        .size(px(20.0))
                                        .flex_none()
                                        .rounded(px(theme.radius.micro))
                                        .border_1()
                                        .border_color(
                                            if checked { colors.accent } else { colors.text_faint }
                                                .gpui(),
                                        )
                                        .when(checked, |box_| box_.bg(colors.accent.gpui()))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .when(checked, |box_| {
                                            box_.child(icons::element_resting(
                                                Icon::Check,
                                                14.0,
                                                colors.on_accent,
                                            ))
                                        }),
                                )
                                .child(
                                    div()
                                        .text_color(colors.text_primary.gpui())
                                        .text_size(px(theme.type_scale.dialog_body))
                                        .child(label),
                                ),
                        )
                        .on_click(cx.listener(
                            move |this, _event, _window, cx| {
                                on_action(this, DialogAction::ToggleCheckbox, cx);
                            },
                        )),
                    )
                })
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .gap(px(theme.spacing.s2))
                        .pt(px(theme.spacing.s3))
                        .child(
                            a11y::button(cancel_label.to_owned()).apply(
                                div()
                                    .id("dialog-cancel")
                                    .px(px(theme.spacing.s4))
                                    .py(px(theme.spacing.s2))
                                    .rounded(px(theme.radius.button_medium))
                                    .border_2()
                                    .border_color(
                                        if focus_index == 0 {
                                            colors.accent
                                        } else {
                                            colors.hairline
                                        }
                                        .gpui(),
                                    )
                                    .text_color(colors.text_primary.gpui())
                                    .text_size(px(theme.type_scale.body2))
                                    .cursor_pointer()
                                    .child(cancel_label.to_string())
                                    .on_click(cx.listener(move |this, _event, _window, cx| {
                                        on_action(this, DialogAction::Cancel, cx);
                                    })),
                            ),
                        )
                        .child(
                            a11y::default_button(confirm_label.to_owned()).apply(
                                div()
                                    .id("dialog-confirm")
                                    .px(px(theme.spacing.s4))
                                    .py(px(theme.spacing.s2))
                                    .rounded(px(theme.radius.button_medium))
                                    .border_2()
                                    .border_color(
                                        if focus_index == confirm_focus {
                                            colors.accent
                                        } else {
                                            confirm_bg
                                        }
                                        .gpui(),
                                    )
                                    .bg(confirm_bg.gpui())
                                    .text_color(confirm_ink.gpui())
                                    .text_size(px(theme.type_scale.body2))
                                    .cursor_pointer()
                                    .child(confirm_label.to_string())
                                    .on_click(cx.listener(move |this, _event, _window, cx| {
                                        on_action(this, DialogAction::Confirm, cx);
                                    })),
                            ),
                        ),
                ),
        )
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(|_this, _event, _window, cx| cx.stop_propagation()),
        );
    div()
        .id("dialog-backdrop")
        .size_full()
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .justify_center()
        .bg(colors.modal_backdrop.gpui())
        .child(card)
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(move |this, _event, _window, cx| {
                on_action(this, DialogAction::Cancel, cx);
            }),
        )
}

/// A combobox: the trigger row (selected label or placeholder,
/// chevron) and, while open, the filtered option list under it
/// in flow. The caller anchors the list as a popover when the
/// surface needs to escape its parent; the state and handler
/// contract stay the same.
#[allow(clippy::too_many_arguments)]
pub fn combobox<T: 'static>(
    theme: Theme,
    state: &ComboboxState,
    options: &[String],
    placeholder: &str,
    width: f32,
    id_prefix: &'static str,
    cx: &mut Context<T>,
    on_pick: PickHandler<T>,
) -> Div {
    let colors = theme.colors;
    let trigger_label = if !state.query.is_empty() {
        state.query.clone()
    } else {
        state
            .selected
            .and_then(|index| options.get(index).cloned())
            .unwrap_or_else(|| placeholder.to_string())
    };
    let trigger = a11y::disclosure_button(trigger_label.clone(), state.open).apply(
        div()
            .id((id_prefix, usize::MAX))
            .h(px(theme.layout.search_pill))
            .px(px(theme.spacing.s4))
            .flex()
            .items_center()
            .justify_between()
            .rounded(px(theme.radius.small))
            .bg(colors.bg_search.gpui())
            .text_color(colors.text_primary.gpui())
            .text_size(px(theme.type_scale.body2))
            .child(trigger_label)
            .child(div().text_color(colors.text_faint.gpui()).child(if state.open {
                "\u{2303}"
            } else {
                "\u{2304}"
            })),
    );
    let mut root = div().w(px(width)).flex().flex_col().child(trigger);
    if state.open {
        let filtered = state.filtered(options);
        let rows: Vec<gpui::Stateful<Div>> = filtered
            .iter()
            .enumerate()
            .map(|(position, &index)| {
                let selected = state.selected == Some(index);
                a11y::list_box_option(
                    options[index].clone(),
                    selected,
                    state.highlighted == position,
                    position + 1,
                    filtered.len(),
                )
                .apply(
                    div()
                        .id((id_prefix, index))
                        .h(px(MENU_ROW_H))
                        .px(px(theme.spacing.s4))
                        .flex()
                        .items_center()
                        .gap(px(theme.spacing.s3))
                        .rounded(px(theme.radius.micro))
                        .text_color(colors.text_primary.gpui())
                        .text_size(px(theme.type_scale.body2))
                        .cursor_pointer()
                        .when(state.highlighted == position, |row| {
                            row.bg(colors.menu_hover().gpui())
                        })
                        .child(div().flex_1().child(options[index].clone()))
                        .when(selected, |row| {
                            row.child(div().text_color(colors.accent.gpui()).child("\u{2713}"))
                        })
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            on_pick(this, index, cx);
                        })),
                )
            })
            .collect();
        root = root
            .child(surface(theme).py(px(theme.layout.menu_pad_y)).flex().flex_col().children(rows));
    }
    root
}

/// The pointer's fraction of a slider track: the
/// track runs from the thumb radius inset to the same
/// inset at the far end, so the thumb centre lands
/// under the pointer at both ends. Non-finite or
/// degenerate geometry rests at the low end.
#[must_use]
pub fn slider_fraction(pointer_x: f32, origin_x: f32, width: f32) -> f32 {
    let track = width - 20.0;
    if !pointer_x.is_finite() || !origin_x.is_finite() || track <= 0.0 {
        return 0.0;
    }
    ((pointer_x - origin_x - 10.0) / track).clamp(0.0, 1.0)
}

/// A slider in the native anatomy: a 4 pt rounded track filled
/// in the accent up to a 20 pt thumb with a panel-colored ring.
/// A press on the track and a drag along it report the
/// pointer fraction through `on_fraction` (the voice
/// scrubber's painted-bounds rule, so the thumb lands
/// where the pointer stands); keyboard steps stay the
/// caller's, through [`SliderState::handle_key`] or step
/// controls beside it. The container stamps
/// [`slider_node`] under `id`, so the value announces
/// with its range.
#[allow(clippy::too_many_arguments)]
pub fn slider<T: 'static, F>(
    theme: Theme,
    state: &SliderState,
    width: f32,
    id: &'static str,
    label: &str,
    cx: &mut Context<T>,
    on_fraction: F,
) -> Stateful<Div>
where
    F: Fn(&mut T, f32, &mut Context<T>) + Clone + 'static,
{
    let colors = theme.colors;
    let track_width = (width - 20.0).max(0.0);
    let filled = track_width * state.fraction();
    let bounds: Rc<RefCell<Option<Bounds<Pixels>>>> = Rc::new(RefCell::new(None));
    let painted_bounds = Rc::clone(&bounds);
    let press_bounds = Rc::clone(&bounds);
    let drag_bounds = Rc::clone(&bounds);
    let drag_fraction = on_fraction.clone();
    slider_node(state, label)
        .apply(div().id(id))
        .w(px(width))
        .h(px(28.0))
        .relative()
        .flex()
        .items_center()
        .cursor_pointer()
        .child(
            div()
                .absolute()
                .left(px(10.0))
                .w(px(track_width))
                .h(px(4.0))
                .rounded(px(theme.radius.hairline))
                .bg(colors.bg_search.gpui()),
        )
        .child(
            div()
                .absolute()
                .left(px(10.0))
                .w(px(filled))
                .h(px(4.0))
                .rounded(px(theme.radius.hairline))
                .bg(colors.accent.gpui()),
        )
        .child(
            div()
                .absolute()
                .left(px(filled))
                .size(px(20.0))
                .rounded_full()
                .bg(colors.accent.gpui())
                .border_1()
                .border_color(colors.bg_panel.gpui()),
        )
        .child(
            canvas(
                |_bounds, _window, _cx| {},
                move |painted, _state, _window, _cx| {
                    *painted_bounds.borrow_mut() = Some(painted);
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &gpui::MouseDownEvent, _window, cx| {
                let Some(painted) = *press_bounds.borrow() else { return };
                cx.stop_propagation();
                on_fraction(
                    this,
                    slider_fraction(
                        f32::from(event.position.x),
                        f32::from(painted.origin.x),
                        f32::from(painted.size.width),
                    ),
                    cx,
                );
            }),
        )
        .on_mouse_move(cx.listener(move |this, event: &gpui::MouseMoveEvent, _window, cx| {
            if event.pressed_button != Some(MouseButton::Left) {
                return;
            }
            let Some(painted) = *drag_bounds.borrow() else { return };
            drag_fraction(
                this,
                slider_fraction(
                    f32::from(event.position.x),
                    f32::from(painted.origin.x),
                    f32::from(painted.size.width),
                ),
                cx,
            );
        }))
}

/// A padded popover surface around caller content: the shared
/// frame at the WDS popover padding. Row menus keep [`menu`],
/// whose rows carry their own insets.
pub fn popover(theme: Theme, content: Div) -> Div {
    surface(theme).p(px(theme.layout.popover_padding)).child(content)
}

/// A tooltip bubble: caption text on the popup surface at the
/// small radius, hairline edge like every floating surface.
pub fn tooltip(theme: Theme, text: &str) -> Div {
    div()
        .px(px(theme.spacing.s3))
        .py(px(theme.spacing.s2))
        .rounded(px(theme.radius.small))
        .bg(theme.colors.popup.gpui())
        .border_1()
        .border_color(theme.colors.hairline.gpui())
        .shadow_lg()
        .text_color(theme.colors.text_primary.gpui())
        .text_size(px(theme.type_scale.caption))
        .whitespace_nowrap()
        .child(text.to_string())
}

/// The shared spinner's turn period, the egui motion
/// token: one full turn in 0.9 s.
pub const SPINNER_PERIOD: Duration = Duration::from_millis(900);
/// The spinner's repaint cadence while it stands: a 50 ms
/// wake keeps the arc turning smoothly at a fifth of the
/// frame cost of an immediate repaint, the egui rule.
pub const SPINNER_REPAINT: Duration = Duration::from_millis(50);

/// The spinner arc's start angle at `now_ms`: the egui
/// clock turn, resting at zero with animation off so the
/// arc stands still and asks for no repaint.
#[must_use]
pub fn spinner_angle(now_ms: u64, animated: bool) -> f32 {
    if animated {
        (now_ms % SPINNER_PERIOD.as_millis() as u64) as f32 / SPINNER_PERIOD.as_millis() as f32
            * std::f32::consts::TAU
    } else {
        0.0
    }
}

/// The spinner arc's points inside a `size` box, the egui
/// construction whole: radius `size / 2 - 1.5`, a
/// three-quarter sweep in 24 steps from `start`.
#[must_use]
pub fn spinner_arc(size: f32, start: f32) -> Vec<(f32, f32)> {
    let center = size / 2.0;
    let radius = (size / 2.0 - 1.5).max(1.0);
    (0..=24)
        .map(|step| {
            let angle = start + (step as f32 / 24.0) * std::f32::consts::TAU * 0.75;
            (center + radius * angle.cos(), center + radius * angle.sin())
        })
        .collect()
}

/// The one spinner, sized by the caller: the egui
/// hand-drawn arc (2 pt stroke, three-quarter sweep,
/// 0.9 s turn) painted through a canvas, never a stock
/// widget repainting at display rate. The caller owns
/// the clock and the [`SPINNER_REPAINT`] wake while it
/// stands; with animation off the arc rests.
#[must_use]
pub fn spinner(color: Color, size: f32, now_ms: u64, animated: bool) -> AnyElement {
    let points = spinner_arc(size, spinner_angle(now_ms, animated));
    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, _state, window, _cx| {
            let mut builder = PathBuilder::stroke(px(2.0));
            for (index, (x, y)) in points.iter().enumerate() {
                let at = point(bounds.origin.x + px(*x), bounds.origin.y + px(*y));
                if index == 0 {
                    builder.move_to(at);
                } else {
                    builder.line_to(at);
                }
            }
            if let Ok(path) = builder.build() {
                window.paint_path(path, color.gpui());
            }
        },
    )
    .size(px(size))
    .flex_none()
    .into_any_element()
}

/// What one toast paint needs from its caller beyond
/// the card itself: the close button's label, the shell
/// focus stop standing on the action or the close (its
/// ring paints here so Tab never lands unseen), and the
/// clock the busy spinner's angle reads, resting while
/// animation is off, the egui motion gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToastPaint<'a> {
    /// The close button's accessible label.
    pub close_label: &'a str,
    /// The focused shell stop, when it is the toast's.
    pub focused_stop: Option<&'a str>,
    /// Caller clock in milliseconds.
    pub now_ms: u64,
    /// Whether animation stands.
    pub animated: bool,
}

/// The standing toast, centered in a full-width bar the caller
/// anchors to the bottom of the window. The message reads in
/// the primary ink in every voice, an error marked by its
/// danger info glyph alone and busy by the shared
/// spinner in its 20 pt slot, the egui notice anatomy. The single action rides at the
/// trailing edge when present, and a dismissible toast (busy
/// or error) carries its close button beside it; an info
/// toast carries none and dismisses itself.
pub fn toast<T: 'static>(
    theme: Theme,
    toast: &Toast,
    paint: ToastPaint<'_>,
    cx: &mut Context<T>,
    on_action: fn(&mut T, &mut Context<T>),
    on_close: fn(&mut T, &mut Context<T>),
) -> Div {
    let colors = theme.colors;
    let mut card = toast_node(toast)
        .apply(surface(theme).id("toast"))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s3))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .text_size(px(theme.type_scale.body2));
    match toast.kind {
        ToastKind::Busy => {
            card = card.child(
                div()
                    .size(px(20.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(spinner(colors.text_primary, 16.0, paint.now_ms, paint.animated)),
            );
        }
        ToastKind::Error => {
            card = card.child(icons::element(Icon::Info, 20.0, colors.danger, false));
        }
        ToastKind::Info => {}
    }
    card = card.child(div().text_color(colors.text_primary.gpui()).child(toast.text.clone()));
    if let Some(action) = &toast.action_label {
        card = card.child(
            a11y::button(action.clone())
                .with_accessibility_id("toast-action")
                .apply(div().id("toast-action"))
                .px(px(theme.spacing.s2))
                .py(px(theme.spacing.s1))
                .rounded(px(theme.radius.small))
                .text_color(colors.accent.gpui())
                .cursor_pointer()
                .when(paint.focused_stop == Some("toast-action"), |button| {
                    button.border_2().border_color(colors.focus_ring.gpui())
                })
                .child(action.clone())
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, cx);
                })),
        );
    }
    if toast.dismissible() {
        card = card.child(
            a11y::button(paint.close_label.to_owned())
                .with_accessibility_id("toast-close")
                .apply(div().id("toast-close"))
                .size(px(28.0))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |style| style.bg(colors.bg_panel_alt.gpui()))
                .when(paint.focused_stop == Some("toast-close"), |button| {
                    button.border_2().border_color(colors.focus_ring.gpui())
                })
                .child(icons::element(Icon::X, 18.0, colors.text_secondary, false))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_close(this, cx);
                })),
        );
    }
    div().w_full().flex().justify_center().pb(px(theme.spacing.s5)).child(card)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> Vec<MenuItem> {
        vec![
            MenuItem::new("Contact info"),
            MenuItem::separator(),
            MenuItem::new("Mute notifications").disabled(),
            MenuItem::new("Clear chat"),
            MenuItem::danger("Delete chat"),
        ]
    }

    #[test]
    fn menu_navigation_skips_and_wraps() {
        let items = items();
        let mut menu = MenuState::new();
        menu.open_first(&items);
        assert_eq!(menu.highlighted, Some(0));
        menu.handle_key(&items, NavKey::Down);
        assert_eq!(menu.highlighted, Some(3), "separator and disabled skipped");
        menu.handle_key(&items, NavKey::Down);
        assert_eq!(menu.highlighted, Some(4));
        menu.handle_key(&items, NavKey::Down);
        assert_eq!(menu.highlighted, Some(0), "wraps to the top");
        menu.handle_key(&items, NavKey::Up);
        assert_eq!(menu.highlighted, Some(4), "wraps to the bottom");
        assert_eq!(menu.handle_key(&items, NavKey::Tab), MenuOutcome::Highlighted);
        assert_eq!(menu.highlighted, Some(0), "Tab cycles inside the menu");
        assert_eq!(menu.handle_key(&items, NavKey::BackTab), MenuOutcome::Highlighted);
        assert_eq!(menu.highlighted, Some(4), "Shift+Tab cycles back");
        assert!(menu.open, "Tab never closes the menu");
        menu.handle_key(&items, NavKey::End);
        assert_eq!(menu.handle_key(&items, NavKey::Activate), MenuOutcome::Picked(4));
        assert!(!menu.open);
    }

    #[test]
    fn menu_typeahead_cycles_matches() {
        let items = vec![MenuItem::new("Archive"), MenuItem::new("Audio call")];
        let mut menu = MenuState::new();
        menu.open_pointer();
        menu.handle_key(&items, NavKey::Char('a'));
        assert_eq!(menu.highlighted, Some(0));
        menu.handle_key(&items, NavKey::Char('a'));
        assert_eq!(menu.highlighted, Some(1));
        assert_eq!(menu.handle_key(&items, NavKey::Escape), MenuOutcome::Closed);
    }

    #[test]
    fn dialog_trap_cycles_and_escape_cancels() {
        let mut dialog = DialogState::new(2);
        dialog.open();
        dialog.handle_key(NavKey::Tab);
        assert_eq!(dialog.focus_index, 1);
        dialog.handle_key(NavKey::Tab);
        assert_eq!(dialog.focus_index, 0, "trap never leaves");
        dialog.handle_key(NavKey::BackTab);
        assert_eq!(dialog.focus_index, 1);
        // A click on a trapped control moves the trap:
        // Tab then steps from the clicked stop, and an
        // index outside the trap is ignored.
        let mut dialog = DialogState::new(3);
        dialog.open();
        dialog.focus_click(1);
        assert_eq!(dialog.focus_index, 1);
        dialog.handle_key(NavKey::Tab);
        assert_eq!(dialog.focus_index, 2);
        dialog.focus_click(3);
        assert_eq!(dialog.focus_index, 2);
        dialog.close();
        dialog.focus_click(0);
        assert_eq!(dialog.focus_index, 2, "a closed dialog takes no focus");
        let mut dialog = DialogState::new(2);
        dialog.open();
        dialog.handle_key(NavKey::BackTab);
        assert_eq!(dialog.handle_key(NavKey::Escape), DialogOutcome::Cancelled);
        assert_eq!(DialogState::content_width(1440.0), 352.0);
        assert_eq!(DialogState::content_width(320.0), 240.0);
    }

    #[test]
    fn combobox_filters_clamps_and_picks() {
        let options: Vec<String> =
            ["Brazil", "Brunei", "Canada"].iter().map(ToString::to_string).collect();
        let mut combo = ComboboxState::new();
        combo.set_query("br");
        assert_eq!(combo.filtered(&options), vec![0, 1]);
        combo.move_highlight(&options, 5);
        assert_eq!(combo.highlighted, 1, "rests on the last match");
        combo.move_highlight(&options, -5);
        assert_eq!(combo.highlighted, 0, "rests on the first match");
        combo.move_highlight(&options, 1);
        assert_eq!(combo.handle_key(&options, NavKey::Activate), Some(1));
        assert_eq!(combo.selected, Some(1));
        assert!(!combo.open);
    }

    #[test]
    fn slider_snaps_clamps_and_steps() {
        let mut slider = SliderState::new(0.25, 2.0, 0.05, 1.0);
        slider.set_fraction(0.5);
        assert!((slider.value - 1.15).abs() < 0.001, "snapped: {}", slider.value);
        slider.set_value(f32::NAN);
        assert!((slider.value - 1.15).abs() < 0.001, "non-finite ignored");
        assert!(slider.handle_key(NavKey::End));
        assert_eq!(slider.value, 2.0);
        assert!(!slider.handle_key(NavKey::Right), "clamped at the end");
        assert_eq!(slider.fraction(), 1.0);
        // The drag geometry: thumb centres at the track
        // ends, the midpoint between them, and a pointer
        // past either end clamps instead of wrapping.
        assert_eq!(slider_fraction(110.0, 100.0, 220.0), 0.0);
        assert_eq!(slider_fraction(210.0, 100.0, 220.0), 0.5);
        assert_eq!(slider_fraction(310.0, 100.0, 220.0), 1.0);
        assert_eq!(slider_fraction(0.0, 100.0, 220.0), 0.0);
        assert_eq!(slider_fraction(999.0, 100.0, 220.0), 1.0);
        assert_eq!(slider_fraction(f32::NAN, 100.0, 220.0), 0.0);
        assert_eq!(slider_fraction(110.0, 100.0, 20.0), 0.0);
    }

    #[test]
    fn popover_clamp_keeps_the_surface_on_screen() {
        assert_eq!(clamp_origin(900.0, 700.0, 256.0, 200.0, (1000.0, 800.0), 8.0), (736.0, 592.0));
        assert_eq!(clamp_origin(-50.0, -50.0, 256.0, 200.0, (1000.0, 800.0), 8.0), (8.0, 8.0));
    }

    #[test]
    fn tooltip_waits_for_stillness_then_graces() {
        let mut tip = TooltipState::new();
        tip.enter("nav-chats", 0);
        tip.move_within("nav-chats", 300);
        assert_eq!(tip.visible_target(799), None, "moving restarts the stillness clock");
        assert_eq!(tip.visible_target(800), Some("nav-chats"));
        // Crossing to the neighbour inside the grace
        // window shows its bubble at once, no second delay.
        tip.leave("nav-chats", 900);
        assert_eq!(tip.visible_target(900), None, "the bubble closes on leave");
        tip.enter("nav-calls", 1_100);
        assert_eq!(tip.visible_target(1_100), Some("nav-calls"), "grace hands over at once");
        // Past the grace window the delay charges again.
        tip.leave("nav-calls", 1_200);
        tip.enter("nav-updates", 1_401);
        assert_eq!(tip.visible_target(1_900), None, "grace elapsed, delay stands");
        assert_eq!(tip.visible_target(1_901), Some("nav-updates"));
        // A direct cross with the bubble standing switches
        // without waiting for the leave to land first.
        tip.enter("nav-channels", 1_950);
        assert_eq!(tip.visible_target(1_950), Some("nav-channels"));
        tip.clear();
        assert_eq!(tip.visible_target(2_000), None);
        tip.enter("nav-chats", 2_000);
        assert_eq!(tip.visible_target(2_499), None, "clear drops the grace too");
    }

    #[test]
    fn spinner_arc_turns_on_the_egui_clock() {
        assert_eq!(spinner_angle(0, true), 0.0);
        assert!((spinner_angle(225, true) - std::f32::consts::FRAC_PI_2).abs() < 0.001);
        assert_eq!(spinner_angle(900, true), 0.0, "one turn per period");
        assert_eq!(spinner_angle(225, false), 0.0, "animation off rests the arc");
        let arc = spinner_arc(16.0, 0.0);
        assert_eq!(arc.len(), 25);
        assert!((arc[0].0 - 14.5).abs() < 0.001 && (arc[0].1 - 8.0).abs() < 0.001);
        // The three-quarter sweep ends a quarter turn short
        // of closing, at the top of the 16 pt box.
        let end = arc[24];
        assert!((end.0 - 8.0).abs() < 0.001 && (end.1 - 1.5).abs() < 0.001);
    }

    #[test]
    fn primitive_nodes_carry_role_label_and_state() {
        let mut item = MenuItem::new("Mute notifications").disabled().hint("Ctrl+M");
        item.submenu = true;
        let node = menu_item_node(&item, true);
        assert_eq!(node.label.as_deref(), Some("Mute notifications"));
        assert_eq!(node.disabled, Some(true));
        assert_eq!(node.expanded, Some(false));
        assert!(node.active_descendant);
        assert!(node.validate().is_empty(), "{:?}", node.validate());
        assert!(dialog_node("Delete chat?", true).validate().is_empty());
        assert!(dialog_node("About", false).validate().is_empty());
        let mut toasts = ToastState::new();
        toasts.push(ToastKind::Error, "Failed", None, 0);
        let node = toast_node(toasts.current().unwrap());
        assert_eq!(node.label.as_deref(), Some("Failed"));
        assert!(node.validate().is_empty(), "{:?}", node.validate());
        let slider = SliderState::new(0.0, 2.0, 0.05, 1.0);
        let node = slider_node(&slider, "Playback speed");
        assert_eq!(node.label.as_deref(), Some("Playback speed"));
        assert!(node.validate().is_empty(), "{:?}", node.validate());
    }

    #[test]
    fn dialog_card_yields_on_narrow_windows() {
        assert_eq!(DialogState::card_width(1440.0), 400.0);
        assert_eq!(DialogState::card_width(320.0), 288.0);
        assert_eq!(DialogState::card_width(280.0), 248.0);
    }

    #[test]
    fn toast_ttl_and_busy_rules() {
        let mut toasts = ToastState::new();
        toasts.push(ToastKind::Busy, "Downloading", None, 0);
        assert!(!toasts.tick(60_000), "busy never expires");
        assert!(toasts.current().unwrap().dismissible(), "busy carries its close");
        toasts.push(ToastKind::Info, "Saved", None, 60_000);
        assert!(!toasts.current().unwrap().dismissible(), "info dismisses itself");
        assert!(!toasts.tick(64_999));
        assert!(toasts.tick(65_000), "info dismisses at 5 s");
        toasts.push(ToastKind::Error, "Failed", Some("Retry".into()), 0);
        assert!(toasts.current().unwrap().dismissible(), "error carries its close");
        toasts.clear_busy();
        assert!(toasts.current().is_some(), "results survive clear_busy");
        assert!(toasts.tick(10_000), "error dismisses at 10 s");
    }
}

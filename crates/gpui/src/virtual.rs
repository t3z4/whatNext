//! Virtualization geometry for the chat list and the conversation.
//!
//! Two shapes, matching GPUI's own split (see the `lists_and_scrolling`
//! guide in the GPUI documentation):
//!
//! * Chat rows have one fixed height, so rendering belongs to GPUI's
//!   `uniform_list`, which measures a single row and places the rest at
//!   `index * height`. [`UniformList`] mirrors that arithmetic for scroll
//!   math, tests, and benchmarks outside the render pass; it does not
//!   replace the element.
//! * Bubbles have variable, changing heights (text wrap, media, replies,
//!   reactions), so rendering belongs to GPUI's `list` with `ListState`,
//!   kept in sync through `reset`, `splice`, and `remeasure_items`.
//!   [`VariableList`] is the geometry core behind that surface: prefix
//!   sums over cached heights, binary-search window lookup, pixel
//!   overscan, height-cache invalidation, and scroll anchoring across
//!   history prepends and late media measurements.
//!
//! Heights are logical pixels as `f32`, the same unit GPUI's `px()` uses.
//! Prefix sums accumulate in `f64` so offsets stay exact well past
//! 10,000 rows; convert back to `f32` at the element boundary.
//!
//! Query methods take `&mut self` because prefix sums rebuild lazily:
//! mutations only record the first dirty index, and the next query
//! rebuilds the suffix from there. Measuring a screenful of bubbles per
//! frame therefore costs one suffix rebuild, not one per bubble.

use std::cell::Cell;
use std::hash::{Hash, Hasher};
use std::hint::black_box;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The scroll handle one secondary panel list keeps across
/// frames for GPUI's `uniform_list`, the chat list's pattern
/// carried to the fixed-height secondary lists (channels,
/// calls, new chat, search). The panel state structs derive
/// `Clone` and `PartialEq` over their model fields, so the
/// handle rides in this wrapper: clones share the one scroll
/// position, and equality ignores it, because where a list
/// stands scrolled is view state, never model identity.
#[derive(Clone, Default)]
pub struct ListScroll {
    handle: gpui::UniformListScrollHandle,
    /// The keyboard highlight index last revealed, so a
    /// render reveals the highlight only when it moved and
    /// never snaps a mouse-scrolled list back to it.
    revealed: Rc<Cell<Option<usize>>>,
    /// Identity of the list last painted (scope, tab,
    /// query), so a different list opens at the top
    /// instead of inheriting this one's scroll position.
    key: Rc<Cell<Option<u64>>>,
}

impl ListScroll {
    /// A list scrolled to the top.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The handle `uniform_list` tracks.
    #[must_use]
    pub fn handle(&self) -> &gpui::UniformListScrollHandle {
        &self.handle
    }

    /// Scroll the keyboard highlight into view with the
    /// least movement, once per highlight change. A
    /// highlight past the standing rows reveals nothing.
    pub fn reveal_highlight(&self, highlight: usize, rows: usize) {
        if highlight >= rows || self.revealed.get() == Some(highlight) {
            return;
        }
        self.revealed.set(Some(highlight));
        self.handle.scroll_to_item(highlight, gpui::ScrollStrategy::Nearest);
    }

    /// Forget the revealed highlight, so the next render
    /// reveals it again (a page or query change resets the
    /// highlight and the list with it).
    pub fn reset(&self) {
        self.revealed.set(None);
        self.key.set(None);
        self.handle.scroll_to_item(0, gpui::ScrollStrategy::Top);
    }

    /// Record the identity of the list about to paint,
    /// resetting to the top when it differs from the list
    /// last painted: another scope, tab or query opens at
    /// the top, the standing list keeps its position.
    /// Returns whether the reset fired. The first paint
    /// records without resetting, a fresh handle already
    /// standing at the top.
    pub fn reset_for(&self, identity: impl Hash) -> bool {
        let key = key_hash(&identity);
        match self.key.replace(Some(key)) {
            Some(old) if old != key => {
                self.revealed.set(None);
                self.handle.scroll_to_item(0, gpui::ScrollStrategy::Top);
                true
            }
            _ => false,
        }
    }
}

/// The scroll handle one standing (below the
/// virtualization line) body keeps across frames: the
/// plain scroll div the mixed chrome lists paint into at
/// or below forty rows (drawer, communities, gallery,
/// business pages). Keyed like [`ListScroll`], so another
/// list identity (another chat or sub-page, community,
/// gallery scope, tab or query, business page) opens at
/// the top instead of inheriting the standing offset,
/// while the same list keeps its position. Clones share
/// the one position and equality ignores it, the
/// [`ListScroll`] contract.
#[derive(Clone, Default)]
pub struct StandingScroll {
    handle: gpui::ScrollHandle,
    /// Identity of the list last painted, the
    /// [`ListScroll::reset_for`] key.
    key: Rc<Cell<Option<u64>>>,
}

impl StandingScroll {
    /// A body scrolled to the top.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The handle the standing scroll div tracks.
    #[must_use]
    pub fn handle(&self) -> &gpui::ScrollHandle {
        &self.handle
    }

    /// Record the identity of the list about to paint,
    /// resetting to the top when it differs from the list
    /// last painted. Returns whether the reset fired. The
    /// first paint records without resetting, a fresh
    /// handle already standing at the top.
    pub fn reset_for(&self, identity: impl Hash) -> bool {
        let key = key_hash(&identity);
        match self.key.replace(Some(key)) {
            Some(old) if old != key => {
                self.handle.set_offset(gpui::Point::default());
                true
            }
            _ => false,
        }
    }
}

impl std::fmt::Debug for StandingScroll {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StandingScroll").finish_non_exhaustive()
    }
}

impl PartialEq for StandingScroll {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for StandingScroll {}

/// Deterministic key hash for scroll identities and
/// revisions: FNV-1a over the `Hash` stream, stable
/// across renders where `DefaultHasher` seeds per
/// instance and would reset every frame.
pub(crate) fn key_hash(value: &impl Hash) -> u64 {
    struct Fnv(u64);
    impl Hasher for Fnv {
        fn finish(&self) -> u64 {
            self.0
        }
        fn write(&mut self, bytes: &[u8]) {
            for byte in bytes {
                self.0 ^= u64::from(*byte);
                self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
    }
    let mut hasher = Fnv(0xcbf2_9ce4_8422_2325);
    value.hash(&mut hasher);
    hasher.finish()
}

/// What one keyed sync did, so tests lock the reset and
/// remeasure behaviour without a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollSync {
    /// A different list identity: scroll back at the
    /// top, every measured height forgotten.
    Reset,
    /// The same list with changed content: scroll
    /// stands, every height remeasures.
    Remeasured,
    /// The same list and content: only a length change
    /// spliced and remeasured, as before.
    Synced,
}

impl std::fmt::Debug for ListScroll {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ListScroll").finish_non_exhaustive()
    }
}

impl PartialEq for ListScroll {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for ListScroll {}

/// The scroll state one mixed chrome list keeps across
/// frames for GPUI's variable height `list`: section
/// labels, fixed rows and chrome chunks of differing
/// heights flattened into one item sequence, only the
/// visible window plus overdraw building per frame, the
/// conversation stream's pattern carried to the panel
/// bodies whose chrome shares the scroller (status feed,
/// communities, business pages, gallery rows, drawer
/// members). Like [`ListScroll`], clones share the one
/// scroll position and equality ignores it: where a list
/// stands scrolled is view state, never model identity.
#[derive(Clone)]
pub struct VariableScroll {
    state: gpui::ListState,
    /// Item count the state was last synced to, so a
    /// render whose flattened sequence kept its length
    /// pays no splice or remeasure.
    count: Rc<Cell<usize>>,
    /// Identity and content revision of the list last
    /// synced (chat, community, gallery scope and tab;
    /// the flags and row ids whose change moves heights
    /// at the same length), so another list opens at
    /// the top and changed content remeasures instead
    /// of painting stale off-screen heights.
    key: Rc<Cell<Option<(u64, u64)>>>,
}

impl Default for VariableScroll {
    fn default() -> Self {
        Self::new()
    }
}

impl VariableScroll {
    /// A list scrolled to the top, overdrawn by the
    /// conversation stream's 400 pt so rows scrolling in
    /// are already measured.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: gpui::ListState::new(0, gpui::ListAlignment::Top, gpui::px(400.0)),
            count: Rc::new(Cell::new(0)),
            key: Rc::new(Cell::new(None)),
        }
    }

    /// The state `gpui::list` tracks.
    #[must_use]
    pub fn state(&self) -> gpui::ListState {
        self.state.clone()
    }

    /// Item count last synced.
    #[must_use]
    pub fn count(&self) -> usize {
        self.count.get()
    }

    /// Bring the state to `count` flattened items of the
    /// list `identity` names, whose content stands at
    /// `revision`. Another identity (another chat in the
    /// drawer, another community home, another gallery
    /// scope, tab or query) resets to the top with no
    /// measured heights, the native open; the same
    /// identity at a new revision (a description
    /// expanded, rows swapped at the same length)
    /// remeasures every height while the scroll stands;
    /// a length change alone splices the tail and
    /// remeasures, so section toggles and filter changes
    /// never paint a stale height table. Call once per
    /// render before building the `list` element.
    pub fn sync_keyed(&self, count: usize, identity: impl Hash, revision: impl Hash) -> ScrollSync {
        let key = (key_hash(&identity), key_hash(&revision));
        let outcome = match self.key.get() {
            Some((old, _)) if old != key.0 => {
                self.state.reset(count);
                ScrollSync::Reset
            }
            Some((_, old)) if old != key.1 => {
                self.splice_to(count);
                self.state.remeasure_items(0..count);
                ScrollSync::Remeasured
            }
            _ => {
                if self.count.get() != count {
                    self.splice_to(count);
                    self.state.remeasure_items(0..count);
                }
                ScrollSync::Synced
            }
        };
        self.count.set(count);
        self.key.set(Some(key));
        outcome
    }

    fn splice_to(&self, count: usize) {
        let old = self.count.get();
        if count > old {
            self.state.splice(old..old, count - old);
        } else if count < old {
            self.state.splice(count..old, 0);
        }
    }

    /// Forget every measured height without moving the
    /// scroll position: the flattened sequence kept its
    /// length but an item changed height in place (a
    /// description expanded, a section swapped).
    pub fn remeasure(&self) {
        self.state.remeasure_items(0..self.count.get());
    }

    /// Scroll item `index` into view with the least
    /// movement, the keyboard highlight's reveal. An
    /// index past the standing items reveals nothing.
    pub fn reveal(&self, index: usize) {
        if index < self.count.get() {
            self.state.scroll_to_reveal_item(index);
        }
    }

    /// Back to the top with no measured heights, for a
    /// page or query change that replaces the list.
    pub fn reset(&self) {
        self.state.reset(0);
        self.count.set(0);
        self.key.set(None);
    }
}

impl std::fmt::Debug for VariableScroll {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VariableScroll").field("count", &self.count.get()).finish_non_exhaustive()
    }
}

impl PartialEq for VariableScroll {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for VariableScroll {}

/// A click handler for a row built inside a `gpui::list`
/// closure, which receives no entity context: the weak
/// entity dispatches the module action exactly as the
/// `Context::listener` wiring in the standing paint does,
/// so a virtualized row and its painted twin answer a tap
/// through the one handler. `stop` mirrors the nested
/// control rule (a row's trailing control never also
/// fires the row).
pub fn dispatch<T: 'static, A: Clone + 'static>(
    weak: &gpui::WeakEntity<T>,
    handler: fn(&mut T, A, &mut gpui::Context<T>),
    action: A,
    stop: bool,
) -> impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static {
    let weak = weak.clone();
    move |_event, _window, app| {
        let action = action.clone();
        let _ = weak.update(app, |this, cx| {
            if stop {
                cx.stop_propagation();
            }
            handler(this, action, cx);
        });
    }
}

/// Rows a chunked grid of `items` at `columns` stands:
/// the gallery's uniform row count, the last row short
/// when the items do not fill it.
#[must_use]
pub const fn grid_rows(items: usize, columns: usize) -> usize {
    if columns == 0 {
        0
    } else {
        items.div_ceil(columns)
    }
}

/// One flattened item of a mixed chrome body, built only
/// when its window paints: chrome chunks and rows alike
/// capture their owned snapshot and answer taps through
/// the weak entity, so a body past the virtualization
/// line builds no element for an off-screen row while the
/// standing paint below the line builds every item in
/// order, unchanged.
pub type RowThunk<T> = Rc<dyn Fn(&gpui::WeakEntity<T>) -> gpui::AnyElement>;

/// Paint flattened `items`: through the variable height
/// `list` on `scroll` when `virtualize` (the caller counts
/// its rows against [`virtualizes`]), else every item in
/// order inside a plain column for the caller's scroller.
/// `identity` and `revision` key the scroll state, the
/// [`VariableScroll::sync_keyed`] contract. The list fills
/// its parent; the caller gives it a bounded height and
/// keeps chrome that must stay pinned outside this call.
pub fn paint_items<T: 'static>(
    scroll: &VariableScroll,
    items: Vec<RowThunk<T>>,
    weak: gpui::WeakEntity<T>,
    virtualize: bool,
    identity: impl Hash,
    revision: impl Hash,
) -> gpui::AnyElement {
    use gpui::prelude::*;
    if virtualize {
        scroll.sync_keyed(items.len(), identity, revision);
        let items: Rc<[RowThunk<T>]> = items.into();
        gpui::list(scroll.state(), move |index, _window, _app| items[index](&weak))
            .size_full()
            .into_any_element()
    } else {
        gpui::div()
            .flex()
            .flex_col()
            .children(items.iter().map(|item| item(&weak)))
            .into_any_element()
    }
}

/// Rows past which a secondary list virtualizes through
/// `uniform_list` instead of painting every row into a
/// scroll div. Forty fixed rows stand taller than any
/// panel viewport, so below the line the standing paint
/// (chrome scrolling with the rows) stays exact and above
/// it only the visible window builds, the chat list's
/// pattern. Lists whose scroll area already holds rows
/// alone virtualize at any count; this line governs the
/// lists whose chrome shares the scroller.
pub const VIRTUALIZE_ABOVE: usize = 40;

/// Whether a chrome-sharing list of `rows` virtualizes.
#[must_use]
pub const fn virtualizes(rows: usize) -> bool {
    rows > VIRTUALIZE_ABOVE
}

/// Where [`VariableList::scroll_offset_for`] places an item, mirroring
/// GPUI's `ScrollStrategy`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollAlign {
    /// Least movement: no scroll when the item is already fully visible.
    #[default]
    Nearest,
    Top,
    Center,
    Bottom,
}

/// The slice of a list to render for one frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    /// Item indices to render, visible range plus overscan.
    pub range: Range<usize>,
    /// Offset of `range.start` from the top of the content, in pixels.
    /// Use it as top padding (or spacer height) inside the scroller.
    pub offset_top: f64,
    /// Full content height, for the scrollbar and bottom spacer.
    pub total_height: f64,
}

impl Window {
    fn empty(total_height: f64) -> Self {
        Self { range: 0..0, offset_top: 0.0, total_height }
    }

    /// Height of the bottom spacer: content below the rendered range.
    #[must_use]
    pub fn offset_bottom(&self, rendered_height: f64) -> f64 {
        (self.total_height - self.offset_top - rendered_height).max(0.0)
    }
}

/// A scroll position pinned to an item instead of a pixel offset.
///
/// Capture before a mutation, restore after it, and the anchored item
/// stays at the same place on screen even when heights above it change.
/// For prepends the index shifts, so either use
/// [`VariableList::restore_after_prepend`] or, preferably at the call
/// site, anchor by message id and resolve the index after the splice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollAnchor {
    pub index: usize,
    /// Pixels from the item's top edge to the scroll position.
    pub offset_in_item: f64,
}

/// One measured-height update, reported so callers can adjust scroll.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeightChange {
    pub index: usize,
    pub old: f32,
    pub new: f32,
}

impl HeightChange {
    #[must_use]
    pub fn delta(&self) -> f64 {
        f64::from(self.new) - f64::from(self.old)
    }
}

fn sane_height(height: f32, fallback: f32) -> f32 {
    if height.is_finite() && height > 0.0 {
        height
    } else {
        fallback
    }
}

fn sane_scroll(scroll_top: f64) -> f64 {
    if scroll_top.is_finite() {
        scroll_top.max(0.0)
    } else {
        0.0
    }
}

/// Fixed-height rows: the 10,000-chat list. All queries are O(1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UniformList {
    count: usize,
    row_height: f32,
}

impl UniformList {
    #[must_use]
    pub fn new(count: usize, row_height: f32) -> Self {
        Self { count, row_height: sane_height(row_height, 1.0) }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.count
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn set_count(&mut self, count: usize) {
        self.count = count;
    }

    #[must_use]
    pub fn total_height(&self) -> f64 {
        self.count as f64 * f64::from(self.row_height)
    }

    #[must_use]
    pub fn offset_of(&self, index: usize) -> f64 {
        index.min(self.count) as f64 * f64::from(self.row_height)
    }

    #[must_use]
    pub fn index_at_offset(&self, offset: f64) -> Option<usize> {
        if self.count == 0 || offset >= self.total_height() {
            return None;
        }
        let index = (sane_scroll(offset) / f64::from(self.row_height)) as usize;
        Some(index.min(self.count - 1))
    }

    /// Visible range plus `overscan_px` on both sides, clamped to the list.
    #[must_use]
    pub fn window(&self, scroll_top: f64, viewport_height: f64, overscan_px: f64) -> Window {
        let total = self.total_height();
        if self.count == 0 || viewport_height <= 0.0 {
            return Window::empty(total);
        }
        let row = f64::from(self.row_height);
        let top = (sane_scroll(scroll_top) - overscan_px.max(0.0)).max(0.0);
        let bottom = (sane_scroll(scroll_top) + viewport_height + overscan_px.max(0.0)).min(total);
        let start = ((top / row) as usize).min(self.count);
        let end = (bottom / row).ceil() as usize;
        let end = end.clamp(start, self.count);
        Window { offset_top: start as f64 * row, range: start..end, total_height: total }
    }

    #[must_use]
    pub fn clamp_scroll(&self, scroll_top: f64, viewport_height: f64) -> f64 {
        sane_scroll(scroll_top).min((self.total_height() - viewport_height.max(0.0)).max(0.0))
    }
}

/// Variable-height items with a measured-height cache over estimates.
///
/// Unmeasured items use `estimated_height`; once rendered, report the
/// real height with [`VariableList::set_measured`]. Invalidate cached
/// heights when the inputs to measurement change: conversation width
/// (bubbles rewrap), font scale, or a bubble gaining media or reactions.
#[derive(Clone, Debug)]
pub struct VariableList {
    heights: Vec<f32>,
    measured: Vec<bool>,
    /// `prefix[i]` is the offset of item `i`; `prefix[len]` is the total.
    prefix: Vec<f64>,
    estimated_height: f32,
    /// First index whose prefix entry is stale, if any.
    dirty_from: Option<usize>,
    /// Bumped on every invalidation so callers can drop derived caches.
    generation: u64,
}

impl VariableList {
    #[must_use]
    pub fn new(count: usize, estimated_height: f32) -> Self {
        let estimated_height = sane_height(estimated_height, 1.0);
        Self {
            heights: vec![estimated_height; count],
            measured: vec![false; count],
            prefix: vec![0.0; count + 1],
            estimated_height,
            dirty_from: Some(0),
            generation: 0,
        }
    }

    /// Build from known heights, all treated as measured.
    #[must_use]
    pub fn from_heights(heights: impl IntoIterator<Item = f32>, estimated_height: f32) -> Self {
        let estimated_height = sane_height(estimated_height, 1.0);
        let heights: Vec<f32> =
            heights.into_iter().map(|height| sane_height(height, estimated_height)).collect();
        let count = heights.len();
        Self {
            heights,
            measured: vec![true; count],
            prefix: vec![0.0; count + 1],
            estimated_height,
            dirty_from: Some(0),
            generation: 0,
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.heights.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.heights.is_empty()
    }

    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    #[must_use]
    pub fn height_of(&self, index: usize) -> Option<f32> {
        self.heights.get(index).copied()
    }

    #[must_use]
    pub fn is_measured(&self, index: usize) -> bool {
        self.measured.get(index).copied().unwrap_or(false)
    }

    #[must_use]
    pub fn measured_count(&self) -> usize {
        self.measured.iter().filter(|&&measured| measured).count()
    }

    fn mark_dirty(&mut self, index: usize) {
        self.dirty_from = Some(match self.dirty_from {
            Some(dirty) => dirty.min(index),
            None => index,
        });
    }

    fn ensure_prefix(&mut self) {
        let Some(from) = self.dirty_from.take() else {
            return;
        };
        for index in from..self.heights.len() {
            self.prefix[index + 1] = self.prefix[index] + f64::from(self.heights[index]);
        }
    }

    pub fn total_height(&mut self) -> f64 {
        self.ensure_prefix();
        *self.prefix.last().unwrap_or(&0.0)
    }

    /// Offset of an item's top edge. `index == len` gives the total.
    pub fn offset_of(&mut self, index: usize) -> f64 {
        self.ensure_prefix();
        self.prefix[index.min(self.heights.len())]
    }

    /// Item containing `offset`, by binary search over the prefix sums.
    /// An offset exactly on a boundary belongs to the item below it.
    pub fn index_at_offset(&mut self, offset: f64) -> Option<usize> {
        if self.heights.is_empty() || offset >= self.total_height() {
            return None;
        }
        self.ensure_prefix();
        let past = self.prefix.partition_point(|&sum| sum <= sane_scroll(offset));
        Some(past.saturating_sub(1).min(self.heights.len() - 1))
    }

    /// Visible range plus `overscan_px` on both sides, clamped to the
    /// content. Overscan is in pixels, like `ListState`'s overdraw, so
    /// fast scrolling pre-renders a bounded amount of extra work
    /// regardless of bubble height.
    pub fn window(&mut self, scroll_top: f64, viewport_height: f64, overscan_px: f64) -> Window {
        let total = self.total_height();
        if self.heights.is_empty() || viewport_height <= 0.0 {
            return Window::empty(total);
        }
        let overscan = if overscan_px.is_finite() { overscan_px.max(0.0) } else { 0.0 };
        let scroll_top = sane_scroll(scroll_top).min(total);
        let top = (scroll_top - overscan).max(0.0);
        let bottom = (scroll_top + viewport_height + overscan).min(total);

        // First item whose bottom edge is below `top`.
        let start = if top >= total {
            self.heights.len()
        } else {
            self.prefix.partition_point(|&sum| sum <= top).saturating_sub(1).min(self.heights.len())
        };
        // First item whose top edge is at or below `bottom`.
        let end = self.prefix.partition_point(|&sum| sum < bottom).clamp(start, self.heights.len());

        Window { offset_top: self.prefix[start], range: start..end, total_height: total }
    }

    pub fn clamp_scroll(&mut self, scroll_top: f64, viewport_height: f64) -> f64 {
        let max = (self.total_height() - viewport_height.max(0.0)).max(0.0);
        sane_scroll(scroll_top).min(max)
    }

    /// Scroll offset that places `index` per `align`, clamped so the
    /// viewport never leaves the content.
    pub fn scroll_offset_for(
        &mut self,
        index: usize,
        align: ScrollAlign,
        scroll_top: f64,
        viewport_height: f64,
    ) -> f64 {
        if self.heights.is_empty() {
            return 0.0;
        }
        let index = index.min(self.heights.len() - 1);
        let top = self.offset_of(index);
        let height = f64::from(self.heights[index]);
        let viewport = viewport_height.max(0.0);
        let target = match align {
            ScrollAlign::Top => top,
            ScrollAlign::Bottom => top + height - viewport,
            ScrollAlign::Center => top + (height - viewport) / 2.0,
            ScrollAlign::Nearest => {
                let scroll_top = sane_scroll(scroll_top);
                if top >= scroll_top && top + height <= scroll_top + viewport {
                    scroll_top
                } else if top < scroll_top {
                    top
                } else {
                    top + height - viewport
                }
            }
        };
        self.clamp_scroll(target, viewport)
    }

    /// Record a rendered item's real height. Returns the change when the
    /// cached value actually moved, so callers can skip scroll fixups.
    pub fn set_measured(&mut self, index: usize, height: f32) -> Option<HeightChange> {
        let slot = self.heights.get_mut(index)?;
        let new = sane_height(height, self.estimated_height);
        let old = *slot;
        *slot = new;
        self.measured[index] = true;
        if (new - old).abs() < f32::EPSILON {
            return None;
        }
        self.mark_dirty(index);
        Some(HeightChange { index, old, new })
    }

    /// Drop one cached height back to the estimate (bubble edited, media
    /// removed, reaction row appeared).
    pub fn invalidate(&mut self, index: usize) {
        self.invalidate_range(index..index.saturating_add(1));
    }

    pub fn invalidate_range(&mut self, range: Range<usize>) {
        let start = range.start.min(self.heights.len());
        let end = range.end.min(self.heights.len());
        if start >= end {
            return;
        }
        for index in start..end {
            self.heights[index] = self.estimated_height;
            self.measured[index] = false;
        }
        self.generation += 1;
        self.mark_dirty(start);
    }

    /// Drop every cached height. Width or font-scale changes rewrap all
    /// bubbles, so no measurement survives them.
    pub fn invalidate_all(&mut self) {
        let count = self.heights.len();
        self.invalidate_range(0..count);
    }

    /// Replace `delete_count` items at `start` with new unmeasured items,
    /// mirroring `ListState::splice`. Returns the height delta of the
    /// replaced span, for scroll adjustment when it sits above the fold.
    pub fn splice(&mut self, start: usize, delete_count: usize, insert_count: usize) -> f64 {
        let start = start.min(self.heights.len());
        let end = start.saturating_add(delete_count).min(self.heights.len());
        let removed: f64 = self.heights[start..end].iter().map(|&height| f64::from(height)).sum();
        let inserted = insert_count as f64 * f64::from(self.estimated_height);
        self.heights.splice(start..end, std::iter::repeat_n(self.estimated_height, insert_count));
        self.measured.splice(start..end, std::iter::repeat_n(false, insert_count));
        self.prefix.resize(self.heights.len() + 1, 0.0);
        self.mark_dirty(start);
        inserted - removed
    }

    /// Append one unmeasured item (a new message at the bottom).
    pub fn push(&mut self) {
        let index = self.heights.len();
        self.heights.push(self.estimated_height);
        self.measured.push(false);
        self.prefix.push(0.0);
        self.mark_dirty(index);
    }

    /// Pin the current scroll position to the item under it.
    pub fn anchor_at(&mut self, scroll_top: f64) -> Option<ScrollAnchor> {
        let index = self.index_at_offset(scroll_top)?;
        Some(ScrollAnchor { index, offset_in_item: sane_scroll(scroll_top) - self.prefix[index] })
    }

    /// Scroll position that puts the anchored item back where it was.
    pub fn scroll_for_anchor(&mut self, anchor: ScrollAnchor, viewport_height: f64) -> f64 {
        if self.heights.is_empty() {
            return 0.0;
        }
        let index = anchor.index.min(self.heights.len() - 1);
        let within = anchor.offset_in_item.clamp(0.0, f64::from(self.heights[index]));
        let target = self.offset_of(index) + within;
        self.clamp_scroll(target, viewport_height)
    }

    /// Restore an anchor captured before `prepended` older items were
    /// spliced in at the top (history load while reading mid-chat).
    pub fn restore_after_prepend(
        &mut self,
        anchor: ScrollAnchor,
        prepended: usize,
        viewport_height: f64,
    ) -> f64 {
        self.scroll_for_anchor(
            ScrollAnchor { index: anchor.index + prepended, ..anchor },
            viewport_height,
        )
    }

    /// Run a mutation that keeps item indices stable (late media
    /// measurement, reaction rows) and return the scroll position that
    /// keeps the same content under the viewport.
    pub fn with_anchor_preserved(
        &mut self,
        scroll_top: f64,
        viewport_height: f64,
        mutate: impl FnOnce(&mut Self),
    ) -> f64 {
        let anchor = self.anchor_at(scroll_top);
        mutate(self);
        match anchor {
            Some(anchor) => self.scroll_for_anchor(anchor, viewport_height),
            None => self.clamp_scroll(scroll_top, viewport_height),
        }
    }
}

/// Deterministic variable bubble heights for benchmarks and tests:
/// short text, wrapped text, reply quotes, and media, in a fixed mix.
/// A fixture, never user data.
#[must_use]
pub fn synthetic_bubble_heights(count: usize, seed: u64) -> Vec<f32> {
    let mut state = seed | 1;
    (0..count)
        .map(|_| {
            // xorshift64: stable across runs and platforms.
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let jitter = ((state >> 8) % 7) as f32;
            match state % 10 {
                0..=4 => 34.0,                                      // one line
                5..=7 => 34.0 + (state % 4) as f32 * 19.0 + jitter, // wrapped text
                8 => 92.0,                                          // reply quote
                _ => 234.0 + (state % 5) as f32 * 36.0 + jitter,    // media
            }
        })
        .collect()
}

/// Result of [`benchmark_window_queries`].
#[derive(Clone, Copy, Debug)]
pub struct BenchReport {
    pub items: usize,
    pub iterations: usize,
    pub elapsed: Duration,
    /// Sum of rendered range lengths; keeps the queries observable and
    /// doubles as a regression checksum for a given fixture.
    pub checksum: usize,
}

impl BenchReport {
    #[must_use]
    pub fn per_query_ns(&self) -> f64 {
        if self.iterations == 0 {
            return 0.0;
        }
        self.elapsed.as_secs_f64() * 1e9 / self.iterations as f64
    }
}

/// Time uniform window queries scrolling through the whole
/// list, the hot path of a 10,000-chat list. The checksum is
/// the rendered row count summed over the scroll, so a run
/// that rendered nothing cannot read as fast.
pub fn benchmark_uniform_window_queries(
    list: &UniformList,
    iterations: usize,
    viewport_height: f64,
    overscan_px: f64,
) -> BenchReport {
    let total = list.total_height();
    let started = Instant::now();
    let mut checksum = 0usize;
    for step in 0..iterations {
        let fraction = if iterations <= 1 { 0.0 } else { step as f64 / (iterations - 1) as f64 };
        let window = list.window(total * fraction, viewport_height, overscan_px);
        checksum += black_box(window.range.end - window.range.start);
    }
    BenchReport { items: list.len(), iterations, elapsed: started.elapsed(), checksum }
}

/// Time window queries scrolling through the whole list, the hot path of
/// a 10,000-bubble conversation. Pair with `synthetic_bubble_heights`.
pub fn benchmark_window_queries(
    list: &mut VariableList,
    iterations: usize,
    viewport_height: f64,
    overscan_px: f64,
) -> BenchReport {
    let total = list.total_height();
    let started = Instant::now();
    let mut checksum = 0usize;
    for step in 0..iterations {
        let fraction = if iterations <= 1 { 0.0 } else { step as f64 / (iterations - 1) as f64 };
        let window = list.window(total * fraction, viewport_height, overscan_px);
        checksum += black_box(window.range.end - window.range.start);
    }
    BenchReport { items: list.len(), iterations, elapsed: started.elapsed(), checksum }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bubbles(count: usize) -> VariableList {
        VariableList::from_heights(synthetic_bubble_heights(count, 42), 52.0)
    }

    #[test]
    fn uniform_window_covers_viewport_and_overscan() {
        let list = UniformList::new(10_000, 72.0);
        assert_eq!(list.total_height(), 720_000.0);
        let window = list.window(72_000.0, 720.0, 144.0);
        assert_eq!(window.range, 998..1_012);
        assert_eq!(window.offset_top, 998.0 * 72.0);
        // Bottom spacer accounts for everything below the window.
        let rendered = (window.range.end - window.range.start) as f64 * 72.0;
        assert_eq!(window.offset_top + rendered + window.offset_bottom(rendered), 720_000.0);
    }

    #[test]
    fn uniform_window_clamps_at_both_ends() {
        let list = UniformList::new(10, 50.0);
        assert_eq!(list.window(0.0, 200.0, 500.0).range, 0..10);
        assert_eq!(list.window(1e9, 200.0, 0.0).range, 10..10);
        assert_eq!(list.clamp_scroll(1e9, 200.0), 300.0);
        assert_eq!(list.index_at_offset(499.0), Some(9));
        assert_eq!(list.index_at_offset(500.0), None);
        assert!(UniformList::new(0, 72.0).window(0.0, 600.0, 100.0).range.is_empty());
    }

    #[test]
    fn uniform_scroll_bench_renders_rows_at_10k() {
        let list = UniformList::new(10_000, 72.0);
        let report = benchmark_uniform_window_queries(&list, 1_001, 900.0, 200.0);
        assert_eq!(report.items, 10_000);
        assert_eq!(report.iterations, 1_001);
        // Every scroll step renders a bounded screenful, never
        // the whole list and never nothing.
        assert!(report.checksum > 1_001 * 10);
        assert!(report.checksum < 1_001 * 30);
    }

    #[test]
    fn prefix_sums_and_binary_search_agree() {
        let mut list = VariableList::from_heights([10.0, 20.0, 30.0, 40.0], 25.0);
        assert_eq!(list.total_height(), 100.0);
        assert_eq!(list.offset_of(0), 0.0);
        assert_eq!(list.offset_of(2), 30.0);
        assert_eq!(list.offset_of(4), 100.0);
        assert_eq!(list.index_at_offset(0.0), Some(0));
        assert_eq!(list.index_at_offset(9.9), Some(0));
        // A boundary offset belongs to the item below it.
        assert_eq!(list.index_at_offset(10.0), Some(1));
        assert_eq!(list.index_at_offset(99.9), Some(3));
        assert_eq!(list.index_at_offset(100.0), None);
        assert_eq!(list.index_at_offset(-50.0), Some(0));
        assert_eq!(list.index_at_offset(f64::NAN), Some(0));
    }

    #[test]
    fn window_is_bounded_and_covers_viewport_at_10k() {
        let mut list = bubbles(10_000);
        let total = list.total_height();
        for step in 0..=100 {
            let scroll = total * f64::from(step) / 100.0;
            let window = list.window(scroll, 800.0, 200.0);
            assert!(window.range.start <= window.range.end);
            assert!(window.range.end <= 10_000);
            // Overscan bounds the rendered set far below the full list.
            assert!(window.range.end - window.range.start < 100);
            if scroll < total - 800.0 {
                assert!(window.offset_top <= scroll);
                let bottom = list.offset_of(window.range.end);
                assert!(bottom >= scroll + 800.0, "gap at step {step}");
            }
        }
    }

    #[test]
    fn measured_update_moves_suffix_offsets_only() {
        let mut list = VariableList::from_heights([10.0, 20.0, 30.0], 25.0);
        assert_eq!(list.offset_of(2), 30.0);
        let change = list.set_measured(0, 110.0).expect("height moved");
        assert_eq!(change.delta(), 100.0);
        assert_eq!(list.offset_of(1), 110.0);
        assert_eq!(list.total_height(), 160.0);
        // Re-measuring the same height is a no-op for scroll fixups.
        assert_eq!(list.set_measured(0, 110.0), None);
        // Garbage measurements fall back to the estimate, never poison sums.
        list.set_measured(1, f32::NAN);
        assert_eq!(list.height_of(1), Some(25.0));
        assert_eq!(list.set_measured(99, 10.0), None);
    }

    #[test]
    fn invalidation_resets_to_estimate_and_bumps_generation() {
        let mut list = bubbles(100);
        let generation = list.generation();
        list.invalidate(10);
        assert!(!list.is_measured(10));
        assert_eq!(list.height_of(10), Some(52.0));
        assert_eq!(list.generation(), generation + 1);
        list.invalidate_range(0..50);
        assert_eq!(list.measured_count(), 50);
        list.invalidate_all();
        assert_eq!(list.measured_count(), 0);
        assert_eq!(list.total_height(), 100.0 * 52.0);
        // Out-of-range invalidation is a no-op, not a panic.
        let generation = list.generation();
        list.invalidate(10_000);
        assert_eq!(list.generation(), generation);
    }

    #[test]
    fn splice_and_push_keep_geometry_consistent() {
        let mut list = VariableList::from_heights([10.0, 20.0, 30.0], 25.0);
        // Prepend two estimated items: delta is their combined height.
        assert_eq!(list.splice(0, 0, 2), 50.0);
        assert_eq!(list.len(), 5);
        assert_eq!(list.offset_of(2), 50.0);
        assert_eq!(list.total_height(), 110.0);
        // Delete the original first item.
        assert_eq!(list.splice(2, 1, 0), -10.0);
        assert_eq!(list.total_height(), 100.0);
        list.push();
        assert_eq!(list.len(), 5);
        assert_eq!(list.total_height(), 125.0);
        assert!(!list.is_measured(4));
    }

    #[test]
    fn anchor_survives_prepend_and_late_media() {
        let mut list = bubbles(10_000);
        let scroll = list.offset_of(5_000) + 7.0;
        let anchor = list.anchor_at(scroll).expect("mid-list anchor");
        assert_eq!(anchor.index, 5_000);
        assert_eq!(anchor.offset_in_item, 7.0);

        // History loads above: same bubble, same screen position.
        list.splice(0, 0, 200);
        let restored = list.restore_after_prepend(anchor, 200, 800.0);
        assert_eq!(restored, scroll + 200.0 * 52.0);
        assert_eq!(list.anchor_at(restored).map(|a| a.index), Some(5_200));

        // Media above the viewport finishes loading and grows by 300px.
        let restored = list.with_anchor_preserved(restored, 800.0, |list| {
            let old = list.height_of(100).unwrap_or(0.0);
            list.set_measured(100, old + 300.0);
        });
        assert_eq!(list.anchor_at(restored).map(|a| a.index), Some(5_200));
        assert_eq!(list.anchor_at(restored).map(|a| a.offset_in_item), Some(7.0));
    }

    #[test]
    fn scroll_offset_for_alignments() {
        let mut list = VariableList::from_heights([100.0; 20], 100.0);
        assert_eq!(list.scroll_offset_for(5, ScrollAlign::Top, 0.0, 300.0), 500.0);
        assert_eq!(list.scroll_offset_for(5, ScrollAlign::Bottom, 0.0, 300.0), 300.0);
        assert_eq!(list.scroll_offset_for(5, ScrollAlign::Center, 0.0, 300.0), 400.0);
        // Nearest: already visible means no movement at all.
        assert_eq!(list.scroll_offset_for(5, ScrollAlign::Nearest, 450.0, 300.0), 450.0);
        assert_eq!(list.scroll_offset_for(5, ScrollAlign::Nearest, 900.0, 300.0), 500.0);
        assert_eq!(list.scroll_offset_for(5, ScrollAlign::Nearest, 0.0, 300.0), 300.0);
        // Last item clamps to the maximum scroll, never past the content.
        assert_eq!(list.scroll_offset_for(19, ScrollAlign::Top, 0.0, 300.0), 1_700.0);
        assert_eq!(list.scroll_offset_for(usize::MAX, ScrollAlign::Top, 0.0, 300.0), 1_700.0);
    }

    #[test]
    fn empty_and_degenerate_inputs_do_not_panic() {
        let mut list = VariableList::new(0, 52.0);
        assert!(list.is_empty());
        assert_eq!(list.total_height(), 0.0);
        assert!(list.window(0.0, 800.0, 200.0).range.is_empty());
        assert_eq!(list.anchor_at(0.0), None);
        assert_eq!(list.scroll_offset_for(0, ScrollAlign::Top, 0.0, 800.0), 0.0);
        assert_eq!(list.with_anchor_preserved(10.0, 800.0, |_| {}), 0.0);

        let mut list = bubbles(10);
        assert!(list.window(0.0, 0.0, 0.0).range.is_empty());
        assert_eq!(list.window(f64::NAN, 800.0, f64::NAN).range.start, 0);
    }

    #[test]
    fn synthetic_heights_are_deterministic_and_varied() {
        let first = synthetic_bubble_heights(10_000, 7);
        assert_eq!(first, synthetic_bubble_heights(10_000, 7));
        assert_ne!(first, synthetic_bubble_heights(10_000, 8));
        assert!(first.iter().all(|height| (34.0..=384.0).contains(height)));
        let distinct: std::collections::HashSet<u32> =
            first.iter().map(|height| height.to_bits()).collect();
        assert!(distinct.len() > 8, "fixture must exercise varied heights");
    }

    #[test]
    fn variable_scroll_syncs_counts_and_ignores_equality() {
        let scroll = VariableScroll::new();
        assert_eq!(scroll.count(), 0);
        scroll.sync_keyed(10_000, "list", 1);
        assert_eq!(scroll.count(), 10_000);
        // Same length: no splice, count stands.
        scroll.sync_keyed(10_000, "list", 1);
        assert_eq!(scroll.count(), 10_000);
        scroll.sync_keyed(41, "list", 1);
        assert_eq!(scroll.count(), 41);
        scroll.reveal(40);
        scroll.reveal(41);
        scroll.remeasure();
        assert_eq!(scroll, VariableScroll::new());
        scroll.reset();
        assert_eq!(scroll.count(), 0);
        assert_eq!(grid_rows(10_000, 3), 3_334);
        assert_eq!(grid_rows(0, 3), 0);
        assert_eq!(grid_rows(9, 0), 0);
    }

    #[test]
    fn keyed_scroll_resets_on_identity_and_remeasures_on_revision() {
        // The batch 30 critic gap: a scroll state living
        // as long as the shell must not carry one list's
        // position or heights into the next list.
        let scroll = VariableScroll::new();
        assert_eq!(scroll.sync_keyed(100, "group-a", 1), ScrollSync::Synced);
        // The standing list repaints untouched, frame
        // after frame: the key hash is stable.
        assert_eq!(scroll.sync_keyed(100, "group-a", 1), ScrollSync::Synced);
        // Content changed at the same length (a
        // description expanded): remeasure, scroll stands.
        assert_eq!(scroll.sync_keyed(100, "group-a", 2), ScrollSync::Remeasured);
        assert_eq!(scroll.sync_keyed(100, "group-a", 2), ScrollSync::Synced);
        // Another identity at the same length and
        // revision resets to the top instead of landing
        // mid-list.
        assert_eq!(scroll.sync_keyed(100, "group-b", 2), ScrollSync::Reset);
        assert_eq!(scroll.count(), 100);
        assert_eq!(scroll.sync_keyed(100, "group-b", 2), ScrollSync::Synced);
        // Clones share the key: a reset through one is
        // the standing identity for the other.
        let clone = scroll.clone();
        assert_eq!(clone.sync_keyed(41, "group-c", 1), ScrollSync::Reset);
        assert_eq!(scroll.sync_keyed(41, "group-c", 1), ScrollSync::Synced);
        // The uniform grid handle keys the same way.
        let grid = ListScroll::new();
        assert!(!grid.reset_for(("global", "photos", "")));
        assert!(!grid.reset_for(("global", "photos", "")));
        assert!(grid.reset_for(("global", "videos", "")));
        assert!(!grid.reset_for(("global", "videos", "")));
        assert!(grid.reset_for(("chat-7", "videos", "")));
        assert!(grid.reset_for(("chat-7", "videos", "query")));
    }

    #[test]
    fn standing_scroll_resets_on_identity_and_keeps_the_same_list() {
        // The batch 31 gap: a small list under the
        // virtualization line painted into a scroll div
        // with a static id, so another chat, community,
        // gallery scope or business page inherited the
        // standing offset and landed mid-list.
        let scroll = StandingScroll::new();
        assert!(!scroll.reset_for(("chat-1", "root")));
        scroll.handle().set_offset(gpui::point(gpui::px(0.0), gpui::px(-240.0)));
        // The same list repaints where it stands.
        assert!(!scroll.reset_for(("chat-1", "root")));
        assert_eq!(f32::from(scroll.handle().offset().y), -240.0);
        // Another identity opens at the top, and coming
        // back is another change, not a restore.
        assert!(scroll.reset_for(("chat-2", "root")));
        assert_eq!(f32::from(scroll.handle().offset().y), 0.0);
        scroll.handle().set_offset(gpui::point(gpui::px(0.0), gpui::px(-90.0)));
        assert!(scroll.reset_for(("chat-1", "root")));
        assert_eq!(f32::from(scroll.handle().offset().y), 0.0);
        // Clones share the key and the position.
        let clone = scroll.clone();
        assert!(!clone.reset_for(("chat-1", "root")));
        assert_eq!(scroll, StandingScroll::new());
    }

    #[test]
    fn list_scroll_equality_ignores_scroll_position() {
        // Panel states derive PartialEq over model fields;
        // the scroll handle must never split two equal
        // states, and revealing is guarded by row count.
        let scroll = ListScroll::new();
        assert_eq!(scroll, ListScroll::new());
        scroll.reveal_highlight(5, 3);
        scroll.reveal_highlight(2, 3);
        scroll.reveal_highlight(2, 3);
        scroll.reset();
        assert_eq!(scroll, scroll.clone());
    }

    #[test]
    fn benchmark_helper_reports_checksum() {
        let mut list = bubbles(10_000);
        let report = benchmark_window_queries(&mut list, 1_000, 800.0, 200.0);
        assert_eq!(report.items, 10_000);
        assert_eq!(report.iterations, 1_000);
        assert!(report.checksum > 0);
        assert!(report.per_query_ns() > 0.0);
        // Same fixture, same checksum: the helper is reproducible.
        let again = benchmark_window_queries(&mut list, 1_000, 800.0, 200.0);
        assert_eq!(report.checksum, again.checksum);
    }
}

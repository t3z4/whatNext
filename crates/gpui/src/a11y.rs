//! Accessibility facade for the GPUI rewrite: one place that turns
//! a surface's intent (this is a toggle, it is on, it is item 3 of
//! 12) into the GPUI accessibility builders, plus the pure checks
//! that keep the shell honest (WCAG contrast over the theme
//! tokens, touch-target floor, focus order) and the preference
//! resolution for reduced motion and high contrast.
//!
//! API basis: docs.rs/gpui-ce, checked against the crate
//! `Cargo.toml` pins (`gpui = { package = "gpui-ce", version =
//! "0.2" }`) by the compile gate, not just the latest docs.
//! Proven present in the pinned 0.2: `Role`, `Toggled`, and
//! `Orientation` re-exported at the crate root, and on
//! `StatefulInteractiveElement`: `role`, `aria_label`,
//! `aria_description`, `aria_keyshortcuts`,
//! `aria_active_descendant`, `aria_selected`, `aria_expanded`,
//! `aria_toggled`, `aria_numeric_value`,
//! `aria_numeric_value_step`, `aria_value`, `aria_placeholder`,
//! `aria_min_numeric_value`, `aria_max_numeric_value`,
//! `aria_orientation`, `aria_level`, `aria_position_in_set`,
//! and `aria_size_of_set`. Proven absent in 0.2 (the gate
//! rejected each one; the newer 0.3 docs add
//! `accessibility_id` but still list no hidden, disabled,
//! modal, or live builder): `aria_hidden`,
//! `accessibility_id`, `aria_disabled`, `aria_modal`,
//! `aria_live`, `aria_live_atomic`, and a crate-root `Live`
//! type. That state therefore lives only in [`A11y`] itself:
//! constructors set it, [`A11y::validate`] audits it, and
//! [`A11y::apply`] does not stamp it onto the element. Hidden
//! is the one case with a real equivalent: a node is only
//! reported to assistive technology when it has both a stable
//! id and a non-`None` role, so `apply` stamps nothing at all
//! on a hidden node and it stays unreported. For everything
//! else the builders need an `id` first (accessibility nodes
//! are matched across frames by id), so `apply` takes an
//! already-identified element and always sets the role;
//! callers keep owning the id. When the pin moves past 0.2,
//! re-check the absent list before wiring any of it up.
//!
//! The label names the element and the description supplements
//! it, announced after name, role, and value. Helpers below keep
//! that split: state that assistive technology announces itself
//! (selected, toggled, position in set) goes in the state fields,
//! never spelled into the label, so it cannot be announced twice.
//! The one exception is [`chat_row_label`]: unread count, mute,
//! and pin have no AccessKit state, so they ride in the label.
//!
//! Still UNVERIFIED: OS preference detection. GPUI exposes no
//! reduced-motion or high-contrast query in the docs read, so
//! [`OsHints`] is fed by the platform layer when it learns
//! one; until then the in-app override is the only source and
//! defaults are off.
//!
//! Wiring: the shell routes icon buttons and rows through
//! the constructors and rebuilds a [`FocusRegistry`] from
//! the painted destinations and overlays each frame. What
//! it does not do yet is read [`A11yPrefs`] from the
//! settings entity, so motion and contrast do not follow
//! the user until that lands.

use std::time::Duration;

use gpui::{prelude::*, Orientation, Role, Toggled};

use crate::i18n::{self, Locale};
use crate::theme::{Color, Theme};

// ----------------------------------------------------------------
// Roles, labels, and state
// ----------------------------------------------------------------

/// Tri-state toggle value, mapped to GPUI's `Toggled` in
/// [`A11y::apply`]. `Mixed` is the indeterminate checkbox and the
/// partially-applied formatting toggle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TriState {
    /// Off.
    #[default]
    Off,
    /// On.
    On,
    /// Neither, some of the controlled set is on.
    Mixed,
}

impl TriState {
    /// From a plain boolean.
    #[must_use]
    pub const fn from_bool(on: bool) -> Self {
        if on {
            Self::On
        } else {
            Self::Off
        }
    }

    /// Whether the control reads as on. `Mixed` is not on.
    #[must_use]
    pub const fn is_on(self) -> bool {
        matches!(self, Self::On)
    }

    const fn gpui(self) -> Toggled {
        match self {
            Self::Off => Toggled::False,
            Self::On => Toggled::True,
            Self::Mixed => Toggled::Mixed,
        }
    }
}

/// Layout axis for sliders, splitters, tab lists, and toolbars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    /// Left to right.
    Horizontal,
    /// Top to bottom.
    Vertical,
}

impl Axis {
    const fn gpui(self) -> Orientation {
        match self {
            Self::Horizontal => Orientation::Horizontal,
            Self::Vertical => Orientation::Vertical,
        }
    }
}

/// Live-region urgency for toasts and status lines. `Polite`
/// waits for a pause, `Assertive` interrupts; reserve the latter
/// for failures the user must act on. Own state only for now:
/// the pinned gpui-ce 0.2 exports no `Live` type and no
/// `aria_live` builder to stamp it with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveRegion {
    /// Changes are not announced.
    Off,
    /// Announced at the next pause.
    Polite,
    /// Announced immediately, interrupting.
    Assertive,
}

/// One accessibility node as data: role, name, and every state
/// the spike's surfaces need, built by the constructors below and
/// stamped onto an element by [`A11y::apply`]. Keeping it a plain
/// struct means a surface can be audited ([`A11y::validate`]) and
/// unit-tested without a window, and the render code stays a
/// one-liner per control.
#[derive(Debug, Clone, Default)]
pub struct A11y {
    /// AccessKit role. `None` only for the hidden decorative
    /// node, which must not be reported at all.
    pub role: Option<Role>,
    /// Accessible name. Required for every interactive role.
    pub label: Option<String>,
    /// Supplementary text announced after name, role, and value
    /// (a settings subtitle, a hint). Never repeats the label.
    pub description: Option<String>,
    /// Author identifier for accessibility clients, stable
    /// across runs and unique in the tree. Distinct from the
    /// GPUI element id, which stays internal. Kept as state
    /// only: the pinned gpui-ce 0.2 has no `accessibility_id`
    /// builder, so [`A11y::apply`] cannot stamp it yet.
    pub accessibility_id: Option<String>,
    /// Shortcut assistive technology announces, in the same
    /// spelling the keymap binds. Announces only, binds nothing.
    pub keyshortcuts: Option<String>,
    /// Hide this element from assistive technology: `apply`
    /// stamps nothing, and a role-less node is not reported.
    /// Never set on anything focusable.
    pub hidden: bool,
    /// Report this node as the focused one while a composite
    /// ancestor (menu, listbox) holds keyboard focus.
    pub active_descendant: bool,
    /// Selected state: list item, tab, option.
    pub selected: Option<bool>,
    /// Expanded state: disclosure, tree node, menu trigger.
    pub expanded: Option<bool>,
    /// Toggled state: checkbox, switch, radio, toggle button.
    pub toggled: Option<TriState>,
    /// Disabled state. Kept as state only: the pinned
    /// gpui-ce 0.2 has no `aria_disabled` builder, so the
    /// control must reject input itself and assistive
    /// technology is not told yet.
    pub disabled: Option<bool>,
    /// Text value: input contents, progress readout.
    pub value: Option<String>,
    /// Placeholder read when a text input is empty.
    pub placeholder: Option<String>,
    /// Numeric value with its range and step: slider, meter,
    /// progress. All four travel together or not at all.
    pub numeric: Option<NumericValue>,
    /// Layout axis where the role has one.
    pub orientation: Option<Axis>,
    /// Heading level, 1 is top.
    pub level: Option<usize>,
    /// One-based position within its set, with the set size, so
    /// assistive technology can announce "3 of 5".
    pub position_in_set: Option<usize>,
    /// Size of the set `position_in_set` counts into.
    pub size_of_set: Option<usize>,
    /// Modal dialog: the rest of the window is inert. Kept
    /// as state only; gpui-ce 0.2 has no `aria_modal`.
    pub modal: Option<bool>,
    /// Live-region urgency for changing content. Kept as
    /// state only; gpui-ce 0.2 has no `aria_live`.
    pub live: Option<LiveRegion>,
    /// Announce a live change as a whole instead of the diff.
    /// Kept as state only; gpui-ce 0.2 has no
    /// `aria_live_atomic`.
    pub live_atomic: Option<bool>,
}

/// A numeric value and the range it moves in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumericValue {
    /// Current value.
    pub value: f64,
    /// Smallest value.
    pub min: f64,
    /// Largest value.
    pub max: f64,
    /// Amount one step changes the value, when stepped.
    pub step: Option<f64>,
}

impl A11y {
    /// A node with just a role and a name; chain the `with_`
    /// setters for state, or prefer a constructor below.
    #[must_use]
    pub fn new(role: Role, label: impl Into<String>) -> Self {
        Self { role: Some(role), label: Some(label.into()), ..Self::default() }
    }

    /// Decorative content assistive technology must skip: a
    /// divider glyph, a duplicated avatar initial. The element
    /// still renders and still takes input, so never use this on
    /// anything focusable or clickable.
    #[must_use]
    pub fn decorative() -> Self {
        Self { hidden: true, ..Self::default() }
    }

    /// Attach supplementary description text.
    #[must_use]
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Attach the stable author identifier.
    #[must_use]
    pub fn with_accessibility_id(mut self, id: impl Into<String>) -> Self {
        self.accessibility_id = Some(id.into());
        self
    }

    /// Attach the announced keyboard shortcut.
    #[must_use]
    pub fn with_keyshortcuts(mut self, shortcuts: impl Into<String>) -> Self {
        self.keyshortcuts = Some(shortcuts.into());
        self
    }

    /// Mark disabled (or explicitly enabled).
    #[must_use]
    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = Some(disabled);
        self
    }

    /// Mark selected (or explicitly not).
    #[must_use]
    pub fn with_selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }

    /// Mark expanded (or collapsed).
    #[must_use]
    pub fn with_expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// Set the position within its set: `position` is one-based.
    #[must_use]
    pub fn with_position(mut self, position: usize, size: usize) -> Self {
        self.position_in_set = Some(position);
        self.size_of_set = Some(size);
        self
    }

    /// Stamp this node onto an element that already has an id.
    /// The id is the caller's because it also keys GPUI state
    /// between frames; without it the builders have nothing to
    /// match the accessibility node to.
    pub fn apply<E: StatefulInteractiveElement>(&self, element: E) -> E {
        // The pinned gpui-ce 0.2 has no `aria_hidden`, so a
        // hidden node is kept out of the accessibility tree
        // the way the docs describe for role-less nodes: stamp
        // nothing, and without a role it is not reported.
        if self.hidden {
            return element;
        }
        let mut element = element;
        if let Some(role) = self.role {
            element = element.role(role);
        }
        if let Some(label) = &self.label {
            element = element.aria_label(label.clone());
        }
        if let Some(description) = &self.description {
            element = element.aria_description(description.clone());
        }
        if let Some(shortcuts) = &self.keyshortcuts {
            element = element.aria_keyshortcuts(shortcuts.clone());
        }
        if self.active_descendant {
            element = element.aria_active_descendant();
        }
        if let Some(selected) = self.selected {
            element = element.aria_selected(selected);
        }
        if let Some(expanded) = self.expanded {
            element = element.aria_expanded(expanded);
        }
        if let Some(toggled) = self.toggled {
            element = element.aria_toggled(toggled.gpui());
        }
        if let Some(value) = &self.value {
            element = element.aria_value(value.clone());
        }
        if let Some(placeholder) = &self.placeholder {
            element = element.aria_placeholder(placeholder.clone());
        }
        if let Some(numeric) = self.numeric {
            element = element
                .aria_numeric_value(numeric.value)
                .aria_min_numeric_value(numeric.min)
                .aria_max_numeric_value(numeric.max);
            if let Some(step) = numeric.step {
                element = element.aria_numeric_value_step(step);
            }
        }
        if let Some(axis) = self.orientation {
            element = element.aria_orientation(axis.gpui());
        }
        if let Some(level) = self.level {
            element = element.aria_level(level);
        }
        if let Some(position) = self.position_in_set {
            element = element.aria_position_in_set(position);
        }
        if let Some(size) = self.size_of_set {
            element = element.aria_size_of_set(size);
        }
        element
    }

    /// Whether this node can receive keyboard focus by role.
    /// Structural roles (group, list, heading, label) cannot;
    /// the focus registry rejects them so Tab never lands on a
    /// container that does nothing.
    #[must_use]
    pub fn is_focusable_role(&self) -> bool {
        matches!(
            self.role,
            Some(
                Role::Button
                    | Role::DefaultButton
                    | Role::CheckBox
                    | Role::Switch
                    | Role::RadioButton
                    | Role::Link
                    | Role::TextInput
                    | Role::MultilineTextInput
                    | Role::SearchInput
                    | Role::ComboBox
                    | Role::EditableComboBox
                    | Role::Slider
                    | Role::SpinButton
                    | Role::Tab
                    | Role::MenuItem
                    | Role::MenuItemCheckBox
                    | Role::MenuItemRadio
                    | Role::ListBoxOption
                    | Role::ListItem
                    | Role::TreeItem
            )
        )
    }

    /// Audit this node against the rules the constructors are
    /// supposed to keep. Empty means clean. Surfaces run this in
    /// tests; a finding here is a bug in the surface, not a
    /// runtime state to render around.
    #[must_use]
    pub fn validate(&self) -> Vec<A11yIssue> {
        let mut issues = Vec::new();
        if self.hidden {
            if self.is_focusable_role() {
                issues.push(A11yIssue::HiddenFocusable);
            }
            return issues;
        }
        if self.role.is_none() {
            issues.push(A11yIssue::MissingRole);
        }
        let label = self.label.as_deref().map(str::trim).unwrap_or("");
        if label.is_empty() {
            issues.push(A11yIssue::MissingLabel);
        }
        if let Some(description) = &self.description {
            if !label.is_empty() && description.trim() == label {
                issues.push(A11yIssue::DescriptionRepeatsLabel);
            }
        }
        if let Some(level) = self.level {
            if !(1..=6).contains(&level) {
                issues.push(A11yIssue::HeadingLevelOutOfRange(level));
            }
        }
        if let (Some(position), Some(size)) = (self.position_in_set, self.size_of_set) {
            if position == 0 || position > size {
                issues.push(A11yIssue::PositionOutOfSet { position, size });
            }
        }
        if self.position_in_set.is_some() != self.size_of_set.is_some() {
            issues.push(A11yIssue::PositionWithoutSize);
        }
        if let Some(numeric) = self.numeric {
            if numeric.min > numeric.max
                || numeric.value < numeric.min
                || numeric.value > numeric.max
                || !numeric.value.is_finite()
            {
                issues.push(A11yIssue::NumericOutOfRange);
            }
            if let Some(step) = numeric.step {
                if step <= 0.0 || !step.is_finite() {
                    issues.push(A11yIssue::NumericStepInvalid);
                }
            }
        }
        if self.toggled.is_some()
            && !matches!(
                self.role,
                Some(
                    Role::CheckBox
                        | Role::Switch
                        | Role::RadioButton
                        | Role::Button
                        | Role::MenuItemCheckBox
                        | Role::MenuItemRadio
                )
            )
        {
            issues.push(A11yIssue::ToggledOnWrongRole);
        }
        if self.selected.is_some()
            && !matches!(
                self.role,
                Some(
                    Role::Tab
                        | Role::ListItem
                        | Role::ListBoxOption
                        | Role::TreeItem
                        | Role::Row
                        | Role::Button
                )
            )
        {
            issues.push(A11yIssue::SelectedOnWrongRole);
        }
        if self.live_atomic == Some(true) && self.live.is_none() {
            issues.push(A11yIssue::LiveAtomicWithoutLive);
        }
        issues
    }
}

/// One audit finding from [`A11y::validate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum A11yIssue {
    /// No role: the node is never reported to assistive tech.
    MissingRole,
    /// Interactive or named role without an accessible name.
    MissingLabel,
    /// Description repeats the label and would be read twice.
    DescriptionRepeatsLabel,
    /// Hidden node with a focusable role.
    HiddenFocusable,
    /// Heading level outside 1..=6.
    HeadingLevelOutOfRange(usize),
    /// One-based position outside its set.
    PositionOutOfSet {
        /// The offending position.
        position: usize,
        /// The set size it was counted against.
        size: usize,
    },
    /// Position and size must travel together.
    PositionWithoutSize,
    /// Numeric value outside its range, or non-finite.
    NumericOutOfRange,
    /// Numeric step not positive and finite.
    NumericStepInvalid,
    /// Toggled state on a role that cannot toggle.
    ToggledOnWrongRole,
    /// Selected state on a role that cannot be selected.
    SelectedOnWrongRole,
    /// Atomic live region without a live region.
    LiveAtomicWithoutLive,
}

// Constructors for the controls the shell actually has. Each one
// pins the role and the state fields that belong to it, so a call
// site cannot pair a switch with a selected state or forget the
// position on a tab.

/// A plain button. Icon-only buttons live or die by this label:
/// name the action ("Send message"), not the glyph.
#[must_use]
pub fn button(label: impl Into<String>) -> A11y {
    A11y::new(Role::Button, label)
}

/// The default action of a dialog, announced as such.
#[must_use]
pub fn default_button(label: impl Into<String>) -> A11y {
    A11y::new(Role::DefaultButton, label)
}

/// A button that stays pressed: formatting toggles, filter chips
/// that behave as toggles rather than tabs.
#[must_use]
pub fn toggle_button(label: impl Into<String>, pressed: bool) -> A11y {
    let mut node = button(label);
    node.toggled = Some(TriState::from_bool(pressed));
    node
}

/// A disclosure or menu trigger that opens and closes a surface.
#[must_use]
pub fn disclosure_button(label: impl Into<String>, expanded: bool) -> A11y {
    button(label).with_expanded(expanded)
}

/// A settings switch.
#[must_use]
pub fn switch(label: impl Into<String>, on: bool) -> A11y {
    let mut node = A11y::new(Role::Switch, label);
    node.toggled = Some(TriState::from_bool(on));
    node
}

/// A checkbox, tri-state where the surface needs it.
#[must_use]
pub fn checkbox(label: impl Into<String>, state: TriState) -> A11y {
    let mut node = A11y::new(Role::CheckBox, label);
    node.toggled = Some(state);
    node
}

/// One radio in a group, with its place in the group.
#[must_use]
pub fn radio(label: impl Into<String>, checked: bool, position: usize, size: usize) -> A11y {
    let mut node = A11y::new(Role::RadioButton, label).with_position(position, size);
    node.toggled = Some(TriState::from_bool(checked));
    node
}

/// One tab in a tab list, with its place in the list.
#[must_use]
pub fn tab(label: impl Into<String>, selected: bool, position: usize, size: usize) -> A11y {
    A11y::new(Role::Tab, label).with_selected(selected).with_position(position, size)
}

/// The tab list container. Structural: not focusable itself, the
/// selected tab carries focus.
#[must_use]
pub fn tab_list(label: impl Into<String>) -> A11y {
    let mut node = A11y::new(Role::TabList, label);
    node.orientation = Some(Axis::Horizontal);
    node
}

/// A link that opens a URL or jumps in-app.
#[must_use]
pub fn link(label: impl Into<String>) -> A11y {
    A11y::new(Role::Link, label)
}

/// A heading at `level` (1 is top). Section titles in settings
/// and the drawer, so screen-reader users can skim by heading.
#[must_use]
pub fn heading(label: impl Into<String>, level: usize) -> A11y {
    let mut node = A11y::new(Role::Heading, label);
    node.level = Some(level.clamp(1, 6));
    node
}

/// A named group of related controls: a settings section, the
/// formatting toolbar's button cluster.
#[must_use]
pub fn group(label: impl Into<String>) -> A11y {
    A11y::new(Role::Group, label)
}

/// A toolbar. Structural container; its buttons are the stops.
#[must_use]
pub fn toolbar(label: impl Into<String>, axis: Axis) -> A11y {
    let mut node = A11y::new(Role::Toolbar, label);
    node.orientation = Some(axis);
    node
}

/// A navigation region: the rail.
#[must_use]
pub fn navigation(label: impl Into<String>) -> A11y {
    A11y::new(Role::Navigation, label)
}

/// The main region: the conversation pane.
#[must_use]
pub fn main_region(label: impl Into<String>) -> A11y {
    A11y::new(Role::Main, label)
}

/// A list container: the chat list, a settings list.
#[must_use]
pub fn list(label: impl Into<String>) -> A11y {
    A11y::new(Role::List, label)
}

/// One selectable row in a list, with its place in the list.
#[must_use]
pub fn list_item(label: impl Into<String>, selected: bool, position: usize, size: usize) -> A11y {
    A11y::new(Role::ListItem, label).with_selected(selected).with_position(position, size)
}

/// A listbox container: mention suggestions, a picker.
#[must_use]
pub fn list_box(label: impl Into<String>) -> A11y {
    A11y::new(Role::ListBox, label)
}

/// One option in a listbox. `highlighted` is the active
/// descendant while the container holds keyboard focus.
#[must_use]
pub fn list_box_option(
    label: impl Into<String>,
    selected: bool,
    highlighted: bool,
    position: usize,
    size: usize,
) -> A11y {
    let mut node =
        A11y::new(Role::ListBoxOption, label).with_selected(selected).with_position(position, size);
    node.active_descendant = highlighted;
    node
}

/// A menu container.
#[must_use]
pub fn menu(label: impl Into<String>) -> A11y {
    let mut node = A11y::new(Role::Menu, label);
    node.orientation = Some(Axis::Vertical);
    node
}

/// One menu row. The highlighted row is the active descendant.
#[must_use]
pub fn menu_item(label: impl Into<String>, highlighted: bool) -> A11y {
    let mut node = A11y::new(Role::MenuItem, label);
    node.active_descendant = highlighted;
    node
}

/// A checkable menu row.
#[must_use]
pub fn menu_item_checkbox(label: impl Into<String>, state: TriState, highlighted: bool) -> A11y {
    let mut node = A11y::new(Role::MenuItemCheckBox, label);
    node.toggled = Some(state);
    node.active_descendant = highlighted;
    node
}

/// A modal dialog. Focus is trapped inside while it is open;
/// pair with a [`FocusRegistry`] trap group.
#[must_use]
pub fn dialog(label: impl Into<String>) -> A11y {
    let mut node = A11y::new(Role::Dialog, label);
    node.modal = Some(true);
    node
}

/// A destructive confirmation. Assertive by role: assistive
/// technology announces it on open.
#[must_use]
pub fn alert_dialog(label: impl Into<String>) -> A11y {
    let mut node = A11y::new(Role::AlertDialog, label);
    node.modal = Some(true);
    node
}

/// A single-line text field.
#[must_use]
pub fn text_input(
    label: impl Into<String>,
    value: impl Into<String>,
    placeholder: impl Into<String>,
) -> A11y {
    let mut node = A11y::new(Role::TextInput, label);
    node.value = Some(value.into());
    node.placeholder = Some(placeholder.into());
    node
}

/// The composer: multi-line, value and placeholder carried so
/// assistive technology reads the draft, not just the name.
#[must_use]
pub fn multiline_input(
    label: impl Into<String>,
    value: impl Into<String>,
    placeholder: impl Into<String>,
) -> A11y {
    let mut node = A11y::new(Role::MultilineTextInput, label);
    node.value = Some(value.into());
    node.placeholder = Some(placeholder.into());
    node
}

/// The chat-list search pill.
#[must_use]
pub fn search_input(
    label: impl Into<String>,
    value: impl Into<String>,
    placeholder: impl Into<String>,
) -> A11y {
    let mut node = A11y::new(Role::SearchInput, label);
    node.value = Some(value.into());
    node.placeholder = Some(placeholder.into());
    node
}

/// A slider with its full range, so the value announces as a
/// proportion, not a bare number.
#[must_use]
pub fn slider(label: impl Into<String>, numeric: NumericValue, axis: Axis) -> A11y {
    let mut node = A11y::new(Role::Slider, label);
    node.numeric = Some(numeric);
    node.orientation = Some(axis);
    node
}

/// A progress indicator. `None` numeric is indeterminate.
#[must_use]
pub fn progress(label: impl Into<String>, numeric: Option<NumericValue>) -> A11y {
    let mut node = A11y::new(Role::ProgressIndicator, label);
    node.numeric = numeric;
    node
}

/// An image with a name: a shared photo, a sticker. Images with
/// no information (avatar next to a named row) are
/// [`A11y::decorative`] instead.
#[must_use]
pub fn image(label: impl Into<String>) -> A11y {
    A11y::new(Role::Image, label)
}

/// A status line or toast announced politely: "Message sent",
/// "Reconnecting". Atomic, so the whole line is read.
#[must_use]
pub fn status(label: impl Into<String>) -> A11y {
    let mut node = A11y::new(Role::Status, label);
    node.live = Some(LiveRegion::Polite);
    node.live_atomic = Some(true);
    node
}

/// An alert announced assertively: a send failure, a dropped
/// session. Interrupt sparingly.
#[must_use]
pub fn alert(label: impl Into<String>) -> A11y {
    let mut node = A11y::new(Role::Alert, label);
    node.live = Some(LiveRegion::Assertive);
    node.live_atomic = Some(true);
    node
}

/// Accessible name for a chat-list row, in the surface's
/// locale: the state words resolve through the catalog
/// (`chats.row_pinned`, `chats.row_muted`, and the
/// `conversation.unread_*` pair), never hardcoded English.
/// Unread count, mute, and pin have no AccessKit state, so
/// they are spelled into the name; selection and position
/// stay in state fields where
/// assistive technology announces them itself. The preview is
/// deliberately not in the name: it changes under the user and
/// belongs in the description if anywhere.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn chat_row_label(
    name: &str,
    unread: u32,
    mentioned: bool,
    muted: bool,
    pinned: bool,
    locale: Locale,
) -> String {
    let mut label = name.trim().to_owned();
    if pinned {
        label.push_str(", ");
        label.push_str(i18n::t("chats.row_pinned", locale));
    }
    if muted {
        label.push_str(", ");
        label.push_str(i18n::t("chats.row_muted", locale));
    }
    if let Some(unread) = unread_badge_label(unread, locale) {
        label.push_str(", ");
        label.push_str(&unread);
    }
    if mentioned {
        label.push_str(", ");
        label.push_str(i18n::t("chats.row_mentioned", locale));
    }
    label
}

/// A chat-list row node: name from [`chat_row_label`], preview
/// as description, selection and position as state.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn chat_row(
    name: &str,
    preview: Option<&str>,
    unread: u32,
    mentioned: bool,
    muted: bool,
    pinned: bool,
    selected: bool,
    position: usize,
    size: usize,
    locale: Locale,
) -> A11y {
    let node = list_item(
        chat_row_label(name, unread, mentioned, muted, pinned, locale),
        selected,
        position,
        size,
    );
    match preview.map(str::trim).filter(|p| !p.is_empty()) {
        Some(preview) => node.with_description(preview.to_owned()),
        None => node,
    }
}

/// Accessible name for an unread badge standing alone, for the
/// surfaces where the badge is its own node. `None` at zero:
/// no badge, no node.
#[must_use]
pub fn unread_badge_label(unread: u32, locale: Locale) -> Option<String> {
    match unread {
        0 => None,
        n => Some(i18n::plural(
            "conversation.unread_one",
            "conversation.unread_messages",
            u64::from(n),
            locale,
        )),
    }
}

// ----------------------------------------------------------------
// Focus order registry
// ----------------------------------------------------------------

/// Which region of the shell a focusable control belongs to.
/// Declaration order is Tab order across regions, the painted
/// order: rail first, then the panel (the list, or the
/// settings and business panels replacing it), then the
/// conversation and composer, then the drawer. Dialog and
/// menu sort last because they only exist while open, where
/// a trap scopes traversal to them anyway.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FocusGroup {
    /// Navigation rail.
    Rail,
    /// Chat list panel, search first.
    ChatList,
    /// Settings panel replacing the list.
    Settings,
    /// Conversation header and message actions.
    Conversation,
    /// Composer and its toolbar.
    Composer,
    /// Info drawer.
    Drawer,
    /// Standing toast action and close, after the
    /// drawer they float over and before any menu.
    Toast,
    /// Open menu or popover.
    Menu,
    /// Open account switcher. Trapped while present,
    /// under a dialog: the switcher stands over the
    /// connect screen and the rail alike, so Tab walks
    /// its rows only and never the controls behind it,
    /// while a modal dialog over it still wins.
    AccountSwitcher,
    /// Open modal dialog. Trapped while present.
    Dialog,
}

/// One registered focus stop. The id is the surface's stable
/// string id, the same one it stamps on the element, so the
/// registry and the element tree cannot disagree about identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusEntry {
    /// Stable control id.
    pub id: String,
    /// Accessible name, kept here so a nameless stop is caught
    /// at registration, not by a screen reader.
    pub label: String,
    /// Region the control belongs to.
    pub group: FocusGroup,
    /// Order within the group. Lower tabs first; ties keep
    /// registration order.
    pub order: i32,
    /// Disabled stops are skipped, not removed, so re-enabling
    /// restores the exact place in the order.
    pub enabled: bool,
    /// Hidden stops (collapsed section, closed drawer) are
    /// skipped the same way.
    pub visible: bool,
}

impl FocusEntry {
    /// An enabled, visible stop.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        group: FocusGroup,
        order: i32,
    ) -> Self {
        Self { id: id.into(), label: label.into(), group, order, enabled: true, visible: true }
    }

    /// Whether Tab can land here right now.
    #[must_use]
    pub const fn is_reachable(&self) -> bool {
        self.enabled && self.visible
    }
}

/// Why a registration was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FocusError {
    /// Empty or whitespace id.
    EmptyId,
    /// Empty accessible name.
    EmptyLabel,
}

/// The window's Tab order as data. Surfaces register their stops
/// each frame (registration replaces by id, so re-registering is
/// the update path), and the shell asks for the next or previous
/// stop instead of letting traversal fall out of element order.
/// Pure and window-free: the caller maps the returned id to its
/// focus handle and calls `window.focus`.
#[derive(Debug, Clone, Default)]
pub struct FocusRegistry {
    entries: Vec<FocusEntry>,
}

impl FocusRegistry {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register or replace a stop. Replacing keeps the original
    /// registration slot, so tie-breaking stays stable across
    /// frames even as labels and enabled state change.
    pub fn register(&mut self, entry: FocusEntry) -> Result<(), FocusError> {
        if entry.id.trim().is_empty() {
            return Err(FocusError::EmptyId);
        }
        if entry.label.trim().is_empty() {
            return Err(FocusError::EmptyLabel);
        }
        match self.entries.iter_mut().find(|e| e.id == entry.id) {
            Some(slot) => *slot = entry,
            None => self.entries.push(entry),
        }
        Ok(())
    }

    /// Drop a stop. Returns whether it was registered.
    pub fn unregister(&mut self, id: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.id != id);
        self.entries.len() != before
    }

    /// Drop every stop in a group: a drawer closing, a dialog
    /// dismissing. Returns how many were dropped.
    pub fn clear_group(&mut self, group: FocusGroup) -> usize {
        let before = self.entries.len();
        self.entries.retain(|e| e.group != group);
        before - self.entries.len()
    }

    /// Flip enabled state without disturbing order. Returns
    /// whether the id was registered.
    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> bool {
        match self.entries.iter_mut().find(|e| e.id == id) {
            Some(entry) => {
                entry.enabled = enabled;
                true
            }
            None => false,
        }
    }

    /// Flip visible state without disturbing order.
    pub fn set_visible(&mut self, id: &str, visible: bool) -> bool {
        match self.entries.iter_mut().find(|e| e.id == id) {
            Some(entry) => {
                entry.visible = visible;
                true
            }
            None => false,
        }
    }

    /// The group trapping traversal, when one stands: a
    /// modal dialog first, then the account switcher
    /// under it. Either makes the rest of the window
    /// inert for Tab while it stands open.
    fn trap_group(&self) -> Option<FocusGroup> {
        [FocusGroup::Dialog, FocusGroup::AccountSwitcher]
            .into_iter()
            .find(|group| self.entries.iter().any(|e| e.group == *group && e.is_reachable()))
    }

    /// Whether a reachable stop stands registered under
    /// this id, trap or no trap: a captured focus return
    /// naming a stop behind a modal viewer is live even
    /// though Tab cannot walk to it until the modal
    /// closes, so liveness reads every entry while
    /// traversal reads `ordered`.
    #[must_use]
    pub fn contains_reachable(&self, id: &str) -> bool {
        self.entries.iter().any(|e| e.id == id && e.is_reachable())
    }

    /// Reachable stops in Tab order: group, then order, then
    /// registration. When a trapping group has reachable
    /// stops only its stops are returned, because a modal
    /// makes the rest of the window inert.
    #[must_use]
    pub fn ordered(&self) -> Vec<&FocusEntry> {
        let trap = self.trap_group();
        let mut stops: Vec<(usize, &FocusEntry)> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.is_reachable())
            .filter(|(_, e)| trap.is_none_or(|group| e.group == group))
            .collect();
        stops.sort_by(|(ai, a), (bi, b)| (a.group, a.order, ai).cmp(&(b.group, b.order, bi)));
        stops.into_iter().map(|(_, e)| e).collect()
    }

    /// Ids in Tab order, the shape tests and debug dumps want.
    #[must_use]
    pub fn ordered_ids(&self) -> Vec<&str> {
        self.ordered().iter().map(|e| e.id.as_str()).collect()
    }

    /// First reachable stop, where focus lands when a surface
    /// opens.
    #[must_use]
    pub fn first(&self) -> Option<&FocusEntry> {
        self.ordered().into_iter().next()
    }

    /// Last reachable stop.
    #[must_use]
    pub fn last(&self) -> Option<&FocusEntry> {
        self.ordered().into_iter().last()
    }

    /// The stop after `current`, wrapping at the end. An unknown
    /// or unreachable `current` (focus was on a control that just
    /// closed) resolves to the first stop, never to nothing,
    /// while any stop exists.
    #[must_use]
    pub fn next(&self, current: Option<&str>) -> Option<&FocusEntry> {
        let stops = self.ordered();
        if stops.is_empty() {
            return None;
        }
        match current.and_then(|id| stops.iter().position(|e| e.id == id)) {
            Some(index) => Some(stops[(index + 1) % stops.len()]),
            None => Some(stops[0]),
        }
    }

    /// The stop before `current`, wrapping at the start. An
    /// unknown `current` resolves to the last stop, matching
    /// Shift+Tab entering a surface from below.
    #[must_use]
    pub fn previous(&self, current: Option<&str>) -> Option<&FocusEntry> {
        let stops = self.ordered();
        if stops.is_empty() {
            return None;
        }
        match current.and_then(|id| stops.iter().position(|e| e.id == id)) {
            Some(index) => Some(stops[(index + stops.len() - 1) % stops.len()]),
            None => Some(stops[stops.len() - 1]),
        }
    }

    /// Whether a modal trap is currently in force.
    #[must_use]
    pub fn is_trapped(&self) -> bool {
        self.trap_group().is_some()
    }

    /// Registered stop count, reachable or not.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether nothing is registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

// ----------------------------------------------------------------
// WCAG contrast over the theme tokens
// ----------------------------------------------------------------

/// WCAG 2.x AA ratio for normal text.
pub const CONTRAST_AA_TEXT: f32 = 4.5;
/// WCAG 2.x AA ratio for large text (18 pt, or 14 pt bold).
pub const CONTRAST_AA_LARGE_TEXT: f32 = 3.0;
/// WCAG 2.x AAA ratio for normal text.
pub const CONTRAST_AAA_TEXT: f32 = 7.0;
/// WCAG 2.x AAA ratio for large text.
pub const CONTRAST_AAA_LARGE_TEXT: f32 = 4.5;
/// WCAG 2.x non-text ratio for control boundaries, focus
/// indicators, and meaningful graphics.
pub const CONTRAST_NON_TEXT: f32 = 3.0;

/// Relative luminance of a token color, WCAG 2.x definition:
/// linearize each sRGB channel, then weight. Alpha is ignored;
/// composite first with [`composite_over`] when it matters.
#[must_use]
pub fn relative_luminance(color: Color) -> f32 {
    let channel = |shift: u32| {
        let srgb = ((color.hex >> shift) & 0xff) as f32 / 255.0;
        if srgb <= 0.03928 {
            srgb / 12.92
        } else {
            ((srgb + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

/// A translucent color painted over an opaque ground, the
/// effective color a contrast check must judge: the selection
/// wash and the modal scrim are judged this way, not raw.
#[must_use]
pub fn composite_over(foreground: Color, background: Color) -> Color {
    if foreground.alpha == 255 {
        return Color::opaque(foreground.hex);
    }
    let alpha = f32::from(foreground.alpha) / 255.0;
    let channel = |shift: u32| {
        let fg = ((foreground.hex >> shift) & 0xff) as f32;
        let bg = ((background.hex >> shift) & 0xff) as f32;
        ((fg * alpha + bg * (1.0 - alpha)).round() as u32) << shift
    };
    Color::opaque(channel(16) | channel(8) | channel(0))
}

/// Contrast ratio between a foreground and the ground it sits
/// on, 1.0 (identical) to 21.0 (black on white). A translucent
/// foreground is composited over the ground first.
#[must_use]
pub fn contrast_ratio(foreground: Color, background: Color) -> f32 {
    let fg = relative_luminance(composite_over(foreground, background));
    let bg = relative_luminance(background);
    let (lighter, darker) = if fg >= bg { (fg, bg) } else { (bg, fg) };
    (lighter + 0.05) / (darker + 0.05)
}

/// The strongest WCAG level a ratio reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WcagLevel {
    /// Below AA even for large text.
    Fail,
    /// AA for large text and non-text only.
    AaLarge,
    /// AA for normal text.
    Aa,
    /// AAA for normal text.
    Aaa,
}

impl WcagLevel {
    /// Classify a ratio. `large_text` selects the large-text
    /// thresholds; non-text checks pass `true` because their
    /// floor is the same 3.0.
    #[must_use]
    pub fn of(ratio: f32, large_text: bool) -> Self {
        let (aa, aaa) = if large_text {
            (CONTRAST_AA_LARGE_TEXT, CONTRAST_AAA_LARGE_TEXT)
        } else {
            (CONTRAST_AA_TEXT, CONTRAST_AAA_TEXT)
        };
        if ratio >= aaa {
            Self::Aaa
        } else if ratio >= aa {
            Self::Aa
        } else if ratio >= CONTRAST_AA_LARGE_TEXT {
            Self::AaLarge
        } else {
            Self::Fail
        }
    }
}

/// What a contrast pair is judged as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContrastKind {
    /// Normal text: AA floor 4.5.
    Text,
    /// Large text: AA floor 3.0.
    LargeText,
    /// Focus ring, tick, meaningful icon: floor 3.0.
    NonText,
}

impl ContrastKind {
    /// The AA floor for this kind.
    #[must_use]
    pub const fn required(self) -> f32 {
        match self {
            Self::Text => CONTRAST_AA_TEXT,
            Self::LargeText => CONTRAST_AA_LARGE_TEXT,
            Self::NonText => CONTRAST_NON_TEXT,
        }
    }
}

/// One judged foreground-on-ground pair from the theme.
#[derive(Debug, Clone, PartialEq)]
pub struct ContrastFinding {
    /// Pair name, `foreground on ground` in token vocabulary.
    pub pair: &'static str,
    /// Measured ratio.
    pub ratio: f32,
    /// AA floor the pair is judged against.
    pub required: f32,
    /// Kind the pair was judged as.
    pub kind: ContrastKind,
}

impl ContrastFinding {
    /// Whether the pair clears its AA floor.
    #[must_use]
    pub fn passes(&self) -> bool {
        self.ratio >= self.required
    }

    /// Strongest level reached, for reporting headroom.
    #[must_use]
    pub fn level(&self) -> WcagLevel {
        WcagLevel::of(self.ratio, self.kind != ContrastKind::Text)
    }
}

/// Judge every text and indicator pairing the shell paints, in
/// either scheme. Decorative hairlines and borders are excluded
/// on purpose: they separate surfaces that already differ, carry
/// no information, and sit near 1.2:1 in the native tables by
/// design. One listed pairing is a known native failure, kept
/// in the audit so it stays visible instead of being edited
/// around: faint timestamp text on the outgoing bubble measures
/// about 3.0:1 dark and 4.2:1 light, below the 4.5 text floor.
/// The test suite pins exactly that one failure per scheme, and
/// [`high_contrast_theme`] clears it. Every other pairing must
/// clear AA; a token edit that drops one fails the suite.
#[must_use]
pub fn audit_theme_contrast(theme: Theme) -> Vec<ContrastFinding> {
    let c = theme.colors;
    let pairs: [(&'static str, Color, Color, ContrastKind); 24] = [
        ("text_primary on bg_panel", c.text_primary, c.bg_panel, ContrastKind::Text),
        ("text_primary on bg_app", c.text_primary, c.bg_app, ContrastKind::Text),
        ("text_primary on bg_chat", c.text_primary, c.bg_chat, ContrastKind::Text),
        ("text_primary on bubble_in", c.text_primary, c.bubble_in, ContrastKind::Text),
        ("text_primary on bubble_out", c.text_primary, c.bubble_out, ContrastKind::Text),
        ("text_primary on popup", c.text_primary, c.popup, ContrastKind::Text),
        ("text_primary on context_menu", c.text_primary, c.context_menu, ContrastKind::Text),
        ("text_secondary on bg_panel", c.text_secondary, c.bg_panel, ContrastKind::Text),
        ("text_secondary on bg_chat", c.text_secondary, c.bg_chat, ContrastKind::Text),
        ("text_secondary on popup", c.text_secondary, c.popup, ContrastKind::Text),
        ("text_faint on bg_panel", c.text_faint, c.bg_panel, ContrastKind::Text),
        // Known native failure, see the audit doc comment.
        ("text_faint on bubble_out", c.text_faint, c.bubble_out, ContrastKind::Text),
        ("accent on bg_panel", c.accent, c.bg_panel, ContrastKind::Text),
        ("on_accent on accent", c.on_accent, c.accent, ContrastKind::Text),
        ("badge_text on badge_bg", c.badge_text, c.badge_bg, ContrastKind::Text),
        ("danger on popup", c.danger, c.popup, ContrastKind::Text),
        ("danger on bg_panel", c.danger, c.bg_panel, ContrastKind::Text),
        ("on_danger on danger", c.on_danger, c.danger, ContrastKind::Text),
        ("system_text on system_chip", c.system_text, c.system_chip, ContrastKind::Text),
        (
            "notice_business_text on notice_business",
            c.notice_business_text,
            c.notice_business,
            ContrastKind::Text,
        ),
        (
            "notice_system_text on notice_system",
            c.notice_system_text,
            c.notice_system,
            ContrastKind::Text,
        ),
        ("focus_ring on bg_panel", c.focus_ring, c.bg_panel, ContrastKind::NonText),
        ("focus_ring on bg_app", c.focus_ring, c.bg_app, ContrastKind::NonText),
        ("tick_read on bubble_out", c.tick_read, c.bubble_out, ContrastKind::NonText),
    ];
    pairs
        .into_iter()
        .map(|(pair, fg, bg, kind)| ContrastFinding {
            pair,
            ratio: contrast_ratio(fg, bg),
            required: kind.required(),
            kind,
        })
        .collect()
}

/// The failing pairs of a theme audit, empty when the theme is
/// clean. The shape a settings or debug surface reports.
#[must_use]
pub fn contrast_failures(theme: Theme) -> Vec<ContrastFinding> {
    audit_theme_contrast(theme).into_iter().filter(|f| !f.passes()).collect()
}

// ----------------------------------------------------------------
// Touch targets
// ----------------------------------------------------------------

/// Smallest hit area a control may answer on, in logical
/// pixels, per dimension. The rail buttons and header avatar
/// already sit at 40; anything smaller grows its hit area to
/// this floor even when the painted glyph stays compact. WCAG
/// 2.5.8 AA asks 24 and 2.5.5 AAA asks 44; 40 is the floor the
/// native geometry already meets, so it is the floor enforced.
pub const TOUCH_TARGET_MIN: f32 = 40.0;

/// One control's painted size, audited against the floor.
#[derive(Debug, Clone, PartialEq)]
pub struct TouchTarget {
    /// Stable control id.
    pub id: String,
    /// Accessible name, so a finding reads as a control, not a
    /// rectangle.
    pub label: String,
    /// Painted width in logical pixels.
    pub width: f32,
    /// Painted height in logical pixels.
    pub height: f32,
}

impl TouchTarget {
    /// A target at a painted size.
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>, width: f32, height: f32) -> Self {
        Self { id: id.into(), label: label.into(), width, height }
    }

    /// Whether both dimensions clear the floor. Non-finite sizes
    /// never clear it.
    #[must_use]
    pub fn passes(&self) -> bool {
        self.width.is_finite()
            && self.height.is_finite()
            && self.width >= TOUCH_TARGET_MIN
            && self.height >= TOUCH_TARGET_MIN
    }

    /// The hit area to actually answer on: painted size grown to
    /// the floor per dimension. The glyph does not move; padding
    /// or an expanded hitbox absorbs the difference.
    #[must_use]
    pub fn hit_area(&self) -> (f32, f32) {
        (grow_to_floor(self.width), grow_to_floor(self.height))
    }

    /// Padding to add per side so the hit area reaches the
    /// floor, `(horizontal, vertical)`. Zero when already there.
    #[must_use]
    pub fn padding_to_floor(&self) -> (f32, f32) {
        let (w, h) = self.hit_area();
        ((w - sane(self.width)) / 2.0, (h - sane(self.height)) / 2.0)
    }
}

fn sane(value: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

fn grow_to_floor(value: f32) -> f32 {
    sane(value).max(TOUCH_TARGET_MIN)
}

/// One undersized control from [`audit_touch_targets`].
#[derive(Debug, Clone, PartialEq)]
pub struct TouchTargetFinding {
    /// The offending target.
    pub target: TouchTarget,
    /// Hit area it must grow to.
    pub required_hit_area: (f32, f32),
}

/// Audit a surface's controls against the 40 floor. Returns
/// only the failures; an empty result is the pass condition a
/// surface test asserts.
#[must_use]
pub fn audit_touch_targets(targets: &[TouchTarget]) -> Vec<TouchTargetFinding> {
    targets
        .iter()
        .filter(|t| !t.passes())
        .map(|t| TouchTargetFinding { target: t.clone(), required_hit_area: t.hit_area() })
        .collect()
}

// ----------------------------------------------------------------
// Reduced motion and high contrast preferences
// ----------------------------------------------------------------

/// What the platform reports about the user's system settings.
/// `None` is unknown, not off: the platform layer fills these
/// when it learns them, and resolution treats unknown as no
/// opinion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OsHints {
    /// System reduced-motion setting.
    pub reduced_motion: Option<bool>,
    /// System high-contrast setting.
    pub high_contrast: Option<bool>,
}

/// The in-app accessibility settings. `None` follows the system;
/// an explicit choice always wins over the system hint, in both
/// directions, because a user who turned motion back on in-app
/// meant it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct A11yOverrides {
    /// In-app reduced-motion choice.
    pub reduced_motion: Option<bool>,
    /// In-app high-contrast choice.
    pub high_contrast: Option<bool>,
}

/// Resolved preferences the shell renders with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct A11yPrefs {
    /// Suppress non-essential animation: transitions jump to
    /// their end state, stagger collapses, looping motion stops.
    pub reduced_motion: bool,
    /// Strengthen text, borders, and the focus ring past the
    /// native tables via [`high_contrast_theme`].
    pub high_contrast: bool,
}

impl A11yPrefs {
    /// Resolve overrides over system hints over defaults (off).
    #[must_use]
    pub const fn resolve(overrides: A11yOverrides, os: OsHints) -> Self {
        Self {
            reduced_motion: pick(overrides.reduced_motion, os.reduced_motion),
            high_contrast: pick(overrides.high_contrast, os.high_contrast),
        }
    }

    /// Duration an animation actually runs for. Reduced motion
    /// is zero, not merely faster: a shortened slide is still a
    /// slide. Essential motion (a progress indicator) does not
    /// go through here.
    #[must_use]
    pub fn motion_duration(&self, base: Duration) -> Duration {
        if self.reduced_motion {
            Duration::ZERO
        } else {
            base
        }
    }

    /// Delay before item `index` of a staggered entrance.
    /// Reduced motion removes the stagger entirely.
    #[must_use]
    pub fn stagger_delay(&self, index: usize, step: Duration) -> Duration {
        if self.reduced_motion {
            Duration::ZERO
        } else {
            step.saturating_mul(u32::try_from(index).unwrap_or(u32::MAX))
        }
    }

    /// Whether a decorative or looping animation may run at all.
    #[must_use]
    pub const fn allows_decorative_motion(&self) -> bool {
        !self.reduced_motion
    }

    /// The theme to paint with: the native table, or its
    /// high-contrast strengthening when requested.
    #[must_use]
    pub fn theme(&self, theme: Theme) -> Theme {
        if self.high_contrast {
            high_contrast_theme(theme)
        } else {
            theme
        }
    }

    /// Focus ring geometry. High contrast thickens the ring;
    /// the color already clears the non-text floor in both
    /// schemes and the strengthening keeps it that way.
    #[must_use]
    pub fn focus_ring(&self, theme: Theme) -> FocusRingSpec {
        FocusRingSpec {
            width: if self.high_contrast { 3.0 } else { 2.0 },
            color: self.theme(theme).colors.focus_ring,
            offset: 2.0,
        }
    }
}

const fn pick(override_value: Option<bool>, os_value: Option<bool>) -> bool {
    match override_value {
        Some(value) => value,
        None => match os_value {
            Some(value) => value,
            None => false,
        },
    }
}

/// Focus indicator geometry for a control.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FocusRingSpec {
    /// Ring thickness in logical pixels.
    pub width: f32,
    /// Ring color from the (possibly strengthened) theme.
    pub color: Color,
    /// Gap between control edge and ring.
    pub offset: f32,
}

/// The high-contrast strengthening of a native theme: secondary
/// and faint text step toward primary, borders and hairlines
/// become visible structure instead of decoration, the selection
/// wash deepens, and the focus ring steps toward primary so it
/// separates from the accent fills it can land on. Surfaces and
/// bubbles keep their native values; only ink and structure
/// move, so the layout reads as the same app, louder.
#[must_use]
pub fn high_contrast_theme(theme: Theme) -> Theme {
    let mut theme = theme;
    let primary = theme.colors.text_primary;
    let c = &mut theme.colors;
    c.text_secondary = c.text_secondary.mix(primary, 0.45);
    c.text_faint = c.text_faint.mix(primary, 0.55);
    c.border = c.border.mix(primary, 0.35);
    c.hairline = c.hairline.mix(primary, 0.35);
    c.focus_ring = c.focus_ring.mix(primary, 0.25);
    c.selection = Color::with_alpha(c.selection.hex, 160);
    theme
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Scheme;

    #[test]
    fn constructors_pin_role_and_state() {
        let node = switch("Notifications", true);
        assert!(matches!(node.role, Some(Role::Switch)));
        assert_eq!(node.toggled, Some(TriState::On));
        assert!(node.validate().is_empty());

        let node = tab("Chats", true, 1, 4);
        assert!(matches!(node.role, Some(Role::Tab)));
        assert_eq!(node.selected, Some(true));
        assert_eq!(node.position_in_set, Some(1));
        assert_eq!(node.size_of_set, Some(4));
        assert!(node.validate().is_empty());

        let node = checkbox("Select all", TriState::Mixed);
        assert_eq!(node.toggled, Some(TriState::Mixed));
        assert!(node.validate().is_empty());

        assert!(dialog("Delete chat?").modal == Some(true));
        assert!(status("Message sent").live == Some(LiveRegion::Polite));
        assert!(alert("Message failed").live == Some(LiveRegion::Assertive));
        assert!(A11y::decorative().hidden);
        assert!(!group("Privacy").is_focusable_role());
        assert!(button("Send message").is_focusable_role());
    }

    #[test]
    fn validate_catches_the_real_mistakes() {
        let mut node = button("  ");
        assert_eq!(node.validate(), vec![A11yIssue::MissingLabel]);

        node = button("Save").with_description("Save");
        assert_eq!(node.validate(), vec![A11yIssue::DescriptionRepeatsLabel]);

        node = A11y::decorative();
        node.role = Some(Role::Button);
        assert_eq!(node.validate(), vec![A11yIssue::HiddenFocusable]);

        node = heading("Privacy", 9);
        assert!(node.validate().is_empty(), "constructor clamps the level");
        node.level = Some(9);
        assert_eq!(node.validate(), vec![A11yIssue::HeadingLevelOutOfRange(9)]);

        node = tab("Calls", false, 5, 4);
        assert_eq!(node.validate(), vec![A11yIssue::PositionOutOfSet { position: 5, size: 4 }]);

        node = slider(
            "Volume",
            NumericValue { value: 11.0, min: 0.0, max: 10.0, step: Some(1.0) },
            Axis::Horizontal,
        );
        assert_eq!(node.validate(), vec![A11yIssue::NumericOutOfRange]);

        node = A11y::new(Role::Label, "Chats");
        node.toggled = Some(TriState::On);
        assert_eq!(node.validate(), vec![A11yIssue::ToggledOnWrongRole]);
    }

    #[test]
    fn chat_row_label_spells_only_what_state_cannot() {
        assert_eq!(chat_row_label("Ana", 0, false, false, false, Locale::En), "Ana");
        assert_eq!(
            chat_row_label("Ana", 1, false, false, false, Locale::En),
            "Ana, 1 unread message"
        );
        assert_eq!(
            chat_row_label("Ana", 3, false, true, true, Locale::En),
            "Ana, pinned, muted, 3 unread messages"
        );
        // The Indonesian name carries no English state word.
        assert_eq!(
            chat_row_label("Ana", 3, false, true, true, Locale::Id),
            "Ana, disematkan, dibisukan, 3 pesan belum dibaca"
        );
        assert_eq!(
            chat_row_label("Ana", 1, false, false, false, Locale::Id),
            "Ana, 1 pesan belum dibaca"
        );
        assert_eq!(unread_badge_label(0, Locale::En), None);
        assert_eq!(unread_badge_label(2, Locale::En).as_deref(), Some("2 unread messages"));
        assert_eq!(unread_badge_label(2, Locale::Id).as_deref(), Some("2 pesan belum dibaca"));

        let row = chat_row(
            "Ana",
            Some("See you at nine"),
            2,
            true,
            false,
            false,
            true,
            1,
            10,
            Locale::En,
        );
        assert_eq!(row.label.as_deref(), Some("Ana, 2 unread messages, mentioned"));
        assert_eq!(row.description.as_deref(), Some("See you at nine"));
        assert_eq!(row.selected, Some(true));
        assert!(row.validate().is_empty());
    }

    fn registry() -> FocusRegistry {
        let mut registry = FocusRegistry::new();
        for entry in [
            FocusEntry::new("composer", "Message composer", FocusGroup::Composer, 0),
            FocusEntry::new("rail-chats", "Chats", FocusGroup::Rail, 0),
            FocusEntry::new("search", "Search chats", FocusGroup::ChatList, 0),
            FocusEntry::new("rail-settings", "Settings", FocusGroup::Rail, 1),
            FocusEntry::new("chat-ana", "Ana", FocusGroup::ChatList, 1),
        ] {
            registry.register(entry).expect("valid entry");
        }
        registry
    }

    #[test]
    fn focus_order_is_group_then_order_then_registration() {
        let registry = registry();
        assert_eq!(
            registry.ordered_ids(),
            vec!["rail-chats", "rail-settings", "search", "chat-ana", "composer"]
        );
        assert_eq!(registry.next(Some("rail-settings")).map(|e| e.id.as_str()), Some("search"));
        assert_eq!(registry.next(Some("composer")).map(|e| e.id.as_str()), Some("rail-chats"));
        assert_eq!(registry.previous(Some("rail-chats")).map(|e| e.id.as_str()), Some("composer"));
        // Focus was on something that closed: land somewhere real.
        assert_eq!(registry.next(Some("gone")).map(|e| e.id.as_str()), Some("rail-chats"));
        assert_eq!(registry.previous(None).map(|e| e.id.as_str()), Some("composer"));
    }

    #[test]
    fn focus_registry_skips_unreachable_and_traps_dialogs() {
        let mut registry = registry();
        registry.set_enabled("search", false);
        registry.set_visible("chat-ana", false);
        assert_eq!(registry.ordered_ids(), vec!["rail-chats", "rail-settings", "composer"]);

        registry
            .register(FocusEntry::new("dialog-cancel", "Cancel", FocusGroup::Dialog, 0))
            .expect("valid entry");
        registry
            .register(FocusEntry::new("dialog-delete", "Delete", FocusGroup::Dialog, 1))
            .expect("valid entry");
        assert!(registry.is_trapped());
        assert_eq!(registry.ordered_ids(), vec!["dialog-cancel", "dialog-delete"]);
        // Liveness reads past the trap: the stops behind
        // the dialog stand registered, the unreachable
        // ones do not.
        assert!(registry.contains_reachable("composer"));
        assert!(!registry.contains_reachable("search"));
        assert!(!registry.contains_reachable("gone"));
        assert_eq!(
            registry.next(Some("dialog-delete")).map(|e| e.id.as_str()),
            Some("dialog-cancel"),
            "trap wraps inside the dialog"
        );

        assert_eq!(registry.clear_group(FocusGroup::Dialog), 2);
        assert!(!registry.is_trapped());
        assert_eq!(registry.first().map(|e| e.id.as_str()), Some("rail-chats"));

        // The account switcher traps under a dialog: its
        // rows alone walk while it stands over the connect
        // screen, and a dialog over it wins the trap.
        registry
            .register(FocusEntry::new(
                "account-switch-gpui-2",
                "Work",
                FocusGroup::AccountSwitcher,
                0,
            ))
            .expect("valid entry");
        registry
            .register(FocusEntry::new("account-quit", "Quit", FocusGroup::AccountSwitcher, 1))
            .expect("valid entry");
        assert!(registry.is_trapped());
        assert_eq!(registry.ordered_ids(), vec!["account-switch-gpui-2", "account-quit"]);
        registry
            .register(FocusEntry::new("crash-close", "Close", FocusGroup::Dialog, 0))
            .expect("valid entry");
        assert_eq!(registry.ordered_ids(), vec!["crash-close"], "the dialog trap wins");
    }

    #[test]
    fn focus_registration_replaces_and_refuses_nameless_stops() {
        let mut registry = registry();
        registry
            .register(FocusEntry::new("search", "Search or start a chat", FocusGroup::ChatList, 0))
            .expect("replace is an update");
        assert_eq!(registry.len(), 5);
        assert_eq!(registry.ordered()[2].label, "Search or start a chat");

        assert_eq!(
            registry.register(FocusEntry::new("", "Chats", FocusGroup::Rail, 0)),
            Err(FocusError::EmptyId)
        );
        assert_eq!(
            registry.register(FocusEntry::new("rail-x", " ", FocusGroup::Rail, 0)),
            Err(FocusError::EmptyLabel)
        );
        assert!(registry.unregister("search"));
        assert!(!registry.unregister("search"));
    }

    #[test]
    fn contrast_math_matches_wcag_reference_points() {
        let black = Color::opaque(0x000000);
        let white = Color::opaque(0xffffff);
        assert!((contrast_ratio(black, white) - 21.0).abs() < 0.01);
        assert!((contrast_ratio(white, white) - 1.0).abs() < 0.001);
        assert!((relative_luminance(white) - 1.0).abs() < 0.001);
        assert!(relative_luminance(black).abs() < 0.001);
        // Order does not matter.
        assert!((contrast_ratio(black, white) - contrast_ratio(white, black)).abs() < 0.001);
        // A translucent wash is judged composited, not raw.
        let wash = Color::with_alpha(0x000000, 128);
        let ratio = contrast_ratio(wash, white);
        assert!(ratio > 3.0 && ratio < 5.0, "half-black on white, got {ratio}");

        assert_eq!(WcagLevel::of(4.5, false), WcagLevel::Aa);
        assert_eq!(WcagLevel::of(7.0, false), WcagLevel::Aaa);
        assert_eq!(WcagLevel::of(3.0, false), WcagLevel::AaLarge);
        assert_eq!(WcagLevel::of(2.9, true), WcagLevel::Fail);
    }

    #[test]
    fn native_schemes_clear_aa_except_the_known_timestamp_pair() {
        for scheme in [Scheme::Dark, Scheme::Light] {
            let theme = Theme::for_scheme(scheme);
            let findings = audit_theme_contrast(theme);
            assert_eq!(findings.len(), 24);
            let failures = contrast_failures(theme);
            assert_eq!(failures.len(), 1, "{scheme:?} failures: {failures:?}");
            assert_eq!(failures[0].pair, "text_faint on bubble_out");
            assert!(failures[0].ratio < CONTRAST_AA_TEXT);
        }
        // The tightest native pairing is light faint text; pin
        // its headroom so a token drift is visible, not silent.
        let light = Theme::light().colors;
        let faint = contrast_ratio(light.text_faint, light.bg_panel);
        assert!((CONTRAST_AA_TEXT..5.0).contains(&faint), "faint on panel {faint}");
    }

    #[test]
    fn touch_targets_enforce_the_forty_floor() {
        let rail = TouchTarget::new("rail-chats", "Chats", 40.0, 40.0);
        assert!(rail.passes());
        assert_eq!(rail.padding_to_floor(), (0.0, 0.0));

        let icon = TouchTarget::new("composer-emoji", "Emoji", 24.0, 24.0);
        assert!(!icon.passes());
        assert_eq!(icon.hit_area(), (40.0, 40.0));
        assert_eq!(icon.padding_to_floor(), (8.0, 8.0));

        // Wide but short still fails: both dimensions count.
        let chip = TouchTarget::new("filter-unread", "Unread", 72.0, 32.0);
        assert!(!chip.passes());
        assert_eq!(chip.hit_area(), (72.0, 40.0));

        let broken = TouchTarget::new("broken", "Broken", f32::NAN, 40.0);
        assert!(!broken.passes());
        assert_eq!(broken.hit_area(), (40.0, 40.0));

        let findings = audit_touch_targets(&[rail, icon, chip]);
        assert_eq!(findings.len(), 2);
        assert_eq!(findings[0].target.id, "composer-emoji");
    }

    #[test]
    fn prefs_resolve_override_over_os_over_default() {
        let os = OsHints { reduced_motion: Some(true), high_contrast: None };
        let prefs = A11yPrefs::resolve(A11yOverrides::default(), os);
        assert!(prefs.reduced_motion);
        assert!(!prefs.high_contrast);

        // An explicit in-app choice beats the system, both ways.
        let overrides = A11yOverrides { reduced_motion: Some(false), high_contrast: Some(true) };
        let prefs = A11yPrefs::resolve(overrides, os);
        assert!(!prefs.reduced_motion);
        assert!(prefs.high_contrast);

        let prefs = A11yPrefs::resolve(A11yOverrides::default(), OsHints::default());
        assert_eq!(prefs, A11yPrefs::default());
    }

    #[test]
    fn reduced_motion_zeroes_animation_not_just_speeds_it() {
        let calm = A11yPrefs { reduced_motion: true, high_contrast: false };
        assert_eq!(calm.motion_duration(Duration::from_millis(300)), Duration::ZERO);
        assert_eq!(calm.stagger_delay(5, Duration::from_millis(40)), Duration::ZERO);
        assert!(!calm.allows_decorative_motion());

        let full = A11yPrefs::default();
        assert_eq!(full.motion_duration(Duration::from_millis(300)), Duration::from_millis(300));
        assert_eq!(full.stagger_delay(3, Duration::from_millis(40)), Duration::from_millis(120));
        assert!(full.allows_decorative_motion());
    }

    #[test]
    fn high_contrast_strengthens_ink_and_keeps_aa() {
        for scheme in [Scheme::Dark, Scheme::Light] {
            let base = Theme::for_scheme(scheme);
            let strong = high_contrast_theme(base);
            // Surfaces stay native; ink and structure move.
            assert_eq!(strong.colors.bg_panel, base.colors.bg_panel);
            assert_eq!(strong.colors.bubble_out, base.colors.bubble_out);
            assert_ne!(strong.colors.text_faint, base.colors.text_faint);
            assert_ne!(strong.colors.border, base.colors.border);
            assert_eq!(strong.colors.selection.alpha, 160);

            let before = contrast_ratio(base.colors.text_faint, base.colors.bg_panel);
            let after = contrast_ratio(strong.colors.text_faint, strong.colors.bg_panel);
            assert!(after > before, "{scheme:?} faint {before} to {after}");
            let border = contrast_ratio(strong.colors.border, strong.colors.bg_panel);
            assert!(border > contrast_ratio(base.colors.border, base.colors.bg_panel));
            assert!(contrast_failures(strong).is_empty(), "{scheme:?} strengthened");
        }

        let prefs = A11yPrefs { reduced_motion: false, high_contrast: true };
        assert_eq!(prefs.focus_ring(Theme::dark()).width, 3.0);
        assert_eq!(A11yPrefs::default().focus_ring(Theme::dark()).width, 2.0);
        assert_eq!(prefs.theme(Theme::dark()), high_contrast_theme(Theme::dark()));
    }
}

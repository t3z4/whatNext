//! Chat list panel: the 440 pt native list column.
//!
//! Anatomy ported from the settled egui shell
//! (`crates/app/src/chatlist/` plus the shared list-row, chip,
//! search-pill and entry-row widgets in ui-kit), not invented:
//! panel inset 16, semibold 22 title with the green new-chat disc
//! and kebab at the right edge, 40 pt search pill, one 28 pt
//! filter-chip row (All, Unread, Favorites, Groups, counted
//! labels), the 44 pt Archived entry row on the plain list only,
//! then the rows. Filter `Archived` is a destination, not a chip:
//! the header swaps to a back chevron plus title, the search pill
//! and chip row leave, and the archived explainer stands above
//! the rows, exactly the egui filtered construction.
//!
//! Rows render through GPUI's variable-height `list` (docs.rs
//! gpui-ce, lists-and-scrolling guide): a plain row is
//! [`ROW_H`] tall and a community subgroup row carrying its
//! parent line is [`PARENT_ROW_H`] tall, the egui three-line
//! construction, so one height cannot serve both. The
//! callback builds only the viewport plus overdraw, and the
//! caller-owned [`ChatListState`] keeps the list state across
//! frames, synced to the row sequence's identity and parent
//! flags each render the way the guide requires. Row data is
//! snapshotted into owned [`RowData`] once per render because
//! the `list` callback runs during layout, after the model
//! borrow has ended; the snapshot is shared into the callback
//! with `Rc`, so a frame clones strings once per visible-model
//! row, never per painted row.
//!
//! The facade is one render function plus one action enum. The
//! caller entity owns the model, the theme scheme and
//! [`ChatListState`]; every interaction reports back as a
//! [`ChatListAction`] through a plain function pointer, the same
//! ownership contract as `primitives`. Text editing in the search
//! pill belongs to the caller (the composer module owns editors);
//! the pill paints the query, offers the native clear disc, and
//! reports [`ChatListAction::FocusSearch`].
//!
//! Honesty notes: icons paint through the `icons` facade (WDS
//! SVG for ChatPlus, Material glyphs for the rest), core strings
//! resolve through `i18n` for the caller's locale, interactive
//! nodes carry `a11y` roles and labels, the avatar paints
//! through the shared avatar facade (a delivered photo as
//! itself, otherwise the native default form, the Meta AI
//! gradient flower included),
//! a standing search query marks its matches in the accent
//! ink on the title and the preview alone, the egui
//! `paint_highlighted` rule (typing and draft lines and the
//! community parent line stay unmarked),
//! hover and selected washes are derived from the theme rungs by
//! [`row_washes`] because the theme table carries no dedicated
//! row-wash tokens (UNVERIFIED against a native capture), and
//! font weights need the bundled families registered before the
//! medium/semibold steps paint as measured.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{
    canvas, div, list, prelude::*, px, Context, Div, FontWeight, HighlightStyle, Stateful,
    StyledText, WeakEntity,
};

use crate::a11y;
use crate::business::label_tag_pill;
use crate::i18n::{self, Locale};
use crate::icons::{self, Icon};
use crate::model::{
    format_clock, format_day_label, Chat, ChatFilter, ChatId, DemoModel, MessageStatus, Sender,
};
use crate::rowmenu::{self, BulkAction, ChatSelection};
use crate::theme::{Color, Theme};

/// Chat row height. The theme's 49 pt list avatar plus the
/// native vertical breathing room; the egui shell's compact pass
/// (64 pt row, 44 pt avatar) is superseded here by the theme
/// layout table this rewrite slices against.
pub const ROW_H: f32 = 72.0;
/// Parent-line row height: a community subgroup carries its
/// community's name as a line above its own, with the
/// timestamp on that line and the badge stack risen to the
/// title line (the native three-line arrangement). The egui
/// row stands 81 against its 64 plain row; the theme's plain
/// row stands 8 taller than the egui one, so the parent row
/// keeps the egui 17 pt step over [`ROW_H`].
pub const PARENT_ROW_H: f32 = ROW_H + 17.0;
/// Archived entry row height: one line, no snippet slot
/// (ui-kit `ENTRY_ROW_H`).
pub const ENTRY_ROW_H: f32 = 44.0;
/// Filter chip height (ui-kit `CHIP_HEIGHT`).
pub const CHIP_H: f32 = 28.0;
/// Unread badge height and minimum width (ui-kit `BADGE_HEIGHT`).
pub const BADGE_H: f32 = 20.0;
/// Header action disc diameter (new chat, kebab).
const HEADER_DISC: f32 = 40.0;
/// Text column offset from the row's left edge (ui-kit `TEXT_X`):
/// the 49 pt avatar ends at 56.5, the text starts at 68.
const TEXT_X: f32 = 68.0;
/// The hover chevron's square, the egui `hover_menu_rect`
/// measure, and the snippet reserve it keeps: the square
/// ends 4 pt short of the row's right edge, so its left
/// edge stands 32 pt short, and the preview truncates
/// 6 pt short of that, 38 pt short of the row's right
/// edge, the egui right limit while the chevron stands.
pub const CHEVRON_SIZE: f32 = 28.0;
/// The preview truncation reserve while the chevron stands.
pub const CHEVRON_RESERVE: f32 = 38.0;

/// Focus stop ids for the header kebab and the selection
/// bar, the same strings the elements stamp, so the
/// shell registry, the painted ring and the keyboard
/// activation cannot disagree about identity.
pub const FOCUS_KEBAB: &str = "chat-list-menu";
/// The selection bar's close stop.
pub const FOCUS_SELECTION_CLOSE: &str = "chat-list-selection-close";
/// The selection bar's archive stop.
pub const FOCUS_SELECTION_ARCHIVE: &str = "chat-list-selection-archive";
/// The selection bar's mute stop.
pub const FOCUS_SELECTION_MUTE: &str = "chat-list-selection-mute";
/// The selection bar's mark-read stop.
pub const FOCUS_SELECTION_READ: &str = "chat-list-selection-read";
/// The selection bar's delete stop.
pub const FOCUS_SELECTION_DELETE: &str = "chat-list-selection-delete";
/// The row list's own stop.
pub const FOCUS_LIST: &str = "chat-list";

/// The action one header or selection-bar focus stop
/// activates on Enter or Space, the keyboard door to the
/// same picks the pointer makes. `None` for any other
/// stop, the row list included: its Enter opens or
/// toggles the focused row through the list walk.
#[must_use]
pub fn control_action(stop: &str) -> Option<ChatListAction> {
    match stop {
        FOCUS_KEBAB => Some(ChatListAction::OpenMenu),
        FOCUS_SELECTION_CLOSE => Some(ChatListAction::SelectionClose),
        FOCUS_SELECTION_ARCHIVE => Some(ChatListAction::SelectionBulk(BulkAction::Archive)),
        FOCUS_SELECTION_MUTE => Some(ChatListAction::SelectionBulk(BulkAction::Mute)),
        FOCUS_SELECTION_READ => Some(ChatListAction::SelectionBulk(BulkAction::MarkRead)),
        FOCUS_SELECTION_DELETE => Some(ChatListAction::SelectionBulk(BulkAction::Delete)),
        _ => None,
    }
}

/// The focus stop one selection-bar bulk action stands
/// on, so a pointer pick and the keyboard record agree.
#[must_use]
pub fn bulk_focus_stop(action: BulkAction) -> &'static str {
    match action {
        BulkAction::Archive => FOCUS_SELECTION_ARCHIVE,
        BulkAction::Mute => FOCUS_SELECTION_MUTE,
        BulkAction::MarkRead => FOCUS_SELECTION_READ,
        BulkAction::Delete => FOCUS_SELECTION_DELETE,
    }
}

/// Where the hover chevron stands inside the snippet
/// line: absolute at its right end, ending 4 pt short of
/// the row's right edge (the text column pads 6, so 2 pt
/// past the line's right edge) and centred on the line,
/// overlaying the pin and badge end exactly as the egui
/// `hover_menu_rect` overlays them. Returns the right
/// and top offsets; the chevron never stands in flow, so
/// its 28 pt square cannot raise the text column or
/// shift the title when it appears.
#[must_use]
pub fn chevron_offsets(snippet_height: f32) -> (f32, f32) {
    (-2.0, (snippet_height - CHEVRON_SIZE) / 2.0)
}

/// Caller-owned list state: the variable-height list state
/// that must survive across frames for `list` to keep its
/// position and measured row heights.
#[derive(Debug, Default)]
pub struct ChatListState {
    /// Scroll position and measured heights of the row list.
    pub scroll: crate::r#virtual::VariableScroll,
    /// The row under the pointer, whose hover chevron
    /// stands (the native visible door to the row menu).
    pub hovered: Option<ChatId>,
    /// The keyboard-focused row, whose focus ring stands
    /// and whose menu the Menu key opens.
    pub focused: Option<ChatId>,
    /// The row list's painted top edge in window points,
    /// captured each frame: the keyboard walk's page size
    /// reads the real chrome height (the Archived explainer
    /// wraps), never a flat estimate. Zero until the first
    /// paint.
    pub rows_top: Rc<Cell<f32>>,
    /// Each painted row's bottom edge in window points,
    /// captured at prepaint: the Menu key anchors its menu
    /// under the focused row's real bottom, parent-line rows
    /// standing taller than plain ones, never an index times
    /// one height estimate.
    pub row_bottoms: Rc<RefCell<BTreeMap<ChatId, f32>>>,
}

impl ChatListState {
    /// A list scrolled to the top.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Scroll the row at `index` into view with the
    /// least movement, the keyboard walk's landing: a
    /// row already fully visible does not move the list.
    pub fn reveal(&self, index: usize) {
        self.scroll.reveal(index);
    }

    /// The painted bottom edge of `id`'s row in window
    /// points, when a frame has captured it.
    #[must_use]
    pub fn row_bottom(&self, id: ChatId) -> Option<f32> {
        self.row_bottoms.borrow().get(&id).copied()
    }

    /// The painted row-list top, when a frame has
    /// captured it.
    #[must_use]
    pub fn rows_top(&self) -> Option<f32> {
        let top = self.rows_top.get();
        (top > 0.0).then_some(top)
    }
}

/// Everything the panel can ask its owner to do. The owner
/// applies the mutation to the model and notifies; this module
/// never mutates anything.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChatListAction {
    /// Open a chat (the owner marks it read, like a native tap).
    OpenChat(ChatId),
    /// Pick a filter chip, or return from Archived with `All`.
    SelectFilter(ChatFilter),
    /// Press the standing label chip: the label filter
    /// clears back to All, the egui chip rule.
    ClearLabelFilter,
    /// The filter row's chevron: the custom-lists
    /// dropdown, the egui Lists door.
    OpenLabelFilter,
    /// Enter the Archived destination from the entry row.
    OpenArchived,
    /// The green new-chat disc.
    NewChat,
    /// The header kebab (New group, Starred, Select chats, ...).
    OpenMenu,
    /// The search pill was pressed; focus the caller's editor.
    FocusSearch,
    /// The search clear disc, or the search empty state's link.
    ClearSearch,
    /// Open the chat-row context menu at a window point:
    /// a right-click on the row, or its hover chevron.
    RowMenu(ChatId, f32, f32),
    /// The pointer entered or left a row; the owner
    /// stamps [`ChatListState::hovered`] so the hover
    /// chevron paints on that row alone.
    HoverRow(Option<ChatId>),
    /// Toggle one chat in the standing Select chats
    /// selection instead of opening it.
    ToggleSelect(ChatId),
    /// Leave Select chats from the selection bar's close.
    SelectionClose,
    /// One bulk action from the selection bar.
    SelectionBulk(BulkAction),
}

/// Callback into the caller entity, a plain function pointer so
/// the render helper stays stateless.
pub type ChatListHandler<T> = fn(&mut T, ChatListAction, &mut Context<T>);

/// Render the whole panel at the theme's fixed 440 pt width.
/// `model` supplies rows, filter, search query and selection;
/// `theme` supplies every color, radius, spacing and type step,
/// so light and dark are the same tree with different tokens.
pub fn render<T: 'static>(
    theme: Theme,
    model: &DemoModel,
    state: &ChatListState,
    cx: &mut Context<T>,
    on_action: ChatListHandler<T>,
) -> Div {
    render_localized(theme, model, state, Locale::default(), None, Some(FOCUS_LIST), cx, on_action)
}

/// [`render`] in the caller's locale: core strings and every
/// accessibility label resolve through `i18n` for `locale`.
#[allow(clippy::too_many_arguments)]
pub fn render_localized<T: 'static>(
    theme: Theme,
    model: &DemoModel,
    state: &ChatListState,
    locale: Locale,
    selection: Option<&ChatSelection>,
    focused_stop: Option<&str>,
    cx: &mut Context<T>,
    on_action: ChatListHandler<T>,
) -> Div {
    let archived = model.filter() == ChatFilter::Archived;
    // The focus ring stands only while the list itself
    // holds keyboard focus, the egui rule: a focused row
    // left behind by a focus move paints no ring.
    let rows: Rc<[RowData]> = snapshot(
        model,
        locale,
        selection,
        state.hovered,
        if focused_stop == Some(FOCUS_LIST) { state.focused } else { None },
    )
    .into();
    let mut panel = div()
        .w(px(theme.layout.chat_list))
        .h_full()
        .flex()
        .flex_col()
        .px(px(theme.spacing.s4))
        .pt(px(theme.spacing.s2))
        .bg(theme.colors.bg_panel.gpui())
        .border_r_1()
        .border_color(theme.colors.border.gpui())
        .text_color(theme.colors.text_primary.gpui())
        .child(header(theme, archived, locale, focused_stop, cx, on_action));
    // The selection bar stands under the header while
    // Select chats stands, the egui placement: close, the
    // live count, and the bulk actions.
    if let Some(selection) = selection {
        panel = panel.child(selection_bar(
            theme,
            model,
            selection,
            locale,
            focused_stop,
            cx,
            on_action,
        ));
    }
    if archived {
        panel = panel.child(archived_explainer(theme, locale));
    } else {
        panel = panel
            .child(search_pill(theme, model.search_query(), locale, cx, on_action))
            .child(filter_chips(theme, model, locale, cx, on_action))
            .when(show_archived_entry(model, selection.is_some()), |panel| {
                panel.child(archived_entry(theme, model.archived_count(), locale, cx, on_action))
            });
    }
    if rows.is_empty() {
        panel.child(empty_state(theme, model, locale, cx, on_action))
    } else {
        panel.child(row_list(
            theme,
            rows,
            state,
            locale,
            Rc::from(model.search_query()),
            cx,
            on_action,
        ))
    }
}

// ----------------------------------------------------------------
// Header, search, chips, archived entry
// ----------------------------------------------------------------

fn header<T: 'static>(
    theme: Theme,
    archived: bool,
    locale: Locale,
    focused_stop: Option<&str>,
    cx: &mut Context<T>,
    on_action: ChatListHandler<T>,
) -> Div {
    let title = div()
        .text_size(px(theme.type_scale.heading))
        .font_weight(FontWeight::SEMIBOLD)
        .child(if archived { i18n::t("chats.filter_archived", locale) } else { "whatNext" });
    let row = div().h(px(HEADER_DISC)).flex().items_center().gap(px(theme.spacing.s1));
    if archived {
        return row
            .child(icon_disc(
                theme,
                "chat-list-back",
                Icon::ChevronLeft,
                i18n::t("common.back", locale).to_owned(),
                theme.colors.text_secondary,
                None,
                false,
                cx,
                on_action,
                ChatListAction::SelectFilter(ChatFilter::All),
            ))
            .child(title);
    }
    row.child(div().flex_1().min_w(px(0.0)).child(title))
        .child(icon_disc(
            theme,
            FOCUS_KEBAB,
            Icon::MoreVert,
            i18n::t("conversation.more_options", locale).to_owned(),
            theme.colors.text_secondary,
            None,
            focused_stop == Some(FOCUS_KEBAB),
            cx,
            on_action,
            ChatListAction::OpenMenu,
        ))
        .child(icon_disc(
            theme,
            "chat-list-new-chat",
            Icon::ChatPlus,
            i18n::t("chats.new_chat", locale).to_owned(),
            theme.colors.on_accent,
            Some(theme.colors.accent),
            false,
            cx,
            on_action,
            ChatListAction::NewChat,
        ))
}

/// One 40 pt header disc. `fill` is the green new-chat disc;
/// without it the disc is flat on the panel with a hover wash.
#[allow(clippy::too_many_arguments)]
fn icon_disc<T: 'static>(
    theme: Theme,
    id: &'static str,
    icon: Icon,
    label: String,
    ink: Color,
    fill: Option<Color>,
    focused: bool,
    cx: &mut Context<T>,
    on_action: ChatListHandler<T>,
    action: ChatListAction,
) -> Stateful<Div> {
    let hover =
        fill.map_or(theme.colors.bg_search, |fill| fill.mix(theme.colors.text_primary, 0.08));
    a11y::button(label)
        .with_accessibility_id(id)
        .apply(
            div()
                .id(id)
                .size(px(HEADER_DISC))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(focused, |disc| disc.border_2().border_color(theme.colors.focus_ring.gpui()))
                .when_some(fill, |disc, fill| disc.bg(fill.gpui()))
                .hover(move |style| style.bg(hover.gpui()))
                .child(icons::element_resting(icon, icons::SIZE_MENU, ink)),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| on_action(this, action, cx)))
}

fn search_pill<T: 'static>(
    theme: Theme,
    query: &str,
    locale: Locale,
    cx: &mut Context<T>,
    on_action: ChatListHandler<T>,
) -> Div {
    let colors = theme.colors;
    let searching = !query.is_empty();
    let hint = i18n::t("chats.search_hint", locale);
    let text = if searching { query.to_owned() } else { hint.to_owned() };
    let ink = if searching { colors.text_primary } else { colors.text_secondary };
    let pill = a11y::search_input(i18n::t("profile.search", locale), query, hint)
        .apply(
            div()
                .id("chat-list-search")
                .h(px(theme.layout.search_pill))
                .rounded_full()
                .px(px(theme.spacing.s4))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .bg(colors.bg_search.gpui())
                .cursor_pointer()
                .child(icons::element_resting(Icon::Search, icons::SIZE_MENU, colors.text_faint))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.dialog_body))
                        .text_color(ink.gpui())
                        .child(text),
                )
                .when(searching, |pill| {
                    pill.child(
                        a11y::button(i18n::t("search.clear", locale))
                            .apply(
                                div()
                                    .id("chat-list-search-clear")
                                    .size(px(24.0))
                                    .flex_none()
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .hover(move |style| style.bg(colors.bg_panel_alt.gpui()))
                                    .child(icons::element_resting(
                                        Icon::X,
                                        icons::SIZE_ROW,
                                        colors.text_secondary,
                                    )),
                            )
                            .on_click(cx.listener(move |this, _event, _window, cx| {
                                on_action(this, ChatListAction::ClearSearch, cx);
                            })),
                    )
                }),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, ChatListAction::FocusSearch, cx);
        }));
    div().pt(px(theme.spacing.s2)).child(pill)
}

/// The four native chips with their counted labels. Archived is
/// not a chip; it is the entry row below.
/// Filter chips with their core i18n keys.
const CHIPS: [(ChatFilter, &str); 4] = [
    (ChatFilter::All, "chats.filter_all"),
    (ChatFilter::Unread, "chats.filter_unread"),
    (ChatFilter::Favorites, "chats.filter_favorites"),
    (ChatFilter::Groups, "chats.filter_groups"),
];

fn chip_count(model: &DemoModel, filter: ChatFilter) -> usize {
    model.chats().iter().filter(|chat| filter.matches(chat)).count()
}

fn filter_chips<T: 'static>(
    theme: Theme,
    model: &DemoModel,
    locale: Locale,
    cx: &mut Context<T>,
    on_action: ChatListHandler<T>,
) -> Div {
    let colors = theme.colors;
    // The unselected chip's inset ring: the panel mixed toward
    // the ink, 10 percent in dark and 20 in light (ui-kit chip).
    let ring = colors.bg_panel.mix(colors.text_primary, if theme.is_dark() { 0.10 } else { 0.20 });
    let chips: Vec<Stateful<Div>> = CHIPS
        .iter()
        .enumerate()
        .map(|(index, &(filter, key))| {
            let selected = model.filter() == filter && model.label_filter().is_none();
            let count = chip_count(model, filter);
            let name = i18n::t(key, locale);
            let label = if filter != ChatFilter::All && count > 0 {
                format!("{name} {count}")
            } else {
                name.to_owned()
            };
            let (fill, ink, hover) = if selected {
                (
                    colors.chip_active,
                    colors.accent,
                    colors.chip_active.mix(colors.text_primary, 0.06),
                )
            } else {
                (colors.bg_panel, colors.text_secondary, colors.bg_panel_alt)
            };
            a11y::toggle_button(label.clone(), selected)
                .apply(
                    div()
                        .id(("chat-list-chip", index))
                        .h(px(CHIP_H))
                        .flex_none()
                        .px(px(theme.spacing.s3))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .bg(fill.gpui())
                        .border_1()
                        .border_color(ring.gpui())
                        .text_size(px(theme.type_scale.body2))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(ink.gpui())
                        .cursor_pointer()
                        .hover(move |style| style.bg(hover.gpui()))
                        .child(label),
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, ChatListAction::SelectFilter(filter), cx);
                }))
        })
        .collect();
    let mut chips = chips;
    // The active label rides in the same chip row, the
    // native Lists construction: pressing it clears the
    // label filter back to All. A label deleted under the
    // filter paints no chip; the shell clears the stale id.
    if let Some(label) = model.label_filter_label() {
        let name = label.name.clone();
        chips.push(
            a11y::toggle_button(name.clone(), true)
                .apply(
                    div()
                        .id("chat-list-label-chip")
                        .h(px(CHIP_H))
                        .flex_none()
                        .px(px(theme.spacing.s3))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .bg(colors.chip_active.gpui())
                        .border_1()
                        .border_color(ring.gpui())
                        .text_size(px(theme.type_scale.body2))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.accent.gpui())
                        .cursor_pointer()
                        .hover(|style| {
                            style.bg(colors.chip_active.mix(colors.text_primary, 0.06).gpui())
                        })
                        .child(name),
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, ChatListAction::ClearLabelFilter, cx);
                })),
        );
    }
    // The chevron stands at the row's fixed right end,
    // outside the chip strip, so it is always on screen
    // and pressable: the egui dropdown button whole
    // (28 pt disc on the alt panel, chevron down).
    let chevron = a11y::button(i18n::t("lists.filter_by_list", locale).to_owned())
        .apply(
            div()
                .id("chat-list-filter-chevron")
                .size(px(28.0))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(colors.bg_panel_alt.gpui())
                .cursor_pointer()
                .hover(|style| style.bg(colors.bg_panel_alt.mix(colors.text_primary, 0.06).gpui()))
                .child(icons::element_resting(
                    Icon::ChevronDown,
                    icons::SIZE_ROW,
                    colors.text_secondary,
                )),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, ChatListAction::OpenLabelFilter, cx);
        }));
    div()
        .pt(px(theme.spacing.s1_5))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s2))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s2))
                .overflow_hidden()
                .children(chips),
        )
        .child(chevron)
}

/// The Archived entry stands only on the plain, unnarrowed list
/// while archived chats exist (egui `archived_entry_shown`):
/// a label filter or a search narrows the list just as a chip
/// does, and while Select chats stands a navigation row above
/// the toggling rows would leave the mode behind on a panel
/// it was not made in.
fn show_archived_entry(model: &DemoModel, selection_active: bool) -> bool {
    model.filter() == ChatFilter::All
        && model.label_filter().is_none()
        && model.search_query().is_empty()
        && !selection_active
        && model.archived_count() > 0
}

fn archived_entry<T: 'static>(
    theme: Theme,
    count: usize,
    locale: Locale,
    cx: &mut Context<T>,
    on_action: ChatListHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let (hover, _) = row_washes(theme);
    a11y::button(format!("{}, {count}", i18n::t("nav.archived", locale)))
        .apply(
            div()
                .id("chat-list-archived")
                .mt(px(theme.spacing.s1))
                .h(px(ENTRY_ROW_H))
                .flex()
                .items_center()
                .rounded(px(theme.radius.small))
                .hover(move |style| style.bg(hover.gpui()))
                .child(div().w(px(TEXT_X)).flex_none().flex().justify_center().child(
                    icons::element_resting(Icon::Archive, icons::SIZE_MENU, colors.text_secondary),
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.body))
                        .font_weight(FontWeight::MEDIUM)
                        .child(i18n::t("nav.archived", locale)),
                )
                .child(
                    div()
                        .pr(px(theme.spacing.s1_5))
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.text_faint.gpui())
                        .child(count.to_string()),
                ),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, ChatListAction::OpenArchived, cx);
        }))
}

fn archived_explainer(theme: Theme, locale: Locale) -> Div {
    div()
        .py(px(theme.spacing.s1))
        .text_size(px(theme.type_scale.caption))
        .line_height(px(theme.type_scale.leading_caption))
        .text_color(theme.colors.text_secondary.gpui())
        .child(i18n::t("chats.archived_explainer", locale))
}

// ----------------------------------------------------------------
// Rows
// ----------------------------------------------------------------

/// One row's owned paint data, snapshotted from the model.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RowData {
    id: ChatId,
    name: String,
    /// Group rows wear the group glyph in the avatar facade,
    /// direct rows the person form; the kind is the chat's
    /// fact, snapshotted with the rest of the row.
    group: bool,
    /// A channel row, standing only in the Archived
    /// destination: it carries no row menu and no
    /// Select chats pick, so it paints no hover
    /// chevron, no check disc and no checkbox node.
    channel: bool,
    /// The Meta AI bot row wears the gradient flower
    /// avatar; the flag is the chat's fact (bot address in
    /// live data, the labelled demo fixture in demo data),
    /// never the display name.
    meta_ai: bool,
    /// The verified badge stands beside the title: the
    /// chat's fact (asserted top tier, channel server
    /// flag, or the bot), snapshotted with the row.
    verified: bool,
    /// The account's own self chat: the title already
    /// carries the "(You)" form and the avatar wears
    /// the neutral own form, the egui row dispatch.
    own: bool,
    /// Encoded profile photo bytes and the avatar tint
    /// seed, snapshotted with the row so the facade paints
    /// the delivered picture and a photo-less identity
    /// keeps its backend seed.
    photo: Option<crate::model::PhotoBytes>,
    avatar_seed: u8,
    /// The community this group belongs to, when it stands
    /// as a joined subgroup: its name paints as the parent
    /// line above the title and its avatar behind the
    /// group's in the composite, the egui parent-line row.
    /// The announcement (parent) group itself carries none:
    /// it is the community, not a subgroup of it.
    parent: Option<ParentData>,
    preview: String,
    /// Up to two label tags (name, palette index) leading
    /// the snippet line, in label-name order.
    tags: Vec<(String, i32)>,
    /// Delivery ticks for an outgoing last message: icon plus
    /// whether it wears the read blue. A failed send wears the
    /// cancel icon instead of ticks.
    ticks: Option<(Icon, bool)>,
    /// Someone is typing: the accent typing line replaces
    /// the snippet outright, ahead of a standing draft,
    /// with no ticks beside it (the egui row state rule).
    typing: bool,
    /// A standing draft replaces the preview, native style.
    draft: Option<String>,
    time: String,
    unread: u32,
    /// An unread mention stands in the tail: the @
    /// circle paints beside the count pill, stepped
    /// left past it, the egui badge-stack rule. The
    /// count itself never paints; native shows the
    /// circle alone.
    mentioned: bool,
    pinned: bool,
    muted: bool,
    selected: bool,
    /// Select chats stands: a click toggles, the avatar
    /// wears its check disc, the row menu stays shut.
    selecting: bool,
    /// Picked in the standing selection.
    picked: bool,
    /// The pointer stands on this row: its hover chevron
    /// paints at the snippet line's right end.
    hovered: bool,
    /// Keyboard focus stands on this row.
    focused: bool,
}

/// One parent line's owned paint data: the community's
/// name, and its avatar inputs (the announcement chat's
/// delivered photo and seed when the roster carries it,
/// otherwise the name's stable facade seed, the same inputs
/// the communities tile paints from).
#[derive(Debug, Clone, PartialEq, Eq)]
struct ParentData {
    name: String,
    photo: Option<crate::model::PhotoBytes>,
    avatar_seed: u8,
}

/// The parent a chat row carries, the egui
/// `chat_has_parent_line` condition over the GPUI model: a
/// group chat standing in a named community's joined
/// subgroups. The announcement chat never carries its own
/// community as a parent line.
fn parent_of(model: &DemoModel, chat: &Chat) -> Option<ParentData> {
    if !chat.is_group() {
        return None;
    }
    let community = model.communities().iter().find(|community| {
        !community.name.trim().is_empty()
            && community.announcement_chat != Some(chat.id)
            && community.groups.contains(&chat.id)
    })?;
    let announcement = community.announcement_chat.and_then(|id| model.chat(id));
    Some(ParentData {
        name: community.name.clone(),
        photo: announcement.and_then(|chat| chat.photo.clone()),
        avatar_seed: announcement
            .map_or_else(|| crate::avatar::seed_for(&community.name), |chat| chat.avatar_seed),
    })
}

fn snapshot(
    model: &DemoModel,
    locale: Locale,
    selection: Option<&ChatSelection>,
    hovered: Option<ChatId>,
    focused: Option<ChatId>,
) -> Vec<RowData> {
    model
        .visible_chats()
        .into_iter()
        .map(|chat| RowData::from_chat(model, chat, locale, selection, hovered, focused))
        .collect()
}

impl RowData {
    fn from_chat(
        model: &DemoModel,
        chat: &Chat,
        locale: Locale,
        selection: Option<&ChatSelection>,
        hovered: Option<ChatId>,
        focused: Option<ChatId>,
    ) -> Self {
        let last = model.last_message(chat.id);
        let preview = match last {
            // Group rows name the sender, first name only, the
            // native snippet prefix. Our own messages wear ticks
            // instead of a name.
            Some(message) if chat.is_group() => match &message.sender {
                Sender::Other(sender) => {
                    let first = sender.split_whitespace().next().unwrap_or(sender);
                    format!("{first}: {}", message.preview_in(locale))
                }
                Sender::Me => message.preview_in(locale),
            },
            Some(message) => message.preview_in(locale),
            // No cached message yet: the roster preview
            // the backend stated paints instead of a
            // blank line, a group row prefixing its
            // stated sender whole, the egui
            // `chat_preview_line` construction. No ticks
            // stand beside it: the roster states no
            // delivery rung.
            None => match (&chat.preview_sender, chat.is_group()) {
                (Some(sender), true) => format!("{sender}: {}", chat.preview),
                _ => chat.preview.clone(),
            },
        };
        let ticks =
            last.filter(|message| message.is_outgoing()).map(|message| match message.status {
                // The native clock while the send is pending.
                MessageStatus::Sending => (Icon::Schedule, false),
                MessageStatus::Sent => (Icon::Done, false),
                MessageStatus::Delivered => (Icon::DoneAll, false),
                MessageStatus::Read => (Icon::DoneAll, true),
                MessageStatus::Failed => (Icon::Cancel, false),
            });
        let draft = model.draft(chat.id);
        Self {
            id: chat.id,
            name: row_title(chat, &model.settings.profile_name, locale),
            group: chat.is_group(),
            channel: chat.is_channel(),
            meta_ai: chat.meta_ai,
            verified: chat.verified,
            own: chat.own,
            photo: chat.photo.clone(),
            avatar_seed: chat.avatar_seed,
            parent: parent_of(model, chat),
            preview,
            tags: model
                .chat_tags(chat.id)
                .into_iter()
                .map(|label| (label.name.clone(), label.color))
                .collect(),
            ticks,
            typing: chat.typing,
            draft: (!draft.is_empty()).then(|| draft.to_owned()),
            time: time_label(chat.last_activity, model.now_minutes(), locale),
            unread: chat.unread_count,
            mentioned: chat.mention_count > 0,
            pinned: chat.pinned,
            muted: chat.muted,
            selected: model.selected_chat() == Some(chat.id),
            selecting: selection.is_some(),
            picked: !chat.is_channel()
                && selection.is_some_and(|selection| selection.contains(chat.id)),
            hovered: hovered == Some(chat.id),
            focused: focused == Some(chat.id),
        }
    }
}

impl RowData {
    /// Whether this row takes a Select chats pick: the
    /// mode stands and the row is no channel, the same
    /// gate the shell's toggle door answers.
    fn pickable(&self) -> bool {
        self.selecting && !self.channel
    }

    /// Whether the hover chevron paints: the pointer
    /// stands on a row whose menu can open, never
    /// while Select chats stands and never on a
    /// channel, whose menu door is shut.
    fn shows_chevron(&self) -> bool {
        self.hovered && !self.selecting && !self.channel
    }

    /// The row's painted height: the parent-line row stands
    /// taller by the egui step, every other row plain. The
    /// list sync and the row painter read this one rule, so
    /// a row's lines and its allocated height cannot
    /// disagree.
    fn height(&self) -> f32 {
        if self.parent.is_some() {
            PARENT_ROW_H
        } else {
            ROW_H
        }
    }
}

/// The title a row paints: the stored name for every
/// chat but the self chat, whose title is the own name
/// plus the localized "(You)" suffix, the egui
/// `self_chat_title` over `display_chat_title`. The
/// base is the known own profile name when one stands,
/// else the chat's stored title (the own number before
/// a profile read-back names it); the settings default
/// "You" is a demo placeholder, not a known name, so it
/// never stands as the base over a real stored title
/// and the row never reads "You (You)". The stored
/// chat is never renamed by this display rule.
fn row_title(chat: &Chat, profile_name: &str, locale: Locale) -> String {
    if !chat.own {
        return chat.name.clone();
    }
    let own_name = profile_name.trim();
    let base = if own_name.is_empty() || own_name == "You" {
        let stored = chat.name.trim();
        if stored.is_empty() {
            own_name
        } else {
            stored
        }
    } else {
        own_name
    };
    format!("{base} {}", i18n::t("chat.you_suffix", locale))
}

/// Today reads as the clock, yesterday as the word, older as the
/// model's day label.
fn time_label(minutes: i64, now: i64, locale: Locale) -> String {
    match format_day_label(minutes, now).as_str() {
        "Today" => format_clock(minutes),
        "Yesterday" => i18n::t("time.yesterday", locale).to_owned(),
        label => label.to_owned(),
    }
}

/// Hover and selected row washes, derived from the theme rungs:
/// hover sits halfway from the panel to the search rung (the
/// selected rung), so the two states separate in both schemes,
/// including light where panel and panel-alt are both white.
fn row_washes(theme: Theme) -> (Color, Color) {
    let colors = theme.colors;
    (colors.bg_panel.mix(colors.bg_search, 0.55), colors.bg_search)
}

/// The Select chats picked wash: accent at low alpha
/// composited over the row's own surface, so a picked
/// open chat keeps its selected fill under the wash and
/// stays distinct from any other picked row, the egui
/// overlay-after-the-row rule.
fn picked_wash(theme: Theme, selected: bool) -> Color {
    let colors = theme.colors;
    let (_, selected_fill) = row_washes(theme);
    let under = if selected { selected_fill } else { colors.bg_panel };
    colors.accent.mix(under, 0.89)
}

#[allow(clippy::too_many_arguments)]
fn row_list<T: 'static>(
    theme: Theme,
    rows: Rc<[RowData]>,
    state: &ChatListState,
    locale: Locale,
    query: Rc<str>,
    cx: &mut Context<T>,
    on_action: ChatListHandler<T>,
) -> Div {
    let count = rows.len();
    // The variable-height state follows the data: the row
    // sequence's ids and parent flags are the revision, so a
    // reorder, a filter change or a subgroup gaining its
    // parent line remeasures instead of painting stale
    // heights, while the scroll position stands (the guide's
    // splice and remeasure rule, through the shared
    // VariableScroll sync the secondary lists use).
    let revision: Vec<(u32, bool)> =
        rows.iter().map(|row| (row.id.0, row.parent.is_some())).collect();
    state.scroll.sync_keyed(count, "chat-list-rows", revision);
    // The captured bottoms describe the last painted frame
    // alone: a row scrolled away since must not anchor a
    // menu at its stale position, so each render starts the
    // map empty and the painted rows refill it at prepaint.
    state.row_bottoms.borrow_mut().clear();
    let weak = cx.entity().downgrade();
    let row_bottoms = state.row_bottoms.clone();
    let rows_top = state.rows_top.clone();
    div()
        .relative()
        .flex_1()
        .min_w(px(0.0))
        .w_full()
        .pt(px(theme.spacing.s1))
        .child(
            canvas(
                move |bounds, _window, _cx| {
                    rows_top.set(f32::from(bounds.origin.y));
                },
                |_bounds, _state, _window, _cx| {},
            )
            .absolute()
            .top(px(theme.spacing.s1))
            .left(px(0.0))
            .size(px(1.0)),
        )
        .child(
            list(state.scroll.state(), move |index, _window, _app| {
                chat_row(
                    theme,
                    &rows[index],
                    index,
                    count,
                    locale,
                    &query,
                    &weak,
                    &row_bottoms,
                    on_action,
                )
                .into_any_element()
            })
            .size_full(),
        )
}

#[allow(clippy::too_many_arguments)]
fn chat_row<T: 'static>(
    theme: Theme,
    row: &RowData,
    index: usize,
    count: usize,
    locale: Locale,
    query: &str,
    weak: &WeakEntity<T>,
    row_bottoms: &Rc<RefCell<BTreeMap<ChatId, f32>>>,
    on_action: ChatListHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let (hover, selected_fill) = row_washes(theme);
    let hover = if row.selected { selected_fill.mix(colors.text_primary, 0.05) } else { hover };
    let id = row.id;
    let selecting = row.selecting;
    let pickable = row.pickable();
    let channel = row.channel;
    let selected = row.selected;
    // The spoken description follows the painted
    // snippet precedence: typing first, then the draft,
    // then the label tags ahead of the preview.
    let description_owned;
    let description = if row.typing {
        i18n::t("chats.typing", locale)
    } else if row.draft.is_none() && !row.tags.is_empty() {
        let names: Vec<&str> = row.tags.iter().map(|(name, _)| name.as_str()).collect();
        description_owned =
            format!("{}: {}. {}", i18n::t("labels.title", locale), names.join(", "), row.preview);
        description_owned.as_str()
    } else {
        row.draft.as_deref().unwrap_or(&row.preview)
    };
    // While Select chats stands the row is a checkable
    // pick, not an opener: its node carries the picked
    // state the check disc paints.
    let node = if pickable {
        a11y::checkbox(
            a11y::chat_row_label(
                &row.name,
                row.unread,
                row.mentioned,
                row.muted,
                row.pinned,
                locale,
            ),
            if row.picked { a11y::TriState::On } else { a11y::TriState::Off },
        )
    } else {
        a11y::chat_row(
            &row.name,
            Some(description),
            row.unread,
            row.mentioned,
            row.muted,
            row.pinned,
            row.selected,
            index + 1,
            count,
            locale,
        )
    };
    // The surface the row stands on, for the composite
    // avatar's ring and the hover chevron's seat: the
    // picked wash over the selected fill, the hover wash
    // while the pointer stands, else the panel.
    let surface = if row.picked {
        picked_wash(theme, selected)
    } else if row.selected {
        selected_fill
    } else if row.hovered {
        hover
    } else {
        colors.bg_panel
    };
    let captured_bottoms = row_bottoms.clone();
    node.apply(
        div()
            .id(("chat-list-row", id.0 as usize))
            .relative()
            // Full panel width with a shrinkable text column:
            // without both, the row shrink-wraps to its longest
            // line, the preview runs past the right edge on a
            // narrow panel and the trailing time and badge are
            // pushed out with it (batch 9 media lane finding).
            // min_w(0) lets name and preview truncate instead,
            // the same rule the communities overview rows use.
            .w_full()
            .min_w(px(0.0))
            .h(px(row.height()))
            .flex()
            .items_center()
            .rounded(px(theme.radius.small))
            .border_1()
            .border_color(if row.focused { colors.accent } else { colors.bg_panel }.gpui())
            .when(row.selected, |row| row.bg(selected_fill.gpui()))
            .when(row.picked, |div| div.bg(picked_wash(theme, selected).gpui()))
            .hover(move |style| style.bg(hover.gpui()))
            .child(
                canvas(
                    move |bounds, _window, _cx| {
                        captured_bottoms
                            .borrow_mut()
                            .insert(id, f32::from(bounds.origin.y + bounds.size.height));
                    },
                    |_bounds, _state, _window, _cx| {},
                )
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full(),
            )
            .child(avatar(theme, row, surface))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .pr(px(theme.spacing.s1_5))
                    .flex()
                    .flex_col()
                    .gap(px(theme.spacing.half))
                    .when_some(row.parent.clone(), |column, parent| {
                        column.child(parent_line(theme, row, &parent))
                    })
                    .child(title_line(theme, row, query))
                    .child(snippet_line(theme, row, surface, locale, query, weak, on_action)),
            ),
    )
    .on_hover({
        let weak = weak.clone();
        move |hovered: &bool, _window, app| {
            let hovered = *hovered;
            let _ = weak.update(app, |this, cx| {
                on_action(this, ChatListAction::HoverRow(hovered.then_some(id)), cx);
            });
        }
    })
    .on_mouse_down(gpui::MouseButton::Right, {
        let weak = weak.clone();
        move |event: &gpui::MouseDownEvent, _window, app| {
            // A right-click opens the row menu at the
            // pointer; while Select chats stands the menu
            // stays shut and the click toggles nothing,
            // the egui rule.
            if !selecting && !channel {
                let (x, y) = (f32::from(event.position.x), f32::from(event.position.y));
                let _ = weak.update(app, |this, cx| {
                    on_action(this, ChatListAction::RowMenu(id, x, y), cx);
                });
            }
        }
    })
    .on_click({
        let weak = weak.clone();
        move |_event, _window, app| {
            // A channel row in Select chats is inert: no
            // pick stands for it and the mode keeps every
            // row from opening, the toggle door's refusal
            // painted honestly.
            let _ = weak.update(app, |this, cx| {
                if pickable {
                    on_action(this, ChatListAction::ToggleSelect(id), cx);
                } else if !selecting {
                    on_action(this, ChatListAction::OpenChat(id), cx);
                }
            });
        }
    })
}

/// The 49 pt avatar in its seat, through the shared facade:
/// a delivered profile photo paints as itself, otherwise a
/// named person paints one initial letter in the identity
/// tint pair, a bare number the silhouette, a group the
/// group glyph in its pair, a channel the channel glyph
/// and the self chat the silhouette in the neutral pair,
/// and the Meta AI bot the WDS flower in its measured
/// gradient. The seat keeps the
/// text column at [`TEXT_X`] exactly as before.
fn avatar(theme: Theme, row: &RowData, surface: Color) -> Div {
    // The egui dispatch order whole: Meta AI, group,
    // channel, the own account's neutral form, person.
    let kind = if row.meta_ai {
        crate::avatar::AvatarKind::MetaAi
    } else if row.group {
        crate::avatar::AvatarKind::Group
    } else if row.channel {
        crate::avatar::AvatarKind::Channel
    } else if row.own {
        crate::avatar::AvatarKind::Own
    } else {
        crate::avatar::AvatarKind::Person
    };
    // A parent-line row wears the community composite: the
    // community square behind, the group circle over its
    // bottom right, ringed in the row's surface.
    let mark = match &row.parent {
        Some(parent) => crate::avatar::community_composite(
            theme,
            &parent.name,
            parent.photo.as_deref(),
            parent.avatar_seed,
            &row.name,
            row.photo.as_deref(),
            row.avatar_seed,
            theme.layout.avatar_list,
            surface,
        )
        .into_any_element(),
        None => crate::avatar::seeded_bytes(
            theme,
            &row.name,
            kind,
            row.photo.as_deref(),
            theme.layout.avatar_list,
            row.avatar_seed,
        ),
    };
    let seat = div().w(px(TEXT_X)).flex_none().flex().justify_center().child(mark);
    if !row.pickable() {
        return seat;
    }
    // The check disc over the avatar's lower right while
    // Select chats stands: accent filled with the check
    // when picked, panel filled with a faint ring when
    // not, the egui overlay's 22 pt disc.
    let colors = theme.colors;
    div().relative().child(seat).child(
        div()
            .absolute()
            .left(px(TEXT_X / 2.0 + 4.0))
            // Centre at the avatar centre +15/+15, r 11,
            // the egui disc: the seat is the 49 pt avatar
            // centred in the row, so the disc top sits at
            // 49/2 + 15 - 11 inside the seat.
            .top(px(theme.layout.avatar_list / 2.0 + 4.0))
            .size(px(22.0))
            .rounded_full()
            .border_1()
            .border_color(if row.picked { colors.accent } else { colors.text_faint }.gpui())
            .bg(if row.picked { colors.accent } else { colors.bg_panel }.gpui())
            .flex()
            .items_center()
            .justify_center()
            .when(row.picked, |disc| {
                disc.child(icons::element_resting(Icon::Check, 14.0, colors.on_accent))
            }),
    )
}

/// The timestamp and muted bell cluster, on the title line
/// of a plain row and on the parent line of a subgroup row.
fn time_cluster(theme: Theme, row: &RowData) -> Div {
    let colors = theme.colors;
    let time_ink = if row.unread > 0 && !row.muted { colors.accent } else { colors.text_faint };
    div()
        .flex()
        .items_center()
        .gap(px(theme.spacing.s2))
        .flex_none()
        .child(
            div()
                .flex_none()
                .text_size(px(theme.type_scale.caption))
                .text_color(time_ink.gpui())
                .child(row.time.clone()),
        )
        .when(row.muted, |line| {
            line.child(icons::element_resting(Icon::BellOff, icons::SIZE_BADGE, colors.text_faint))
        })
}

/// The mention circle and unread pill, in reading order:
/// on the snippet line of a plain row, risen to the title
/// line of a parent-line row, the native arrangement.
fn badge_stack(theme: Theme, row: &RowData) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(theme.spacing.s1_5))
        .flex_none()
        .when(row.mentioned, |line| line.child(mention_badge(theme)))
        .when(row.unread > 0, |line| line.child(unread_badge(theme, row)))
}

/// The parent line itself: the community's name at the
/// preview text size, secondary, truncating into the width
/// left of the timestamp that shares its line.
fn parent_line(theme: Theme, row: &RowData, parent: &ParentData) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(theme.spacing.s2))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body2))
                .line_height(px(theme.type_scale.leading_body2))
                .text_color(theme.colors.text_secondary.gpui())
                .child(parent.name.clone()),
        )
        .child(time_cluster(theme, row))
}

/// Name with its verified badge, then the timestamp and
/// the muted bell at the right edge. The name keeps one
/// weight read or unread; unread is carried by the
/// timestamp color and the badge (native rule). The
/// verified badge is the 14 pt WDS check disc in the
/// badge fill, 6 pt past the title ink, and the title
/// truncates into the width the badge and the trailing
/// cluster leave, the egui row geometry. On a parent-line
/// row the timestamp stands on the parent line instead
/// and the badge stack takes this line's right edge.
fn title_line(theme: Theme, row: &RowData, query: &str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(theme.spacing.s2))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.body))
                        .line_height(px(theme.type_scale.leading_body))
                        .font_weight(FontWeight::MEDIUM)
                        .child(highlighted_text(theme, &row.name, query)),
                )
                .when(row.verified, |line| {
                    line.child(div().flex_none().child(icons::element(
                        Icon::Verified,
                        14.0,
                        theme.colors.badge_bg,
                        true,
                    )))
                }),
        )
        .child(if row.parent.is_some() {
            badge_stack(theme, row)
        } else {
            time_cluster(theme, row)
        })
}

/// Ticks or draft prefix, the preview, then pin, mention circle
/// and unread badge at the right edge, pin stepped left of the stack.
#[allow(clippy::too_many_arguments)]
fn snippet_line<T: 'static>(
    theme: Theme,
    row: &RowData,
    surface: Color,
    locale: Locale,
    query: &str,
    weak: &WeakEntity<T>,
    on_action: ChatListHandler<T>,
) -> Div {
    let colors = theme.colors;
    // Relative, so the hover chevron can stand absolute
    // over the line's right end without raising it.
    let mut line = div().relative().flex().items_center().gap(px(theme.spacing.s1_5));
    if row.typing {
        line = line.child(
            preview_text(theme, i18n::t("chats.typing", locale).to_owned(), "")
                .text_color(colors.accent.gpui()),
        );
    } else if let Some(draft) = &row.draft {
        line = line
            .child(
                div()
                    .flex_none()
                    .text_size(px(theme.type_scale.body2))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.accent.gpui())
                    .child(i18n::t("chats.draft", locale)),
            )
            .child(preview_text(theme, draft.clone(), ""));
    } else {
        if let Some((icon, read)) = row.ticks {
            let ink = if read { colors.tick_read } else { colors.text_faint };
            line = line.child(icons::element_resting(icon, icons::SIZE_BADGE, ink));
        }
        // Label tags lead the snippet line (up to two, in
        // name order), ahead of the preview, which
        // truncates into what is left; Select chats stands
        // no tags, the egui row rule.
        if !row.selecting {
            for (name, color_index) in &row.tags {
                line = line.child(label_tag_pill(theme, name, *color_index));
            }
        }
        line = line.child(preview_text(theme, row.preview.clone(), query));
    }
    if row.shows_chevron() {
        // The hover chevron absolute at the snippet
        // line's right end, the visible door to the same
        // menu a right-click opens; the pin and badge
        // rest covered under it while it stands, as in
        // the reference, and the preview keeps its 38 pt
        // truncation reserve through a zero-height spacer
        // where the square overlays: the spacer plus the
        // 6 pt flex gap plus the text column's 6 pt right
        // padding is the reserve, so the spacer stands
        // 2 pt narrower than the square. In flow the 28 pt
        // square raised the text column and shifted the
        // title 4 pt on hover; absolute, nothing moves.
        // Its click anchors the menu under the chevron
        // and never opens the chat.
        line = line.child(div().w(px(CHEVRON_RESERVE - 12.0)).h(px(0.0)).flex_none());
        let (chevron_right, chevron_top) = chevron_offsets(theme.type_scale.leading_body2);
        let id = row.id;
        // The chevron's painted bounds, captured at
        // prepaint: the menu anchors at the chevron
        // rect's left-bottom exactly, wherever inside
        // the 28 pt seat the click lands, the egui rule.
        let chevron_anchor: Rc<Cell<(f32, f32)>> = Rc::new(Cell::new((0.0, 0.0)));
        let captured = chevron_anchor.clone();
        line = line.child(
            a11y::button(i18n::t("conversation.more_options", locale))
                .apply(
                    div()
                        .id(("chat-list-row-menu", id.0 as usize))
                        .absolute()
                        .right(px(chevron_right))
                        .top(px(chevron_top))
                        .size(px(CHEVRON_SIZE))
                        .flex_none()
                        .rounded(px(theme.radius.micro))
                        .bg(surface.gpui())
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .child(
                            canvas(
                                move |bounds, _window, _cx| {
                                    captured.set((
                                        f32::from(bounds.origin.x),
                                        f32::from(bounds.origin.y + bounds.size.height),
                                    ));
                                },
                                |_bounds, _state, _window, _cx| {},
                            )
                            .absolute()
                            .top(px(0.0))
                            .left(px(0.0))
                            .size_full(),
                        )
                        .child(icons::element_resting(
                            Icon::ChevronDown,
                            icons::SIZE_MENU,
                            colors.text_secondary,
                        )),
                )
                .on_click({
                    let weak = weak.clone();
                    move |event: &gpui::ClickEvent, _window, app| {
                        let (x, y) = chevron_anchor.get();
                        let (x, y) = if x > 0.0 || y > 0.0 {
                            (x, y)
                        } else {
                            let position = event.position();
                            (f32::from(position.x) - 14.0, f32::from(position.y) + 14.0)
                        };
                        let _ = weak.update(app, |this, cx| {
                            on_action(this, ChatListAction::RowMenu(id, x, y), cx);
                            cx.stop_propagation();
                        });
                    }
                }),
        );
        return line;
    }
    // The pin keeps the snippet line's right end on every
    // row; the badge stack joins it there only on a plain
    // row, risen to the title line on a parent-line row, so
    // the snippet keeps the full width there.
    if row.pinned {
        line = line.child(icons::element_selected(Icon::Pin, icons::SIZE_BADGE, colors.text_faint));
    }
    if row.parent.is_none() && (row.mentioned || row.unread > 0) {
        line = line.child(badge_stack(theme, row));
    }
    line
}

fn preview_text(theme: Theme, text: String, query: &str) -> Div {
    div()
        .flex_1()
        .min_w(px(0.0))
        .overflow_hidden()
        .truncate()
        .text_size(px(theme.type_scale.body2))
        .line_height(px(theme.type_scale.leading_body2))
        .text_color(theme.colors.text_secondary.gpui())
        .child(highlighted_text(theme, &text, query))
}

/// One row text run with the standing search query's
/// matches in the accent ink and the rest in the line's
/// own ink, the egui `paint_highlighted` construction:
/// case-folded, every query word marked in text order,
/// through the shared search match rule. No wash and no
/// weight step, unlike the global search page. The
/// parent div truncates the styled run as one line, so a
/// match cut off by the ellipsis simply does not paint,
/// the egui painted-text rule.
fn highlighted_text(theme: Theme, text: &str, query: &str) -> StyledText {
    let ranges = highlight_ranges(text, query);
    if ranges.is_empty() {
        return StyledText::new(text.to_owned());
    }
    let highlight = HighlightStyle {
        color: Some(gpui::rgb_to_hsla(theme.colors.accent.gpui())),
        ..Default::default()
    };
    StyledText::new(text.to_owned())
        .with_highlights(ranges.into_iter().map(|range| (range, highlight)))
}

/// The byte ranges of `text` the standing query marks:
/// the shared search match rule, named here so the row
/// paint and its test read one rule.
fn highlight_ranges(text: &str, query: &str) -> Vec<std::ops::Range<usize>> {
    crate::search::match_ranges(text, query)
}

/// The mention circle beside the count pill: the badge
/// component's circle form at the pill's height, badge
/// fill and ink even on a muted chat (the egui
/// `paint_mention_badge` never greys it), stepped left
/// past the pill by the snippet line's gap. The pin
/// steps left of the whole stack.
fn mention_badge(theme: Theme) -> Div {
    let colors = theme.colors;
    div()
        .size(px(BADGE_H))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(colors.badge_bg.gpui())
        .text_size(px(theme.type_scale.caption))
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors.badge_text.gpui())
        .child("@")
}

/// The unread count pill. Muted chats wear the grey variant:
/// the count is still there, it just does not shout.
fn unread_badge(theme: Theme, row: &RowData) -> Div {
    let colors = theme.colors;
    let (fill, ink) = if row.muted {
        (colors.text_faint, colors.bg_panel)
    } else {
        (colors.badge_bg, colors.badge_text)
    };
    div()
        .h(px(BADGE_H))
        .min_w(px(BADGE_H))
        .flex_none()
        .px(px(theme.spacing.s1_5))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(fill.gpui())
        .text_size(px(theme.type_scale.caption))
        .font_weight(FontWeight::MEDIUM)
        .text_color(ink.gpui())
        .child(badge_label(row.unread))
}

fn badge_label(unread: u32) -> String {
    if unread > 99 {
        "99+".to_owned()
    } else {
        unread.to_string()
    }
}

/// The selection bar under the header while Select chats
/// stands: close, the live count, and the bulk actions as
/// icon buttons at the right edge (archive, mute, mark
/// read, delete in reading order). The buttons stand only
/// while something is picked; delete's label arms on the
/// first click and names the confirmation on the second,
/// the egui bar's discipline. Escape leaves the mode
/// through the shell's layer peel.
fn selection_bar<T: 'static>(
    theme: Theme,
    model: &DemoModel,
    selection: &ChatSelection,
    locale: Locale,
    focused_stop: Option<&str>,
    cx: &mut Context<T>,
    on_action: ChatListHandler<T>,
) -> Div {
    let colors = theme.colors;
    let count = selection.count();
    let all_archived = rowmenu::selection_all_archived(selection, model.chats());
    let mut bar = div()
        .mt(px(theme.spacing.s1))
        .px(px(theme.spacing.s2))
        .py(px(theme.spacing.s1))
        .rounded(px(theme.radius.small))
        .bg(colors.bg_panel_alt.gpui())
        .flex()
        .items_center()
        .gap(px(theme.spacing.s2))
        .child(selection_button(
            theme,
            FOCUS_SELECTION_CLOSE,
            Icon::X,
            i18n::t("common.close", locale).to_owned(),
            focused_stop == Some(FOCUS_SELECTION_CLOSE),
            cx,
            on_action,
            ChatListAction::SelectionClose,
        ))
        .child(div().flex_1().min_w(px(0.0)).text_size(px(theme.type_scale.caption)).child(
            i18n::tf("conversation.selected_count", locale, &[("count", &count.to_string())]),
        ));
    if count > 0 {
        let delete_label = i18n::t(
            if selection.delete_armed() {
                "chats.delete_selected_confirm"
            } else {
                "chats.delete_selected"
            },
            locale,
        )
        .to_owned();
        bar = bar
            .child(selection_button(
                theme,
                FOCUS_SELECTION_ARCHIVE,
                Icon::Archive,
                i18n::t(rowmenu::archive_label_key(all_archived), locale).to_owned(),
                focused_stop == Some(FOCUS_SELECTION_ARCHIVE),
                cx,
                on_action,
                ChatListAction::SelectionBulk(BulkAction::Archive),
            ))
            .child(selection_button(
                theme,
                FOCUS_SELECTION_MUTE,
                Icon::BellOff,
                i18n::t("chats.mute_selected", locale).to_owned(),
                focused_stop == Some(FOCUS_SELECTION_MUTE),
                cx,
                on_action,
                ChatListAction::SelectionBulk(BulkAction::Mute),
            ))
            .child(selection_button(
                theme,
                FOCUS_SELECTION_READ,
                Icon::CheckCircle,
                i18n::t("chats.mark_read_selected", locale).to_owned(),
                focused_stop == Some(FOCUS_SELECTION_READ),
                cx,
                on_action,
                ChatListAction::SelectionBulk(BulkAction::MarkRead),
            ))
            .child(selection_button(
                theme,
                FOCUS_SELECTION_DELETE,
                Icon::Delete,
                delete_label,
                focused_stop == Some(FOCUS_SELECTION_DELETE),
                cx,
                on_action,
                ChatListAction::SelectionBulk(BulkAction::Delete),
            ));
    }
    bar
}

/// One 28 pt icon button of the selection bar.
#[allow(clippy::too_many_arguments)]
fn selection_button<T: 'static>(
    theme: Theme,
    id: &'static str,
    icon: Icon,
    label: String,
    focused: bool,
    cx: &mut Context<T>,
    on_action: ChatListHandler<T>,
    action: ChatListAction,
) -> Stateful<Div> {
    let colors = theme.colors;
    a11y::button(label)
        .with_accessibility_id(id)
        .apply(
            div()
                .id(id)
                .size(px(28.0))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(focused, |button| button.border_2().border_color(colors.focus_ring.gpui()))
                .hover(move |style| style.bg(colors.bg_search.gpui()))
                .child(icons::element_resting(icon, icons::SIZE_MENU, colors.text_secondary)),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| on_action(this, action, cx)))
}

// ----------------------------------------------------------------
// Empty states
// ----------------------------------------------------------------

/// Why the list is empty; each cause names itself and offers its
/// own way out, the egui empty-state discipline.
#[derive(Debug, Clone, PartialEq, Eq)]
enum EmptyKind {
    /// No chats at all, nothing narrowed.
    Roster,
    /// A search matched nothing.
    Search(String),
    /// A named filter matched nothing.
    Filter(ChatFilter),
    /// A label filter matched nothing; the label's name.
    Label(String),
    /// The Archived destination is empty.
    Archived,
}

fn empty_kind(model: &DemoModel) -> EmptyKind {
    if model.filter() == ChatFilter::Archived {
        EmptyKind::Archived
    } else if !model.search_query().is_empty() {
        EmptyKind::Search(model.search_query().to_owned())
    } else if let Some(label) = model.label_filter_label() {
        EmptyKind::Label(label.name.clone())
    } else if model.chats().is_empty() {
        EmptyKind::Roster
    } else {
        EmptyKind::Filter(model.filter())
    }
}

fn empty_state<T: 'static>(
    theme: Theme,
    model: &DemoModel,
    locale: Locale,
    cx: &mut Context<T>,
    on_action: ChatListHandler<T>,
) -> Div {
    let colors = theme.colors;
    let (icon, title, caption, link) = match empty_kind(model) {
        EmptyKind::Roster => (
            Icon::ChatPlus,
            i18n::t("chats.none_yet", locale).to_owned(),
            None,
            Some((i18n::t("chats.new_chat", locale).to_owned(), ChatListAction::NewChat)),
        ),
        EmptyKind::Search(query) => (
            Icon::Search,
            format!("{} \u{201c}{query}\u{201d}", i18n::t("search.no_results", locale)),
            Some(i18n::t("chats.no_match_caption", locale)),
            Some((i18n::t("search.clear", locale).to_owned(), ChatListAction::ClearSearch)),
        ),
        // All with every chat archived: the entry row above is
        // the way out, so no link back to All is offered.
        EmptyKind::Filter(ChatFilter::All) => (
            Icon::Search,
            i18n::t("chats.no_match", locale).to_owned(),
            Some(i18n::t("chats.no_match_caption", locale)),
            None,
        ),
        EmptyKind::Filter(filter) => {
            // Exhaustive over the filter enum, so the name
            // always resolves through its catalog key and
            // no English fallback stands behind a filter
            // the chips do not carry (Archived).
            let name = i18n::t(
                match filter {
                    ChatFilter::All => "chats.filter_all",
                    ChatFilter::Unread => "chats.filter_unread",
                    ChatFilter::Favorites => "chats.filter_favorites",
                    ChatFilter::Groups => "chats.filter_groups",
                    ChatFilter::Archived => "chats.filter_archived",
                },
                locale,
            );
            (
                Icon::Search,
                i18n::tf("chats.no_chats_in_filter", locale, &[("filter", name)]),
                None,
                Some((
                    i18n::t("chats.view_all_chats", locale).to_owned(),
                    ChatListAction::SelectFilter(ChatFilter::All),
                )),
            )
        }
        EmptyKind::Label(name) => (
            Icon::Label,
            i18n::tf("chats.no_chats_in_filter", locale, &[("filter", &name)]),
            None,
            Some((
                i18n::t("chats.view_all_chats", locale).to_owned(),
                ChatListAction::ClearLabelFilter,
            )),
        ),
        EmptyKind::Archived => {
            (Icon::Archive, i18n::t("chats.archived_empty", locale).to_owned(), None, None)
        }
    };
    let mut column = div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(theme.spacing.s3))
        .px(px(theme.spacing.s5))
        .child(
            div()
                .size(px(72.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(colors.bg_search.gpui())
                .child(icons::element_resting(icon, icons::SIZE_DISPLAY, colors.text_secondary)),
        )
        .child(
            div()
                .max_w_full()
                .text_center()
                .text_size(px(theme.type_scale.body))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_primary.gpui())
                .child(title),
        );
    if let Some(caption) = caption {
        column = column.child(
            div()
                .max_w_full()
                .text_center()
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_secondary.gpui())
                .child(caption),
        );
    }
    if let Some((label, action)) = link {
        column = column.child(
            a11y::link(label.clone())
                .apply(
                    div()
                        .id("chat-list-empty-link")
                        .text_size(px(theme.type_scale.body2))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.accent.gpui())
                        .cursor_pointer()
                        .child(label),
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, action, cx);
                })),
        );
    }
    column
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ChatId;

    #[test]
    fn snapshot_orders_pinned_first_and_hides_archived() {
        let model = DemoModel::demo();
        let rows = snapshot(&model, Locale::En, None, None, None);
        let ids: Vec<u32> = rows.iter().map(|row| row.id.0).collect();
        // The model's visible order: pinned Alya, Studio, then by
        // activity; archived Dimas stays behind the entry row.
        assert_eq!(ids, vec![1, 2, 8, 3, 4, 5, 7]);
        assert!(rows[0].pinned && rows[0].selected);
        assert_eq!(rows[0].unread, 2);
        assert_eq!(rows[0].time, "18:40");
    }

    #[test]
    fn group_preview_names_the_sender_and_outgoing_wears_ticks() {
        let model = DemoModel::demo();
        let rows = snapshot(&model, Locale::En, None, None, None);
        let studio = rows.iter().find(|row| row.id == ChatId(2)).unwrap();
        assert_eq!(studio.preview, "Citra: Virtual list holds at ten thousand rows.");
        let bimo = rows.iter().find(|row| row.id == ChatId(3)).unwrap();
        assert_eq!(bimo.ticks, Some((Icon::DoneAll, true)));
        assert_eq!(bimo.preview, "That sounds good, thanks.");
    }

    #[test]
    fn roster_preview_paints_until_a_message_is_cached() {
        // A chat the roster named before history filled
        // the cache paints the stated preview instead
        // of a blank line, a group prefixing its stated
        // sender whole, the egui `chat_preview_line`;
        // no ticks stand beside a roster preview.
        let model = DemoModel::demo();
        let mut group = model.chat(ChatId(2)).unwrap().clone();
        group.id = ChatId(90);
        group.preview = "Praktikum pindah lab".to_owned();
        group.preview_sender = Some("~Dani Joest".to_owned());
        let row = RowData::from_chat(&model, &group, Locale::En, None, None, None);
        assert_eq!(row.preview, "~Dani Joest: Praktikum pindah lab");
        assert_eq!(row.ticks, None);
        let mut direct = model.chat(ChatId(3)).unwrap().clone();
        direct.id = ChatId(91);
        direct.preview = "Sure, I will send the notes".to_owned();
        direct.preview_sender = Some("Sarah Miller".to_owned());
        let row = RowData::from_chat(&model, &direct, Locale::En, None, None, None);
        assert_eq!(row.preview, "Sure, I will send the notes", "direct rows name no sender");
    }

    #[test]
    fn self_chat_row_wears_the_you_title_and_own_avatar() {
        // The egui row: the self chat paints the own
        // name with the localized suffix and the neutral
        // own avatar form; every other row keeps its
        // stored title whole. The base is the known
        // profile name over a number title, the stored
        // title under the placeholder default, never
        // "You (You)".
        let mut model = DemoModel::demo();
        let mut chat = model.chat(ChatId(3)).unwrap().clone();
        chat.own = true;
        chat.name = "10000000000".to_owned();
        model.settings.profile_name = "Rifan T".to_owned();
        let row = RowData::from_chat(&model, &chat, Locale::En, None, None, None);
        assert_eq!(row.name, "Rifan T (You)");
        assert!(row.own);
        let row_id = RowData::from_chat(&model, &chat, Locale::Id, None, None, None);
        assert_eq!(row_id.name, "Rifan T (Anda)");
        model.settings.profile_name = "You".to_owned();
        chat.name = "Rifan T".to_owned();
        let row = RowData::from_chat(&model, &chat, Locale::En, None, None, None);
        assert_eq!(row.name, "Rifan T (You)", "placeholder never doubles");
        model.settings.profile_name = String::new();
        chat.name = "10000000000".to_owned();
        let row = RowData::from_chat(&model, &chat, Locale::En, None, None, None);
        assert_eq!(row.name, "10000000000 (You)", "no known name, the number stands");
        chat.own = false;
        let row = RowData::from_chat(&model, &chat, Locale::En, None, None, None);
        assert_eq!(row.name, "10000000000");
        assert!(!row.own);
        // No demo row invents the standing.
        let rows = snapshot(&DemoModel::demo(), Locale::En, None, None, None);
        assert!(rows.iter().all(|row| !row.own));
    }

    #[test]
    fn draft_replaces_the_preview() {
        let mut model = DemoModel::demo();
        model.set_draft(ChatId(3), "half typed");
        let rows = snapshot(&model, Locale::En, None, None, None);
        let bimo = rows.iter().find(|row| row.id == ChatId(3)).unwrap();
        assert_eq!(bimo.draft.as_deref(), Some("half typed"));
    }

    #[test]
    fn typing_stands_ahead_of_the_draft_and_preview() {
        // The egui row state precedence: typing replaces
        // the snippet outright, a standing draft waits
        // under it, and the flag is the chat's own fact.
        let mut model = DemoModel::demo();
        model.set_draft(ChatId(3), "half typed");
        let mut chat = model.chat(ChatId(3)).unwrap().clone();
        chat.typing = true;
        let row = RowData::from_chat(&model, &chat, Locale::Id, None, None, None);
        assert!(row.typing);
        assert_eq!(row.draft.as_deref(), Some("half typed"));
        assert_eq!(i18n::t("chats.typing", Locale::Id), "sedang mengetik...");
        let idle = RowData::from_chat(
            &model,
            model.chat(ChatId(3)).unwrap(),
            Locale::En,
            None,
            None,
            None,
        );
        assert!(!idle.typing);
    }

    #[test]
    fn mention_circle_rides_the_unread_tail() {
        // The demo group carries one unread mention:
        // its row paints the circle beside the count.
        // A read settles both together, and an adopted
        // smaller unread tail caps the mention share
        // instead of leaving the circle over messages
        // no longer unread.
        let mut model = DemoModel::demo();
        let rows = snapshot(&model, Locale::En, None, None, None);
        let studio = rows.iter().find(|row| row.id == ChatId(2)).unwrap();
        assert!(studio.mentioned && studio.unread == 5);
        let plain = rows.iter().find(|row| row.id == ChatId(1)).unwrap();
        assert!(!plain.mentioned, "unread alone paints no circle");
        let mut chat = model.chat(ChatId(2)).unwrap().clone();
        chat.set_unread_count(0);
        assert_eq!(chat.mention_count, 0, "a read clears the circle");
        chat.mention_count = 3;
        chat.set_unread_count(2);
        assert_eq!(chat.mention_count, 2, "the tail caps the share");
        assert!(model.mark_read(ChatId(2)));
        assert_eq!(model.chat(ChatId(2)).unwrap().mention_count, 0);
    }

    #[test]
    fn archived_entry_only_on_the_plain_list() {
        let mut model = DemoModel::demo();
        assert!(show_archived_entry(&model, false));
        assert!(!show_archived_entry(&model, true), "no nav row over Select chats");
        model.set_search_query("alya");
        assert!(!show_archived_entry(&model, false));
        model.clear_search();
        model.set_filter(ChatFilter::Unread);
        assert!(!show_archived_entry(&model, false));
        // The demo archived chat joins the locked folder:
        // it leaves the Archived destination, so the entry
        // row leaves with it instead of standing over an
        // empty destination with a count of one.
        model.set_filter(ChatFilter::All);
        assert!(model.set_locked(ChatId(6), true));
        assert_eq!(model.archived_count(), 0);
        assert!(!show_archived_entry(&model, false));
        model.set_filter(ChatFilter::Archived);
        assert!(model.visible_chats().is_empty());
    }

    #[test]
    fn archived_channel_row_paints_no_menu_or_pick_affordance() {
        // The archived channel is the one channel the
        // chat list paints, in its state folder. Its
        // row menu door is shut and Select chats cannot
        // pick it, so the snapshot must carry the flag
        // that keeps the chevron, the check disc and
        // the checkbox node off the row, even hovered
        // with a stale pick standing in the selection.
        let model = DemoModel::demo();
        let mut channel = model.chats()[0].clone();
        channel.kind = crate::model::ChatKind::Channel;
        channel.archived = true;
        let mut selection = ChatSelection::new();
        selection.toggle(channel.id);
        let row = RowData::from_chat(
            &model,
            &channel,
            Locale::En,
            Some(&selection),
            Some(channel.id),
            None,
        );
        assert!(row.channel && row.selecting);
        assert!(!row.pickable(), "no check disc, no checkbox node");
        assert!(!row.picked, "a stale pick never washes the row");
        assert!(!row.shows_chevron(), "no dead menu door on hover");
        // Off Select chats the chevron stays shut too,
        // while an ordinary hovered row keeps its own.
        let idle = RowData::from_chat(&model, &channel, Locale::En, None, Some(channel.id), None);
        assert!(!idle.shows_chevron());
        let plain = RowData::from_chat(
            &model,
            &model.chats()[0],
            Locale::En,
            None,
            Some(model.chats()[0].id),
            None,
        );
        assert!(!plain.channel && plain.shows_chevron());
        let picking =
            RowData::from_chat(&model, &model.chats()[0], Locale::En, Some(&selection), None, None);
        assert!(picking.pickable());
    }

    #[test]
    fn chevron_overlays_without_raising_the_snippet_line() {
        // Centred on the 20 pt snippet line, ending 4 pt
        // short of the row edge: the text column pads 6,
        // so the square stands 2 past the line's edge.
        assert_eq!(chevron_offsets(20.0), (-2.0, -4.0));
        // The reserve the preview truncates against: the
        // square's left edge 32 pt short of the row edge,
        // the preview 6 pt short of that, the egui right
        // limit. The spacer is the reserve less the 6 pt
        // flex gap and the 6 pt column pad.
        assert_eq!(CHEVRON_RESERVE, CHEVRON_SIZE + 4.0 + 6.0);
        assert_eq!(CHEVRON_RESERVE - 12.0, CHEVRON_SIZE - 2.0);
    }

    #[test]
    fn control_stops_activate_their_pointer_picks() {
        assert_eq!(control_action(FOCUS_KEBAB), Some(ChatListAction::OpenMenu));
        assert_eq!(control_action(FOCUS_SELECTION_CLOSE), Some(ChatListAction::SelectionClose));
        for action in
            [BulkAction::Archive, BulkAction::Mute, BulkAction::MarkRead, BulkAction::Delete]
        {
            assert_eq!(
                control_action(bulk_focus_stop(action)),
                Some(ChatListAction::SelectionBulk(action))
            );
        }
        // The row list and foreign stops activate nothing
        // here; the list walk owns its Enter.
        assert_eq!(control_action(FOCUS_LIST), None);
        assert_eq!(control_action("nav-chats"), None);
    }

    #[test]
    fn empty_kind_names_its_cause() {
        let mut model = DemoModel::demo();
        model.set_search_query("no such text");
        assert_eq!(empty_kind(&model), EmptyKind::Search("no such text".to_owned()));
        model.clear_search();
        model.set_filter(ChatFilter::Archived);
        assert_eq!(empty_kind(&model), EmptyKind::Archived);
        model.set_filter(ChatFilter::Favorites);
        assert_eq!(empty_kind(&model), EmptyKind::Filter(ChatFilter::Favorites));
    }

    #[test]
    fn badge_and_time_labels() {
        assert_eq!(badge_label(1), "1");
        assert_eq!(badge_label(99), "99");
        assert_eq!(badge_label(100), "99+");
        let model = DemoModel::demo();
        assert_eq!(time_label(model.now_minutes(), model.now_minutes(), Locale::En), "18:42");
        assert_eq!(
            time_label(model.now_minutes() - 24 * 60, model.now_minutes(), Locale::En),
            "Yesterday"
        );
    }

    #[test]
    fn picked_wash_overlays_the_selected_fill() {
        for theme in [Theme::dark(), Theme::light()] {
            let colors = theme.colors;
            let (_, selected_fill) = row_washes(theme);
            assert_eq!(picked_wash(theme, false), colors.accent.mix(colors.bg_panel, 0.89));
            assert_eq!(picked_wash(theme, true), colors.accent.mix(selected_fill, 0.89));
            assert_ne!(
                picked_wash(theme, true),
                picked_wash(theme, false),
                "a picked open chat stays distinct from other picked rows"
            );
        }
    }

    #[test]
    fn snapshot_carries_the_avatar_kind_fact() {
        let model = DemoModel::demo();
        let rows = snapshot(&model, Locale::En, None, None, None);
        // Studio Slicing and Keluarga are the demo groups;
        // every other visible row is a direct chat, so the
        // facade paints the group glyph only where native
        // does.
        let groups: Vec<u32> = rows.iter().filter(|row| row.group).map(|row| row.id.0).collect();
        assert_eq!(groups, vec![2, 5]);
        // Only the labelled demo Meta AI fixture carries
        // the flag, so only its row wears the flower.
        let bots: Vec<u32> = rows.iter().filter(|row| row.meta_ai).map(|row| row.id.0).collect();
        assert_eq!(bots, vec![8]);
        // The bot row alone wears the verified badge in
        // the demo roster, the egui convert rule; no
        // direct or group row invents one.
        let badged: Vec<u32> = rows.iter().filter(|row| row.verified).map(|row| row.id.0).collect();
        assert_eq!(badged, vec![8]);
    }

    #[test]
    fn snapshot_carries_the_community_parent_line() {
        let model = DemoModel::demo();
        let rows = snapshot(&model, Locale::En, None, None, None);
        // Studio Slicing stands in the Informatika 26
        // community's joined subgroups, so its row alone
        // carries the parent line and the taller height;
        // Keluarga is a group outside any community and
        // every direct row carries none.
        let parents: Vec<(u32, &str)> = rows
            .iter()
            .filter_map(|row| row.parent.as_ref().map(|parent| (row.id.0, parent.name.as_str())))
            .collect();
        assert_eq!(parents, vec![(2, "Informatika 26")]);
        for row in &rows {
            let want = if row.id.0 == 2 { PARENT_ROW_H } else { ROW_H };
            assert_eq!(row.height(), want, "row {} height", row.id.0);
        }
        assert_eq!(PARENT_ROW_H, ROW_H + 17.0);
    }

    #[test]
    fn search_query_marks_title_and_preview_matches() {
        // The egui row highlight: case-folded, every
        // query word marked in text order on the title
        // and on the preview, nothing marked at rest.
        assert_eq!(highlight_ranges("Studio Slicing", "slicing studio"), vec![0..6, 7..14]);
        assert_eq!(highlight_ranges("Citra: Virtual list holds.", "VIRTUAL"), vec![7..14]);
        assert!(highlight_ranges("Studio Slicing", "").is_empty());
        assert!(highlight_ranges("Studio Slicing", "  ").is_empty());
        assert!(highlight_ranges("Studio Slicing", "zzz").is_empty());
        // A query that surfaces a demo row by its
        // preview marks that preview, the row the
        // search pill narrowed to.
        let mut model = DemoModel::demo();
        model.set_search_query("virtual");
        let rows = snapshot(&model, Locale::En, None, None, None);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, ChatId(2));
        assert_eq!(highlight_ranges(&rows[0].preview, model.search_query()), vec![7..14]);
        assert!(highlight_ranges(&rows[0].name, model.search_query()).is_empty());
    }

    #[test]
    fn washes_separate_in_both_schemes() {
        for theme in [Theme::dark(), Theme::light()] {
            let (hover, selected) = row_washes(theme);
            assert_ne!(hover, theme.colors.bg_panel, "hover leaves the panel");
            assert_ne!(hover, selected, "hover and selected differ");
        }
    }
}

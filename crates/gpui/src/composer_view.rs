//! GPUI entity adapter for [`ComposerState`]: the platform glue the
//! pure state module deliberately does not own.
//!
//! Wiring: `lib.rs` declares the module, the shell calls
//! [`register_key_bindings`] at startup through its own
//! register entry, creates the entity with
//! `cx.new(ComposerView::new)`, subscribes to
//! [`ComposerEvent`], feeds mention candidates with
//! [`ComposerView::set_mentions`] and quick replies with
//! [`ComposerView::set_quick_replies`], and keeps the scheme,
//! the Advanced render scale and the locale current with
//! [`ComposerView::set_scheme`],
//! [`ComposerView::set_render_scale`] and
//! [`ComposerView::set_locale`].
//!
//! API basis, read before writing: docs.rs/gpui-ce (the crate
//! `Cargo.toml` pins as `gpui = { package = "gpui-ce", version =
//! "0.2" }`), trait `EntityInputHandler`, its worked example
//! (`canvas` paint calling `Window::handle_input(&focus_handle,
//! ElementInputHandler::new(bounds, view), cx)`), the keyboard
//! guide (`actions!`, `KeyBinding::new(key, action, Some(context))`,
//! `App::bind_keys`, `key_context` + `track_focus` + `on_action`,
//! `secondary` modifier, key names `enter`/`backspace`/`left`),
//! the text-input guide (typed text and IME arrive through the
//! input handler, editing commands through key bindings; UTF-16
//! ranges at the platform boundary), `ClipboardItem`
//! (`new_string`, `text()`, `entries()`, `App::read_from_clipboard`
//! / `App::write_to_clipboard`), `ClipboardEntry`
//! (`String`/`Image`/`ExternalPaths`), `ExternalPaths(pub
//! SmallVec<[PathBuf; 2]>)`, `StatefulInteractiveElement`
//! (`role`, `aria_label`, `aria_description`, `aria_value`,
//! `aria_placeholder`, `aria_selected`; all need an `id` first),
//! `Role::{MultilineTextInput, Button, ListBox, ListBoxOption,
//! Toolbar}`, and `Focusable::focus_handle`.
//!
//! The module compiles and tests against the pinned
//! gpui-ce 0.2 on the worker-box gate. What stays
//! UNVERIFIED is device behaviour: IME composition and
//! candidate placement, clipboard round trips, and focus
//! on a real GPU window.
//! - `bounds_for_range` / `character_index_for_point` geometry:
//!   approximated from the last painted field bounds and the type
//!   ladder, not shaped text. Candidate-window placement is rough
//!   until a shaped-line cache lands; the ranges themselves are
//!   exact UTF-16 forwards into `ComposerState`.
//! - Button marks paint through the vector icon facade
//!   (`crate::icons`); the formatting letters stay text, as
//!   native paints them.
//! - Formatting shortcuts (`secondary-b/i`, `secondary-shift-x/m`)
//!   are a local choice, not a measured native binding.

use std::cell::RefCell;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    actions, canvas, div, prelude::*, px, App, Bounds, ClipboardEntry, ClipboardItem, Context,
    ElementInputHandler, EntityInputHandler, EventEmitter, FocusHandle, Focusable, KeyBinding,
    MouseButton, Pixels, Point, Role, UTF16Selection, Window,
};

use crate::a11y;
use crate::composer::{
    format_core_range, Clipboard, ClipboardPayload, ComposerState, Format, PasteOutcome,
    TextDirection,
};
use crate::i18n::{self, Locale};
use crate::icons::{self, Icon};
use crate::theme::{Scheme, Theme};

/// Key context every composer binding is scoped to. The root
/// element declares it; a mismatch here is silent, so it lives in
/// one constant shared by registration and render.
pub const KEY_CONTEXT: &str = "Composer";

actions!(
    composer,
    [
        Send,
        NewLine,
        Backspace,
        Delete,
        DeleteWordBackward,
        DeleteWordForward,
        Left,
        Right,
        Up,
        Down,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        WordLeft,
        WordRight,
        SelectWordLeft,
        SelectWordRight,
        LineStart,
        LineEnd,
        SelectLineStart,
        SelectLineEnd,
        DocumentStart,
        DocumentEnd,
        SelectDocumentStart,
        SelectDocumentEnd,
        SelectAll,
        Undo,
        Redo,
        Copy,
        Cut,
        Paste,
        CompleteMention,
        DismissPopup,
        ToggleBold,
        ToggleItalic,
        ToggleStrikethrough,
        ToggleMonospace,
        ToggleFormattingToolbar
    ]
);

/// Install the editing key bindings. Call once at startup, before
/// opening a window; typing itself needs no binding, it arrives
/// through `EntityInputHandler`.
pub fn register_key_bindings(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("enter", Send, context),
        KeyBinding::new("shift-enter", NewLine, context),
        KeyBinding::new("backspace", Backspace, context),
        KeyBinding::new("delete", Delete, context),
        KeyBinding::new("alt-backspace", DeleteWordBackward, context),
        KeyBinding::new("secondary-backspace", DeleteWordBackward, context),
        KeyBinding::new("alt-delete", DeleteWordForward, context),
        KeyBinding::new("left", Left, context),
        KeyBinding::new("right", Right, context),
        KeyBinding::new("up", Up, context),
        KeyBinding::new("down", Down, context),
        KeyBinding::new("shift-left", SelectLeft, context),
        KeyBinding::new("shift-right", SelectRight, context),
        KeyBinding::new("shift-up", SelectUp, context),
        KeyBinding::new("shift-down", SelectDown, context),
        KeyBinding::new("alt-left", WordLeft, context),
        KeyBinding::new("alt-right", WordRight, context),
        KeyBinding::new("alt-shift-left", SelectWordLeft, context),
        KeyBinding::new("alt-shift-right", SelectWordRight, context),
        KeyBinding::new("home", LineStart, context),
        KeyBinding::new("end", LineEnd, context),
        KeyBinding::new("shift-home", SelectLineStart, context),
        KeyBinding::new("shift-end", SelectLineEnd, context),
        KeyBinding::new("secondary-left", LineStart, context),
        KeyBinding::new("secondary-right", LineEnd, context),
        KeyBinding::new("secondary-shift-left", SelectLineStart, context),
        KeyBinding::new("secondary-shift-right", SelectLineEnd, context),
        KeyBinding::new("secondary-home", DocumentStart, context),
        KeyBinding::new("secondary-end", DocumentEnd, context),
        KeyBinding::new("secondary-shift-home", SelectDocumentStart, context),
        KeyBinding::new("secondary-shift-end", SelectDocumentEnd, context),
        KeyBinding::new("secondary-a", SelectAll, context),
        KeyBinding::new("secondary-z", Undo, context),
        KeyBinding::new("secondary-shift-z", Redo, context),
        KeyBinding::new("secondary-y", Redo, context),
        KeyBinding::new("secondary-c", Copy, context),
        KeyBinding::new("secondary-x", Cut, context),
        KeyBinding::new("secondary-v", Paste, context),
        KeyBinding::new("tab", CompleteMention, context),
        KeyBinding::new("escape", DismissPopup, context),
        KeyBinding::new("secondary-b", ToggleBold, context),
        KeyBinding::new("secondary-i", ToggleItalic, context),
        KeyBinding::new("secondary-shift-x", ToggleStrikethrough, context),
        KeyBinding::new("secondary-shift-m", ToggleMonospace, context),
        KeyBinding::new("secondary-shift-f", ToggleFormattingToolbar, context),
    ]);
}

/// One `@mention` candidate the caller supplies, from the
/// open group's roster. The view filters by the active
/// query; it never invents participants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentionCandidate {
    /// Display name the popup row paints.
    pub name: String,
    /// Secondary line (the number). Empty hides the line.
    pub detail: String,
    /// Wire address the pick mentions. Empty only for a
    /// candidate with no address behind it, which inserts
    /// its name and mentions nobody.
    pub address: String,
}

impl MentionCandidate {
    pub fn new(
        name: impl Into<String>,
        detail: impl Into<String>,
        address: impl Into<String>,
    ) -> Self {
        Self { name: name.into(), detail: detail.into(), address: address.into() }
    }

    /// The body span a pick inserts, the egui
    /// `mention_span_for`: `@` plus the address user part,
    /// the form the receive side substitutes back to the
    /// display name. An address with no `@` (the demo
    /// roster) inserts the display name instead.
    #[must_use]
    pub fn span(&self) -> String {
        match self.address.split_once('@') {
            Some((user, _)) if !user.is_empty() => {
                format!("@{}", user.split(':').next().unwrap_or(user))
            }
            _ => format!("@{}", self.name),
        }
    }
}

/// One mention the user picked from the popup: the wire
/// address and the exact span the pick inserted, recorded
/// for the send path the egui `MentionPick` way. Only a
/// span still standing in the sent body attaches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentionPick {
    pub address: String,
    pub span: String,
}

/// The mention set one sent body still stands for, the
/// egui `mention_send_set`: a pick attaches only while
/// its span stands as its own token (a longer digit run
/// that merely starts with the picked number attaches
/// nothing), ordered by where the span stands, one entry
/// per address.
#[must_use]
pub fn mention_send_set(body: &str, picks: &[MentionPick]) -> Vec<String> {
    let mut standing: Vec<(usize, &str)> = picks
        .iter()
        .filter(|pick| !pick.address.is_empty())
        .filter_map(|pick| {
            body.match_indices(&pick.span)
                .find(|(at, span)| {
                    !body[at + span.len()..].starts_with(|c: char| c.is_ascii_digit())
                })
                .map(|(at, _)| (at, pick.address.as_str()))
        })
        .collect();
    standing.sort_by_key(|(at, _)| *at);
    let mut set: Vec<String> = Vec::with_capacity(standing.len());
    for (_, address) in standing {
        if !set.iter().any(|standing| standing == address) {
            set.push(address.to_owned());
        }
    }
    set
}

/// One synced business quick reply the caller supplies
/// for the slash chooser, the egui `LiveQuickReply`
/// fields the chooser reads. The shell feeds an empty
/// set whenever the egui gate stands shut (no live
/// session, files staged, a recording standing), so
/// the slash stays a plain character there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickReplyCandidate {
    pub shortcut: String,
    pub message: String,
    pub keywords: Vec<String>,
    pub count: i32,
}

/// The slash fragment a quick-reply chooser opens for,
/// in the text up to the caret: the byte index of the
/// slash and the fragment typed after it, the egui
/// `quick_reply_fragment` rule. A slash starts a
/// fragment only at the start of the text or right
/// after whitespace, and the fragment runs to the
/// caret with no whitespace in it.
#[must_use]
pub fn quick_reply_fragment(text: &str) -> Option<(usize, &str)> {
    let slash = text.rfind('/')?;
    let before = &text[..slash];
    if !before.is_empty() && !before.ends_with(char::is_whitespace) {
        return None;
    }
    let fragment = &text[slash + 1..];
    if fragment.contains(char::is_whitespace) {
        return None;
    }
    Some((slash, fragment))
}

/// The replies one fragment matches, the egui
/// `quick_reply_matches_for` rule: the shortcut or a
/// keyword starts with the fragment, case-insensitive,
/// most-used first, capped at six. Roster order stands
/// inside one usage count.
#[must_use]
pub fn quick_reply_matches<'a>(
    replies: &'a [QuickReplyCandidate],
    fragment: &str,
) -> Vec<&'a QuickReplyCandidate> {
    let token = fragment.to_lowercase();
    let starts = |text: &str| {
        if text.is_ascii() && token.is_ascii() {
            text.len() >= token.len()
                && text.as_bytes()[..token.len()].eq_ignore_ascii_case(token.as_bytes())
        } else {
            text.to_lowercase().starts_with(&token)
        }
    };
    let mut hits: Vec<usize> = replies
        .iter()
        .enumerate()
        .filter(|(_, reply)| {
            starts(&reply.shortcut) || reply.keywords.iter().any(|keyword| starts(keyword))
        })
        .map(|(index, _)| index)
        .collect();
    hits.sort_by_key(|&index| std::cmp::Reverse(replies[index].count));
    hits.truncate(6);
    hits.into_iter().map(|index| &replies[index]).collect()
}

/// One chooser row's preview: the message whole up to
/// 48 characters, cut with an ellipsis past that, the
/// egui row rule.
#[must_use]
pub fn quick_reply_preview(message: &str) -> String {
    if message.chars().count() <= 48 {
        return message.to_owned();
    }
    let cut: String = message.chars().take(47).collect();
    format!("{cut}\u{2026}")
}

/// What the composer asks its owner to do. Text edits also emit
/// [`ComposerEvent::Changed`] so drafts and the mic/send switch in
/// the shell stay current without polling.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComposerEvent {
    /// Enter or the send button, with the trimmed message
    /// and the mention addresses its picks still stand
    /// for. The composer is already cleared when this
    /// arrives.
    Send { text: String, mentions: Vec<String> },
    /// Attach button. The owner opens the picker and stages files.
    AttachRequested,
    /// Mic press began, shown only while there is
    /// nothing to send: the native press-and-hold
    /// recording gesture starts here.
    MicPressed,
    /// Mic press released. The owner sends a held take,
    /// keeps a locked one, and locks a plain click.
    MicReleased,
    /// The held press slid up past the lock threshold:
    /// recording continues hands-free.
    MicLock,
    /// The held press slid away past the cancel
    /// threshold: the take is discarded.
    MicCancel,
    /// Emoji button toggled; the owner shows or hides its picker
    /// and calls [`ComposerView::insert_emoji`] on a pick.
    EmojiToggled(bool),
    /// Files pasted from the clipboard, for attachment staging.
    /// The text was left untouched.
    PasteAttachments(Vec<PathBuf>),
    /// Image bytes pasted from the clipboard, for photo
    /// staging through the pasted-temp flow. The text was
    /// left untouched.
    PasteImage(Vec<u8>),
    /// Text, selection, or composition changed.
    /// `user_edit` is true only when the user changed
    /// the text (typing, paste, emoji, formatting,
    /// mention completion); a programmatic `set_text`
    /// (chat switch draft restore, edit start) and a
    /// bare selection move carry false, so the shell
    /// never sends typing for text the user did not
    /// just type, the egui `input_changed` rule.
    Changed { user_edit: bool },
}

/// Which primary action the round button currently is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimaryAction {
    Mic,
    Send,
}

/// Mic while the field holds nothing sendable, send otherwise.
/// The same predicate Enter uses, so the button and the key can
/// never disagree.
/// What a plain Enter does in the composer. A standing
/// popup wins in both modes (the mention chooser or
/// the slash quick-reply chooser picks); past that,
/// the Enter to send setting decides, the egui rule.
/// Shift Enter always breaks the line and the send
/// button always sends, so neither consults this.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnterAction {
    CompletePopup,
    Send,
    NewLine,
}

#[must_use]
pub fn enter_action(enter_to_send: bool, popup_open: bool) -> EnterAction {
    if popup_open {
        EnterAction::CompletePopup
    } else if enter_to_send {
        EnterAction::Send
    } else {
        EnterAction::NewLine
    }
}

pub fn primary_action(state: &ComposerState) -> PrimaryAction {
    if state.can_send() {
        PrimaryAction::Send
    } else {
        PrimaryAction::Mic
    }
}

/// Whether `format` markers already wrap the selection's
/// non-whitespace core (inside or directly outside it), mirroring
/// `ComposerState::toggle_format` so the toolbar can show the
/// active state it would remove.
pub fn format_active(state: &ComposerState, format: Format) -> bool {
    let marker = format.marker();
    let selection = state.selection();
    let text = state.text();
    if selection.is_empty() {
        return text[..selection.start].ends_with(marker)
            && text[selection.start..].starts_with(marker);
    }
    let selection = format_core_range(text, selection);
    if selection.is_empty() {
        return false;
    }
    let inner = &text[selection.clone()];
    let wrapped_inside =
        inner.len() > marker.len() * 2 && inner.starts_with(marker) && inner.ends_with(marker);
    let wrapped_outside =
        text[..selection.start].ends_with(marker) && text[selection.end..].starts_with(marker);
    wrapped_inside || wrapped_outside
}

/// Widest the mention popup may grow: the chat list width.
/// The popup itself is full pane width up to this cap, so a
/// narrow single-pane conversation never clips it.
#[must_use]
pub fn mention_popup_max_width(theme: Theme) -> f32 {
    theme.layout.chat_list
}

/// Candidates matching the active mention query, best
/// first, capped at eight, the egui `mention_matches`
/// rule: a name starting with the fragment ranks above a
/// name merely containing it, which ranks above a
/// number-only match (the detail line's digits, or the
/// address user part's); roster order stands inside each
/// rank and a bare `@` lists the roster.
pub fn filter_mentions<'a>(
    candidates: &'a [MentionCandidate],
    query: &str,
) -> Vec<&'a MentionCandidate> {
    let token = query.to_lowercase();
    let digits: String = query.chars().filter(char::is_ascii_digit).collect();
    let digits_contain = |text: &str| {
        text.chars().filter(char::is_ascii_digit).collect::<String>().contains(&digits)
    };
    let mut ranked: Vec<(u8, usize)> = Vec::new();
    for (index, candidate) in candidates.iter().enumerate() {
        let name = candidate.name.to_lowercase();
        let rank = if !token.is_empty() && name.starts_with(&token) {
            0
        } else if !token.is_empty() && name.contains(&token) {
            1
        } else if !digits.is_empty()
            && (digits_contain(&candidate.detail)
                || candidate.address.split('@').next().is_some_and(&digits_contain))
        {
            2
        } else if token.is_empty() {
            1
        } else {
            continue;
        };
        ranked.push((rank, index));
    }
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.truncate(8);
    ranked.into_iter().map(|(_, index)| &candidates[index]).collect()
}

// ---------------------------------------------------------------------------
// Clipboard adapter
// ---------------------------------------------------------------------------

/// The pure [`Clipboard`] surface over GPUI's platform clipboard,
/// so copy/cut/paste run the exact `ComposerState` code the tests
/// cover. Construct it per command from the handler's context.
pub struct GpuiClipboard<'a> {
    cx: &'a mut App,
}

impl<'a> GpuiClipboard<'a> {
    pub fn new(cx: &'a mut App) -> Self {
        Self { cx }
    }
}

impl Clipboard for GpuiClipboard<'_> {
    fn read(&mut self) -> Option<ClipboardPayload> {
        self.cx.read_from_clipboard().and_then(|item| payload_from_item(&item))
    }

    fn write(&mut self, payload: ClipboardPayload) {
        if let ClipboardPayload::Text(text) = payload {
            self.cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        // Files are never written by the composer: copy and cut
        // only produce text payloads.
    }
}

/// Convert a platform clipboard item to the composer's payload.
/// File paths win over everything (a file copy also carries a
/// text rendering of the paths, which must not land in the
/// message), then image bytes win over text (a copied image
/// often carries a text or HTML rendering beside its pixels,
/// and the native paste stages the photo), then plain text.
/// An image in a format the staged-photo flow cannot decode
/// (SVG) is no payload at all, never a silent drop into text.
pub fn payload_from_item(item: &ClipboardItem) -> Option<ClipboardPayload> {
    for entry in item.entries() {
        if let ClipboardEntry::ExternalPaths(paths) = entry {
            let files: Vec<PathBuf> = paths.0.iter().cloned().collect();
            if !files.is_empty() {
                return Some(ClipboardPayload::Files(files));
            }
        }
    }
    for entry in item.entries() {
        if let ClipboardEntry::Image(image) = entry {
            let decodable = matches!(
                image.format,
                gpui::ImageFormat::Png
                    | gpui::ImageFormat::Jpeg
                    | gpui::ImageFormat::Gif
                    | gpui::ImageFormat::Webp
            );
            if decodable && !image.bytes().is_empty() {
                return Some(ClipboardPayload::Image(image.bytes().to_vec()));
            }
        }
    }
    item.text().filter(|text| !text.is_empty()).map(ClipboardPayload::Text)
}

// ---------------------------------------------------------------------------
// Entity
// ---------------------------------------------------------------------------

/// The composer view entity. Owns the editing state, the focus
/// handle, and the transient popup/toolbar state; the owner keeps
/// the `Entity<ComposerView>` alive and subscribes to events.
pub struct ComposerView {
    state: ComposerState,
    focus_handle: FocusHandle,
    scheme: Scheme,
    /// Advanced render scale factor (0.75 to 1.5); the
    /// shell feeds it beside the scheme so the composer
    /// tokens move with the rest of the interface.
    render_scale: f32,
    /// Interface locale for the placeholder and every
    /// accessibility label; the shell feeds it with the
    /// scheme.
    locale: Locale,
    mentions: Vec<MentionCandidate>,
    /// Picks standing in the draft, recorded at pick time
    /// for the send path; a programmatic text replacement
    /// clears them with the draft they belonged to.
    mention_picks: Vec<MentionPick>,
    mention_highlight: usize,
    quick_replies: Vec<QuickReplyCandidate>,
    /// Highlighted chooser row and the caret prefix it
    /// was chosen under: the selection resets whenever
    /// the fragment text moves, the egui rule, so a
    /// fresh fragment starts at the first match.
    quick_reply_highlight: usize,
    quick_reply_highlight_prefix: String,
    /// Draft the user dismissed the chooser for with
    /// Escape; it stays shut for exactly that draft and
    /// reopens when the draft changes, the egui rule.
    quick_reply_dismissed: Option<String>,
    /// Draft the user dismissed the popup for with Escape;
    /// the popup stays shut for exactly that draft and
    /// reopens when the draft changes, the egui rule.
    mention_dismissed: Option<String>,
    formatting_visible: bool,
    emoji_open: bool,
    /// Settings > Chats > Enter to send. On (the native
    /// default) Enter sends and Shift Enter breaks the
    /// line; off, Enter breaks the line and only the
    /// send button sends. The shell feeds it from the
    /// port settings, like the scheme.
    enter_to_send: bool,
    /// A deferred layer or the app gate stands over the
    /// composer, which holds its own focus past the
    /// shell's key handler: typing, editing commands and
    /// the send hold where they stand until the shell
    /// reports the cover lifted. The emoji panel and
    /// the attach menu are the composer's own popovers
    /// and never set this.
    covered: bool,
    /// Settings > Chats > Replace text with emoji: a
    /// completed emoticon converts as the user types,
    /// the egui rule. The shell feeds it from the port
    /// settings, like Enter to send.
    replace_emoticons: bool,
    /// Settings > Chats > Spell check: misspellings
    /// underline in the field over the shared English
    /// and Indonesian dictionaries.
    spell_check: bool,
    /// The lazily built checker and the personal words
    /// it was built with; rebuilt when they change.
    spell_checker: Option<spell::SpellChecker>,
    spell_personal: Vec<String>,
    /// Last painted field bounds, recorded by the input canvas so
    /// `bounds_for_range` can answer between frames.
    field_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    /// Where the mic press began, while it stands; the
    /// slide thresholds measure from here.
    mic_press: Option<Point<Pixels>>,
    /// The standing press already reported its lock or
    /// cancel slide, so it reports once.
    mic_slide_reported: bool,
}

impl ComposerView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self::with_state(ComposerState::new(), cx)
    }

    pub fn with_state(state: ComposerState, cx: &mut Context<Self>) -> Self {
        Self {
            state,
            focus_handle: cx.focus_handle(),
            scheme: Scheme::default(),
            render_scale: 1.0,
            locale: Locale::default(),
            mentions: Vec::new(),
            mention_picks: Vec::new(),
            mention_highlight: 0,
            mention_dismissed: None,
            quick_replies: Vec::new(),
            quick_reply_highlight: 0,
            quick_reply_highlight_prefix: String::new(),
            quick_reply_dismissed: None,
            formatting_visible: false,
            emoji_open: false,
            enter_to_send: true,
            covered: false,
            replace_emoticons: true,
            spell_check: true,
            spell_checker: None,
            spell_personal: Vec::new(),
            field_bounds: Rc::new(RefCell::new(None)),
            mic_press: None,
            mic_slide_reported: false,
        }
    }

    pub fn state(&self) -> &ComposerState {
        &self.state
    }

    pub fn text(&self) -> &str {
        self.state.text()
    }

    /// Replace the draft outright (chat switch, draft
    /// restore, edit start). Programmatic: the change
    /// reports `user_edit: false` and never reads as
    /// typing.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.state.set_text(text);
        self.mention_picks.clear();
        self.reset_popups();
        self.changed_programmatic(cx);
    }

    /// Re-record the picks behind a restored send (a send
    /// a covering layer handed back): each address takes
    /// its span from the standing roster, or from the
    /// address itself when the roster no longer names it,
    /// so the restored draft mentions the same people
    /// when it finally leaves.
    pub fn restore_mentions(&mut self, mentions: &[String]) {
        self.mention_picks = mentions
            .iter()
            .map(|address| {
                let span = self
                    .mentions
                    .iter()
                    .find(|candidate| &candidate.address == address)
                    .map_or_else(
                        || {
                            let user = address.split('@').next().unwrap_or(address);
                            format!("@{}", user.split(':').next().unwrap_or(user))
                        },
                        MentionCandidate::span,
                    );
                MentionPick { address: address.clone(), span }
            })
            .collect();
    }

    pub fn set_enter_to_send(&mut self, enter_to_send: bool) {
        self.enter_to_send = enter_to_send;
    }

    /// Report whether a layer covers the composer. The
    /// shell calls this each render; only a change
    /// repaints, so a steady frame stays quiet.
    pub fn set_covered(&mut self, covered: bool, cx: &mut Context<Self>) {
        if self.covered != covered {
            self.covered = covered;
            cx.notify();
        }
    }

    /// Feed the Chats settings the composer honors
    /// itself: emoticon replacement, spell check and
    /// the personal dictionary. The checker builds on
    /// first need and rebuilds when the words change.
    pub fn set_chat_settings(
        &mut self,
        replace_emoticons: bool,
        spell_check: bool,
        spell_personal: &[String],
    ) {
        self.replace_emoticons = replace_emoticons;
        self.spell_check = spell_check;
        if self.spell_personal != spell_personal {
            self.spell_personal = spell_personal.to_vec();
            self.spell_checker = None;
        }
    }

    /// Session-known names (chat titles) are never
    /// misspellings, the egui seeding.
    pub fn add_spell_names(&mut self, names: Vec<String>) {
        if !self.spell_check {
            return;
        }
        if let Some(checker) = self.checker() {
            checker.add_names(names);
        }
    }

    fn checker(&mut self) -> Option<&mut spell::SpellChecker> {
        if self.spell_checker.is_none() {
            self.spell_checker = spell::SpellChecker::new(&self.spell_personal);
        }
        self.spell_checker.as_mut()
    }

    /// The draft's misspelled ranges under the standing
    /// settings; empty when spell check is off or the
    /// engine failed to build.
    fn misspellings(&mut self) -> Vec<Range<usize>> {
        if !self.spell_check || self.state.is_composing() {
            return Vec::new();
        }
        let text = self.state.text().to_owned();
        let caret = self.state.cursor();
        match self.checker() {
            Some(checker) => checker.misspellings(&text, Some(caret)),
            None => Vec::new(),
        }
    }

    /// Convert completed emoticons after an edit, when
    /// the setting stands on.
    fn convert_emoticons(&mut self) {
        if self.replace_emoticons {
            self.state.replace_emoticons_in_place();
        }
    }

    pub fn set_scheme(&mut self, scheme: Scheme, cx: &mut Context<Self>) {
        if self.scheme != scheme {
            self.scheme = scheme;
            cx.notify();
        }
    }

    /// Feed the Advanced render scale factor beside the
    /// scheme; every theme this view builds stands scaled
    /// by it, the shell rule.
    pub fn set_render_scale(&mut self, factor: f32, cx: &mut Context<Self>) {
        if self.render_scale != factor {
            self.render_scale = factor;
            cx.notify();
        }
    }

    /// Feed the interface locale: the placeholder, the
    /// field's accessibility words and every button
    /// label repaint in it.
    pub fn set_locale(&mut self, locale: Locale, cx: &mut Context<Self>) {
        if self.locale != locale {
            self.locale = locale;
            self.state.set_locale(locale);
            cx.notify();
        }
    }

    fn theme(&self) -> Theme {
        Theme::for_scheme(self.scheme).scaled(self.render_scale)
    }

    /// Supply the current chat's mention candidates.
    pub fn set_mentions(&mut self, mentions: Vec<MentionCandidate>, cx: &mut Context<Self>) {
        self.mentions = mentions;
        self.mention_highlight = 0;
        cx.notify();
    }

    /// Supply the synced quick replies for the slash
    /// chooser. An empty set (the shell's gate shut)
    /// leaves the slash a plain character.
    pub fn set_quick_replies(
        &mut self,
        replies: Vec<QuickReplyCandidate>,
        cx: &mut Context<Self>,
    ) {
        self.quick_replies = replies;
        cx.notify();
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
    }

    /// Insert a picked emoji as its own undo step and refocus the
    /// field, so typing continues where the picker interrupted it.
    pub fn insert_emoji(&mut self, emoji: &str, window: &mut Window, cx: &mut Context<Self>) {
        // Covered, the pick holds in the shell until the
        // cover lifts; it never lands or steals focus
        // behind a backdrop.
        if self.covered {
            return;
        }
        if self.state.insert_emoji(emoji) {
            self.after_edit(window, cx);
        }
        self.focus(window, cx);
    }

    pub fn formatting_visible(&self) -> bool {
        self.formatting_visible
    }

    pub fn emoji_open(&self) -> bool {
        self.emoji_open
    }

    // -- popup state ---------------------------------------------------------

    /// Candidates for the popup right now, or empty when no
    /// mention is being typed, it was dismissed, or nothing
    /// matches. One predicate drives render, Enter, Tab, arrows
    /// and Escape so they cannot disagree about "open".
    fn mention_candidates(&self) -> Vec<&MentionCandidate> {
        let Some(query) = self.state.mention_query() else {
            return Vec::new();
        };
        if self.mention_dismissed.as_deref() == Some(self.state.text()) {
            return Vec::new();
        }
        filter_mentions(&self.mentions, &query.query)
    }

    fn mention_open(&self) -> bool {
        !self.mention_candidates().is_empty()
    }

    /// The caret prefix and slash byte index while a
    /// quick-reply fragment stands open, or `None`:
    /// no selection, no composition, not dismissed for
    /// this exact draft, and at least one match. One
    /// predicate drives render, Enter, arrows and
    /// Escape so they cannot disagree about "open",
    /// the mention discipline.
    fn quick_reply_fragment_at_caret(&self) -> Option<usize> {
        if self.state.has_selection() || self.state.is_composing() {
            return None;
        }
        if self.quick_reply_dismissed.as_deref() == Some(self.state.text()) {
            return None;
        }
        let prefix = &self.state.text()[..self.state.cursor()];
        let (slash, fragment) = quick_reply_fragment(prefix)?;
        if quick_reply_matches(&self.quick_replies, fragment).is_empty() {
            return None;
        }
        Some(slash)
    }

    fn quick_reply_candidates(&self) -> Vec<&QuickReplyCandidate> {
        if self.quick_reply_fragment_at_caret().is_none() {
            return Vec::new();
        }
        let prefix = &self.state.text()[..self.state.cursor()];
        let Some((_, fragment)) = quick_reply_fragment(prefix) else {
            return Vec::new();
        };
        quick_reply_matches(&self.quick_replies, fragment)
    }

    fn quick_reply_open(&self) -> bool {
        self.quick_reply_fragment_at_caret().is_some()
    }

    /// The highlighted row for the standing prefix: a
    /// highlight chosen under another fragment resets
    /// to the first (most-used) match, the egui rule.
    fn quick_reply_highlight(&self, count: usize) -> usize {
        let prefix = &self.state.text()[..self.state.cursor()];
        if self.quick_reply_highlight_prefix == prefix {
            self.quick_reply_highlight.min(count.saturating_sub(1))
        } else {
            0
        }
    }

    /// Apply one chooser pick: only the fragment is
    /// replaced, the text before the slash and after
    /// the caret stays, the reply lands where the
    /// fragment was with the caret after it, and the
    /// draft stays unsent for editing, the egui pick.
    fn apply_quick_reply_pick(&mut self, message: &str) -> bool {
        let Some(slash) = self.quick_reply_fragment_at_caret() else {
            return false;
        };
        let caret = self.state.cursor();
        self.state.replace_range(slash..caret, message);
        self.quick_reply_highlight = 0;
        self.quick_reply_highlight_prefix.clear();
        self.quick_reply_dismissed = None;
        true
    }

    fn complete_highlighted_quick_reply(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.covered {
            return false;
        }
        let candidates = self.quick_reply_candidates();
        let Some(candidate) = candidates.get(self.quick_reply_highlight(candidates.len())) else {
            return false;
        };
        let message = candidate.message.clone();
        if self.apply_quick_reply_pick(&message) {
            self.after_edit(window, cx);
            true
        } else {
            false
        }
    }

    /// Apply one popup pick: the fragment becomes the
    /// candidate's span plus a space, and the pick is
    /// recorded (one entry per address) for the send
    /// path, the egui chooser pick.
    fn apply_mention_pick(&mut self, candidate: &MentionCandidate) -> bool {
        let span = candidate.span();
        let Some(inserted) = span.strip_prefix('@') else {
            return false;
        };
        if !self.state.complete_mention(inserted) {
            return false;
        }
        if !candidate.address.is_empty() {
            self.mention_picks.retain(|pick| pick.address != candidate.address);
            self.mention_picks.push(MentionPick { address: candidate.address.clone(), span });
        }
        self.mention_highlight = 0;
        self.mention_dismissed = None;
        true
    }

    fn complete_highlighted_mention(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.covered {
            return false;
        }
        let candidates = self.mention_candidates();
        let Some(candidate) =
            candidates.get(self.mention_highlight.min(candidates.len().saturating_sub(1)))
        else {
            return false;
        };
        let candidate = (*candidate).clone();
        if self.apply_mention_pick(&candidate) {
            self.after_edit(window, cx);
            true
        } else {
            false
        }
    }

    fn reset_popups(&mut self) {
        self.mention_highlight = 0;
        self.mention_dismissed = None;
        self.quick_reply_highlight = 0;
        self.quick_reply_highlight_prefix.clear();
        self.quick_reply_dismissed = None;
        self.formatting_visible = false;
        self.emoji_open = false;
    }

    // -- change plumbing -------------------------------------------------------

    fn changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(ComposerEvent::Changed { user_edit: true });
        cx.notify();
    }

    /// A change the user did not type: programmatic
    /// text replacement or a bare selection move.
    fn changed_programmatic(&mut self, cx: &mut Context<Self>) {
        cx.emit(ComposerEvent::Changed { user_edit: false });
        cx.notify();
    }

    /// After an application-driven edit: keep the platform text
    /// services in sync, then report. Platform-driven edits
    /// (typed text, IME) skip the notify calls; the platform
    /// already knows.
    fn after_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let _ = window;
        self.convert_emoticons();
        self.changed(cx);
    }

    fn after_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let _ = window;
        self.changed_programmatic(cx);
    }

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        if self.complete_highlighted_mention(window, cx) {
            return;
        }
        if let Some(message) = self.state.take_message() {
            self.reset_popups();
            let mentions = mention_send_set(&message, &self.mention_picks);
            self.mention_picks.clear();
            let _ = window;
            cx.emit(ComposerEvent::Send { text: message, mentions });
            self.changed(cx);
        }
    }

    fn paste_payload(
        &mut self,
        payload: Option<ClipboardPayload>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.covered {
            return;
        }
        let Some(payload) = payload else { return };
        match self.state.paste(payload) {
            PasteOutcome::Inserted => self.after_edit(window, cx),
            PasteOutcome::Attachments(files) => {
                cx.emit(ComposerEvent::PasteAttachments(files));
                cx.notify();
            }
            PasteOutcome::Image(bytes) => {
                cx.emit(ComposerEvent::PasteImage(bytes));
                cx.notify();
            }
            PasteOutcome::Empty => {}
        }
    }

    // -- action handlers ---------------------------------------------------------
    //
    // Left/right are visual: in an RTL paragraph the left arrow
    // moves to the next logical grapheme. ComposerState movement
    // is logical, so the mapping flips here, once.
    //
    // Every handler holds while a layer covers the composer
    // (`covered`), Escape and Tab excepted: those propagate so
    // the covering layer peels or holds the press itself, and
    // no popup of the composer's own closes behind a backdrop.

    fn move_horizontal(
        &mut self,
        visual_left: bool,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rtl = self.state.cursor_line_direction() == TextDirection::Rtl;
        if visual_left != rtl {
            self.state.move_left(extend);
        } else {
            self.state.move_right(extend);
        }
        self.after_selection(window, cx);
    }

    fn move_word(
        &mut self,
        visual_left: bool,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rtl = self.state.cursor_line_direction() == TextDirection::Rtl;
        if visual_left != rtl {
            self.state.move_word_left(extend);
        } else {
            self.state.move_word_right(extend);
        }
        self.after_selection(window, cx);
    }

    fn on_send(&mut self, _: &Send, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        match enter_action(self.enter_to_send, self.mention_open() || self.quick_reply_open()) {
            // The slash chooser owns Enter while it
            // stands, the egui gate: the keystroke picks
            // a reply instead of sending the fragment.
            EnterAction::CompletePopup if self.complete_highlighted_quick_reply(window, cx) => {}
            EnterAction::CompletePopup | EnterAction::Send => self.send(window, cx),
            EnterAction::NewLine => {
                self.state.insert_newline();
                self.after_edit(window, cx);
            }
        }
    }

    fn on_new_line(&mut self, _: &NewLine, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        self.state.insert_newline();
        self.after_edit(window, cx);
    }

    fn on_backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        if self.state.delete_backward() {
            self.after_edit(window, cx);
        }
    }

    fn on_delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        if self.state.delete_forward() {
            self.after_edit(window, cx);
        }
    }

    fn on_delete_word_backward(
        &mut self,
        _: &DeleteWordBackward,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.covered {
            return;
        }
        if self.state.delete_word_backward() {
            self.after_edit(window, cx);
        }
    }

    fn on_delete_word_forward(
        &mut self,
        _: &DeleteWordForward,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.covered {
            return;
        }
        if self.state.delete_word_forward() {
            self.after_edit(window, cx);
        }
    }

    fn on_left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        self.move_horizontal(true, false, window, cx);
    }

    fn on_right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        self.move_horizontal(false, false, window, cx);
    }

    fn on_select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        self.move_horizontal(true, true, window, cx);
    }

    fn on_select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        self.move_horizontal(false, true, window, cx);
    }

    fn on_up(&mut self, _: &Up, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        let count = self.mention_candidates().len();
        let quick_count = self.quick_reply_candidates().len();
        if count > 0 {
            // The egui chooser wraps at both ends.
            self.mention_highlight = (self.mention_highlight.min(count - 1) + count - 1) % count;
            cx.notify();
        } else if quick_count > 0 {
            let highlight = self.quick_reply_highlight(quick_count);
            self.quick_reply_highlight = (highlight + quick_count - 1) % quick_count;
            self.quick_reply_highlight_prefix =
                self.state.text()[..self.state.cursor()].to_owned();
            cx.notify();
        } else if self.state.move_up(false) {
            self.after_selection(window, cx);
        } else {
            self.state.move_document_start(false);
            self.after_selection(window, cx);
        }
    }

    fn on_down(&mut self, _: &Down, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        let count = self.mention_candidates().len();
        let quick_count = self.quick_reply_candidates().len();
        if count > 0 {
            self.mention_highlight = (self.mention_highlight.min(count - 1) + 1) % count;
            cx.notify();
        } else if quick_count > 0 {
            let highlight = self.quick_reply_highlight(quick_count);
            self.quick_reply_highlight = (highlight + 1) % quick_count;
            self.quick_reply_highlight_prefix =
                self.state.text()[..self.state.cursor()].to_owned();
            cx.notify();
        } else if self.state.move_down(false) {
            self.after_selection(window, cx);
        } else {
            self.state.move_document_end(false);
            self.after_selection(window, cx);
        }
    }

    fn on_select_up(&mut self, _: &SelectUp, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        self.state.move_up(true);
        self.after_selection(window, cx);
    }

    fn on_select_down(&mut self, _: &SelectDown, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        self.state.move_down(true);
        self.after_selection(window, cx);
    }

    fn on_word_left(&mut self, _: &WordLeft, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        self.move_word(true, false, window, cx);
    }

    fn on_word_right(&mut self, _: &WordRight, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        self.move_word(false, false, window, cx);
    }

    fn on_select_word_left(
        &mut self,
        _: &SelectWordLeft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.covered {
            return;
        }
        self.move_word(true, true, window, cx);
    }

    fn on_select_word_right(
        &mut self,
        _: &SelectWordRight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.covered {
            return;
        }
        self.move_word(false, true, window, cx);
    }

    fn on_line_start(&mut self, _: &LineStart, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        self.state.move_line_start(false);
        self.after_selection(window, cx);
    }

    fn on_line_end(&mut self, _: &LineEnd, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        self.state.move_line_end(false);
        self.after_selection(window, cx);
    }

    fn on_select_line_start(
        &mut self,
        _: &SelectLineStart,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.covered {
            return;
        }
        self.state.move_line_start(true);
        self.after_selection(window, cx);
    }

    fn on_select_line_end(
        &mut self,
        _: &SelectLineEnd,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.covered {
            return;
        }
        self.state.move_line_end(true);
        self.after_selection(window, cx);
    }

    fn on_document_start(
        &mut self,
        _: &DocumentStart,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.covered {
            return;
        }
        self.state.move_document_start(false);
        self.after_selection(window, cx);
    }

    fn on_document_end(&mut self, _: &DocumentEnd, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        self.state.move_document_end(false);
        self.after_selection(window, cx);
    }

    fn on_select_document_start(
        &mut self,
        _: &SelectDocumentStart,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.covered {
            return;
        }
        self.state.move_document_start(true);
        self.after_selection(window, cx);
    }

    fn on_select_document_end(
        &mut self,
        _: &SelectDocumentEnd,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.covered {
            return;
        }
        self.state.move_document_end(true);
        self.after_selection(window, cx);
    }

    fn on_select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        self.state.select_all();
        self.after_selection(window, cx);
    }

    fn on_undo(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        if self.state.undo() {
            self.after_edit(window, cx);
        }
    }

    fn on_redo(&mut self, _: &Redo, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        if self.state.redo() {
            self.after_edit(window, cx);
        }
    }

    fn on_copy(&mut self, _: &Copy, _window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        let mut clipboard = GpuiClipboard::new(cx);
        self.state.copy_to(&mut clipboard);
    }

    fn on_cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        let mut clipboard = GpuiClipboard::new(cx);
        if self.state.cut_to(&mut clipboard) {
            self.after_edit(window, cx);
        }
    }

    fn on_paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        let mut clipboard = GpuiClipboard::new(cx);
        let payload = clipboard.read();
        self.paste_payload(payload, window, cx);
    }

    fn on_complete_mention(
        &mut self,
        _: &CompleteMention,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Tab only completes while the popup is open; otherwise it
        // propagates so focus traversal keeps working.
        if !self.complete_highlighted_mention(window, cx) {
            cx.propagate();
        }
    }

    fn on_dismiss_popup(&mut self, _: &DismissPopup, _window: &mut Window, cx: &mut Context<Self>) {
        // Covered, Escape belongs to the covering layer:
        // propagate instead of closing a popup of the
        // composer's own behind its backdrop.
        if self.covered {
            cx.propagate();
            return;
        }
        if let Some(query) = self.state.mention_query() {
            if self.mention_open() {
                let _ = query;
                self.mention_dismissed = Some(self.state.text().to_owned());
                cx.notify();
                return;
            }
        }
        if self.quick_reply_open() {
            self.quick_reply_dismissed = Some(self.state.text().to_owned());
            cx.notify();
            return;
        }
        if self.emoji_open {
            self.emoji_open = false;
            cx.emit(ComposerEvent::EmojiToggled(false));
            cx.notify();
        } else if self.formatting_visible {
            self.formatting_visible = false;
            cx.notify();
        } else {
            cx.propagate();
        }
    }

    fn toggle_format(&mut self, format: Format, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        self.state.toggle_format(format);
        self.after_edit(window, cx);
        self.focus(window, cx);
    }

    fn on_toggle_bold(&mut self, _: &ToggleBold, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        self.toggle_format(Format::Bold, window, cx);
    }

    fn on_toggle_italic(&mut self, _: &ToggleItalic, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        self.toggle_format(Format::Italic, window, cx);
    }

    fn on_toggle_strikethrough(
        &mut self,
        _: &ToggleStrikethrough,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.covered {
            return;
        }
        self.toggle_format(Format::Strikethrough, window, cx);
    }

    fn on_toggle_monospace(
        &mut self,
        _: &ToggleMonospace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.covered {
            return;
        }
        self.toggle_format(Format::Monospace, window, cx);
    }

    fn on_toggle_formatting_toolbar(
        &mut self,
        _: &ToggleFormattingToolbar,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.covered {
            return;
        }
        self.formatting_visible = !self.formatting_visible;
        cx.notify();
    }
}

impl EventEmitter<ComposerEvent> for ComposerView {}

impl Focusable for ComposerView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

// ---------------------------------------------------------------------------
// Platform text input (IME)
// ---------------------------------------------------------------------------
//
// Every range crossing this boundary is UTF-16 code units, the
// platform's unit. ComposerState's `*_utf16` facade does the
// conversion and grapheme snapping; this impl only forwards and
// reports the change. Only the layout answers are computed here,
// from the last painted bounds (see the module UNVERIFIED note).

impl ComposerView {
    /// Rough caret geometry for a byte offset: line from the
    /// newline count, column from graphemes on that line, scaled
    /// by the type ladder. Exact once shaped lines are cached.
    fn approximate_point(&self, byte_offset: usize, bounds: Bounds<Pixels>) -> Point<Pixels> {
        let theme = self.theme();
        let text = self.state.text();
        let offset = byte_offset.min(text.len());
        let before = &text[..offset];
        let line = before.matches('\n').count();
        let column = before.rsplit('\n').next().map_or(0, |tail| tail.chars().count());
        let char_width = theme.type_scale.body * 0.5;
        Point {
            x: bounds.origin.x + px(theme.spacing.s4 + column as f32 * char_width),
            y: bounds.origin.y + px(theme.spacing.s3 + line as f32 * theme.type_scale.leading_body),
        }
    }

    fn byte_offset_for_point(&self, point: Point<Pixels>) -> usize {
        let Some(bounds) = *self.field_bounds.borrow() else {
            return self.state.cursor();
        };
        let theme = self.theme();
        let line_height = theme.type_scale.leading_body;
        let char_width = theme.type_scale.body * 0.5;
        let rel_y = (point.y - bounds.origin.y).as_f32() - theme.spacing.s3;
        let rel_x = (point.x - bounds.origin.x).as_f32() - theme.spacing.s4;
        let line = (rel_y / line_height).floor().max(0.0) as usize;
        let column = (rel_x / char_width).round().max(0.0) as usize;
        let lines = self.state.lines();
        let line = line.min(lines.len().saturating_sub(1));
        let mut offset: usize = lines[..line].iter().map(|l| l.len() + 1).sum();
        offset += lines[line].char_indices().nth(column).map_or(lines[line].len(), |(i, _)| i);
        offset
    }
}

impl EntityInputHandler for ComposerView {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        self.state.text_for_range_utf16(range, adjusted_range)
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let selection = self.state.selected_text_range_utf16();
        Some(UTF16Selection { range: selection.range, reversed: selection.reversed })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.state.marked_text_range_utf16()
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.covered {
            return;
        }
        self.state.unmark_text();
        self.changed(cx);
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.covered {
            return;
        }
        // Enter arriving as typed text (some platforms) sends,
        // matching the key binding; a pasted or composed newline
        // inside longer text stays text.
        if text == "\n" && range.is_none() && !self.state.is_composing() {
            if self.complete_highlighted_mention_text_only(cx)
                || self.complete_highlighted_quick_reply_text_only(cx)
            {
                return;
            }
            if !self.enter_to_send {
                self.state.insert_newline();
                self.changed(cx);
                return;
            }
            if let Some(message) = self.state.take_message() {
                self.reset_popups();
                let mentions = mention_send_set(&message, &self.mention_picks);
                self.mention_picks.clear();
                cx.emit(ComposerEvent::Send { text: message, mentions });
            }
            self.changed(cx);
            return;
        }
        self.state.replace_text_in_range_utf16(range, text);
        self.convert_emoticons();
        self.mention_highlight = 0;
        self.changed(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.covered {
            return;
        }
        self.state.replace_and_mark_text_in_range_utf16(range, new_text, new_selected_range);
        self.changed(cx);
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let theme = self.theme();
        let mut adjusted = None;
        let _ = self.state.text_for_range_utf16(range_utf16.clone(), &mut adjusted);
        let byte_range = adjusted.unwrap_or(range_utf16);
        // `adjusted` is UTF-16 again; convert its start through
        // the state's own selection machinery by way of a probe:
        // text_for_range already snapped it, and the byte offset
        // of that many UTF-16 units is what approximate_point
        // needs. Recompute directly from the text.
        let start_byte = utf16_offset_to_byte(self.state.text(), byte_range.start);
        let origin = self.approximate_point(start_byte, element_bounds);
        Some(Bounds {
            origin,
            size: gpui::Size {
                width: px(theme.type_scale.body * 0.5),
                height: px(theme.type_scale.leading_body),
            },
        })
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let byte = self.byte_offset_for_point(point);
        Some(self.state.text()[..byte.min(self.state.text().len())].encode_utf16().count())
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.covered {
            return;
        }
        self.state.set_selected_text_range_utf16(range_utf16);
        self.changed_programmatic(cx);
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.state.text_length_utf16())
    }
}

impl ComposerView {
    /// Quick-reply pick for the platform-text Enter
    /// path, which has no `Window` to notify.
    fn complete_highlighted_quick_reply_text_only(&mut self, cx: &mut Context<Self>) -> bool {
        if self.covered {
            return false;
        }
        let candidates = self.quick_reply_candidates();
        let Some(candidate) = candidates.get(self.quick_reply_highlight(candidates.len())) else {
            return false;
        };
        let message = candidate.message.clone();
        if self.apply_quick_reply_pick(&message) {
            self.changed(cx);
            true
        } else {
            false
        }
    }

    fn complete_highlighted_mention_text_only(&mut self, cx: &mut Context<Self>) -> bool {
        if self.covered {
            return false;
        }
        let candidates = self.mention_candidates();
        let Some(candidate) =
            candidates.get(self.mention_highlight.min(candidates.len().saturating_sub(1)))
        else {
            return false;
        };
        let candidate = (*candidate).clone();
        if self.apply_mention_pick(&candidate) {
            self.changed(cx);
            true
        } else {
            false
        }
    }
}

/// Byte offset for a UTF-16 offset, snapping inside a surrogate
/// pair to the character start and clamping past the end. Local
/// copy of the state's private conversion for geometry only;
/// editing always goes through the state's facade.
fn utf16_offset_to_byte(text: &str, utf16_offset: usize) -> usize {
    let mut units = 0usize;
    for (index, ch) in text.char_indices() {
        if units >= utf16_offset {
            return index;
        }
        units += ch.len_utf16();
        if units > utf16_offset {
            return index;
        }
    }
    text.len()
}

// ---------------------------------------------------------------------------
// Render
// ---------------------------------------------------------------------------

impl ComposerView {
    fn icon_button(
        &self,
        theme: Theme,
        id: &'static str,
        icon: Icon,
        label: &'static str,
        active: bool,
        toggles: bool,
    ) -> gpui::Stateful<gpui::Div> {
        let colors = theme.colors;
        // Only the emoji button is a toggle; a selected state
        // on a plain button is invalid accessibility state.
        let node = if toggles { a11y::toggle_button(label, active) } else { a11y::button(label) };
        node.apply(div().id(id))
            .size(px(theme.layout.composer))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(active, |button| button.bg(colors.chip_active.gpui()))
            .child(icons::element(
                icon,
                icons::SIZE_CONTROL,
                if active { colors.accent } else { colors.text_secondary },
                active,
            ))
    }

    fn formatting_toolbar(
        &self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let colors = theme.colors;
        let buttons = [
            (Format::Bold, "B", i18n::t("composer.format_bold", self.locale)),
            (Format::Italic, "I", i18n::t("composer.format_italic", self.locale)),
            (Format::Strikethrough, "S", i18n::t("composer.format_strikethrough", self.locale)),
            (Format::Monospace, "</>", i18n::t("composer.format_monospace", self.locale)),
        ];
        div()
            .id("composer-formatting")
            .role(Role::Toolbar)
            .aria_label(i18n::t("composer.formatting", self.locale))
            .flex()
            .items_center()
            .gap(px(theme.spacing.s1))
            .px(px(theme.spacing.s2))
            .py(px(theme.spacing.s1))
            .rounded(px(theme.radius.panel))
            .bg(colors.popup.gpui())
            .border_1()
            .border_color(colors.hairline.gpui())
            .shadow_lg()
            .children(buttons.into_iter().enumerate().map(|(index, (format, glyph, label))| {
                let active = format_active(&self.state, format);
                a11y::toggle_button(label, active)
                    .apply(div().id(("composer-format", index)))
                    .min_w(px(theme.layout.hit_target_min))
                    .h(px(theme.layout.hit_target_min))
                    .px(px(theme.spacing.s2))
                    .rounded(px(theme.radius.micro))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_size(px(theme.type_scale.body2))
                    .text_color(if active {
                        colors.accent.gpui()
                    } else {
                        colors.text_primary.gpui()
                    })
                    .when(active, |button| button.bg(colors.chip_active.gpui()))
                    .child(glyph)
                    .on_click(cx.listener(move |this, _event, window, cx| {
                        this.toggle_format(format, window, cx);
                    }))
            }))
    }

    /// The slash quick-reply chooser, the egui popup:
    /// bolt mark, `/shortcut` and the message preview
    /// per row, the keyboard row highlighted, floating
    /// above the composer at the mention popup's
    /// measure. A caret sits in only one fragment at a
    /// time, so the two popups never stack.
    fn quick_reply_popup(
        &self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        let candidates = self.quick_reply_candidates();
        if candidates.is_empty() {
            return None;
        }
        let colors = theme.colors;
        let highlight = self.quick_reply_highlight(candidates.len());
        let rows: Vec<gpui::Stateful<gpui::Div>> = candidates
            .into_iter()
            .enumerate()
            .map(|(index, candidate)| {
                let preview = quick_reply_preview(&candidate.message);
                let label = format!("/{}  {}", candidate.shortcut, preview);
                let aria = format!("/{}  {}", candidate.shortcut, candidate.message);
                let message = candidate.message.clone();
                div()
                    .id(("composer-quick-reply", index))
                    .role(Role::ListBoxOption)
                    .aria_label(aria)
                    .aria_selected(index == highlight)
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s2))
                    .px(px(theme.spacing.s2))
                    .py(px(theme.spacing.s1))
                    .rounded(px(theme.radius.micro))
                    .cursor_pointer()
                    .when(index == highlight, |row| row.bg(colors.menu_hover().gpui()))
                    .child(icons::element(
                        icons::Icon::Bolt,
                        icons::SIZE_BADGE,
                        colors.accent,
                        true,
                    ))
                    .child(
                        div()
                            .text_color(colors.text_primary.gpui())
                            .text_size(px(theme.type_scale.body2))
                            .child(label),
                    )
                    .on_click(cx.listener(move |this, _event, window, cx| {
                        if !this.covered && this.apply_quick_reply_pick(&message) {
                            this.after_edit(window, cx);
                            this.focus(window, cx);
                        }
                    }))
            })
            .collect();
        Some(
            div()
                .id("composer-quick-replies")
                .role(Role::ListBox)
                .aria_label(i18n::t("composer.quick_reply_suggestions", self.locale))
                .absolute()
                .left_0()
                .bottom(px(theme.layout.composer + theme.spacing.s2))
                .w_full()
                .max_w(px(mention_popup_max_width(theme)))
                .flex()
                .flex_col()
                .p(px(theme.spacing.s1))
                .rounded(px(theme.radius.panel))
                .bg(colors.popup.gpui())
                .border_1()
                .border_color(colors.hairline.gpui())
                .shadow_lg()
                .children(rows),
        )
    }

    fn mention_popup(
        &self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        let candidates = self.mention_candidates();
        if candidates.is_empty() {
            return None;
        }
        let colors = theme.colors;
        let highlight = self.mention_highlight.min(candidates.len() - 1);
        let rows: Vec<gpui::Stateful<gpui::Div>> = candidates
            .into_iter()
            .enumerate()
            .map(|(index, candidate)| {
                let name = candidate.name.clone();
                let detail = candidate.detail.clone();
                let picked = candidate.clone();
                div()
                    .id(("composer-mention", index))
                    .role(Role::ListBoxOption)
                    .aria_label(name.clone())
                    .aria_selected(index == highlight)
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s3))
                    .px(px(theme.spacing.s4))
                    .py(px(theme.spacing.s2))
                    .rounded(px(theme.radius.micro))
                    .cursor_pointer()
                    .when(index == highlight, |row| row.bg(colors.menu_hover().gpui()))
                    .child(crate::avatar::element(
                        theme,
                        &name,
                        crate::avatar::AvatarKind::Person,
                        None,
                        theme.layout.avatar_header,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_color(colors.text_primary.gpui())
                                    .text_size(px(theme.type_scale.body))
                                    .child(name.clone()),
                            )
                            .when(!detail.is_empty(), |col| {
                                col.child(
                                    div()
                                        .text_color(colors.text_secondary.gpui())
                                        .text_size(px(theme.type_scale.body2))
                                        .child(detail),
                                )
                            }),
                    )
                    .on_click(cx.listener(move |this, _event, window, cx| {
                        if !this.covered && this.apply_mention_pick(&picked) {
                            this.after_edit(window, cx);
                            this.focus(window, cx);
                        }
                    }))
            })
            .collect();
        Some(
            div()
                .id("composer-mentions")
                .role(Role::ListBox)
                .aria_label(i18n::t("composer.mention_suggestions", self.locale))
                .absolute()
                .left_0()
                .bottom(px(theme.layout.composer + theme.spacing.s2))
                .w_full()
                .max_w(px(mention_popup_max_width(theme)))
                .max_h(px(theme.layout.composer * 6.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .p(px(theme.spacing.s1))
                .rounded(px(theme.radius.panel))
                .bg(colors.popup.gpui())
                .border_1()
                .border_color(colors.hairline.gpui())
                .shadow_lg()
                .children(rows),
        )
    }

    /// One visual line with selection wash, marked-text underline
    /// and caret. Segments split at every range edge inside the
    /// line; empty segments still render so the caret has a home.
    fn text_line(
        &self,
        theme: Theme,
        line_range: Range<usize>,
        focused: bool,
        misspelled: &[Range<usize>],
    ) -> gpui::Div {
        let colors = theme.colors;
        let text = self.state.text();
        let selection = self.state.selection();
        let marked = self.state.marked_range();
        let cursor = self.state.cursor();

        let mut cuts = vec![line_range.start, line_range.end];
        for edge in [selection.start, selection.end, cursor] {
            if line_range.contains(&edge) || edge == line_range.end {
                cuts.push(edge);
            }
        }
        if let Some(marked) = &marked {
            for edge in [marked.start, marked.end] {
                if line_range.contains(&edge) || edge == line_range.end {
                    cuts.push(edge);
                }
            }
        }
        for range in misspelled {
            for edge in [range.start, range.end] {
                if line_range.contains(&edge) || edge == line_range.end {
                    cuts.push(edge);
                }
            }
        }
        cuts.sort_unstable();
        cuts.dedup();

        let mut segments: Vec<gpui::Div> = Vec::new();
        for pair in cuts.windows(2) {
            let (start, end) = (pair[0], pair[1]);
            if focused && cursor == start && !self.state.has_selection() {
                segments.push(caret(theme));
            }
            if start == end {
                continue;
            }
            let selected = selection.start <= start
                && end <= selection.end
                && selection.start != selection.end;
            let composing =
                marked.as_ref().is_some_and(|range| range.start <= start && end <= range.end);
            let misspelled_segment =
                misspelled.iter().any(|range| range.start <= start && end <= range.end);
            segments.push(
                div()
                    .text_color(colors.text_primary.gpui())
                    .text_size(px(theme.type_scale.body))
                    .when(selected, |segment| segment.bg(colors.selection.gpui()))
                    .when(composing, |segment| {
                        segment.border_b_1().border_color(colors.accent.gpui())
                    })
                    .when(misspelled_segment && !composing, |segment| {
                        segment.border_b_1().border_color(colors.danger.gpui())
                    })
                    .child(text[start..end].to_owned()),
            );
        }
        if focused && cursor == line_range.end && !self.state.has_selection() {
            segments.push(caret(theme));
        }
        if segments.is_empty() {
            segments.push(div().h(px(theme.type_scale.leading_body)));
        }

        let rtl = self.state.cursor_line_direction() == TextDirection::Rtl
            && line_range.contains(&cursor);
        div()
            .flex()
            .items_center()
            .min_h(px(theme.type_scale.leading_body))
            .when(rtl, |line| line.justify_end())
            .children(segments)
    }

    fn field(
        &mut self,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let colors = theme.colors;
        let focused = window.focused(cx) == Some(self.focus_handle.clone());
        let accessibility = self.state.accessibility_localized(self.locale);
        let view = cx.entity();
        let focus_handle = self.focus_handle.clone();
        let field_bounds = Rc::clone(&self.field_bounds);

        let content = if self.state.is_empty() {
            div()
                .flex()
                .items_center()
                .min_h(px(theme.type_scale.leading_body))
                .when(focused, |row| row.child(caret(theme)))
                .child(
                    div()
                        .text_color(colors.text_faint.gpui())
                        .text_size(px(theme.type_scale.body))
                        .child(self.state.config().placeholder.clone()),
                )
        } else {
            let misspelled = self.misspellings();
            let mut lines = Vec::new();
            let mut offset = 0usize;
            for line in self.state.lines() {
                lines.push(self.text_line(
                    theme,
                    offset..offset + line.len(),
                    focused,
                    &misspelled,
                ));
                offset += line.len() + 1;
            }
            div().flex().flex_col().children(lines)
        };

        a11y::multiline_input(
            accessibility.label,
            accessibility.value,
            self.state.config().placeholder.clone(),
        )
        .with_description(accessibility.hint)
        .apply(div().id("composer-field"))
        .relative()
        .flex_1()
        .min_h(px(theme.layout.composer))
        .max_h(px(theme.layout.composer * 5.0))
        .overflow_y_scroll()
        .rounded(px(theme.radius.sheet))
        .bg(colors.bg_panel_alt.gpui())
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s3))
        .cursor_text()
        .when(focused, |field| field.border_1().border_color(colors.focus_ring.gpui()))
        .child(content)
        .child(
            canvas(
                |_bounds, _window, _cx| {},
                move |bounds, _state, window, cx| {
                    *field_bounds.borrow_mut() = Some(bounds);
                    window.handle_input(&focus_handle, ElementInputHandler::new(bounds, view), cx);
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .on_click(cx.listener(|this, _event, window, cx| {
            // Covered, a press that reached the field
            // past a backdrop never steals the focus the
            // covering layer holds.
            if !this.covered {
                this.focus(window, cx);
            }
        }))
    }

    fn primary_button(&self, theme: Theme, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let colors = theme.colors;
        let send = primary_action(&self.state) == PrimaryAction::Send;
        let button = a11y::button(i18n::t(
            if send { "composer.send_label" } else { "composer.record_label" },
            self.locale,
        ))
        .apply(div().id("composer-primary"))
        .size(px(theme.layout.composer))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(colors.accent.gpui())
        .child(icons::element(
            if send { Icon::Send } else { Icon::Mic },
            icons::SIZE_CONTROL,
            colors.on_accent,
            true,
        ));
        if send {
            return button.on_click(cx.listener(move |this, _event, window, cx| {
                this.send(window, cx);
            }));
        }
        // The mic is press-and-hold, the native gesture:
        // press starts the take, release sends it, a
        // slide up locks hands-free and a slide away
        // cancels. A plain click still locks, the
        // desktop gesture; the owner tells them apart
        // by the press duration.
        button
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, _window, cx| {
                    // Covered, no take starts; a press that
                    // began uncovered still finishes its
                    // gesture through move and release.
                    if this.covered {
                        return;
                    }
                    this.mic_press = Some(event.position);
                    this.mic_slide_reported = false;
                    cx.emit(ComposerEvent::MicPressed);
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _window, cx| {
                let Some(origin) = this.mic_press else { return };
                if this.mic_slide_reported {
                    return;
                }
                let dx = f32::from(event.position.x) - f32::from(origin.x);
                let dy = f32::from(event.position.y) - f32::from(origin.y);
                if dy <= -64.0 {
                    this.mic_slide_reported = true;
                    cx.emit(ComposerEvent::MicLock);
                } else if dx <= -96.0 {
                    this.mic_slide_reported = true;
                    this.mic_press = None;
                    cx.emit(ComposerEvent::MicCancel);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _event: &gpui::MouseUpEvent, _window, cx| {
                    if this.mic_press.take().is_some() {
                        cx.emit(ComposerEvent::MicReleased);
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _event: &gpui::MouseUpEvent, _window, cx| {
                    if this.mic_press.take().is_some() && !this.mic_slide_reported {
                        cx.emit(ComposerEvent::MicReleased);
                    }
                }),
            )
    }
}

/// The text caret: a 2 pt accent bar at line height. Blink is a
/// shell concern (animation timer); resting state is visible.
fn caret(theme: Theme) -> gpui::Div {
    div().w(px(2.0)).h(px(theme.type_scale.leading_body)).flex_none().bg(theme.colors.accent.gpui())
}

impl Render for ComposerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme();
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(theme.spacing.s2))
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_send))
            .on_action(cx.listener(Self::on_new_line))
            .on_action(cx.listener(Self::on_backspace))
            .on_action(cx.listener(Self::on_delete))
            .on_action(cx.listener(Self::on_delete_word_backward))
            .on_action(cx.listener(Self::on_delete_word_forward))
            .on_action(cx.listener(Self::on_left))
            .on_action(cx.listener(Self::on_right))
            .on_action(cx.listener(Self::on_up))
            .on_action(cx.listener(Self::on_down))
            .on_action(cx.listener(Self::on_select_left))
            .on_action(cx.listener(Self::on_select_right))
            .on_action(cx.listener(Self::on_select_up))
            .on_action(cx.listener(Self::on_select_down))
            .on_action(cx.listener(Self::on_word_left))
            .on_action(cx.listener(Self::on_word_right))
            .on_action(cx.listener(Self::on_select_word_left))
            .on_action(cx.listener(Self::on_select_word_right))
            .on_action(cx.listener(Self::on_line_start))
            .on_action(cx.listener(Self::on_line_end))
            .on_action(cx.listener(Self::on_select_line_start))
            .on_action(cx.listener(Self::on_select_line_end))
            .on_action(cx.listener(Self::on_document_start))
            .on_action(cx.listener(Self::on_document_end))
            .on_action(cx.listener(Self::on_select_document_start))
            .on_action(cx.listener(Self::on_select_document_end))
            .on_action(cx.listener(Self::on_select_all))
            .on_action(cx.listener(Self::on_undo))
            .on_action(cx.listener(Self::on_redo))
            .on_action(cx.listener(Self::on_copy))
            .on_action(cx.listener(Self::on_cut))
            .on_action(cx.listener(Self::on_paste))
            .on_action(cx.listener(Self::on_complete_mention))
            .on_action(cx.listener(Self::on_dismiss_popup))
            .on_action(cx.listener(Self::on_toggle_bold))
            .on_action(cx.listener(Self::on_toggle_italic))
            .on_action(cx.listener(Self::on_toggle_strikethrough))
            .on_action(cx.listener(Self::on_toggle_monospace))
            .on_action(cx.listener(Self::on_toggle_formatting_toolbar))
            .when(self.formatting_visible, |root| root.child(self.formatting_toolbar(theme, cx)))
            .when_some(self.quick_reply_popup(theme, cx), |root, popup| root.child(popup))
            .when_some(self.mention_popup(theme, cx), |root, popup| root.child(popup))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(theme.spacing.s2))
                    .child(
                        self.icon_button(
                            theme,
                            "composer-emoji",
                            Icon::Smile,
                            i18n::t("emoji.tab", self.locale),
                            self.emoji_open,
                            true,
                        )
                        .on_click(cx.listener(
                            |this, _event, _window, cx| {
                                // Covered, the toggle holds:
                                // flipping the local flag while
                                // the shell drops the event
                                // would leave the two apart.
                                if this.covered {
                                    return;
                                }
                                this.emoji_open = !this.emoji_open;
                                cx.emit(ComposerEvent::EmojiToggled(this.emoji_open));
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        self.icon_button(
                            theme,
                            "composer-attach",
                            Icon::Plus,
                            i18n::t("composer.attach_label", self.locale),
                            false,
                            false,
                        )
                        .on_click(cx.listener(
                            |this, _event, _window, cx| {
                                if !this.covered {
                                    cx.emit(ComposerEvent::AttachRequested);
                                }
                            },
                        )),
                    )
                    .child(self.field(theme, window, cx))
                    .child(self.primary_button(theme, cx)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primary_action_switches_on_sendable_text() {
        assert_eq!(primary_action(&ComposerState::new()), PrimaryAction::Mic);
        assert_eq!(primary_action(&ComposerState::from_text("   ")), PrimaryAction::Mic);
        assert_eq!(primary_action(&ComposerState::from_text("hi")), PrimaryAction::Send);
    }

    #[test]
    fn enter_follows_the_enter_to_send_setting() {
        assert_eq!(enter_action(true, false), EnterAction::Send);
        assert_eq!(enter_action(false, false), EnterAction::NewLine);
        assert_eq!(enter_action(true, true), EnterAction::CompletePopup);
        assert_eq!(enter_action(false, true), EnterAction::CompletePopup);
    }

    #[test]
    fn format_active_mirrors_toggle() {
        let mut state = ComposerState::from_text("hello");
        state.select_all();
        assert!(!format_active(&state, Format::Bold));
        state.toggle_format(Format::Bold);
        assert!(format_active(&state, Format::Bold));
        assert!(!format_active(&state, Format::Italic));

        // Edge whitespace in the selection does not hide the
        // markers hugging its core, the toggle's own rule.
        let mut state = ComposerState::from_text("make *bold* please");
        state.set_selection(4, 12);
        assert_eq!(state.selected_text(), " *bold* ");
        assert!(format_active(&state, Format::Bold));
        let mut state = ComposerState::from_text("make it bold please");
        state.set_selection(8, 13);
        assert_eq!(state.selected_text(), "bold ");
        assert!(!format_active(&state, Format::Bold));
        state.set_selection(7, 8);
        assert!(!format_active(&state, Format::Bold));
    }

    #[test]
    fn mention_filter_is_case_insensitive_substring() {
        let candidates = vec![
            MentionCandidate::new("Rifan", "", "628111@s.whatsapp.net"),
            MentionCandidate::new("Bella", "", "628122@s.whatsapp.net"),
        ];
        assert_eq!(filter_mentions(&candidates, "rif").len(), 1);
        assert_eq!(filter_mentions(&candidates, "").len(), 2);
        assert!(filter_mentions(&candidates, "zzz").is_empty());
    }

    #[test]
    fn mention_filter_ranks_prefix_then_contains_then_number_and_caps() {
        // The egui roster rule: prefix beats contains beats
        // a number-only match, roster order inside a rank,
        // eight rows at most.
        let mut candidates = vec![
            MentionCandidate::new("Bima Ana", "+62 812-2222", "628122222222@s.whatsapp.net"),
            MentionCandidate::new("Ana Putri", "+62 811-1111", "628111111111@s.whatsapp.net"),
            MentionCandidate::new("Citra", "+62 813-3333", "628133333333@s.whatsapp.net"),
        ];
        let names: Vec<&str> =
            filter_mentions(&candidates, "ana").iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Ana Putri", "Bima Ana"]);
        let by_number: Vec<&str> =
            filter_mentions(&candidates, "8133").iter().map(|c| c.name.as_str()).collect();
        assert_eq!(by_number, ["Citra"]);
        for index in 0..10 {
            candidates.push(MentionCandidate::new(
                format!("Member {index}"),
                "",
                format!("6281000000{index}@s.whatsapp.net"),
            ));
        }
        assert_eq!(filter_mentions(&candidates, "").len(), 8);
    }

    #[test]
    fn mention_span_and_send_set_follow_the_egui_pick_rule() {
        let candidate =
            MentionCandidate::new("Ana Putri", "+62 811", "628111111111:4@s.whatsapp.net");
        assert_eq!(candidate.span(), "@628111111111");
        let demo = MentionCandidate::new("Ana Putri", "", "demo:Ana Putri");
        assert_eq!(demo.span(), "@Ana Putri");
        let picks = vec![
            MentionPick { address: "628122@s.whatsapp.net".into(), span: "@628122".into() },
            MentionPick { address: "628111@s.whatsapp.net".into(), span: "@628111".into() },
        ];
        // Ordered by where the span stands in the body.
        assert_eq!(
            mention_send_set("hi @628111 and @628122", &picks),
            ["628111@s.whatsapp.net", "628122@s.whatsapp.net"]
        );
        // A span edited into a longer number attaches
        // nothing, and a removed span attaches nothing.
        assert!(mention_send_set("hi @6281119", &picks[1..]).is_empty());
        assert!(mention_send_set("hi there", &picks).is_empty());
    }

    #[test]
    fn mention_popup_caps_at_the_chat_list_width() {
        // Full pane width up to this cap in render, so narrow
        // panes shrink the popup instead of clipping it.
        assert_eq!(mention_popup_max_width(Theme::dark()), 440.0);
        assert_eq!(mention_popup_max_width(Theme::light()), 440.0);
    }

    fn quick_reply(
        shortcut: &str,
        message: &str,
        keywords: &[&str],
        count: i32,
    ) -> QuickReplyCandidate {
        QuickReplyCandidate {
            shortcut: shortcut.to_owned(),
            message: message.to_owned(),
            keywords: keywords.iter().map(|keyword| (*keyword).to_owned()).collect(),
            count,
        }
    }

    #[test]
    fn quick_reply_fragment_follows_the_egui_rule() {
        assert_eq!(quick_reply_fragment("/h"), Some((0, "h")));
        assert_eq!(quick_reply_fragment("/"), Some((0, "")));
        assert_eq!(quick_reply_fragment("see you /h"), Some((8, "h")));
        assert_eq!(quick_reply_fragment("one\n/two"), Some((4, "two")));
        // A slash inside a word is plain text, and
        // whitespace after the slash ends the fragment.
        assert_eq!(quick_reply_fragment("and/or"), None);
        assert_eq!(quick_reply_fragment("a/b c/d"), None);
        assert_eq!(quick_reply_fragment("/h there"), None);
        assert_eq!(quick_reply_fragment("ok /h "), None);
        assert_eq!(quick_reply_fragment("hours"), None);
        assert_eq!(quick_reply_fragment(""), None);
    }

    #[test]
    fn quick_reply_matches_by_shortcut_prefix_and_keyword_most_used_first() {
        let replies = vec![
            quick_reply("hours", "We open 8 to 21.", &["open"], 4),
            quick_reply("ship", "Ships today.", &["shipping", "delivery"], 9),
        ];
        assert_eq!(quick_reply_matches(&replies, "h").len(), 1);
        assert_eq!(quick_reply_matches(&replies, "deliv")[0].shortcut, "ship");
        assert_eq!(quick_reply_matches(&replies, "OPEN")[0].shortcut, "hours");
        // A bare slash lists the set, most-used first.
        let bare: Vec<&str> =
            quick_reply_matches(&replies, "").iter().map(|reply| reply.shortcut.as_str()).collect();
        assert_eq!(bare, ["ship", "hours"]);
        assert!(quick_reply_matches(&replies, "zzz").is_empty());
        // Capped at six rows.
        let many: Vec<QuickReplyCandidate> = (0..9)
            .map(|index| quick_reply(&format!("reply{index}"), "Body.", &[], index))
            .collect();
        assert_eq!(quick_reply_matches(&many, "").len(), 6);
        assert_eq!(quick_reply_matches(&many, "")[0].shortcut, "reply8");
    }

    #[test]
    fn quick_reply_preview_cuts_at_forty_eight_characters() {
        assert_eq!(quick_reply_preview("Ships today."), "Ships today.");
        let exact = "x".repeat(48);
        assert_eq!(quick_reply_preview(&exact), exact);
        let long = "y".repeat(60);
        let preview = quick_reply_preview(&long);
        assert_eq!(preview.chars().count(), 48);
        assert!(preview.ends_with('\u{2026}'));
    }

    #[test]
    fn clipboard_text_payload_round_trips() {
        let item = ClipboardItem::new_string("hello".to_owned());
        assert_eq!(payload_from_item(&item), Some(ClipboardPayload::Text("hello".to_owned())));
    }

    #[test]
    fn clipboard_image_payload_stages_as_photo_bytes() {
        let item: ClipboardItem =
            gpui::Image::from_bytes(gpui::ImageFormat::Png, vec![0x89, b'P', b'N', b'G']).into();
        assert_eq!(
            payload_from_item(&item),
            Some(ClipboardPayload::Image(vec![0x89, b'P', b'N', b'G']))
        );
    }
}

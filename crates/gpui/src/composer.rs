//! Composer editing state for the GPUI rewrite.
//!
//! This module is deliberately free of GPUI types. It owns the text, the
//! selection, the IME composition, and the undo history, and it exposes the
//! exact operations a GPUI entity needs to implement `EntityInputHandler`:
//! platform ranges arrive and leave as UTF-16 offsets, `replace_text_in_range`
//! commits, `replace_and_mark_text_in_range` composes, and `unmark_text`
//! finalises a composition. The entity wrapper only forwards those calls and
//! supplies layout answers (`bounds_for_range`, `character_index_for_point`),
//! which need shaped text and therefore do not belong in the state.
//!
//! Invariants, held after every public call:
//!
//! - `anchor` and `head` are byte offsets on grapheme cluster boundaries.
//! - `marked`, when present, is a byte range on grapheme cluster boundaries.
//! - The text contains `\n` line breaks only; `\r\n` and `\r` are normalised
//!   on the way in.
//!
//! Grapheme segmentation is a small local implementation covering combining
//! marks, variation selectors, emoji modifiers, ZWJ sequences, regional
//! indicator pairs, keycaps, Hangul jamo runs, and CRLF. It is close to
//! UAX #29 for chat text without pulling a segmentation crate into the spike;
//! exotic Indic conjunct rules are approximated by the combining-mark ranges.

use std::ops::Range;
use std::path::PathBuf;

use crate::i18n::{self, Locale};

// ---------------------------------------------------------------------------
// Configuration and small value types
// ---------------------------------------------------------------------------

/// Tunables for a composer. Defaults match a WhatsApp style message field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposerConfig {
    /// Shown by the view while the text is empty. Not part of the text.
    pub placeholder: String,
    /// Base accessibility label announced for the field.
    pub accessibility_label: String,
    /// Hard cap in grapheme clusters, enforced on insert and paste.
    pub max_graphemes: Option<usize>,
    /// Maximum undo snapshots kept. Zero disables undo recording.
    pub undo_limit: usize,
}

impl Default for ComposerConfig {
    fn default() -> Self {
        Self {
            placeholder: i18n::t("conversation.type_message", Locale::En).to_owned(),
            accessibility_label: i18n::t("composer.field_label", Locale::En).to_owned(),
            max_graphemes: None,
            undo_limit: 100,
        }
    }
}

/// Base direction of a paragraph, from its first strong character.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextDirection {
    #[default]
    Ltr,
    Rtl,
    /// No strong character yet; the view falls back to the locale direction.
    Neutral,
}

/// WhatsApp inline formatting markers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Bold,
    Italic,
    Strikethrough,
    Monospace,
}

impl Format {
    pub fn marker(self) -> &'static str {
        match self {
            Format::Bold => "*",
            Format::Italic => "_",
            Format::Strikethrough => "~",
            Format::Monospace => "```",
        }
    }
}

/// The non-whitespace core of `selection` in `text`: the range
/// formatting markers hug, shared by the toggle and the toolbar's
/// active check so the two can never disagree. Empty when the
/// selection holds whitespace alone.
pub(crate) fn format_core_range(text: &str, selection: Range<usize>) -> Range<usize> {
    let inner = &text[selection.clone()];
    let start = selection.start + (inner.len() - inner.trim_start().len());
    let end = selection.end - (inner.len() - inner.trim_end().len());
    start..end.max(start)
}

/// An in-progress `@mention` under the cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentionQuery {
    /// Byte range covering `@` plus the query text typed so far.
    pub range: Range<usize>,
    /// Query text after `@`. Empty immediately after typing `@`.
    pub query: String,
}

/// Selection in the UTF-16 offsets the platform text system speaks.
/// Mirrors GPUI's `UTF16Selection` so the entity wrapper is a field copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Utf16Selection {
    pub range: Range<usize>,
    /// True when the head sits before the anchor.
    pub reversed: bool,
}

/// What a screen reader should announce for the field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessibilityInfo {
    pub label: String,
    pub value: String,
    pub hint: String,
}

// ---------------------------------------------------------------------------
// Clipboard abstraction
// ---------------------------------------------------------------------------

/// Clipboard content the composer understands. Files are not inserted as
/// text; they surface as attachments for the caller to stage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClipboardPayload {
    Text(String),
    Files(Vec<PathBuf>),
    /// Encoded image bytes from the clipboard (PNG, JPEG,
    /// GIF or WebP as the platform hands them over): the
    /// caller stages them as a photo, the egui paste-image
    /// flow. The text is left untouched.
    Image(Vec<u8>),
}

/// Result of pasting a payload into the composer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PasteOutcome {
    /// Text was inserted at the selection.
    Inserted,
    /// Files were handed back for attachment staging; text is untouched.
    Attachments(Vec<PathBuf>),
    /// Image bytes were handed back for photo staging; text is untouched.
    Image(Vec<u8>),
    /// Nothing usable was on the clipboard.
    Empty,
}

/// Minimal clipboard surface. The GPUI entity adapts `ClipboardItem` to this;
/// tests use [`MemoryClipboard`].
pub trait Clipboard {
    fn read(&mut self) -> Option<ClipboardPayload>;
    fn write(&mut self, payload: ClipboardPayload);
}

/// In-memory clipboard for tests and headless use.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryClipboard {
    payload: Option<ClipboardPayload>,
}

impl MemoryClipboard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn peek(&self) -> Option<&ClipboardPayload> {
        self.payload.as_ref()
    }
}

impl Clipboard for MemoryClipboard {
    fn read(&mut self) -> Option<ClipboardPayload> {
        self.payload.clone()
    }

    fn write(&mut self, payload: ClipboardPayload) {
        self.payload = Some(payload);
    }
}

// ---------------------------------------------------------------------------
// Internal snapshots
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
struct Snapshot {
    text: String,
    anchor: usize,
    head: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditKind {
    Insert,
    Delete,
}

/// How a splice interacts with the undo history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Record {
    /// Always push a fresh undo snapshot.
    Push,
    /// Merge into the previous edit of the same kind (typing, backspacing).
    Coalesce(EditKind),
    /// Record nothing; the caller owns history (IME composition).
    Silent,
}

// ---------------------------------------------------------------------------
// Composer state
// ---------------------------------------------------------------------------

/// Complete editing state for one message composer.
///
/// All offsets in the public API are byte offsets on grapheme boundaries,
/// except the `*_utf16` methods that mirror GPUI's `EntityInputHandler`.
#[derive(Clone, Debug, Default)]
pub struct ComposerState {
    text: String,
    anchor: usize,
    head: usize,
    marked: Option<Range<usize>>,
    /// State before the current IME composition started, for cancel and for
    /// recording the whole composition as one undo step on commit.
    composition_base: Option<Snapshot>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    last_edit: Option<EditKind>,
    /// Remembered grapheme column while moving vertically across short lines.
    goal_column: Option<usize>,
    config: ComposerConfig,
}

impl ComposerState {
    pub fn new() -> Self {
        Self::with_config(ComposerConfig::default())
    }

    pub fn with_config(config: ComposerConfig) -> Self {
        Self {
            text: String::new(),
            anchor: 0,
            head: 0,
            marked: None,
            composition_base: None,
            undo: Vec::new(),
            redo: Vec::new(),
            last_edit: None,
            goal_column: None,
            config,
        }
    }

    /// State prefilled with `text`, cursor at the end, empty history.
    pub fn from_text(text: &str) -> Self {
        let mut state = Self::new();
        state.set_text(text);
        state
    }

    pub fn config(&self) -> &ComposerConfig {
        &self.config
    }

    /// Point the placeholder and the field's base
    /// accessibility label at `locale`'s catalog words.
    /// The shell feeds this with the interface locale,
    /// like the scheme; a caller that customised either
    /// word through the config gets the catalog word
    /// back, because the paint has one wording source.
    pub fn set_locale(&mut self, locale: Locale) {
        self.config.placeholder = i18n::t("conversation.type_message", locale).to_owned();
        self.config.accessibility_label = i18n::t("composer.field_label", locale).to_owned();
    }

    // -- reading -----------------------------------------------------------

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// True when there is something worth sending.
    pub fn can_send(&self) -> bool {
        !self.text.trim().is_empty()
    }

    pub fn grapheme_count(&self) -> usize {
        grapheme_count(&self.text)
    }

    pub fn line_count(&self) -> usize {
        self.text.matches('\n').count() + 1
    }

    pub fn lines(&self) -> Vec<&str> {
        self.text.split('\n').collect()
    }

    /// Cursor position (the moving end of the selection), as a byte offset.
    pub fn cursor(&self) -> usize {
        self.head
    }

    pub fn anchor(&self) -> usize {
        self.anchor
    }

    /// Ordered selection range. Empty when the cursor is collapsed.
    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    pub fn is_selection_reversed(&self) -> bool {
        self.head < self.anchor
    }

    pub fn selected_text(&self) -> &str {
        &self.text[self.selection()]
    }

    pub fn has_selection(&self) -> bool {
        self.anchor != self.head
    }

    /// IME marked (composing) range, if a composition is active.
    pub fn marked_range(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    pub fn is_composing(&self) -> bool {
        self.marked.is_some()
    }

    pub fn can_undo(&self) -> bool {
        self.is_composing() || !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.is_composing() && !self.redo.is_empty()
    }

    // -- whole-text operations ---------------------------------------------

    /// Replace the text outright (draft restore, chat switch). History and
    /// any composition are discarded; the cursor lands at the end.
    pub fn set_text(&mut self, text: &str) {
        self.text = normalize_newlines(text);
        self.anchor = self.text.len();
        self.head = self.text.len();
        self.marked = None;
        self.composition_base = None;
        self.undo.clear();
        self.redo.clear();
        self.last_edit = None;
        self.goal_column = None;
    }

    /// Replace completed emoticons with emoji in place,
    /// the Settings > Chats conversion, keeping the
    /// cursor at the same logical spot: the replaced
    /// prefix up to the cursor names its new offset.
    /// Returns whether anything converted.
    pub fn replace_emoticons_in_place(&mut self) -> bool {
        let replaced = replace_emoticons(&self.text);
        if replaced == self.text {
            return false;
        }
        let cursor = replace_emoticons(&self.text[..self.head]).len();
        let anchor = replace_emoticons(&self.text[..self.anchor]).len();
        self.text = replaced;
        self.head = cursor.min(self.text.len());
        self.anchor = anchor.min(self.text.len());
        self.marked = None;
        self.composition_base = None;
        true
    }

    /// Clear as a normal undoable edit.
    pub fn clear(&mut self) {
        if self.text.is_empty() {
            return;
        }
        let range = 0..self.text.len();
        self.splice(range, "", Record::Push);
    }

    /// Take the message for sending: trimmed text, state reset. Returns
    /// `None` and leaves the state alone when there is nothing to send.
    pub fn take_message(&mut self) -> Option<String> {
        let message = self.text.trim().to_owned();
        if message.is_empty() {
            return None;
        }
        self.set_text("");
        Some(message)
    }

    // -- selection ----------------------------------------------------------

    /// Set anchor and head, snapping both to grapheme boundaries.
    pub fn set_selection(&mut self, anchor: usize, head: usize) {
        self.anchor = snap_boundary(&self.text, anchor);
        self.head = snap_boundary(&self.text, head);
        self.break_coalescing();
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.head = self.text.len();
        self.break_coalescing();
    }

    // -- editing ------------------------------------------------------------

    /// Insert text at the selection, replacing it. Single grapheme inserts
    /// coalesce into one undo step while typing.
    pub fn insert_text(&mut self, text: &str) {
        if self.is_composing() {
            self.commit_marked();
        }
        let normalized = normalize_newlines(text);
        if normalized.is_empty() && !self.has_selection() {
            return;
        }
        let record = if !self.has_selection() && grapheme_count(&normalized) == 1 {
            Record::Coalesce(EditKind::Insert)
        } else {
            Record::Push
        };
        let range = self.selection();
        self.splice(range, &normalized, record);
    }

    pub fn insert_newline(&mut self) {
        self.insert_text("\n");
    }

    /// Insert an emoji (or any pictograph sequence) as its own undo step.
    /// Returns false for empty input.
    pub fn insert_emoji(&mut self, emoji: &str) -> bool {
        if emoji.is_empty() {
            return false;
        }
        if self.is_composing() {
            self.commit_marked();
        }
        let range = self.selection();
        self.splice(range, emoji, Record::Push);
        true
    }

    /// Replace an arbitrary byte range as one undo step. The range is
    /// snapped outward to grapheme boundaries and clamped to the text.
    pub fn replace_range(&mut self, range: Range<usize>, text: &str) {
        if self.is_composing() {
            self.commit_marked();
        }
        let range = self.snap_range(range);
        let normalized = normalize_newlines(text);
        self.splice(range, &normalized, Record::Push);
    }

    /// Backspace. During IME composition this cancels the composition,
    /// matching platforms that route the key to the composer.
    pub fn delete_backward(&mut self) -> bool {
        if self.is_composing() {
            return self.cancel_marked();
        }
        if self.has_selection() {
            let range = self.selection();
            self.splice(range, "", Record::Push);
            return true;
        }
        let Some(start) = prev_boundary(&self.text, self.head) else {
            return false;
        };
        let range = start..self.head;
        self.splice(range, "", Record::Coalesce(EditKind::Delete));
        true
    }

    /// Forward delete.
    pub fn delete_forward(&mut self) -> bool {
        if self.is_composing() {
            return self.cancel_marked();
        }
        if self.has_selection() {
            let range = self.selection();
            self.splice(range, "", Record::Push);
            return true;
        }
        let Some(end) = next_boundary(&self.text, self.head) else {
            return false;
        };
        let range = self.head..end;
        self.splice(range, "", Record::Coalesce(EditKind::Delete));
        true
    }

    pub fn delete_word_backward(&mut self) -> bool {
        if self.is_composing() {
            return self.cancel_marked();
        }
        let start = if self.has_selection() {
            self.selection().start
        } else {
            word_boundary_before(&self.text, self.head)
        };
        if start == self.selection().end {
            return false;
        }
        let range = start..self.selection().end;
        self.splice(range, "", Record::Push);
        true
    }

    pub fn delete_word_forward(&mut self) -> bool {
        if self.is_composing() {
            return self.cancel_marked();
        }
        let end = if self.has_selection() {
            self.selection().end
        } else {
            word_boundary_after(&self.text, self.head)
        };
        if end == self.selection().start {
            return false;
        }
        let range = self.selection().start..end;
        self.splice(range, "", Record::Push);
        true
    }

    // -- movement -----------------------------------------------------------
    //
    // Left and right are logical (previous and next grapheme). The view maps
    // visual arrow keys to these based on the paragraph direction.

    pub fn move_left(&mut self, extend: bool) {
        if !extend && self.has_selection() {
            let start = self.selection().start;
            self.collapse_to(start);
            return;
        }
        if let Some(prev) = prev_boundary(&self.text, self.head) {
            self.move_head_to(prev, extend);
        }
    }

    pub fn move_right(&mut self, extend: bool) {
        if !extend && self.has_selection() {
            let end = self.selection().end;
            self.collapse_to(end);
            return;
        }
        if let Some(next) = next_boundary(&self.text, self.head) {
            self.move_head_to(next, extend);
        }
    }

    pub fn move_word_left(&mut self, extend: bool) {
        let target = word_boundary_before(&self.text, self.head);
        self.move_head_to(target, extend);
    }

    pub fn move_word_right(&mut self, extend: bool) {
        let target = word_boundary_after(&self.text, self.head);
        self.move_head_to(target, extend);
    }

    pub fn move_line_start(&mut self, extend: bool) {
        let target = line_start(&self.text, self.head);
        self.move_head_to(target, extend);
    }

    pub fn move_line_end(&mut self, extend: bool) {
        let target = line_end(&self.text, self.head);
        self.move_head_to(target, extend);
    }

    pub fn move_document_start(&mut self, extend: bool) {
        self.move_head_to(0, extend);
    }

    pub fn move_document_end(&mut self, extend: bool) {
        let end = self.text.len();
        self.move_head_to(end, extend);
    }

    /// Move one line up, keeping the grapheme column where possible.
    /// Returns false on the first line.
    pub fn move_up(&mut self, extend: bool) -> bool {
        self.move_vertical(-1, extend)
    }

    /// Move one line down, keeping the grapheme column where possible.
    /// Returns false on the last line.
    pub fn move_down(&mut self, extend: bool) -> bool {
        self.move_vertical(1, extend)
    }

    fn move_vertical(&mut self, delta: isize, extend: bool) -> bool {
        let start = line_start(&self.text, self.head);
        let column =
            self.goal_column.unwrap_or_else(|| grapheme_count(&self.text[start..self.head]));
        let target_line = if delta < 0 {
            if start == 0 {
                return false;
            }
            line_start(&self.text, start - 1)
        } else {
            let end = line_end(&self.text, self.head);
            if end == self.text.len() {
                return false;
            }
            end + 1
        };
        let target_end = line_end(&self.text, target_line);
        let mut target = target_line;
        for _ in 0..column {
            match next_boundary(&self.text, target) {
                Some(next) if next <= target_end => target = next,
                _ => break,
            }
        }
        self.goal_column = Some(column);
        self.head = target;
        if !extend {
            self.anchor = target;
        }
        self.last_edit = None;
        true
    }

    fn collapse_to(&mut self, offset: usize) {
        self.anchor = offset;
        self.head = offset;
        self.break_coalescing();
    }

    fn move_head_to(&mut self, offset: usize, extend: bool) {
        self.head = offset;
        if !extend {
            self.anchor = offset;
        }
        self.break_coalescing();
    }

    fn break_coalescing(&mut self) {
        self.last_edit = None;
        self.goal_column = None;
    }

    // -- clipboard ----------------------------------------------------------

    /// Payload for a copy command, or `None` with a collapsed cursor.
    pub fn copy_payload(&self) -> Option<ClipboardPayload> {
        if self.has_selection() {
            Some(ClipboardPayload::Text(self.selected_text().to_owned()))
        } else {
            None
        }
    }

    /// Payload for a cut command; removes the selection as one undo step.
    pub fn cut_payload(&mut self) -> Option<ClipboardPayload> {
        let payload = self.copy_payload()?;
        let range = self.selection();
        self.splice(range, "", Record::Push);
        Some(payload)
    }

    pub fn copy_to(&self, clipboard: &mut dyn Clipboard) -> bool {
        match self.copy_payload() {
            Some(payload) => {
                clipboard.write(payload);
                true
            }
            None => false,
        }
    }

    pub fn cut_to(&mut self, clipboard: &mut dyn Clipboard) -> bool {
        match self.cut_payload() {
            Some(payload) => {
                clipboard.write(payload);
                true
            }
            None => false,
        }
    }

    /// Paste a payload. Text replaces the selection as one undo step; files
    /// are returned for attachment staging and leave the text untouched.
    pub fn paste_payload(&mut self, payload: ClipboardPayload) -> PasteOutcome {
        match payload {
            ClipboardPayload::Text(text) => {
                let normalized = normalize_newlines(&text);
                if normalized.is_empty() {
                    return PasteOutcome::Empty;
                }
                if self.is_composing() {
                    self.commit_marked();
                }
                let range = self.selection();
                self.splice(range, &normalized, Record::Push);
                PasteOutcome::Inserted
            }
            ClipboardPayload::Files(files) => {
                if files.is_empty() {
                    PasteOutcome::Empty
                } else {
                    PasteOutcome::Attachments(files)
                }
            }
            ClipboardPayload::Image(bytes) => {
                if bytes.is_empty() {
                    PasteOutcome::Empty
                } else {
                    PasteOutcome::Image(bytes)
                }
            }
        }
    }

    pub fn paste_from(&mut self, clipboard: &mut dyn Clipboard) -> PasteOutcome {
        match clipboard.read() {
            Some(payload) => self.paste_payload(payload),
            None => PasteOutcome::Empty,
        }
    }

    // -- undo and redo --------------------------------------------------------

    /// Undo one step. During composition, undo cancels the composition.
    pub fn undo(&mut self) -> bool {
        if self.is_composing() {
            return self.cancel_marked();
        }
        let Some(snapshot) = self.undo.pop() else {
            return false;
        };
        self.redo.push(self.snapshot());
        self.restore(snapshot);
        true
    }

    pub fn redo(&mut self) -> bool {
        if self.is_composing() {
            return false;
        }
        let Some(snapshot) = self.redo.pop() else {
            return false;
        };
        self.push_undo(self.snapshot());
        self.restore(snapshot);
        true
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot { text: self.text.clone(), anchor: self.anchor, head: self.head }
    }

    fn restore(&mut self, snapshot: Snapshot) {
        self.text = snapshot.text;
        self.anchor = snapshot.anchor.min(self.text.len());
        self.head = snapshot.head.min(self.text.len());
        self.marked = None;
        self.composition_base = None;
        self.break_coalescing();
    }

    fn push_undo(&mut self, snapshot: Snapshot) {
        if self.config.undo_limit == 0 {
            return;
        }
        self.undo.push(snapshot);
        if self.undo.len() > self.config.undo_limit {
            self.undo.remove(0);
        }
    }

    // -- mentions -------------------------------------------------------------

    /// The `@mention` being typed at the cursor, if any.
    ///
    /// The `@` must start the text or follow whitespace or an opening
    /// bracket or quote, so addresses like `a@b` never trigger. Query
    /// characters are alphanumerics, `_`, `-`, and `.`.
    pub fn mention_query(&self) -> Option<MentionQuery> {
        if self.has_selection() || self.is_composing() {
            return None;
        }
        let before = &self.text[..self.head];
        for (index, ch) in before.char_indices().rev() {
            if ch == '@' {
                let preceded_ok = before[..index]
                    .chars()
                    .next_back()
                    .is_none_or(|prev| prev.is_whitespace() || "([{<\"'".contains(prev));
                if !preceded_ok {
                    return None;
                }
                return Some(MentionQuery {
                    range: index..self.head,
                    query: before[index + 1..].to_owned(),
                });
            }
            if !is_mention_char(ch) {
                return None;
            }
        }
        None
    }

    /// Replace the active mention query with `@name ` as one undo step.
    /// Returns false when no query is active or the name is unusable.
    pub fn complete_mention(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || name.contains(['\n', '@']) {
            return false;
        }
        let Some(mention) = self.mention_query() else {
            return false;
        };
        let replacement = format!("@{name} ");
        self.splice(mention.range, &replacement, Record::Push);
        true
    }

    // -- formatting -----------------------------------------------------------

    /// Toggle WhatsApp formatting around the selection.
    ///
    /// With a selection this wraps its non-whitespace core, or unwraps
    /// when the markers are already present inside or directly outside
    /// that core: the markers hug the core and any whitespace the
    /// selection carried at its edges (a double-click word selection
    /// brings its trailing space) stays outside them, because a marker
    /// beside whitespace formats nothing and would stand in the sent
    /// message as literal text. A whitespace-only selection formats
    /// nothing and stands unchanged. With a collapsed cursor it inserts
    /// an empty marker pair and puts the cursor between the markers, or
    /// removes the pair when already inside one.
    pub fn toggle_format(&mut self, format: Format) {
        if self.is_composing() {
            self.commit_marked();
        }
        let marker = format.marker();
        let selection = self.selection();

        if selection.is_empty() {
            let at = selection.start;
            let wrapped_empty =
                self.text[..at].ends_with(marker) && self.text[at..].starts_with(marker);
            if wrapped_empty {
                let range = at - marker.len()..at + marker.len();
                self.splice(range, "", Record::Push);
            } else {
                let pair = format!("{marker}{marker}");
                self.splice(at..at, &pair, Record::Push);
                self.anchor = at + marker.len();
                self.head = at + marker.len();
            }
            return;
        }

        let selection = format_core_range(&self.text, selection);
        if selection.is_empty() {
            return;
        }
        let inner = &self.text[selection.clone()];
        let wrapped_inside =
            inner.len() > marker.len() * 2 && inner.starts_with(marker) && inner.ends_with(marker);
        if wrapped_inside {
            let stripped = inner[marker.len()..inner.len() - marker.len()].to_owned();
            let start = selection.start;
            self.splice(selection, &stripped, Record::Push);
            self.anchor = start;
            self.head = start + stripped.len();
            return;
        }

        let wrapped_outside = self.text[..selection.start].ends_with(marker)
            && self.text[selection.end..].starts_with(marker);
        if wrapped_outside {
            let kept = inner.to_owned();
            let range = selection.start - marker.len()..selection.end + marker.len();
            let start = range.start;
            self.splice(range, &kept, Record::Push);
            self.anchor = start;
            self.head = start + kept.len();
            return;
        }

        let wrapped = format!("{marker}{inner}{marker}");
        let start = selection.start;
        let inner_len = inner.len();
        self.splice(selection, &wrapped, Record::Push);
        self.anchor = start + marker.len();
        self.head = start + marker.len() + inner_len;
    }

    // -- IME composition ------------------------------------------------------
    //
    // Byte-range core first, then the UTF-16 facade GPUI calls.

    /// `replace_and_mark_text_in_range` core: replace `range` (or the marked
    /// range, or the selection) with `new_text` and mark the result as
    /// composing. `new_selected` is a byte range relative to `new_text`.
    /// History is untouched until commit, so the whole composition is one
    /// undo step and cancel restores the pre-composition state exactly.
    pub fn replace_and_mark(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        new_selected: Option<Range<usize>>,
    ) {
        let target = match range {
            Some(range) => self.snap_range(range),
            None => self.marked.clone().unwrap_or_else(|| self.selection()),
        };
        if self.composition_base.is_none() {
            self.composition_base = Some(self.snapshot());
            self.redo.clear();
        }
        let normalized = normalize_newlines(new_text);
        let inserted = self.splice(target, &normalized, Record::Silent);
        self.marked = Some(inserted.clone());
        match new_selected {
            Some(selected) => {
                let start = snap_boundary(&normalized, selected.start.min(normalized.len()));
                let end = snap_boundary(&normalized, selected.end.min(normalized.len()));
                self.anchor = inserted.start + start.min(end);
                self.head = inserted.start + start.max(end);
            }
            None => {
                self.anchor = inserted.end;
                self.head = inserted.end;
            }
        }
        self.last_edit = None;
        self.goal_column = None;
    }

    /// Commit the composition as-is (`unmark_text` in GPUI terms). The
    /// pre-composition snapshot becomes the undo step. Returns false when
    /// nothing is composing.
    pub fn commit_marked(&mut self) -> bool {
        let Some(base) = self.composition_base.take() else {
            self.marked = None;
            return false;
        };
        self.marked = None;
        if base.text != self.text {
            self.push_undo(base);
        }
        self.last_edit = None;
        true
    }

    /// Alias matching GPUI's `EntityInputHandler::unmark_text`.
    pub fn unmark_text(&mut self) {
        self.commit_marked();
    }

    /// Abandon the composition and restore the exact pre-composition state.
    pub fn cancel_marked(&mut self) -> bool {
        let Some(base) = self.composition_base.take() else {
            self.marked = None;
            return false;
        };
        self.marked = None;
        self.restore(base);
        true
    }

    /// `replace_text_in_range` core: replace `range` (or the marked range,
    /// or the selection) with committed `text`. Replacing the marked range
    /// commits the composition, recording it as one undo step from the
    /// pre-composition state.
    pub fn replace_text(&mut self, range: Option<Range<usize>>, text: &str) {
        let normalized = normalize_newlines(text);
        match (range, self.marked.clone()) {
            (None, Some(marked)) => {
                let base = self.composition_base.take();
                self.marked = None;
                self.splice(marked, &normalized, Record::Silent);
                match base {
                    Some(base) if base.text != self.text => self.push_undo(base),
                    _ => {}
                }
                self.redo.clear();
                self.last_edit = None;
            }
            (Some(range), Some(marked)) if self.snap_range(range.clone()) == marked => {
                self.replace_text(None, text);
            }
            (range, _) => {
                if self.is_composing() {
                    self.commit_marked();
                }
                let target = match range {
                    Some(range) => self.snap_range(range),
                    None => self.selection(),
                };
                let record = if target.is_empty() && grapheme_count(&normalized) == 1 {
                    Record::Coalesce(EditKind::Insert)
                } else {
                    Record::Push
                };
                self.splice(target, &normalized, record);
            }
        }
    }

    // -- GPUI EntityInputHandler facade (UTF-16 ranges) -----------------------
    //
    // The entity wrapper forwards these one to one. Only the layout methods
    // (`bounds_for_range`, `character_index_for_point`) live in the view,
    // because they need shaped text.

    /// `text_for_range`: text in a UTF-16 range, snapped to grapheme
    /// boundaries, with the adjusted UTF-16 range reported back.
    pub fn text_for_range_utf16(
        &self,
        range: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
    ) -> Option<String> {
        let byte_range = self.snap_range(self.range_from_utf16(&range));
        *adjusted_range = Some(self.range_to_utf16(&byte_range));
        Some(self.text[byte_range].to_owned())
    }

    /// `selected_text_range`.
    pub fn selected_text_range_utf16(&self) -> Utf16Selection {
        Utf16Selection {
            range: self.range_to_utf16(&self.selection()),
            reversed: self.is_selection_reversed(),
        }
    }

    /// `marked_text_range`.
    pub fn marked_text_range_utf16(&self) -> Option<Range<usize>> {
        self.marked.as_ref().map(|range| self.range_to_utf16(range))
    }

    /// `replace_text_in_range` with a UTF-16 range.
    pub fn replace_text_in_range_utf16(&mut self, range: Option<Range<usize>>, text: &str) {
        let byte_range = range.as_ref().map(|range| self.range_from_utf16(range));
        self.replace_text(byte_range, text);
    }

    /// `replace_and_mark_text_in_range` with UTF-16 ranges.
    /// `new_selected_range` is relative to `new_text`, as GPUI passes it.
    pub fn replace_and_mark_text_in_range_utf16(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
    ) {
        let byte_range = range.as_ref().map(|range| self.range_from_utf16(range));
        let selected = new_selected_range
            .map(|range| utf16_to_byte(new_text, range.start)..utf16_to_byte(new_text, range.end));
        self.replace_and_mark(byte_range, new_text, selected);
    }

    /// `set_selected_text_range` with a UTF-16 range.
    pub fn set_selected_text_range_utf16(&mut self, range: Range<usize>) {
        let byte_range = self.range_from_utf16(&range);
        self.set_selection(byte_range.start, byte_range.end);
    }

    /// `text_length_utf16`.
    pub fn text_length_utf16(&self) -> usize {
        self.text.chars().map(char::len_utf16).sum()
    }

    /// `paste`: a clipboard payload arriving from the platform.
    pub fn paste(&mut self, payload: ClipboardPayload) -> PasteOutcome {
        self.paste_payload(payload)
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        byte_to_utf16(&self.text, range.start)..byte_to_utf16(&self.text, range.end)
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        utf16_to_byte(&self.text, range.start)..utf16_to_byte(&self.text, range.end)
    }

    // -- direction and accessibility -------------------------------------------

    /// Base direction of the whole text, from its first strong character.
    pub fn base_direction(&self) -> TextDirection {
        first_strong_direction(&self.text)
    }

    /// Base direction of the line the cursor sits on.
    pub fn cursor_line_direction(&self) -> TextDirection {
        let start = line_start(&self.text, self.head);
        let end = line_end(&self.text, self.head);
        first_strong_direction(&self.text[start..end])
    }

    pub fn contains_rtl(&self) -> bool {
        self.text.chars().any(is_strong_rtl)
    }

    pub fn is_rtl(&self) -> bool {
        self.base_direction() == TextDirection::Rtl
    }

    /// Structured accessibility announcement for the field.
    pub fn accessibility(&self) -> AccessibilityInfo {
        self.accessibility_localized(Locale::En)
    }

    /// [`Self::accessibility`] in `locale`'s words: the
    /// hint and the counted state words resolve through
    /// the catalog, so a screen reader hears the same
    /// language the field paints.
    pub fn accessibility_localized(&self, locale: Locale) -> AccessibilityInfo {
        AccessibilityInfo {
            label: self.accessibility_label_localized(locale),
            value: self.text.clone(),
            hint: i18n::t("composer.hint", locale).to_owned(),
        }
    }

    /// One-line label: field name, size, selection, composition, direction.
    pub fn accessibility_label(&self) -> String {
        self.accessibility_label_localized(Locale::En)
    }

    /// [`Self::accessibility_label`] in `locale`'s words.
    pub fn accessibility_label_localized(&self, locale: Locale) -> String {
        let mut label = self.config.accessibility_label.clone();
        if self.text.is_empty() {
            label.push_str(", ");
            label.push_str(i18n::t("composer.label_empty", locale));
            if !self.config.placeholder.is_empty() {
                label.push_str(". ");
                label.push_str(&self.config.placeholder);
            }
            return label;
        }
        let count = self.grapheme_count();
        label.push_str(", ");
        label.push_str(&i18n::plural(
            "composer.characters_one",
            "composer.characters_many",
            count as u64,
            locale,
        ));
        if self.has_selection() {
            let selected = grapheme_count(self.selected_text());
            label.push_str(", ");
            label.push_str(&i18n::tf(
                "composer.label_selected",
                locale,
                &[("count", &selected.to_string())],
            ));
        }
        if self.is_composing() {
            label.push_str(", ");
            label.push_str(i18n::t("composer.label_composing", locale));
        }
        if self.is_rtl() {
            label.push_str(", ");
            label.push_str(i18n::t("composer.label_rtl", locale));
        }
        label
    }

    // -- splice core ------------------------------------------------------------

    /// Replace `range` with `replacement`, honouring the grapheme cap, and
    /// collapse the selection to the end of the inserted text. Returns the
    /// inserted byte range. Callers that need a different selection set it
    /// after the call.
    fn splice(&mut self, range: Range<usize>, replacement: &str, record: Record) -> Range<usize> {
        let range = self.snap_range(range);
        let replacement = self.truncate_to_cap(&range, replacement);

        match record {
            Record::Push => {
                self.push_undo(self.snapshot());
                self.redo.clear();
                self.last_edit = None;
            }
            Record::Coalesce(kind) => {
                if self.last_edit != Some(kind) {
                    self.push_undo(self.snapshot());
                }
                self.redo.clear();
                self.last_edit = Some(kind);
            }
            Record::Silent => {}
        }

        self.text.replace_range(range.clone(), &replacement);
        let inserted = range.start..range.start + replacement.len();
        self.anchor = inserted.end;
        self.head = inserted.end;
        self.goal_column = None;
        inserted
    }

    fn truncate_to_cap(&self, range: &Range<usize>, replacement: &str) -> String {
        let Some(max) = self.config.max_graphemes else {
            return replacement.to_owned();
        };
        let removed = grapheme_count(&self.text[range.clone()]);
        let kept = self.grapheme_count() - removed;
        let allowed = max.saturating_sub(kept);
        if grapheme_count(replacement) <= allowed {
            return replacement.to_owned();
        }
        let mut end = 0;
        for _ in 0..allowed {
            match next_boundary(replacement, end) {
                Some(next) => end = next,
                None => break,
            }
        }
        replacement[..end].to_owned()
    }

    /// Clamp a byte range to the text and snap it outward to grapheme
    /// boundaries, so a splice can never split a cluster.
    fn snap_range(&self, range: Range<usize>) -> Range<usize> {
        let start = snap_boundary_down(&self.text, range.start.min(self.text.len()));
        let end = snap_boundary_up(&self.text, range.end.min(self.text.len()));
        if start <= end {
            start..end
        } else {
            end..start
        }
    }
}

fn is_mention_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '-' | '.')
}

fn normalize_newlines(text: &str) -> String {
    if !text.contains('\r') {
        return text.to_owned();
    }
    text.replace("\r\n", "\n").replace('\r', "\n")
}

// ---------------------------------------------------------------------------
// Grapheme cluster boundaries (UAX #29 approximation, see module docs)
// ---------------------------------------------------------------------------

/// Byte offsets of every grapheme boundary in `text`, including 0 and len.
fn boundaries(text: &str) -> Vec<usize> {
    let mut result = vec![0];
    let mut prev: Option<char> = None;
    let mut regional_run = 0usize;
    for (index, ch) in text.char_indices() {
        if index > 0 {
            let break_here = match prev {
                Some(prev_ch) => is_break(prev_ch, ch, regional_run),
                None => true,
            };
            if break_here {
                result.push(index);
            }
        }
        if is_regional_indicator(ch) {
            regional_run += 1;
        } else {
            regional_run = 0;
        }
        prev = Some(ch);
    }
    if result.last() != Some(&text.len()) {
        result.push(text.len());
    }
    result
}

fn is_break(prev: char, ch: char, regional_run_before: usize) -> bool {
    // CRLF is one cluster; a lone line break always breaks around itself.
    if prev == '\r' && ch == '\n' {
        return false;
    }
    if matches!(prev, '\r' | '\n') || matches!(ch, '\r' | '\n') {
        return true;
    }
    // No break before extenders: combining marks, variation selectors,
    // emoji modifiers, keycap, ZWNJ.
    if is_extender(ch) {
        return false;
    }
    // ZWJ glues both sides (family and profession emoji sequences).
    if prev == '\u{200d}' || ch == '\u{200d}' {
        return false;
    }
    // Regional indicators pair up into flags.
    if is_regional_indicator(prev) && is_regional_indicator(ch) && regional_run_before % 2 == 1 {
        return false;
    }
    // Hangul jamo sequences stay together.
    if is_hangul_jamo(prev) && is_hangul_jamo(ch) {
        return false;
    }
    true
}

fn is_extender(ch: char) -> bool {
    // Curated combining-mark blocks for the scripts chat text actually
    // carries. This is the "grapheme-ish" trade-off documented at the top:
    // common clusters are exact, rare Indic conjuncts may split.
    matches!(ch,
        '\u{0300}'..='\u{036f}'   // combining diacritical marks
        | '\u{0483}'..='\u{0489}'
        | '\u{0591}'..='\u{05bd}' // Hebrew accents and points
        | '\u{05bf}' | '\u{05c1}'..='\u{05c2}' | '\u{05c4}'..='\u{05c7}'
        | '\u{0610}'..='\u{061a}' // Arabic signs
        | '\u{064b}'..='\u{065f}' // Arabic vowel marks
        | '\u{0670}' | '\u{06d6}'..='\u{06ed}'
        | '\u{0711}' | '\u{0730}'..='\u{074a}' // Syriac
        | '\u{07a6}'..='\u{07b0}' | '\u{07eb}'..='\u{07f3}'
        | '\u{0816}'..='\u{082d}' | '\u{0859}'..='\u{085b}'
        | '\u{08e3}'..='\u{0902}'
        | '\u{093a}' | '\u{093c}' | '\u{0941}'..='\u{0948}' | '\u{094d}'
        | '\u{0951}'..='\u{0957}' | '\u{0962}'..='\u{0963}' // Devanagari
        | '\u{0981}' | '\u{09bc}' | '\u{09c1}'..='\u{09c4}' | '\u{09cd}'
        | '\u{09e2}'..='\u{09e3}' // Bengali
        | '\u{0a01}'..='\u{0a02}' | '\u{0a3c}' | '\u{0a41}'..='\u{0a42}'
        | '\u{0a47}'..='\u{0a48}' | '\u{0a4b}'..='\u{0a4d}' // Gurmukhi
        | '\u{0a81}'..='\u{0a82}' | '\u{0abc}' | '\u{0ac1}'..='\u{0ac5}'
        | '\u{0ac7}'..='\u{0ac8}' | '\u{0acd}' // Gujarati
        | '\u{0b01}' | '\u{0b3c}' | '\u{0b3f}' | '\u{0b41}'..='\u{0b44}'
        | '\u{0b4d}' | '\u{0b82}' | '\u{0bc0}' | '\u{0bcd}' // Oriya, Tamil
        | '\u{0c3e}'..='\u{0c40}' | '\u{0c46}'..='\u{0c48}'
        | '\u{0c4a}'..='\u{0c4d}' | '\u{0c81}' | '\u{0cbc}' | '\u{0cbf}'
        | '\u{0cc6}' | '\u{0ccc}'..='\u{0ccd}' // Telugu, Kannada
        | '\u{0d01}' | '\u{0d41}'..='\u{0d44}' | '\u{0d4d}' // Malayalam
        | '\u{0dca}' | '\u{0dd2}'..='\u{0dd4}' | '\u{0dd6}' // Sinhala
        | '\u{0e31}' | '\u{0e34}'..='\u{0e3a}' | '\u{0e47}'..='\u{0e4e}' // Thai
        | '\u{0eb1}' | '\u{0eb4}'..='\u{0eb9}' | '\u{0ebb}'..='\u{0ebc}'
        | '\u{0ec8}'..='\u{0ecd}' // Lao
        | '\u{0f18}'..='\u{0f19}' | '\u{0f35}' | '\u{0f37}' | '\u{0f39}'
        | '\u{0f71}'..='\u{0f7e}' | '\u{0f80}'..='\u{0f84}'
        | '\u{0f86}'..='\u{0f87}' | '\u{0f8d}'..='\u{0f97}' // Tibetan
        | '\u{102d}'..='\u{1030}' | '\u{1032}'..='\u{1037}'
        | '\u{1039}'..='\u{103a}' | '\u{103d}'..='\u{103e}' // Myanmar
        | '\u{1712}'..='\u{1714}' | '\u{1732}'..='\u{1734}'
        | '\u{1752}'..='\u{1753}' | '\u{1772}'..='\u{1773}'
        | '\u{17b4}'..='\u{17b5}' | '\u{17b7}'..='\u{17bd}' | '\u{17c6}'
        | '\u{17c9}'..='\u{17d3}' | '\u{17dd}' // Khmer
        | '\u{180b}'..='\u{180e}' | '\u{18a9}' // Mongolian
        | '\u{1920}'..='\u{1922}' | '\u{1927}'..='\u{1928}' | '\u{1932}'
        | '\u{1939}'..='\u{193b}'
        | '\u{1a17}'..='\u{1a18}' | '\u{1a1b}' | '\u{1a56}'
        | '\u{1a58}'..='\u{1a5e}' | '\u{1a60}' | '\u{1a62}'
        | '\u{1a65}'..='\u{1a6c}' | '\u{1a73}'..='\u{1a7c}' | '\u{1a7f}'
        | '\u{1ab0}'..='\u{1ac0}' // combining marks extended
        | '\u{1b00}'..='\u{1b03}' | '\u{1b34}' | '\u{1b36}'..='\u{1b3a}'
        | '\u{1b3c}' | '\u{1b42}' | '\u{1b6b}'..='\u{1b73}'
        | '\u{1b80}'..='\u{1b81}' | '\u{1ba2}'..='\u{1ba5}'
        | '\u{1ba8}'..='\u{1ba9}' | '\u{1bab}'
        | '\u{1be6}' | '\u{1be8}'..='\u{1be9}' | '\u{1bed}'
        | '\u{1bef}'..='\u{1bf1}'
        | '\u{1c2c}'..='\u{1c33}' | '\u{1c36}'..='\u{1c37}'
        | '\u{1cd0}'..='\u{1cd2}' | '\u{1cd4}'..='\u{1ce0}'
        | '\u{1ce2}'..='\u{1ce8}' | '\u{1ced}' | '\u{1cf4}'
        | '\u{1cf8}'..='\u{1cf9}'
        | '\u{1dc0}'..='\u{1df5}' // combining marks supplement
        | '\u{1dfc}'..='\u{1dff}'
        | '\u{200c}'              // ZWNJ stays with the previous cluster
        | '\u{20d0}'..='\u{20f0}' // combining marks for symbols, incl. keycap
        | '\u{2cef}'..='\u{2cf1}' | '\u{2d7f}' | '\u{2de0}'..='\u{2dff}'
        | '\u{302a}'..='\u{302d}' | '\u{3099}'..='\u{309a}'
        | '\u{a66f}'..='\u{a672}' | '\u{a674}'..='\u{a67d}'
        | '\u{a69e}'..='\u{a69f}' | '\u{a6f0}'..='\u{a6f1}'
        | '\u{a802}' | '\u{a806}' | '\u{a80b}' | '\u{a825}'..='\u{a826}'
        | '\u{a8c4}' | '\u{a8e0}'..='\u{a8f1}'
        | '\u{a926}'..='\u{a92d}' | '\u{a947}'..='\u{a951}'
        | '\u{a980}'..='\u{a982}' | '\u{a9b3}' | '\u{a9b6}'..='\u{a9b9}'
        | '\u{a9bc}' | '\u{a9e5}'
        | '\u{aa29}'..='\u{aa2e}' | '\u{aa31}'..='\u{aa32}'
        | '\u{aa35}'..='\u{aa36}' | '\u{aa43}' | '\u{aa4c}' | '\u{aa7c}'
        | '\u{aab0}' | '\u{aab2}'..='\u{aab4}' | '\u{aab7}'..='\u{aab8}'
        | '\u{aabe}'..='\u{aabf}' | '\u{aac1}' | '\u{aaec}'..='\u{aaed}'
        | '\u{aaf6}' | '\u{abe5}' | '\u{abe8}' | '\u{abed}' | '\u{fb1e}'
        | '\u{fe00}'..='\u{fe0f}' // variation selectors
        | '\u{fe20}'..='\u{fe2f}' // combining half marks
        | '\u{101fd}' | '\u{102e0}' | '\u{10376}'..='\u{1037a}'
        | '\u{10a01}'..='\u{10a03}' | '\u{10a05}'..='\u{10a06}'
        | '\u{10a0c}'..='\u{10a0f}' | '\u{10a38}'..='\u{10a3a}'
        | '\u{10a3f}' | '\u{10ae5}'..='\u{10ae6}'
        | '\u{1d167}'..='\u{1d169}' | '\u{1d173}'..='\u{1d182}'
        | '\u{1d185}'..='\u{1d18b}' | '\u{1d1aa}'..='\u{1d1ad}'
        | '\u{1d242}'..='\u{1d244}'
        | '\u{1da00}'..='\u{1da36}' | '\u{1da3b}'..='\u{1da6c}'
        | '\u{1da75}' | '\u{1da84}' | '\u{1da9b}'..='\u{1da9f}'
        | '\u{1daa1}'..='\u{1daaf}'
        | '\u{1e8d0}'..='\u{1e8d6}'
        | '\u{1f3fb}'..='\u{1f3ff}' // emoji skin tone modifiers
        | '\u{e0020}'..='\u{e007f}' // tag characters (subdivision flags)
        | '\u{e0100}'..='\u{e01ef}' // variation selectors supplement
    )
}
fn is_regional_indicator(ch: char) -> bool {
    matches!(ch, '\u{1f1e6}'..='\u{1f1ff}')
}

fn is_hangul_jamo(ch: char) -> bool {
    matches!(ch,
        '\u{1100}'..='\u{11ff}' | '\u{a960}'..='\u{a97f}' | '\u{d7b0}'..='\u{d7ff}')
}

fn grapheme_count(text: &str) -> usize {
    boundaries(text).len() - 1
}

fn next_boundary(text: &str, offset: usize) -> Option<usize> {
    boundaries(text).into_iter().find(|&b| b > offset)
}

fn prev_boundary(text: &str, offset: usize) -> Option<usize> {
    boundaries(text).into_iter().rev().find(|&b| b < offset)
}

/// Nearest boundary at or before `offset`.
fn snap_boundary_down(text: &str, offset: usize) -> usize {
    let offset = offset.min(text.len());
    boundaries(text).into_iter().rev().find(|&b| b <= offset).unwrap_or(0)
}

/// Nearest boundary at or after `offset`.
fn snap_boundary_up(text: &str, offset: usize) -> usize {
    let offset = offset.min(text.len());
    boundaries(text).into_iter().find(|&b| b >= offset).unwrap_or(text.len())
}

/// Nearest boundary, preferring the one before the offset.
fn snap_boundary(text: &str, offset: usize) -> usize {
    snap_boundary_down(text, offset)
}

// ---------------------------------------------------------------------------
// Lines, words, UTF-16, direction
// ---------------------------------------------------------------------------

fn line_start(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())].rfind('\n').map_or(0, |index| index + 1)
}

fn line_end(text: &str, offset: usize) -> usize {
    let offset = offset.min(text.len());
    text[offset..].find('\n').map_or(text.len(), |index| offset + index)
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// Start of the word before `offset`, skipping separators and line breaks.
fn word_boundary_before(text: &str, offset: usize) -> usize {
    let mut index = offset.min(text.len());
    while index > 0 {
        let prev = text[..index].chars().next_back().expect("index > 0");
        if is_word_char(prev) {
            break;
        }
        index -= prev.len_utf8();
    }
    while index > 0 {
        let prev = text[..index].chars().next_back().expect("index > 0");
        if !is_word_char(prev) {
            break;
        }
        index -= prev.len_utf8();
    }
    index
}

/// End of the word after `offset`, skipping separators and line breaks.
fn word_boundary_after(text: &str, offset: usize) -> usize {
    let mut index = offset.min(text.len());
    while index < text.len() {
        let ch = text[index..].chars().next().expect("index < len");
        if is_word_char(ch) {
            break;
        }
        index += ch.len_utf8();
    }
    while index < text.len() {
        let ch = text[index..].chars().next().expect("index < len");
        if !is_word_char(ch) {
            break;
        }
        index += ch.len_utf8();
    }
    index
}

fn byte_to_utf16(text: &str, byte_offset: usize) -> usize {
    let byte_offset = byte_offset.min(text.len());
    text[..byte_offset].chars().map(char::len_utf16).sum()
}

/// Byte offset for a UTF-16 offset. An offset inside a surrogate pair snaps
/// to the start of that character; past-the-end clamps to the text length.
fn utf16_to_byte(text: &str, utf16_offset: usize) -> usize {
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

fn is_strong_rtl(ch: char) -> bool {
    matches!(ch,
        '\u{0590}'..='\u{05ff}'   // Hebrew
        | '\u{0600}'..='\u{06ff}' // Arabic
        | '\u{0700}'..='\u{074f}' // Syriac
        | '\u{0750}'..='\u{077f}' // Arabic supplement
        | '\u{0780}'..='\u{07bf}' // Thaana
        | '\u{07c0}'..='\u{07ff}' // NKo
        | '\u{0800}'..='\u{083f}' // Samaritan
        | '\u{0840}'..='\u{085f}' // Mandaic
        | '\u{08a0}'..='\u{08ff}' // Arabic extended
        | '\u{fb1d}'..='\u{fdff}' // Hebrew and Arabic presentation forms
        | '\u{fe70}'..='\u{feff}'
        | '\u{10800}'..='\u{10fff}'
        | '\u{1e800}'..='\u{1efff}')
        && ch.is_alphabetic()
}

fn is_strong_ltr(ch: char) -> bool {
    ch.is_alphabetic() && !is_strong_rtl(ch)
}

pub(crate) fn first_strong_direction(text: &str) -> TextDirection {
    for ch in text.chars() {
        if is_strong_rtl(ch) {
            return TextDirection::Rtl;
        }
        if is_strong_ltr(ch) {
            return TextDirection::Ltr;
        }
    }
    TextDirection::Neutral
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

/// The emoticon table for replace-text-with-emoji: the
/// classic text faces and the heart, in the spellings the
/// native client converts, the egui composer's table.
/// Matching is whole-token, so a spelling never fires
/// inside a longer word or an address.
const EMOTICONS: &[(&str, &str)] = &[
    (":-)", "\u{1f642}"),
    (":)", "\u{1f642}"),
    (":-(", "\u{1f641}"),
    (":(", "\u{1f641}"),
    (":-D", "\u{1f600}"),
    (":D", "\u{1f600}"),
    (";-)", "\u{1f609}"),
    (";)", "\u{1f609}"),
    (":-P", "\u{1f61b}"),
    (":P", "\u{1f61b}"),
    (":p", "\u{1f61b}"),
    (":-O", "\u{1f62e}"),
    (":O", "\u{1f62e}"),
    (":o", "\u{1f62e}"),
    (":'(", "\u{1f622}"),
    (":')", "\u{1f602}"),
    (":-*", "\u{1f618}"),
    (":*", "\u{1f618}"),
    (":-|", "\u{1f610}"),
    (":|", "\u{1f610}"),
    (":-/", "\u{1f615}"),
    (":/", "\u{1f615}"),
    ("B-)", "\u{1f60e}"),
    ("B)", "\u{1f60e}"),
    ("<3", "\u{2764}\u{fe0f}"),
];

/// Replace text with emoji: every whitespace-delimited
/// token that is exactly one of the [`EMOTICONS`]
/// spellings becomes its emoji, sentence punctuation
/// trailing the token staying behind it, so "ok :)."
/// converts and keeps its full stop. A spelling fused
/// into a word, a URL or a path never converts, because
/// the token is not exactly a spelling. The egui
/// composer's conversion, verbatim.
#[must_use]
pub fn replace_emoticons(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for chunk in text.split_inclusive(char::is_whitespace) {
        let (token, rest) = match chunk.find(char::is_whitespace) {
            Some(at) => chunk.split_at(at),
            None => (chunk, ""),
        };
        const SENTENCE_PUNCT: [char; 4] = ['.', ',', '!', '?'];
        let trail_at = token
            .find(|c| SENTENCE_PUNCT.contains(&c))
            .filter(|at| token[*at..].chars().all(|c| SENTENCE_PUNCT.contains(&c)))
            .unwrap_or(token.len());
        let (core, trail) = token.split_at(trail_at);
        match EMOTICONS.iter().find(|(spelling, _)| *spelling == core) {
            Some((_, emoji)) => {
                out.push_str(emoji);
                out.push_str(trail);
            }
            None => out.push_str(token),
        }
        out.push_str(rest);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(text: &str) -> ComposerState {
        ComposerState::from_text(text)
    }

    #[test]
    fn typing_inserts_at_cursor_and_coalesces_undo() {
        let mut composer = ComposerState::new();
        for ch in "hello".chars() {
            composer.insert_text(&ch.to_string());
        }
        assert_eq!(composer.text(), "hello");
        assert_eq!(composer.cursor(), 5);
        assert!(composer.undo());
        assert_eq!(composer.text(), "");
        assert!(composer.redo());
        assert_eq!(composer.text(), "hello");
        assert_eq!(composer.cursor(), 5);
    }

    #[test]
    fn movement_breaks_undo_coalescing() {
        let mut composer = ComposerState::new();
        composer.insert_text("a");
        composer.move_left(false);
        composer.move_right(false);
        composer.insert_text("b");
        assert!(composer.undo());
        assert_eq!(composer.text(), "a");
        assert!(composer.undo());
        assert_eq!(composer.text(), "");
    }

    #[test]
    fn multiline_insert_normalises_crlf() {
        let mut composer = ComposerState::new();
        composer.insert_text("one\r\ntwo\rthree");
        assert_eq!(composer.text(), "one\ntwo\nthree");
        assert_eq!(composer.line_count(), 3);
        assert_eq!(composer.lines(), ["one", "two", "three"]);
        composer.insert_newline();
        assert_eq!(composer.line_count(), 4);
    }

    #[test]
    fn grapheme_clusters_move_and_delete_as_one() {
        // Family ZWJ sequence, flag pair, skin tone, combining accent, keycap.
        let text = "a\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}b";
        let mut composer = state(text);
        composer.move_left(false);
        assert_eq!(composer.cursor(), text.len() - 1);
        composer.move_left(false);
        assert_eq!(composer.cursor(), 1);
        composer.move_right(false);
        assert_eq!(composer.cursor(), text.len() - 1);

        let mut flag = state("\u{1f1ee}\u{1f1e9}x");
        flag.move_left(false);
        flag.delete_backward();
        assert_eq!(flag.text(), "x");

        let mut tone = state("\u{1f44d}\u{1f3fd}");
        assert_eq!(tone.grapheme_count(), 1);
        assert!(tone.delete_backward());
        assert_eq!(tone.text(), "");

        let mut accent = state("e\u{0301}");
        assert_eq!(accent.grapheme_count(), 1);
        accent.move_left(false);
        assert_eq!(accent.cursor(), 0);

        let keycap = state("1\u{fe0f}\u{20e3}");
        assert_eq!(keycap.grapheme_count(), 1);
    }

    #[test]
    fn selection_anchor_head_and_reversed() {
        let mut composer = state("hello world");
        composer.set_selection(11, 6);
        assert_eq!(composer.selection(), 6..11);
        assert_eq!(composer.selected_text(), "world");
        assert!(composer.is_selection_reversed());
        composer.insert_text("there");
        assert_eq!(composer.text(), "hello there");
        assert_eq!(composer.selection(), 11..11);

        composer.set_selection(0, 5);
        composer.move_left(false);
        assert_eq!(composer.cursor(), 0);
        composer.set_selection(0, 5);
        composer.move_right(false);
        assert_eq!(composer.cursor(), 5);
    }

    #[test]
    fn selection_snaps_to_grapheme_boundaries() {
        let mut composer = state("e\u{0301}x");
        composer.set_selection(1, 2);
        assert_eq!(composer.anchor(), 0);
        assert_eq!(composer.head, 0);
    }

    #[test]
    fn word_movement_and_deletion() {
        let mut composer = state("hello brave new world");
        composer.move_word_left(false);
        assert_eq!(composer.selected_text(), "");
        assert_eq!(&composer.text()[composer.cursor()..], "world");
        composer.move_word_left(true);
        assert_eq!(composer.selected_text(), "new ");
        assert!(composer.delete_word_backward());
        assert_eq!(composer.text(), "hello brave world");

        let mut forward = state("hello world");
        forward.set_selection(0, 0);
        assert!(forward.delete_word_forward());
        assert_eq!(forward.text(), " world");
    }

    #[test]
    fn vertical_movement_keeps_goal_column() {
        let mut composer = state("long line here\nab\nlong line again");
        composer.set_selection(10, 10);
        assert!(composer.move_down(false));
        assert_eq!(composer.cursor(), 17); // end of "ab"
        assert!(composer.move_down(false));
        assert_eq!(composer.cursor(), 18 + 10); // column restored
        assert!(composer.move_up(false));
        assert!(composer.move_up(false));
        assert_eq!(composer.cursor(), 10);
        assert!(!composer.move_up(false));
    }

    #[test]
    fn line_and_document_movement() {
        let mut composer = state("one\ntwo three\nfour");
        composer.set_selection(7, 7);
        composer.move_line_start(false);
        assert_eq!(composer.cursor(), 4);
        composer.move_line_end(true);
        assert_eq!(composer.selected_text(), "two three");
        composer.move_document_start(false);
        assert_eq!(composer.cursor(), 0);
        composer.move_document_end(false);
        assert_eq!(composer.cursor(), composer.text().len());
    }

    #[test]
    fn clipboard_copy_cut_paste_round_trip() {
        let mut composer = state("hello world");
        composer.set_selection(6, 11);
        let mut clipboard = MemoryClipboard::new();
        assert!(composer.copy_to(&mut clipboard));
        assert_eq!(clipboard.peek(), Some(&ClipboardPayload::Text("world".to_owned())));
        assert_eq!(composer.text(), "hello world");

        assert!(composer.cut_to(&mut clipboard));
        assert_eq!(composer.text(), "hello ");
        assert_eq!(composer.paste_from(&mut clipboard), PasteOutcome::Inserted);
        assert_eq!(composer.text(), "hello world");
        assert!(composer.undo());
        assert_eq!(composer.text(), "hello ");
    }

    #[test]
    fn paste_files_become_attachments_and_empty_is_noop() {
        let mut composer = state("see this");
        let files = vec![PathBuf::from("/tmp/a.png"), PathBuf::from("/tmp/b.pdf")];
        let outcome = composer.paste_payload(ClipboardPayload::Files(files.clone()));
        assert_eq!(outcome, PasteOutcome::Attachments(files));
        assert_eq!(composer.text(), "see this");
        assert_eq!(
            composer.paste_payload(ClipboardPayload::Text(String::new())),
            PasteOutcome::Empty
        );
        assert_eq!(
            composer.paste_payload(ClipboardPayload::Image(vec![1, 2, 3])),
            PasteOutcome::Image(vec![1, 2, 3])
        );
        assert_eq!(composer.text(), "see this", "an image paste leaves the text");
        assert_eq!(
            composer.paste_payload(ClipboardPayload::Image(Vec::new())),
            PasteOutcome::Empty
        );
        assert_eq!(
            composer.paste_payload(ClipboardPayload::Files(Vec::new())),
            PasteOutcome::Empty
        );
    }

    #[test]
    fn paste_normalises_newlines_as_one_undo_step() {
        let mut composer = ComposerState::new();
        composer.paste_payload(ClipboardPayload::Text("a\r\nb".to_owned()));
        assert_eq!(composer.text(), "a\nb");
        assert!(composer.undo());
        assert_eq!(composer.text(), "");
    }

    #[test]
    fn undo_redo_and_history_limit() {
        let config = ComposerConfig { undo_limit: 2, ..Default::default() };
        let mut composer = ComposerState::with_config(config);
        composer.insert_text("one");
        composer.insert_text(" two");
        composer.insert_text(" three");
        assert!(composer.undo());
        assert!(composer.undo());
        assert!(!composer.undo());
        assert_eq!(composer.text(), "one");
        assert!(composer.redo());
        assert_eq!(composer.text(), "one two");
        // A fresh edit clears redo.
        composer.insert_text("!");
        assert!(!composer.can_redo());
    }

    #[test]
    fn emoji_insert_is_its_own_undo_step() {
        let mut composer = state("hi ");
        assert!(composer.insert_emoji("\u{1f600}"));
        assert_eq!(composer.text(), "hi \u{1f600}");
        assert!(!composer.insert_emoji(""));
        assert!(composer.undo());
        assert_eq!(composer.text(), "hi ");
    }

    #[test]
    fn mention_query_detection() {
        let mut composer = state("hey @rif");
        let mention = composer.mention_query().expect("mention active");
        assert_eq!(mention.query, "rif");
        assert_eq!(mention.range, 4..8);

        assert!(state("@").mention_query().is_some_and(|m| m.query.is_empty()));
        assert!(state("mail a@b").mention_query().is_none());
        assert!(state("hey @rif ").mention_query().is_none());
        assert!(state("hey there").mention_query().is_none());

        composer.set_selection(0, 4);
        assert!(composer.mention_query().is_none());
    }

    #[test]
    fn mention_completion_replaces_query() {
        let mut composer = state("hey @rif");
        assert!(composer.complete_mention("Rifan"));
        assert_eq!(composer.text(), "hey @Rifan ");
        assert_eq!(composer.cursor(), composer.text().len());
        assert!(composer.mention_query().is_none());
        assert!(composer.undo());
        assert_eq!(composer.text(), "hey @rif");
        assert!(!composer.complete_mention("bad\nname"));
    }

    #[test]
    fn formatting_wrap_and_unwrap() {
        let mut composer = state("make it bold please");
        composer.set_selection(8, 12);
        composer.toggle_format(Format::Bold);
        assert_eq!(composer.text(), "make it *bold* please");
        assert_eq!(composer.selected_text(), "bold");
        composer.toggle_format(Format::Bold);
        assert_eq!(composer.text(), "make it bold please");
        assert_eq!(composer.selected_text(), "bold");

        composer.set_selection(0, 4);
        composer.toggle_format(Format::Monospace);
        assert_eq!(composer.text(), "```make``` it bold please");
        composer.toggle_format(Format::Monospace);
        assert_eq!(composer.text(), "make it bold please");
    }

    #[test]
    fn formatting_markers_hug_the_non_whitespace_core() {
        // A double-click word selection brings its trailing
        // space; the closing marker must hug the word, or it
        // stands beside whitespace, formats nothing, and
        // sends as a literal asterisk.
        let mut composer = state("make it bold please");
        composer.set_selection(8, 13);
        assert_eq!(composer.selected_text(), "bold ");
        composer.toggle_format(Format::Bold);
        assert_eq!(composer.text(), "make it *bold* please");
        assert_eq!(composer.selected_text(), "bold");
        // Selecting the wrapped word with its edge spaces
        // toggles back off instead of wrapping a second pair.
        composer.set_selection(7, 15);
        assert_eq!(composer.selected_text(), " *bold* ");
        composer.toggle_format(Format::Bold);
        assert_eq!(composer.text(), "make it bold please");

        // Edge whitespace on both sides, newline included,
        // stays outside the markers.
        let mut composer = state("say\n  hi  \nthere");
        composer.set_selection(3, 10);
        assert_eq!(composer.selected_text(), "\n  hi  ");
        composer.toggle_format(Format::Italic);
        assert_eq!(composer.text(), "say\n  _hi_  \nthere");
        assert_eq!(composer.selected_text(), "hi");

        // A whitespace-only selection formats nothing and
        // records no undo step.
        let mut composer = state("a  b");
        composer.set_selection(1, 3);
        composer.toggle_format(Format::Bold);
        assert_eq!(composer.text(), "a  b");
        assert_eq!(composer.selected_text(), "  ");
        assert!(!composer.can_undo());
    }

    #[test]
    fn formatting_unwraps_markers_inside_selection() {
        let mut composer = state("_italic_");
        composer.select_all();
        composer.toggle_format(Format::Italic);
        assert_eq!(composer.text(), "italic");
    }

    #[test]
    fn formatting_empty_selection_inserts_pair() {
        let mut composer = state("say ");
        composer.toggle_format(Format::Strikethrough);
        assert_eq!(composer.text(), "say ~~");
        assert_eq!(composer.cursor(), 5);
        composer.insert_text("no");
        assert_eq!(composer.text(), "say ~no~");

        let mut empty_pair = state("~~");
        empty_pair.set_selection(1, 1);
        empty_pair.toggle_format(Format::Strikethrough);
        assert_eq!(empty_pair.text(), "");
    }

    #[test]
    fn ime_composition_commit_is_one_undo_step() {
        let mut composer = state("kon");
        composer.replace_and_mark(None, "n", None);
        assert!(composer.is_composing());
        assert_eq!(composer.marked_range(), Some(3..4));
        composer.replace_and_mark(None, "ni", None);
        composer.replace_and_mark(None, "に", None);
        assert_eq!(composer.text(), "konに");
        composer.unmark_text();
        assert!(!composer.is_composing());
        assert!(composer.undo());
        assert_eq!(composer.text(), "kon");
        assert!(composer.redo());
        assert_eq!(composer.text(), "konに");
    }

    #[test]
    fn ime_cancel_restores_pre_composition_state() {
        let mut composer = state("hello");
        composer.set_selection(5, 5);
        composer.replace_and_mark(None, "w", None);
        composer.replace_and_mark(None, "wo", None);
        assert_eq!(composer.text(), "hellowo");
        assert!(composer.cancel_marked());
        assert_eq!(composer.text(), "hello");
        assert_eq!(composer.cursor(), 5);
        assert!(!composer.can_undo());
    }

    #[test]
    fn ime_replace_text_commits_marked_range() {
        let mut composer = state("");
        composer.replace_and_mark(None, "か", None);
        composer.replace_text(None, "かん");
        assert_eq!(composer.text(), "かん");
        assert!(!composer.is_composing());
        assert!(composer.undo());
        assert_eq!(composer.text(), "");
    }

    #[test]
    fn ime_selected_range_is_relative_to_new_text() {
        let mut composer = state("ab");
        // UTF-16 facade: select the first unit of the composing text.
        composer.replace_and_mark_text_in_range_utf16(None, "xy", Some(0..1));
        assert_eq!(composer.text(), "abxy");
        assert_eq!(composer.selection(), 2..3);
        assert_eq!(composer.marked_text_range_utf16(), Some(2..4));
    }

    #[test]
    fn utf16_facade_round_trips_surrogate_pairs() {
        // U+1F600 is one grapheme, four bytes, two UTF-16 units.
        let mut composer = state("a\u{1f600}b");
        assert_eq!(composer.text_length_utf16(), 4);
        let selection = composer.selected_text_range_utf16();
        assert_eq!(selection.range, 4..4);
        assert!(!selection.reversed);

        let mut adjusted = None;
        let text = composer.text_for_range_utf16(1..3, &mut adjusted).expect("range inside text");
        assert_eq!(text, "\u{1f600}");
        assert_eq!(adjusted, Some(1..3));

        composer.set_selected_text_range_utf16(1..3);
        assert_eq!(composer.selected_text(), "\u{1f600}");

        composer.replace_text_in_range_utf16(Some(1..3), "ok");
        assert_eq!(composer.text(), "aokb");
    }

    #[test]
    fn utf16_offset_inside_surrogate_pair_snaps_to_char_start() {
        let mut composer = state("a\u{1f600}b");
        composer.set_selected_text_range_utf16(2..2);
        assert_eq!(composer.cursor(), 1);
    }

    #[test]
    fn rtl_and_bidi_detection() {
        assert_eq!(state("hello").base_direction(), TextDirection::Ltr);
        assert_eq!(state("مرحبا").base_direction(), TextDirection::Rtl);
        assert_eq!(state("שלום").base_direction(), TextDirection::Rtl);
        assert_eq!(state("123 !").base_direction(), TextDirection::Neutral);
        // First strong character wins, digits and punctuation are weak.
        assert_eq!(state("123 مرحبا").base_direction(), TextDirection::Rtl);
        assert_eq!(state("hi مرحبا").base_direction(), TextDirection::Ltr);
        assert!(state("hi مرحبا").contains_rtl());
        assert!(!state("hello").contains_rtl());

        let mut mixed = state("hello\nمرحبا بالعالم");
        mixed.move_document_end(false);
        assert_eq!(mixed.cursor_line_direction(), TextDirection::Rtl);
        assert_eq!(mixed.base_direction(), TextDirection::Ltr);
    }

    #[test]
    fn accessibility_label_describes_state() {
        let empty = ComposerState::new();
        assert_eq!(empty.accessibility_label(), "Message composer, empty. Type a message");

        let mut composer = state("hello");
        assert_eq!(composer.accessibility_label(), "Message composer, 5 characters");
        composer.set_selection(0, 5);
        assert_eq!(composer.accessibility_label(), "Message composer, 5 characters, 5 selected");

        let rtl = state("مرحبا");
        assert!(rtl.accessibility_label().ends_with(", right to left"));

        let mut indonesian = ComposerState::new();
        indonesian.set_locale(Locale::Id);
        assert_eq!(
            indonesian.accessibility_label_localized(Locale::Id),
            "Kolom pesan, kosong. Ketik pesan"
        );
        indonesian.set_text("halo");
        assert_eq!(indonesian.accessibility_label_localized(Locale::Id), "Kolom pesan, 4 karakter");
        let info = composer.accessibility();
        assert_eq!(info.value, "hello");
        assert!(!info.hint.is_empty());
    }

    #[test]
    fn grapheme_cap_truncates_on_cluster_boundary() {
        let config = ComposerConfig { max_graphemes: Some(3), ..Default::default() };
        let mut composer = ComposerState::with_config(config);
        composer.insert_text("ab\u{1f600}cd");
        assert_eq!(composer.text(), "ab\u{1f600}");
        assert_eq!(composer.grapheme_count(), 3);
        composer.insert_text("x");
        assert_eq!(composer.text(), "ab\u{1f600}");
    }

    #[test]
    fn take_message_trims_and_resets() {
        let mut composer = state("  hello there \n");
        assert!(composer.can_send());
        assert_eq!(composer.take_message().as_deref(), Some("hello there"));
        assert!(composer.is_empty());
        assert!(!composer.can_undo());

        let mut blank = state("   \n ");
        assert!(!blank.can_send());
        assert_eq!(blank.take_message(), None);
        assert_eq!(blank.text(), "   \n ");
    }

    #[test]
    fn backspace_and_delete_at_edges_are_noops() {
        let mut composer = state("ab");
        composer.set_selection(0, 0);
        assert!(!composer.delete_backward());
        assert!(composer.delete_forward());
        assert_eq!(composer.text(), "b");
        composer.move_document_end(false);
        assert!(!composer.delete_forward());
    }

    #[test]
    fn set_text_discards_history_and_composition() {
        let mut composer = state("draft");
        composer.replace_and_mark(None, "x", None);
        composer.set_text("restored");
        assert_eq!(composer.text(), "restored");
        assert!(!composer.is_composing());
        assert!(!composer.can_undo());
        assert_eq!(composer.cursor(), 8);
    }

    #[test]
    fn emoticons_convert_whole_tokens_only() {
        assert_eq!(replace_emoticons("ok :)"), "ok \u{1f642}");
        assert_eq!(replace_emoticons("ok :)."), "ok \u{1f642}.");
        assert_eq!(replace_emoticons("<3 :-)"), "\u{2764}\u{fe0f} \u{1f642}");
        assert_eq!(replace_emoticons("a:) https://x.y/:)"), "a:) https://x.y/:)");
        let mut composer = state("hi :)");
        assert!(composer.replace_emoticons_in_place());
        assert_eq!(composer.text(), "hi \u{1f642}");
        assert_eq!(composer.cursor(), composer.text().len());
        assert!(!composer.replace_emoticons_in_place());
    }
}

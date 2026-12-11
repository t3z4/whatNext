//! WhatsApp rich text for message bodies and captions.
//!
//! The grammar is WhatsApp's own eight formats, read off the
//! WA Web format mutators (`WAWebBoldFormatRegex` and kin in
//! the local WA Web bundle): `*bold*`, `_italic_`,
//! `~strikethrough~`, triple-backtick monospace (inline, the
//! content may span lines and keeps its newlines),
//! single-backtick inline code, `* ` and `- ` bulleted items,
//! `1. ` numbered items (one or two digits, never zero, the
//! author's own number paints, never a renumbering), and
//! `> ` block quotes. Markers only count at a word boundary:
//! the WA Web format regexes (`WAWebBoldFormatRegex` and kin,
//! read in the local bundle) require the neighbour outside a
//! marker to be a line edge, whitespace, or a punctuation or
//! symbol character, read off the neighbour's Unicode
//! general category, so `a_b_c`, `snake_case`, `2*3*4`, a
//! marker glued to CJK or Arabic letters, and a marker
//! standing after a combining mark or a format character
//! (a virama, a nukta, a variation selector, a soft
//! hyphen) stay literal, while `_` itself is punctuation
//! and bounds an adjacent format. Link starts keep the
//! wider boundary below, so a link glued to CJK or Arabic
//! text still linkifies. An opener never hugs a space,
//! and a closer candidate that runs into a word ends the
//! search instead of pairing with a distant marker, so adjacent
//! formats (`*bold*_italic_`) each paint their own run.
//! Formats nest the way WhatsApp nests them: `*_text_*` is
//! bold and italic at once, a link or mention inside a bold
//! run keeps the bold, and monospace inside a quote or list
//! item stays inside that block. Code and monospace content
//! is literal.
//!
//! Mentions paint only from metadata: the caller hands the
//! exact display ranges the wire's mentioned JIDs resolved
//! to, so a typed lookalike elsewhere in the message stays
//! plain and a display name carrying a marker paints whole.
//! A bare `@word` is plain ink, exactly as WA Web's mention
//! mutator matches only its mentions map. Links follow WA
//! Web's linkify: http(s) and mailto schemes (IP, userinfo
//! and single-label hosts included for explicit schemes),
//! `www.` and bare domains on a real TLD (the full IANA
//! generic list vendored below, assigned country codes,
//! punycode and unicode IDN names), email addresses,
//! and a `+` international number as `tel:`, with trailing
//! sentence punctuation, format markers, quotes and
//! unmatched closing brackets left outside. Bare domains
//! gain `https://`, emails and mailto queries keep their
//! shape, and the shell's external allowlist still decides
//! what may open. Copy paths keep reading the raw body.
//!
//! The parse is linear in the body length with a small
//! constant, because the body is sender-controlled and
//! previews parse on the chat-list path: a link attempt
//! validates its authority before it scans any path, the
//! authority scan itself is capped (a host or address
//! fits in 512 characters with room for userinfo) and a
//! failed scan records the span it proved, walking the
//! run once from the right to find the first later
//! start that could still succeed, so starts inside
//! that span never rescan it (alternating a
//! boundary-script letter with an ASCII letter
//! otherwise starts an authority scan every two
//! characters, segmented into runs of any length
//! included, linear with a freeze-sized constant), a
//! link only starts
//! after whitespace, an opening bracket or quote, a
//! format marker, or a non-ASCII boundary, a marker whose
//! closer search reaches the line end is not searched
//! again in that run, and the bracket trim is one
//! backward pass. The cap's semantic cost stands: an
//! authority past 512 characters does not linkify. Parses are cached per
//! body and mention ranges under an entry and a byte bound
//! with least-recently-used eviction, so a bubble repainting
//! every frame does not reparse and a working set larger
//! than the cache evicts its coldest entries instead of
//! clearing whole.
//!
//! Rendering is one GPUI [`StyledText`] per block (text run,
//! quote, list item) so a quote paints its vertical bar and
//! a list item wraps under its own text, the WA Web anatomy:
//! a 3 px deemphasized bar with the quote text 15 px in and
//! deemphasized, a bullet hanging in a 12 px gutter. A block
//! whose first strong character is right-to-left (the
//! composer's direction rule) puts the bar and gutter on
//! the right, its start side. Inline code wears the WA Web
//! pill ground (the bubble surface overlay, deemphasized
//! ink); GPUI highlights carry no padding or radius, so the
//! pill's 4 px radius and 4/2 px padding do not paint and
//! the ground hugs the glyphs. Triple-backtick monospace
//! has no ground in WA Web, only the mono family. Links are
//! the external-link ink (`tick_read` is that token in both
//! schemes) underlined, as WA Web paints them; mentions
//! take the same ink at the body weight and carry no action.
//! Every block carrying links is a keyboard stop: Tab and
//! the arrow keys move between its links, Enter opens the
//! selected one, and the selection stands across repaints
//! scoped to its message and block, painting a focus wash
//! on the selected link once the keyboard has engaged the
//! block and naming it as the stop's label. A quote card
//! paints its links as plain text in one truncated line
//! from its first block with content (blank and
//! whitespace-only lines and empty list items stand
//! aside, trailing blank lines earn no ellipsis), because
//! the card itself is the tap target and a dead link stop
//! would trap keyboard and assistive users.
//! A link click hit-tests the laid-out block text and
//! reports the link's index in body order; the shell
//! resolves the href from the raw body through
//! [`link_href`], so painted text never reaches the system
//! opener.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    div, prelude::*, px, App, Div, ElementId, FontStyle, FontWeight, HighlightStyle, KeyDownEvent,
    Role, SharedString, Stateful, StrikethroughStyle, StyledText, UnderlineStyle,
};

use crate::composer::TextDirection;
pub(crate) use crate::model::MentionSpan;
use crate::theme::{Color, Theme};

/// One run's style flags. Combinations are the point: bold
/// and italic and a link can stand on one run, so this is a
/// flag set, not an enum. Mono (triple backtick) and code
/// (single backtick) never combine with each other or with a
/// link or mention, because their content is literal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Style(u8);

impl Style {
    pub(crate) const BOLD: Self = Self(1 << 0);
    pub(crate) const ITALIC: Self = Self(1 << 1);
    pub(crate) const STRIKE: Self = Self(1 << 2);
    pub(crate) const MONO: Self = Self(1 << 3);
    pub(crate) const CODE: Self = Self(1 << 4);
    pub(crate) const MENTION: Self = Self(1 << 5);
    pub(crate) const LINK: Self = Self(1 << 6);

    fn has(self, flag: Self) -> bool {
        self.0 & flag.0 != 0
    }

    fn without(self, flag: Self) -> Self {
        Self(self.0 & !flag.0)
    }
}

impl std::ops::BitOr for Style {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// One rendered run: its text (markers already dropped), the
/// style it paints with, and the resolved href when it is a
/// link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Segment {
    pub text: String,
    pub style: Style,
    pub href: Option<String>,
}

impl Segment {
    fn plain(text: String) -> Self {
        Self { text, style: Style::default(), href: None }
    }
}

/// One block of a body. Text blocks join consecutive plain
/// lines with newline runs; a quote and each list item are
/// their own block so the bar and the hanging indent paint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Block {
    Text(Vec<Segment>),
    Quote(Vec<Segment>),
    Item { marker: String, segments: Vec<Segment> },
}

impl Block {
    fn segments(&self) -> &[Segment] {
        match self {
            Self::Text(segments) | Self::Quote(segments) => segments,
            Self::Item { segments, .. } => segments,
        }
    }
}

/// A parsed body: its blocks, and every link href in body
/// order (the index a click reports).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Parsed {
    pub blocks: Vec<Block>,
    pub links: Vec<String>,
}

/// The plain rendered text of a body, markers dropped: what
/// previews, search snippets and accessibility labels read,
/// so no surface announces an asterisk WhatsApp would not
/// paint. List items keep their painted marker; a quote
/// reads as its text.
#[must_use]
pub(crate) fn plain_text(body: &str, spans: &[MentionSpan]) -> String {
    let parsed = parse_cached(body, spans);
    let mut out = String::new();
    for (index, block) in parsed.blocks.iter().enumerate() {
        if index > 0 {
            out.push('\n');
        }
        if let Block::Item { marker, .. } = block {
            out.push_str(marker);
            out.push(' ');
        }
        for segment in block.segments() {
            out.push_str(&segment.text);
        }
    }
    out
}

/// The href of the body's `index`-th link, resolved from
/// the display body with the same mention spans the paint
/// used, so a display name carrying a domain cannot shift
/// the index a click reported. `None` when the body carries
/// no such link; a stale index past the end opens nothing,
/// and an index left standing after an edit resolves
/// against the edited body, as any body-order index must.
#[must_use]
pub(crate) fn link_href(body: &str, spans: &[MentionSpan], index: usize) -> Option<String> {
    parse_cached(body, spans).links.get(index).cloned()
}

type LinkHandler = Rc<dyn Fn(usize, &mut App)>;

struct CacheEntry {
    body: String,
    spans: Vec<MentionSpan>,
    parsed: Rc<Parsed>,
    bytes: usize,
    tick: u64,
}

#[derive(Default)]
struct Cache {
    map: HashMap<u64, CacheEntry>,
    bytes: usize,
    tick: u64,
}

thread_local! {
    /// Parse cache keyed by a hash of body and spans, the
    /// entry verified against both before it is trusted, so
    /// a hash collision reparses instead of painting another
    /// message's runs. Bounded by entries and by bytes;
    /// eviction is least-recently-used, never clear-whole,
    /// so a working set past the cap keeps its hot entries.
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
}

const CACHE_CAP_ENTRIES: usize = 256;
const CACHE_CAP_BYTES: usize = 4 * 1024 * 1024;
/// A single entry past this is parsed but not cached, so
/// one maximal body cannot evict the whole working set.
const CACHE_MAX_ENTRY_BYTES: usize = 256 * 1024;

fn entry_bytes(body: &str, spans: &[MentionSpan], parsed: &Parsed) -> usize {
    let segments: usize = parsed
        .blocks
        .iter()
        .map(|block| {
            block
                .segments()
                .iter()
                .map(|segment| {
                    segment.text.len() + segment.href.as_ref().map_or(0, String::len) + 64
                })
                .sum::<usize>()
                + 64
        })
        .sum();
    body.len() + spans.iter().map(|span| span.text.len() + 32).sum::<usize>() + segments
}

pub(crate) fn parse_cached(body: &str, spans: &[MentionSpan]) -> Rc<Parsed> {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    body.hash(&mut hasher);
    spans.hash(&mut hasher);
    let key = hasher.finish();
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.tick += 1;
        let tick = cache.tick;
        if let Some(entry) = cache.map.get_mut(&key) {
            if entry.body == body && entry.spans == spans {
                entry.tick = tick;
                return Rc::clone(&entry.parsed);
            }
        }
        let parsed = Rc::new(parse_body(body, spans));
        let bytes = entry_bytes(body, spans, &parsed);
        if bytes <= CACHE_MAX_ENTRY_BYTES {
            if let Some(old) = cache.map.remove(&key) {
                cache.bytes -= old.bytes;
            }
            while cache.map.len() >= CACHE_CAP_ENTRIES || cache.bytes + bytes > CACHE_CAP_BYTES {
                let Some(coldest) =
                    cache.map.iter().min_by_key(|(_, entry)| entry.tick).map(|(key, _)| *key)
                else {
                    break;
                };
                if let Some(evicted) = cache.map.remove(&coldest) {
                    cache.bytes -= evicted.bytes;
                }
            }
            cache.bytes += bytes;
            cache.map.insert(
                key,
                CacheEntry {
                    body: body.to_owned(),
                    spans: spans.to_vec(),
                    parsed: Rc::clone(&parsed),
                    bytes,
                    tick,
                },
            );
        }
        parsed
    })
}

/// One atom of a line: a character with its byte offset in
/// the body (what mention ranges key on), or a whole
/// triple-backtick monospace run, whose content may span
/// lines and is literal. Keeping monospace an atom inside
/// its line is what lets a quote or list item hold it and a
/// format wrap it, instead of cutting it out of the block
/// structure first.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Atom {
    Ch(char, usize),
    Mono(String),
}

impl Atom {
    fn ch(&self) -> Option<char> {
        match self {
            Self::Ch(c, _) => Some(*c),
            Self::Mono(_) => None,
        }
    }
}

fn atom_char(atoms: &[Atom], index: usize) -> Option<char> {
    atoms.get(index).and_then(Atom::ch)
}

/// Parses a whole body into blocks, line by line. The
/// mention span map is built once here, not per line, and
/// a span whose range no longer holds its text (a stale
/// span after an edit) is dropped instead of painting
/// whatever now stands there.
#[must_use]
pub(crate) fn parse_body(body: &str, spans: &[MentionSpan]) -> Parsed {
    if body.is_empty() {
        return Parsed::default();
    }
    let span_map: HashMap<usize, &MentionSpan> = spans
        .iter()
        .filter(|span| body.get(span.range.clone()) == Some(span.text.as_str()))
        .map(|span| (span.range.start, span))
        .collect();
    let mut blocks: Vec<Block> = Vec::new();
    for line in tokenize_lines(body) {
        push_line(&mut blocks, &line, &span_map);
    }
    let links = blocks
        .iter()
        .flat_map(|block| block.segments())
        .filter_map(|segment| segment.href.clone())
        .collect();
    Parsed { blocks, links }
}

/// Splits a body into lines of atoms. Monospace runs are
/// cut first, over the whole body, because their content
/// may span lines; a run joins the line it starts on and
/// the text after its closer continues that line. Both
/// scans only move forward, so tokenizing is linear.
fn tokenize_lines(body: &str) -> Vec<Vec<Atom>> {
    let mut lines: Vec<Vec<Atom>> = Vec::new();
    let mut line: Vec<Atom> = Vec::new();
    let mut offset = 0;
    let mut rest = body;
    loop {
        match mono_span(rest) {
            Some((start, content, end)) => {
                push_text_atoms(&mut lines, &mut line, &rest[..start], offset);
                line.push(Atom::Mono(content.replace("\r\n", "\n")));
                offset += end;
                rest = &rest[end..];
            }
            None => {
                push_text_atoms(&mut lines, &mut line, rest, offset);
                break;
            }
        }
    }
    lines.push(line);
    lines
}

fn push_text_atoms(lines: &mut Vec<Vec<Atom>>, line: &mut Vec<Atom>, text: &str, offset: usize) {
    let bytes = text.as_bytes();
    for (index, c) in text.char_indices() {
        if c == '\n' {
            lines.push(std::mem::take(line));
        } else if c == '\r' && bytes.get(index + 1) == Some(&b'\n') {
            // The carriage return of a CRLF pair is line
            // ending, not content.
        } else {
            line.push(Atom::Ch(c, offset + index));
        }
    }
}

/// The first triple-backtick monospace span in `text`, as
/// (opener start, content, end past the closer): the WA Web
/// code-block regex, three backticks, lazy content holding
/// at least one non-space character, three backticks. No
/// boundary or language tag: ```` ```hello``` ```` mid-line
/// is monospace, and a fence with a language word keeps the
/// word as content, the way WhatsApp paints it.
fn mono_span(text: &str) -> Option<(usize, &str, usize)> {
    if let Some(start) = text.find("```") {
        let content_start = start + 3;
        let mut close_search = content_start;
        while let Some(rel) = text[close_search..].find("```") {
            let close = close_search + rel;
            let content = &text[content_start..close];
            if content.chars().any(|c| !c.is_whitespace()) {
                return Some((start, content, close + 3));
            }
            close_search = close + 3;
        }
        return None;
    }
    None
}

/// One line into blocks: a quote or list item stands alone,
/// a text line joins the standing text block with a
/// newline run, and a blank line stands as its own empty
/// text block when it cannot join, so blank lines survive
/// between blocks instead of collapsing.
fn push_line(blocks: &mut Vec<Block>, line: &[Atom], spans: &HashMap<usize, &MentionSpan>) {
    if let Some(content) = quote_content(line) {
        blocks.push(Block::Quote(parse_atoms(content, spans)));
        return;
    }
    if let Some((marker, content)) = list_item(line) {
        blocks.push(Block::Item { marker, segments: parse_atoms(content, spans) });
        return;
    }
    let segments = parse_atoms(line, spans);
    match blocks.last_mut() {
        Some(Block::Text(standing)) => {
            standing.push(Segment::plain("\n".to_owned()));
            standing.extend(segments);
        }
        _ => {
            let segments =
                if segments.is_empty() { vec![Segment::plain(String::new())] } else { segments };
            blocks.push(Block::Text(segments));
        }
    }
}

/// A quote line's content: `> ` at the line's very start
/// with exactly one space, the WA Web quote regex. The
/// content may be a monospace atom standing alone.
fn quote_content(line: &[Atom]) -> Option<&[Atom]> {
    if atom_char(line, 0) == Some('>') && atom_char(line, 1) == Some(' ') {
        let content = &line[2..];
        if atom_char(content, 0) != Some(' ') {
            return Some(content);
        }
    }
    None
}

/// A list item line: `* ` or `- ` for a bullet, one or two
/// digits and `. ` for a numbered item, at the line's very
/// start with exactly one space after the marker, the WA
/// Web item regexes. Zero never starts a numbered item.
/// The painted marker is the bullet glyph or the author's
/// own number; an empty item still stands.
fn list_item(line: &[Atom]) -> Option<(String, &[Atom])> {
    for marker in ['*', '-'] {
        if atom_char(line, 0) == Some(marker) && atom_char(line, 1) == Some(' ') {
            let item = &line[2..];
            if atom_char(item, 0) == Some(' ') {
                return None;
            }
            return Some(("\u{2022}".to_owned(), item));
        }
    }
    let digits = (0..line.len())
        .take_while(|&index| atom_char(line, index).is_some_and(|c| c.is_ascii_digit()))
        .count();
    if (1..=2).contains(&digits)
        && atom_char(line, 0) != Some('0')
        && atom_char(line, digits) == Some('.')
        && atom_char(line, digits + 1) == Some(' ')
    {
        let item = &line[digits + 2..];
        if atom_char(item, 0) != Some(' ') {
            let marker: String = line[..=digits].iter().filter_map(|atom| atom.ch()).collect();
            return Some((marker, item));
        }
    }
    None
}

/// Parses one line's inline formatting with the message's
/// resolved mention spans. Only a span at its exact range
/// paints as a mention; unspanned `@` text is plain.
#[cfg(test)]
#[must_use]
pub(crate) fn parse_inline(text: &str, spans: &[MentionSpan]) -> Vec<Segment> {
    let span_map: HashMap<usize, &MentionSpan> = spans
        .iter()
        .filter(|span| text.get(span.range.clone()) == Some(span.text.as_str()))
        .map(|span| (span.range.start, span))
        .collect();
    let atoms: Vec<Atom> = text.char_indices().map(|(index, c)| Atom::Ch(c, index)).collect();
    parse_atoms(&atoms, &span_map)
}

fn parse_atoms(atoms: &[Atom], spans: &HashMap<usize, &MentionSpan>) -> Vec<Segment> {
    let mut out = Vec::new();
    parse_run(atoms, spans, Style::default(), 0, &mut out);
    out
}

const MAX_DEPTH: usize = 8;

/// Whether a character binds a mention or phone number
/// into a token: ASCII letters, digits and `_`.
fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn is_marker(c: char) -> bool {
    matches!(c, '*' | '_' | '~' | '`')
}

/// Whether a neighbour character bounds a marker: the WA
/// Web format regex class, whitespace, punctuation and
/// symbols (`_` included, it is connector punctuation),
/// read off the character's Unicode general category
/// instead of a hand-kept range list. Letters and digits
/// in any script bind the marker, so a marker glued to
/// CJK or Arabic text stays literal exactly as WA Web
/// paints it, and `*bold*_italic_` stands adjacent
/// because `_` bounds the bold closer. Marks bind too,
/// every one of them: a combining accent, a Devanagari
/// virama or nukta, a Tamil pulli, a variation selector
/// is part of the grapheme it stands in, not
/// punctuation. Format characters (ZWJ, soft hyphen,
/// Mongolian vowel separators) and controls bind the
/// same way, because none of them is whitespace,
/// punctuation or a symbol.
fn boundary_neighbour(c: char) -> bool {
    use unicode_general_category::{get_general_category, GeneralCategory};
    c.is_whitespace()
        || matches!(
            get_general_category(c),
            GeneralCategory::ConnectorPunctuation
                | GeneralCategory::DashPunctuation
                | GeneralCategory::OpenPunctuation
                | GeneralCategory::ClosePunctuation
                | GeneralCategory::InitialPunctuation
                | GeneralCategory::FinalPunctuation
                | GeneralCategory::OtherPunctuation
                | GeneralCategory::MathSymbol
                | GeneralCategory::CurrencySymbol
                | GeneralCategory::ModifierSymbol
                | GeneralCategory::OtherSymbol
        )
}

fn boundary_before_marker(atoms: &[Atom], index: usize) -> bool {
    if index == 0 {
        return true;
    }
    match atoms[index - 1].ch() {
        None => true,
        Some(prev) => boundary_neighbour(prev),
    }
}

fn boundary_after_marker(atoms: &[Atom], index: usize) -> bool {
    match atom_char(atoms, index) {
        None => true,
        Some(next) => boundary_neighbour(next),
    }
}

fn parse_run(
    atoms: &[Atom],
    spans: &HashMap<usize, &MentionSpan>,
    base: Style,
    depth: usize,
    out: &mut Vec<Segment>,
) {
    let mut cur = String::new();
    let mut i = 0;
    // Markers whose closer search already reached the end
    // of this run: no later opener of the same marker in
    // the run can close either, so it is never searched
    // again. This is what keeps a line of unclosed openers
    // linear instead of quadratic.
    let mut dead = [false; 4];
    // Atom index before which a link start is already
    // known to fail: a failed authority scan records
    // the span it proved, so the next start inside
    // that span does not rescan it. Without this,
    // alternating a boundary-script letter with an
    // ASCII letter starts an authority scan every two
    // characters, linear in the body with a
    // freeze-sized constant on the preview path.
    let mut link_dead_until = 0usize;
    while i < atoms.len() {
        if let Atom::Mono(text) = &atoms[i] {
            flush(out, &mut cur, base);
            out.push(Segment { text: text.clone(), style: base | Style::MONO, href: None });
            i += 1;
            continue;
        }
        let c = atoms[i].ch().unwrap_or_default();
        if let Some(next) = try_mention(atoms, spans, i, base, out, &mut cur) {
            i = next;
            continue;
        }
        if let Some(next) = try_link(atoms, i, base, out, &mut cur, &mut link_dead_until) {
            i = next;
            continue;
        }
        let marker = match c {
            '*' => Some((Style::BOLD, 0)),
            '_' => Some((Style::ITALIC, 1)),
            '~' => Some((Style::STRIKE, 2)),
            '`' => Some((Style::CODE, 3)),
            _ => None,
        };
        if let Some((flag, slot)) = marker {
            if depth < MAX_DEPTH
                && !base.has(flag)
                && !dead[slot]
                && boundary_before_marker(atoms, i)
            {
                match closing_marker(atoms, i, c) {
                    Closing::Found(end) => {
                        flush(out, &mut cur, base);
                        let inner = &atoms[i + 1..end];
                        if flag == Style::CODE {
                            out.push(Segment {
                                text: atoms_text(inner),
                                style: base | flag,
                                href: None,
                            });
                        } else {
                            parse_run(inner, spans, base | flag, depth + 1, out);
                        }
                        i = end + 1;
                        continue;
                    }
                    Closing::NoCloser => dead[slot] = true,
                    Closing::Rejected => {}
                }
            }
        }
        cur.push(c);
        i += 1;
    }
    flush(out, &mut cur, base);
}

fn atoms_text(atoms: &[Atom]) -> String {
    let mut text = String::new();
    for atom in atoms {
        match atom {
            Atom::Ch(c, _) => text.push(*c),
            Atom::Mono(content) => text.push_str(content),
        }
    }
    text
}

enum Closing {
    Found(usize),
    /// A closer candidate stands but runs into a word: the
    /// opener is literal and never pairs with a distant
    /// marker past it.
    Rejected,
    /// No closer candidate stands in the rest of the run.
    NoCloser,
}

/// The closing marker for an opener at `open`: the first
/// later marker decides, because WA format content never
/// holds the marker itself, so `*hello *world* again*`
/// bolds only `world` and the first opener stands
/// literal. That candidate closes only when its content
/// is non-empty, hugs no space at either end, and stands
/// on a boundary after it. The opener's own next atom may
/// not be a space or the same marker, so `**` and
/// `* spaced *` stay literal.
fn closing_marker(atoms: &[Atom], open: usize, marker: char) -> Closing {
    match atoms.get(open + 1) {
        None => return Closing::NoCloser,
        Some(Atom::Ch(first, _)) if first.is_whitespace() || *first == marker => {
            return Closing::Rejected;
        }
        _ => {}
    }
    let mut end = open + 2;
    while end < atoms.len() {
        if atom_char(atoms, end) == Some(marker) {
            let prev_hugs_space = matches!(atoms[end - 1].ch(), Some(prev) if prev.is_whitespace());
            return if !prev_hugs_space && boundary_after_marker(atoms, end + 1) {
                Closing::Found(end)
            } else {
                Closing::Rejected
            };
        }
        end += 1;
    }
    Closing::NoCloser
}

fn flush(out: &mut Vec<Segment>, cur: &mut String, base: Style) {
    if !cur.is_empty() {
        out.push(Segment { text: std::mem::take(cur), style: base, href: None });
    }
}

/// A mention at `i`: a resolved span standing at exactly
/// this byte offset, on a boundary before it and not
/// running into a word character after it, so `(@Alex)`
/// paints and a typed lookalike elsewhere does not. The
/// span text paints whole, markers inside a display name
/// included.
fn try_mention(
    atoms: &[Atom],
    spans: &HashMap<usize, &MentionSpan>,
    i: usize,
    base: Style,
    out: &mut Vec<Segment>,
    cur: &mut String,
) -> Option<usize> {
    let Atom::Ch('@', offset) = atoms[i] else { return None };
    let span = spans.get(&offset)?;
    if i > 0 && matches!(atoms[i - 1].ch(), Some(prev) if is_word(prev)) {
        return None;
    }
    let mut index = i;
    for expected in span.text.chars() {
        if atom_char(atoms, index) != Some(expected) {
            return None;
        }
        index += 1;
    }
    if matches!(atom_char(atoms, index), Some(next) if is_word(next)) {
        return None;
    }
    flush(out, cur, base);
    out.push(Segment { text: span.text.clone(), style: base | Style::MENTION, href: None });
    Some(index)
}

/// Scripts with no word spacing, where a glued link still
/// starts: CJK and Arabic blocks. A unicode letter outside
/// them binds a following link start into its word, which
/// is also what keeps repeated link attempts inside one
/// dotted token from rescanning it.
fn boundary_script(c: char) -> bool {
    matches!(c,
        '\u{0600}'..='\u{06ff}'
        | '\u{0750}'..='\u{077f}'
        | '\u{08a0}'..='\u{08ff}'
        | '\u{fb50}'..='\u{fdff}'
        | '\u{fe70}'..='\u{feff}'
        | '\u{3040}'..='\u{30ff}'
        | '\u{3400}'..='\u{4dbf}'
        | '\u{4e00}'..='\u{9fff}'
        | '\u{ac00}'..='\u{d7af}'
        | '\u{f900}'..='\u{faff}')
}

/// A link at `i`, resolved to its href. A link only starts
/// at the line edge, after whitespace, an opening bracket
/// or quote, a format marker, a monospace run, or a
/// boundary-script or non-ASCII punctuation character;
/// never after ASCII punctuation inside a token, which is
/// the shape that made dotted tokens quadratic.
fn try_link(
    atoms: &[Atom],
    i: usize,
    base: Style,
    out: &mut Vec<Segment>,
    cur: &mut String,
    link_dead_until: &mut usize,
) -> Option<usize> {
    let c = atoms[i].ch()?;
    let startable =
        c.is_ascii_alphanumeric() || c == '+' || (c.is_alphabetic() && !boundary_script(c));
    if !startable {
        return None;
    }
    // Inside a span a failed authority scan already
    // proved, this start fails the same way without
    // rescanning (see `record_link_dead_span`). A
    // phone number is the exception: it can end well
    // inside a longer authority run (`+1234567.` glued
    // to a long token), so `+` always gets its attempt.
    if i < *link_dead_until && c != '+' {
        return None;
    }
    if i > 0 {
        match atoms[i - 1].ch() {
            None => {}
            Some(prev)
                if prev.is_whitespace()
                    || matches!(
                        prev,
                        '(' | '[' | '{' | '"' | '\'' | '\u{2018}' | '\u{201c}' | '\u{00ab}'
                    )
                    || is_marker(prev)
                    || boundary_script(prev)
                    || (!prev.is_ascii() && !prev.is_alphanumeric()) => {}
            Some(_) => return None,
        }
    }
    let (len, href) = link_at(atoms, i, link_dead_until)?;
    flush(out, cur, base);
    out.push(Segment {
        text: atoms_text(&atoms[i..i + len]),
        style: base | Style::LINK,
        href: Some(href),
    });
    Some(i + len)
}

/// The link starting at `start` as (painted length in
/// atoms, href), or `None`. The authority is validated
/// before any path is scanned, so a failed attempt costs
/// only its authority segment, and the trailing trim is
/// one backward pass with bracket counts taken once.
fn link_at(atoms: &[Atom], start: usize, link_dead_until: &mut usize) -> Option<(usize, String)> {
    if atom_char(atoms, start) == Some('+') {
        return phone_at(atoms, start);
    }
    // The scheme head compares in place, no allocation:
    // a crafted body starts this attempt every two
    // characters, and a heap string per attempt was part
    // of the freeze constant.
    let head_is = |head: &str| {
        head.chars().enumerate().all(|(index, want)| {
            atom_char(atoms, start + index).is_some_and(|got| got.eq_ignore_ascii_case(&want))
        })
    };
    let (kind, authority_start) = if head_is("https://") {
        (LinkKind::Scheme, start + 8)
    } else if head_is("http://") {
        (LinkKind::Scheme, start + 7)
    } else if head_is("mailto:") {
        (LinkKind::Mailto, start + 7)
    } else {
        (LinkKind::Bare, start)
    };
    // The authority scan is capped (see
    // `MAX_AUTHORITY_CHARS`): without the cap, a link
    // attempt starting after a CJK or Arabic letter
    // (itself an authority character) rescans the
    // whole token at every internal start, which is
    // quadratic on a crafted body like `"漢a@b."`
    // repeated.
    let is_authority_char = |c: char| {
        c.is_alphanumeric()
            || matches!(c, '-' | '.' | '_' | '~' | '%' | '+' | ':' | '@' | '[' | ']')
    };
    let mut authority_end = authority_start;
    while authority_end - authority_start < MAX_AUTHORITY_CHARS {
        match atom_char(atoms, authority_end) {
            Some(c) if is_authority_char(c) => authority_end += 1,
            _ => break,
        }
    }
    if authority_end - authority_start >= MAX_AUTHORITY_CHARS
        && atom_char(atoms, authority_end).is_some_and(is_authority_char)
    {
        // The failed scan walks to the end of its
        // authority run once and records the span it
        // proved, so later starts inside it do not
        // rescan it (see `record_link_dead_span`).
        let mut run_end = authority_end;
        while atom_char(atoms, run_end).is_some_and(is_authority_char) {
            run_end += 1;
        }
        record_link_dead_span(atoms, start, run_end, link_dead_until, true);
        return None;
    }
    let scan_end = authority_end;
    // Sentence punctuation glued to the authority is not
    // part of it: `example.com.` and `example.com:` link
    // the domain and leave the punctuation standing. A
    // dot before a path is the fully qualified host's
    // root dot and stays, so `example.com./path` links
    // whole.
    while authority_end > authority_start
        && matches!(atom_char(atoms, authority_end - 1), Some('.' | '-' | ':' | '~' | '_'))
    {
        if atom_char(atoms, authority_end - 1) == Some('.')
            && matches!(atom_char(atoms, authority_end), Some('/' | '?' | '#'))
        {
            break;
        }
        authority_end -= 1;
    }
    if authority_end == authority_start {
        return None;
    }
    // The authority validates out of a stack buffer, no
    // allocation per attempt: a heap vector per attempt
    // was part of the freeze constant on crafted runs.
    let mut authority_buffer = ['\0'; MAX_AUTHORITY_CHARS];
    for (slot, index) in (authority_start..authority_end).enumerate() {
        authority_buffer[slot] = atom_char(atoms, index).unwrap_or_default();
    }
    let authority = &authority_buffer[..authority_end - authority_start];
    let email = match kind {
        LinkKind::Mailto => valid_email(authority),
        LinkKind::Scheme => valid_authority(authority, true, true),
        LinkKind::Bare if authority.contains(&'@') => valid_email(authority),
        LinkKind::Bare => valid_authority(authority, false, false),
    };
    let is_email = kind == LinkKind::Mailto || (kind == LinkKind::Bare && authority.contains(&'@'));
    if !email {
        // A later start in this run can only succeed
        // on a dot, an `@` or a colon standing in the
        // run (see `record_link_dead_span`); the
        // trimmed tail counts, a scheme head at the
        // run's end carries its colon there. An
        // ordinary word holds none, so its failure
        // records the span without walking it.
        let may_hold_candidate = kind != LinkKind::Bare
            || authority.iter().any(|c| matches!(c, '.' | '@' | ':'))
            || (authority_end..scan_end)
                .any(|index| matches!(atom_char(atoms, index), Some('.' | ':')));
        record_link_dead_span(atoms, start, scan_end, link_dead_until, may_hold_candidate);
        return None;
    }
    // A path, query or fragment may follow a domain; a
    // mailto may carry a query; a bare email stands alone.
    let mut end = authority_end;
    let tail_opens = match kind {
        LinkKind::Scheme | LinkKind::Bare if !is_email => {
            matches!(atom_char(atoms, end), Some('/' | '?' | '#'))
        }
        LinkKind::Mailto => atom_char(atoms, end) == Some('?'),
        _ => false,
    };
    if tail_opens {
        while let Some(c) = atom_char(atoms, end) {
            if c.is_whitespace()
                || c.is_control()
                || matches!(c, '<' | '>' | '"' | '\u{201c}' | '\u{201d}' | '`' | '|')
            {
                break;
            }
            end += 1;
        }
        end = trim_link_tail(atoms, start, authority_end, end);
    }
    let token = atoms_text(&atoms[start..end]);
    let href = match kind {
        LinkKind::Scheme | LinkKind::Mailto => token,
        LinkKind::Bare if is_email => format!("mailto:{token}"),
        LinkKind::Bare => format!("https://{token}"),
    };
    Some((end - start, href))
}

/// The authority scan cap: a host is at most 253
/// characters and an address 254, so 512 leaves room
/// for userinfo and a port while keeping a failed
/// attempt bounded. The semantic cost stands: an
/// authority past 512 characters (userinfo, label and
/// subdomain chains included) does not linkify,
/// however WA would paint it.
const MAX_AUTHORITY_CHARS: usize = 512;

/// Records how far into a failed authority run later
/// link starts are already proved to fail, so
/// `try_link` skips them without rescanning. The cap
/// alone is not enough: alternating a boundary-script
/// letter with an ASCII letter starts a link attempt
/// every two characters, and segmenting that shape
/// into runs of any length (a space every 500
/// characters, or every 48) keeps every attempt
/// scanning its whole suffix, linear in the body with
/// a freeze-sized constant on the preview path. So a
/// failed attempt walks its run once from the right,
/// maintaining exactly whether each suffix authority
/// would validate as a bare domain or an email (the
/// same rules `valid_authority` and `valid_email`
/// apply: labels, TLD or IPv4, one port colon, one
/// `@`, local-part shape), and records the first
/// later start that could still succeed: a scheme
/// head (its authority stands past the slashes, so it
/// always gets its attempt), a `mailto:` whose
/// address validates, or a bare suffix that
/// validates inside the cap. Every start before it
/// fails identically and is skipped; a valid domain,
/// address or scheme standing at the end of a failed
/// run still linkifies, however short the run. Each
/// run is walked once per failure that reaches it,
/// and the walk ends at a start that then succeeds or
/// fails on its own run, so the whole parse stays
/// linear with a small constant. No run length skips
/// the walk: a length threshold is a cliff at exactly
/// that segmentation, where every internal start
/// rescans its suffix (48-character runs measured
/// 22 ms of Arabic and 26 ms of Korean at maximal
/// message size, against 3.5 and 4.3 ms once the
/// walk covered them). The walk allocates nothing:
/// its window fits the authority cap, so it stands on
/// the stack, and a run holding no dot, `@` or colon
/// proves every later start dead at once, since a
/// bare domain needs its dot, an address its `@`, and
/// a scheme or `mailto:` head its colon.
fn record_link_dead_span(
    atoms: &[Atom],
    start: usize,
    scan_end: usize,
    link_dead_until: &mut usize,
    may_hold_candidate: bool,
) {
    if !may_hold_candidate {
        *link_dead_until = (*link_dead_until).max(scan_end);
        return;
    }
    // A bare or `mailto:` candidate can only succeed
    // inside the authority cap, so the suffix walk
    // covers only the run's last cap characters; a
    // scheme head earlier in the run is the one start
    // that can still succeed from further back, and it
    // is scanned for directly.
    let window = scan_end.saturating_sub(MAX_AUTHORITY_CHARS + 8).max(start);
    for pos in start + 1..window {
        let Some(c) = atom_char(atoms, pos) else { continue };
        if !c.eq_ignore_ascii_case(&'h') {
            continue;
        }
        let boundary = match atom_char(atoms, pos - 1) {
            None => true,
            Some(prev) => {
                prev.is_whitespace()
                    || matches!(
                        prev,
                        '(' | '[' | '{' | '"' | '\'' | '\u{2018}' | '\u{201c}' | '\u{00ab}'
                    )
                    || is_marker(prev)
                    || boundary_script(prev)
                    || (!prev.is_ascii() && !prev.is_alphanumeric())
            }
        };
        let head_is = |head: &str| {
            head.chars().enumerate().all(|(index, want)| {
                atom_char(atoms, pos + index).is_some_and(|got| got.eq_ignore_ascii_case(&want))
            })
        };
        if boundary && (head_is("https://") || head_is("http://")) {
            *link_dead_until = (*link_dead_until).max(pos);
            return;
        }
    }
    let mut char_buffer = ['\0'; MAX_AUTHORITY_CHARS + 8];
    for (slot, index) in (window..scan_end).enumerate() {
        char_buffer[slot] = atom_char(atoms, index).unwrap_or_default();
    }
    let chars = &char_buffer[..scan_end - window];
    if !chars.iter().any(|c| matches!(c, '.' | '@' | ':')) {
        *link_dead_until = (*link_dead_until).max(scan_end);
        return;
    }
    // The effective authority end, trailing sentence
    // punctuation trimmed the way `link_at` trims it;
    // every suffix candidate shares this end.
    let mut end = scan_end;
    while end > window && matches!(atom_char(atoms, end - 1), Some('.' | '-' | ':' | '~' | '_')) {
        if atom_char(atoms, end - 1) == Some('.')
            && matches!(atom_char(atoms, end), Some('/' | '?' | '#'))
        {
            break;
        }
        end -= 1;
    }
    let end = end - window;
    if end == 0 {
        *link_dead_until = (*link_dead_until).max(scan_end);
        return;
    }
    // Whether the suffix starting at each position
    // validates as a bare domain or as an email.
    let mut domain_valid = [false; MAX_AUTHORITY_CHARS + 9];
    let mut email_valid = [false; MAX_AUTHORITY_CHARS + 9];
    // Right-to-left state over the suffix. `name_end`
    // is where the host name ends (the port colon, or
    // the authority end, a root dot standing aside);
    // the label counters describe the name labels
    // already walked, the current leftmost label
    // included.
    let last_label_tld = |name_end: usize| {
        if name_end == 0 {
            return false;
        }
        let mut seg_start = name_end;
        while seg_start > 0 && chars[seg_start - 1] != '.' {
            seg_start -= 1;
        }
        is_tld(&chars[seg_start..name_end])
    };
    let mut at_count = 0usize;
    let mut at_pos = 0usize;
    let mut host_valid = false;
    let mut host_has_dot = false;
    let mut local_bad = 0usize;
    let mut local_double_dot = false;
    let mut colon_count = 0usize;
    let mut port_valid = false;
    let mut name_end = if chars[end - 1] == '.' { end - 1 } else { end };
    let mut name_tld = last_label_tld(name_end);
    let mut dots = 0usize;
    let mut suffix_dots = 0usize;
    let mut bad_chars = 0usize;
    let mut completed_empty = false;
    let mut completed_long = false;
    let mut completed_hyphen = false;
    let mut completed_ip_ok = true;
    let mut cur_len = 0usize;
    let mut cur_digit = true;
    let mut cur_value = 0u32;
    let mut cur_place = 1u32;
    let mut cur_last = if name_end > 0 { chars[name_end - 1] } else { '\0' };
    for s in (0..end).rev() {
        let c = chars[s];
        if c == '.' {
            suffix_dots += 1;
        }
        if at_count >= 1 {
            // The local part of the one `@` already
            // walked, growing leftwards.
            if c == '@' {
                at_count += 1;
            } else {
                if !(c.is_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-')) {
                    local_bad += 1;
                }
                if c == '.' && s + 1 < end && chars[s + 1] == '.' {
                    local_double_dot = true;
                }
            }
            email_valid[s] = at_count == 1
                && local_bad == 0
                && !local_double_dot
                && c != '.'
                && chars[at_pos - 1] != '.'
                && host_valid
                && host_has_dot;
            continue;
        }
        if c == '@' {
            at_count = 1;
            at_pos = s;
            host_valid = domain_valid[s + 1];
            host_has_dot = suffix_dots > 0;
            continue;
        }
        if c == ':' {
            colon_count += 1;
            if colon_count == 1 {
                port_valid = valid_port(&chars[s + 1..end]);
                name_end = if s > 0 && chars[s - 1] == '.' { s - 1 } else { s };
                name_tld = last_label_tld(name_end);
                dots = 0;
                bad_chars = 0;
                completed_empty = false;
                completed_long = false;
                completed_hyphen = false;
                completed_ip_ok = true;
                cur_len = 0;
                cur_digit = true;
                cur_value = 0;
                cur_place = 1;
                cur_last = if name_end > 0 { chars[name_end - 1] } else { '\0' };
            }
            continue;
        }
        if colon_count >= 2 || s >= name_end {
            // A second colon stands in the name, or this
            // is the root dot standing aside: no suffix
            // starting here validates, and the label
            // state already describes the name to the
            // left of the port colon.
            continue;
        }
        if c == '.' {
            // The label to the right of this dot stands
            // complete.
            if cur_len == 0 {
                completed_empty = true;
            }
            if cur_len > 63 {
                completed_long = true;
            }
            if cur_len > 0 && (chars[s + 1] == '-' || cur_last == '-') {
                completed_hyphen = true;
            }
            if !(cur_digit
                && cur_len > 0
                && cur_value <= 255
                && !(cur_len > 1 && chars[s + 1] == '0'))
            {
                completed_ip_ok = false;
            }
            dots += 1;
            cur_len = 0;
            cur_digit = true;
            cur_value = 0;
            cur_place = 1;
            cur_last = if s > 0 { chars[s - 1] } else { '\0' };
        } else {
            cur_len += 1;
            if let Some(digit) = c.to_digit(10) {
                cur_value = cur_value.saturating_add(digit * cur_place).min(256);
                cur_place = cur_place.saturating_mul(10);
            } else {
                cur_digit = false;
            }
            if !(c.is_alphanumeric() || c == '-') {
                bad_chars += 1;
            }
        }
        let ip_valid = dots == 3
            && completed_ip_ok
            && cur_digit
            && cur_len > 0
            && cur_value <= 255
            && !(cur_len > 1 && c == '0');
        domain_valid[s] = (colon_count == 0 || port_valid)
            && bad_chars == 0
            && !completed_empty
            && !completed_long
            && !completed_hyphen
            && (1..=63).contains(&cur_len)
            && c != '-'
            && cur_last != '-'
            && (ip_valid || (dots >= 1 && name_tld));
    }
    // The first later start that could still succeed
    // bounds the dead span; starts before it are
    // proved failures. A `+` phone start is exempt in
    // `try_link` itself and needs no bound here.
    for s in 0..end {
        if window + s <= start {
            continue;
        }
        let c = chars[s];
        let startable = c.is_ascii_alphanumeric() || (c.is_alphabetic() && !boundary_script(c));
        if !startable {
            continue;
        }
        let prev =
            if s > 0 { chars[s - 1] } else { atom_char(atoms, window - 1).unwrap_or_default() };
        let boundary = prev.is_whitespace()
            || matches!(prev, '(' | '[' | '{' | '"' | '\'' | '\u{2018}' | '\u{201c}' | '\u{00ab}')
            || is_marker(prev)
            || boundary_script(prev)
            || (!prev.is_ascii() && !prev.is_alphanumeric());
        if !boundary {
            continue;
        }
        let head_is = |head: &str| {
            head.chars().enumerate().all(|(index, want)| {
                atom_char(atoms, window + s + index)
                    .is_some_and(|got| got.eq_ignore_ascii_case(&want))
            })
        };
        if head_is("https://") || head_is("http://") {
            *link_dead_until = (*link_dead_until).max(window + s);
            return;
        }
        // The cap bounds the authority, so a `mailto:`
        // candidate measures from past its head.
        let could_succeed = if head_is("mailto:") {
            s + 7 < end && scan_end - (window + s + 7) <= MAX_AUTHORITY_CHARS && email_valid[s + 7]
        } else {
            scan_end - (window + s) <= MAX_AUTHORITY_CHARS && (domain_valid[s] || email_valid[s])
        };
        if could_succeed {
            *link_dead_until = (*link_dead_until).max(window + s);
            return;
        }
    }
    *link_dead_until = (*link_dead_until).max(scan_end);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LinkKind {
    Scheme,
    Mailto,
    Bare,
}

/// Drops trailing sentence punctuation, format markers and
/// unmatched closing brackets from a link tail in one
/// backward pass, bracket counts taken once over the whole
/// candidate, so alternating punctuation and closers trim
/// in linear time. The authority itself never trims here.
fn trim_link_tail(atoms: &[Atom], start: usize, floor: usize, mut end: usize) -> usize {
    let pairs = [('(', ')'), ('[', ']'), ('{', '}')];
    let mut counts = [(0isize, 0isize); 3];
    for index in start..end {
        if let Some(c) = atom_char(atoms, index) {
            for (slot, &(open, close)) in pairs.iter().enumerate() {
                if c == open {
                    counts[slot].0 += 1;
                } else if c == close {
                    counts[slot].1 += 1;
                }
            }
        }
    }
    while end > floor {
        let last = atom_char(atoms, end - 1).unwrap_or_default();
        if matches!(
            last,
            '.' | ','
                | ';'
                | ':'
                | '!'
                | '?'
                | '\''
                | '"'
                | '\u{2019}'
                | '\u{201d}'
                | '\u{00bb}'
                | '*'
                | '~'
                | '_'
        ) {
            end -= 1;
            continue;
        }
        let Some(slot) = pairs.iter().position(|&(_, close)| close == last) else { break };
        if counts[slot].1 > counts[slot].0 {
            counts[slot].1 -= 1;
            end -= 1;
        } else {
            break;
        }
    }
    end
}

/// An international phone number at `start`: `+`, then 7
/// to 15 digits with single spaces or hyphens between
/// digit groups and one parenthesised group, ending on a
/// digit or its closing parenthesis. The href is `tel:`
/// and the digits alone. The scan stops at the sixteenth
/// digit, so a digit flood costs a bounded look.
fn phone_at(atoms: &[Atom], start: usize) -> Option<(usize, String)> {
    let mut i = start + 1;
    let mut digits = String::new();
    let mut last_end = start + 1;
    let mut open_paren = false;
    let mut closed_paren = false;
    while let Some(c) = atom_char(atoms, i) {
        if c.is_ascii_digit() {
            digits.push(c);
            if digits.len() > 15 {
                return None;
            }
            i += 1;
            last_end = i;
        } else if c == '('
            && !open_paren
            && !closed_paren
            && atom_char(atoms, i + 1).is_some_and(|next| next.is_ascii_digit())
        {
            open_paren = true;
            i += 1;
        } else if c == ')'
            && open_paren
            && atom_char(atoms, i - 1).is_some_and(|prev| prev.is_ascii_digit())
        {
            open_paren = false;
            closed_paren = true;
            i += 1;
            last_end = i;
        } else if (c == ' ' || c == '-')
            && !digits.is_empty()
            && matches!(atom_char(atoms, i + 1), Some(next) if next.is_ascii_digit() || next == '(')
        {
            i += 1;
        } else {
            break;
        }
    }
    if open_paren || !(7..=15).contains(&digits.len()) {
        return None;
    }
    if matches!(atom_char(atoms, last_end), Some(next) if is_word(next)) {
        return None;
    }
    Some((last_end - start, format!("tel:+{digits}")))
}

/// An authority: optional userinfo (explicit schemes
/// only), a host, and an optional port. The host is an
/// IPv4 or bracketed IPv6 literal, a single label for an
/// explicit scheme (`localhost`, an intranet name), or
/// dotted labels ending on a real TLD, unicode labels
/// included so an international domain linkifies as typed.
fn valid_authority(authority: &[char], allow_userinfo: bool, allow_single_label: bool) -> bool {
    let host_port: &[char] = match authority.iter().rposition(|&c| c == '@') {
        Some(at) => {
            if !allow_userinfo {
                return false;
            }
            let userinfo = &authority[..at];
            if userinfo.is_empty()
                || !userinfo.iter().all(|&c| {
                    c.is_alphanumeric()
                        || matches!(
                            c,
                            '-' | '.'
                                | '_'
                                | '~'
                                | '%'
                                | '!'
                                | '$'
                                | '&'
                                | '\''
                                | '('
                                | ')'
                                | '*'
                                | '+'
                                | ','
                                | ';'
                                | '='
                                | ':'
                        )
                })
            {
                return false;
            }
            &authority[at + 1..]
        }
        None => authority,
    };
    if host_port.first() == Some(&'[') {
        let Some(close) = host_port.iter().position(|&c| c == ']') else { return false };
        let inside = &host_port[1..close];
        if !inside.contains(&':')
            || !inside.iter().all(|&c| c.is_ascii_hexdigit() || matches!(c, ':' | '.'))
        {
            return false;
        }
        return valid_port_suffix(&host_port[close + 1..]);
    }
    let (name, port) = match host_port.iter().rposition(|&c| c == ':') {
        Some(colon) => (&host_port[..colon], Some(&host_port[colon + 1..])),
        None => (host_port, None),
    };
    if let Some(port) = port {
        if !valid_port(port) {
            return false;
        }
    }
    if name.contains(&':') || name.contains(&'@') {
        return false;
    }
    // One trailing root dot stands (`example.com.` before
    // a path); the labels are what follows without it.
    let name = if name.last() == Some(&'.') { &name[..name.len() - 1] } else { name };
    let labels: Vec<&[char]> = name.split(|&c| c == '.').collect();
    if labels.len() == 4
        && labels.iter().all(|label| !label.is_empty() && label.iter().all(char::is_ascii_digit))
    {
        return labels.iter().all(|label| {
            (label.len() == 1 || label[0] != '0')
                && label.iter().collect::<String>().parse::<u32>().is_ok_and(|value| value <= 255)
        });
    }
    if labels.len() == 1 {
        return allow_single_label
            && valid_label(labels[0])
            && !labels[0].iter().all(char::is_ascii_digit);
    }
    if !labels.iter().all(|label| valid_label(label)) {
        return false;
    }
    is_tld(labels[labels.len() - 1])
}

fn valid_port_suffix(suffix: &[char]) -> bool {
    suffix.is_empty() || (suffix.first() == Some(&':') && valid_port(&suffix[1..]))
}

/// A port the WA Web way: digits, no leading zero, inside
/// the port range.
fn valid_port(port: &[char]) -> bool {
    !port.is_empty()
        && port.len() <= 5
        && port.iter().all(char::is_ascii_digit)
        && port[0] != '0'
        && port.iter().collect::<String>().parse::<u32>().is_ok_and(|value| value <= 65535)
}

fn valid_label(label: &[char]) -> bool {
    !label.is_empty()
        && label.len() <= 63
        && label.first() != Some(&'-')
        && label.last() != Some(&'-')
        && label.iter().all(|&c| c.is_alphanumeric() || c == '-')
}

fn valid_email(authority: &[char]) -> bool {
    let Some(at) = authority.iter().position(|&c| c == '@') else { return false };
    if authority[at + 1..].contains(&'@') {
        return false;
    }
    let local = &authority[..at];
    let host = &authority[at + 1..];
    !local.is_empty()
        && local.first() != Some(&'.')
        && local.last() != Some(&'.')
        && !local.windows(2).any(|pair| pair == ['.', '.'])
        && local.iter().all(|&c| c.is_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-'))
        && valid_authority(host, false, false)
        && host.contains(&'.')
}

/// Whether a final label is a real TLD: an assigned
/// two-letter country code (a made-up pair like `zz` is
/// not), a punycode label, a unicode IDN TLD, or a
/// generic name from the vendored list below. The label
/// compares in place out of a stack buffer, no
/// allocation per link attempt.
fn is_tld(label: &[char]) -> bool {
    if label.len() == 2 && label.iter().all(char::is_ascii_alphabetic) {
        let code = [label[0].to_ascii_lowercase() as u8, label[1].to_ascii_lowercase() as u8];
        let Ok(code) = std::str::from_utf8(&code) else { return false };
        return tld_list_contains(CC_TLDS, code);
    }
    if label.len() > 4
        && label[..4].iter().zip("xn--".chars()).all(|(got, want)| got.eq_ignore_ascii_case(&want))
    {
        return true;
    }
    if label.iter().any(|c| !c.is_ascii()) {
        return label.len() >= 2 && label.iter().all(|c| c.is_alphabetic());
    }
    if label.len() > 63 || !label.iter().all(char::is_ascii_alphabetic) {
        return false;
    }
    let mut buffer = [0u8; 63];
    for (slot, c) in label.iter().enumerate() {
        buffer[slot] = c.to_ascii_lowercase() as u8;
    }
    let Ok(tld) = std::str::from_utf8(&buffer[..label.len()]) else { return false };
    tld_list_contains(GENERIC_TLDS, tld)
}

/// Binary search over a sorted, space-separated TLD
/// list, so a vendored list of a thousand names costs
/// the same lookup as a dozen and stays one compact
/// string instead of a thousand array entries.
fn tld_list_contains(list: &str, tld: &str) -> bool {
    let bytes = list.as_bytes();
    let (mut lo, mut hi) = (0usize, bytes.len());
    while lo < hi {
        let mid = (lo + hi) / 2;
        let mut start = mid;
        while start > 0 && bytes[start - 1] != b' ' {
            start -= 1;
        }
        let mut end = start;
        while end < bytes.len() && bytes[end] != b' ' {
            end += 1;
        }
        match tld.cmp(&list[start..end]) {
            std::cmp::Ordering::Equal => return true,
            std::cmp::Ordering::Less => hi = start,
            std::cmp::Ordering::Greater => lo = end + 1,
        }
    }
    false
}

const CC_TLDS: &str = "ac ad ae af ag ai al am ao aq ar as at au aw ax az ba bb bd be bf bg bh bi bj bl bm bn bo bq br bs bt bv bw by bz ca cc cd cf cg ch ci ck cl cm cn co cr cu cv cw cx cy cz de dj dk dm do dz ec ee eg eh er es et eu fi fj fk fm fo fr ga gb gd ge gf gg gh gi gl gm gn gp gq gr gs gt gu gw gy hk hm hn hr ht hu id ie il im in io iq ir is it je jm jo jp ke kg kh ki km kn kp kr kw ky kz la lb lc li lk lr ls lt lu lv ly ma mc md me mf mg mh mk ml mm mn mo mp mq mr ms mt mu mv mw mx my mz na nc ne nf ng ni nl no np nr nu nz om pa pe pf pg ph pk pl pm pn pr ps pt pw py qa re ro rs ru rw sa sb sc sd se sg sh si sj sk sl sm sn so sr ss st su sv sx sy sz tc td tf tg th tj tk tl tm tn to tr tt tv tw tz ua ug uk um us uy uz va vc ve vg vi vn vu wf ws ye yt za zm zw";

/// Every generic TLD in the IANA root zone list
/// (`tlds-alpha-by-domain.txt`, version 2026121000,
/// read 11 December 2026), ASCII names only: the
/// two-letter country codes stay in `CC_TLDS` above,
/// unchanged, and punycode IDN names pass by their
/// `xn--` shape instead of standing here. Twelve names
/// the root zone does not delegate stand in the list
/// with the rest, because senders type them as domains
/// and linkify lists in the wild carry them: `betting`,
/// `books`, `gaming`, `home`, `hotel`, `lab`,
/// `library`, `research`, `server`, `singer`,
/// `sports` and `streaming`. Refreshing the list is
/// replacing this string from a newer IANA file and
/// re-adding those twelve; the count and the sorted
/// order are pinned by test.
const GENERIC_TLDS: &str = concat!(
    "aaa aarp abb abbott abbvie abc able abogado abudhabi academy accenture accountant ",
    "accountants aco actor ads adult aeg aero aetna afl africa agakhan agency aig airbus ",
    "airforce airtel akdn alibaba alipay allfinanz allstate ally alsace alstom amazon ",
    "americanexpress americanfamily amex amfam amica amsterdam analytics android anquan anz ",
    "aol apartments app apple aquarelle arab aramco archi army arpa art arte asda asia ",
    "associates athleta attorney auction audi audible audio auspost author auto autos aws axa ",
    "azure baby baidu banamex band bank bar barcelona barclaycard barclays barefoot bargains ",
    "baseball basketball bauhaus bayern bbc bbt bbva bcg bcn beats beauty beer berlin best ",
    "bestbuy bet betting bharti bible bid bike bing bingo bio biz black blackfriday ",
    "blockbuster blog bloomberg blue bms bmw bnpparibas boats boehringer bofa bom bond boo ",
    "book booking books bosch bostik boston bot boutique box bradesco bridgestone broadway ",
    "broker brother brussels build builders business buy buzz bzh cab cafe cal call ",
    "calvinklein cam camera camp canon capetown capital capitalone car caravan cards care ",
    "career careers cars casa case cash casino cat catering catholic cba cbn cbre center ceo ",
    "cern cfa cfd chanel channel charity chase chat cheap chintai christmas chrome church ",
    "cipriani circle cisco citadel citi citic city claims cleaning click clinic clinique ",
    "clothing cloud club clubmed coach codes coffee college cologne com commbank community ",
    "company compare computer comsec condos construction consulting contact contractors ",
    "cooking cool coop corsica country coupon coupons courses cpa credit creditcard ",
    "creditunion cricket crown crs cruise cruises cuisinella cymru cyou dad dance data date ",
    "dating datsun day dclk dds deal dealer deals degree delivery dell deloitte delta ",
    "democrat dental dentist desi design dev dhl diamonds diet digital direct directory ",
    "discount discover dish diy docs doctor dog domains dot download drive dtv dubai dunlop ",
    "dupont durban dvag dvr earth eat eco edeka edu education email emerck energy engineer ",
    "engineering enterprises epson equipment ericsson erni esq estate eurovision eus events ",
    "exchange expert exposed express extraspace fage fail fairwinds faith family fan fans ",
    "farm farmers fashion fast fedex feedback ferrari ferrero fidelity fido film final ",
    "finance financial fire firestone firmdale fish fishing fit fitness flickr flights flir ",
    "florist flowers fly foo food football ford forex forsale forum foundation fox free ",
    "fresenius frl frogans frontier ftr fujitsu fun fund furniture futbol fyi gal gallery ",
    "gallo gallup game games gaming gap garden gay gbiz gdn gea gent genting george ggee gift ",
    "gifts gives giving glass gle global globo gmail gmbh gmo gmx godaddy gold goldpoint golf ",
    "goodyear goog google gop got gov grainger graphics gratis green gripe grocery group ",
    "gucci guge guide guitars guru hair hamburg hangout haus hbo hdfc hdfcbank health ",
    "healthcare help here hermes hiphop hisamitsu hitachi hiv hkt hockey holdings holiday ",
    "home homedepot homegoods homes homesense honda horse hospital host hosting hot hotel ",
    "hotels hotmail house how hsbc hughes hyatt hyundai ibm icbc ice icu ieee ifm ikano ",
    "imamat imdb immo immobilien inc industries infiniti info ing ink institute insurance ",
    "insure int international intuit investments ipiranga irish ismaili ist istanbul itau itv ",
    "jaguar java jcb jeep jetzt jewelry jio jll jmp jnj jobs joburg jot joy jpmorgan jprs ",
    "juegos kaufen kddi kerryhotels kerryproperties kfh kia kids kim kindle kitchen kiwi ",
    "koeln komatsu kosher kpmg kpn krd kred kuokgroup kyoto lab lacaixa lamborghini lamer ",
    "land landrover lanxess lasalle lat latino latrobe law lawyer lds lease leclerc lefrak ",
    "legal lego lexus lgbt library lidl life lifeinsurance lifestyle lighting like lilly ",
    "limited limo lincoln link live living llc llp loan loans locker locus lol london lotte ",
    "lotto love lpl lplfinancial ltd ltda lundbeck luxe luxury madrid maif maison makeup man ",
    "management mango map market marketing markets marriott marshalls mattel mba mckinsey med ",
    "media meet melbourne meme memorial men menu merck merckmsd miami microsoft mil mini mint ",
    "mit mitsubishi mlb mls mma mobi mobile moda moe moi mom monash money monster mormon ",
    "mortgage moscow moto motorcycles mov movie msd mtn mtr museum music nab nagoya name navy ",
    "nba nec net netbank netflix network neustar new news next nextdirect nexus nfl ngo nhk ",
    "nico nike nikon ninja nissan nissay nokia norton now nowruz nowtv nra nrw ntt nyc obi ",
    "observer office okinawa olayan olayangroup ollo omega one ong onl online ooo open oracle ",
    "orange org organic origins osaka otsuka ott ovh page panasonic paris pars partners parts ",
    "party pay pccw pet pfizer pharmacy phd philips phone photo photography photos physio ",
    "pics pictet pictures pid pin ping pink pioneer pizza place play playstation plumbing ",
    "plus pnc pohl poker politie porn post praxi press prime pro prod productions prof ",
    "progressive promo properties property protection pru prudential pub pwc qpon quebec ",
    "quest racing radio read realestate realtor realty recipes red redumbrella rehab reise ",
    "reisen reit reliance ren rent rentals repair report republican research rest restaurant ",
    "review reviews rexroth rich richardli ricoh ril rio rip rocks rodeo rogers room rsvp ",
    "rugby ruhr run rwe ryukyu saarland safe safety sakura sale salon samsclub samsung ",
    "sandvik sandvikcoromant sanofi sap sarl sas save saxo sbi sbs scb schaeffler schmidt ",
    "scholarships school schule schwarz science scot search seat secure security seek select ",
    "sener server services seven sew sex sexy sfr shangrila sharp shell shia shiksha shoes ",
    "shop shopping shouji show silk sina singer singles site ski skin sky skype sling smart ",
    "smile sncf soccer social softbank software sohu solar solutions song sony soy spa space ",
    "sport sports spot srl stada staples star statebank statefarm stc stcgroup stockholm ",
    "storage store stream streaming studio study style sucks supplies supply support surf ",
    "surgery suzuki swatch swiss sydney systems tab taipei talk taobao target tatamotors ",
    "tatar tattoo tax taxi tci tdk team tech technology tel temasek tennis teva thd theater ",
    "theatre tiaa tickets tienda tips tires tirol tjmaxx tjx tkmaxx tmall today tokyo tools ",
    "top toray toshiba total tours town toyota toys trade trading training travel travelers ",
    "travelersinsurance trust trv tube tui tunes tushu tvs ubank ubs unicom university uno ",
    "uol ups vacations vana vanguard vegas ventures verisign versicherung vet viajes video ",
    "vig viking villas vin vip virgin visa vision viva vivo vlaanderen vodka volvo vote ",
    "voting voto voyage wales walmart walter wang wanggou watch watches weather ",
    "weatherchannel web webcam weber website wed wedding weibo weir whoswho wien wiki ",
    "williamhill win windows wine winners wme woodside work works world wow wtc wtf xbox ",
    "xerox xin xxx xyz yachts yahoo yamaxun yandex yodobashi yoga yokohama you youtube yun ",
    "zappos zara zero zip zone zuerich",
);

/// The platform monospace family. GPUI does not resolve the
/// generic `monospace` name, so the run names the family
/// each platform ships; a missing family falls back to the
/// inherited face and the code ground still marks the run.
#[cfg(target_os = "macos")]
const MONO_FAMILY: &str = "Menlo";
#[cfg(target_os = "windows")]
const MONO_FAMILY: &str = "Consolas";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const MONO_FAMILY: &str = "DejaVu Sans Mono";

/// The highlight one run paints with, every flag composed:
/// a bold italic link is bold, italic, inked and underlined
/// at once. Inline code takes the bubble surface overlay
/// ground and deemphasized ink; monospace takes neither.
/// The keyboard-selected link additionally wears the
/// focus wash below.
fn highlight(theme: Theme, style: Style, selected: bool) -> HighlightStyle {
    let colors = theme.colors;
    let mut highlight = HighlightStyle::default();
    if style.has(Style::BOLD) {
        highlight.font_weight = Some(FontWeight::BOLD);
    }
    if style.has(Style::ITALIC) {
        highlight.font_style = Some(FontStyle::Italic);
    }
    if style.has(Style::STRIKE) {
        // The strike wears the run's own ink: link and
        // mention ink, code ink, else the body ink.
        let ink = if style.has(Style::MENTION) || style.has(Style::LINK) {
            colors.tick_read
        } else if style.has(Style::CODE) {
            colors.text_secondary
        } else {
            colors.text_primary
        };
        highlight.strikethrough = Some(StrikethroughStyle {
            thickness: px(1.0),
            color: Some(gpui::rgb_to_hsla(ink.gpui())),
        });
    }
    if style.has(Style::CODE) {
        // The WA Web inline-code pill ground: the bubble
        // surface overlay, a black wash in light and a warm
        // wash in dark, visible on incoming and outgoing
        // bubbles alike. GPUI highlights carry no radius or
        // padding, so the ground hugs the glyphs.
        let ground = if theme.scheme.is_dark() {
            Color::with_alpha(0xc2_bdb8, 38)
        } else {
            Color::with_alpha(0x00_0000, 51)
        };
        highlight.background_color = Some(gpui::rgb_to_hsla(ground.gpui()));
        highlight.color = Some(gpui::rgb_to_hsla(colors.text_secondary.gpui()));
    }
    if style.has(Style::MENTION) || style.has(Style::LINK) {
        highlight.color = Some(gpui::rgb_to_hsla(colors.tick_read.gpui()));
    }
    if style.has(Style::LINK) {
        highlight.underline = Some(UnderlineStyle {
            color: Some(gpui::rgb_to_hsla(colors.tick_read.gpui())),
            thickness: px(1.0),
            wavy: false,
        });
    }
    if selected && style.has(Style::LINK) {
        // The keyboard-selected link paints, not just
        // announces: a focus-ring wash behind the run and
        // a thicker underline, so a sighted keyboard user
        // sees which link Enter opens. Neither shifts
        // layout, and the wash stands over any code
        // ground the run carries.
        let wash = Color::with_alpha(colors.focus_ring.hex, 72);
        highlight.background_color = Some(gpui::rgb_to_hsla(wash.gpui()));
        highlight.underline = Some(UnderlineStyle {
            color: Some(gpui::rgb_to_hsla(colors.focus_ring.gpui())),
            thickness: px(2.0),
            wavy: false,
        });
    }
    highlight
}

/// One styled run as its own element, at a caller's size
/// and leading: the word grain the Meta AI math flow
/// (`crate::latex`) lays out beside formula images, so a
/// word there paints with the same highlights and mono
/// family a block run paints with here. Links in such a
/// run paint their ink but carry no action, the egui math
/// path's own rule.
pub(crate) fn styled_run(theme: Theme, segment: &Segment, size: f32, leading: f32) -> Div {
    let range = 0..segment.text.len();
    let highlights = if segment.style != Style::default() && !range.is_empty() {
        vec![(range.clone(), highlight(theme, segment.style, false))]
    } else {
        Vec::new()
    };
    let mono = if segment.style.has(Style::MONO) || segment.style.has(Style::CODE) {
        vec![(range, SharedString::from(MONO_FAMILY))]
    } else {
        Vec::new()
    };
    div().flex_none().max_w_full().text_size(px(size)).line_height(px(leading)).child(
        StyledText::new(segment.text.clone())
            .with_highlights(highlights)
            .with_font_family_overrides(mono),
    )
}

/// How a rich text surface paints its links: a bubble's
/// links open, a quote card's links are plain text in a
/// single truncated line, because the card itself is the
/// tap target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RichOptions {
    pub interactive_links: bool,
    pub single_line: bool,
}

impl RichOptions {
    pub(crate) const BUBBLE: Self = Self { interactive_links: true, single_line: false };
    pub(crate) const QUOTE: Self = Self { interactive_links: false, single_line: true };
}

/// The rich text element for one body or caption at the
/// bubble body size. A click on a link run stops there and
/// reports the link's body-order index through `on_link`;
/// every other click passes to the bubble. Every block
/// carrying links is a keyboard stop with the link role:
/// Tab, Shift+Tab and the arrow keys move the selection
/// between the block's links (Tab past the last link leaves
/// the block), Enter opens the selected one. No pointer
/// cursor stands over the whole text: GPUI styles the
/// cursor per element, not per run, so a link-only pointer
/// waits on hitbox plumbing.
pub(crate) fn element(
    theme: Theme,
    id: impl Into<ElementId>,
    scope: u64,
    body: &str,
    spans: &[MentionSpan],
    on_link: impl Fn(usize, &mut App) + 'static,
) -> Stateful<Div> {
    element_sized(
        theme,
        id,
        scope,
        body,
        spans,
        theme.type_scale.body,
        theme.type_scale.leading_body,
        RichOptions::BUBBLE,
        on_link,
    )
}

/// Whether a block paints anything worth a line: some
/// run carries a non-whitespace character. An empty
/// list item paints only its bullet and a whitespace
/// text block only spaces, so neither counts as the
/// content a single-line surface previews.
fn block_has_content(block: &Block) -> bool {
    block.segments().iter().any(|segment| segment.text.chars().any(|c| !c.is_whitespace()))
}

/// The first block a single-line surface paints: the
/// first with content, or none when every block is
/// blank, so an all-blank body paints no bullet, no
/// spaces and no ellipsis.
fn first_painted_block(blocks: &[Block]) -> Option<usize> {
    blocks.iter().position(block_has_content)
}

/// The byte range one line of `text` paints: leading
/// blank and whitespace-only lines stand aside (a text
/// block joins its lines, so a body opening on a blank
/// line holds it inside the first block), the line's
/// own leading whitespace stands aside with them, and
/// the line ends at the next newline. The flag says
/// whether content, not just blank lines, stands below
/// the line, so trailing blank lines earn no ellipsis.
fn single_line_range(text: &str) -> (usize, usize, bool) {
    let mut line_start = 0;
    loop {
        let line_end =
            text[line_start..].find('\n').map_or(text.len(), |newline| line_start + newline);
        let line = &text[line_start..line_end];
        if let Some(first) = line.find(|c: char| !c.is_whitespace()) {
            let below = text[line_end..].chars().any(|c| !c.is_whitespace());
            return (line_start + first, line_end, below);
        }
        if line_end == text.len() {
            return (text.len(), text.len(), false);
        }
        line_start = line_end + 1;
    }
}

/// [`element`] at a caller's size, leading and link
/// behaviour, for the quote card's caption-sized preview.
#[allow(clippy::too_many_arguments)]
pub(crate) fn element_sized(
    theme: Theme,
    id: impl Into<ElementId>,
    scope: u64,
    body: &str,
    spans: &[MentionSpan],
    size: f32,
    leading: f32,
    options: RichOptions,
    on_link: impl Fn(usize, &mut App) + 'static,
) -> Stateful<Div> {
    let parsed = parse_cached(body, spans);
    let on_link: LinkHandler = Rc::new(on_link);
    let mut link_index = 0usize;
    let mut root = div().id(id).flex().flex_col();
    // A single-line surface paints the first block that
    // carries anything, so a body opening on a blank
    // line, a whitespace-only line or an empty list item
    // previews its text instead of spaces, a lone bullet
    // or a lone ellipsis, and the ellipsis stands only
    // when content follows it. An all-blank body paints
    // no block at all.
    let (first_block, block_count) = if options.single_line {
        match first_painted_block(&parsed.blocks) {
            Some(first) => (first, 1),
            None => (parsed.blocks.len(), 0),
        }
    } else {
        (0, parsed.blocks.len())
    };
    for (block_index, block) in parsed.blocks.iter().enumerate() {
        let links_in_block =
            block.segments().iter().filter(|segment| segment.href.is_some()).count();
        if block_index < first_block || block_index >= first_block + block_count {
            link_index += links_in_block;
            continue;
        }
        let clipped =
            options.single_line && parsed.blocks[first_block + 1..].iter().any(block_has_content);
        let paint =
            BlockPaint { theme, size, leading, scope, first_link: link_index, options, clipped };
        let (child, links_here) = block_element(paint, block_index, block, Rc::clone(&on_link));
        link_index += links_here;
        root = root.child(child);
    }
    if parsed.blocks.is_empty() || block_count == 0 {
        root = root.child(
            div().text_size(px(size)).line_height(px(leading)).child(SharedString::from("")),
        );
    }
    root
}

/// One block's keyboard link selection. The scope is
/// the message the block belongs to, handed in by the
/// caller, so an identical-text block in another
/// message never reads this selection; block index and
/// first link index place it inside that message, and
/// the text verifies the entry still describes the
/// block it paints (an edit drops it back to the first
/// link). `engaged` stands once the keyboard has moved
/// the selection in this block: only then does the
/// selection paint, so a bubble at rest carries no
/// wash on its first link.
struct LinkSelection {
    scope: u64,
    block: usize,
    first_link: usize,
    text: String,
    selected: usize,
    engaged: bool,
}

thread_local! {
    /// Keyboard link selection per painted block. The
    /// element tree is rebuilt every render, so selection
    /// held in a render closure would reset to the first
    /// link whenever the app repainted between Tab and
    /// Enter. Bounded: the oldest entries fall out past
    /// the cap.
    static LINK_SELECTION: RefCell<Vec<LinkSelection>> = const { RefCell::new(Vec::new()) };
}

fn link_selection(scope: u64, block: usize, first_link: usize, text: &str) -> (usize, bool) {
    LINK_SELECTION.with(|store| {
        store
            .borrow()
            .iter()
            .find(|entry| {
                entry.scope == scope
                    && entry.block == block
                    && entry.first_link == first_link
                    && entry.text == text
            })
            .map_or((0, false), |entry| (entry.selected, entry.engaged))
    })
}

fn set_link_selection(
    scope: u64,
    block: usize,
    first_link: usize,
    text: &str,
    selected: usize,
    engaged: bool,
) {
    LINK_SELECTION.with(|store| {
        let mut store = store.borrow_mut();
        store.retain(|entry| {
            !(entry.scope == scope
                && entry.block == block
                && entry.first_link == first_link
                && entry.text == text)
        });
        store.push(LinkSelection {
            scope,
            block,
            first_link,
            text: text.to_owned(),
            selected,
            engaged,
        });
        if store.len() > 32 {
            let excess = store.len() - 32;
            store.drain(..excess);
        }
    });
}

/// How one block paints: the theme and type size it
/// inherits, where its links sit in body order, and the
/// surface's link behaviour.
struct BlockPaint {
    theme: Theme,
    size: f32,
    leading: f32,
    /// The message this block belongs to, the keyboard
    /// link selection's scope.
    scope: u64,
    first_link: usize,
    options: RichOptions,
    /// More blocks stand below a single-line surface, so
    /// the painted line carries an ellipsis.
    clipped: bool,
}

/// One block's element and how many links it carries.
fn block_element(
    paint: BlockPaint,
    block_index: usize,
    block: &Block,
    on_link: LinkHandler,
) -> (Stateful<Div>, usize) {
    let BlockPaint { theme, size, leading, scope, first_link, options, clipped } = paint;
    let segments = block.segments();
    let mut text = String::new();
    for segment in segments {
        text.push_str(&segment.text);
    }
    // The keyboard selection paints on its link run once
    // the keyboard has engaged this block, so the wash
    // and the aria label name the same link.
    let link_count = segments.iter().filter(|segment| segment.href.is_some()).count();
    let (stored_selected, engaged) = link_selection(scope, block_index, first_link, &text);
    let selected_link = if options.interactive_links && engaged && link_count > 0 {
        Some(stored_selected.min(link_count - 1))
    } else {
        None
    };
    let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    let mut mono_ranges: Vec<(Range<usize>, SharedString)> = Vec::new();
    let mut link_ranges: Vec<Range<usize>> = Vec::new();
    let mut link_labels: Vec<&str> = Vec::new();
    let mut offset = 0usize;
    let mut link_ordinal = 0usize;
    for segment in segments {
        let range = offset..offset + segment.text.len();
        offset = range.end;
        let style = if options.interactive_links {
            segment.style
        } else {
            segment.style.without(Style::LINK)
        };
        let selected = segment.href.is_some() && selected_link == Some(link_ordinal);
        if style != Style::default() && !range.is_empty() {
            highlights.push((range.clone(), highlight(theme, style, selected)));
            if style.has(Style::MONO) || style.has(Style::CODE) {
                mono_ranges.push((range.clone(), SharedString::from(MONO_FAMILY)));
            }
        }
        if segment.href.is_some() {
            link_ranges.push(range);
            link_labels.push(&segment.text);
            link_ordinal += 1;
        }
    }
    if options.single_line {
        // One line means one line: leading blank and
        // whitespace-only lines stand aside, the line
        // cuts at the next newline (a joined text block
        // or a multiline monospace run), and a single
        // ellipsis carries whatever content stood below
        // instead of appending past it; trailing blank
        // lines carry nothing and earn no ellipsis.
        let (start, end, cut) = single_line_range(&text);
        if start > 0 || end < text.len() {
            text = text[start..end].to_owned();
            let shift = |range: &mut Range<usize>| {
                range.start = range.start.saturating_sub(start).min(end - start);
                range.end = range.end.saturating_sub(start).min(end - start);
                range.start < range.end
            };
            highlights.retain_mut(|(range, _)| shift(range));
            mono_ranges.retain_mut(|(range, _)| shift(range));
            let mut kept_ranges = Vec::new();
            let mut kept_labels = Vec::new();
            for (mut range, label) in link_ranges.into_iter().zip(link_labels) {
                if shift(&mut range) {
                    kept_ranges.push(range);
                    kept_labels.push(label);
                }
            }
            link_ranges = kept_ranges;
            link_labels = kept_labels;
        }
        if clipped || cut {
            text.push('\u{2026}');
        }
    }
    let links_here = if options.interactive_links { link_ranges.len() } else { 0 };
    let rtl = crate::composer::first_strong_direction(&text) == TextDirection::Rtl;
    let styled = StyledText::new(text.clone())
        .with_highlights(highlights)
        .with_font_family_overrides(mono_ranges);
    let layout = styled.layout().clone();
    let mut body_div = div()
        .id(("rich-body", block_index))
        .flex_1()
        .min_w(px(0.0))
        .text_size(px(size))
        .line_height(px(leading))
        .when(rtl, |body| body.text_right())
        .when(options.single_line, |body| body.truncate())
        .when(text.is_empty(), |body| body.min_h(px(leading)))
        .child(styled);
    if links_here > 0 {
        let click_link = Rc::clone(&on_link);
        let click_ranges = link_ranges.clone();
        body_div = body_div.on_click(move |event, _window, app| {
            // Only a point on a character counts: beside or
            // below the text the layout reports the closest
            // index as an error, and that click belongs to
            // the bubble, not to a link it merely nears.
            let Ok(index) = layout.index_for_position(event.position()) else { return };
            if let Some(link) = click_ranges.iter().position(|range| range.contains(&index)) {
                app.stop_propagation();
                click_link(first_link + link, app);
            }
        });
        let key_link = Rc::clone(&on_link);
        let selected = stored_selected.min(links_here - 1);
        let aria_label = link_labels.get(selected).copied().unwrap_or_default().to_owned();
        body_div = body_div.role(Role::Link).aria_label(aria_label).tab_index(0).on_key_down(
            move |event: &KeyDownEvent, window, app| {
                let key = event.keystroke.key.as_str();
                let shift = event.keystroke.modifiers.shift;
                let current =
                    link_selection(scope, block_index, first_link, &text).0.min(links_here - 1);
                match key {
                    "enter" => {
                        app.stop_propagation();
                        key_link(first_link + current, app);
                    }
                    "tab" if !shift => {
                        if current + 1 < links_here {
                            set_link_selection(
                                scope,
                                block_index,
                                first_link,
                                &text,
                                current + 1,
                                true,
                            );
                            app.stop_propagation();
                            window.refresh();
                        } else {
                            // Tab past the last link leaves
                            // the block for the next stop, and
                            // the painted selection stands
                            // down with it.
                            set_link_selection(scope, block_index, first_link, &text, 0, false);
                        }
                    }
                    "tab" | "left" => {
                        if key == "left" && current == 0 {
                            // The arrow engages the
                            // selection where it stands, so
                            // the wash paints the first link
                            // instead of leaving Enter's
                            // target unshown.
                            set_link_selection(scope, block_index, first_link, &text, 0, true);
                            app.stop_propagation();
                            window.refresh();
                        } else if current > 0 {
                            set_link_selection(
                                scope,
                                block_index,
                                first_link,
                                &text,
                                current - 1,
                                true,
                            );
                            app.stop_propagation();
                            window.refresh();
                        } else if key == "tab" {
                            // Shift+Tab before the first link
                            // leaves the block the other way.
                            set_link_selection(scope, block_index, first_link, &text, 0, false);
                        }
                    }
                    "right" => {
                        if current + 1 >= links_here {
                            set_link_selection(
                                scope,
                                block_index,
                                first_link,
                                &text,
                                current,
                                true,
                            );
                            window.refresh();
                        } else if current + 1 < links_here {
                            set_link_selection(
                                scope,
                                block_index,
                                first_link,
                                &text,
                                current + 1,
                                true,
                            );
                            window.refresh();
                        }
                        app.stop_propagation();
                    }
                    _ => {}
                }
            },
        );
    }
    let element = match block {
        Block::Text(_) => body_div,
        Block::Quote(_) => {
            let bar = div()
                .w(px(3.0))
                .flex_none()
                .rounded(px(1.0))
                .bg(theme.colors.text_secondary.gpui());
            let body = body_div
                .when(!rtl, |body| body.pl(px(12.0)))
                .when(rtl, |body| body.pr(px(12.0)))
                .text_color(theme.colors.text_secondary.gpui());
            let row = div().id(("rich-quote", block_index)).flex().my(px(2.0));
            if rtl {
                row.child(body).child(bar)
            } else {
                row.child(bar).child(body)
            }
        }
        Block::Item { marker, .. } => {
            // The hanging gutter: a bullet hangs in WA Web's
            // 12 px, a number in its own width plus the gap,
            // and wrapped lines align under the item text.
            // A right-to-left item hangs its marker on the
            // right, its start side.
            let gutter = if marker == "\u{2022}" { 12.0 } else { 12.0 + 8.0 * marker.len() as f32 };
            let marker_div = div()
                .w(px(gutter))
                .flex_none()
                .text_size(px(size))
                .line_height(px(leading))
                .when(rtl, |marker| marker.text_right())
                .child(SharedString::from(marker.clone()));
            let row = div().id(("rich-item", block_index)).flex();
            if rtl {
                row.child(body_div).child(marker_div)
            } else {
                row.child(marker_div).child(body_div)
            }
        }
    };
    (element, links_here)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn styled(body: &str) -> Vec<(String, Style)> {
        parse_body(body, &[])
            .blocks
            .iter()
            .flat_map(|block| block.segments())
            .filter(|segment| segment.style != Style::default())
            .map(|segment| (segment.text.clone(), segment.style))
            .collect()
    }

    fn links(body: &str) -> Vec<String> {
        parse_body(body, &[]).links
    }

    fn span(body: &str, text: &str) -> MentionSpan {
        let start = body.find(text).expect("span text stands in body");
        MentionSpan::new(text.to_owned(), start..start + text.len())
    }

    #[test]
    fn parses_whatsapp_markers() {
        let parts = parse_inline("hello *world* and _italic_ ~strike~ `code` plain", &[]);
        let texts: Vec<&str> = parts.iter().map(|part| part.text.as_str()).collect();
        assert_eq!(
            texts,
            vec!["hello ", "world", " and ", "italic", " ", "strike", " ", "code", " plain"]
        );
        assert!(parts[1].style.has(Style::BOLD));
        assert!(parts[3].style.has(Style::ITALIC));
        assert!(parts[5].style.has(Style::STRIKE));
        assert!(parts[7].style.has(Style::CODE));
    }

    #[test]
    fn monospace_is_inline_triple_backtick_not_a_fence() {
        assert_eq!(styled("```hello```"), vec![("hello".to_owned(), Style::MONO)]);
        assert_eq!(plain_text("say ```hello``` ok", &[]), "say hello ok");
        // A language word is content, not a tag WhatsApp eats.
        assert_eq!(plain_text("```rust\nlet x = 1;\n```", &[]), "rust\nlet x = 1;\n");
        // Content keeps its lines and its markers literal.
        let parsed = parse_body("```\nlet x = -1; // *not bold*\n```\ndone", &[]);
        assert_eq!(
            plain_text("```\nlet x = -1; // *not bold*\n```\ndone", &[]),
            "\nlet x = -1; // *not bold*\n\ndone"
        );
        assert!(parsed.blocks.iter().flat_map(|b| b.segments()).any(|s| s.style.has(Style::MONO)));
        // Empty or space-only triple backticks stay literal.
        assert_eq!(plain_text("``````", &[]), "``````");
        assert_eq!(plain_text("``` ```", &[]), "``` ```");
        // An unclosed opener stays literal, text intact.
        assert_eq!(plain_text("```hello", &[]), "```hello");
    }

    #[test]
    fn monospace_joins_quote_and_list_blocks_without_blank_lines() {
        // No blank line where a monospace line follows a
        // quote or an item.
        assert_eq!(plain_text("> q\n```x```\nafter", &[]), "q\nx\nafter");
        assert_eq!(plain_text("- item\n```x```", &[]), "\u{2022} item\nx");
        // Monospace as the quote or item content stands
        // inside that block, no empty block before it.
        let parsed = parse_body("> ```x```", &[]);
        assert_eq!(parsed.blocks.len(), 1);
        assert!(matches!(parsed.blocks[0], Block::Quote(_)));
        assert_eq!(plain_text("> ```x```", &[]), "x");
        let parsed = parse_body("- ```x``` tail", &[]);
        assert_eq!(parsed.blocks.len(), 1);
        assert!(matches!(parsed.blocks[0], Block::Item { .. }));
        assert_eq!(plain_text("- ```x``` tail", &[]), "\u{2022} x tail");
        assert_eq!(plain_text("1. ```x```", &[]), "1. x");
        // A format wraps monospace.
        assert_eq!(styled("*```x```*"), vec![("x".to_owned(), Style::BOLD | Style::MONO)]);
        assert_eq!(plain_text("*```x```*", &[]), "x");
        // Blank lines between blocks survive.
        assert_eq!(plain_text("> q\n\nafter", &[]), "q\n\nafter");
        assert_eq!(plain_text("a\n\nb", &[]), "a\n\nb");
    }

    #[test]
    fn block_quote_lines_carry_the_bar_block() {
        let parsed = parse_body("before\n> quoted *bold*\n> second\nafter", &[]);
        assert!(matches!(parsed.blocks[1], Block::Quote(_)));
        assert!(matches!(parsed.blocks[2], Block::Quote(_)));
        assert_eq!(plain_text("before\n> quoted *bold*\nafter", &[]), "before\nquoted bold\nafter");
        // Exactly one space: no space or two spaces is text.
        assert!(matches!(parse_body(">tight", &[]).blocks[0], Block::Text(_)));
        assert!(matches!(parse_body(">  wide", &[]).blocks[0], Block::Text(_)));
    }

    #[test]
    fn formats_nest_and_combine() {
        assert_eq!(styled("*_both_*"), vec![("both".to_owned(), Style::BOLD | Style::ITALIC)]);
        assert_eq!(
            styled("*a _b_ c*"),
            vec![
                ("a ".to_owned(), Style::BOLD),
                ("b".to_owned(), Style::BOLD | Style::ITALIC),
                (" c".to_owned(), Style::BOLD),
            ]
        );
        // A link inside bold keeps both; a marker inside a
        // link stays part of the URL.
        let parts = parse_inline("*https://example.com*", &[]);
        assert!(parts.iter().any(|p| p.style.has(Style::BOLD) && p.style.has(Style::LINK)));
        assert_eq!(links("see https://example.com/a*b"), vec!["https://example.com/a*b"]);
        // Code content never nests.
        assert_eq!(styled("`*not bold*`"), vec![("*not bold*".to_owned(), Style::CODE)]);
    }

    #[test]
    fn adjacent_formats_do_not_swallow_the_sentence() {
        assert_eq!(
            styled("*bold*_italic_ and _italic_*bold*"),
            vec![
                ("bold".to_owned(), Style::BOLD),
                ("italic".to_owned(), Style::ITALIC),
                ("italic".to_owned(), Style::ITALIC),
                ("bold".to_owned(), Style::BOLD),
            ]
        );
        assert_eq!(
            plain_text("*bold*_italic_ and _italic_*bold*", &[]),
            "bolditalic and italicbold"
        );
        assert_eq!(
            styled("*a*~b~`c`"),
            vec![
                ("a".to_owned(), Style::BOLD),
                ("b".to_owned(), Style::STRIKE),
                ("c".to_owned(), Style::CODE),
            ]
        );
        // A closer running into a word ends the search: the
        // opener never pairs with a distant marker.
        assert!(styled("*a*b*").is_empty());
        assert_eq!(plain_text("*a*b* and *c*", &[]), "*a*b* and c");
        assert!(styled("say *bold*more* here").is_empty());
    }

    #[test]
    fn intra_word_markers_stay_literal() {
        for body in ["a_b_c", "snake_case_name", "2*3*4", "a~b~c", "x`y`z"] {
            assert!(styled(body).is_empty(), "no styled run in {body:?}: {:?}", styled(body));
            assert_eq!(plain_text(body, &[]), body);
        }
        // Punctuation boundaries still format.
        assert_eq!(styled("(*bold*)!"), vec![("bold".to_owned(), Style::BOLD)]);
        assert_eq!(styled("say *bold*, ok"), vec![("bold".to_owned(), Style::BOLD)]);
    }

    #[test]
    fn cjk_and_arabic_boundaries_follow_the_wa_regex_class() {
        // The WA Web format regex neighbour class is
        // whitespace, punctuation and symbols: a marker
        // glued to CJK or Arabic letters stays literal,
        // the same marker standing free formats.
        let cjk = "\u{4e2d}\u{6587}";
        assert!(styled(&format!("{cjk}*bold*{cjk}")).is_empty());
        assert_eq!(styled(&format!("{cjk} *bold* {cjk}")), vec![("bold".to_owned(), Style::BOLD)]);
        let arabic = "\u{645}\u{631}\u{62d}\u{628}\u{627}";
        assert!(styled(&format!("{arabic}*bold*{arabic}")).is_empty());
        assert_eq!(styled(&format!("{arabic} *bold*")), vec![("bold".to_owned(), Style::BOLD)]);
        // Link starts keep the wider boundary: a link
        // glued to CJK or Arabic text linkifies.
        assert_eq!(links("\u{8bf7}\u{770b}example.com"), vec!["https://example.com"]);
        assert_eq!(links(&format!("{arabic}example.com")), vec!["https://example.com"]);
        // ASCII words still bind.
        assert!(styled("word*bold*word").is_empty());
    }

    #[test]
    fn unclosed_or_empty_markers_stay_literal() {
        for body in ["2 * 3 = 6 and *not closed", "a ** b", "_x", "`code"] {
            assert!(styled(body).is_empty(), "no styled run in {body:?}");
            assert_eq!(plain_text(body, &[]), body);
        }
    }

    #[test]
    fn lists_follow_whatsapp_markers() {
        let parsed =
            parse_body("* star\n- dash\n1. one\n12. twelve\n123. no\n0. zero\n00. zero", &[]);
        let markers: Vec<&str> = parsed
            .blocks
            .iter()
            .filter_map(|block| match block {
                Block::Item { marker, .. } => Some(marker.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(markers, vec!["\u{2022}", "\u{2022}", "1.", "12."]);
        assert_eq!(plain_text("0. zero", &[]), "0. zero");
        assert_eq!(plain_text("* milk\n- bread", &[]), "\u{2022} milk\n\u{2022} bread");
        // The bullet glyph is painted, never typed syntax.
        assert!(matches!(parse_body("\u{2022} bread", &[]).blocks[0], Block::Text(_)));
        // Indented or double-spaced items are text, and an
        // empty item stands as a bullet with no text.
        assert!(matches!(parse_body("  - milk", &[]).blocks[0], Block::Text(_)));
        assert!(matches!(parse_body("-  milk", &[]).blocks[0], Block::Text(_)));
        assert!(matches!(parse_body("- ", &[]).blocks[0], Block::Item { .. }));
        // Inline formatting and links live inside items.
        let parsed = parse_body("- *fresh* https://example.com", &[]);
        assert!(parsed.blocks[0].segments().iter().any(|s| s.style.has(Style::BOLD)));
        assert_eq!(parsed.links, vec!["https://example.com"]);
    }

    #[test]
    fn mentions_paint_only_at_their_exact_range() {
        // No spans: every @word is plain ink.
        assert!(styled("hi @alex and @+6283333333333").is_empty());
        let body = "(@Alex Example) and @+6283333333333, not @alex";
        let spans = vec![span(body, "@Alex Example"), span(body, "@+6283333333333")];
        let parts = parse_inline(body, &spans);
        let mentions: Vec<&str> =
            parts.iter().filter(|p| p.style.has(Style::MENTION)).map(|p| p.text.as_str()).collect();
        assert_eq!(mentions, vec!["@Alex Example", "@+6283333333333"]);
        // A typed lookalike elsewhere does not paint; only
        // the recorded occurrence does.
        let body = "@Alex Example typed, @Alex Example tagged";
        let start = body.rfind("@Alex Example").expect("second occurrence");
        let spans = vec![MentionSpan::new(
            "@Alex Example".to_owned(),
            start..start + "@Alex Example".len(),
        )];
        let parts = parse_inline(body, &spans);
        let mentions: Vec<&str> =
            parts.iter().filter(|p| p.style.has(Style::MENTION)).map(|p| p.text.as_str()).collect();
        assert_eq!(mentions, vec!["@Alex Example"]);
        assert_eq!(parts[0].text, "@Alex Example typed, ");
        // A display name carrying a marker paints whole,
        // asterisks inside the mention run.
        let body = "hi @Al*ex Example ok";
        let spans = vec![span(body, "@Al*ex Example")];
        let parts = parse_inline(body, &spans);
        assert!(parts.iter().any(|p| p.style.has(Style::MENTION) && p.text == "@Al*ex Example"));
        // A stale span whose range no longer holds its text
        // paints nothing.
        let spans = vec![MentionSpan::new("@Alex Example".to_owned(), 0..13)];
        assert!(parse_inline("hello world ok", &spans)
            .iter()
            .all(|p| !p.style.has(Style::MENTION)));
        // A mention inside bold keeps the bold.
        let body = "*@Alex Example*";
        let spans = vec![span(body, "@Alex Example")];
        let parts = parse_body(body, &spans);
        assert!(parts.blocks[0]
            .segments()
            .iter()
            .any(|p| p.style.has(Style::MENTION) && p.style.has(Style::BOLD)));
    }

    #[test]
    fn linkify_matches_whatsapp_forms() {
        assert_eq!(links("see www.example.com/x."), vec!["https://www.example.com/x"]);
        assert_eq!(links("see example.com, ok"), vec!["https://example.com"]);
        assert_eq!(links("mail alex@example.co.id!"), vec!["mailto:alex@example.co.id"]);
        assert_eq!(links("call +62 851-9651-9731 ok"), vec!["tel:+6285196519731"]);
        assert_eq!(links("call +1 (415) 555-0132 ok"), vec!["tel:+14155550132"]);
        assert_eq!(links("go https://example.com/a_(b))"), vec!["https://example.com/a_(b)"]);
        // Trailing quotes, brackets and format markers stay
        // outside.
        assert_eq!(links("she said \"https://example.com/x\""), vec!["https://example.com/x"]);
        assert_eq!(links("see 'example.com/x'"), vec!["https://example.com/x"]);
        assert_eq!(links("see example.com* ok"), vec!["https://example.com"]);
        assert_eq!(links("see example.com~ ok"), vec!["https://example.com"]);
        assert_eq!(links("(example.com)"), vec!["https://example.com"]);
        // No TLD, no link; a filename is not a domain.
        assert!(links("visit example today").is_empty());
        assert!(links("open report.pdf now").is_empty());
        assert!(links("version 1.2.3 out").is_empty());
        assert!(links("https://").is_empty());
        // A link in a quote or list resolves by body index.
        assert_eq!(
            links("> example.com\n- www.example.org"),
            vec!["https://example.com", "https://www.example.org"]
        );
        assert_eq!(link_href("a example.com b", &[], 0).as_deref(), Some("https://example.com"));
        assert_eq!(link_href("no links", &[], 0), None);
        // A mention display name carrying a domain is not a
        // link and does not shift the real link's index.
        let body = "@Alex example.com see example.org";
        let spans = vec![span(body, "@Alex example.com")];
        assert_eq!(link_href(body, &spans, 0).as_deref(), Some("https://example.org"));
    }

    #[test]
    fn linkify_hosts_cover_ip_userinfo_localhost_and_real_tlds() {
        assert_eq!(links("go https://192.168.1.1:8080/x"), vec!["https://192.168.1.1:8080/x"]);
        assert_eq!(links("go http://127.0.0.1/y"), vec!["http://127.0.0.1/y"]);
        assert_eq!(links("go 192.168.1.1/admin"), vec!["https://192.168.1.1/admin"]);
        assert_eq!(
            links("go https://user:pass@example.com/x"),
            vec!["https://user:pass@example.com/x"]
        );
        assert_eq!(links("go http://localhost:3000/x"), vec!["http://localhost:3000/x"]);
        assert_eq!(links("go http://[::1]:8080/x"), vec!["http://[::1]:8080/x"]);
        assert_eq!(
            links("mail mailto:alex@example.com?subject=hi"),
            vec!["mailto:alex@example.com?subject=hi"]
        );
        assert_eq!(links("see example.agency"), vec!["https://example.agency"]);
        assert_eq!(links("see example.academy"), vec!["https://example.academy"]);
        assert_eq!(links("see m\u{fc}nchen.de"), vec!["https://m\u{fc}nchen.de"]);
        assert_eq!(links("see example.co.id"), vec!["https://example.co.id"]);
        // A made-up country code is not a TLD, and a bad IP
        // or port is not a host.
        assert!(links("see example.zz").is_empty());
        assert!(links("see example.qq").is_empty());
        assert!(links("go https://999.168.1.1/x").is_empty());
        assert!(links("go https://example.com:99999/x").is_empty());
        assert!(links("go https://example.com:080/x").is_empty());
        // A control character ends the link instead of
        // painting a dead one the allowlist refuses.
        assert_eq!(links("go https://example.com/a\u{1}b"), vec!["https://example.com/a"]);
    }

    #[test]
    fn plain_text_strips_markers_for_previews() {
        assert_eq!(
            plain_text("*hi* _there_ ~gone~ `code` ```mono```", &[]),
            "hi there gone code mono"
        );
        assert_eq!(plain_text("a\r\n*b*", &[]), "a\nb");
        // Emoji and Arabic text segment untouched.
        assert_eq!(
            plain_text("halo \u{1f44b} *\u{645}\u{631}\u{62d}\u{628}\u{627}*", &[]),
            "halo \u{1f44b} \u{645}\u{631}\u{62d}\u{628}\u{627}"
        );
    }

    #[test]
    fn adversarial_shapes_parse_linear_and_exact() {
        // The critic's three quadratic shapes at full size.
        // Completion inside the suite is the regression
        // lock; the box probe records the timings.
        let dotted = "a.".repeat(16_000);
        assert!(links(&dotted).is_empty());
        assert_eq!(plain_text(&dotted, &[]), dotted);
        let unclosed = "*a ".repeat(16_000);
        assert!(styled(&unclosed).is_empty());
        assert_eq!(plain_text(&unclosed, &[]), unclosed);
        let bracket_tail = format!("https://example.com/x{}", ").".repeat(8_000));
        assert_eq!(links(&bracket_tail), vec!["https://example.com/x"]);
        // Sibling shapes: other markers, other boundary
        // punctuation, bracket floods, digit floods.
        for body in [
            "_a ".repeat(16_000),
            "~a ".repeat(16_000),
            "`a ".repeat(16_000),
            "a-".repeat(16_000),
            "a,".repeat(16_000),
            "a:".repeat(16_000),
            "a(".repeat(16_000),
            "(".repeat(32_000),
            ")".repeat(32_000),
            format!("+{}", "1".repeat(32_000)),
            format!("https://example.com/x{}", ")".repeat(10_000)),
            format!("https://example.com/{}x", "(".repeat(10_000)),
            "@a ".repeat(16_000),
        ] {
            let parsed = parse_body(&body, &[]);
            assert_eq!(plain_text(&body, &[]).len(), body.len());
            let _ = parsed;
        }
        // Boundary-script link starts: a failed authority
        // scan must stay bounded instead of rescanning the
        // token at every internal start (the round 2
        // critic measured 2.48 s on the first shape).
        for body in [
            "\u{6f22}a@b.".repeat(16_000),
            "\u{627}a@b.".repeat(16_000),
            "\u{d55c}a@b.".repeat(16_000),
            "\u{6f22}a_b.".repeat(16_000),
        ] {
            assert!(links(&body).is_empty());
            assert_eq!(plain_text(&body, &[]), body);
        }
        // Alternating a boundary-script letter with an
        // ASCII letter at maximal message size: every
        // second character starts a link attempt whose
        // authority runs to the cap. The dead span a
        // capped scan records keeps this linear with a
        // small constant instead of a 512-character scan
        // per start; the box probe records the timings.
        for body in
            ["\u{627}a".repeat(32_768), "\u{d55c}a".repeat(32_768), "\u{6f22}a".repeat(32_768)]
        {
            assert!(links(&body).is_empty());
            assert_eq!(plain_text(&body, &[]), body);
        }
        // A valid domain standing at the end of a long
        // authority run still linkifies, and so do a
        // phone number ending inside the run and a
        // mailto whose own authority fits the cap.
        let tail_domain = format!("{}\u{627}example.com", "\u{627}a".repeat(400));
        let tail_links = links(&tail_domain);
        assert_eq!(tail_links.len(), 1);
        assert!(tail_links[0].ends_with("example.com"), "{tail_links:?}");
        let tail_phone = format!("{}\u{627}+1234567.{}", "\u{627}a".repeat(400), "b".repeat(600));
        assert_eq!(links(&tail_phone), vec!["tel:+1234567"]);
        let mailto =
            format!("{}\u{627}mailto:{}@example.com", "\u{627}a".repeat(400), "a".repeat(500));
        assert_eq!(links(&mailto).len(), 1);
        // The same alternating shape segmented into
        // runs just under the authority cap, and an
        // underscore run ending on a real TLD: every
        // start's suffix fails, so the dead span a
        // failed scan records must cover the whole run
        // instead of letting each start rescan it (the
        // segmented shape measured 197 ms at 64k
        // characters before the suffix walk).
        for body in [
            format!("{} ", "\u{627}a".repeat(250)).repeat(128),
            format!("{} ", "\u{d55c}a".repeat(250)).repeat(128),
            format!("{}.com ", "\u{627}a_".repeat(170)).repeat(128),
            format!("{} ", "\u{627}a".repeat(257)).repeat(128),
        ] {
            assert!(links(&body).is_empty());
            assert_eq!(plain_text(&body, &[]).len(), body.len());
        }
        // The same shape segmented into short runs:
        // no run length may skip the dead-span walk, or
        // that length is a cliff where every internal
        // start rescans its suffix (48-character runs
        // measured 22 ms of Arabic and 26 ms of Korean
        // at 64k characters while 50-character runs took
        // 8 and 10 ms, and 15 cold previews of the
        // 48 shape took 326 and 388 ms). Sweep the run
        // lengths and the separators; completion inside
        // the suite is the lock, the box probe records
        // the timings.
        for letter in ['\u{627}', '\u{d55c}', '\u{6f22}'] {
            for run in [8usize, 16, 24, 32, 40, 46, 48, 50] {
                let unit: String =
                    (0..run).map(|i| if i % 2 == 0 { letter } else { 'a' }).collect();
                let body = format!("{unit} ").repeat(65_536 / (run + 1));
                assert!(links(&body).is_empty(), "run {run}");
                assert_eq!(plain_text(&body, &[]).len(), body.len(), "run {run}");
            }
            for separator in ["\n", "(", "\"", "*"] {
                let body = format!("{}{separator}", format!("{letter}a").repeat(24)).repeat(1_337);
                assert!(links(&body).is_empty(), "separator {separator:?}");
                assert_eq!(plain_text(&body, &[]).len(), body.len());
            }
        }
        // Short runs carrying the punctuation a suffix
        // candidate needs walk the same span: an
        // underscore run ending on a made-up TLD at
        // exactly 48 characters, and a dotted run.
        for body in [
            format!("{}.zz ", "\u{627}a_".repeat(15)).repeat(1_337),
            format!("{}.zz ", "\u{d55c}a_".repeat(15)).repeat(1_337),
            format!("{}zzz ", "\u{627}a.".repeat(15)).repeat(1_337),
        ] {
            assert!(links(&body).is_empty());
            assert_eq!(plain_text(&body, &[]).len(), body.len());
        }
        // A valid suffix standing after a failed run
        // still linkifies on its own, long or short: the
        // dead span stops at the first start that could
        // succeed, for a domain, an address, a scheme,
        // an IP and a port alike, and a phone number
        // ending inside a short run keeps its attempt.
        let tail = |suffix: &str| format!("{}\u{627}{suffix}", "\u{627}a_".repeat(100));
        assert_eq!(links(&tail("example.com")), vec!["https://example.com"]);
        assert_eq!(links(&tail("example.com:8080/x")), vec!["https://example.com:8080/x"]);
        assert_eq!(links(&tail("192.168.1.1/x")), vec!["https://192.168.1.1/x"]);
        assert_eq!(links(&tail("https://example.com/x")), vec!["https://example.com/x"]);
        let mail = format!("{}\u{627}alex@example.com", "\u{627}a..b".repeat(60));
        assert_eq!(links(&mail), vec!["mailto:alex@example.com"]);
        let short_tail = |suffix: &str| format!("{}\u{627}{suffix}", "\u{627}a_".repeat(8));
        assert_eq!(links(&short_tail("example.com")), vec!["https://example.com"]);
        assert_eq!(links(&short_tail("example.com:8080/x")), vec!["https://example.com:8080/x"]);
        assert_eq!(links(&short_tail("192.168.1.1/x")), vec!["https://192.168.1.1/x"]);
        assert_eq!(links(&short_tail("https://example.com/x")), vec!["https://example.com/x"]);
        assert_eq!(links(&short_tail("mailto:alex@example.com")), vec!["mailto:alex@example.com"]);
        let short_mail = format!("{}\u{627}alex@example.com", "\u{627}a..b".repeat(5));
        assert_eq!(links(&short_mail), vec!["mailto:alex@example.com"]);
        let short_phone = format!("{}\u{627}+1234567.{}", "\u{627}a".repeat(10), "b".repeat(30));
        assert_eq!(links(&short_phone), vec!["tel:+1234567"]);
        // A fence flood still completes: monospace runs
        // form across the spaces and the text shrinks.
        let fences = "``` ".repeat(8_000);
        assert!(plain_text(&fences, &[]).len() < fences.len());
        // Ordinary formatted text with many links still
        // parses whole.
        let normal = "hello *world* see example.com and _friend_ ".repeat(4_000);
        assert_eq!(links(&normal).len(), 4_000);
    }

    #[test]
    fn marker_inside_content_leaves_the_outer_opener_literal() {
        // WA format content never holds the marker, so
        // only the inner run formats.
        assert_eq!(styled("*hello *world* again*"), vec![("world".to_owned(), Style::BOLD)]);
        assert_eq!(styled("_hello _world_ again_"), vec![("world".to_owned(), Style::ITALIC)]);
        assert_eq!(plain_text("*hello *world* again*", &[]), "*hello world again*");
        // Combining marks and format characters bind a
        // marker like a letter does; an emoji bounds it.
        assert!(styled("e\u{301}*bold* end").is_empty());
        assert!(styled("a\u{200d}*bold*").is_empty());
        assert_eq!(styled("\u{1f600}*bold*\u{1f600}"), vec![("bold".to_owned(), Style::BOLD)]);
        // Every mark class binds, not a range subset:
        // Devanagari nukta and virama, Bengali nukta,
        // Tamil pulli, an Arabic mark and a supplementary
        // variation selector, plus the format characters
        // soft hyphen and Mongolian vowel separator.
        for neighbour in [
            '\u{93c}',
            '\u{94d}',
            '\u{9bc}',
            '\u{bcd}',
            '\u{6df}',
            '\u{e0100}',
            '\u{ad}',
            '\u{180b}',
        ] {
            let body = format!("a{neighbour}*bold* end");
            assert!(styled(&body).is_empty(), "U+{:04X} binds", neighbour as u32);
            let body = format!("*bold*{neighbour} end");
            assert!(styled(&body).is_empty(), "U+{:04X} binds after", neighbour as u32);
        }
        // Punctuation and symbols still bound, the WA
        // neighbour class itself.
        assert_eq!(styled("\u{b7}*bold*\u{b7}"), vec![("bold".to_owned(), Style::BOLD)]);
        assert_eq!(styled("\u{a9}*bold*\u{a9}"), vec![("bold".to_owned(), Style::BOLD)]);
    }

    #[test]
    fn linkify_covers_long_generic_tlds_and_root_dot_hosts() {
        for body in [
            "example.museum",
            "example.aero",
            "example.asia",
            "example.cat",
            "example.coop",
            "example.link",
            "example.xxx",
            "alex@example.museum",
        ] {
            assert_eq!(links(body).len(), 1, "{body}");
        }
        assert_eq!(links("https://example.com./path"), vec!["https://example.com./path"]);
        assert_eq!(links("example.com./path"), vec!["https://example.com./path"]);
        // A sentence dot still stands outside the link.
        assert_eq!(links("see example.com. Next"), vec!["https://example.com"]);
        // The vendored generic list is the full IANA
        // root zone, not a common subset: the round 3
        // critic's names, brand names and the list's
        // own edges all linkify, email form included,
        // and made-up names still do not.
        for tld in [
            "shop",
            "free",
            "bet",
            "play",
            "beauty",
            "insurance",
            "realestate",
            "sport",
            "sports",
            "sbs",
            "cfd",
            "bond",
            "quest",
            "makeup",
            "skin",
            "dad",
            "kids",
            "baby",
            "betting",
            "gaming",
            "streaming",
            "music",
            "server",
            "film",
            "singer",
            "actor",
            "books",
            "library",
            "phd",
            "research",
            "lab",
            "spa",
            "home",
            "hotel",
            "hotels",
            "adult",
            "google",
            "apple",
            "bmw",
            "aaa",
            "zuerich",
            "arpa",
        ] {
            assert_eq!(links(&format!("example.{tld}")).len(), 1, "example.{tld}");
            assert_eq!(links(&format!("alex@example.{tld}")).len(), 1, "alex@example.{tld}");
        }
        for body in ["example.zz", "example.qq", "example.notatld", "report.pdf"] {
            assert!(links(body).is_empty(), "{body}");
        }
        // The list itself stands sorted at its pinned
        // count, so the binary search over it is sound
        // and a refresh that drops or duplicates a name
        // fails here first.
        let generic: Vec<&str> = GENERIC_TLDS.split(' ').collect();
        assert_eq!(generic.len(), 1048);
        assert!(generic.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(tld_list_contains(GENERIC_TLDS, "aaa"));
        assert!(tld_list_contains(GENERIC_TLDS, "zuerich"));
        assert!(!tld_list_contains(GENERIC_TLDS, "aa"));
        assert!(!tld_list_contains(GENERIC_TLDS, "zuericha"));
        assert!(!tld_list_contains(GENERIC_TLDS, "comx"));
    }

    #[test]
    fn single_line_preview_skips_leading_blank_blocks() {
        // A blank line before a list item is its own
        // empty block and stands aside.
        let parsed = parse_body("\n- item", &[]);
        assert_eq!(first_painted_block(&parsed.blocks), Some(1));
        let parsed = parse_body("- item\nsecond", &[]);
        assert_eq!(first_painted_block(&parsed.blocks), Some(0));
        // An empty list item paints only its bullet, so
        // it stands aside for the text below it, and an
        // all-blank body paints no block at all.
        let parsed = parse_body("- \nhello", &[]);
        assert_eq!(first_painted_block(&parsed.blocks), Some(1));
        let parsed = parse_body("1. \nhello", &[]);
        assert_eq!(first_painted_block(&parsed.blocks), Some(1));
        let parsed = parse_body("- \n   \n", &[]);
        assert_eq!(first_painted_block(&parsed.blocks), None);
        // A blank line before text joins the text block,
        // so the line range skips it instead.
        assert_eq!(single_line_range("\nhello world"), (1, 12, false));
        assert_eq!(single_line_range("\n\nhello\nworld"), (2, 7, true));
        assert_eq!(single_line_range("hello\nworld"), (0, 5, true));
        assert_eq!(single_line_range("hello"), (0, 5, false));
        // A whitespace-only or NBSP first line stands
        // aside whole, spaces and ellipsis alike, and
        // the painted line sheds its own leading spaces.
        assert_eq!(single_line_range("   \nhello"), (4, 9, false));
        assert_eq!(single_line_range("\u{a0}\nhello"), (3, 8, false));
        assert_eq!(single_line_range("  hello"), (2, 7, false));
        // Trailing blank lines carry nothing below, so
        // they earn no ellipsis; content below still does.
        assert_eq!(single_line_range("hello\n\n\n"), (0, 5, false));
        assert_eq!(single_line_range("hello\n   \n"), (0, 5, false));
        assert_eq!(single_line_range("hello\n\nworld"), (0, 5, true));
        assert_eq!(single_line_range("   \n  \n"), (7, 7, false));
    }

    #[test]
    fn keyboard_link_selection_survives_a_repaint() {
        set_link_selection(41, 0, 0, "a example.com b example.org", 1, true);
        assert_eq!(link_selection(41, 0, 0, "a example.com b example.org"), (1, true));
        // The same block text in another message, another
        // block of the same message, or at another first
        // link reads no selection from this entry.
        assert_eq!(link_selection(42, 0, 0, "a example.com b example.org"), (0, false));
        assert_eq!(link_selection(41, 1, 0, "a example.com b example.org"), (0, false));
        assert_eq!(link_selection(41, 0, 2, "a example.com b example.org"), (0, false));
        // An edited block text drops the entry too.
        assert_eq!(link_selection(41, 0, 0, "a example.com b example.net"), (0, false));
        set_link_selection(41, 0, 0, "a example.com b example.org", 0, false);
        assert_eq!(link_selection(41, 0, 0, "a example.com b example.org"), (0, false));
        // The engaged selection paints: a wash behind
        // the run and a thicker underline than a resting
        // link, in both schemes.
        for theme in [Theme::dark(), Theme::light()] {
            let resting = highlight(theme, Style::LINK, false);
            let selected = highlight(theme, Style::LINK, true);
            assert!(resting.background_color.is_none());
            assert!(selected.background_color.is_some());
            assert_ne!(
                resting.underline.map(|underline| underline.thickness),
                selected.underline.map(|underline| underline.thickness)
            );
        }
    }

    #[test]
    fn parse_cache_is_bounded_and_evicts_least_recently_used() {
        let first = parse_cached("*hi* example.com", &[]);
        let second = parse_cached("*hi* example.com", &[]);
        assert!(Rc::ptr_eq(&first, &second));
        // A working set past the old clear-whole cap keeps
        // its hot entries: the first body still hits after
        // 200 others stand beside it.
        let hot = parse_cached("hot body *one*", &[]);
        for index in 0..200 {
            parse_cached(&format!("cold body {index} *x*"), &[]);
            if index % 50 == 49 {
                parse_cached("hot body *one*", &[]);
            }
        }
        assert!(Rc::ptr_eq(&hot, &parse_cached("hot body *one*", &[])));
        // Entry and byte bounds both hold under a flood.
        for index in 0..600 {
            parse_cached(&format!("flood {index} {}", "x".repeat(20_000)), &[]);
        }
        CACHE.with(|cache| {
            let cache = cache.borrow();
            assert!(cache.map.len() <= CACHE_CAP_ENTRIES, "entries {}", cache.map.len());
            assert!(cache.bytes <= CACHE_CAP_BYTES, "bytes {}", cache.bytes);
        });
        // Differing spans never collide into one parse.
        let body = "hi @Alex Example";
        let with_span = parse_cached(body, &[span(body, "@Alex Example")]);
        let without = parse_cached(body, &[]);
        assert!(!Rc::ptr_eq(&with_span, &without));
    }
}

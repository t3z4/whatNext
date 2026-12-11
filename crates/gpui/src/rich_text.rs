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
//! symbol character, so `a_b_c`, `snake_case`, `2*3*4`, and
//! a marker glued to CJK or Arabic letters stay literal,
//! while `_` itself is punctuation and bounds an adjacent
//! format. Link starts keep the wider boundary below, so a
//! link glued to CJK or Arabic text still linkifies. An
//! opener never hugs a space, and
//! a closer candidate that runs into a word ends the search
//! instead of pairing with a distant marker, so adjacent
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
//! `www.` and bare domains on a real TLD, email addresses,
//! and a `+` international number as `tel:`, with trailing
//! sentence punctuation, format markers, quotes and
//! unmatched closing brackets left outside. Bare domains
//! gain `https://`, emails and mailto queries keep their
//! shape, and the shell's external allowlist still decides
//! what may open. Copy paths keep reading the raw body.
//!
//! The parse is linear in the body length, because the body
//! is sender-controlled and previews parse on the chat-list
//! path: a link attempt validates its authority before it
//! scans any path, the authority scan itself is capped
//! (a host or address fits in 512 characters with room
//! for userinfo), and a link only starts after whitespace,
//! an opening bracket or quote, a format marker, or a
//! non-ASCII boundary, a marker whose closer search reaches
//! the line end is not searched again in that run, and the
//! bracket trim is one backward pass. Parses are cached per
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
//! with the selected link as the stop's label. A quote
//! card paints its links as plain text in one truncated
//! line from its first block with content, because the
//! card itself is the tap target and a dead link stop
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
/// Web format regex class (whitespace, punctuation and
/// symbols, `_` included) approximated with the
/// categories std carries. Letters and digits in any
/// script bind the marker, so a marker glued to CJK or
/// Arabic text stays literal exactly as WA Web paints
/// it, and `*bold*_italic_` stands adjacent because `_`
/// bounds the bold closer. Combining marks and format
/// characters bind too (a ZWJ or a combining accent is
/// part of the grapheme it stands in, not punctuation),
/// which std's alphanumeric test alone would let through.
fn boundary_neighbour(c: char) -> bool {
    !c.is_alphanumeric()
        && !c.is_control()
        && !matches!(
            c,
            '\u{0300}'..='\u{036f}'
                | '\u{0483}'..='\u{0489}'
                | '\u{0591}'..='\u{05bd}'
                | '\u{0610}'..='\u{061a}'
                | '\u{064b}'..='\u{065f}'
                | '\u{0670}'
                | '\u{06d6}'..='\u{06dc}'
                | '\u{0e31}'
                | '\u{0e34}'..='\u{0e3a}'
                | '\u{0e47}'..='\u{0e4e}'
                | '\u{1ab0}'..='\u{1aff}'
                | '\u{1dc0}'..='\u{1dff}'
                | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{2064}'
                | '\u{20d0}'..='\u{20ff}'
                | '\u{fe00}'..='\u{fe0f}'
                | '\u{fe20}'..='\u{fe2f}'
                | '\u{feff}'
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
        if let Some(next) = try_link(atoms, i, base, out, &mut cur) {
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
) -> Option<usize> {
    let c = atoms[i].ch()?;
    let startable =
        c.is_ascii_alphanumeric() || c == '+' || (c.is_alphabetic() && !boundary_script(c));
    if !startable {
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
    let (len, href) = link_at(atoms, i)?;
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
fn link_at(atoms: &[Atom], start: usize) -> Option<(usize, String)> {
    if atom_char(atoms, start) == Some('+') {
        return phone_at(atoms, start);
    }
    let head: String = (0..8)
        .filter_map(|index| atom_char(atoms, start + index))
        .collect::<String>()
        .to_ascii_lowercase();
    let (kind, authority_start) = if head.starts_with("https://") {
        (LinkKind::Scheme, start + 8)
    } else if head.starts_with("http://") {
        (LinkKind::Scheme, start + 7)
    } else if head.starts_with("mailto:") {
        (LinkKind::Mailto, start + 7)
    } else {
        (LinkKind::Bare, start)
    };
    // The authority scan is capped: a host is at most 253
    // characters and an address 254, so 512 leaves room
    // for userinfo and a port while keeping a failed
    // attempt bounded. Without the cap, a link attempt
    // starting after a CJK or Arabic letter (itself an
    // authority character) rescans the whole token at
    // every internal start, which is quadratic on a
    // crafted body like `"漢a@b."` repeated.
    const MAX_AUTHORITY_CHARS: usize = 512;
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
        return None;
    }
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
    let authority: Vec<char> =
        (authority_start..authority_end).filter_map(|index| atom_char(atoms, index)).collect();
    let email = match kind {
        LinkKind::Mailto => valid_email(&authority),
        LinkKind::Scheme => valid_authority(&authority, true, true),
        LinkKind::Bare if authority.contains(&'@') => valid_email(&authority),
        LinkKind::Bare => valid_authority(&authority, false, false),
    };
    let is_email = kind == LinkKind::Mailto || (kind == LinkKind::Bare && authority.contains(&'@'));
    if !email {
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
    let tld: String = labels[labels.len() - 1].iter().collect::<String>().to_lowercase();
    is_tld(&tld)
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
/// not), a punycode label, a unicode IDN TLD, or one of
/// the common generic names below. The full IANA list WA
/// Web ships is not vendored here, so an exotic generic
/// TLD outside the set does not linkify.
const CC_TLDS: &str = "ac ad ae af ag ai al am ao aq ar as at au aw ax az ba bb bd be bf bg bh bi bj bl bm bn bo bq br bs bt bv bw by bz ca cc cd cf cg ch ci ck cl cm cn co cr cu cv cw cx cy cz de dj dk dm do dz ec ee eg eh er es et eu fi fj fk fm fo fr ga gb gd ge gf gg gh gi gl gm gn gp gq gr gs gt gu gw gy hk hm hn hr ht hu id ie il im in io iq ir is it je jm jo jp ke kg kh ki km kn kp kr kw ky kz la lb lc li lk lr ls lt lu lv ly ma mc md me mf mg mh mk ml mm mn mo mp mq mr ms mt mu mv mw mx my mz na nc ne nf ng ni nl no np nr nu nz om pa pe pf pg ph pk pl pm pn pr ps pt pw py qa re ro rs ru rw sa sb sc sd se sg sh si sj sk sl sm sn so sr ss st su sv sx sy sz tc td tf tg th tj tk tl tm tn to tr tt tv tw tz ua ug uk um us uy uz va vc ve vg vi vn vu wf ws ye yt za zm zw";

fn is_tld(tld: &str) -> bool {
    if tld.len() == 2 && tld.is_ascii() {
        return CC_TLDS.split(' ').any(|code| code == tld);
    }
    if tld.starts_with("xn--") {
        return tld.len() > 4;
    }
    if !tld.is_ascii() {
        return tld.chars().count() >= 2 && tld.chars().all(char::is_alphabetic);
    }
    matches!(
        tld,
        "com"
            | "net"
            | "org"
            | "edu"
            | "gov"
            | "mil"
            | "int"
            | "info"
            | "biz"
            | "name"
            | "pro"
            | "io"
            | "co"
            | "me"
            | "tv"
            | "cc"
            | "app"
            | "dev"
            | "site"
            | "online"
            | "tech"
            | "store"
            | "blog"
            | "news"
            | "art"
            | "audio"
            | "auto"
            | "bank"
            | "bar"
            | "bio"
            | "book"
            | "boutique"
            | "build"
            | "business"
            | "cafe"
            | "camera"
            | "camp"
            | "cards"
            | "care"
            | "cash"
            | "casino"
            | "catering"
            | "center"
            | "chat"
            | "church"
            | "city"
            | "claims"
            | "cleaning"
            | "clinic"
            | "clothing"
            | "cloud"
            | "club"
            | "coach"
            | "codes"
            | "coffee"
            | "college"
            | "community"
            | "company"
            | "computer"
            | "condos"
            | "construction"
            | "consulting"
            | "contact"
            | "contractors"
            | "cooking"
            | "cool"
            | "country"
            | "coupons"
            | "courses"
            | "credit"
            | "cruises"
            | "dance"
            | "date"
            | "dating"
            | "deals"
            | "degree"
            | "delivery"
            | "democrat"
            | "dental"
            | "dentist"
            | "design"
            | "diamonds"
            | "digital"
            | "direct"
            | "directory"
            | "discount"
            | "doctor"
            | "dog"
            | "domains"
            | "download"
            | "earth"
            | "education"
            | "email"
            | "energy"
            | "engineer"
            | "engineering"
            | "enterprises"
            | "equipment"
            | "estate"
            | "events"
            | "exchange"
            | "expert"
            | "exposed"
            | "express"
            | "fail"
            | "faith"
            | "family"
            | "fans"
            | "farm"
            | "fashion"
            | "feedback"
            | "finance"
            | "financial"
            | "fish"
            | "fishing"
            | "fit"
            | "fitness"
            | "flights"
            | "florist"
            | "flowers"
            | "football"
            | "forsale"
            | "forum"
            | "foundation"
            | "fun"
            | "fund"
            | "furniture"
            | "futbol"
            | "fyi"
            | "gallery"
            | "game"
            | "games"
            | "garden"
            | "gay"
            | "gifts"
            | "gives"
            | "glass"
            | "global"
            | "gmbh"
            | "gold"
            | "golf"
            | "graphics"
            | "gratis"
            | "green"
            | "gripe"
            | "group"
            | "guide"
            | "guitars"
            | "guru"
            | "hair"
            | "haus"
            | "health"
            | "healthcare"
            | "help"
            | "hiphop"
            | "hockey"
            | "holdings"
            | "holiday"
            | "homes"
            | "horse"
            | "hospital"
            | "host"
            | "hosting"
            | "house"
            | "how"
            | "icu"
            | "immo"
            | "immobilien"
            | "industries"
            | "ink"
            | "institute"
            | "insure"
            | "international"
            | "investments"
            | "jewelry"
            | "jobs"
            | "kaufen"
            | "kim"
            | "kitchen"
            | "land"
            | "lawyer"
            | "lease"
            | "legal"
            | "lgbt"
            | "life"
            | "lighting"
            | "limited"
            | "limo"
            | "live"
            | "living"
            | "llc"
            | "loan"
            | "loans"
            | "lol"
            | "love"
            | "ltd"
            | "luxe"
            | "luxury"
            | "maison"
            | "management"
            | "market"
            | "marketing"
            | "markets"
            | "mba"
            | "media"
            | "memorial"
            | "men"
            | "menu"
            | "mobi"
            | "moda"
            | "moe"
            | "mom"
            | "money"
            | "monster"
            | "mortgage"
            | "motorcycles"
            | "movie"
            | "nagoya"
            | "navy"
            | "network"
            | "ninja"
            | "now"
            | "observer"
            | "okinawa"
            | "one"
            | "organic"
            | "page"
            | "partners"
            | "parts"
            | "party"
            | "pet"
            | "pharmacy"
            | "photo"
            | "photography"
            | "photos"
            | "physio"
            | "pics"
            | "pictures"
            | "pink"
            | "pizza"
            | "place"
            | "plumbing"
            | "plus"
            | "poker"
            | "porn"
            | "press"
            | "productions"
            | "promo"
            | "properties"
            | "property"
            | "protection"
            | "pub"
            | "qpon"
            | "quebec"
            | "racing"
            | "radio"
            | "recipes"
            | "red"
            | "rehab"
            | "reise"
            | "reisen"
            | "rent"
            | "rentals"
            | "repair"
            | "report"
            | "republican"
            | "restaurant"
            | "review"
            | "reviews"
            | "rip"
            | "rocks"
            | "rodeo"
            | "rugby"
            | "run"
            | "sale"
            | "salon"
            | "sarl"
            | "school"
            | "schule"
            | "science"
            | "security"
            | "select"
            | "services"
            | "sex"
            | "sexy"
            | "shoes"
            | "shopping"
            | "show"
            | "singles"
            | "ski"
            | "soccer"
            | "social"
            | "software"
            | "solar"
            | "solutions"
            | "soy"
            | "space"
            | "storage"
            | "stream"
            | "studio"
            | "study"
            | "style"
            | "sucks"
            | "supplies"
            | "supply"
            | "support"
            | "surf"
            | "surgery"
            | "systems"
            | "tattoo"
            | "tax"
            | "taxi"
            | "team"
            | "technology"
            | "tel"
            | "tennis"
            | "theater"
            | "theatre"
            | "tickets"
            | "tienda"
            | "tips"
            | "tires"
            | "today"
            | "tokyo"
            | "tools"
            | "top"
            | "tours"
            | "town"
            | "toys"
            | "trade"
            | "training"
            | "travel"
            | "tube"
            | "university"
            | "uno"
            | "vacations"
            | "vegas"
            | "ventures"
            | "vet"
            | "video"
            | "villas"
            | "vin"
            | "vip"
            | "vision"
            | "vodka"
            | "vote"
            | "voting"
            | "voyage"
            | "watch"
            | "webcam"
            | "website"
            | "wedding"
            | "wiki"
            | "win"
            | "wine"
            | "work"
            | "works"
            | "world"
            | "wtf"
            | "xyz"
            | "yoga"
            | "zone"
            | "academy"
            | "agency"
            | "amsterdam"
            | "apartments"
            | "army"
            | "associates"
            | "attorney"
            | "auction"
            | "author"
            | "band"
            | "bargains"
            | "basketball"
            | "beer"
            | "berlin"
            | "best"
            | "bid"
            | "bike"
            | "bingo"
            | "black"
            | "blue"
            | "boats"
            | "boston"
            | "builders"
            | "buzz"
            | "cab"
            | "capital"
            | "car"
            | "careers"
            | "cars"
            | "casa"
            | "ceo"
            | "charity"
            | "cheap"
            | "christmas"
            | "click"
            | "cologne"
            | "inc"
            | "law"
            | "llp"
            | "aero"
            | "asia"
            | "cat"
            | "coop"
            | "link"
            | "museum"
            | "xxx"
    )
}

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
fn highlight(theme: Theme, style: Style) -> HighlightStyle {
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
    highlight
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
    body: &str,
    spans: &[MentionSpan],
    on_link: impl Fn(usize, &mut App) + 'static,
) -> Stateful<Div> {
    element_sized(
        theme,
        id,
        body,
        spans,
        theme.type_scale.body,
        theme.type_scale.leading_body,
        RichOptions::BUBBLE,
        on_link,
    )
}

/// Whether a block paints anything: a list item always
/// carries its marker, a text or quote block needs a
/// non-empty run.
fn block_has_content(block: &Block) -> bool {
    matches!(block, Block::Item { .. })
        || block.segments().iter().any(|segment| !segment.text.is_empty())
}

/// The first block a single-line surface paints: the
/// first with content, or the first block when none has.
fn first_painted_block(blocks: &[Block]) -> usize {
    blocks.iter().position(block_has_content).unwrap_or(0)
}

/// The byte range one line of `text` paints: leading
/// blank lines stand aside (a text block joins its lines,
/// so a body opening on a newline holds it inside the
/// first block), and the line ends at the next newline.
/// The flag says whether content stands below the line.
fn single_line_range(text: &str) -> (usize, usize, bool) {
    let start = text.len() - text.trim_start_matches('\n').len();
    match text[start..].find('\n') {
        Some(newline) => (start, start + newline, true),
        None => (start, text.len(), false),
    }
}

/// [`element`] at a caller's size, leading and link
/// behaviour, for the quote card's caption-sized preview.
#[allow(clippy::too_many_arguments)]
pub(crate) fn element_sized(
    theme: Theme,
    id: impl Into<ElementId>,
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
    // carries anything, so a body opening on a blank line
    // previews its text instead of a lone ellipsis, and
    // the ellipsis stands only when content follows it.
    let (first_block, block_count) = if options.single_line {
        (first_painted_block(&parsed.blocks), 1)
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
        let paint = BlockPaint { theme, size, leading, first_link: link_index, options, clipped };
        let (child, links_here) = block_element(paint, block_index, block, Rc::clone(&on_link));
        link_index += links_here;
        root = root.child(child);
    }
    if parsed.blocks.is_empty() {
        root = root.child(
            div().text_size(px(size)).line_height(px(leading)).child(SharedString::from("")),
        );
    }
    root
}

thread_local! {
    /// Keyboard link selection per painted block, keyed by
    /// a hash of the block text and its first link index
    /// and verified against the text. The element tree is
    /// rebuilt every render, so selection held in a render
    /// closure would reset to the first link whenever the
    /// app repainted between Tab and Enter. Bounded: the
    /// oldest entries fall out past the cap.
    static LINK_SELECTION: RefCell<Vec<(u64, String, usize)>> = const { RefCell::new(Vec::new()) };
}

fn link_selection_key(text: &str, first_link: usize) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    first_link.hash(&mut hasher);
    hasher.finish()
}

fn link_selection(text: &str, first_link: usize) -> usize {
    let key = link_selection_key(text, first_link);
    LINK_SELECTION.with(|store| {
        store
            .borrow()
            .iter()
            .find(|(stored_key, stored_text, _)| *stored_key == key && stored_text == text)
            .map_or(0, |(_, _, selected)| *selected)
    })
}

fn set_link_selection(text: &str, first_link: usize, selected: usize) {
    let key = link_selection_key(text, first_link);
    LINK_SELECTION.with(|store| {
        let mut store = store.borrow_mut();
        store.retain(|(stored_key, stored_text, _)| !(*stored_key == key && stored_text == text));
        store.push((key, text.to_owned(), selected));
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
    let BlockPaint { theme, size, leading, first_link, options, clipped } = paint;
    let segments = block.segments();
    let mut text = String::new();
    let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    let mut mono_ranges: Vec<(Range<usize>, SharedString)> = Vec::new();
    let mut link_ranges: Vec<Range<usize>> = Vec::new();
    let mut link_labels: Vec<&str> = Vec::new();
    for segment in segments {
        let range = text.len()..text.len() + segment.text.len();
        text.push_str(&segment.text);
        let style = if options.interactive_links {
            segment.style
        } else {
            segment.style.without(Style::LINK)
        };
        if style != Style::default() && !range.is_empty() {
            highlights.push((range.clone(), highlight(theme, style)));
            if style.has(Style::MONO) || style.has(Style::CODE) {
                mono_ranges.push((range.clone(), SharedString::from(MONO_FAMILY)));
            }
        }
        if segment.href.is_some() {
            link_ranges.push(range);
            link_labels.push(&segment.text);
        }
    }
    if options.single_line {
        // One line means one line: leading blank lines
        // stand aside, the line cuts at the next newline
        // (a joined text block or a multiline monospace
        // run), and a single ellipsis carries whatever
        // stood below instead of appending past it.
        let (start, end, cut) = single_line_range(&text);
        if start > 0 || cut {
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
        let selected = link_selection(&text, first_link).min(links_here - 1);
        let aria_label = link_labels.get(selected).copied().unwrap_or_default().to_owned();
        body_div = body_div.role(Role::Link).aria_label(aria_label).tab_index(0).on_key_down(
            move |event: &KeyDownEvent, window, app| {
                let key = event.keystroke.key.as_str();
                let shift = event.keystroke.modifiers.shift;
                let current = link_selection(&text, first_link).min(links_here - 1);
                match key {
                    "enter" => {
                        app.stop_propagation();
                        key_link(first_link + current, app);
                    }
                    "tab" if !shift => {
                        if current + 1 < links_here {
                            set_link_selection(&text, first_link, current + 1);
                            app.stop_propagation();
                            window.refresh();
                        } else {
                            // Tab past the last link leaves
                            // the block for the next stop.
                            set_link_selection(&text, first_link, 0);
                        }
                    }
                    "tab" | "left" => {
                        if current > 0 {
                            set_link_selection(&text, first_link, current - 1);
                            app.stop_propagation();
                            window.refresh();
                        }
                    }
                    "right" => {
                        if current + 1 < links_here {
                            set_link_selection(&text, first_link, current + 1);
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
    }

    #[test]
    fn single_line_preview_skips_leading_blank_blocks() {
        // A blank line before a list item is its own
        // empty block and stands aside.
        let parsed = parse_body("\n- item", &[]);
        assert_eq!(first_painted_block(&parsed.blocks), 1);
        let parsed = parse_body("- item\nsecond", &[]);
        assert_eq!(first_painted_block(&parsed.blocks), 0);
        // A blank line before text joins the text block,
        // so the line range skips it instead.
        assert_eq!(single_line_range("\nhello world"), (1, 12, false));
        assert_eq!(single_line_range("\n\nhello\nworld"), (2, 7, true));
        assert_eq!(single_line_range("hello\nworld"), (0, 5, true));
        assert_eq!(single_line_range("hello"), (0, 5, false));
    }

    #[test]
    fn keyboard_link_selection_survives_a_repaint() {
        set_link_selection("a example.com b example.org", 0, 1);
        assert_eq!(link_selection("a example.com b example.org", 0), 1);
        assert_eq!(link_selection("a example.com b example.org", 2), 0);
        set_link_selection("a example.com b example.org", 0, 0);
        assert_eq!(link_selection("a example.com b example.org", 0), 0);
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

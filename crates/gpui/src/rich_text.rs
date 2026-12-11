//! WhatsApp rich text for message bodies and captions.
//!
//! The grammar is WhatsApp's own eight formats, read off the
//! WA Web format mutators (`WAWebBoldFormatRegex` and kin in
//! the local WA Web bundle): `*bold*`, `_italic_`,
//! `~strikethrough~`, triple-backtick monospace (inline, the
//! content may span lines and keeps its newlines),
//! single-backtick inline code, `* ` and `- ` bulleted items,
//! `1. ` numbered items (one or two digits, the author's own
//! number paints, never a renumbering), and `> ` block quotes.
//! Markers only count at a word boundary: the character
//! before an opener and after a closer is a space, a line
//! edge, or punctuation, so `a_b_c`, `snake_case` and `2*3*4`
//! stay literal, and an opener never hugs a space. Formats
//! nest the way WhatsApp nests them: `*_text_*` is bold and
//! italic at once, and a link or mention inside a bold run
//! keeps the bold. Code and monospace content is literal.
//!
//! Mentions paint only from metadata: the caller hands the
//! display spans the wire's mentioned JIDs resolved to
//! (`@Alex Example`, `@+628...`), and a bare `@word` in the
//! text is plain ink, exactly as WA Web's mention mutator
//! matches only its mentions map. Links follow WA Web's
//! linkify: http(s) and mailto schemes, `www.` and bare
//! domains on a real TLD, and email addresses, with trailing
//! sentence punctuation, quotes and unmatched closing
//! brackets left outside; a `+` international number links
//! as `tel:` the way the phone clients linkify it. The href
//! is resolved at parse time (`http://` or `mailto:` added),
//! and the shell's external allowlist still decides what may
//! open. Copy paths keep reading the raw body.
//!
//! Rendering is one GPUI [`StyledText`] per block (text run,
//! quote, list item) so a quote paints its vertical bar and
//! a list item wraps under its own text, the WA Web anatomy:
//! a 3 px deemphasized bar with the quote text 15 px in and
//! deemphasized, a bullet hanging in a 12 px gutter. Inline
//! code wears the WA Web pill ground (the bubble surface
//! overlay, deemphasized ink); GPUI highlights carry no
//! padding or radius, so the pill's 4 px radius and 4/2 px
//! padding do not paint and the ground hugs the glyphs.
//! Triple-backtick monospace has no ground in WA Web, only
//! the mono family. Links are the external-link ink
//! (`tick_read` is that token in both schemes) underlined,
//! as WA Web paints them; mentions take the same ink at the
//! body weight.
//!
//! Parses are cached per body and mention spans, so a bubble
//! repainting every frame does not reparse; the cache is
//! small and clears whole when it fills. A link click
//! hit-tests the laid-out block text and reports the link's
//! index in body order; the shell resolves the href from the
//! raw body through [`link_href`], so painted text never
//! reaches the system opener.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    div, prelude::*, px, App, Div, ElementId, FontStyle, FontWeight, HighlightStyle, KeyDownEvent,
    Role, SharedString, Stateful, StrikethroughStyle, StyledText, UnderlineStyle,
};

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
pub(crate) fn plain_text(body: &str, spans: &[String]) -> String {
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
/// no such link, so a stale click opens nothing.
#[must_use]
pub(crate) fn link_href(body: &str, spans: &[String], index: usize) -> Option<String> {
    parse_cached(body, spans).links.get(index).cloned()
}

type CacheEntry = (String, Vec<String>, Rc<Parsed>);
type LinkHandler = Rc<dyn Fn(usize, &mut App)>;

thread_local! {
    /// Parse cache keyed by a hash of body and spans, the
    /// entry verified against both before it is trusted, so
    /// a hash collision reparses instead of painting another
    /// message's runs. Bounded: at the cap it clears whole,
    /// which costs one reparse per visible bubble.
    static CACHE: RefCell<HashMap<u64, CacheEntry>> =
        RefCell::new(HashMap::new());
}

const CACHE_CAP: usize = 128;

pub(crate) fn parse_cached(body: &str, spans: &[String]) -> Rc<Parsed> {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    body.hash(&mut hasher);
    spans.hash(&mut hasher);
    let key = hasher.finish();
    CACHE.with(|cache| {
        if let Some((cached_body, cached_spans, parsed)) = cache.borrow().get(&key) {
            if cached_body == body && cached_spans == spans {
                return Rc::clone(parsed);
            }
        }
        let parsed = Rc::new(parse_body(body, spans));
        let mut cache = cache.borrow_mut();
        if cache.len() >= CACHE_CAP {
            cache.clear();
        }
        cache.insert(key, (body.to_owned(), spans.to_vec(), Rc::clone(&parsed)));
        parsed
    })
}

/// Parses a whole body. Triple-backtick monospace is cut out
/// first, over the whole body, because its content may span
/// lines and everything inside it is literal; the text
/// between monospace runs parses line by line into blocks.
#[must_use]
pub(crate) fn parse_body(body: &str, spans: &[String]) -> Parsed {
    let mut blocks: Vec<Block> = Vec::new();
    let mut rest = body;
    loop {
        match mono_span(rest) {
            Some((start, content, end)) => {
                push_lines(&mut blocks, &rest[..start], spans, false);
                push_text_segment(
                    &mut blocks,
                    Segment { text: content.replace("\r\n", "\n"), style: Style::MONO, href: None },
                );
                rest = &rest[end..];
            }
            None => {
                push_lines(&mut blocks, rest, spans, true);
                break;
            }
        }
    }
    let links = blocks
        .iter()
        .flat_map(|block| block.segments())
        .filter_map(|segment| segment.href.clone())
        .collect();
    Parsed { blocks, links }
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

/// Appends one segment to the standing text block, opening
/// one when the last block is a quote or an item.
fn push_text_segment(blocks: &mut Vec<Block>, segment: Segment) {
    if segment.text.is_empty() {
        return;
    }
    match blocks.last_mut() {
        Some(Block::Text(segments)) => segments.push(segment),
        _ => blocks.push(Block::Text(vec![segment])),
    }
}

/// Parses the lines of one non-monospace chunk into blocks.
/// `tail` marks the body's last chunk: a trailing newline
/// there is a real empty line, while a chunk ending at a
/// monospace opener keeps its last line open for the mono
/// run to join.
fn push_lines(blocks: &mut Vec<Block>, chunk: &str, spans: &[String], tail: bool) {
    if chunk.is_empty() {
        return;
    }
    let mut lines: Vec<&str> = chunk.split('\n').collect();
    if !tail && chunk.ends_with('\n') {
        // The split's empty tail is the monospace run's line,
        // not an empty line of its own; the newline itself
        // still paints before the mono run.
        lines.pop();
        for (index, line) in lines.iter().enumerate() {
            push_line(blocks, line, spans, index > 0 || starts_new_line(blocks));
        }
        push_text_segment(blocks, Segment::plain("\n".to_owned()));
        return;
    }
    for (index, line) in lines.iter().enumerate() {
        push_line(blocks, line, spans, index > 0 || starts_new_line(blocks));
    }
}

/// Whether the next line starts below a standing block (so
/// it needs its newline or its own block) rather than
/// joining the standing text block's last line.
fn starts_new_line(blocks: &[Block]) -> bool {
    matches!(blocks.last(), Some(Block::Quote(_) | Block::Item { .. }))
}

fn push_line(blocks: &mut Vec<Block>, raw_line: &str, spans: &[String], new_line: bool) {
    let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
    if let Some(quote) = line.strip_prefix("> ") {
        if !quote.starts_with(' ') {
            blocks.push(Block::Quote(parse_inline(quote, spans)));
            return;
        }
    }
    if let Some((marker, item)) = list_item(line) {
        blocks.push(Block::Item { marker, segments: parse_inline(item, spans) });
        return;
    }
    if new_line && matches!(blocks.last(), Some(Block::Text(_))) {
        push_text_segment(blocks, Segment::plain("\n".to_owned()));
    }
    for segment in parse_inline(line, spans) {
        push_text_segment(blocks, segment);
    }
}

/// A list item line: `* ` or `- ` for a bullet, one or two
/// digits and `. ` for a numbered item, at the line's very
/// start with exactly one space after the marker, the WA
/// Web item regexes. The painted marker is the bullet glyph
/// or the author's own number; an empty item still stands.
fn list_item(line: &str) -> Option<(String, &str)> {
    for marker in ["* ", "- "] {
        if let Some(item) = line.strip_prefix(marker) {
            if !item.starts_with(' ') {
                return Some(("\u{2022}".to_owned(), item));
            }
            return None;
        }
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=2).contains(&digits) {
        if let Some(item) = line[digits..].strip_prefix(". ") {
            if !item.starts_with(' ') {
                return Some((line[..digits + 1].to_owned(), item));
            }
        }
    }
    None
}

/// Parses one line's inline formatting with the message's
/// resolved mention spans (each the full display text of one
/// mention, leading `@` included). Only a span paints as a
/// mention; unspanned `@` text is plain.
#[must_use]
pub(crate) fn parse_inline(text: &str, spans: &[String]) -> Vec<Segment> {
    let chars: Vec<char> = text.chars().collect();
    let mut span_chars: Vec<Vec<char>> = spans
        .iter()
        .map(|s| s.chars().collect())
        .filter(|s: &Vec<char>| s.len() > 1 && s[0] == '@')
        .collect();
    span_chars.sort_by_key(|s| std::cmp::Reverse(s.len()));
    let mut out = Vec::new();
    parse_run(&chars, &span_chars, Style::default(), 0, &mut out);
    out
}

const MAX_DEPTH: usize = 8;

/// Whether a marker at the edge of `chars[index]` stands on
/// a boundary: the neighbour outside the run is a line edge,
/// whitespace, or punctuation. Letters, digits and `_` bind
/// the marker into the word, so it stays literal.
fn boundary_before(chars: &[char], index: usize) -> bool {
    index == 0 || is_boundary(chars[index - 1])
}

fn boundary_after(chars: &[char], index: usize) -> bool {
    index >= chars.len() || is_boundary(chars[index])
}

fn is_boundary(c: char) -> bool {
    !c.is_alphanumeric() && c != '_'
}

fn parse_run(
    chars: &[char],
    spans: &[Vec<char>],
    base: Style,
    depth: usize,
    out: &mut Vec<Segment>,
) {
    let mut cur = String::new();
    let mut i = 0;
    while i < chars.len() {
        if let Some(next) = try_mention(chars, spans, i, base, out, &mut cur) {
            i = next;
            continue;
        }
        if let Some(next) = try_link(chars, i, base, out, &mut cur) {
            i = next;
            continue;
        }
        let marker = match chars[i] {
            '*' => Some((Style::BOLD, '*')),
            '_' => Some((Style::ITALIC, '_')),
            '~' => Some((Style::STRIKE, '~')),
            '`' => Some((Style::CODE, '`')),
            _ => None,
        };
        if let Some((flag, m)) = marker {
            if depth < MAX_DEPTH && !base.has(flag) && boundary_before(chars, i) {
                if let Some(end) = closing_marker(chars, i, m) {
                    flush(out, &mut cur, base);
                    let inner = &chars[i + 1..end];
                    if flag == Style::CODE {
                        out.push(Segment {
                            text: inner.iter().collect(),
                            style: base | flag,
                            href: None,
                        });
                    } else {
                        parse_run(inner, spans, base | flag, depth + 1, out);
                    }
                    i = end + 1;
                    continue;
                }
            }
        }
        cur.push(chars[i]);
        i += 1;
    }
    flush(out, &mut cur, base);
}

/// The closing marker for an opener at `open`: the first
/// later marker whose content is non-empty, hugs no space at
/// either end, and stands on a boundary after it. The
/// opener's own next character may not be a space or the
/// same marker, so `**` and `* spaced *` stay literal.
fn closing_marker(chars: &[char], open: usize, m: char) -> Option<usize> {
    let first = *chars.get(open + 1)?;
    if first.is_whitespace() || first == m {
        return None;
    }
    let mut end = open + 2;
    while end < chars.len() {
        if chars[end] == m && !chars[end - 1].is_whitespace() && boundary_after(chars, end + 1) {
            return Some(end);
        }
        end += 1;
    }
    None
}

fn flush(out: &mut Vec<Segment>, cur: &mut String, base: Style) {
    if !cur.is_empty() {
        out.push(Segment { text: std::mem::take(cur), style: base, href: None });
    }
}

/// A mention at `i`: a resolved span, longest first, on a
/// boundary before it and not running into a digit or word
/// character after it (WA Web matches its mentions map with
/// a not-a-digit guard, so `(@Alex)` paints and `@Alex2`
/// does not half-paint). No span, no mention.
fn try_mention(
    chars: &[char],
    spans: &[Vec<char>],
    i: usize,
    base: Style,
    out: &mut Vec<Segment>,
    cur: &mut String,
) -> Option<usize> {
    if chars[i] != '@' || spans.is_empty() || !boundary_before(chars, i) {
        return None;
    }
    let len = spans
        .iter()
        .find(|span| {
            chars[i..].starts_with(span.as_slice())
                && chars
                    .get(i + span.len())
                    .is_none_or(|next| !next.is_alphanumeric() && *next != '_')
        })
        .map(Vec::len)?;
    flush(out, cur, base);
    out.push(Segment {
        text: chars[i..i + len].iter().collect(),
        style: base | Style::MENTION,
        href: None,
    });
    Some(i + len)
}

/// A link at `i`, on a boundary, resolved to its href. The
/// scan is linear: one token walk, one bracket count.
fn try_link(
    chars: &[char],
    i: usize,
    base: Style,
    out: &mut Vec<Segment>,
    cur: &mut String,
) -> Option<usize> {
    if !boundary_before(chars, i) || chars[i] == '@' || (i > 0 && chars[i - 1] == '@') {
        return None;
    }
    // A cheap gate so most words never scan a token: a link
    // starts with a letter, a digit, or a phone `+`.
    if !chars[i].is_alphanumeric() && chars[i] != '+' {
        return None;
    }
    let (len, href) = link_at(chars, i)?;
    flush(out, cur, base);
    out.push(Segment {
        text: chars[i..i + len].iter().collect(),
        style: base | Style::LINK,
        href: Some(href),
    });
    Some(i + len)
}

/// The link starting at `start` as (painted length in chars,
/// href), or `None`. Trailing sentence punctuation, quotes
/// and unmatched closing brackets are not part of the link;
/// matched brackets stay in.
fn link_at(chars: &[char], start: usize) -> Option<(usize, String)> {
    if chars[start] == '+' {
        return phone_at(chars, start);
    }
    let mut end = start;
    while end < chars.len()
        && !chars[end].is_whitespace()
        && !matches!(chars[end], '<' | '>' | '"' | '\u{201c}' | '\u{201d}' | '`' | '|')
    {
        end += 1;
    }
    let mut len = end - start;
    // Trim trailing punctuation and quotes first, then
    // unmatched closers, then punctuation a closer exposed,
    // until the tail stands.
    loop {
        let before = len;
        while len > 0
            && matches!(
                chars[start + len - 1],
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
            )
        {
            len -= 1;
        }
        len = trim_unmatched_closers(chars, start, len);
        if len == before {
            break;
        }
    }
    if len == 0 {
        return None;
    }
    let token: String = chars[start..start + len].iter().collect();
    let href = href_for(&token)?;
    Some((len, href))
}

/// Drops closing brackets at the token's tail that no opener
/// inside the token matches, counting each pair once.
fn trim_unmatched_closers(chars: &[char], start: usize, mut len: usize) -> usize {
    let pairs = [('(', ')'), ('[', ']'), ('{', '}')];
    let mut counts = [(0isize, 0isize); 3];
    for &c in &chars[start..start + len] {
        for (index, &(open, close)) in pairs.iter().enumerate() {
            if c == open {
                counts[index].0 += 1;
            } else if c == close {
                counts[index].1 += 1;
            }
        }
    }
    while len > 0 {
        let last = chars[start + len - 1];
        let Some(index) = pairs.iter().position(|&(_, close)| close == last) else { break };
        if counts[index].1 > counts[index].0 {
            counts[index].1 -= 1;
            len -= 1;
        } else {
            break;
        }
    }
    len
}

/// An international phone number at `start`: `+`, then 7 to
/// 15 digits with single spaces or hyphens between digit
/// groups, ending on a digit. The href is `tel:` and the
/// digits alone.
fn phone_at(chars: &[char], start: usize) -> Option<(usize, String)> {
    let mut i = start + 1;
    let mut digits = String::new();
    let mut last_digit_end = start + 1;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_digit() {
            digits.push(c);
            i += 1;
            last_digit_end = i;
        } else if (c == ' ' || c == '-') && !digits.is_empty() {
            // A separator only counts between digit groups;
            // a doubled separator ends the number.
            if chars.get(i + 1).is_some_and(char::is_ascii_digit) {
                i += 1;
            } else {
                break;
            }
        } else {
            break;
        }
    }
    if !(7..=15).contains(&digits.len()) {
        return None;
    }
    if chars.get(last_digit_end).is_some_and(|c| c.is_alphanumeric()) {
        return None;
    }
    Some((last_digit_end - start, format!("tel:+{digits}")))
}

/// The href a token links to, or `None` when the token is
/// not a link: an http(s) or mailto scheme over a real
/// domain, an email address, or a bare domain (a `www.`
/// prefix included) with an optional port, path, query and
/// fragment. Bare domains and emails gain their scheme.
fn href_for(token: &str) -> Option<String> {
    let lower = token.to_ascii_lowercase();
    for scheme in ["https://", "http://"] {
        if let Some(rest) = lower.strip_prefix(scheme) {
            let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
            return valid_host(host).then(|| token.to_owned());
        }
    }
    if let Some(rest) = lower.strip_prefix("mailto:") {
        return valid_email(rest).then(|| token.to_owned());
    }
    if token.contains('@') {
        return valid_email(&lower).then(|| format!("mailto:{token}"));
    }
    let host = lower.split(['/', '?', '#']).next().unwrap_or(&lower);
    valid_host(host).then(|| format!("http://{token}"))
}

/// A host with an optional port: dotted labels ending on a
/// real TLD, the WA Web linkify domain rule. The TLD set is
/// the common generic names plus every two-letter country
/// code; the full IANA list WA Web ships is not vendored
/// here, so an exotic TLD does not linkify.
fn valid_host(host: &str) -> bool {
    let (name, port) = match host.rsplit_once(':') {
        Some((name, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
            (name, Some(port))
        }
        _ => (host, None),
    };
    if let Some(port) = port {
        // WA Web rejects a leading zero and anything past
        // the port range.
        if port.len() > 5 || port.starts_with('0') {
            return false;
        }
        if port.parse::<u32>().map_or(true, |value| value > 65535) {
            return false;
        }
    }
    let labels: Vec<&str> = name.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    let tld = labels[labels.len() - 1];
    if !is_tld(tld) {
        return false;
    }
    labels.iter().all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

fn is_tld(tld: &str) -> bool {
    if tld.len() == 2 {
        return tld.bytes().all(|b| b.is_ascii_alphabetic());
    }
    if tld.starts_with("xn--") {
        return tld.len() > 4;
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
    )
}

fn valid_email(token: &str) -> bool {
    let Some((local, host)) = token.split_once('@') else { return false };
    !local.is_empty()
        && !local.starts_with('.')
        && !local.ends_with('.')
        && local
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'%' | b'+' | b'-'))
        && valid_host(host)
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
        highlight.strikethrough = Some(StrikethroughStyle {
            thickness: px(1.0),
            color: Some(gpui::rgb_to_hsla(colors.text_primary.gpui())),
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

/// The rich text element for one body or caption at the
/// bubble body size. A click on a link run stops there and
/// reports the link's body-order index through `on_link`;
/// every other click passes to the bubble. The first link
/// block carries the link role, its label, a tab stop, and
/// Enter to open, the closest one `StyledText` gets to WA
/// Web's per-link anchors; later links in the same body
/// share that stop. No pointer cursor stands over the whole
/// text: GPUI styles the cursor per element, not per run,
/// so a link-only pointer waits on hitbox plumbing.
pub(crate) fn element(
    theme: Theme,
    id: impl Into<ElementId>,
    body: &str,
    spans: &[String],
    on_link: impl Fn(usize, &mut App) + 'static,
) -> Stateful<Div> {
    element_sized(
        theme,
        id,
        body,
        spans,
        theme.type_scale.body,
        theme.type_scale.leading_body,
        on_link,
    )
}

/// [`element`] at a caller's size and leading, for the quote
/// card's caption-sized preview.
pub(crate) fn element_sized(
    theme: Theme,
    id: impl Into<ElementId>,
    body: &str,
    spans: &[String],
    size: f32,
    leading: f32,
    on_link: impl Fn(usize, &mut App) + 'static,
) -> Stateful<Div> {
    let parsed = parse_cached(body, spans);
    let on_link: LinkHandler = Rc::new(on_link);
    let mut link_index = 0usize;
    let mut focus_placed = false;
    let mut root = div().id(id).flex().flex_col();
    for (block_index, block) in parsed.blocks.iter().enumerate() {
        let paint =
            BlockPaint { theme, size, leading, first_link: link_index, focus_here: !focus_placed };
        let (child, links_here) = block_element(paint, block_index, block, Rc::clone(&on_link));
        if links_here > 0 {
            focus_placed = true;
        }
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

/// How one block paints: the theme and type size it
/// inherits, where its links sit in body order, and whether
/// it carries the body's one link tab stop.
struct BlockPaint {
    theme: Theme,
    size: f32,
    leading: f32,
    first_link: usize,
    focus_here: bool,
}

/// One block's element and how many links it carries.
fn block_element(
    paint: BlockPaint,
    block_index: usize,
    block: &Block,
    on_link: LinkHandler,
) -> (Stateful<Div>, usize) {
    let BlockPaint { theme, size, leading, first_link, focus_here } = paint;
    let segments = block.segments();
    let mut text = String::new();
    let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    let mut mono_ranges: Vec<(Range<usize>, SharedString)> = Vec::new();
    let mut link_ranges: Vec<Range<usize>> = Vec::new();
    let mut link_labels: Vec<&str> = Vec::new();
    for segment in segments {
        let range = text.len()..text.len() + segment.text.len();
        text.push_str(&segment.text);
        if segment.style != Style::default() && !range.is_empty() {
            highlights.push((range.clone(), highlight(theme, segment.style)));
            if segment.style.has(Style::MONO) || segment.style.has(Style::CODE) {
                mono_ranges.push((range.clone(), SharedString::from(MONO_FAMILY)));
            }
        }
        if segment.href.is_some() {
            link_ranges.push(range);
            link_labels.push(&segment.text);
        }
    }
    let links_here = link_ranges.len();
    let styled =
        StyledText::new(text).with_highlights(highlights).with_font_family_overrides(mono_ranges);
    let layout = styled.layout().clone();
    let mut body_div = div()
        .id(("rich-body", block_index))
        .flex_1()
        .min_w(px(0.0))
        .text_size(px(size))
        .line_height(px(leading))
        .child(styled);
    if links_here > 0 {
        let click_link = Rc::clone(&on_link);
        body_div = body_div.on_click(move |event, _window, app| {
            // Only a point on a character counts: beside or
            // below the text the layout reports the closest
            // index as an error, and that click belongs to
            // the bubble, not to a link it merely nears.
            let Ok(index) = layout.index_for_position(event.position()) else { return };
            if let Some(link) = link_ranges.iter().position(|range| range.contains(&index)) {
                app.stop_propagation();
                click_link(first_link + link, app);
            }
        });
        if focus_here {
            let key_link = Rc::clone(&on_link);
            body_div = body_div
                .role(Role::Link)
                .aria_label(link_labels.join(", "))
                .tab_index(0)
                .on_key_down(move |event: &KeyDownEvent, _window, app| {
                    if event.keystroke.key == "enter" {
                        app.stop_propagation();
                        key_link(first_link, app);
                    }
                });
        }
    }
    let element = match block {
        Block::Text(_) => body_div,
        Block::Quote(_) => div()
            .id(("rich-quote", block_index))
            .flex()
            .my(px(2.0))
            .child(
                div()
                    .w(px(3.0))
                    .flex_none()
                    .rounded(px(1.0))
                    .bg(theme.colors.text_secondary.gpui()),
            )
            .child(body_div.pl(px(12.0)).text_color(theme.colors.text_secondary.gpui())),
        Block::Item { marker, .. } => {
            // The hanging gutter: a bullet hangs in WA Web's
            // 12 px, a number in its own width plus the gap,
            // and wrapped lines align under the item text.
            let gutter = if marker == "\u{2022}" { 12.0 } else { 12.0 + 8.0 * marker.len() as f32 };
            div()
                .id(("rich-item", block_index))
                .flex()
                .child(
                    div()
                        .w(px(gutter))
                        .flex_none()
                        .text_size(px(size))
                        .line_height(px(leading))
                        .child(SharedString::from(marker.clone())),
                )
                .child(body_div)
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
    fn unclosed_or_empty_markers_stay_literal() {
        for body in ["2 * 3 = 6 and *not closed", "a ** b", "_x", "`code"] {
            assert!(styled(body).is_empty(), "no styled run in {body:?}");
            assert_eq!(plain_text(body, &[]), body);
        }
    }

    #[test]
    fn lists_follow_whatsapp_markers() {
        let parsed = parse_body("* star\n- dash\n1. one\n12. twelve\n123. no\n0. zero", &[]);
        let markers: Vec<&str> = parsed
            .blocks
            .iter()
            .filter_map(|block| match block {
                Block::Item { marker, .. } => Some(marker.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(markers, vec!["\u{2022}", "\u{2022}", "1.", "12.", "0."]);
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
    fn mentions_paint_only_from_metadata_spans() {
        // No spans: every @word is plain ink.
        assert!(styled("hi @alex and @+6283333333333").is_empty());
        let spans = vec!["@Alex Example".to_owned(), "@+6283333333333".to_owned()];
        let parts = parse_inline("(@Alex Example) and @+6283333333333, not @alex", &spans);
        let mentions: Vec<&str> =
            parts.iter().filter(|p| p.style.has(Style::MENTION)).map(|p| p.text.as_str()).collect();
        assert_eq!(mentions, vec!["@Alex Example", "@+6283333333333"]);
        // Longest span wins whole; a span running into a word
        // character does not half-paint.
        let spans = vec!["@Samantha".to_owned(), "@Samantha Exampleton".to_owned()];
        let parts = parse_inline("@Samantha Exampleton ok", &spans);
        assert_eq!(parts[0].text, "@Samantha Exampleton");
        assert!(parse_inline("@Samantha2 ok", &spans).iter().all(|p| !p.style.has(Style::MENTION)));
    }

    #[test]
    fn linkify_matches_whatsapp_forms() {
        assert_eq!(links("see www.example.com/x."), vec!["http://www.example.com/x"]);
        assert_eq!(links("see example.com, ok"), vec!["http://example.com"]);
        assert_eq!(links("mail alex@example.co.id!"), vec!["mailto:alex@example.co.id"]);
        assert_eq!(links("call +62 851-9651-9731 ok"), vec!["tel:+6285196519731"]);
        assert_eq!(links("go https://example.com/a_(b))"), vec!["https://example.com/a_(b)"]);
        // Trailing quotes and brackets stay outside.
        assert_eq!(links("she said \"https://example.com/x\""), vec!["https://example.com/x"]);
        assert_eq!(links("see 'example.com/x'"), vec!["http://example.com/x"]);
        // No TLD, no link; a filename is not a domain.
        assert!(links("visit example today").is_empty());
        assert!(links("open report.pdf now").is_empty());
        assert!(links("version 1.2.3 out").is_empty());
        assert!(links("https://").is_empty());
        // A link in a quote or list resolves by body index.
        assert_eq!(
            links("> example.com\n- www.example.org"),
            vec!["http://example.com", "http://www.example.org"]
        );
        assert_eq!(link_href("a example.com b", &[], 0).as_deref(), Some("http://example.com"));
        assert_eq!(link_href("no links", &[], 0), None);
        // A mention display name carrying a domain is not a
        // link and does not shift the real link's index.
        let spans = vec!["@Alex example.com".to_owned()];
        assert_eq!(
            link_href("@Alex example.com see example.org", &spans, 0).as_deref(),
            Some("http://example.org")
        );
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
    fn bracket_heavy_urls_stay_linear_and_exact() {
        // The critic's probe shape: ten thousand unmatched
        // closers after a URL trim in one counting pass.
        let body = format!("https://example.com/x{}", ")".repeat(10_000));
        assert_eq!(links(&body), vec!["https://example.com/x"]);
        let body = format!("https://example.com/{}x", "(".repeat(10_000));
        assert_eq!(links(&body).len(), 1);
    }

    #[test]
    fn parse_cache_returns_the_same_parse() {
        let first = parse_cached("*hi* example.com", &[]);
        let second = parse_cached("*hi* example.com", &[]);
        assert!(Rc::ptr_eq(&first, &second));
    }
}

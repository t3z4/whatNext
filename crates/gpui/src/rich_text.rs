//! WhatsApp-style rich text for message bodies and captions.
//!
//! The grammar is the egui bubble's, ported rule for rule from
//! `crates/app/src/markdown.rs` so the two shells cannot drift:
//! `*bold*`, `_italic_`, `~strikethrough~`, `` `mono` `` and
//! triple-backtick blocks, `- `/`• `/`1. ` list items, `@mention`
//! tokens (a resolved multi-word span when the caller supplies
//! one, the `@+<digits>` number form, else one `@word` token),
//! and http(s) URLs at a word boundary as links. Deliberately
//! small, like WhatsApp itself: no headings and no nesting
//! beyond one level, so `*a _b_ c*` is one bold run whose inner
//! markers stay literal.
//!
//! Rendering is one GPUI [`StyledText`] over the rendered text
//! (markers dropped, list markers swapped for the painted
//! bullet or number, fence lines gone) with a highlight per
//! styled run and a font-family override per mono run, the
//! idiomatic gpui-ce rich text shape. Colors are the egui
//! bubble's tokens: mention and link ink is `tick_read`, the
//! mono ground is `bg_panel_alt`, a link carries the underline
//! that sets it apart from a mention in the same blue.
//!
//! Link clicks hit-test the laid-out text: the click's byte
//! index in the rendered text is exact by construction here,
//! so a link inside a list item or after a code block opens
//! too, where the egui bubble's offset mapping had to refuse
//! block-structured bodies. The caller receives the link's
//! index in body order and resolves the URL from the raw body
//! through [`link_url`], so the painted text never becomes the
//! thing handed to the system opener; the shell's external
//! allowlist still decides what may open. Copy paths keep
//! reading the raw body, markers and all, exactly as before.

use std::ops::Range;

use gpui::{
    div, prelude::*, px, App, Div, ElementId, FontStyle, FontWeight, HighlightStyle, SharedString,
    Stateful, StrikethroughStyle, StyledText, UnderlineStyle,
};

use crate::theme::Theme;

/// One run's style. At most one flag stands on a parsed run:
/// the grammar has no nesting, so a run is bold or italic or
/// struck or mono or a mention or a link, never two at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub mono: bool,
    pub mention: bool,
    pub link: bool,
}

/// One rendered run: its text (markers already dropped) and
/// the style it paints with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub text: String,
    pub style: Style,
}

impl Segment {
    fn plain(text: String) -> Self {
        Self { text, style: Style::default() }
    }
}

/// Parses one line's inline formatting, with the message's
/// resolved mention spans (each the full display text of one
/// mention, leading `@` included, e.g. `@Alex Example`). At an
/// `@` boundary a known span wins by longest match, so a
/// multi-word display name highlights whole instead of only
/// its first word; text the spans do not cover keeps the plain
/// single-token and number-form rules. The egui
/// `parse_mentions`, rule for rule.
#[must_use]
pub fn parse_inline(text: &str, spans: &[String]) -> Vec<Segment> {
    let chars: Vec<char> = text.chars().collect();
    // Longest first, as char vectors for direct comparison
    // against the text's own char vector.
    let mut span_chars: Vec<Vec<char>> = spans.iter().map(|s| s.chars().collect()).collect();
    span_chars.sort_by_key(|s| std::cmp::Reverse(s.len()));
    span_chars.retain(|s| s.len() > 1 && s[0] == '@');
    let mut out: Vec<Segment> = Vec::new();
    let mut cur = String::new();
    let mut i = 0;
    while i < chars.len() {
        if let Some(next) = try_mention(&chars, &span_chars, i, &mut out, &mut cur) {
            i = next;
            continue;
        }
        if let Some(next) = try_link(&chars, i, &mut out, &mut cur) {
            i = next;
            continue;
        }
        let c = chars[i];
        let marker = match c {
            '*' => Some((Style { bold: true, ..Style::default() }, '*')),
            '_' => Some((Style { italic: true, ..Style::default() }, '_')),
            '~' => Some((Style { strike: true, ..Style::default() }, '~')),
            '`' => Some((Style { mono: true, ..Style::default() }, '`')),
            _ => None,
        };
        if let Some((style, m)) = marker {
            // Find the closing marker with non-empty content between.
            if let Some(rel) = chars[i + 1..].iter().position(|&x| x == m) {
                let end = i + 1 + rel;
                let inner: String = chars[i + 1..end].iter().collect();
                if !inner.is_empty() && !inner.starts_with(' ') && !inner.ends_with(' ') {
                    flush_segment(&mut out, &mut cur);
                    out.push(Segment { text: inner, style });
                    i = end + 1;
                    continue;
                }
            }
        }
        cur.push(c);
        i += 1;
    }
    flush_segment(&mut out, &mut cur);
    out
}

/// The length in chars of the URL starting at `start`, or
/// `None` when the text there is not one: the scheme must be
/// http or https (any case) with at least one character
/// after it, the run ends at the next whitespace, trailing
/// sentence punctuation is not part of the URL, and a
/// closing bracket belongs to the URL only when it is
/// matched inside it. The same grammar the backend's URL
/// scan applies when it attaches a sent preview.
fn url_char_len(chars: &[char], start: usize) -> Option<usize> {
    let head: String = chars[start..].iter().take(8).collect::<String>().to_lowercase();
    let scheme_len = if head.starts_with("https://") {
        8
    } else if head.starts_with("http://") {
        7
    } else {
        return None;
    };
    let mut end = start;
    while end < chars.len() && !chars[end].is_whitespace() {
        end += 1;
    }
    let mut len = end - start;
    if len <= scheme_len {
        return None;
    }
    while len > scheme_len && matches!(chars[start + len - 1], '.' | ',' | ';' | ':' | '!' | '?') {
        len -= 1;
    }
    while len > scheme_len {
        let (open, close) = match chars[start + len - 1] {
            ')' => ('(', ')'),
            ']' => ('[', ']'),
            '}' => ('{', '}'),
            _ => break,
        };
        let span = &chars[start..start + len];
        let opens = span.iter().filter(|&&c| c == open).count();
        let closes = span.iter().filter(|&&c| c == close).count();
        if closes > opens {
            len -= 1;
        } else {
            break;
        }
    }
    if len <= scheme_len {
        return None;
    }
    Some(len)
}

/// Tries to parse a mention starting at `i` (a word-boundary
/// `@`): a resolved span (longest match), a `@+<digits>` phone
/// form, or a single `@word` token. Returns the index just
/// past the mention when one starts here, else None.
fn try_mention(
    chars: &[char],
    span_chars: &[Vec<char>],
    i: usize,
    out: &mut Vec<Segment>,
    cur: &mut String,
) -> Option<usize> {
    if chars[i] != '@' || !(i == 0 || chars[i - 1].is_whitespace()) {
        return None;
    }
    // A resolved span for this message, longest match:
    // the whole display name is the mention, however
    // many words it has.
    let span_len = span_chars
        .iter()
        .find(|s| {
            chars[i..].starts_with(s.as_slice())
                && chars.get(i + s.len()).is_none_or(|next| !next.is_alphanumeric() && *next != '_')
        })
        .map(Vec::len);
    if let Some(len) = span_len {
        flush_segment(out, cur);
        out.push(Segment {
            text: chars[i..i + len].iter().collect(),
            style: Style { mention: true, ..Style::default() },
        });
        return Some(i + len);
    }
    // Number form: `@+<digits>`, the way a phone mention
    // is written and the way the display fallback formats
    // one. The `+` is part of the mention; without this
    // rule the token scan below stops before it starts
    // and the number paints as raw text.
    if i + 2 < chars.len() && chars[i + 1] == '+' && chars[i + 2].is_ascii_digit() {
        let mut j = i + 2;
        while j < chars.len() && chars[j].is_ascii_digit() {
            j += 1;
        }
        flush_segment(out, cur);
        out.push(Segment {
            text: chars[i..j].iter().collect(),
            style: Style { mention: true, ..Style::default() },
        });
        return Some(j);
    }
    // Single token: `@word`.
    let mut j = i + 1;
    while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '_' || chars[j] == '.') {
        j += 1;
    }
    // A trailing dot is sentence punctuation, not part of
    // the name: "hi @alex." mentions @alex.
    while j > i + 1 && chars[j - 1] == '.' {
        j -= 1;
    }
    if j > i + 1 {
        flush_segment(out, cur);
        out.push(Segment {
            text: chars[i..j].iter().collect(),
            style: Style { mention: true, ..Style::default() },
        });
        return Some(j);
    }
    None
}

/// Tries to parse a link starting at `i` (an http(s) URL at a
/// word boundary). Returns the index just past the URL when
/// one starts here, else None.
fn try_link(chars: &[char], i: usize, out: &mut Vec<Segment>, cur: &mut String) -> Option<usize> {
    let c = chars[i];
    if (c == 'h' || c == 'H')
        && (i == 0
            || chars[i - 1].is_whitespace()
            || matches!(chars[i - 1], '(' | '[' | '{' | '"' | '\''))
    {
        if let Some(len) = url_char_len(chars, i) {
            flush_segment(out, cur);
            out.push(Segment {
                text: chars[i..i + len].iter().collect(),
                style: Style { link: true, ..Style::default() },
            });
            return Some(i + len);
        }
    }
    None
}

/// Pushes the pending plain segment, if any, and clears it:
/// the shared flush for the mention, link and marker arms.
fn flush_segment(out: &mut Vec<Segment>, cur: &mut String) {
    if !cur.is_empty() {
        out.push(Segment::plain(std::mem::take(cur)));
    }
}

/// The block structure of one line: WhatsApp's block syntax is
/// line-based (a fenced code block opens and closes on its own
/// line, a list item starts its line), so the body parser
/// classifies each line before the inline parser sees it.
#[derive(Debug, PartialEq, Eq)]
pub enum BlockLine<'a> {
    /// A normal line: inline formatting applies.
    Text(&'a str),
    /// One line inside a fenced code block: mono, no inline
    /// parsing, no marker characters.
    Code(&'a str),
    /// A list item: the marker to paint (a bullet, or the item's
    /// own number) and the item text, which still parses inline.
    Item(String, &'a str),
}

/// Classifies one line, tracking the fence state across lines.
/// A fence delimiter line (three or more backticks at the line's
/// start, an optional language tag after them) opens or closes
/// the state and renders nothing itself. The state records the
/// opening run's length: only a run at least that long closes
/// the block, so a three-backtick line inside a four-backtick
/// block stays literal code instead of ending the block early.
pub fn block_line<'a>(line: &'a str, in_fence: &mut Option<usize>) -> Option<BlockLine<'a>> {
    let trimmed = line.trim_start();
    let run = trimmed.bytes().take_while(|b| *b == b'`').count();
    if run >= 3 {
        match *in_fence {
            // A shorter run inside the block is code, not a
            // closing fence.
            Some(open) if run < open => {}
            Some(_) => {
                *in_fence = None;
                return None;
            }
            None => {
                // The run is stored whole: narrowing it to
                // a byte would wrap a 260-backtick opener
                // to 4, and a four-backtick line would then
                // close a block the opener never ended.
                *in_fence = Some(run);
                return None;
            }
        }
    }
    if in_fence.is_some() {
        return Some(BlockLine::Code(line));
    }
    for marker in ["- ", "• "] {
        if let Some(item) = trimmed.strip_prefix(marker) {
            return Some(BlockLine::Item("•  ".to_owned(), item));
        }
    }
    // An ordered item: one to three digits, a dot, a space.
    let digits = trimmed.len() - trimmed.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if (1..=3).contains(&digits) {
        if let Some(item) = trimmed[digits..].strip_prefix(". ") {
            return Some(BlockLine::Item(format!("{}  ", &trimmed[..digits + 1]), item));
        }
    }
    Some(BlockLine::Text(line))
}

/// Parses a whole body into rendered runs: block structure
/// first (fences, list items), inline formatting inside text
/// and item lines, code lines mono and literal. Rendered
/// lines join with a plain newline run, and a fence delimiter
/// never leaves a blank row behind, wherever it sits. The
/// egui `job_mentions` walk, minus the layout job.
#[must_use]
pub fn parse_body(text: &str, spans: &[String]) -> Vec<Segment> {
    let mut out: Vec<Segment> = Vec::new();
    let mut in_fence = None;
    let mut started = false;
    for raw_line in text.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let Some(block) = block_line(line, &mut in_fence) else { continue };
        if started {
            out.push(Segment::plain("\n".to_owned()));
        }
        started = true;
        match block {
            BlockLine::Code(code) => out.push(Segment {
                text: code.to_owned(),
                style: Style { mono: true, ..Style::default() },
            }),
            BlockLine::Item(marker, item) => {
                out.push(Segment::plain(marker));
                out.extend(parse_inline(item, spans));
            }
            BlockLine::Text(line) => out.extend(parse_inline(line, spans)),
        }
    }
    out
}

/// The rendered text of a body: the runs joined, markers
/// dropped. This is what paints; the raw body stays the
/// copy and wire form.
#[must_use]
pub fn rendered_text(segments: &[Segment]) -> String {
    segments.iter().map(|segment| segment.text.as_str()).collect()
}

/// The link runs of a parsed body as rendered byte ranges,
/// in body order. The index of a range here is the index
/// [`link_url`] resolves and the element reports on click.
#[must_use]
pub fn link_ranges(segments: &[Segment]) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut offset = 0;
    for segment in segments {
        let next = offset + segment.text.len();
        if segment.style.link {
            ranges.push(offset..next);
        }
        offset = next;
    }
    ranges
}

/// The URL of the body's `index`-th link, resolved from the
/// raw body with no mention spans (spans never move a link:
/// a mention run and a link run cannot overlap, and the
/// link grammar reads the same either way). `None` when the
/// body carries no such link, so a stale click opens
/// nothing.
#[must_use]
pub fn link_url(body: &str, index: usize) -> Option<String> {
    parse_body(body, &[])
        .into_iter()
        .filter(|segment| segment.style.link)
        .nth(index)
        .map(|segment| segment.text)
}

/// The platform monospace family. GPUI does not resolve the
/// generic `monospace` name, so the run names the family each
/// platform ships; a missing family falls back to the
/// inherited face and the mono ground still marks the run.
#[cfg(target_os = "macos")]
const MONO_FAMILY: &str = "Menlo";
#[cfg(target_os = "windows")]
const MONO_FAMILY: &str = "Consolas";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const MONO_FAMILY: &str = "DejaVu Sans Mono";

/// The highlight one styled run paints with, the egui
/// `style_format` mapping on this theme's tokens.
fn highlight(theme: Theme, style: Style) -> HighlightStyle {
    let colors = theme.colors;
    if style.mention {
        HighlightStyle {
            color: Some(gpui::rgb_to_hsla(colors.tick_read.gpui())),
            font_weight: Some(FontWeight::BOLD),
            ..HighlightStyle::default()
        }
    } else if style.link {
        HighlightStyle {
            color: Some(gpui::rgb_to_hsla(colors.tick_read.gpui())),
            underline: Some(UnderlineStyle {
                color: Some(gpui::rgb_to_hsla(colors.tick_read.gpui())),
                thickness: px(1.0),
                wavy: false,
            }),
            ..HighlightStyle::default()
        }
    } else if style.mono {
        HighlightStyle {
            background_color: Some(gpui::rgb_to_hsla(colors.bg_panel_alt.gpui())),
            ..HighlightStyle::default()
        }
    } else if style.bold {
        HighlightStyle { font_weight: Some(FontWeight::BOLD), ..HighlightStyle::default() }
    } else if style.italic {
        HighlightStyle { font_style: Some(FontStyle::Italic), ..HighlightStyle::default() }
    } else if style.strike {
        HighlightStyle {
            strikethrough: Some(StrikethroughStyle {
                thickness: px(1.0),
                color: Some(gpui::rgb_to_hsla(colors.text_primary.gpui())),
            }),
            ..HighlightStyle::default()
        }
    } else {
        HighlightStyle::default()
    }
}

/// The rich text element for one body or caption: the parsed
/// runs as one [`StyledText`] at the bubble body size and
/// leading, inheriting the bubble's text color. A click that
/// lands on a link run stops there and reports the link's
/// index through `on_link`; every other click passes through
/// to the bubble's own handler, so the message menu and the
/// media tile keep their taps. No resolved mention spans
/// stand in the GPUI model yet, so mentions paint by the
/// token and number-form rules; the span rule above is ready
/// for the day the model carries them.
pub fn element(
    theme: Theme,
    id: impl Into<ElementId>,
    body: &str,
    on_link: impl Fn(usize, &mut App) + 'static,
) -> Stateful<Div> {
    let segments = parse_body(body, &[]);
    let text = rendered_text(&segments);
    let links = link_ranges(&segments);
    let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    let mut mono_ranges: Vec<(Range<usize>, SharedString)> = Vec::new();
    let mut offset = 0;
    for segment in &segments {
        let range = offset..offset + segment.text.len();
        if segment.style != Style::default() && !range.is_empty() {
            highlights.push((range.clone(), highlight(theme, segment.style)));
            if segment.style.mono {
                mono_ranges.push((range, SharedString::from(MONO_FAMILY)));
            }
        }
        offset += segment.text.len();
    }
    let styled =
        StyledText::new(text).with_highlights(highlights).with_font_family_overrides(mono_ranges);
    let layout = styled.layout().clone();
    let mut element = div()
        .id(id)
        .text_size(px(theme.type_scale.body))
        .line_height(px(theme.type_scale.leading_body))
        .child(styled);
    if !links.is_empty() {
        element = element.cursor_pointer().on_click(move |event, _window, app| {
            // Only a point on a character counts: beside or
            // below the text the layout reports the closest
            // index as an error, and that click belongs to
            // the bubble, not to a link it merely nears.
            let Ok(index) = layout.index_for_position(event.position()) else { return };
            if let Some(link) = links.iter().position(|range| range.contains(&index)) {
                app.stop_propagation();
                on_link(link, app);
            }
        });
    }
    element
}

#[cfg(test)]
mod tests {
    use super::*;

    fn styled(body: &str) -> Vec<(&str, Style)> {
        // Leaks the segments so the tuples can borrow; test
        // bodies are small and the process is short lived.
        let segments: &'static [Segment] = Box::leak(parse_body(body, &[]).into_boxed_slice());
        segments
            .iter()
            .filter(|segment| segment.style != Style::default())
            .map(|segment| (segment.text.as_str(), segment.style))
            .collect()
    }

    #[test]
    fn parses_whatsapp_markers() {
        let parts = parse_inline("hello *world* and _italic_ ~strike~ `code` plain", &[]);
        let texts: Vec<&str> = parts.iter().map(|part| part.text.as_str()).collect();
        assert_eq!(
            texts,
            vec!["hello ", "world", " and ", "italic", " ", "strike", " ", "code", " plain"]
        );
        assert!(parts[1].style.bold);
        assert!(parts[3].style.italic);
        assert!(parts[5].style.strike);
        assert!(parts[7].style.mono);
    }

    #[test]
    fn showcase_body_parses_to_the_intended_spans() {
        // The demo showcase message, the egui test's body.
        let body =
            "The *gift exchange* draw is Friday: keep gifts under `300k`, a handmade one ~probably~ counts double.";
        let parts = parse_body(body, &[]);
        assert!(styled(body).contains(&("gift exchange", Style { bold: true, ..Style::default() })));
        assert!(styled(body).contains(&("300k", Style { mono: true, ..Style::default() })));
        assert!(styled(body).contains(&("probably", Style { strike: true, ..Style::default() })));
        // The runs tile the plain text exactly: no marker
        // characters survive, nothing is dropped or doubled.
        let expected: String = body.chars().filter(|c| !matches!(c, '*' | '`' | '~')).collect();
        assert_eq!(rendered_text(&parts), expected);
    }

    #[test]
    fn unclosed_or_empty_markers_stay_literal() {
        for body in ["2 * 3 = 6 and *not closed", "a ** b", "* spaced *", "_x", "`code"] {
            let parts = parse_inline(body, &[]);
            assert!(
                parts.iter().all(|part| part.style == Style::default()),
                "no styled run in {body:?}: {parts:?}"
            );
            assert_eq!(rendered_text(&parts), body);
        }
    }

    #[test]
    fn markers_do_not_nest() {
        // One level only, the WhatsApp rule: the outer run
        // wins whole and the inner markers stay literal.
        let parts = parse_inline("*a _b_ c* and *_both_*", &[]);
        assert_eq!(parts[0].text, "a _b_ c");
        assert!(parts[0].style.bold);
        assert_eq!(parts[2].text, "_both_");
        assert!(parts[2].style.bold);
        // A link inside a bold run is bold text, not a link;
        // a marker inside a link stays part of the URL.
        assert!(styled("*https://example.com*").iter().all(|(_, style)| !style.link));
        let parts = parse_inline("see https://example.com/a*b", &[]);
        let links: Vec<&str> =
            parts.iter().filter(|part| part.style.link).map(|part| part.text.as_str()).collect();
        assert_eq!(links, vec!["https://example.com/a*b"]);
    }

    #[test]
    fn url_in_plain_text_is_its_own_styled_segment() {
        let body = "Read this: https://example.com/city-guide, the guide is complete.";
        let parts = parse_inline(body, &[]);
        let link = parts.iter().find(|part| part.style.link).expect("the URL parses as a link");
        assert_eq!(link.text, "https://example.com/city-guide");
        assert_eq!(rendered_text(&parts), body);
    }

    #[test]
    fn url_needs_a_boundary_and_a_scheme() {
        for body in ["visit example.com today", "abchttps://example.com", "https://", "http://."] {
            let parts = parse_inline(body, &[]);
            assert!(
                parts.iter().all(|part| part.style == Style::default()),
                "no styled run in {body:?}: {parts:?}"
            );
        }
        // A bracket, quote or line start is a boundary, and
        // the scheme reads in any case.
        for body in ["(https://example.com)", "\"HTTPS://example.com\"", "x\nhttp://example.com"] {
            assert!(
                parse_body(body, &[]).iter().any(|part| part.style.link),
                "a link stands in {body:?}"
            );
        }
    }

    #[test]
    fn url_keeps_matched_brackets_and_drops_unmatched_ones() {
        let parts = parse_inline("(see https://example.com/a_(b))", &[]);
        let link = parts.iter().find(|part| part.style.link).expect("link segment");
        assert_eq!(link.text, "https://example.com/a_(b)");
        let parts = parse_inline("see https://example.com/x].", &[]);
        let link = parts.iter().find(|part| part.style.link).expect("link segment");
        assert_eq!(link.text, "https://example.com/x");
    }

    #[test]
    fn link_ranges_index_the_rendered_text() {
        // Markers drop before the link, so the range indexes
        // the rendered text, not the raw body; block lines
        // keep their links addressable the same way.
        let body = "*hi* see https://example.com/x now\n- https://example.com/y.";
        let segments = parse_body(body, &[]);
        let rendered = rendered_text(&segments);
        let ranges = link_ranges(&segments);
        assert_eq!(ranges.len(), 2);
        assert_eq!(&rendered[ranges[0].clone()], "https://example.com/x");
        assert_eq!(&rendered[ranges[1].clone()], "https://example.com/y");
        assert_eq!(link_url(body, 0).as_deref(), Some("https://example.com/x"));
        assert_eq!(link_url(body, 1).as_deref(), Some("https://example.com/y"));
        assert_eq!(link_url(body, 2), None);
        assert_eq!(link_url("no links here", 0), None);
    }

    #[test]
    fn parses_mentions() {
        let parts = parse_inline("@everyone meeting on *Thursday* ok", &[]);
        assert_eq!(parts[0].text, "@everyone");
        assert!(parts[0].style.mention);
        assert!(parts.iter().any(|part| part.style.bold && part.text == "Thursday"));
        // An @ inside a word (email-like) is not a mention.
        let parts = parse_inline("send it to a@b.id please", &[]);
        assert!(parts.iter().all(|part| !part.style.mention));
    }

    #[test]
    fn parses_full_multiword_mention_spans() {
        let spans = vec![
            "@Alexander Exampleton".to_owned(),
            "@Samantha Exampleton".to_owned(),
            "@+6283333333333".to_owned(),
        ];
        let parts =
            parse_inline("@Alexander Exampleton @+6283333333333 @Samantha Exampleton wokk", &spans);
        let mentions: Vec<&str> =
            parts.iter().filter(|part| part.style.mention).map(|part| part.text.as_str()).collect();
        assert_eq!(
            mentions,
            vec!["@Alexander Exampleton", "@+6283333333333", "@Samantha Exampleton"]
        );
        let parts = parse_inline("@+6283333333333", &spans);
        assert_eq!(parts.len(), 1);
        assert!(parts[0].style.mention);
    }

    #[test]
    fn mention_spans_match_longest_and_whole() {
        let spans = vec!["@Samantha".to_owned(), "@Samantha Exampleton".to_owned()];
        let parts = parse_inline("@Samantha Exampleton ok", &spans);
        assert_eq!(parts[0].text, "@Samantha Exampleton");
        assert!(parts[0].style.mention);
        let parts = parse_inline("@SamanthaExampleton ok", &spans);
        assert_eq!(parts[0].text, "@SamanthaExampleton");
    }

    #[test]
    fn parses_number_form_mentions() {
        let parts = parse_inline("@+6283333333333", &[]);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].text, "@+6283333333333");
        assert!(parts[0].style.mention);
        // Sentence punctuation after a mention stays plain.
        let parts = parse_inline("hi @alex. and @samantha...", &[]);
        let mentions: Vec<&str> =
            parts.iter().filter(|part| part.style.mention).map(|part| part.text.as_str()).collect();
        assert_eq!(mentions, vec!["@alex", "@samantha"]);
        let parts = parse_inline("a+b and a@b.id", &[]);
        assert!(parts.iter().all(|part| !part.style.mention));
    }

    #[test]
    fn unrecorded_multiword_text_is_not_extended() {
        // Without recorded spans only the first token tags:
        // multi-word highlighting is earned by a recorded
        // participant mention, never guessed from the text.
        let parts = parse_inline("@Alexander Exampleton wokk", &[]);
        let mentions: Vec<&str> =
            parts.iter().filter(|part| part.style.mention).map(|part| part.text.as_str()).collect();
        assert_eq!(mentions, vec!["@Alexander"]);
    }

    #[test]
    fn block_lines_classify_lists_and_fences() {
        let mut in_fence = None;
        assert_eq!(
            block_line("- milk", &mut in_fence),
            Some(BlockLine::Item("•  ".to_owned(), "milk"))
        );
        assert_eq!(
            block_line("• bread", &mut in_fence),
            Some(BlockLine::Item("•  ".to_owned(), "bread"))
        );
        assert_eq!(
            block_line("1. first", &mut in_fence),
            Some(BlockLine::Item("1.  ".to_owned(), "first"))
        );
        assert_eq!(
            block_line("12. twelfth", &mut in_fence),
            Some(BlockLine::Item("12.  ".to_owned(), "twelfth"))
        );
        assert_eq!(
            block_line("1.5 not a list", &mut in_fence),
            Some(BlockLine::Text("1.5 not a list"))
        );
        assert_eq!(block_line("-5 degrees", &mut in_fence), Some(BlockLine::Text("-5 degrees")));
        assert_eq!(block_line("plain", &mut in_fence), Some(BlockLine::Text("plain")));
        assert_eq!(block_line("```", &mut in_fence), None);
        assert!(in_fence.is_some());
        // Inside a fence, list markers are literal code.
        assert_eq!(
            block_line("- not a list", &mut in_fence),
            Some(BlockLine::Code("- not a list"))
        );
        assert_eq!(block_line("```rust", &mut in_fence), None);
        assert!(in_fence.is_none());
    }

    #[test]
    fn shorter_fences_stay_code_inside_a_longer_block() {
        let mut in_fence = None;
        assert_eq!(block_line("````", &mut in_fence), None);
        assert_eq!(in_fence, Some(4));
        assert_eq!(
            block_line("```", &mut in_fence),
            Some(BlockLine::Code("```")),
            "three backticks do not close a four-backtick block"
        );
        assert_eq!(
            block_line("$x$ stays literal", &mut in_fence),
            Some(BlockLine::Code("$x$ stays literal"))
        );
        assert_eq!(block_line("````", &mut in_fence), None);
        assert!(in_fence.is_none(), "the matching run closes the block");
        // A longer run closes too.
        let mut in_fence = None;
        assert_eq!(block_line("```", &mut in_fence), None);
        assert_eq!(block_line("`````", &mut in_fence), None);
        assert!(in_fence.is_none());
    }

    #[test]
    fn a_very_long_opener_keeps_its_whole_length() {
        let opener = "`".repeat(260);
        let mut in_fence = None;
        assert_eq!(block_line(&opener, &mut in_fence), None);
        assert_eq!(in_fence, Some(260));
        assert_eq!(
            block_line("````", &mut in_fence),
            Some(BlockLine::Code("````")),
            "four backticks do not close a 260-backtick block"
        );
        assert_eq!(block_line(&opener, &mut in_fence), None);
        assert!(in_fence.is_none(), "the matching run closes the block");
    }

    #[test]
    fn body_renders_lists_and_code_blocks() {
        let text = "groceries:\n- milk\n- *fresh* bread\n2. eggs\n```\nlet x = -1;\n```\ndone";
        let segments = parse_body(text, &[]);
        assert_eq!(
            rendered_text(&segments),
            "groceries:\n•  milk\n•  fresh bread\n2.  eggs\nlet x = -1;\ndone"
        );
        let code = segments.iter().find(|part| part.text == "let x = -1;").expect("code run");
        assert!(code.style.mono);
        // Inline formatting still applies inside list items,
        // and a link or mention inside a fence stays literal.
        assert!(segments.iter().any(|part| part.text == "fresh" && part.style.bold));
        let fenced = parse_body("```\nhttps://example.com @alex *x*\n```", &[]);
        assert_eq!(fenced.len(), 1);
        assert!(fenced[0].style.mono);
    }

    #[test]
    fn fence_at_the_edges_leaves_no_blank_rows() {
        assert_eq!(rendered_text(&parse_body("```\ncode\n```", &[])), "code");
        assert_eq!(rendered_text(&parse_body("plain\ntext", &[])), "plain\ntext");
        assert_eq!(rendered_text(&parse_body("```\n```", &[])), "");
        // Carriage returns ride off the line ends, the egui
        // walk, so a CRLF body renders like its LF twin.
        assert_eq!(rendered_text(&parse_body("a\r\n*b*", &[])), "a\nb");
    }
}

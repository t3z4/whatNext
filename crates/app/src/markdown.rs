//! WhatsApp-style inline formatting for message text.
//!
//! WhatsApp uses `*bold*`, `_italic_`, `~strikethrough~`, and `` `mono` ``
//! (plus triple-backtick blocks). This module parses that syntax into an
//! egui [`LayoutJob`] so bubbles can render it for real instead of
//! showing the raw markers. Deliberately small: no headings, no
//! nesting beyond one level, matching what WhatsApp itself does.
//! URLs are the one non-marker span: an http(s) run at a word
//! boundary parses to a link segment, painted in the accent
//! with an underline, and the bubble maps clicks on it to
//! opening the URL (see `link_segments`).

use std::sync::Arc;

use eframe::egui::{self, Color32, FontId, Galley, Stroke, TextFormat};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Style {
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) strike: bool,
    pub(crate) mono: bool,
    pub(crate) mention: bool,
    pub(crate) link: bool,
}

#[cfg(test)]
fn parse(text: &str) -> Vec<(String, Style)> {
    parse_mentions(text, &[])
}

/// Like [`parse`], with the message's resolved mention spans
/// (each the full display text of one mention, leading `@`
/// included, e.g. `@Alex Example` or `@+6281234567890`).
/// At an `@` boundary a known span wins by longest match, so a
/// multi-word display name highlights whole instead of only its
/// first word; text the spans do not cover keeps the plain
/// single-token and number-form rules.
pub(crate) fn parse_mentions(text: &str, spans: &[String]) -> Vec<(String, Style)> {
    let chars: Vec<char> = text.chars().collect();
    // Longest first, as char vectors for direct comparison
    // against the text's own char vector.
    let mut span_chars: Vec<Vec<char>> = spans.iter().map(|s| s.chars().collect()).collect();
    span_chars.sort_by_key(|s| std::cmp::Reverse(s.len()));
    span_chars.retain(|s| s.len() > 1 && s[0] == '@');
    let mut out: Vec<(String, Style)> = Vec::new();
    let mut cur = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if let Some(next) = try_mention(&chars, &span_chars, i, &mut out, &mut cur) {
            i = next;
            continue;
        }
        if let Some(next) = try_link(&chars, i, &mut out, &mut cur) {
            i = next;
            continue;
        }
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
                    flush_segment(&mut out, &mut cur, Style::default());
                    out.push((inner, style));
                    i = end + 1;
                    continue;
                }
            }
        }
        cur.push(c);
        i += 1;
    }
    flush_segment(&mut out, &mut cur, Style::default());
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
    out: &mut Vec<(String, Style)>,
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
        flush_segment(out, cur, Style::default());
        out.push((chars[i..i + len].iter().collect(), Style { mention: true, ..Style::default() }));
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
        flush_segment(out, cur, Style::default());
        out.push((chars[i..j].iter().collect(), Style { mention: true, ..Style::default() }));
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
        flush_segment(out, cur, Style::default());
        out.push((chars[i..j].iter().collect(), Style { mention: true, ..Style::default() }));
        return Some(j);
    }
    None
}

/// Tries to parse a link starting at `i` (an http(s) URL at a
/// word boundary). Returns the index just past the URL when
/// one starts here, else None.
fn try_link(
    chars: &[char],
    i: usize,
    out: &mut Vec<(String, Style)>,
    cur: &mut String,
) -> Option<usize> {
    let c = chars[i];
    if (c == 'h' || c == 'H')
        && (i == 0
            || chars[i - 1].is_whitespace()
            || matches!(chars[i - 1], '(' | '[' | '{' | '"' | '\''))
    {
        if let Some(len) = url_char_len(chars, i) {
            flush_segment(out, cur, Style::default());
            out.push((
                chars[i..i + len].iter().collect(),
                Style { link: true, ..Style::default() },
            ));
            return Some(i + len);
        }
    }
    None
}

/// Pushes the pending plain segment, if any, in the given
/// style, and clears it: the shared flush for the mention,
/// link and marker arms.
fn flush_segment(out: &mut Vec<(String, Style)>, cur: &mut String, style: Style) {
    if !cur.is_empty() {
        out.push((std::mem::take(cur), style));
    }
}

/// The URL spans of a body in RENDERED byte offsets: the
/// offsets index into the text of the layout job the bubble
/// paints, which is the body's parsed segments joined by
/// single newlines, exactly the walk `job_mentions` performs
/// line by line. Callers hit-test a click's cursor index
/// against these spans; the mapping is only exact for
/// bodies without block structure (see
/// `has_block_structure`), because fences drop lines and
/// list items swap their markers in the job text.
pub(crate) fn link_segments(text: &str, mention_spans: &[String]) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut line_start = 0usize;
    for (n, line) in text.split('\n').enumerate() {
        if n > 0 {
            line_start += 1;
        }
        let mut off = line_start;
        for (seg, style) in parse_mentions(line, mention_spans) {
            let next = off + seg.len();
            if style.link {
                out.push((off, next, seg));
            }
            off = next;
        }
        line_start += line.len();
    }
    out
}

/// Whether a body carries block structure (fences, list
/// markers, carriage returns): such bodies render through
/// job text whose offsets diverge from the parsed segments,
/// so span-based click mapping does not apply to them.
pub(crate) fn has_block_structure(text: &str) -> bool {
    if text.contains('\r') {
        return true;
    }
    let mut in_fence = None;
    text.split('\n')
        .any(|line| !matches!(block_line(line, &mut in_fence), Some(BlockLine::Text(_))))
}

/// The per-frame body path's job cache: a bubble
/// body is re-laid-out on every frame its row paints, and
/// building its LayoutJob re-parses the WhatsApp markers from
/// scratch each time. The job is a pure function of the body
/// text and the style inputs, so jobs are cached under
/// (message ID, body hash, style inputs) and reused while the
/// message's text stands. The cache is bounded: at the cap it
/// clears wholesale rather than evicting entry by entry,
/// because a full cache means the working set has moved on
/// (a long scroll) and the stale entries are worthless anyway.
/// Thread-local because layout happens on the UI thread only.
const JOB_CACHE_CAP: usize = 256;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct JobCacheKey {
    msg_id: u64,
    body_hash: u64,
    size_bits: u32,
    color: u32,
    code_bg: u32,
    mention_color: u32,
    leading_bits: u32,
    /// The resolved mention spans the job was built with:
    /// two bodies with the same text but different spans lay
    /// out differently, so the spans ride in the key.
    spans_hash: u64,
}

/// FNV fold of a mention span set, for [`JobCacheKey`].
fn spans_hash(spans: &[String]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for span in spans {
        for b in span.as_bytes() {
            hash ^= u64::from(*b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

thread_local! {
    static JOB_CACHE: std::cell::RefCell<std::collections::HashMap<JobCacheKey, egui::text::LayoutJob>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// The laid-out twin of the job cache: even with the job
/// cached, a steady frame cloned the whole `LayoutJob`
/// (body string and section table) for every painted bubble
/// and handed it to egui's font cache to hash and look up.
/// The galley itself is the answer the paint pass needs, so
/// it is cached under the job key plus the wrap width, the
/// display scale and the font epoch (the lazy color-emoji
/// install replaces the font definitions once, and a galley
/// laid out before it must not outlive it). Bounded like
/// the job cache, cleared wholesale at the cap.
const GALLEY_CACHE_CAP: usize = 128;

#[derive(PartialEq, Eq, Hash)]
struct GalleyCacheKey {
    job: JobCacheKey,
    wrap_bits: u32,
    scale_bits: u32,
    font_epoch: u64,
}

thread_local! {
    static GALLEY_CACHE: std::cell::RefCell<std::collections::HashMap<GalleyCacheKey, Arc<Galley>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn body_hash(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// The cache key of one bubble body job: the message, its
/// body hash and every style input the job is built from.
#[allow(clippy::too_many_arguments)]
fn job_cache_key(
    msg_id: u64,
    text: &str,
    size: f32,
    color: Color32,
    code_bg: Color32,
    mention_color: Color32,
    leading: Option<f32>,
    mention_spans: &[String],
) -> JobCacheKey {
    JobCacheKey {
        msg_id,
        body_hash: body_hash(text),
        size_bits: size.to_bits(),
        color: u32::from_be_bytes(color.to_srgba_unmultiplied()),
        code_bg: u32::from_be_bytes(code_bg.to_srgba_unmultiplied()),
        mention_color: u32::from_be_bytes(mention_color.to_srgba_unmultiplied()),
        leading_bits: leading.map_or(0, f32::to_bits),
        spans_hash: spans_hash(mention_spans),
    }
}

/// The cached twin of [`job`]: same output, but a repeat call
/// for the same message and unchanged body returns the stored
/// job instead of re-parsing.
#[allow(clippy::too_many_arguments)]
fn job_cached(
    msg_id: u64,
    text: &str,
    size: f32,
    color: Color32,
    code_bg: Color32,
    mention_color: Color32,
    leading: Option<f32>,
    mention_spans: &[String],
) -> egui::text::LayoutJob {
    let key =
        job_cache_key(msg_id, text, size, color, code_bg, mention_color, leading, mention_spans);
    JOB_CACHE.with(|cache| {
        if let Some(job) = cache.borrow().get(&key) {
            return job.clone();
        }
        let built = job_mentions(text, size, color, code_bg, mention_color, leading, mention_spans);
        let mut cache = cache.borrow_mut();
        if cache.len() >= JOB_CACHE_CAP {
            cache.clear();
        }
        cache.insert(key, built.clone());
        built
    })
}

/// The block structure of one line: WhatsApp's block syntax is
/// line-based (a fenced code block opens and closes on its own
/// line, a list item starts its line), so the job builder
/// classifies each line before the inline parser sees it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum BlockLine<'a> {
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
/// block stays literal code instead of ending the block early
/// (and letting the math gate read the lines after it as
/// formulas).
pub(crate) fn block_line<'a>(line: &'a str, in_fence: &mut Option<usize>) -> Option<BlockLine<'a>> {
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

fn job(
    text: &str,
    size: f32,
    color: Color32,
    code_bg: Color32,
    mention_color: Color32,
    leading: Option<f32>,
) -> egui::text::LayoutJob {
    job_mentions(text, size, color, code_bg, mention_color, leading, &[])
}

/// Like [`job`], with the message's resolved mention spans
/// (see [`parse_mentions`]).
#[allow(clippy::too_many_arguments)]
fn job_mentions(
    text: &str,
    size: f32,
    color: Color32,
    code_bg: Color32,
    mention_color: Color32,
    leading: Option<f32>,
    mention_spans: &[String],
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let plain = FontId::proportional(size);
    let mut in_fence = None;
    // Rows are separated by appending the newline before each
    // rendered line after the first, so a fence delimiter (which
    // renders nothing) never leaves a blank row behind, wherever
    // it sits.
    let mut started = false;
    for raw_line in text.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let Some(block) = block_line(line, &mut in_fence) else { continue };
        if started {
            job.append(
                "\n",
                0.0,
                TextFormat {
                    font_id: plain.clone(),
                    color,
                    line_height: leading,
                    ..Default::default()
                },
            );
        }
        started = true;
        match block {
            BlockLine::Code(code) => {
                job.append(
                    code,
                    0.0,
                    TextFormat {
                        font_id: FontId::monospace(size - 1.0),
                        color,
                        background: code_bg,
                        line_height: leading,
                        ..Default::default()
                    },
                );
            }
            BlockLine::Item(marker, item) => {
                job.append(
                    &marker,
                    0.0,
                    TextFormat {
                        font_id: plain.clone(),
                        color,
                        line_height: leading,
                        ..Default::default()
                    },
                );
                append_inline(
                    &mut job,
                    item,
                    size,
                    color,
                    code_bg,
                    mention_color,
                    leading,
                    mention_spans,
                );
            }
            BlockLine::Text(line) => {
                append_inline(
                    &mut job,
                    line,
                    size,
                    color,
                    code_bg,
                    mention_color,
                    leading,
                    mention_spans,
                );
            }
        }
    }
    // Direction arrives handled: callers pass the display
    // form of their text (core::bidi: Arabic reshaped into
    // contextual forms, paragraphs reordered into visual
    // order), so this job lays out strictly left to right
    // like every other. An earlier right-alignment shortcut
    // for RTL text lived here; it double-applied direction
    // once the real transform existed and broke the bubble
    // geometry, so it is gone.
    job
}

/// Appends one line's inline-parsed segments to the job.
#[allow(clippy::too_many_arguments)]
fn append_inline(
    job: &mut egui::text::LayoutJob,
    text: &str,
    size: f32,
    color: Color32,
    code_bg: Color32,
    mention_color: Color32,
    leading: Option<f32>,
    mention_spans: &[String],
) {
    for (segment, style) in parse_mentions(text, mention_spans) {
        job.append(
            &segment,
            0.0,
            style_format(style, size, color, code_bg, mention_color, leading),
        );
    }
}

/// The text format one parsed style paints with: the single
/// mapping the inline parser's segments render through, shared
/// with the math body layout (see `crate::latex`), which flows
/// the same segments around typeset formulas.
#[allow(clippy::too_many_arguments)]
pub(crate) fn style_format(
    style: Style,
    size: f32,
    color: Color32,
    code_bg: Color32,
    mention_color: Color32,
    leading: Option<f32>,
) -> TextFormat {
    if style.mention {
        TextFormat {
            font_id: crate::theme::bold(size),
            color: mention_color,
            line_height: leading,
            ..Default::default()
        }
    } else if style.link {
        // Links ride the mention accent with an underline:
        // the accent blue plus the rule under the run is
        // what sets a link apart from plain text and from
        // mentions (same blue, no rule) in the native client.
        TextFormat {
            font_id: FontId::proportional(size),
            color: mention_color,
            underline: Stroke::new(1.0, mention_color),
            line_height: leading,
            ..Default::default()
        }
    } else if style.mono {
        TextFormat {
            font_id: FontId::monospace(size - 1.0),
            color,
            background: code_bg,
            line_height: leading,
            ..Default::default()
        }
    } else if style.bold {
        TextFormat {
            font_id: crate::theme::bold(size),
            color,
            line_height: leading,
            ..Default::default()
        }
    } else if style.italic {
        TextFormat {
            font_id: crate::theme::oblique(size),
            color,
            line_height: leading,
            ..Default::default()
        }
    } else if style.strike {
        TextFormat {
            font_id: FontId::proportional(size),
            color,
            strikethrough: Stroke::new(1.0_f32, color),
            line_height: leading,
            ..Default::default()
        }
    } else {
        TextFormat {
            font_id: FontId::proportional(size),
            color,
            line_height: leading,
            ..Default::default()
        }
    }
}

/// Lays out `text` with WhatsApp formatting, wrapped at `wrap` pixels.
pub(crate) fn galley(
    ui: &egui::Ui,
    text: &str,
    size: f32,
    color: Color32,
    code_bg: Color32,
    mention_color: Color32,
    wrap: f32,
) -> Arc<Galley> {
    galley_leading(ui, text, size, color, code_bg, mention_color, wrap, None)
}

/// Like [`galley`], with an explicit line height (in points) for
/// every row: the bubble body text passes about 1.5x its font
/// size for the airier rounded-modern reading rhythm.
#[allow(clippy::too_many_arguments)]
pub(crate) fn galley_leading(
    ui: &egui::Ui,
    text: &str,
    size: f32,
    color: Color32,
    code_bg: Color32,
    mention_color: Color32,
    wrap: f32,
    leading: Option<f32>,
) -> Arc<Galley> {
    let mut layout = job(text, size, color, code_bg, mention_color, leading);
    layout.wrap.max_width = wrap;
    // Rows break at word boundaries (then dashes, then
    // punctuation), never inside a word that fits whole on a
    // line of its own: a mid-word split with no hyphen reads
    // as corruption. A single unbroken token longer than the
    // wrap (a long link, a pasted hash) still breaks, through
    // the break candidates' last-resort fallback, so it wraps
    // inside the bubble instead of overflowing it.
    layout.wrap.break_anywhere = false;
    ui.ctx().fonts_mut(|f| f.layout_job(layout))
}

/// Like [`galley_leading`], for a bubble body on the
/// per-frame paint path: the layout job comes from the
/// bounded cache in [`job_cached`], keyed by the message's ID
/// and body hash, so a steady frame does not re-parse a body
/// it has already laid out.
#[allow(clippy::too_many_arguments)]
pub(crate) fn galley_leading_for(
    ui: &egui::Ui,
    msg_id: u64,
    text: &str,
    size: f32,
    color: Color32,
    code_bg: Color32,
    mention_color: Color32,
    wrap: f32,
    leading: Option<f32>,
) -> Arc<Galley> {
    galley_leading_for_mentions(
        ui,
        msg_id,
        text,
        size,
        color,
        code_bg,
        mention_color,
        wrap,
        leading,
        &[],
    )
}

/// Like [`galley_leading_for`], with the message's resolved
/// mention spans (see [`parse_mentions`]): the bubble body
/// path passes the spans its message resolved to, so a
/// multi-word display name highlights whole.
#[allow(clippy::too_many_arguments)]
pub(crate) fn galley_leading_for_mentions(
    ui: &egui::Ui,
    msg_id: u64,
    text: &str,
    size: f32,
    color: Color32,
    code_bg: Color32,
    mention_color: Color32,
    wrap: f32,
    leading: Option<f32>,
    mention_spans: &[String],
) -> Arc<Galley> {
    let key = GalleyCacheKey {
        job: job_cache_key(
            msg_id,
            text,
            size,
            color,
            code_bg,
            mention_color,
            leading,
            mention_spans,
        ),
        wrap_bits: wrap.to_bits(),
        scale_bits: ui.ctx().pixels_per_point().to_bits(),
        font_epoch: crate::emoji_font::font_epoch(),
    };
    if let Some(galley) = GALLEY_CACHE.with(|cache| cache.borrow().get(&key).cloned()) {
        return galley;
    }
    let mut layout =
        job_cached(msg_id, text, size, color, code_bg, mention_color, leading, mention_spans);
    layout.wrap.max_width = wrap;
    layout.wrap.break_anywhere = false;
    let galley = ui.ctx().fonts_mut(|f| f.layout_job(layout));
    GALLEY_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.len() >= GALLEY_CACHE_CAP {
            cache.clear();
        }
        cache.insert(key, galley.clone());
    });
    galley
}

/// The single-line width of one message's formatted body,
/// measured with the message's resolved mention spans: the
/// measure must parse with the same spans the paint pass
/// uses, or the two would disagree on the body's width.
#[allow(clippy::too_many_arguments)]
pub(crate) fn measure_for_mentions(
    ui: &egui::Ui,
    msg_id: u64,
    text: &str,
    size: f32,
    color: Color32,
    code_bg: Color32,
    mention_color: Color32,
    mention_spans: &[String],
) -> f32 {
    galley_leading_for_mentions(
        ui,
        msg_id,
        text,
        size,
        color,
        code_bg,
        mention_color,
        f32::INFINITY,
        None,
        mention_spans,
    )
    .size()
    .x
}

#[cfg(test)]
#[path = "markdown_tests.rs"]
mod tests;

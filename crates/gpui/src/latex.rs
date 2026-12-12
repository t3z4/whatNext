//! Typeset math in Meta AI message bodies, the GPUI port of
//! the egui module (`crates/app/src/latex.rs`).
//!
//! Native rich responses carry LaTeX as a GenAI latex entity
//! (rendered image, text fallback), so typeset math is
//! native; this client flattens rich responses to text, so
//! this module recovers it from `$...$` / `$$...$$` (and
//! `\(...\)` / `\[...\]`) delimiters in the flattened body:
//! [`segment`] splits text and math, each formula typeset by
//! latex-rust (a pure Rust TeX box model over the STIX Two
//! Math face) and rasterized once into a cached
//! [`ImageSource`], and [`element`] flows the words of the
//! surrounding text around the formula images on shared
//! baselines, mirroring the line structure the egui math
//! path produces (same fence and list-item classification,
//! same WhatsApp inline styles through `rich_text`, same
//! leading). The conversation gate is the egui gate: only a
//! text body in a Meta AI chat reaches this module, and
//! only when [`has_math`] stands; every other body keeps
//! the ordinary rich text path untouched.
//!
//! Behavior notes, by design, as in egui:
//! - The message's stored text is never altered: copy and
//!   the context menu still work on the raw body, delimiters
//!   and all. Link taps and text selection are not
//!   registered for math bodies (the flow is word atoms,
//!   not one text layout); that is the accepted cost on
//!   this path, and only on this path.
//! - A formula latex-rust cannot typeset, or one past the
//!   raster budget, falls back to its raw source in the
//!   mono style: visibly code, never a fake render and
//!   never silently dropped. The fallback writes the dollar
//!   delimiters the egui path writes, whatever delimiter
//!   form the sender used; copy still reads the original.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{div, img, prelude::*, px, Div, ImageSource, ObjectFit};

use crate::model::MentionSpan;
use crate::rich_text;
use crate::theme::Theme;

/// One piece of a segmented body: a run of ordinary text, an
/// inline formula's TeX source, or a display formula's TeX
/// source (delimiters stripped in both math cases).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Segment {
    Text(String),
    Inline(String),
    Display(String),
}

impl Segment {
    /// The raw source a failed typeset falls back to, the
    /// egui spelling: dollar delimiters around the TeX.
    fn raw_source(&self) -> Option<String> {
        match self {
            Self::Text(_) => None,
            Self::Inline(tex) => Some(format!("${tex}$")),
            Self::Display(tex) => Some(format!("$${tex}$$")),
        }
    }
}

/// Whether a `$` may open an inline formula: the next
/// character must exist and not be whitespace, the currency
/// guard that keeps "$5 and $10" prose.
fn inline_open_ok(rest: &str) -> bool {
    rest.chars().next().is_some_and(|c| !c.is_whitespace())
}

/// Whether the `$` ending a candidate inline formula may
/// close it: the character before it is not whitespace and
/// the character after it is not a digit (the other half of
/// the currency guard).
fn inline_close_ok(before: char, after: Option<char>) -> bool {
    !before.is_whitespace() && after.is_none_or(|c| !c.is_ascii_digit())
}

/// Finds the closing `$` for an inline formula whose content
/// starts at byte `from` in `text`, on the same line.
fn find_inline_close(text: &str, from: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut i = from;
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => return None,
            b'\\' => {
                // An escaped character inside the formula
                // (a `\$` is content, never the closer).
                i += 2;
                continue;
            }
            b'$' => {
                let before = text[..i].chars().next_back().unwrap_or(' ');
                let after = text[i + 1..].chars().next();
                if i > from && inline_close_ok(before, after) {
                    return Some(i);
                }
                return None;
            }
            _ => i += 1,
        }
    }
    None
}

/// [`segment`] with each piece's byte range in the source,
/// so mention spans can shift into a text piece exactly.
fn segment_ranged(text: &str) -> Vec<(Segment, Range<usize>)> {
    let bytes = text.as_bytes();
    let mut out: Vec<(Segment, Range<usize>)> = Vec::new();
    let mut cur = String::new();
    let mut cur_start = 0usize;
    let mut i = 0usize;
    macro_rules! flush {
        () => {
            if !cur.is_empty() {
                out.push((Segment::Text(std::mem::take(&mut cur)), cur_start..i));
            }
        };
    }
    while i < bytes.len() {
        // `\[...\]` display and `\(...\)` inline.
        if bytes[i] == b'\\'
            && i + 1 < bytes.len()
            && (bytes[i + 1] == b'[' || bytes[i + 1] == b'(')
        {
            let display = bytes[i + 1] == b'[';
            let closer = if display { "\\]" } else { "\\)" };
            if let Some(rel) = text[i + 2..].find(closer) {
                let content = &text[i + 2..i + 2 + rel];
                if !content.trim().is_empty() {
                    flush!();
                    let end = i + 2 + rel + 2;
                    out.push((
                        if display {
                            Segment::Display(content.to_owned())
                        } else {
                            Segment::Inline(content.to_owned())
                        },
                        i..end,
                    ));
                    i = end;
                    cur_start = i;
                    continue;
                }
            }
            if cur.is_empty() {
                cur_start = i;
            }
            cur.push('\\');
            i += 1;
            continue;
        }
        if bytes[i] == b'\\' && i + 1 < bytes.len() && bytes[i + 1] == b'$' {
            if cur.is_empty() {
                cur_start = i;
            }
            cur.push('$');
            i += 2;
            continue;
        }
        if bytes[i] == b'$' {
            // `$$...$$` display first.
            if i + 1 < bytes.len() && bytes[i + 1] == b'$' {
                if let Some(rel) = text[i + 2..].find("$$") {
                    let content = &text[i + 2..i + 2 + rel];
                    if !content.trim().is_empty() {
                        flush!();
                        let end = i + 2 + rel + 2;
                        out.push((Segment::Display(content.to_owned()), i..end));
                        i = end;
                        cur_start = i;
                        continue;
                    }
                }
                if cur.is_empty() {
                    cur_start = i;
                }
                cur.push('$');
                i += 1;
                continue;
            }
            let rest = &text[i + 1..];
            if inline_open_ok(rest) {
                if let Some(close) = find_inline_close(text, i + 1) {
                    let content = &text[i + 1..close];
                    flush!();
                    out.push((Segment::Inline(content.to_owned()), i..close + 1));
                    i = close + 1;
                    cur_start = i;
                    continue;
                }
            }
            if cur.is_empty() {
                cur_start = i;
            }
            cur.push('$');
            i += 1;
            continue;
        }
        // Ordinary character: copy one full UTF-8 char.
        if cur.is_empty() {
            cur_start = i;
        }
        let ch_len = utf8_len(bytes[i]);
        cur.push_str(&text[i..i + ch_len]);
        i += ch_len;
    }
    flush!();
    out
}

/// Splits a body into text and math segments. Delimiters:
/// `$$...$$` and `\[...\]` are display, `$...$` and
/// `\(...\)` are inline; a `\$` is a literal dollar, never
/// a delimiter. An opener with no valid closer stays
/// literal text, so a stray dollar in prose renders as
/// prose.
pub(crate) fn segment(text: &str) -> Vec<Segment> {
    segment_ranged(text).into_iter().map(|(segment, _)| segment).collect()
}

fn utf8_len(first: u8) -> usize {
    match first {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        _ => 4,
    }
}

/// One classified source line, the egui markdown block
/// classification the math path flows by: fenced code
/// renders raw, a list item carries its marker, anything
/// else is text. The offset is where the content starts in
/// the line, for mention span shifting.
enum BlockLine<'a> {
    Code(&'a str),
    Item(String, &'a str, usize),
    Text(&'a str),
}

/// Classifies one line, tracking the fence state across
/// lines. A fence delimiter line (three or more backticks
/// at the line's start) opens or closes the block and
/// paints nothing itself.
fn block_line<'a>(line: &'a str, in_fence: &mut Option<usize>) -> Option<BlockLine<'a>> {
    let trimmed = line.trim_start();
    let indent = line.len() - trimmed.len();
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
                *in_fence = Some(run);
                return None;
            }
        }
    }
    if in_fence.is_some() {
        return Some(BlockLine::Code(line));
    }
    for marker in ["- ", "\u{2022} "] {
        if let Some(item) = trimmed.strip_prefix(marker) {
            return Some(BlockLine::Item("\u{2022}  ".to_owned(), item, indent + marker.len()));
        }
    }
    // An ordered item: one to three digits, a dot, a space.
    let digits = trimmed.len() - trimmed.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if (1..=3).contains(&digits) {
        if let Some(item) = trimmed[digits..].strip_prefix(". ") {
            return Some(BlockLine::Item(
                format!("{}  ", &trimmed[..digits + 1]),
                item,
                indent + digits + 2,
            ));
        }
    }
    Some(BlockLine::Text(line))
}

/// Whether a body carries any math segment (outside fenced
/// code, which renders raw): the gate for the whole math
/// path, beside the Meta AI chat gate the caller holds.
pub(crate) fn has_math(text: &str) -> bool {
    let mut in_fence = None;
    text.split('\n').any(|raw| {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        match block_line(line, &mut in_fence) {
            Some(BlockLine::Text(l)) | Some(BlockLine::Item(_, l, _)) => {
                segment(l).iter().any(|s| !matches!(s, Segment::Text(_)))
            }
            _ => false,
        }
    })
}

// ----------------------------------------------------------------
// Typeset rendering: formula -> cached image.

/// Raster supersampling: formulas render at three times the
/// point size and are drawn at the point size, so they stay
/// crisp on hidpi and merely downsampled at 1x.
const SUPER: f32 = 3.0;

/// The longest side, in pixels, one formula may rasterize
/// to (see [`render_math_uncached`]).
const MAX_MATH_RASTER_PX: f32 = 4096.0;

/// The most pixels, in total, one formula may rasterize to
/// (a 2048 by 2048 texture: 16 MiB of RGBA).
const MAX_MATH_RASTER_AREA_PX: f32 = 4_194_304.0;

struct Rendered {
    source: ImageSource,
    /// Draw size in points.
    width: f32,
    height: f32,
    /// Height above the baseline, in points.
    ascent: f32,
}

#[derive(PartialEq, Eq, Hash)]
struct MathKey {
    tex_hash: u64,
    display: bool,
    size_bits: u32,
    color: u32,
}

thread_local! {
    static MATH_CACHE: RefCell<HashMap<MathKey, Option<Rc<Rendered>>>> =
        RefCell::new(HashMap::new());
    static MATH_FONT: RefCell<Option<Option<latex_rust::MathFont>>> =
        const { RefCell::new(None) };
}

const MATH_CACHE_CAP: usize = 128;

fn body_hash(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn dim_pt(dim: &latex_rust::Dim) -> f32 {
    match dim.as_ratio() {
        Some((num, den)) if den != 0 => num as f32 / den as f32,
        _ => 0.0,
    }
}

/// Typesets one formula, or returns None when latex-rust
/// rejects it (the caller falls back to the raw source).
/// Results, failures included, are cached per formula,
/// style, size and color, so a steady frame re-typesets
/// nothing.
fn render_math(tex: &str, display: bool, size: f32, color: u32) -> Option<Rc<Rendered>> {
    let key = MathKey { tex_hash: body_hash(tex), display, size_bits: size.to_bits(), color };
    if let Some(hit) = MATH_CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return hit;
    }
    let built = render_math_uncached(tex, display, size, color);
    MATH_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        if cache.len() >= MATH_CACHE_CAP {
            cache.clear();
        }
        cache.insert(key, built.clone());
    });
    built
}

fn render_math_uncached(tex: &str, display: bool, size: f32, color: u32) -> Option<Rc<Rendered>> {
    MATH_FONT.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            *slot = Some(latex_rust::MathFont::stix_two_math().ok());
        }
        let font = slot.as_ref()?.as_ref()?;
        let size_dim = latex_rust::Dim::ratio((size * 1000.0) as i64, 1000);
        let style =
            if display { latex_rust::MathStyle::Display } else { latex_rust::MathStyle::Text };
        let ast = latex_rust::parse(tex).ok()?;
        let boxed = latex_rust::layout_with_em_size_pt(&ast, font, style, &size_dim).ok()?;
        // The box model measures in ems (a capital's height
        // comes back as a fraction of one em): points are
        // the em value times the em size.
        let width = dim_pt(&boxed.width) * size;
        let height = dim_pt(&boxed.height) * size;
        let depth = dim_pt(&boxed.depth) * size;
        if width <= 0.0 || height + depth <= 0.0 {
            return None;
        }
        // The raster budget, in pixels at the render's
        // supersampling (three pixels per point): one
        // formula renders into a single RGBA image, so an
        // unbounded layout (a very long flat formula, a
        // giant explicit space) would allocate and
        // rasterize an unbounded image on the layout path,
        // synchronously inside paint. The dependency bounds
        // nesting depth but exposes no raster-size limit of
        // its own, so the bound lives here: a formula past
        // it falls back to its raw source, the same fallback
        // an unparseable formula gets.
        let px_w = width * SUPER;
        let px_h = (height + depth) * SUPER;
        if !px_w.is_finite()
            || !px_h.is_finite()
            || px_w > MAX_MATH_RASTER_PX
            || px_h > MAX_MATH_RASTER_PX
            || px_w * px_h > MAX_MATH_RASTER_AREA_PX
        {
            return None;
        }
        let mut opts = latex_rust::PngOptions::new();
        opts.font_size_pt = size_dim;
        opts.dpi = latex_rust::Dim::from_i64((72.0 * SUPER) as i64);
        opts.display = display;
        let [_, r, g, b] = color.to_be_bytes();
        opts.color = latex_rust::Color::rgb(r, g, b);
        let png = latex_rust::latex_to_png(tex, font, &opts).ok()?;
        let decoded = image::load_from_memory(&png).ok()?.to_rgba8();
        let source =
            ImageSource::Render(Arc::new(gpui::RenderImage::new(vec![image::Frame::new(decoded)])));
        Some(Rc::new(Rendered { source, width, height: height + depth, ascent: height }))
    })
}

// ----------------------------------------------------------------
// Flow plan: word and formula atoms per source line.

/// One flow atom before paint: a styled word (WhatsApp
/// inline styles already parsed), a formula with its raw
/// fallback source, or a list marker.
#[derive(Debug, Clone, PartialEq)]
enum Atom {
    Word(rich_text::Segment),
    Formula { tex: String, display: bool, raw: String },
    Marker(String),
}

/// One planned row: a wrapping flow of atoms, a centered
/// display formula, a raw fenced-code line, or a blank
/// source line.
#[derive(Debug, Clone, PartialEq)]
enum Row {
    Flow(Vec<Atom>),
    Display(Atom),
    Code(String),
    Blank,
}

/// Splits one styled run into word atoms on spaces, the
/// egui flow's word grain: runs of spaces collapse into
/// the flow gap.
fn push_words(atoms: &mut Vec<Atom>, segment: &rich_text::Segment) {
    for word in segment.text.split(' ') {
        if word.is_empty() {
            continue;
        }
        atoms.push(Atom::Word(rich_text::Segment {
            text: word.to_owned(),
            style: segment.style,
            href: segment.href.clone(),
        }));
    }
}

/// The mention spans standing wholly inside `range`,
/// shifted to the range's own coordinates.
fn spans_in(spans: &[MentionSpan], range: Range<usize>) -> Vec<MentionSpan> {
    spans
        .iter()
        .filter(|span| span.range.start >= range.start && span.range.end <= range.end)
        .map(|span| {
            MentionSpan::new(
                span.text.clone(),
                span.range.start - range.start..span.range.end - range.start,
            )
        })
        .collect()
}

/// Flows one line's segments into rows: text through the
/// WhatsApp inline parser into word atoms, an inline
/// formula into a formula atom, and a display segment
/// closing the current flow for a centered row of its own,
/// the egui flow structure. `offset` is where the line
/// content starts in the body, for mention shifting.
fn flow_segments(
    rows: &mut Vec<Row>,
    flow: &mut Vec<Atom>,
    line: &str,
    offset: usize,
    spans: &[MentionSpan],
) {
    for (segment, range) in segment_ranged(line) {
        match segment {
            Segment::Text(text) => {
                let local = spans_in(spans, offset + range.start..offset + range.end);
                for run in rich_text::parse_inline(&text, &local) {
                    push_words(flow, &run);
                }
            }
            Segment::Inline(tex) => {
                let raw = Segment::Inline(tex.clone()).raw_source().unwrap_or_default();
                flow.push(Atom::Formula { tex, display: false, raw });
            }
            Segment::Display(tex) => {
                if !flow.is_empty() {
                    rows.push(Row::Flow(std::mem::take(flow)));
                }
                let raw = Segment::Display(tex.clone()).raw_source().unwrap_or_default();
                rows.push(Row::Display(Atom::Formula { tex, display: true, raw }));
            }
        }
    }
}

/// Plans a math body into rows, or returns None when the
/// body carries no math after all, so the caller keeps the
/// ordinary rich text path.
fn plan(body: &str, spans: &[MentionSpan]) -> Option<Vec<Row>> {
    let mut rows = Vec::new();
    let mut any_math = false;
    let mut in_fence = None;
    let mut offset = 0usize;
    for raw_line in body.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let line_offset = offset;
        offset += raw_line.len() + 1;
        let Some(block) = block_line(line, &mut in_fence) else {
            continue;
        };
        match block {
            BlockLine::Code(code) => {
                if code.is_empty() {
                    rows.push(Row::Blank);
                } else {
                    rows.push(Row::Code(code.to_owned()));
                }
            }
            BlockLine::Item(marker, item, item_offset) => {
                let mut flow = vec![Atom::Marker(marker)];
                flow_segments(&mut rows, &mut flow, item, line_offset + item_offset, spans);
                if !flow.is_empty() {
                    rows.push(Row::Flow(flow));
                }
            }
            BlockLine::Text(l) => {
                if l.is_empty() {
                    rows.push(Row::Blank);
                } else {
                    let mut flow = Vec::new();
                    flow_segments(&mut rows, &mut flow, l, line_offset, spans);
                    if !flow.is_empty() {
                        rows.push(Row::Flow(flow));
                    }
                }
            }
        }
    }
    for row in &rows {
        let atoms: &[Atom] = match row {
            Row::Flow(atoms) => atoms,
            Row::Display(atom) => std::slice::from_ref(atom),
            Row::Code(_) | Row::Blank => &[],
        };
        if atoms.iter().any(|atom| matches!(atom, Atom::Formula { .. })) {
            any_math = true;
        }
    }
    any_math.then_some(rows)
}

type PlanCache = HashMap<(u64, u64), Option<Rc<Vec<Row>>>>;

thread_local! {
    /// Planned rows per body and mention spans, so a bubble
    /// repainting every frame does not reparse; bounded by
    /// clearing whole at the cap, the egui layout cache's
    /// own rule.
    static PLAN_CACHE: RefCell<PlanCache> = RefCell::new(HashMap::new());
}

fn spans_hash(spans: &[MentionSpan]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for span in spans {
        for b in span.text.as_bytes() {
            hash ^= u64::from(*b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        hash ^= (span.range.start as u64) << 32 | span.range.end as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn plan_cached(body: &str, spans: &[MentionSpan]) -> Option<Rc<Vec<Row>>> {
    let key = (body_hash(body), spans_hash(spans));
    if let Some(hit) = PLAN_CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return hit;
    }
    let built = plan(body, spans).map(Rc::new);
    PLAN_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        if cache.len() >= MATH_CACHE_CAP {
            cache.clear();
        }
        cache.insert(key, built.clone());
    });
    built
}

// ----------------------------------------------------------------
// Paint: atoms on shared baselines.

/// One formula atom's element: the typeset image on the
/// text baseline (the wrapper's bottom padding is the
/// formula's descent, so baseline alignment puts the image
/// bottom one descent under the baseline, the egui
/// placement), scaled down whole when wider than the
/// bubble room, or the raw source as mono words when the
/// typeset fails.
fn formula_element(theme: Theme, tex: &str, display: bool, raw: &str, max_width: f32) -> Vec<Div> {
    let size = theme.type_scale.body;
    let leading = theme.type_scale.leading_body;
    match render_math(tex, display, size, theme.colors.text_primary.hex) {
        Some(rendered) => {
            let scale = if max_width > 0.0 && rendered.width > max_width {
                max_width / rendered.width
            } else {
                1.0
            };
            let width = rendered.width * scale;
            let height = rendered.height * scale;
            let descent = (rendered.height - rendered.ascent) * scale;
            vec![div().flex_none().pb(px(descent)).child(
                img(rendered.source.clone())
                    .w(px(width))
                    .h(px(height))
                    .object_fit(ObjectFit::Contain),
            )]
        }
        None => {
            let mut atoms = Vec::new();
            push_words(
                &mut atoms,
                &rich_text::Segment {
                    text: raw.to_owned(),
                    style: rich_text::Style::MONO,
                    href: None,
                },
            );
            atoms
                .iter()
                .map(|atom| match atom {
                    Atom::Word(word) => rich_text::styled_run(theme, word, size, leading),
                    _ => div(),
                })
                .collect()
        }
    }
}

fn atom_elements(theme: Theme, atom: &Atom, max_width: f32) -> Vec<Div> {
    let size = theme.type_scale.body;
    let leading = theme.type_scale.leading_body;
    match atom {
        Atom::Word(word) => vec![rich_text::styled_run(theme, word, size, leading)],
        Atom::Marker(marker) => vec![div()
            .flex_none()
            .text_size(px(size))
            .line_height(px(leading))
            .child(gpui::SharedString::from(marker.clone()))],
        Atom::Formula { tex, display, raw } => {
            formula_element(theme, tex, *display, raw, max_width)
        }
    }
}

/// The math body element for one Meta AI text message, or
/// None when the body carries no math after all. Words and
/// inline formulas flow and wrap on shared baselines;
/// a display formula takes a centered row of its own;
/// fenced code paints raw mono and a blank source line
/// keeps its leading. `max_width` is the bubble's inner
/// room: a formula wider than it scales down whole rather
/// than overflowing, the egui rule.
pub(crate) fn element(
    theme: Theme,
    body: &str,
    spans: &[MentionSpan],
    max_width: f32,
) -> Option<Div> {
    let rows = plan_cached(body, spans)?;
    let size = theme.type_scale.body;
    let leading = theme.type_scale.leading_body;
    // The flow gap between atoms: one prose space at the
    // body size, near enough the egui measured space.
    let gap = size * 0.28;
    let mut root = div().flex().flex_col();
    for row in rows.iter() {
        root = root.child(match row {
            Row::Blank => div().h(px(leading)),
            Row::Code(code) => rich_text::styled_run(
                theme,
                &rich_text::Segment {
                    text: code.clone(),
                    style: rich_text::Style::MONO,
                    href: None,
                },
                size,
                leading,
            ),
            Row::Display(atom) => {
                let mut centered = div()
                    .flex()
                    .flex_wrap()
                    .items_baseline()
                    .justify_center()
                    .gap_x(px(gap))
                    .w_full();
                for element in atom_elements(theme, atom, max_width) {
                    centered = centered.child(element);
                }
                centered
            }
            Row::Flow(atoms) => {
                let mut flow = div().flex().flex_wrap().items_baseline().gap_x(px(gap));
                for atom in atoms {
                    for element in atom_elements(theme, atom, max_width) {
                        flow = flow.child(element);
                    }
                }
                flow
            }
        });
    }
    Some(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<&'static str> {
        segment(text)
            .iter()
            .map(|s| match s {
                Segment::Text(_) => "text",
                Segment::Inline(_) => "inline",
                Segment::Display(_) => "display",
            })
            .collect()
    }

    #[test]
    fn plain_text_is_one_text_segment() {
        assert_eq!(segment("hello world"), vec![Segment::Text("hello world".to_owned())]);
    }

    #[test]
    fn inline_math_splits_out_with_its_source() {
        let segs = segment("Bernoulli: $P + \\frac{1}{2}\\rho v^2$ tetap");
        assert_eq!(
            kinds("Bernoulli: $P + \\frac{1}{2}\\rho v^2$ tetap"),
            vec!["text", "inline", "text"]
        );
        assert_eq!(segs[1], Segment::Inline("P + \\frac{1}{2}\\rho v^2".to_owned()));
    }

    #[test]
    fn display_math_in_both_delimiter_forms() {
        assert_eq!(segment("$$E = mc^2$$"), vec![Segment::Display("E = mc^2".to_owned())]);
        assert_eq!(segment("\\[E = mc^2\\]"), vec![Segment::Display("E = mc^2".to_owned())]);
        assert_eq!(segment("\\(x+1\\)"), vec![Segment::Inline("x+1".to_owned())]);
    }

    #[test]
    fn currency_and_unclosed_dollars_stay_prose() {
        assert_eq!(kinds("It costs $5 and $10 total"), vec!["text"]);
        assert_eq!(kinds("a lone $ here"), vec!["text"]);
        assert_eq!(kinds("unclosed $x + y"), vec!["text"]);
        assert_eq!(kinds("price is $5"), vec!["text"]);
    }

    #[test]
    fn an_escaped_dollar_is_a_literal_dollar() {
        assert_eq!(segment("costs \\$5 flat"), vec![Segment::Text("costs $5 flat".to_owned())]);
    }

    #[test]
    fn adjacent_formulas_and_text_interleave() {
        assert_eq!(kinds("$x$ and $y$"), vec!["inline", "text", "inline"]);
        assert_eq!(kinds("$x$$y$"), vec!["inline", "inline"]);
    }

    #[test]
    fn has_math_gates_on_real_segments() {
        assert!(has_math("Pegas: $T = 2\\pi\\sqrt{m/k}$"));
        assert!(!has_math("no math here, just $5"));
        assert!(!has_math("```\n$x$\n```"));
        assert!(has_math("- item $x$"));
        assert!(!has_math(""));
    }

    #[test]
    fn plan_flows_words_formulas_and_display_rows() {
        let rows = plan("Energy $E = mc^2$ holds\n$$\\int_0^1 x\\,dx = \\frac{1}{2}$$\ndone", &[])
            .expect("math plan");
        assert_eq!(rows.len(), 3);
        let Row::Flow(atoms) = &rows[0] else { panic!("first row flows") };
        assert!(matches!(&atoms[0], Atom::Word(word) if word.text == "Energy"));
        assert!(matches!(
            &atoms[1],
            Atom::Formula { tex, display: false, raw } if tex == "E = mc^2" && raw == "$E = mc^2$"
        ));
        assert!(matches!(
            &rows[1],
            Row::Display(Atom::Formula { display: true, raw, .. })
                if raw == "$$\\int_0^1 x\\,dx = \\frac{1}{2}$$"
        ));
        // No math, no plan: the caller keeps rich text.
        assert!(plan("plain $5 prose", &[]).is_none());
        assert!(plan("```\n$x$\n```", &[]).is_none());
    }

    #[test]
    fn plan_keeps_fenced_code_raw_beside_math() {
        let rows = plan("```\n$x$\n```\nreal $y$", &[]).expect("math plan");
        assert!(matches!(&rows[0], Row::Code(code) if code == "$x$"));
        assert!(matches!(&rows[1], Row::Flow(_)));
    }

    #[test]
    fn raw_fallback_keeps_dollar_delimiters() {
        // The fallback spelling is the egui one whatever
        // delimiter form arrived; the stored body itself is
        // never rewritten, so copy keeps the original.
        assert_eq!(Segment::Inline("x+1".to_owned()).raw_source().as_deref(), Some("$x+1$"));
        assert_eq!(
            Segment::Display("E=mc^2".to_owned()).raw_source().as_deref(),
            Some("$$E=mc^2$$")
        );
        assert_eq!(Segment::Text("x".to_owned()).raw_source(), None);
    }

    #[test]
    fn an_ordinary_formula_typesets_with_positive_extents() {
        let rendered = render_math("\\frac{1}{2}\\rho v^2", false, 16.0, 0x0a_0a0a)
            .expect("ordinary formula renders");
        assert!(rendered.width > 0.0);
        assert!(rendered.height > 0.0);
        assert!(rendered.ascent > 0.0 && rendered.ascent <= rendered.height);
        let display = render_math("\\sum_{i=1}^{n} i", true, 16.0, 0x0a_0a0a)
            .expect("display formula renders");
        assert!(display.width > 0.0 && display.height > 0.0);
    }

    /// A formula whose raster would exceed the per-formula
    /// budget falls back to raw source instead of allocating
    /// an unbounded image on the paint path, while an
    /// ordinary formula of the same shape still renders.
    #[test]
    fn an_oversized_formula_falls_back_to_raw_source() {
        let giant = "1+".repeat(2000) + "1";
        assert!(
            render_math(&giant, false, 16.0, 0x0a_0a0a).is_none(),
            "a two-thousand-term sum must not rasterize"
        );
        assert!(
            render_math("\\frac{1}", false, 16.0, 0x0a_0a0a).is_none(),
            "an unparseable formula falls back to raw source"
        );
        assert!(
            render_math("1+1+1", false, 16.0, 0x0a_0a0a).is_some(),
            "the same shape at ordinary size still renders"
        );
    }
}

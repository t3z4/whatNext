//! Search-term highlighting on chat rows: while the chat
//! list search carries a query, the matching substring of a
//! row's title and preview paints in the accent colour, the
//! way WhatsApp Web and the desktop app mark why a row
//! matched. Only the painted (already ellipsized) text is
//! marked, so a match cut off by the ellipsis simply does
//! not paint.

use eframe::egui::{self, FontId, Pos2};

/// The spans of `text` that match `query`, as
/// `(byte_range, is_match)` pairs covering the whole text in
/// order. Matching is case-insensitive and non-overlapping;
/// a multi-word query marks every word, in whichever order
/// the words appear in the text, mirroring the word-by-word
/// search that surfaced the row. An empty query matches
/// nothing. Comparison runs over lowercased chars so byte
/// ranges always land on the original text's char
/// boundaries.
pub(crate) fn highlight_spans(text: &str, query: &str) -> Vec<(std::ops::Range<usize>, bool)> {
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
    for token in query.split_whitespace() {
        ranges.extend(match_ranges(text, token));
    }
    if ranges.is_empty() {
        return vec![(0..text.len(), false)];
    }
    ranges.sort_by_key(|range| range.start);
    // Overlapping and adjacent word matches form one
    // marked run, so a query whose words share letters
    // paints as a single highlight.
    let mut merged: Vec<std::ops::Range<usize>> = Vec::new();
    for range in ranges {
        if let Some(last) = merged.last_mut().filter(|last| range.start <= last.end) {
            last.end = last.end.max(range.end);
        } else {
            merged.push(range);
        }
    }
    let mut spans = Vec::new();
    let mut span_start = 0usize;
    for range in merged {
        if range.end <= span_start {
            continue;
        }
        let start = range.start.max(span_start);
        if span_start < start {
            spans.push((span_start..start, false));
        }
        spans.push((start..range.end, true));
        span_start = range.end;
    }
    if span_start < text.len() {
        spans.push((span_start..text.len(), false));
    }
    spans
}

/// The byte ranges of `text` that match one query word,
/// case-insensitively and non-overlapping.
fn match_ranges(text: &str, query: &str) -> Vec<std::ops::Range<usize>> {
    if query.is_empty() || text.is_empty() {
        return Vec::new();
    }
    let text_chars: Vec<(usize, char)> = text.char_indices().collect();
    let query_chars: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    let mut ranges = Vec::new();
    let mut i = 0usize;
    while i < text_chars.len() {
        // Match over lowercased chars, consuming whole text
        // chars: a char whose lowercase expands (the dotted
        // capital I folds to two chars) matches as one span,
        // where a fixed window of query-length text chars
        // either missed it or ended the span a char late.
        let mut folded: Vec<char> = Vec::new();
        let mut consumed = 0usize;
        while i + consumed < text_chars.len() && folded.len() < query_chars.len() {
            folded.extend(text_chars[i + consumed].1.to_lowercase());
            consumed += 1;
        }
        let matches = consumed > 0
            && folded.len() >= query_chars.len()
            && folded[..query_chars.len()] == query_chars[..];
        if matches {
            let match_start = text_chars[i].0;
            let match_end = text_chars.get(i + consumed).map_or(text.len(), |(byte, _)| *byte);
            ranges.push(match_start..match_end);
            i += consumed;
        } else {
            i += 1;
        }
    }
    ranges
}

/// Paints `text` left-aligned at `pos`, with query matches
/// in `accent` and the rest in `base`. Returns the painted
/// rect, like `Painter::text`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_highlighted(
    ui: &egui::Ui,
    painter: &egui::Painter,
    pos: Pos2,
    text: &str,
    font: FontId,
    base: egui::Color32,
    accent: egui::Color32,
    query: &str,
) -> egui::Rect {
    let mut x = pos.x;
    let mut rect = egui::Rect::from_min_size(pos, egui::Vec2::ZERO);
    for (range, is_match) in highlight_spans(text, query) {
        let span = &text[range];
        if span.is_empty() {
            continue;
        }
        let color = if is_match { accent } else { base };
        let span_rect =
            painter.text(Pos2::new(x, pos.y), egui::Align2::LEFT_CENTER, span, font.clone(), color);
        x +=
            ui.ctx().fonts_mut(|f| f.layout_no_wrap(span.to_owned(), font.clone(), color).size().x);
        rect = rect.union(span_rect);
    }
    rect
}

#[cfg(test)]
mod tests {
    use super::highlight_spans;

    #[test]
    fn spans_mark_case_insensitive_matches() {
        assert_eq!(highlight_spans("Emma Wilson", "emma"), vec![(0..4, true), (4..11, false)]);
        assert_eq!(
            highlight_spans("the the", "THE"),
            vec![(0..3, true), (3..4, false), (4..7, true)]
        );
    }

    #[test]
    fn spans_mark_every_query_word_in_text_order() {
        assert_eq!(
            highlight_spans("Mike Johnson", "johnson mike"),
            vec![(0..4, true), (4..5, false), (5..12, true)]
        );
        // Overlapping words merge into one marked run.
        assert_eq!(highlight_spans("Emma", "em mma"), vec![(0..4, true)]);
    }

    #[test]
    fn spans_without_a_match_cover_the_text_once() {
        assert_eq!(highlight_spans("Emma", "zz"), vec![(0..4, false)]);
        assert_eq!(highlight_spans("Emma", "  "), vec![(0..4, false)]);
        assert_eq!(highlight_spans("", "emma"), vec![(0..0, false)]);
    }

    #[test]
    fn spans_match_chars_whose_lowercase_expands() {
        // The dotted capital I lowercases to two chars: the
        // whole char is the match span, never a span ending
        // inside it or a char past it.
        let text = "İstanbul";
        assert_eq!(highlight_spans(text, "i̇"), vec![(0..2, true), (2..9, false)]);
        assert_eq!(highlight_spans(text, "İ"), vec![(0..2, true), (2..9, false)]);
        assert_eq!(highlight_spans("aİb", "i̇b"), vec![(0..1, false), (1..4, true)]);
    }

    #[test]
    fn spans_stay_on_char_boundaries() {
        // Multi-byte chars before and inside the match: the
        // ranges must slice the original text cleanly.
        let text = "Café Über";
        for (range, _) in highlight_spans(text, "über") {
            assert!(text.get(range).is_some());
        }
        assert_eq!(highlight_spans(text, "fé"), vec![(0..2, false), (2..5, true), (5..11, false)]);
    }
}

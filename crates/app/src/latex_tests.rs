//! Tests for the LaTeX renderer (split from latex.rs).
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
}

/// A formula whose raster would exceed the per-formula
/// budget falls back to raw source instead of allocating
/// an unbounded texture on the layout path, while an
/// ordinary formula of the same shape still renders.
#[test]
fn an_oversized_formula_falls_back_to_raw_source() {
    let ctx = egui::Context::default();
    let giant = "1+".repeat(2000) + "1";
    assert!(
        render_math(&ctx, &giant, false, 15.0, Color32::BLACK).is_none(),
        "a two-thousand-term sum must not rasterize"
    );
    assert!(
        render_math(&ctx, "1+1+1", false, 15.0, Color32::BLACK).is_some(),
        "the same shape at ordinary size still renders"
    );
}

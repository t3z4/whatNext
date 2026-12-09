use super::block_line;
use super::job;
use super::link_segments;
use super::parse;
use super::parse_mentions;
use super::BlockLine;
use super::Style;
use eframe::egui::{Color32, FontFamily};

/// The body of the demo showcase message (showcase chat):
/// one bubble mixing every WhatsApp span, `*bold*`, `` `mono` ``
/// and `~strike~`.
fn showcase_body() -> String {
    for chat in core::model::demo_chats() {
        if let Some(msg) = core::model::demo_messages_for(chat.id)
            .into_iter()
            .find(|m| m.body.contains("probably"))
        {
            return msg.body;
        }
    }
    panic!("the demo showcase message exists");
}

#[test]
fn showcase_message_parses_to_the_intended_spans() {
    let body = showcase_body();
    let parts = parse(&body);
    let styled: Vec<(&str, Style)> = parts
        .iter()
        .map(|(t, s)| (t.as_str(), *s))
        .filter(|(_, s)| *s != Style::default())
        .collect();
    assert!(styled.contains(&("gift exchange", Style { bold: true, ..Style::default() })));
    assert!(styled.contains(&("300k", Style { mono: true, ..Style::default() })));
    assert!(styled.contains(&("probably", Style { strike: true, ..Style::default() })));
    // The spans tile the plain text exactly: no marker
    // characters survive, and no character is dropped,
    // doubled or reordered.
    let plain: String = parts.iter().map(|(t, _)| t.as_str()).collect();
    let expected: String = body.chars().filter(|c| !matches!(c, '*' | '`' | '~')).collect();
    assert_eq!(plain, expected);
}

#[test]
fn url_in_plain_text_is_its_own_styled_segment() {
    // A URL in a message body is a link, not plain text:
    // it parses to its own segment in a non-default style,
    // and trailing sentence punctuation stays outside it
    // (owner report, 6 Dec 2026: links rendered as dead
    // strings).
    let body = "Read this: https://example.com/city-guide, the guide is complete.";
    let parts = parse(body);
    let (text, style) = parts
        .iter()
        .find(|(t, _)| t.contains("example.com"))
        .expect("the URL parses as its own segment");
    assert_eq!(text, "https://example.com/city-guide");
    assert_ne!(*style, Style::default(), "the URL segment carries the link style");
    // The segments still tile the input exactly.
    let plain: String = parts.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(plain, body);
}

#[test]
fn url_needs_a_boundary_and_a_scheme() {
    // No scheme, no link: a bare host stays plain text,
    // and a scheme in the middle of a word is not a link
    // either (the scan only starts at a boundary).
    for body in ["visit example.com today", "abchttps://example.com"] {
        let parts = parse(body);
        assert!(
            parts.iter().all(|(_, s)| *s == Style::default()),
            "no styled segment in {body:?}: {parts:?}"
        );
    }
}

#[test]
fn url_keeps_matched_brackets_and_drops_unmatched_ones() {
    // The closing bracket of a parenthesized URL is the
    // sentence's, not the link's; a bracket pair inside
    // the URL stays whole.
    let parts = parse("(see https://example.com/a_(b))");
    let (text, style) =
        parts.iter().find(|(_, s)| s.link).expect("the URL parses as a link segment");
    assert_eq!(text, "https://example.com/a_(b)");
    assert!(style.link);
}

#[test]
fn link_segments_index_the_rendered_text() {
    // For a marker-free body the rendered job text is the
    // body itself, so each span must slice its own URL
    // out of the body, across lines too.
    let body = "first line\nsee https://example.com/x now, and https://example.com/y.";
    let spans = link_segments(body, &[]);
    assert_eq!(spans.len(), 2);
    for (start, end, url) in &spans {
        assert_eq!(&body[*start..*end], url.as_str());
    }
    assert_eq!(spans[0].2, "https://example.com/x");
    assert_eq!(spans[1].2, "https://example.com/y");
}

/// The union of the solid triangles of one colour in a row
/// mesh. Backgrounds and strike/underline lines tessellate
/// as solid (single-uv) triangles, unlike textured glyph
/// quads, so this isolates exactly what is painted for them.
fn solid_union(
    mesh: &eframe::egui::Mesh,
    color: eframe::egui::Color32,
) -> Option<eframe::egui::Rect> {
    let mut union: Option<eframe::egui::Rect> = None;
    for tri in mesh.indices.as_chunks::<3>().0 {
        let vs = [
            mesh.vertices[tri[0] as usize],
            mesh.vertices[tri[1] as usize],
            mesh.vertices[tri[2] as usize],
        ];
        if vs.iter().all(|v| v.color == color && v.uv == vs[0].uv) {
            for v in vs {
                match &mut union {
                    None => union = Some(eframe::egui::Rect::from_min_max(v.pos, v.pos)),
                    Some(r) => r.extend_with(v.pos),
                }
            }
        }
    }
    union
}

/// The struck word in the showcase message
/// must not render overlapped: the layout contract
/// that keeps it clean is pinned here at the two widths the
/// bubble paints this body at on a 1440x900 desktop (the
/// measure-pass cap and the final inner width once the
/// bubble hugs its rows): glyphs never advance over a
/// neighbour, the strike is a single thin band spanning
/// exactly the struck word and sitting in the middle of its
/// line box, and the mono background covers exactly its own
/// span.
#[test]
fn showcase_strike_band_covers_exactly_the_struck_word() {
    let body = showcase_body();
    let ctx = eframe::egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let input = eframe::egui::RawInput {
        screen_rect: Some(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(1440.0, 900.0),
        )),
        ..Default::default()
    };
    let text_color = eframe::egui::Color32::WHITE;
    let code_bg = eframe::egui::Color32::from_gray(60);
    let mut checked = 0;
    let mut out = ctx.run_pass(input, |ctx| {
        eframe::egui::Area::new(eframe::egui::Id::unique("markdown-layout-test")).show(ctx, |ui| {
            for wrap in [602.0, 585.0] {
                let galley = super::galley_leading(
                    ui,
                    &body,
                    crate::theme::TEXT_BODY,
                    text_color,
                    code_bg,
                    eframe::egui::Color32::BLUE,
                    wrap,
                    Some(crate::theme::TEXT_BODY * 1.5),
                );
                assert_eq!(galley.rows.len(), 2, "showcase wraps to two rows at {wrap}");
                for row in &galley.rows {
                    for pair in row.glyphs.windows(2) {
                        let end = pair[0].pos.x + pair[0].advance_width;
                        assert!(
                            pair[1].pos.x >= end - 1.01,
                            "glyph {:?} starts at {:.2}, over the advance of {:?} ending at {:.2}",
                            pair[1].chr,
                            pair[1].pos.x,
                            pair[0].chr,
                            end
                        );
                    }
                }
                let row =
                    galley.rows.iter().find(|r| r.text().contains("probably")).expect("row with the struck word");
                // The whole message is ASCII, so the byte
                // offset of the word is its glyph offset.
                let text: String = row.glyphs.iter().map(|g| g.chr).collect();
                let start = text.find("probably").expect("word in row");
                let word = &row.glyphs[start..start + "probably".len()];
                let span = (word[0].pos.x, word[word.len() - 1].max_x());
                let band = solid_union(&row.visuals.mesh, text_color).expect("strike band tessellated");
                assert!(
                    (band.left() - span.0).abs() <= 2.0,
                    "band starts at {:.1}, word at {:.1}",
                    band.left(),
                    span.0
                );
                assert!(
                    (band.right() - span.1).abs() <= 2.0,
                    "band ends at {:.1}, word at {:.1}",
                    band.right(),
                    span.1
                );
                assert!(band.height() <= 2.0, "strike band is one thin line, got {:.1} tall", band.height());
                let (top, bottom) = word.iter().fold((f32::MAX, f32::MIN), |(t, b), g| {
                    let r = g.logical_rect();
                    (t.min(r.top()), b.max(r.bottom()))
                });
                let mid = band.center().y;
                assert!(
                    mid >= top + (bottom - top) * 0.25 && mid <= top + (bottom - top) * 0.75,
                    "strike at {mid:.1} sits in the middle of the word's line box {top:.1}..{bottom:.1}"
                );
                let first = &galley.rows[0];
                let text0: String = first.glyphs.iter().map(|g| g.chr).collect();
                let mstart = text0.find("300k").expect("mono span in first row");
                let mono = &first.glyphs[mstart..mstart + "300k".len()];
                let mspan = (mono[0].pos.x, mono[mono.len() - 1].max_x());
                let bg = solid_union(&first.visuals.mesh, code_bg).expect("mono background tessellated");
                assert!(
                    (bg.left() - mspan.0).abs() <= 2.5 && (bg.right() - mspan.1).abs() <= 2.5,
                    "mono background {:.1}..{:.1} covers its span {:.1}..{:.1}",
                    bg.left(),
                    bg.right(),
                    mspan.0,
                    mspan.1
                );
                checked += 1;
            }
        });
    });
    out.textures_delta.clear();
    assert_eq!(checked, 2);
}

/// The job cache key's body hash must be stable for the
/// same body and move for a different one, or the cache
/// would serve one message's layout for another's text.
#[test]
fn body_hash_is_stable_and_text_sensitive() {
    assert_eq!(super::body_hash("hello *world*"), super::body_hash("hello *world*"));
    assert_ne!(super::body_hash("hello *world*"), super::body_hash("hello *there*"));
    assert_ne!(super::body_hash(""), super::body_hash("x"));
}

#[test]
fn parses_mentions() {
    let parts = parse("@everyone meeting on *Thursday* ok");
    assert_eq!(parts[0].0, "@everyone");
    assert!(parts[0].1.mention);
    assert!(parts.iter().any(|p| p.1.bold && p.0 == "Thursday"));
    // An @ inside a word (email-like) is not a mention.
    let parts = parse("send it to a@b.id please");
    assert!(parts.iter().all(|p| !p.1.mention));
}

/// The owner evidence, end to end at this layer: the
/// substituted body of a group message whose mentions
/// resolved to multi-word display names (suffix and
/// punctuation included) plus one number-form mention.
/// Every mention highlights whole; the trailing plain word
/// does not.
#[test]
fn parses_full_multiword_mention_spans() {
    let spans = vec![
        "@Alexander Exampleton".to_owned(),
        "@Samantha Exampleton".to_owned(),
        "@+6283333333333".to_owned(),
    ];
    let parts =
        parse_mentions("@Alexander Exampleton @+6283333333333 @Samantha Exampleton wokk", &spans);
    let mentions: Vec<&str> = parts.iter().filter(|p| p.1.mention).map(|p| p.0.as_str()).collect();
    assert_eq!(mentions, vec!["@Alexander Exampleton", "@+6283333333333", "@Samantha Exampleton"]);
    // The whole message is one number-form mention.
    let parts = parse_mentions("@+6283333333333", &spans);
    assert_eq!(parts.len(), 1);
    assert!(parts[0].1.mention);
}

/// Longest match wins when one resolved name prefixes
/// another, and a span only matches where it stands whole:
/// a name that merely prefixes the text's next word does
/// not swallow it.
#[test]
fn mention_spans_match_longest_and_whole() {
    let spans = vec!["@Samantha".to_owned(), "@Samantha Exampleton".to_owned()];
    let parts = parse_mentions("@Samantha Exampleton ok", &spans);
    assert_eq!(parts[0].0, "@Samantha Exampleton");
    assert!(parts[0].1.mention);
    let parts = parse_mentions("@SamanthaExampleton ok", &spans);
    assert_eq!(parts[0].0, "@SamanthaExampleton");
}

/// A number-form mention highlights with no span knowledge
/// at all: the `@+<digits>` form is how a phone mention is
/// written, and it used to paint as raw text because the
/// token scan rejected the `+`.
#[test]
fn parses_number_form_mentions() {
    let parts = parse("@+6283333333333");
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].0, "@+6283333333333");
    assert!(parts[0].1.mention);
    let parts = parse("cc @+6283333333333 wokk");
    assert!(parts.iter().any(|p| p.1.mention && p.0 == "@+6283333333333"));
    // Sentence punctuation after a mention stays plain.
    let parts = parse("hi @alex. and @samantha...");
    let mentions: Vec<&str> =
        parts.iter().filter(|p| p.1.mention).map(|p| p.0.as_str()).collect();
    assert_eq!(mentions, vec!["@alex", "@samantha"]);
    // A bare `+` or an @ inside a word is still not a mention.
    let parts = parse("a+b and a@b.id");
    assert!(parts.iter().all(|p| !p.1.mention));
}

/// Without recorded spans, a multi-word name is NOT
/// extended: only the first token tags, exactly as before.
/// Multi-word highlighting is earned by a recorded
/// participant mention, never guessed from the text.
#[test]
fn unrecorded_multiword_text_is_not_extended() {
    let parts = parse("@Alexander Exampleton wokk");
    let mentions: Vec<&str> = parts.iter().filter(|p| p.1.mention).map(|p| p.0.as_str()).collect();
    assert_eq!(mentions, vec!["@Alexander"]);
}

#[test]
fn parses_whatsapp_markers() {
    let parts = parse("hello *world* and _italic_ ~strike~ `code` plain");
    let texts: Vec<&str> = parts.iter().map(|p| p.0.as_str()).collect();
    assert_eq!(
        texts,
        vec!["hello ", "world", " and ", "italic", " ", "strike", " ", "code", " plain"]
    );
    assert!(parts[1].1.bold);
    assert!(parts[3].1.italic);
    assert!(parts[5].1.strike);
    assert!(parts[7].1.mono);
}

#[test]
fn unclosed_or_empty_markers_stay_literal() {
    let parts = parse("2 * 3 = 6 and *not closed");
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].1, Style::default());
}

fn section_text(
    job: &eframe::egui::text::LayoutJob,
    section: &eframe::egui::text::LayoutSection,
) -> String {
    job.text[section.byte_range.start.0..section.byte_range.end.0].to_string()
}

fn job_text(job: &eframe::egui::text::LayoutJob) -> String {
    job.sections.iter().map(|section| section_text(job, section)).collect()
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
    assert_eq!(block_line("- not a list", &mut in_fence), Some(BlockLine::Code("- not a list")));
    assert_eq!(block_line("```rust", &mut in_fence), None);
    assert!(in_fence.is_none());
}

/// A shorter fence inside a longer block stays code: a
/// three-backtick line inside a four-backtick block does
/// not close it, so the lines after it (a `$x$` among
/// them) still render as literal code, never as math.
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
    assert_eq!(
        block_line("$x$ is math again", &mut in_fence),
        Some(BlockLine::Text("$x$ is math again"))
    );
    // A longer run closes too: the close needs at least
    // the opening length, not exactly it.
    let mut in_fence = None;
    assert_eq!(block_line("```", &mut in_fence), None);
    assert_eq!(block_line("`````", &mut in_fence), None);
    assert!(in_fence.is_none());
}

/// A very long opener keeps its whole length: a
/// 260-backtick opener narrowed to a byte would wrap
/// to 4, and a four-backtick line would then close a
/// block the opener never ended, letting the math gate
/// read the lines after it as formulas.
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
    assert_eq!(
        block_line("$x$ stays literal", &mut in_fence),
        Some(BlockLine::Code("$x$ stays literal"))
    );
    assert_eq!(block_line(&opener, &mut in_fence), None);
    assert!(in_fence.is_none(), "the matching run closes the block");
    assert_eq!(
        block_line("$x$ is math again", &mut in_fence),
        Some(BlockLine::Text("$x$ is math again"))
    );
}

#[test]
fn job_renders_lists_and_code_blocks() {
    let text = "groceries:\n- milk\n- *fresh* bread\n2. eggs\n```\nlet x = -1;\n```\ndone";
    let job = job(text, 14.0, Color32::WHITE, Color32::from_gray(40), Color32::LIGHT_BLUE, None);
    assert_eq!(job_text(&job), "groceries:\n•  milk\n•  fresh bread\n2.  eggs\nlet x = -1;\ndone");
    // The code line is one monospace section on the code
    // background; the fence delimiters never appear.
    let code =
        job.sections.iter().find(|s| section_text(&job, s) == "let x = -1;").expect("code section");
    assert_eq!(code.format.font_id.family, FontFamily::Monospace);
    assert_eq!(code.format.background, Color32::from_gray(40));
    // Inline formatting still applies inside list items.
    let fresh =
        job.sections.iter().find(|s| section_text(&job, s) == "fresh").expect("bold section");
    assert_eq!(fresh.format.font_id.family, FontFamily::Name("bold".into()));
}

#[test]
fn job_fence_at_the_edges_leaves_no_blank_rows() {
    let fenced = job(
        "```\ncode\n```",
        14.0,
        Color32::WHITE,
        Color32::from_gray(40),
        Color32::LIGHT_BLUE,
        None,
    );
    assert_eq!(job_text(&fenced), "code");
    let plain =
        job("plain\ntext", 14.0, Color32::WHITE, Color32::from_gray(40), Color32::LIGHT_BLUE, None);
    assert_eq!(job_text(&plain), "plain\ntext");
}

/// Lays out `body` the way a bubble paints it (same size,
/// same leading, same wrap) inside a throwaway pass.
fn bubble_galley(body: &str, wrap: f32) -> std::sync::Arc<eframe::egui::Galley> {
    let ctx = eframe::egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let input = eframe::egui::RawInput {
        screen_rect: Some(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(1440.0, 900.0),
        )),
        ..Default::default()
    };
    let mut galley = None;
    let mut out = ctx.run_pass(input, |ctx| {
        eframe::egui::Area::new(eframe::egui::Id::unique("wrap-test")).show(ctx, |ui| {
            galley = Some(super::galley_leading(
                ui,
                body,
                crate::theme::TEXT_BODY,
                eframe::egui::Color32::WHITE,
                eframe::egui::Color32::from_gray(60),
                eframe::egui::Color32::BLUE,
                wrap,
                Some(crate::theme::TEXT_BODY * 1.5),
            ));
        });
    });
    out.textures_delta.clear();
    galley.expect("galley laid out")
}

/// The shipped bubble split "install" across rows
/// ("inst" / "all") because the wrap allowed a break at any
/// character. Rows must break at word boundaries: joining
/// the trailing fragment of one row with the leading
/// fragment of the next must never rebuild a word that
/// would have fitted whole inside the wrap.
#[test]
fn wrapping_never_splits_a_word_that_fits() {
    let body = showcase_body();
    for wrap in [602.0, 585.0, 300.0, 190.0] {
        let galley = bubble_galley(&body, wrap);
        let rows: Vec<String> =
            galley.rows.iter().map(|r| r.glyphs.iter().map(|g| g.chr).collect()).collect();
        assert!(rows.len() >= 2, "showcase wraps at {wrap}");
        for pair in rows.windows(2) {
            let tail: String = pair[0]
                .chars()
                .rev()
                .take_while(|c| c.is_alphanumeric())
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            let head: String = pair[1].chars().take_while(|c| c.is_alphanumeric()).collect();
            if tail.is_empty() || head.is_empty() {
                continue;
            }
            let rejoined = format!("{tail}{head}");
            let width = bubble_galley(&rejoined, f32::INFINITY).size().x;
            assert!(
                width > wrap,
                "rows split the word {rejoined:?} at wrap {wrap}: {:?} / {:?}",
                pair[0],
                pair[1]
            );
        }
    }
}

/// The other half of the wrap contract: a token longer
/// than the bubble (a link, a hash) must still break
/// across rows instead of overflowing, and every row it
/// produces stays inside the wrap.
#[test]
fn overlong_token_still_breaks_inside_the_wrap() {
    let token = "a".repeat(90);
    let body = format!("see {token} end");
    let galley = bubble_galley(&body, 200.0);
    assert!(galley.rows.len() >= 4, "the token breaks across rows: {}", galley.rows.len());
    for row in &galley.rows {
        let width = row.glyphs.iter().map(|g| g.max_x()).fold(0.0_f32, f32::max);
        assert!(width <= 200.5, "row stays inside the wrap, got {width}");
    }
}

/// Paint layer: the row mesh is what the tessellator
/// copies verbatim into the frame's triangles, so a glyph
/// that paints twice would show up
/// here as extra vertices. Every glyph of the showcase
/// body, styled or plain, owns exactly one textured quad
/// (four vertices) whose corners are its atlas cell rect, and
/// spaces own none. Solid geometry (the mono background,
/// the strike band) tessellates as single-uv triangles and
/// is not counted as glyph paint.
#[test]
fn every_glyph_paints_as_exactly_one_quad() {
    let body = showcase_body();
    let galley = bubble_galley(&body, 585.0);
    for row in &galley.rows {
        let mesh = &row.visuals.mesh;
        let textured_glyphs = row.glyphs.iter().filter(|g| g.chr != ' ').count();
        let mut textured_tris = 0;
        for tri in mesh.indices.as_chunks::<3>().0 {
            let vs: Vec<_> = tri.iter().map(|&i| mesh.vertices[i as usize]).collect();
            if !(vs[0].uv == vs[1].uv && vs[1].uv == vs[2].uv) {
                textured_tris += 1;
            }
        }
        assert_eq!(
            textured_tris,
            textured_glyphs * 2,
            "one textured quad (two triangles) per glyph in row {:?}",
            row.text()
        );
        for (i, glyph) in row.glyphs.iter().enumerate() {
            let start = glyph.first_vertex as usize;
            // The next glyph's first vertex bounds this
            // glyph's range; the last glyph is followed
            // only by solid geometry, so its own quad is
            // the first four vertices of its range.
            let end = row.glyphs.get(i + 1).map(|n| n.first_vertex as usize).unwrap_or(usize::MAX);
            if glyph.chr == ' ' {
                // A trailing space has no next glyph to
                // bound it; the triangle count above already
                // proves it painted nothing.
                if i + 1 < row.glyphs.len() {
                    assert_eq!(end, start, "a space paints no quad");
                }
                continue;
            }
            let verts = &mesh.vertices[start..(start + 4).min(mesh.vertices.len())];
            assert_eq!(verts.len(), 4, "glyph {:?} has a quad", glyph.chr);
            if i + 1 < row.glyphs.len() {
                assert_eq!(end, start + 4, "glyph {:?} owns exactly four vertices", glyph.chr);
            }
            // The quad a glyph paints is its atlas cell
            // placed at the glyph's position plus the
            // cell's bearing offset.
            let rect = eframe::egui::Rect::from_min_size(
                eframe::egui::Pos2::new(
                    glyph.pos.x + glyph.uv_rect.offset[0],
                    glyph.pos.y + glyph.uv_rect.offset[1],
                ),
                eframe::egui::Vec2::new(glyph.uv_rect.size[0], glyph.uv_rect.size[1]),
            );
            let (mut min_x, mut min_y) = (f32::MAX, f32::MAX);
            let (mut max_x, mut max_y) = (f32::MIN, f32::MIN);
            for v in verts {
                min_x = min_x.min(v.pos.x);
                min_y = min_y.min(v.pos.y);
                max_x = max_x.max(v.pos.x);
                max_y = max_y.max(v.pos.y);
            }
            assert!(
                (min_x - rect.min.x).abs() <= 0.01
                    && (min_y - rect.min.y).abs() <= 0.01
                    && (max_x - rect.max.x).abs() <= 0.01
                    && (max_y - rect.max.y).abs() <= 0.01,
                "glyph {:?} quad covers its atlas cell rect",
                glyph.chr
            );
        }
    }
}

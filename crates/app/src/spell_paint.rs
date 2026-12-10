//! The egui composer's spell-check underline paint: the
//! shared `spell` crate owns the checker and dictionaries;
//! this module only lays its misspelling ranges over the
//! edit's own galley.

use spell::SpellChecker;

impl crate::state::App {
    /// Paints the spell-check underlines for the composer
    /// draft: the checker is built lazily on first
    /// use and seeded with the names this session knows (chat
    /// titles and the live name directory, refreshed when the
    /// open chat changes). Underlines come from the edit's
    /// own galley, so they sit exactly under the painted
    /// words through wrapping and scrolling.
    pub(crate) fn paint_spell_underlines(
        &mut self,
        ui: &mut egui::Ui,
        output: &egui::text_edit::TextEditOutput,
        t: core::theme::Tokens,
    ) {
        if self.settings.spell_checker.is_none() {
            self.settings.spell_checker = SpellChecker::new(&self.settings.spell_personal);
        }
        if self.settings.spell_names_chat != Some(self.chatlist.selected_chat) {
            self.settings.spell_names_chat = Some(self.chatlist.selected_chat);
            let mut names: Vec<String> =
                self.chatlist.chats.iter().map(|c| c.title.clone()).collect();
            if let Some(session) = &self.session.live {
                names.extend(session.names.values().cloned());
            }
            if let Some(checker) = &mut self.settings.spell_checker {
                checker.add_names(names);
            }
        }
        let Some(checker) = &self.settings.spell_checker else {
            return;
        };
        let draft = self.conversation.composer.draft.clone();
        let caret = output.cursor_range.and_then(|range| {
            let char_index: usize = range.primary.index.into();
            draft.char_indices().nth(char_index).map(|(byte, _)| byte).or(Some(draft.len()))
        });
        let ranges = checker.misspellings(&draft, caret);
        if ranges.is_empty() {
            return;
        }
        let color = crate::theme::rgb(t.danger).gamma_multiply(0.85);
        let painter =
            ui.painter().clone().with_clip_rect(output.text_clip_rect.intersect(ui.clip_rect()));
        let origin = output.galley_pos;
        // The char span of every range, from one forward pass
        // over the draft: the ranges arrive in text order, so
        // a single cursor counts each character once instead
        // of recounting every range's prefix from the start.
        let mut spans: Vec<(usize, usize)> = Vec::with_capacity(ranges.len());
        let mut counted = 0usize;
        let mut chars_seen = 0usize;
        for range in &ranges {
            chars_seen += draft[counted..range.start].chars().count();
            let start_char = chars_seen;
            let end_char = start_char + draft[range.clone()].chars().count();
            spans.push((start_char, end_char));
            counted = range.end;
            chars_seen = end_char;
        }
        for segments in underline_segments_all(&output.galley, &spans, origin) {
            for (x0, x1, y) in segments {
                let mut points = Vec::new();
                let mut x = x0;
                let mut up = false;
                while x < x1 {
                    points.push(egui::pos2(x, if up { y - 1.3 } else { y }));
                    x += 2.0;
                    up = !up;
                }
                points.push(egui::pos2(x1, y));
                painter.add(egui::Shape::line(points, egui::Stroke::new(1.0, color)));
            }
        }
    }
}

/// The underline segments for one character span in a
/// galley: one (x0, x1, y) per row the span touches, in
/// screen coordinates. Glyphs are walked in order, which is
/// the text's character order for the left-to-right
/// languages the bundled dictionaries cover.
#[cfg(test)]
fn underline_segments(
    galley: &egui::Galley,
    start_char: usize,
    end_char: usize,
    origin: egui::Pos2,
) -> Vec<(f32, f32, f32)> {
    underline_segments_all(galley, &[(start_char, end_char)], origin)
        .into_iter()
        .next()
        .unwrap_or_default()
}

/// The underline segments for every character span in a
/// galley, resolved in one walk over the glyphs: the glyph
/// positions are visited once per paint, not once per span,
/// and each span collects the same per-row segments
/// [`underline_segments`] would give it on its own. The
/// spans arrive in text order, as the checker's ranges do.
fn underline_segments_all(
    galley: &egui::Galley,
    spans: &[(usize, usize)],
    origin: egui::Pos2,
) -> Vec<Vec<(f32, f32, f32)>> {
    let mut out: Vec<Vec<(f32, f32, f32)>> = spans.iter().map(|_| Vec::new()).collect();
    // One open segment per span on the current row.
    let mut open: Vec<Option<(f32, f32)>> = spans.iter().map(|_| None).collect();
    let mut char_index = 0usize;
    for row in &galley.rows {
        for slot in open.iter_mut() {
            *slot = None;
        }
        for glyph in &row.glyphs {
            let index = char_index;
            char_index += 1;
            if glyph.chr == '\n' {
                continue;
            }
            let x0 = glyph.pos.x;
            let x1 = glyph.pos.x + glyph.size().x;
            for (slot, &(start_char, end_char)) in open.iter_mut().zip(spans.iter()) {
                if index >= start_char && index < end_char {
                    *slot = Some(match *slot {
                        None => (x0, x1),
                        Some((lo, hi)) => (lo.min(x0), hi.max(x1)),
                    });
                }
            }
        }
        let y = origin.y + row.rect().bottom() - 1.0;
        for (segments, slot) in out.iter_mut().zip(open.iter()) {
            if let Some((x0, x1)) = slot {
                segments.push((origin.x + x0, origin.x + x1, y));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one-walk resolver must give every span exactly
    /// the segments the per-span resolver gives it, on a
    /// galley with wrapping, a newline, and spans that touch
    /// several rows.
    #[test]
    fn underline_segments_all_matches_per_span_walks() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let text = "helo wrld this is a mesage\nand anothr one here".to_owned();
        let mut galley = None;
        let mut frame = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                galley = Some(ui.fonts_mut(|f| {
                    f.layout(
                        text.clone(),
                        egui::FontId::proportional(15.0),
                        egui::Color32::WHITE,
                        120.0,
                    )
                }));
            });
        });
        // No renderer will ever apply this frame's texture
        // deltas; clear them so dropping the output is quiet.
        frame.textures_delta.clear();
        let galley = galley.expect("the layout produced a galley");
        let origin = egui::pos2(10.0, 20.0);
        let spans = [(0, 4), (5, 9), (21, 27), (28, 34), (40, 44), (0, 44)];
        let all = underline_segments_all(&galley, &spans, origin);
        assert_eq!(all.len(), spans.len());
        for (segments, &(start, end)) in all.iter().zip(spans.iter()) {
            assert_eq!(
                *segments,
                underline_segments(&galley, start, end, origin),
                "span {start}..{end} resolves identically in one walk"
            );
            assert!(!segments.is_empty(), "span {start}..{end} paints at least one segment");
        }
    }
}

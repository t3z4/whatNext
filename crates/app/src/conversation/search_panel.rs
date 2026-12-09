//! In-chat search: the WA Web strip under the conversation
//! header. A query field, the match count, previous and next
//! arrows and a close button; stepping lands the stream on
//! the match with the fading locate highlight and the
//! session stays open, the native anatomy. There is no
//! results dock and no calendar date jump: the strip is the
//! whole surface.
//!
//! While the strip is open the matched term paints inside
//! every visible bubble and caption, the native mark that
//! shows why a message matched; the locate wash still
//! singles out the match the strip stands on.
//!
//! The search runs over the open chat's stored messages
//! only, live as the query changes, through the one matcher
//! (`core::filter::message_text_matches`). Typing lands on
//! the newest match; the up arrow steps to older matches,
//! the down arrow back to newer ones, clamped at both ends.

use crate::state::App;
use crate::theme::{self, rgb, SP_1, SP_2};
use core::theme::Tokens;
use eframe::egui::{self, Align2, CornerRadius, FontId, RichText, Sense, Stroke, Vec2};

impl App {
    /// Opens the in-chat search strip: the session arms its
    /// field focus. Every open path (header icon, header
    /// menu, info dock Cari action, shortcut, QA hook) lands
    /// here. The profile dock is left alone: the strip sits
    /// in the conversation column, not in the dock slot.
    pub(crate) fn open_chat_search(&mut self) {
        self.conversation.chat_search.open = true;
        self.conversation.chat_search.focus_armed = true;
        // The message-info popup yields to the search strip:
        // it is a modal over the conversation, and a surface
        // that takes the screen over closes it rather than
        // leaving it floating over the new surface.
        self.conversation.message_info_id = None;
    }

    /// Takes the dock slot for the profile dock. The
    /// message-info popup yields outright (its id clears, it
    /// does not revive when the profile dock later closes).
    pub(crate) fn open_profile_dock(&mut self) {
        self.conversation.message_info_id = None;
        self.panels.profile_open = true;
    }

    /// Closes the search strip and clears the session, so a
    /// later open starts from an empty field.
    pub(crate) fn close_chat_search(&mut self) {
        let cs = &mut self.conversation.chat_search;
        cs.open = false;
        cs.query.clear();
        cs.matches.clear();
        cs.current = None;
        cs.cache_key = (String::new(), 0, 0, 0, 0);
    }

    /// The dock slot's content: the profile dock, with the
    /// quiet scrollbar the slot keeps (owner ruling,
    /// 6 Dec 2026): the global style firms a bar up to a
    /// 6 px handle at near-full opacity on hover and on
    /// scroll activity, which against the dock's edge reads
    /// as a wide bright rail. Scoped to this slot, the bar
    /// never gets wider than the resting 3 px sliver nor
    /// brighter than the standard active presence.
    pub(crate) fn draw_dock_content(&mut self, ui: &mut egui::Ui, exiting: bool) {
        let resting = ui.style().spacing.scroll;
        let scroll = &mut ui.style_mut().spacing.scroll;
        scroll.bar_width = resting.floating_width;
        scroll.active_handle_opacity = resting.dormant_handle_opacity;
        scroll.interact_handle_opacity = resting.active_handle_opacity;
        if self.panels.profile_open {
            // A message-info popup still standing (a direct
            // profile_open setter that bypassed
            // open_profile_dock) yields outright, so it cannot
            // revive over the dock when the profile dock
            // closes.
            self.conversation.message_info_id = None;
        }
        self.draw_profile_dock(ui, exiting);
    }

    /// The search strip under the conversation header,
    /// drawn while the session is open: the query field, the
    /// match count, the previous and next arrows and the
    /// close button, on the panel surface with the header's
    /// hairline under it.
    pub(crate) fn draw_chat_search_strip(&mut self, ui: &mut egui::Ui) {
        if !self.conversation.chat_search.open {
            // No session, no term mark in the bubbles below.
            set_search_query(ui.ctx(), "");
            // Reset the entrance phase while closed, so the
            // next open fades in instead of inheriting the
            // settled run of the last session.
            let _ = crate::anim::popup_phase(ui.ctx(), "chat_search_strip", false);
            return;
        }
        let t = self.tokens();
        // The strip fades in on the shared popup spring; it
        // used to appear at full opacity in one frame, the
        // only surface in the conversation column with no
        // entrance at all.
        let phase = crate::anim::popup_phase(ui.ctx(), "chat_search_strip", true).unwrap_or(1.0);
        if phase < 0.999 {
            ui.set_opacity(phase);
        }
        self.refresh_search_session();
        // Publish the term for the bubble paint below in
        // this same frame (the strip draws ahead of the
        // stream in the conversation column).
        let term = self.conversation.chat_search.query.trim().to_owned();
        set_search_query(ui.ctx(), &term);
        let frame = egui::Frame::new()
            .fill(rgb(t.bg_panel))
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let label = match_label(
                        self.conversation.chat_search.current,
                        self.conversation.chat_search.matches.len(),
                        self.conversation.chat_search.query.trim().is_empty(),
                    );
                    // The field takes what the count, the
                    // arrows and the close button leave: the
                    // reserve follows the label actually
                    // shown, so the no-results line never
                    // squeezes the arrows and an empty query
                    // gives the field the whole strip.
                    let label_w = label.as_deref().map_or(0.0, |label| {
                        ui.painter()
                            .layout_no_wrap(
                                label.to_owned(),
                                FontId::proportional(13.0),
                                rgb(t.text_secondary),
                            )
                            .size()
                            .x
                    });
                    let reserve = strip_reserve(label_w, label.is_some());
                    self.draw_search_field(ui, t, reserve);
                    ui.add_space(SP_2);
                    if let Some(label) = label {
                        match_count_label(ui, t, &label);
                        ui.add_space(SP_1);
                    }
                    let (cur, len) = (
                        self.conversation.chat_search.current,
                        self.conversation.chat_search.matches.len(),
                    );
                    let can_prev = step_match(cur, len, -1).is_some_and(|n| Some(n) != cur);
                    let can_next = step_match(cur, len, 1).is_some_and(|n| Some(n) != cur);
                    if let Some(delta) = search_step_buttons(ui, t, can_prev, can_next) {
                        self.step_search_match(delta);
                    }
                    if crate::widgets::icon_button(
                        ui,
                        t,
                        crate::icons::Icon::X,
                        32.0,
                        &crate::i18n::t("common.close"),
                        None,
                    )
                    .clicked()
                    {
                        self.close_chat_search();
                    }
                });
            });
        ui.painter().hline(
            frame.response.rect.x_range(),
            frame.response.rect.bottom() - 0.5,
            Stroke::new(1.0_f32, rgb(t.border)),
        );
        // Restore full opacity: the entrance fade is the
        // strip's alone, not the stream's and composer's
        // below it in the same column.
        ui.set_opacity(1.0);
        if self.conversation.chat_search.open
            && ui.ctx().input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.close_chat_search();
        }
    }

    /// The session bookkeeping the strip draw runs first: a
    /// chat switch resets the session (a search never
    /// carries across chats), live mode pages the whole
    /// archive in (the search covers every stored message,
    /// not the loaded window), and a changed cache key
    /// recomputes the match list. A query change lands on
    /// the newest match; a conversation change under the
    /// same query only clamps the current index, so a
    /// message arriving mid-search never yanks the stream.
    fn refresh_search_session(&mut self) {
        if self.conversation.chat_search.chat_id != self.chatlist.selected_chat {
            let cs = &mut self.conversation.chat_search;
            cs.chat_id = self.chatlist.selected_chat;
            cs.query.clear();
            cs.matches.clear();
            cs.current = None;
            cs.cache_key = (String::new(), 0, 0, 0, 0);
        }
        if self.session.live_mode {
            self.page_chat_fully(self.chatlist.selected_chat);
        }
        let msgs = &self.conversation.conversation;
        let key = (
            self.conversation.chat_search.query.clone(),
            msgs.len(),
            msgs.first().map_or(0, |m| m.id),
            msgs.last().map_or(0, |m| m.id),
            super::chat_search_fold(msgs),
        );
        if key != self.conversation.chat_search.cache_key {
            let query_changed = key.0 != self.conversation.chat_search.cache_key.0;
            // The match the strip stands on, by id: a
            // conversation change under the same query (a
            // message arriving, an edit, a revoke) must keep
            // the strip on that message, not on whatever
            // message inherits its index.
            let prev_id = self
                .conversation
                .chat_search
                .current
                .and_then(|i| self.conversation.chat_search.matches.get(i).copied());
            let prev_index = self.conversation.chat_search.current;
            let needle = key.0.trim().to_lowercase();
            self.conversation.chat_search.matches = msgs
                .iter()
                .filter(|m| core::filter::message_text_matches_folded(m, &needle))
                .map(|m| m.id)
                .collect();
            self.conversation.chat_search.cache_key = key;
            let len = self.conversation.chat_search.matches.len();
            if query_changed {
                self.conversation.chat_search.current = len.checked_sub(1);
                if let Some(id) = self
                    .conversation
                    .chat_search
                    .current
                    .and_then(|i| self.conversation.chat_search.matches.get(i).copied())
                {
                    self.locate_message(id);
                }
            } else {
                let cs = &mut self.conversation.chat_search;
                cs.current = resolve_current(prev_id, prev_index, &cs.matches);
            }
        }
    }

    /// Steps the current match by `delta` (clamped at both
    /// ends) and lands the stream on it. The session stays
    /// open, the native strip behaviour.
    fn step_search_match(&mut self, delta: i64) {
        let cs = &self.conversation.chat_search;
        if let Some(next) = step_match(cs.current, cs.matches.len(), delta) {
            let id = cs.matches[next];
            self.conversation.chat_search.current = Some(next);
            self.locate_message(id);
        }
    }

    /// Lands the stream on a message with the fading locate
    /// highlight, the landing every locate surface uses.
    fn locate_message(&mut self, id: u64) {
        self.conversation.scroll_to_message = Some(id);
        self.conversation.highlight_message = Some(id);
        self.conversation.highlight_started = None;
    }

    /// The rounded query field: the search pill recipe (the
    /// chat list's field) with the magnifier inside at the
    /// left and, while the query is non-empty, the clear
    /// button inside at the right. The accent ring shows
    /// while the editor holds focus. The editor fills the
    /// field's height, so its galley is centered vertically.
    /// Enter steps to the older match, Shift+Enter back to
    /// the newer one: typing lands on the newest match, so
    /// Enter walking newer would be a dead key at the end
    /// it starts from.
    fn draw_search_field(&mut self, ui: &mut egui::Ui, t: Tokens, reserve: f32) {
        let hint = crate::i18n::t("search.in_chat_hint");
        let has_query = !self.conversation.chat_search.query.is_empty();
        // Reserve the count, arrows and close button so the
        // field takes the rest of the strip.
        let field_w = (ui.available_width() - reserve).max(72.0);
        let frame = egui::Frame::new()
            .fill(theme::glass_tint(t, t.bg_search))
            .corner_radius(20.0)
            .inner_margin(egui::Margin::symmetric(12, 0));
        let out = frame.show(ui, |ui| {
            ui.set_width(field_w);
            ui.horizontal(|ui| {
                ui.set_height(40.0);
                let (icon_rect, _) =
                    ui.allocate_exact_size(Vec2::new(22.0, ui.available_height()), Sense::hover());
                crate::icons::draw(
                    ui.painter(),
                    crate::icons::Icon::Search,
                    icon_rect.center(),
                    19.0,
                    rgb(t.text_faint),
                    theme::glass_tint(t, t.bg_search),
                );
                let clear_w = if has_query { 26.0 } else { 0.0 };
                let editor_w = (ui.available_width() - clear_w).max(40.0);
                let resp = ui.add_sized(
                    [editor_w, ui.available_height()],
                    egui::TextEdit::singleline(&mut self.conversation.chat_search.query)
                        .id(egui::Id::unique("in_chat_search_field"))
                        .frame(egui::Frame::NONE)
                        .align(Align2::LEFT_CENTER)
                        .font(FontId::proportional(15.0))
                        .text_color(rgb(t.text_primary))
                        .hint_text(
                            RichText::new(hint)
                                .font(FontId::proportional(15.0))
                                .color(rgb(t.text_faint)),
                        ),
                );
                if has_query && search_clear_button(ui, t) {
                    self.conversation.chat_search.query.clear();
                    self.conversation.chat_search.focus_armed = true;
                }
                resp
            })
            .inner
        });
        let focus_p = crate::anim::switch_factor(ui, "in_chat_search_focus", out.inner.has_focus());
        if focus_p > 0.001 {
            let ring = t.accent;
            ui.painter().rect_stroke(
                out.response.rect,
                CornerRadius::same(20),
                Stroke::new(
                    1.5,
                    egui::Color32::from_rgba_unmultiplied(
                        ring.0,
                        ring.1,
                        ring.2,
                        (255.0 * focus_p) as u8,
                    ),
                ),
                egui::StrokeKind::Inside,
            );
        }
        if out.inner.has_focus() {
            let (enter, shift) =
                ui.ctx().input(|i| (i.key_pressed(egui::Key::Enter), i.modifiers.shift));
            if enter {
                self.step_search_match(enter_step(shift));
            }
        }
        if self.conversation.chat_search.focus_armed {
            self.conversation.chat_search.focus_armed = false;
            out.inner.request_focus();
        }
    }

    /// Lands the stream on the message a quote block names,
    /// with the same fading locate highlight the search
    /// strip uses: the native click on a quoted reply. The
    /// target resolves from the open conversation (see
    /// `quote_jump::resolve_quote_target`); a quote whose
    /// original cannot be named travels nowhere. A named
    /// target outside the retained window still lands: the
    /// stream pages the archive in for a pending locate.
    pub(crate) fn jump_to_quoted(&mut self, quoting_id: u64) {
        let Some(quoting) =
            self.conversation.conversation.iter().find(|m| m.id == quoting_id).cloned()
        else {
            return;
        };
        if let Some(target) =
            super::quote_jump::resolve_quote_target(&self.conversation.conversation, &quoting)
        {
            self.locate_message(target);
        }
    }
}

/// The per-frame slot the strip publishes its term in for
/// the bubble paint pass, which has no handle on the
/// session state.
fn search_query_id() -> egui::Id {
    egui::Id::unique("in_chat_search_query")
}

fn set_search_query(ctx: &egui::Context, query: &str) {
    ctx.data_mut(|data| data.insert_temp(search_query_id(), query.to_owned()));
}

/// Paints the in-chat search term inside one painted
/// galley (a bubble body or a media caption), under the
/// text and under any selection highlight the caller
/// paints next. Ranges are computed on the galley's own
/// laid-out text, so they land on the glyphs exactly even
/// where markdown markers never painted. A closed strip
/// or an empty term paints nothing.
pub(crate) fn paint_search_highlights(
    ui: &egui::Ui,
    painter: &egui::Painter,
    galley: &egui::Galley,
    origin: egui::Pos2,
    t: Tokens,
) {
    let query =
        ui.ctx().data(|data| data.get_temp::<String>(search_query_id())).unwrap_or_default();
    if query.is_empty() {
        return;
    }
    let ranges = phrase_ranges(&galley.job.text, &query);
    if !ranges.is_empty() {
        crate::conversation::selection::paint_highlight(
            painter,
            galley,
            origin,
            &ranges,
            rgb(t.warning).gamma_multiply(0.45),
        );
    }
}

/// The character ranges of `text` that match the whole
/// `query` phrase, case-insensitively and non-overlapping:
/// the same phrase the matcher tests, so the mark never
/// claims a word the search did not match on. Comparison
/// runs over lowercased chars, consuming whole text chars,
/// so a char whose lowercase expands matches as one span.
fn phrase_ranges(text: &str, query: &str) -> Vec<(usize, usize)> {
    let query_chars: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    if query_chars.is_empty() || text.is_empty() {
        return Vec::new();
    }
    let text_chars: Vec<char> = text.chars().collect();
    let mut ranges = Vec::new();
    let mut i = 0usize;
    while i < text_chars.len() {
        let mut folded: Vec<char> = Vec::new();
        let mut consumed = 0usize;
        while i + consumed < text_chars.len() && folded.len() < query_chars.len() {
            folded.extend(text_chars[i + consumed].to_lowercase());
            consumed += 1;
        }
        let matches = consumed > 0
            && folded.len() >= query_chars.len()
            && folded[..query_chars.len()] == query_chars[..];
        if matches {
            ranges.push((i, i + consumed));
            i += consumed;
        } else {
            i += 1;
        }
    }
    ranges
}

/// What the strip reserves beside the field: the gap, the
/// count label when one shows, the two step arrows and the
/// close button, each at the size it draws.
fn strip_reserve(label_w: f32, has_label: bool) -> f32 {
    let label = if has_label { label_w + SP_1 } else { 0.0 };
    SP_2 + label + 32.0 + 32.0 + 32.0
}

/// The match count as plain secondary text beside the
/// arrows that move it, the native strip anatomy: no seat
/// pill of our own invention around it.
fn match_count_label(ui: &mut egui::Ui, t: Tokens, label: &str) {
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        FontId::proportional(13.0),
        rgb(t.text_secondary),
    );
    let (rect, _) = ui.allocate_exact_size(Vec2::new(galley.size().x, 40.0), Sense::hover());
    ui.painter().galley(
        egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
        galley,
        rgb(t.text_secondary),
    );
}

/// The previous/next match arrows. A clamped arrow is
/// disabled, not merely faint: it takes no hover wash and no
/// click, so the ends of the match list feel like ends.
/// Returns the step a click asked for.
fn search_step_buttons(
    ui: &mut egui::Ui,
    t: Tokens,
    can_prev: bool,
    can_next: bool,
) -> Option<i64> {
    let prev = ui
        .add_enabled_ui(can_prev, |ui| {
            crate::widgets::icon_button(
                ui,
                t,
                crate::icons::Icon::ChevronUp,
                32.0,
                &crate::i18n::t("search.previous_match"),
                Some(if can_prev { t.text_primary } else { t.text_faint }),
            )
        })
        .inner;
    if prev.clicked() && can_prev {
        return Some(-1);
    }
    let next = ui
        .add_enabled_ui(can_next, |ui| {
            crate::widgets::icon_button(
                ui,
                t,
                crate::icons::Icon::ChevronDown,
                32.0,
                &crate::i18n::t("search.next_match"),
                Some(if can_next { t.text_primary } else { t.text_faint }),
            )
        })
        .inner;
    if next.clicked() && can_next {
        return Some(1);
    }
    None
}

/// The search field's clear disc, hover wash on the shared
/// spring; returns whether it was clicked.
fn search_clear_button(ui: &mut egui::Ui, t: Tokens) -> bool {
    let (x_rect, x_resp) =
        ui.allocate_exact_size(Vec2::new(26.0, ui.available_height()), Sense::click());
    let x_hov = crate::anim::hover_factor(ui, "in_chat_search_clear", x_resp.hovered());
    if x_hov > 0.001 {
        ui.painter().circle_filled(
            x_rect.center(),
            11.0,
            rgb(core::theme::mix(t.bg_search, t.bg_panel_alt, x_hov)),
        );
    }
    crate::icons::draw(
        ui.painter(),
        crate::icons::Icon::X,
        x_rect.center(),
        16.0,
        rgb(t.text_secondary),
        theme::glass_tint(t, t.bg_search),
    );
    x_resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(crate::i18n::t("search.clear"))
        .clicked()
}

/// The step Enter asks for: older matches on plain Enter
/// (the direction the up arrow walks, away from the newest
/// match typing landed on), newer on Shift+Enter.
fn enter_step(shift: bool) -> i64 {
    if shift {
        1
    } else {
        -1
    }
}

/// Where the strip stands after the match list recomputes
/// under the same query: on the same message when it still
/// matches (its index may have moved), else clamped to the
/// nearest surviving position, and on the newest match
/// when matches return after a stretch with none, so the
/// count and the arrows never describe a position the
/// strip is not on.
fn resolve_current(
    prev_id: Option<u64>,
    prev_index: Option<usize>,
    matches: &[u64],
) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    if let Some(id) = prev_id {
        if let Some(index) = matches.iter().position(|m| *m == id) {
            return Some(index);
        }
    }
    Some(prev_index.map_or(matches.len() - 1, |i| i.min(matches.len() - 1)))
}

/// The match index one step from `current`, clamped at both
/// ends (the arrows disable there instead of wrapping).
/// `None` when there are no matches to step through.
fn step_match(current: Option<usize>, len: usize, delta: i64) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let current = current.unwrap_or(len - 1) as i64;
    Some((current + delta).clamp(0, len as i64 - 1) as usize)
}

/// The strip's count label: nothing for an empty query, the
/// no-results line for a query with no matches, else the
/// native `current/total` form (1-based, conversation
/// order, so the newest match reads as the total).
fn match_label(current: Option<usize>, len: usize, query_empty: bool) -> Option<String> {
    if query_empty {
        return None;
    }
    if len == 0 {
        return Some(crate::i18n::t("search.no_results"));
    }
    Some(format!("{}/{}", current.map_or(len, |i| i + 1), len))
}

#[cfg(test)]
mod tests {
    use super::{
        enter_step, match_label, phrase_ranges, resolve_current, step_match, strip_reserve,
    };

    #[test]
    fn stepping_clamps_at_both_ends() {
        assert_eq!(step_match(Some(2), 3, 1), Some(2), "next at the newest stays");
        assert_eq!(step_match(Some(0), 3, -1), Some(0), "previous at the oldest stays");
        assert_eq!(step_match(Some(2), 3, -1), Some(1));
        assert_eq!(step_match(Some(0), 3, 1), Some(1));
        assert_eq!(step_match(None, 0, 1), None, "no matches, no step");
        assert_eq!(step_match(None, 4, -1), Some(2), "no current steps from the newest");
    }

    #[test]
    fn enter_walks_older_from_the_newest_match() {
        assert_eq!(enter_step(false), -1, "plain Enter steps to older matches");
        assert_eq!(enter_step(true), 1, "Shift+Enter steps back to newer matches");
        // Typing lands on the newest match: Enter from there
        // must move, not clamp in place.
        assert_eq!(step_match(Some(2), 3, enter_step(false)), Some(1));
    }

    #[test]
    fn current_match_survives_recompute_by_id() {
        // A newer match arriving shifts nothing the strip
        // stands on; an older one arriving moves its index.
        assert_eq!(resolve_current(Some(20), Some(1), &[10, 20, 30]), Some(1));
        assert_eq!(resolve_current(Some(20), Some(1), &[5, 10, 20, 30]), Some(2));
        // The stood-on match revoked: clamp to the nearest
        // surviving position instead of pointing past the end.
        assert_eq!(resolve_current(Some(30), Some(2), &[10, 20]), Some(1));
        // Matches returning after none: stand on the newest,
        // the position the count label already described.
        assert_eq!(resolve_current(None, None, &[10, 20]), Some(1));
        assert_eq!(resolve_current(Some(10), Some(0), &[]), None);
    }

    #[test]
    fn term_mark_matches_the_whole_phrase() {
        assert_eq!(phrase_ranges("the Report card report", "report"), vec![(4, 10), (16, 22)]);
        assert_eq!(
            phrase_ranges("report card, report cards", "report card"),
            vec![(0, 11), (13, 24)],
            "the phrase marks whole, not word by word"
        );
        assert_eq!(phrase_ranges("aaaa", "aa"), vec![(0, 2), (2, 4)], "non-overlapping");
        assert!(phrase_ranges("hello", "").is_empty(), "an empty term marks nothing");
        assert!(phrase_ranges("hello", "bye").is_empty());
    }

    #[test]
    fn strip_reserve_follows_the_label_shown() {
        assert!(
            strip_reserve(0.0, false) < strip_reserve(30.0, true),
            "a count label reserves its own width"
        );
        assert!(
            strip_reserve(30.0, true) < strip_reserve(90.0, true),
            "the wider no-results line reserves more than a short count"
        );
        assert_eq!(
            strip_reserve(90.0, true) - strip_reserve(30.0, true),
            60.0,
            "the reserve grows by exactly the label growth"
        );
    }

    #[test]
    fn count_label_reads_current_over_total() {
        assert_eq!(match_label(None, 0, true), None, "empty query, no label");
        assert_eq!(match_label(Some(2), 3, false).as_deref(), Some("3/3"));
        assert_eq!(match_label(Some(0), 3, false).as_deref(), Some("1/3"));
        assert!(match_label(None, 0, false).is_some(), "a query with no matches says so");
    }
}

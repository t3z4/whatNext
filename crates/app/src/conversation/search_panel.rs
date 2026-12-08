//! The in-chat search strip: the native anatomy (WA Web) is
//! a strip across the top of the conversation, under the
//! header: the query field, the match count, up/down arrows
//! stepping between matches, and a close button. The session
//! stays open while stepping; there is no results list and
//! no calendar. Stepping lands the stream on the match with
//! the fading locate highlight every other locate surface
//! uses.
//!
//! The search itself runs over the open chat's stored
//! messages only, live as the query changes, through the
//! one matcher (`core::filter::message_text_matches`).

use crate::state::App;
use crate::theme::{self, rgb, SP_1, SP_2};
use core::theme::Tokens;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, RichText, Sense, Stroke, Vec2,
};

impl App {
    /// Opens the in-chat search strip: the session arms its
    /// field focus. Every open path (header icon, header
    /// menu, info dock Cari action, shortcut, QA hook) lands
    /// here. The profile dock is untouched: the strip lives
    /// in the conversation column, not the dock slot.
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

    /// Closes the in-chat search strip.
    pub(crate) fn close_chat_search(&mut self) {
        self.conversation.chat_search.open = false;
    }

    /// The dock slot's content: the profile dock. (In-chat
    /// search used to take this slot; it is a strip over the
    /// conversation now.)
    pub(crate) fn draw_dock_content(&mut self, ui: &mut egui::Ui, exiting: bool) {
        // The dock slot's scrollbar stays a whisper (owner
        // ruling, 6 Dec 2026): the global style firms a bar
        // up to a 6 px handle at near-full opacity on hover
        // and on scroll activity, which against the dock's
        // edge reads as a wide bright rail. Scoped to this
        // slot, the bar never gets wider than the resting
        // 3 px sliver nor brighter than the standard active
        // presence: the quietest bar the app draws, as the
        // ceiling for every state. The scroll wrapper's
        // activity boost reads these same values, so an
        // active dock scroll tops out at this ceiling too.
        let resting = ui.style().spacing.scroll;
        let scroll = &mut ui.style_mut().spacing.scroll;
        scroll.bar_width = resting.floating_width;
        scroll.active_handle_opacity = resting.dormant_handle_opacity;
        scroll.interact_handle_opacity = resting.active_handle_opacity;
        if self.panels.profile_open {
            // The profile dock holds the slot: a message-info
            // popup still standing (a direct profile_open
            // setter that bypassed open_profile_dock) yields
            // outright, so it cannot revive over the dock
            // when the profile dock closes.
            self.conversation.message_info_id = None;
        }
        self.draw_profile_dock(ui, exiting);
    }

    /// The search strip under the conversation header, while
    /// a search session is open: field, match count, the
    /// up/down steppers and the close button, in the native
    /// order. Enter steps to the older match, Shift+Enter to
    /// the newer one; Escape closes.
    pub(crate) fn draw_chat_search_strip(&mut self, ui: &mut egui::Ui) {
        if !self.conversation.chat_search.open {
            return;
        }
        let t = self.tokens();
        self.refresh_search_session();
        let total = self.conversation.chat_search.matches.len();
        let current = self.conversation.chat_search.current;
        let query_empty = self.conversation.chat_search.query.trim().is_empty();
        let mut step: Option<i32> = None;
        let mut close = false;
        egui::Frame::new()
            .fill(rgb(t.bg_panel))
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let field_w = (ui.available_width() - 190.0).clamp(160.0, 420.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(field_w, 40.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| self.draw_search_field(ui, t),
                    );
                    ui.add_space(SP_2);
                    let count = if query_empty {
                        String::new()
                    } else if total == 0 {
                        crate::i18n::t("search.no_results")
                    } else {
                        crate::i18n::tf(
                            "search.match_count",
                            "current",
                            &(total - current.unwrap_or(total - 1)).to_string(),
                        )
                        .replace("{total}", &total.to_string())
                    };
                    ui.allocate_ui_with_layout(
                        Vec2::new(72.0, 40.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.label(
                                RichText::new(count)
                                    .font(FontId::proportional(13.0))
                                    .color(rgb(t.text_secondary)),
                            );
                        },
                    );
                    let can_older = current.is_some_and(|c| c > 0);
                    let can_newer = current.is_some_and(|c| c + 1 < total);
                    if strip_step_button(
                        ui,
                        t,
                        crate::icons::Icon::ChevronUp,
                        can_older,
                        &crate::i18n::t("search.previous_match"),
                    ) {
                        step = Some(-1);
                    }
                    if strip_step_button(
                        ui,
                        t,
                        crate::icons::Icon::ChevronDown,
                        can_newer,
                        &crate::i18n::t("search.next_match"),
                    ) {
                        step = Some(1);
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
                        close = true;
                    }
                });
            });
        ui.painter().hline(
            ui.max_rect().x_range(),
            ui.cursor().top() - 0.5,
            Stroke::new(1.0_f32, rgb(t.border)),
        );
        if let Some(delta) = step {
            self.step_search_match(delta);
        }
        let (escape, enter, shift) = ui.ctx().input(|i| {
            (
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::Enter),
                i.modifiers.shift,
            )
        });
        if escape {
            close = true;
        } else if enter && total > 0 {
            self.step_search_match(if shift { 1 } else { -1 });
        }
        if close {
            self.close_chat_search();
        }
    }

    /// The session bookkeeping the strip draw runs first: a
    /// chat switch resets the session (a search never
    /// carries across chats), live mode pages the whole
    /// archive in (the search covers every stored message,
    /// not the loaded window), and a changed cache key
    /// recomputes the match list and lands on its newest
    /// match, the native first landing.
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
        let query = self.conversation.chat_search.query.clone();
        let msgs = &self.conversation.conversation;
        let key = (
            query.clone(),
            msgs.len(),
            msgs.first().map_or(0, |m| m.id),
            msgs.last().map_or(0, |m| m.id),
            super::chat_search_fold(msgs),
        );
        if key != self.conversation.chat_search.cache_key {
            let query_changed = key.0 != self.conversation.chat_search.cache_key.0;
            self.conversation.chat_search.matches = msgs
                .iter()
                .filter(|m| core::filter::message_text_matches(m, &query))
                .map(|m| m.id)
                .collect();
            self.conversation.chat_search.cache_key = key;
            let cs = &mut self.conversation.chat_search;
            if cs.matches.is_empty() || query.trim().is_empty() {
                cs.current = None;
            } else if query_changed || cs.current.is_none() {
                cs.current = Some(cs.matches.len() - 1);
                let id = cs.matches[cs.matches.len() - 1];
                self.locate_search_match(id);
            } else if let Some(c) = cs.current {
                cs.current = Some(c.min(cs.matches.len() - 1));
            }
        }
    }

    /// Steps the current match by `delta` in conversation
    /// order (negative is older, the up arrow) and lands the
    /// stream on it. The ends stop: no wrap, matching the
    /// native arrows disabling at the first and last match.
    fn step_search_match(&mut self, delta: i32) {
        let cs = &mut self.conversation.chat_search;
        let Some(next) = step_match(cs.current, cs.matches.len(), delta) else {
            return;
        };
        cs.current = Some(next);
        let id = cs.matches[next];
        self.locate_search_match(id);
    }

    /// Lands the stream on a match with the fading locate
    /// highlight. The session stays open: stepping is the
    /// strip's whole job.
    fn locate_search_match(&mut self, id: u64) {
        self.conversation.scroll_to_message = Some(id);
        self.conversation.highlight_message = Some(id);
        self.conversation.highlight_started = None;
    }

    /// Lands the stream on the message a quote block names,
    /// with the same fading locate highlight the search
    /// step uses: the native click on a quoted reply. The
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
            self.conversation.scroll_to_message = Some(target);
            self.conversation.highlight_message = Some(target);
            self.conversation.highlight_started = None;
        }
    }

    /// The rounded query field: the search pill recipe (the
    /// chat list's field) with the magnifier inside at the
    /// left and, while the query is non-empty, the clear
    /// button inside at the right. The accent ring shows
    /// while the editor holds focus.
    fn draw_search_field(&mut self, ui: &mut egui::Ui, t: Tokens) {
        let hint = crate::i18n::t("search.in_chat_hint");
        let has_query = !self.conversation.chat_search.query.is_empty();
        let frame = egui::Frame::new()
            .fill(theme::glass_tint(t, t.bg_search))
            .corner_radius(20.0)
            .inner_margin(egui::Margin::symmetric(12, 0));
        let out = frame.show(ui, |ui| {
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
                if has_query {
                    let (x_rect, x_resp) =
                        ui.allocate_exact_size(Vec2::new(26.0, ui.available_height()), Sense::click());
                    if x_resp.hovered() {
                        ui.painter().circle_filled(x_rect.center(), 11.0, hover_fill(t));
                    }
                    crate::icons::draw(
                        ui.painter(),
                        crate::icons::Icon::X,
                        x_rect.center(),
                        16.0,
                        rgb(t.text_secondary),
                        theme::glass_tint(t, t.bg_search),
                    );
                    if x_resp.clicked() {
                        self.conversation.chat_search.query.clear();
                        self.conversation.chat_search.focus_armed = true;
                    }
                }
                resp
            })
            .inner
        });
        if out.inner.has_focus() {
            ui.painter().rect_stroke(
                out.response.rect,
                CornerRadius::same(20),
                Stroke::new(1.5, rgb(t.accent)),
                egui::StrokeKind::Inside,
            );
        }
        if self.conversation.chat_search.focus_armed {
            self.conversation.chat_search.focus_armed = false;
            out.inner.request_focus();
        }
    }
}

/// One stepper arrow of the strip: enabled only while a
/// match exists in its direction, dimmed at the end.
fn strip_step_button(
    ui: &mut egui::Ui,
    t: Tokens,
    icon: crate::icons::Icon,
    enabled: bool,
    label: &str,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
    if enabled && resp.hovered() {
        ui.painter().circle_filled(rect.center(), 16.0, hover_fill(t));
    }
    let color = if enabled { rgb(t.text_primary) } else { rgb(t.text_faint) };
    crate::icons::draw(ui.painter(), icon, rect.center(), 20.0, color, rgb(t.bg_panel));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    enabled && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The next current-match index for a step, or `None` at
/// the ends (no wrap) and with no matches.
fn step_match(current: Option<usize>, total: usize, delta: i32) -> Option<usize> {
    let current = current?;
    if total == 0 {
        return None;
    }
    let next = current as i64 + i64::from(delta);
    if next < 0 || next >= total as i64 {
        return None;
    }
    Some(next as usize)
}

fn hover_fill(t: Tokens) -> Color32 {
    let c = rgb(t.bg_panel_alt);
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 160)
}

#[cfg(test)]
mod tests {
    use super::step_match;

    #[test]
    fn stepping_stops_at_both_ends() {
        assert_eq!(step_match(Some(2), 3, -1), Some(1), "up steps to the older match");
        assert_eq!(step_match(Some(1), 3, 1), Some(2), "down steps to the newer match");
        assert_eq!(step_match(Some(0), 3, -1), None, "the oldest match stops the up arrow");
        assert_eq!(step_match(Some(2), 3, 1), None, "the newest match stops the down arrow");
        assert_eq!(step_match(None, 0, -1), None, "no matches, no step");
        assert_eq!(step_match(None, 3, 1), None, "no current match, no step");
    }
}

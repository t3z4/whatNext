//! Chat list panel: search, filter chips, rows, and the row
//! context menu (archiving lives here, on the left).

use crate::state::App;
use crate::theme::{rgb, SP_1, SP_1_5, SP_2, SP_2_5, SP_6, SP_HALF};
use crate::tokens;
use crate::widgets::chip;
use core::filter::ChatFilter;
use core::model::ChatKind;
use core::theme::Tokens;
use eframe::egui::{self, FontId, Margin, Pos2, RichText, Sense, Vec2};

/// Shared chat-row metrics: owned by the shared list-row
/// component (`crate::widgets::list_row`), re-exported here so
/// existing callers keep their `chat_list::ROW_H` style paths.
/// The component owns the values; this module must not restate
/// them, or the copies would drift apart again.
pub(crate) use crate::widgets::{
    AVATAR_CX, AVATAR_R, PARENT_LINE_DY, PARENT_ROW_H, PARENT_SNIPPET_DY, PARENT_TITLE_DY, ROW_H,
    SNIPPET_DY, TEXT_X, TITLE_DY,
};

mod filters;
mod header;
mod kebab;
mod list_body_parts;
mod list_body_rows;
mod row_menu;
mod rows;

use filters::{filter_label_key, VerifiedBadgeMemo};
pub(crate) use filters::{roster_counts, FilterMemo};
#[cfg(test)]
use rows::preview_adds_beyond_label;
use rows::RowPick;
#[allow(unused_imports)] // chat_preview_display is called from test code only
pub(crate) use rows::{
    chat_has_parent_line, chat_preview_display, chat_preview_line, chat_row, is_self_chat,
    preview_sender_for_label, self_chat_title, strip_device_part, window_visible,
};

use list_body_parts::*;
use list_body_rows::*;

impl App {
    pub(crate) fn draw_chat_list(&mut self, root: &mut egui::Ui) {
        // The lists create page (the filter dropdown's
        // new-list door) replaces the list while its draft
        // is open, the channel create page's pattern.
        if self.panels.business.lists_create.is_some() {
            self.draw_lists_create_page(root);
            return;
        }
        // The lists intro dialog overlays this panel (it
        // can only be opened from here); its Areas sit on
        // the foreground layer, above the list painted
        // below.
        if self.panels.business.lists_intro_open {
            self.draw_lists_intro(root.ctx());
        }
        // Channels, Groups and Archived are modes of this list,
        // not separate screens: the header swaps to the filtered
        // construction (back chevron plus the destination's own
        // title, no chip row, no list actions) while the rows
        // below are the same list narrowed by the destination's
        // filter. Entering a filtered view never touches the
        // selection (an earlier version force-opened the first
        // matching chat and that sync was removed on purpose, do
        // not re-add it); when the selected chat is not a member
        // of the filter, the shell shows the empty conversation
        // placeholder beside this list instead of the foreign
        // chat (see shell.rs draw_content). Clicking a row below
        // opens that chat through the normal row-click path.
        let filtered = self.shell.screen.is_filtered_list();
        // The drill key for the panel slide, the settings
        // shell's scheme on the shared panel family: the
        // plain list is the landing (key 0, depth 0), every
        // filtered destination drilled into is depth 1, and
        // the key names the destination (its title key) so
        // a step between destinations slides forward too.
        let (page_key, page_depth) = if filtered {
            (crate::shell::panel_key_str(self.shell.screen.filtered_title_key()), 1)
        } else {
            (0, 0)
        };
        let t = self.tokens();
        let panel = self
            .list_panel(root)
            .frame(
                egui::Frame::new()
                    .fill(rgb(t.bg_panel))
                    .inner_margin(Margin::symmetric(crate::theme::LIST_PANEL_INSET_X, 8)),
            )
            .show(root, |ui| {
                self.with_panel_slide(ui, page_key, page_depth, |this, ui| {
                    this.draw_chat_list_body(ui, t, filtered);
                });
            });
        crate::widgets::soft_right_edge(root, panel.response.rect, t);
        // No encryption note at the foot of this panel:
        // the pinned line that used to paint here is gone
        // on the owner's order (its filled strip painted
        // over the last row's tail at full scroll).
    }

    /// The chat list panel's body: the header, the search,
    /// the filter chips and the chat rows, in the plain
    /// construction and in a filtered destination's
    /// construction alike. Split out of
    /// [`App::draw_chat_list`] so the panel slide wraps the
    /// whole page as one body, the way the settings shell
    /// wraps its pages.
    fn draw_chat_list_body(&mut self, ui: &mut egui::Ui, t: Tokens, filtered: bool) {
        draw_chat_list_header(self, ui, t, filtered);
        draw_chat_list_search_pill(self, ui, t);
        draw_chat_list_sync_banner(self, ui, t);
        // One pass over the roster for every count
        // the header, the entry rows and the chips
        // below paint (see `roster_counts`).
        let counts = roster_counts(&self.chatlist.chats);
        draw_chat_list_filter_chips(self, ui, t, &counts, filtered);
        draw_chat_list_label_chip(self, ui, t);
        draw_chat_list_archived_row(self, ui, t, &counts);
        draw_chat_list_archived_explainer(self, ui, t);
        draw_chat_list_locked_row(self, ui, t, &counts);
        draw_chat_list_labels_row(self, ui, t);
        let (mut photos, searching) = draw_chat_list_search_prep(self, ui);
        // The locked folder shows no rows until the code
        // passes: the prompt opens over the chat list
        // instead (see `request_locked_folder`), so a
        // Locked screen reached while still locked can
        // only come from a stale QA flag or a deep link.
        // Step back to the chat list rather than paint
        // titles the code protects; while a prompt is
        // open the panel stays empty behind it.
        if self.shell.screen == crate::state::Screen::Locked && !self.session.folder_unlocked {
            if self.session.code_prompt.is_none() {
                self.shell.screen = crate::state::Screen::Chats;
                self.chatlist.filter = ChatFilter::All;
            }
            return;
        }
        let rows = draw_chat_list_visible(self, ui, searching);
        let ChatListRowStrip { clicked, row_action, no_visible } =
            draw_chat_list_row_strip(self, ui, t, rows, &mut photos);
        if let Some(id) = clicked {
            open_clicked_chat(self, id);
        }
        draw_chat_list_qa_menus(self, ui, t, &row_action);
        apply_chat_row_action(self, row_action.get());
        if no_visible {
            draw_chat_list_empty(self, ui, t, searching);
        }
        if searching {
            self.draw_global_search_results(ui, t);
        }
    }
}

/// The snippet a global search result shows: the matched text
/// windowed around the first match (about 24 characters of
/// lead-in and 56 of follow-through), ellipsized at the cuts,
/// on one line. Without a match (a caller error), the head of
/// the text stands in.
pub(crate) fn search_snippet(body: &str, query: &str) -> String {
    let flat: String = body.chars().map(|c| if c == '\n' { ' ' } else { c }).collect();
    let needle = query.trim().to_lowercase();
    let lower = flat.to_lowercase();
    let Some(byte_pos) = lower.find(&needle) else {
        return crate::widgets::truncate_chars(&flat, 90);
    };
    let chars: Vec<char> = flat.chars().collect();
    // The window counts characters of the original string,
    // but the match is located in the lowercased copy, whose
    // character count runs ahead of the original wherever a
    // character's lowercase expands (U+0130 lowercases to
    // 'i' plus a combining dot above). Map every lowercased
    // character back to the original character it came from
    // so the two counts translate exactly. Per-char lowercase
    // counts are the counts the whole-string lowercase
    // produces: the only context-sensitive default mapping,
    // the Greek final sigma, is one character either way.
    let origin: Vec<usize> = flat
        .chars()
        .enumerate()
        .flat_map(|(index, c)| std::iter::repeat_n(index, c.to_lowercase().count()))
        .collect();
    let lower_at = lower[..byte_pos].chars().count();
    let match_at = origin.get(lower_at).copied().unwrap_or(0);
    let match_len = match needle.chars().count() {
        0 => 0,
        n => origin.get(lower_at + n - 1).map(|last| last + 1 - match_at).unwrap_or(n),
    };
    let start = match_at.saturating_sub(24);
    let end = (match_at + match_len + 56).min(chars.len());
    // The window edges are char counts; turn them into byte
    // offsets and snap them outward to grapheme boundaries, so
    // the snippet never opens on a combining mark or the tail
    // of an emoji sequence, and never closes mid-cluster.
    let byte_at =
        |char_idx: usize| flat.char_indices().nth(char_idx).map(|(b, _)| b).unwrap_or(flat.len());
    let mut start_byte = crate::widgets::ceil_grapheme_boundary(&flat, byte_at(start));
    // The same guard at the opening edge: when the match's
    // own cluster starts before the window (the lead-in cut
    // lands inside one long ZWJ chain that also holds the
    // match), snapping the start forward lands past the
    // match and the snippet would show only the ellipsis.
    // Pull the start back to the match cluster's first byte.
    let match_start_byte = byte_at(match_at);
    let cluster_start = crate::widgets::floor_grapheme_boundary(&flat, match_start_byte);
    if start_byte > cluster_start {
        start_byte = cluster_start;
    }
    let mut end_byte = crate::widgets::floor_grapheme_boundary(&flat, byte_at(end));
    // The window must never floor the match itself away: when
    // the match's own cluster runs past the window's end (one
    // long ZWJ chain, say), the floored end can land before
    // the match and the snippet would show only the ellipsis.
    // Extend the end to the match cluster's end in that case.
    let match_end_byte = byte_at(match_at + match_len);
    if end_byte < match_end_byte {
        end_byte = crate::widgets::ceil_grapheme_boundary(&flat, match_end_byte - 1);
    }
    let mut out = String::new();
    if start > 0 {
        out.push('\u{2026}');
    }
    if end_byte > start_byte {
        out.push_str(&flat[start_byte..end_byte]);
    }
    if end < chars.len() {
        out.push('\u{2026}');
    }
    out
}

/// A global search hit's date line, in the chat list's date
/// language (the Starred panel's compact form): today's hits
/// show their clock, yesterday's its word, older ones a short
/// calendar date.
fn hit_date(timestamp: i64) -> String {
    // The relative days are decided on the day grid itself,
    // never by matching fmt_day's words: those follow the
    // active locale, so an English-literal match silently
    // dropped today's clock (and yesterday's word) for every
    // other language.
    let day = crate::live::local_day(timestamp);
    let today = crate::live::local_day(crate::state::now_unix() as i64);
    match day - today {
        0 => crate::live::fmt_time(timestamp),
        -1 => crate::i18n::t("time.yesterday"),
        _ => {
            let label = crate::live::fmt_day(timestamp);
            let mut parts = label.split_whitespace();
            match (parts.next(), parts.next(), parts.next()) {
                (Some(d), Some(m), Some(y)) => {
                    let month: String = m.chars().take(3).collect();
                    format!("{d} {month} {y}")
                }
                _ => label,
            }
        }
    }
}

impl App {
    /// Recomputes the global message search when the chat
    /// list's query or any input it reads changed since the
    /// last computation (section 25). Live mode asks the archive store (the one
    /// honest query path over every chat); demo mode scans the
    /// in-memory chats with the same visible-text matcher, the
    /// open chat read from its working copy.
    /// The stamp of everything `refresh_global_search`
    /// reads besides the query: per chat, the
    /// lock flag and title the hit rows consult; in live
    /// mode the archive's content revision; in demo mode
    /// each chat's message fold (the in-chat find's fold:
    /// id, visible text, deleted per message). Keying the
    /// cache on the query alone served stale hits under an
    /// unchanged query: arrivals never appeared, edits and
    /// revokes kept their old snippets, and locking a chat
    /// left its hits painted outside the lock gate.
    fn global_search_stamp(&self) -> u64 {
        let mut fold: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |bytes: &[u8]| {
            for b in bytes {
                fold ^= u64::from(*b);
                fold = fold.wrapping_mul(0x0100_0000_01b3);
            }
        };
        for chat in &self.chatlist.chats {
            mix(&chat.id.to_le_bytes());
            mix(&[u8::from(chat.locked)]);
            mix(chat.title.as_bytes());
            mix(&[0xff]);
        }
        if self.session.live_mode {
            if let Some(store) = self.session.live.as_ref().and_then(|s| s.store.as_ref()) {
                mix(&store.revision().to_le_bytes());
            }
        } else {
            for chat in &self.chatlist.chats {
                let messages: &[core::model::Message] = if chat.id == self.chatlist.selected_chat {
                    &self.conversation.conversation
                } else {
                    &chat.messages
                };
                mix(&crate::conversation::chat_search_fold(messages).to_le_bytes());
            }
        }
        fold
    }
}

impl App {
    pub(crate) fn refresh_global_search(&mut self) {
        let query = self.chatlist.search.trim().to_owned();
        let stamp = self.global_search_stamp();
        if self.panels.global_search.query == query && self.panels.global_search.stamp == stamp {
            return;
        }
        self.panels.global_search.query = query.clone();
        self.panels.global_search.stamp = stamp;
        self.panels.global_search.hits.clear();
        self.panels.global_search.capped = false;
        if query.is_empty() {
            return;
        }
        const CAP: usize = 100;
        if self.session.live_mode {
            let Some(session) = &self.session.live else { return };
            let Some(store) = &session.store else { return };
            // The store page is newest first across every
            // chat, but hits are dropped below for locked
            // chats and chats missing from the roster, so a
            // single page of CAP + 1 can be all drops while
            // older matches exist. Fetch widening pages until
            // CAP hits survive the filter or the store runs
            // out; each wider page repeats the previous one
            // as a prefix, so only the new tail is filtered.
            // The widest fetch is bounded, so a query that
            // matches only dropped chats cannot walk the
            // whole archive on every refresh.
            const MAX_FETCH: usize = 100_001;
            let mut hits: Vec<crate::state::GlobalHit> = Vec::new();
            let mut seen = 0usize;
            let mut want = CAP + 1;
            loop {
                let Ok(found) = store.search_messages(&query, want) else { return };
                let total = found.len();
                for hit in found.into_iter().skip(seen) {
                    let chat_id = crate::live::jid_id(&hit.chat_jid);
                    let Some(chat) = self.chatlist.chats.iter().find(|c| c.id == chat_id) else {
                        continue;
                    };
                    // Locked chats are invisible to global search:
                    // their content sits behind the lock code, and
                    // a hit here would quote it outside the gate.
                    if chat.locked {
                        continue;
                    }
                    let chat_title = self.display_chat_title(chat);
                    hits.push(crate::state::GlobalHit {
                        chat_id,
                        msg_id: crate::live::message_id(&hit.chat_jid, &hit.message_id),
                        chat_title,
                        sender: if hit.from_me { None } else { Some(hit.sender.clone()) },
                        snippet: search_snippet(&hit.body, &query),
                        when: hit_date(hit.timestamp),
                    });
                    if hits.len() > CAP {
                        break;
                    }
                }
                seen = total;
                if hits.len() > CAP || total < want || want >= MAX_FETCH {
                    self.panels.global_search.capped = hits.len() > CAP;
                    hits.truncate(CAP);
                    self.panels.global_search.hits = hits;
                    break;
                }
                want = (want * 10).min(MAX_FETCH);
            }
            return;
        }
        let mut hits: Vec<crate::state::GlobalHit> = Vec::new();
        for chat in &self.chatlist.chats {
            // Locked chats are skipped here too (demo path):
            // the same gate as the live search above.
            if chat.locked {
                continue;
            }
            let messages: &[core::model::Message] = if chat.id == self.chatlist.selected_chat {
                &self.conversation.conversation
            } else {
                &chat.messages
            };
            for msg in messages.iter().rev() {
                if core::filter::message_text_matches(msg, &query) {
                    hits.push(crate::state::GlobalHit {
                        chat_id: chat.id,
                        msg_id: msg.id,
                        chat_title: self.display_chat_title(chat),
                        sender: msg.sender.clone(),
                        snippet: search_snippet(core::filter::visible_text(msg), &query),
                        when: crate::starred::compact_date(msg),
                    });
                    if hits.len() > CAP {
                        break;
                    }
                }
            }
            if hits.len() > CAP {
                break;
            }
        }
        self.panels.global_search.capped = hits.len() > CAP;
        hits.truncate(CAP);
        self.panels.global_search.hits = hits;
    }
}

impl App {
    /// Profile photos for the chats the current global search
    /// hits belong to, resolved through the shared avatar
    /// funnel ([`App::chat_avatar_photo_for`]): the same
    /// resolution the chat list rows and the conversation
    /// header use, so a result row wears its chat's picture
    /// instead of always falling back to the painted form.
    /// Keyed by chat id, one resolution per distinct hit chat.
    /// Only the identity the funnel reads (id, kind, title) is
    /// collected per chat, never the chat with its history.
    pub(crate) fn search_photos(
        &mut self,
        ctx: &egui::Context,
    ) -> std::collections::HashMap<u64, egui::TextureId> {
        let mut inputs: Vec<(u64, core::model::ChatKind, String)> = Vec::new();
        for hit in &self.panels.global_search.hits {
            if inputs.iter().any(|(id, _, _)| *id == hit.chat_id) {
                continue;
            }
            if let Some(chat) = self.chatlist.chats.iter().find(|c| c.id == hit.chat_id) {
                inputs.push((chat.id, chat.kind, chat.title.clone()));
            }
        }
        let mut out = std::collections::HashMap::new();
        for (id, kind, title) in &inputs {
            if let Some(tex) = self.chat_avatar_photo_for(ctx, *id, *kind, title) {
                out.insert(*id, tex);
            }
        }
        out
    }
}

impl App {
    /// The Messages section under the chat rows while the list
    /// search carries a query (section 25): one row per match
    /// on the shared chat-row geometry (the Starred panel's
    /// anatomy), opening the hit's chat at the hit's message
    /// through the one stream locate path.
    pub(crate) fn draw_global_search_results(&mut self, ui: &mut egui::Ui, t: Tokens) {
        ui.add_space(SP_2_5);
        ui.label(
            RichText::new(crate::i18n::t("search.messages"))
                .font(crate::theme::semibold(tokens::TEXT_LABEL))
                .color(rgb(t.text_secondary)),
        );
        ui.add_space(SP_1);
        if self.panels.global_search.hits.is_empty() {
            ui.label(
                RichText::new(crate::i18n::t("search.no_messages")).color(rgb(t.text_secondary)),
            );
            return;
        }
        let photos = self.search_photos(ui.ctx());
        let hits = std::mem::take(&mut self.panels.global_search.hits);
        let mut open: Option<(u64, u64)> = None;
        crate::widgets::show_scroll_area_at_panel_edge(
            ui,
            "global_search_results",
            egui::ScrollArea::vertical().auto_shrink([false, false]),
            |ui| {
                for hit in &hits {
                    // A search hit is a shared list row like
                    // every other panel row: same slots, same
                    // opaque step wash.
                    let row = crate::widgets::list_row_std(
                        ui,
                        t,
                        ("search_hit", hit.msg_id),
                        false,
                        Sense::click(),
                    );
                    let rect = row.rect;
                    let painter = ui.painter();
                    if let Some(chat) = self.chatlist.chats.iter().find(|c| c.id == hit.chat_id) {
                        crate::widgets::paint_chat_avatar_photo(
                            painter,
                            row.avatar_center(),
                            AVATAR_R,
                            chat,
                            photos.get(&chat.id).copied(),
                        );
                    }
                    let text_left = row.text_left();
                    let date_font = FontId::proportional(tokens::TEXT_LABEL);
                    let date_w = ui.ctx().fonts_mut(|f| {
                        f.layout_no_wrap(hit.when.clone(), date_font.clone(), rgb(t.text_faint))
                            .size()
                            .x
                    });
                    painter.text(
                        Pos2::new(rect.right() - 6.0, rect.top() + TITLE_DY),
                        egui::Align2::RIGHT_CENTER,
                        &hit.when,
                        date_font,
                        rgb(t.text_faint),
                    );
                    let title_budget = (rect.right() - 14.0 - date_w - text_left).max(0.0);
                    crate::widgets::paint_row_title(
                        ui,
                        &row,
                        &hit.chat_title,
                        crate::theme::medium(tokens::chatlist::TITLE_SIZE),
                        rgb(t.text_primary),
                        title_budget,
                    );
                    let line = match &hit.sender {
                        Some(sender) => format!("{sender}: {}", hit.snippet),
                        None => hit.snippet.clone(),
                    };
                    crate::widgets::paint_row_snippet(
                        ui,
                        &row,
                        &line,
                        FontId::proportional(tokens::TEXT_BODY2),
                        rgb(t.text_secondary),
                        rect.right() - 14.0,
                    );
                    if row.response.clicked() {
                        open = Some((hit.chat_id, hit.msg_id));
                    }
                }
            },
        );
        self.panels.global_search.hits = hits;
        if let Some((chat_id, msg_id)) = open {
            // Opening a result follows the Starred panel's path:
            // switch chats when needed (the demo working copy
            // goes back first), then locate the message in the
            // stream with the scroll and the highlight wash.
            if chat_id != self.chatlist.selected_chat {
                if !self.session.live_mode {
                    let previous = self.chatlist.selected_chat;
                    self.write_back_conversation(previous);
                }
                self.panels.open_community = None;
                self.panels.community_home_from_overview = false;
                self.panels.community_origin = None;
                self.select_chat_now(chat_id);
            } else {
                // Already the open chat: selecting its result
                // still presents the conversation in
                // single-pane mode.
                self.shell.conversation_open = true;
            }
            self.conversation.scroll_to_message = Some(msg_id);
            self.conversation.highlight_message = Some(msg_id);
            self.conversation.highlight_started = None;
        }
    }
}

#[cfg(test)]
mod search_tests {
    use super::{chat_preview_display, preview_adds_beyond_label, search_snippet, App};
    use crate::state::Args;
    use core::model::{Chat, ChatKind, PreviewMedia};

    fn chat(preview: &str, sender: Option<&str>, media: Option<PreviewMedia>) -> Chat {
        let mut chat = core::model::demo_announcement_chat();
        chat.preview = preview.to_owned();
        chat.preview_sender = sender.map(ToOwned::to_owned);
        chat.preview_media = media;
        chat
    }

    /// The owner's live capture: an uncaptioned photo preview
    /// read "Photo Photo" because the body already was the
    /// media word and the row painted the label beside it. The
    /// composed line carries the word exactly once, in every
    /// shape: bare, group-prefixed, captioned, and voiced.
    #[test]
    fn preview_line_names_media_once() {
        let dm_photo = chat("Photo", None, Some(PreviewMedia::Photo));
        assert_eq!(chat_preview_display(&dm_photo), "Photo");
        let group_photo = chat("Photo", Some("Ana"), Some(PreviewMedia::Photo));
        assert_eq!(chat_preview_display(&group_photo), "Ana: Photo");
        let captioned = chat("sunset at the lake", Some("Ana"), Some(PreviewMedia::Photo));
        assert_eq!(chat_preview_display(&captioned), "Photo Ana: sunset at the lake");
        let voice = chat("Voice message", None, Some(PreviewMedia::Voice(9)));
        assert_eq!(chat_preview_display(&voice), "Voice message · 0:09");
        let text = chat("see you at 7", Some("Ana"), None);
        assert_eq!(chat_preview_display(&text), "Ana: see you at 7");
        assert!(!preview_adds_beyond_label("Photo", "Photo"));
        assert!(!preview_adds_beyond_label("Voice message", "Voice message · 0:09"));
        assert!(preview_adds_beyond_label("a caption", "Photo"));
    }

    #[test]
    fn snippet_windows_around_the_match() {
        let body = "the quick brown fox jumps over the lazy dog near the river bank at dawn";
        let out = search_snippet(body, "lazy");
        assert!(out.contains("lazy dog"), "{out}");
        assert!(out.starts_with('\u{2026}'), "long lead-in is ellipsized: {out}");
        // A short body passes through whole.
        assert_eq!(search_snippet("lazy day", "lazy"), "lazy day");
        // Newlines flatten: a snippet is one line.
        assert_eq!(search_snippet("one\nlazy\ntwo", "lazy"), "one lazy two");
        // No match: the head stands in.
        assert_eq!(search_snippet("nothing here", "zzz"), "nothing here");
    }

    /// RIF-251: the Favorites filter with no favorite chats
    /// paints the native empty state (the message naming the
    /// filter, plus the link back to All), not the legacy
    /// top-left "No chats match this filter." The demo set
    /// carries one favorite (a pinned group maps to
    /// favorite), so the test clears the flags first.
    #[test]
    fn favorites_filter_empty_state_names_the_filter_and_offers_all() {
        use core::filter::ChatFilter;
        let (mut app, ctx) = app();
        for chat in &mut app.chatlist.chats {
            chat.favorite = false;
        }
        app.chatlist.filter = ChatFilter::Favorites;
        let painted = drive_chat_list(&mut app, &ctx);
        assert!(
            painted.iter().any(|text| text == "No chats in Favorites"),
            "the empty state names the filter: {painted:?}"
        );
        assert!(
            painted.iter().any(|text| text == "View all chats"),
            "the link back to All paints: {painted:?}"
        );
        assert!(
            !painted.iter().any(|text| text == "No chats match this filter."),
            "the legacy label is gone: {painted:?}"
        );
    }

    #[test]
    fn snippet_window_survives_lowercase_expansion_before_the_match() {
        // U+0130 (Latin capital I with dot above) lowercases
        // to two chars ('i' plus a combining dot above), so a
        // run of them before the match inflates any count
        // taken on the lowercased copy. The window is computed
        // in original-string chars, so the matched text must
        // still land inside the snippet.
        let body = format!("{}needle{}", "\u{130}".repeat(30), "x".repeat(80));
        let out = search_snippet(&body, "needle");
        assert!(out.contains("needle"), "the match stays in the window: {out}");
    }

    fn app() -> (App, egui::Context) {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = App::new(Args::for_test(), &ctx);
        app.chatlist.chats = core::model::demo_chats();
        for chat in &mut app.chatlist.chats {
            chat.messages = core::model::demo_messages_for(chat.id);
        }
        (app, ctx)
    }

    /// Drives the chat list panel for a few frames and
    /// returns the last frame's painted texts.
    fn drive_chat_list(app: &mut App, ctx: &egui::Context) -> Vec<String> {
        let mut time = 0.0f64;
        let mut shapes = Vec::new();
        for _ in 0..3 {
            time += 0.05;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::Vec2::new(1180.0, 760.0),
                )),
                time: Some(time),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ctx| {
                let mut root = egui::Ui::new(
                    ctx.clone(),
                    egui::Id::unique("chatlist_search_test_root"),
                    egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::Vec2::new(1180.0, 760.0),
                    )),
                );
                app.draw_chat_list(&mut root);
            });
            out.textures_delta.clear();
            shapes = out.shapes;
        }
        shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some(text.galley.job.text.clone()),
                _ => None,
            })
            .collect()
    }

    fn archived_mike_app() -> (App, egui::Context) {
        let (mut app, ctx) = app();
        app.session.live = None;
        app.session.live_mode = false;
        let mike = app
            .chatlist
            .chats
            .iter_mut()
            .find(|c| c.title == "Mike Johnson")
            .expect("the demo set has Mike Johnson");
        mike.archived = true;
        // The probe title appears in no message text and no
        // preview, so only the chat row can paint it: the
        // global Messages section (which matches message
        // text, and would name this chat for a "mike" query)
        // cannot satisfy the assertions below.
        mike.title = "Zzarchived Probe".to_owned();
        (app, ctx)
    }

    /// PR #233 follow-up (CodeRabbit 6203168273): a typed
    /// query on the plain list paints the archived chat's
    /// row, so an archived chat is findable by title from
    /// the plain search even though the Archived panel
    /// carries no search control.
    #[test]
    fn plain_search_paints_the_archived_chat_row() {
        let (mut app, ctx) = archived_mike_app();
        app.chatlist.search = "zzarchived".to_owned();
        let texts = drive_chat_list(&mut app, &ctx);
        assert!(
            texts.iter().any(|t| t.contains("Zzarchived Probe")),
            "a plain-list title query paints the archived chat, got {texts:?}"
        );
    }

    /// The unsearched plain list still hides the archived
    /// chat: no painted text names it.
    #[test]
    fn unsearched_plain_list_hides_the_archived_chat() {
        let (mut app, ctx) = archived_mike_app();
        let texts = drive_chat_list(&mut app, &ctx);
        assert!(
            texts.iter().all(|t| !t.contains("Zzarchived Probe")),
            "an unsearched All list must not paint the archived chat, got {texts:?}"
        );
    }

    /// A search hit row resolves the same portrait the chat
    /// list paints for its chat: the identical texture, through
    /// the shared funnel, not a second resolution that could
    /// drift from the list's.
    #[test]
    fn search_rows_resolve_the_chat_list_photo() {
        let (mut app, ctx) = app();
        app.chatlist.search = "handover".to_owned();
        app.refresh_global_search();
        let sarah = app
            .chatlist
            .chats
            .iter()
            .find(|c| c.title == "Sarah Miller")
            .expect("the demo set has Sarah Miller")
            .id;
        assert!(
            app.panels.global_search.hits.iter().any(|h| h.chat_id == sarah),
            "the demo query lands a hit in Sarah Miller's chat"
        );
        let list_photo = app.demo_photos(&ctx).get(&sarah).copied();
        assert!(list_photo.is_some(), "the chat list paints Sarah's portrait");
        let search_photos = app.search_photos(&ctx);
        assert_eq!(
            search_photos.get(&sarah).copied(),
            list_photo,
            "a search row resolves the identical texture the chat list paints"
        );
    }

    /// A chat the list shows without a photo (a demo group)
    /// resolves to nothing for its search rows too: the
    /// resolver never invents a picture the list lacks.
    #[test]
    fn search_photos_invent_nothing_the_list_lacks() {
        let (mut app, ctx) = app();
        let group = app
            .chatlist
            .chats
            .iter()
            .find(|c| c.kind == ChatKind::Group)
            .expect("the demo set has a group")
            .clone();
        app.panels.global_search.hits.push(crate::state::GlobalHit {
            chat_id: group.id,
            msg_id: 1,
            chat_title: group.title.clone(),
            sender: None,
            snippet: "x".to_owned(),
            when: "Today".to_owned(),
        });
        assert!(
            !app.demo_photos(&ctx).contains_key(&group.id),
            "the chat list shows this group without a photo"
        );
        let photos = app.search_photos(&ctx);
        assert!(
            !photos.contains_key(&group.id),
            "a chat the list shows without a photo resolves to nothing"
        );
    }

    #[test]
    fn snippet_window_keeps_a_match_spanning_the_window_end() {
        // The match is one long ZWJ chain that runs far past
        // the window's trailing context: flooring the window
        // end used to land before the match, so the snippet
        // showed only the ellipsis and hid the very text the
        // user searched for.
        let body = format!("👨{} tail", "\u{200d}👩".repeat(40));
        let out = search_snippet(&body, "👨");
        assert!(out.contains("👨\u{200d}👩"), "the matched grapheme survives: {out}");
        assert_ne!(out, "…");
    }

    #[test]
    fn snippet_window_never_ceils_the_match_away() {
        // The match is the last member of one long ZWJ chain
        // and the lead-in cut lands inside the same chain:
        // snapping the window start forward used to land at
        // the chain's end, past the match, so the snippet
        // showed only the ellipsis.
        let body = format!("{}👩", "👨\u{200d}".repeat(30));
        let out = search_snippet(&body, "👩");
        assert!(out.contains('👩'), "the matched grapheme survives: {out}");
        assert_ne!(out, "…");
    }

    #[test]
    fn snippet_head_never_splits_a_cluster() {
        // The no-match head cut used to be a raw char take: a
        // ZWJ sequence straddling it left the snippet ending on
        // a dangling joiner.
        let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
        let body = format!("{}{family}{}", "a".repeat(86), "z".repeat(50));
        let out = search_snippet(&body, "qqq");
        assert_eq!(out, "a".repeat(86));
    }

    #[test]
    fn snippet_window_never_opens_mid_cluster() {
        // The lead-in cut lands inside the family emoji: the
        // window must open on the next whole char, never on a
        // combining mark or the tail of the sequence.
        let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
        let body = format!("{}{family}{}needle{}", "x".repeat(10), "y".repeat(20), "z".repeat(80));
        let out = search_snippet(&body, "needle");
        assert!(out.starts_with("\u{2026}y"), "window opens on a whole char: {out:?}");
        assert!(!out.contains('\u{200d}'), "no joiner survives the cut: {out:?}");
    }
}

#[cfg(test)]
mod counts_tests {
    use super::roster_counts;
    use core::model::{Chat, ChatKind};

    fn chat(kind: ChatKind) -> Chat {
        let mut chat = core::model::demo_announcement_chat();
        chat.kind = kind;
        chat.unread = 0;
        chat.archived = false;
        chat.locked = false;
        chat.favorite = false;
        chat
    }

    #[test]
    fn roster_counts_fold_every_count_in_one_pass() {
        // The counted chip filters exclude archived and locked
        // chats; the archived and locked counts cover every
        // chat in their state, including one that is both.
        let mut dm_unread = chat(ChatKind::Dm);
        dm_unread.unread = 2;
        let mut dm_archived = chat(ChatKind::Dm);
        dm_archived.archived = true;
        dm_archived.unread = 3;
        let mut dm_locked = chat(ChatKind::Dm);
        dm_locked.locked = true;
        dm_locked.unread = 1;
        dm_locked.favorite = true;
        let mut group_favorite = chat(ChatKind::Group);
        group_favorite.favorite = true;
        let mut group_both = chat(ChatKind::Group);
        group_both.archived = true;
        group_both.locked = true;
        let chats = vec![dm_unread, dm_archived, dm_locked, group_favorite, group_both];
        let counts = roster_counts(&chats);
        assert_eq!(counts.unread, 1, "only the plain DM counts as unread");
        assert_eq!(counts.groups, 1, "only the plain group counts as a group");
        assert_eq!(counts.favorites, 1, "the locked favorite does not count");
        assert_eq!(counts.archived, 2);
        assert_eq!(counts.locked, 2);
        let empty = roster_counts(&[]);
        assert_eq!(
            empty.unread + empty.groups + empty.favorites + empty.archived + empty.locked,
            0
        );
    }
}

#[cfg(test)]
mod self_chat_tests {
    use super::{is_self_chat, self_chat_title};
    use core::model::{Chat, ChatKind};

    fn chat(kind: ChatKind, title: &str) -> Chat {
        let mut chat = core::model::demo_announcement_chat();
        chat.kind = kind;
        chat.title = title.to_owned();
        chat
    }

    #[test]
    fn self_chat_matches_by_jid_when_the_session_knows_it() {
        let mine = chat(ChatKind::Dm, "+10000000000");
        assert!(is_self_chat(
            &mine,
            &["10000000000@s.whatsapp.net"],
            Some("10000000000@s.whatsapp.net"),
            "",
        ));
        // A different direct chat is not the self chat, even
        // when its title happens to be the own name: with a
        // JID known, the JID alone decides.
        let other = chat(ChatKind::Dm, "Rifan");
        assert!(!is_self_chat(
            &other,
            &["10000000000@s.whatsapp.net"],
            Some("10000000007@s.whatsapp.net"),
            "Rifan",
        ));
    }

    #[test]
    fn self_chat_jid_match_wins_over_a_same_name_contact() {
        // The false positive the name fallback could not rule
        // out: two direct chats, one addressed to the account
        // itself under a title that is not the own name, and
        // one addressed to a contact saved under the exact own
        // name. With the own JID known, only the first is the
        // self chat.
        let own = &["10000000000@s.whatsapp.net"];
        let mine = chat(ChatKind::Dm, "+10000000000");
        assert!(is_self_chat(&mine, own, Some("10000000000@s.whatsapp.net"), "Rifan"));
        let namesake = chat(ChatKind::Dm, "Rifan");
        assert!(!is_self_chat(&namesake, own, Some("10000000007@s.whatsapp.net"), "Rifan"));
    }

    #[test]
    fn self_chat_matches_under_the_own_lid() {
        // A self chat addressed under the account's LID
        // instead of its phone-number JID is still the self
        // chat when the backend reported the LID.
        let own = &["10000000000@s.whatsapp.net", "10000000000@lid"];
        let mine = chat(ChatKind::Dm, "+10000000000");
        assert!(is_self_chat(&mine, own, Some("10000000000@lid"), "Rifan"));
        // Another person's LID-addressed chat is not.
        let other = chat(ChatKind::Dm, "Rifan");
        assert!(!is_self_chat(&other, own, Some("10000000007@lid"), "Rifan"));
    }

    #[test]
    fn self_chat_matches_a_device_suffixed_jid() {
        // The own profile reports the LID without a device
        // part, while the roster can key the self chat with
        // one: the account address is the same, so it matches.
        let lid_own = &["10000000000@lid"];
        let mine = chat(ChatKind::Dm, "+10000000000");
        assert!(is_self_chat(&mine, lid_own, Some("10000000000:2@lid"), "Rifan"));
        // The device-suffixed phone-number form matches too.
        let pn_own = &["10000000000@s.whatsapp.net"];
        assert!(is_self_chat(&mine, pn_own, Some("10000000000:2@s.whatsapp.net"), "Rifan"));
        // A device part on the reported own address is
        // tolerated the same way.
        let device_own = &["10000000000:2@lid"];
        assert!(is_self_chat(&mine, device_own, Some("10000000000@lid"), "Rifan"));
        // A different account stays different once the device
        // part is stripped: its user part never equals the own
        // one, suffixed or not.
        let other = chat(ChatKind::Dm, "Rifan");
        assert!(!is_self_chat(&other, lid_own, Some("10000000007:2@lid"), "Rifan"));
        assert!(!is_self_chat(&other, pn_own, Some("10000000007:2@s.whatsapp.net"), "Rifan"));
    }

    #[test]
    fn self_chat_matches_by_own_name_without_a_known_jid() {
        let mine = chat(ChatKind::Dm, "Rifan");
        assert!(is_self_chat(&mine, &[], Some("10000000000@s.whatsapp.net"), "Rifan"));
        // No own name known: the rule never fires.
        assert!(!is_self_chat(&mine, &[], None, ""));
        assert!(!is_self_chat(&mine, &[], None, "  "));
        // Another contact's chat never matches.
        let other = chat(ChatKind::Dm, "Sarah Miller");
        assert!(!is_self_chat(&other, &[], None, "Rifan"));
        // Groups and channels are never the self chat, even
        // under the own name or the own JID.
        let group = chat(ChatKind::Group, "Rifan");
        assert!(!is_self_chat(&group, &[], None, "Rifan"));
        assert!(!is_self_chat(
            &group,
            &["10000000000@s.whatsapp.net"],
            Some("10000000000@s.whatsapp.net"),
            "Rifan",
        ));
    }

    #[test]
    fn self_chat_title_prefers_the_own_name_and_falls_back_to_the_title() {
        assert_eq!(self_chat_title("+6281234567890", "Rifan", "(You)"), "Rifan (You)");
        // No own name: the current title (the own number)
        // carries the suffix instead of a raw identifier
        // standing alone.
        assert_eq!(self_chat_title("+6281234567890", "", "(You)"), "+6281234567890 (You)");
        assert_eq!(self_chat_title("+6281234567890", "  ", "(Anda)"), "+6281234567890 (Anda)");
    }
}

#[cfg(test)]
mod fingerprint_tests {
    use crate::state::{App, Args};

    /// The demo roster fingerprint must move on
    /// every field `ChatFilter::matches` reads. The lock state
    /// was the one omission: a demo chat whose lock flipped
    /// with nothing else changing left the filter memo serving
    /// the old ordering, even though the Locked preset and the
    /// guard that hides locked chats elsewhere both read it.
    #[test]
    fn roster_fingerprint_moves_when_a_chat_locks() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        // Args parses as live by default and its fields are
        // private outside state.rs, so the demo roster is
        // seeded directly: the fingerprint reads the roster
        // and the filter state, nothing else.
        let mut app = App::new(Args::from_env(), &ctx);
        app.session.live = None;
        app.session.live_mode = false;
        app.chatlist.chats = core::model::demo_chats();
        assert!(!app.chatlist.chats.is_empty(), "the demo roster is seeded");
        let before = app.roster_fingerprint();
        app.chatlist.chats[0].locked = !app.chatlist.chats[0].locked;
        assert_ne!(
            app.roster_fingerprint(),
            before,
            "flipping one chat's lock state moves the fingerprint"
        );
    }

    /// Global search results follow in-place
    /// changes under an unchanged query: a message deleted
    /// after the compute leaves the hit list on the next
    /// refresh.
    #[test]
    fn global_search_refresh_follows_in_place_changes() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = App::new(Args::from_env(), &ctx);
        app.session.live = None;
        app.session.live_mode = false;
        app.chatlist.chats = core::model::demo_chats();
        app.chatlist.selected_chat = u64::MAX;
        let chat_idx = 0;
        let msg_id = 999_001u64;
        app.chatlist.chats[chat_idx].messages.push(core::model::Message::theirs(
            msg_id,
            "Ana",
            "zebra crossing at dawn",
            "10:00",
        ));
        app.chatlist.search = "zebra".to_owned();
        app.refresh_global_search();
        assert!(
            app.panels.global_search.hits.iter().any(|h| h.msg_id == msg_id),
            "control: the new message is found"
        );
        let chat = &mut app.chatlist.chats[chat_idx];
        for m in chat.messages.iter_mut() {
            if m.id == msg_id {
                m.deleted = true;
            }
        }
        app.refresh_global_search();
        assert!(
            app.panels.global_search.hits.iter().all(|h| h.msg_id != msg_id),
            "a message deleted under an unchanged query leaves the hit list"
        );
    }
}

#[cfg(test)]
mod hit_date_tests {
    use super::hit_date;

    #[test]
    fn hit_dates_show_clock_today_and_yesterday_word() {
        // hit_date decides by the day distance: a hit from
        // today shows its clock, one from yesterday the word.
        let now = crate::state::now_unix() as i64;
        let today = hit_date(now);
        let yesterday = hit_date(now - 86_400);
        assert_eq!(today, crate::live::fmt_time(now), "today's hit shows its clock");
        assert_eq!(yesterday, "Yesterday");
    }
}

#[cfg(test)]
mod meta_ai_row_tests {
    use crate::state::Args;
    use core::model::ChatKind;

    fn app_with_meta_ai(verified: bool) -> (crate::state::App, egui::Context) {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = crate::state::App::new(Args::for_test(), &ctx);
        app.session.live = None;
        app.session.live_mode = false;
        let mut chats = core::model::demo_chats();
        for chat in &mut chats {
            chat.messages = core::model::demo_messages_for(chat.id);
        }
        let mut meta_ai = core::model::demo_announcement_chat();
        meta_ai.id = 9901;
        meta_ai.kind = ChatKind::Dm;
        meta_ai.title = "Meta AI".to_owned();
        meta_ai.subtitle = String::new();
        meta_ai.preview = "Ask me anything".to_owned();
        meta_ai.preview_sender = None;
        meta_ai.community = None;
        meta_ai.unread = 0;
        meta_ai.verified = verified;
        meta_ai.meta_ai = true;
        chats.insert(0, meta_ai);
        app.chatlist.chats = chats;
        (app, ctx)
    }

    /// Drives the chat list panel for a few frames and
    /// returns the last frame's painted texts.
    fn drive_chat_list(app: &mut crate::state::App, ctx: &egui::Context) -> Vec<String> {
        let mut time = 0.0f64;
        let mut shapes = Vec::new();
        for _ in 0..3 {
            time += 0.05;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::Vec2::new(1180.0, 760.0),
                )),
                time: Some(time),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ctx| {
                let mut root = egui::Ui::new(
                    ctx.clone(),
                    egui::Id::unique("meta_ai_row_test_root"),
                    egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::Vec2::new(1180.0, 760.0),
                    )),
                );
                app.draw_chat_list(&mut root);
            });
            out.textures_delta.clear();
            shapes = out.shapes;
        }
        shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some(text.galley.job.text.clone()),
                _ => None,
            })
            .collect()
    }

    /// Owner triage on RIF-40: the Meta AI row must not
    /// wear the "AI" chip (original WhatsApp shows no such
    /// badge next to the assistant's name); the name itself
    /// and the verified badge are the native treatment and
    /// stay. The chip was its own text shape reading exactly
    /// "AI", so the painted texts pin its absence, and the
    /// verified badge is counted differentially through its
    /// check glyph (read ticks elsewhere in the list paint
    /// the same glyph in both runs and cancel out).
    #[test]
    fn meta_ai_row_paints_no_ai_chip_but_keeps_the_verified_badge() {
        let (mut app, ctx) = app_with_meta_ai(true);
        let painted = drive_chat_list(&mut app, &ctx);
        assert!(
            painted.iter().any(|text| text == "Meta AI"),
            "the assistant's row paints its name: {painted:?}"
        );
        assert!(
            !painted.iter().any(|text| text.trim() == "AI"),
            "no standalone AI chip text paints next to the name: {painted:?}"
        );
        let check = crate::icons::glyph(crate::icons::Icon::Check);
        let with_badge = painted
            .iter()
            .filter(|text| text.contains(check))
            .count();
        let (mut plain_app, plain_ctx) = app_with_meta_ai(false);
        let without_badge = drive_chat_list(&mut plain_app, &plain_ctx)
            .iter()
            .filter(|text| text.contains(check))
            .count();
        assert!(
            with_badge > without_badge,
            "the verified badge still paints for the assistant ({with_badge} vs {without_badge})"
        );
    }
}

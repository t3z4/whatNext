//! Calls panel: the call history as a LEFT panel (the WhatsApp
//! / Telegram pattern for secondary lists), while the
//! conversation stays on the right. One row paradigm serves
//! the panel and portrait alike: a header with the shared
//! panel title, its kebab and the full green circle for a new
//! call; the panel's search, directly under the header (the
//! All / Missed chip strip is the portrait slice's own, the
//! phone reference's pattern, not the panel's); a "Favorites"
//! section over the favorite chats (see `calls_favorites`)
//! when the roster carries any; a "Recent" section label;
//! and rows with the contact's avatar and name, a direction
//! glyph with the day, time and duration in the subtitle
//! line (a missed call's subtitle is the red Missed label,
//! with the date after it), and a call-back
//! action at the trailing edge whose glyph matches the
//! entry's kind. A row carries no permanent info button:
//! opening the row's chat puts the contact's info one tap away
//! in the conversation header, the surface that owns it.
//!
//! Portrait mode draws its own slice of the same data, cut to
//! the owner's phone reference (the native dialer's log): big
//! title and search icon, the same chips and rows, a bold
//! "Recent" header, and the new call action on the tab's FAB
//! (see `draw_calls_panel_portrait`).
//!
//! Clicks are wired honestly: whatNext's call flow is
//! backend-driven and exists only in live mode (the offline
//! demo has no call path at all), so a row click or a picker
//! choice opens the chat in demo mode, and in live mode opens
//! the chat and starts the call through the same header path
//! the conversation uses. The history itself comes from
//! [`call_log_source`]: the archive's persisted records in
//! live mode (loaded when the session starts and extended as
//! calls complete), the scripted demo log in demo mode. The
//! two never mix.

use crate::state::App;
use crate::theme::{rgb, SP_1, SP_1_5, SP_2, SP_2_5, SP_3_5, SP_6, SP_SECTION};
use core::model::{CallDirection, CallEntry, CallKind, Chat, ChatKind};
use eframe::egui::{self, CornerRadius, FontId, Margin, Pos2, RichText, Sense, Vec2};

#[path = "calls_dial.rs"]
mod calls_dial;
#[path = "calls_favorites.rs"]
mod calls_favorites;
#[path = "calls_link_join.rs"]
mod calls_link_join;
#[path = "calls_link_send.rs"]
mod calls_link_send;
#[path = "calls_picker.rs"]
mod calls_picker;
use calls_favorites::{
    draw_favorites_section, draw_recent_rows, favorite_identities, favorites_all_open,
    photo_window_range, set_favorites_all_open, FAVORITES_COLLAPSED,
};
#[cfg(test)]
use calls_link_join::link_creator_name;
#[cfg(test)]
use calls_picker::picker_call_actions;
use calls_picker::picker_row_actions;

/// The demo call history, seeded from the demo contacts and
/// spread across the past week relative to `now` (unix
/// seconds): a mix of voice and video, incoming and outgoing
/// and missed, with and without recorded durations. Entries 1
/// and 10 are a consecutive pair from the same contact so the
/// grouped count shows in the demo list.
pub(crate) fn demo_call_log(now: i64) -> Vec<CallEntry> {
    const H: i64 = 3_600;
    const D: i64 = 86_400;
    let entry = |id: u64,
                 chat_id: u64,
                 kind: CallKind,
                 direction: CallDirection,
                 missed: bool,
                 duration_secs: u32,
                 timestamp: i64| CallEntry {
        id,
        chat_id,
        kind,
        direction,
        missed,
        duration_secs,
        timestamp,
    };
    vec![
        entry(1, 4, CallKind::Voice, CallDirection::Incoming, false, 131, now - 2 * H),
        entry(10, 4, CallKind::Voice, CallDirection::Incoming, false, 89, now - 3 * H),
        entry(2, 2, CallKind::Video, CallDirection::Outgoing, false, 45, now - 5 * H),
        entry(3, 7, CallKind::Voice, CallDirection::Incoming, true, 0, now - 26 * H),
        entry(4, 4, CallKind::Voice, CallDirection::Outgoing, false, 25, now - 30 * H),
        entry(5, 11, CallKind::Voice, CallDirection::Incoming, true, 0, now - 2 * D - H),
        entry(6, 2, CallKind::Voice, CallDirection::Incoming, false, 367, now - 3 * D),
        entry(7, 7, CallKind::Video, CallDirection::Incoming, true, 0, now - 4 * D - 2 * H),
        entry(8, 4, CallKind::Video, CallDirection::Outgoing, false, 754, now - 5 * D),
        entry(9, 11, CallKind::Voice, CallDirection::Outgoing, false, 61, now - 6 * D - H / 2),
    ]
}
/// Talk time the way the reference status lines write it:
/// "2 min 11 s", "45 s", "2 min", "1 h 5 min".
fn format_duration_label(secs: u32) -> String {
    let (h, m, s) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    if h > 0 {
        format!("{h} h {m} min")
    } else if m > 0 {
        if s > 0 {
            format!("{m} min {s} s")
        } else {
            format!("{m} min")
        }
    } else {
        format!("{s} s")
    }
}

/// The row's day: "Today"/"Yesterday", the weekday inside
/// the past week, and the calendar date beyond it (a
/// weekday alone cannot name a call from weeks ago), all
/// in the active locale. Relative days are decided on the
/// local day grid, never by matching the formatter's
/// locale-following words.
fn relative_day(timestamp: i64) -> String {
    let day = crate::live::local_day(timestamp);
    let today = crate::live::local_day(crate::state::now_unix() as i64);
    match day - today {
        0 => crate::i18n::t("time.today"),
        -1 => crate::i18n::t("time.yesterday"),
        // Epoch day 0 was a Thursday; names index from Sunday.
        -6..=-2 => crate::i18n::weekday_name(((day + 4).rem_euclid(7)) as u32),
        _ => missed_date_label(timestamp),
    }
}

/// The missed row's date, in the native panel's dd/mm/yyyy
/// form (the S10 reference writes "24/10/2026"), computed
/// on the same local day grid the row's other labels use.
/// It rides in the missed subtitle line, never at the
/// title line's right (N26).
fn missed_date_label(timestamp: i64) -> String {
    let (y, m, d) = crate::live::civil_from_days(crate::live::local_day(timestamp));
    format!("{d:02}/{m:02}/{y}")
}

/// The direction glyph a row shows: the missed glyph for a
/// missed call whatever its direction, the made / received
/// glyphs for connected calls.
fn direction_icon(entry: &CallEntry) -> crate::icons::Icon {
    if entry.missed {
        crate::icons::Icon::CallMissed
    } else if entry.direction == CallDirection::Outgoing {
        crate::icons::Icon::CallMade
    } else {
        crate::icons::Icon::CallReceived
    }
}

/// One display row: the newest entry of a run of consecutive
/// entries for the same chat, direction and outcome, plus how
/// many entries the run holds. The reference writes the count
/// after the name ("Name (2)"); the row's status line and date
/// are the newest entry's, the same thing the reference shows.
pub(super) struct CallRow {
    pub(super) entry: CallEntry,
    pub(super) count: usize,
}

/// A connected row's second line, in the reference phone
/// log's shape: the day and the clock time ("Yesterday,
/// 18:47"), with the talk time appended for connected calls
/// that recorded one. A missed row's second line is the red
/// Missed label followed by the date instead (see
/// `draw_call_row`), so this line is only ever built for
/// connected calls.
fn day_time_line(entry: &CallEntry) -> String {
    let mut line =
        format!("{}, {}", relative_day(entry.timestamp), crate::live::fmt_time(entry.timestamp));
    if !entry.missed && entry.duration_secs > 0 {
        line.push_str(&format!(" · {}", format_duration_label(entry.duration_secs)));
    }
    line
}

/// The glyph a row's call-back action carries: the camera for
/// a video entry, the handset for a voice one, so the action
/// restarts the kind of call the entry records.
fn call_back_icon(entry: &CallEntry) -> crate::icons::Icon {
    if entry.kind == CallKind::Video {
        crate::icons::Icon::Video
    } else {
        crate::icons::Icon::Phone
    }
}

/// The one call log row, shared by the desktop panel and the
/// portrait screen so the two layouts can never drift into
/// different paradigms: avatar, name (the grouped count
/// after it), the direction glyph with the day, time and
/// duration in the subtitle line (a missed call instead
/// carries the red Missed label and its date as its subtitle),
/// and the call-back action at the trailing edge. Returns true
/// when the row or its call-back action was clicked; both
/// perform the same call-back. There is deliberately no info
/// action here: the chat the click opens carries the contact
/// info affordance in its header.
pub(super) fn draw_call_row(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    entry: &CallEntry,
    count: usize,
    chat: Option<&Chat>,
    photo: crate::widgets::AvatarPhoto,
    nav_index: usize,
) -> bool {
    // A call row is a shared list row: same slots and the
    // one opaque step wash as every other panel row.
    let row = crate::widgets::list_row_std(ui, t, ("call_row", entry.id), false, Sense::click());
    crate::widgets::list_nav_register_at(ui, &row.response, Some(nav_index));
    let rect = row.rect;
    let painter = ui.painter();
    let avatar_center = row.avatar_center();
    match chat {
        Some(chat) => {
            crate::widgets::paint_chat_avatar_state(
                painter,
                avatar_center,
                crate::chat_list::AVATAR_R,
                chat,
                photo,
            );
        }
        None => {
            crate::widgets::paint_avatar_unnamed_state(
                painter,
                avatar_center,
                crate::chat_list::AVATAR_R,
                false,
                (entry.chat_id % 251) as u8,
                crate::widgets::AvatarPhoto::Loading,
            );
        }
    }
    let text_left = rect.left() + crate::chat_list::TEXT_X;
    let unknown = crate::i18n::t("call.unknown_caller");
    let name = chat.map_or(unknown.as_str(), |c| c.title.as_str());
    // The native row keeps the name in the primary color
    // even for a missed call: the red lives in the Missed
    // label under it, not in the name.
    let name_color = rgb(t.text_primary);
    // The grouped count rides after the name in the secondary
    // color, and its width comes out of the name budget, which
    // ends at the call-back button's zone at the right edge.
    let count_text = if count > 1 { format!(" ({count})") } else { String::new() };
    let count_font = crate::theme::medium(15.0);
    let count_w = if count_text.is_empty() {
        0.0
    } else {
        ui.ctx().fonts_mut(|f| {
            f.layout_no_wrap(count_text.clone(), count_font.clone(), rgb(t.text_secondary)).size().x
        })
    };
    let name_budget = (rect.right() - 52.0 - count_w - text_left).max(0.0);
    let name_text = crate::widgets::ellipsize(ui, name, crate::theme::medium(15.0), name_budget);
    let name_pos = Pos2::new(text_left, rect.top() + crate::chat_list::TITLE_DY);
    let name_w = ui.ctx().fonts_mut(|f| {
        f.layout_no_wrap(name_text.clone(), crate::theme::medium(15.0), name_color).size().x
    });
    painter.text(
        name_pos,
        egui::Align2::LEFT_CENTER,
        name_text,
        crate::theme::medium(15.0),
        name_color,
    );
    if !count_text.is_empty() {
        painter.text(
            Pos2::new(name_pos.x + name_w, name_pos.y),
            egui::Align2::LEFT_CENTER,
            &count_text,
            count_font,
            rgb(t.text_secondary),
        );
    }
    // Subtitle: the direction glyph (danger for missed, the
    // accent for connected), then the day, time and duration
    // for a connected call, or the red Missed label the
    // native panel writes for a missed one.
    let status_y = rect.top() + crate::chat_list::SNIPPET_DY;
    let glyph_color = if entry.missed { rgb(t.danger) } else { rgb(t.accent) };
    crate::icons::draw(
        painter,
        direction_icon(entry),
        Pos2::new(text_left + 7.0, status_y),
        crate::icons::SIZE_ROW,
        glyph_color,
        rgb(t.bg_panel),
    );
    if entry.missed {
        // The missed subtitle carries the label and the
        // date on one line (N26): the red Missed label,
        // then the date in the secondary color, the row
        // family's own separator between them. No date
        // rides at the title line's right, so the right
        // column stays the call-back action alone.
        let missed_label = crate::i18n::t("calls.missed");
        let missed_font = FontId::proportional(12.0);
        let label_pos = Pos2::new(text_left + 18.0, status_y);
        painter.text(
            label_pos,
            egui::Align2::LEFT_CENTER,
            missed_label.clone(),
            missed_font.clone(),
            rgb(t.danger),
        );
        let label_w = ui.ctx().fonts_mut(|f| {
            f.layout_no_wrap(missed_label, missed_font.clone(), rgb(t.danger)).size().x
        });
        let date_budget = (rect.right() - 52.0 - label_pos.x - label_w).max(0.0);
        let date_text = crate::widgets::ellipsize(
            ui,
            &format!(" · {}", missed_date_label(entry.timestamp)),
            missed_font.clone(),
            date_budget,
        );
        painter.text(
            Pos2::new(label_pos.x + label_w, status_y),
            egui::Align2::LEFT_CENTER,
            date_text,
            missed_font,
            rgb(t.text_secondary),
        );
    } else {
        let subtitle_budget = (rect.right() - 52.0 - text_left - 18.0).max(0.0);
        let subtitle = crate::widgets::ellipsize(
            ui,
            &day_time_line(entry),
            FontId::proportional(12.0),
            subtitle_budget,
        );
        painter.text(
            Pos2::new(text_left + 18.0, status_y),
            egui::Align2::LEFT_CENTER,
            subtitle,
            FontId::proportional(12.0),
            rgb(t.text_secondary),
        );
    }
    // Call-back button at the right edge, centered on the row.
    // Its own click zone sits over the row's, and both clicks
    // land on the same action below.
    let back_rect = egui::Rect::from_center_size(
        Pos2::new(rect.right() - 22.0, rect.center().y),
        Vec2::splat(34.0),
    );
    let back_resp =
        ui.interact(back_rect, egui::Id::unique(("call_back", entry.id)), Sense::click());
    if back_resp.hovered() {
        painter.circle_filled(back_rect.center(), 17.0, rgb(t.bg_panel_alt));
    }
    if back_resp.has_focus() {
        painter.circle_stroke(back_rect.center(), 19.0, egui::Stroke::new(1.5, rgb(t.accent)));
    }
    back_resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::t("calls.call_back"))
    });
    crate::icons::draw(
        painter,
        call_back_icon(entry),
        back_rect.center(),
        crate::icons::SIZE_MENU,
        rgb(t.text_secondary),
        rgb(t.bg_panel),
    );
    let back_label = if name.is_empty() {
        crate::i18n::t("calls.call_back")
    } else {
        format!("{}, {}", crate::i18n::t("calls.call_back"), name)
    };
    back_resp
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, back_label.clone()));
    if back_resp.has_focus() {
        painter.circle_stroke(back_rect.center(), 16.25, egui::Stroke::new(1.5_f32, rgb(t.accent)));
    }
    let back_resp = back_resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(crate::i18n::t("calls.call_back"));
    let subtitle_label = if entry.missed {
        format!("{} · {}", crate::i18n::t("calls.missed"), missed_date_label(entry.timestamp))
    } else {
        day_time_line(entry)
    };
    let row_label = format!("{name}{count_text}, {subtitle_label}");
    row.response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, row_label.clone()));
    let row_clicked = row.response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    back_resp.clicked() || row_clicked
}

/// Folds a newest-first entry list into display rows, merging
/// consecutive entries that share chat, kind, direction and
/// outcome: a voice call and a video call are different calls
/// with different call-back actions, so they never fold into
/// one counted row.
/// Entries for the same chat separated by another chat's entry
/// stay separate rows, exactly like the reference log.
fn group_calls(entries: &[&CallEntry]) -> Vec<CallRow> {
    let mut rows: Vec<CallRow> = Vec::with_capacity(entries.len());
    for entry in entries {
        match rows.last_mut() {
            Some(last)
                if last.entry.chat_id == entry.chat_id
                    && last.entry.kind == entry.kind
                    && last.entry.direction == entry.direction
                    && last.entry.missed == entry.missed =>
            {
                last.count += 1;
            }
            _ => rows.push(CallRow { entry: (*entry).clone(), count: 1 }),
        }
    }
    rows
}

/// The entry list both Calls surfaces render: the persisted
/// live history in live mode, the scripted demo log in demo
/// mode. The gate is the same one the rest of the demo fixtures
/// use, and this is the only place the choice is made, so the
/// two sources cannot mix. (A free function over the two lists
/// rather than a method: the panels hold the chosen list across
/// a closure that mutates the neighboring filter state.)
fn call_log_source<'a>(
    live_mode: bool,
    live: &'a [CallEntry],
    demo: &'a [CallEntry],
) -> &'a [CallEntry] {
    if live_mode {
        live
    } else {
        demo
    }
}

/// Whether a chat matches the Calls search: the name,
/// case-insensitively (a leading @ is the username form
/// the hint names, and matches the same name), or the
/// phone number by its digits, so a number typed with
/// spaces, dashes or a leading + still finds the chat
/// whose title or address carries it. The address is
/// the live JID when the caller has one; a saved
/// contact's title is a name, so without the address
/// its number could never match the hint's promise.
pub(super) fn call_search_matches(chat: &Chat, address: Option<&str>, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    let query = query.strip_prefix('@').unwrap_or(&query);
    if query.is_empty() {
        return true;
    }
    if chat.title.to_lowercase().contains(query) {
        return true;
    }
    let digits: String = query.chars().filter(char::is_ascii_digit).collect();
    if digits.len() < 3 {
        return false;
    }
    let carries = |text: &str| {
        text.chars().filter(char::is_ascii_digit).collect::<String>().contains(&digits)
    };
    carries(&chat.title) || address.is_some_and(carries)
}

impl App {
    /// The call log's display rows under the panel's current
    /// filters (Missed, search),
    /// grouped the reference way. Shared by the panel and its
    /// portrait slice so both modes list exactly the same rows.
    fn visible_call_rows(&self, source: &[CallEntry]) -> Vec<CallRow> {
        let query = self.calls.search.trim().to_lowercase();
        // The matching chats resolve once per frame: the old
        // shape scanned the whole roster and lowercased a
        // title again for every log entry, so a long log over
        // a large roster cost entries times chats string work
        // on every painted frame while searching.
        let matching: Option<std::collections::HashSet<u64>> = if query.is_empty() {
            None
        } else {
            Some(
                self.chatlist
                    .chats
                    .iter()
                    .filter(|c| call_search_matches(c, self.live_jid(c.id).as_deref(), &query))
                    .map(|c| c.id)
                    .collect(),
            )
        };
        let visible: Vec<&CallEntry> = core::filter::filter_calls(source, self.calls.missed_only)
            .into_iter()
            .filter(|e| matching.as_ref().is_none_or(|ids| ids.contains(&e.chat_id)))
            .collect();
        group_calls(&visible)
    }
}

/// The All / Missed filter as a chip row, the portrait
/// slice's own: the phone reference carries the strip, the
/// desktop panel does not (see N20). The reference has no
/// segmented track, so the filter takes the app's chip shape
/// and rides the shared chip row, like every chip row. A free
/// function over the filter flag: the panels call it inside
/// closures that already hold other pieces of the app state.
fn calls_filter_chips(ui: &mut egui::Ui, t: core::theme::Tokens, missed_only: &mut bool) {
    crate::widgets::chip_flow_row(ui, |ui| {
        let all = crate::widgets::chip(ui, &crate::i18n::t("calls.all"), !*missed_only, t);
        if all.clicked() {
            *missed_only = false;
        }
        let missed = crate::widgets::chip(ui, &crate::i18n::t("calls.missed"), *missed_only, t);
        if missed.clicked() {
            *missed_only = true;
        }
    });
}

impl App {
    /// Calls a chat back in the kind the picked entry or
    /// action carries: the chat opens, and in live mode the
    /// call starts through the shared start path (the demo has
    /// no call path, so opening the chat is the whole action
    /// there, never a fake call).
    pub(crate) fn call_chat(&mut self, chat_id: u64, kind: CallKind) {
        self.call_chat_kind(chat_id, kind == CallKind::Video);
    }

    /// [`App::call_chat`] with the kind as the backend's video
    /// flag: the new call picker's voice and video actions land
    /// here directly.
    pub(crate) fn call_chat_kind(&mut self, chat_id: u64, video: bool) {
        self.open_call_target(chat_id);
        if self.session.live_mode {
            // A group chat's call is a group call: the call
            // belongs to the group, not to one member.
            let group = self
                .chatlist
                .chats
                .iter()
                .find(|c| c.id == chat_id)
                .is_some_and(|c| c.kind == core::model::ChatKind::Group);
            if group {
                self.start_group_call_kind(video);
            } else {
                self.start_call_kind(video);
            }
        }
    }

    /// Profile photos for the chats the Calls surfaces are
    /// about to paint, keyed by chat id and resolved through
    /// the shared funnel ([`App::chat_avatar_state`]): in a
    /// live session the chat JID's real picture through the
    /// avatar pipeline, in demo mode the bundled portrait for
    /// a DM persona. Resolved up front because the rows paint
    /// inside closures that cannot borrow the app. A chat with
    /// no picture anywhere (or no chat in the roster) is absent
    /// from the map and keeps the painted fallback, exactly as
    /// before. This replaces the demo-only map the panel used
    /// to take its photos from, which is empty in a real live
    /// session by construction, so callers with a real picture
    /// painted as initials discs there. Resolution goes through
    /// the funnel's by-identity entry, once per distinct chat:
    /// the funnel reads nothing beyond id, kind and title, so
    /// no chat (or its message history) is ever cloned here.
    pub(crate) fn call_photos(
        &mut self,
        ctx: &egui::Context,
        chat_ids: &[u64],
    ) -> std::collections::HashMap<u64, crate::widgets::AvatarPhoto> {
        let mut seen = std::collections::HashSet::new();
        let mut identities: Vec<(u64, core::model::ChatKind, String)> = Vec::new();
        for id in chat_ids {
            if !seen.insert(*id) {
                continue;
            }
            if let Some(chat) = self.chatlist.chats.iter().find(|c| c.id == *id) {
                identities.push((chat.id, chat.kind, chat.title.clone()));
            }
        }
        let mut out = std::collections::HashMap::new();
        for (id, kind, title) in &identities {
            out.insert(*id, self.chat_avatar_state_for(ctx, *id, *kind, title));
        }
        out
    }

    /// Draws the Calls panel in place of the chat list and
    /// applies row and header clicks. Entering the panel never
    /// touches the open conversation; a row click calls the
    /// entry's chat back in the entry's kind (opens it, and
    /// starts the call in live mode). The contact's info dock
    /// stays reachable from the opened chat's header, the
    /// surface that owns it, so the row needs no info button.
    /// Portrait mode draws the phone slice instead (see
    /// [`App::draw_calls_panel_portrait`]).
    /// The Calls panel header row: the destination title,
    /// the green new-call circle and the kebab menu (the call
    /// link actions). The kebab carries no New call row: the
    /// green circle beside it is that door already. Reports
    /// (new call, create link, join link).
    fn calls_panel_header_row(ui: &mut egui::Ui, t: core::theme::Tokens) -> (bool, bool, bool) {
        let mut new_call = false;
        let mut kebab_create_link = false;
        let mut kebab_join_link = false;
        ui.horizontal(|ui| {
            crate::widgets::panel_title(ui, t, &crate::i18n::t("nav.calls"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::widgets::green_circle_button(
                    ui,
                    t,
                    "calls_header_new",
                    crate::icons::Icon::AddCall,
                    &crate::i18n::t("calls.new_call"),
                ) {
                    new_call = true;
                }
                ui.add_space(SP_1);
                let kebab = crate::widgets::panel_kebab(
                    ui,
                    t,
                    &crate::i18n::t("conversation.more_options"),
                );
                crate::widgets::stock_menu_popup(
                    &kebab,
                    t,
                    Some(220.0),
                    crate::widgets::StockMenuFrame::Menu,
                    |ui| {
                        // The link rows show in demo mode too:
                        // choosing one there is refused with
                        // the live-mode notice, the same rule
                        // the join path already follows.
                        if crate::widgets::menu_item_icon(
                            ui,
                            t,
                            Some(crate::icons::Icon::Link),
                            &crate::i18n::t("call.create_link"),
                            None,
                        )
                        .clicked()
                        {
                            kebab_create_link = true;
                            ui.close();
                        }
                        if crate::widgets::menu_item_icon(
                            ui,
                            t,
                            Some(crate::icons::Icon::AddCall),
                            &crate::i18n::t("call.join_link"),
                            None,
                        )
                        .clicked()
                        {
                            kebab_join_link = true;
                            ui.close();
                        }
                    },
                );
            });
        });
        (new_call, kebab_create_link, kebab_join_link)
    }

    pub(crate) fn draw_calls_panel(&mut self, root: &mut egui::Ui) {
        if self.shell.portrait {
            self.draw_calls_panel_portrait(root);
            return;
        }
        if favorites_all_open(root.ctx()) {
            self.draw_calls_favorites_page(root);
            return;
        }
        let t = self.tokens();
        // The Favorites section's chats, cloned like the
        // picker's targets because the photo pass below
        // borrows the app mutably. The Missed filter hides
        // the section: it filters the call log, and the
        // section is not part of the log.
        let query = self.calls.search.trim().to_lowercase();
        let favorites: Vec<Chat> = if self.calls.missed_only {
            Vec::new()
        } else {
            favorite_identities(&self.chatlist.chats, &query)
        };
        // Photos resolve only for the painted window (the
        // collapsed favorites plus the Recent rows around
        // the last painted range), never for the whole log:
        // resolving every caller decodes hundreds of
        // pictures on the UI thread and thrashes the avatar
        // texture cache into a per-frame decode storm.
        let source: &[CallEntry] =
            call_log_source(self.session.live_mode, &self.calls.live_entries, &self.calls.entries);
        let rows = self.visible_call_rows(source);
        let window = photo_window_range(root.ctx(), "calls_recent_panel", rows.len());
        let mut photo_ids: Vec<u64> = rows[window].iter().map(|row| row.entry.chat_id).collect();
        photo_ids.extend(favorites.iter().take(FAVORITES_COLLAPSED).map(|c| c.id));
        let source_empty = source.is_empty();
        let photos = self.call_photos(root.ctx(), &photo_ids);
        let nav_inset = self.nav_scroll_inset();
        let mut open: Option<(u64, CallKind)> = None;
        let mut fav_actions = calls_favorites::FavoriteActions::default();
        let mut new_call = false;
        // The panel footer's placement (gap 9): under the
        // content when it fits, bottom-pinned as the fallback.
        let mut content_bottom: Option<f32> = None;
        let mut footer_under_content = false;
        let panel = self
            .list_panel(root)
            .frame(
                egui::Frame::new()
                    .fill(rgb(t.bg_panel))
                    .inner_margin(Margin::symmetric(crate::theme::LIST_PANEL_INSET_X, 8)),
            )
            .show(root, |ui| {
                // Header: the shared panel treatment, the
                // destination title at semibold 22, the kebab,
                // and the full green circle for a new call, the
                // reference panel's construction. The kebab
                // carries the new call door again plus the call
                // link actions in live mode. Navigation between
                // destinations is the rail's job, so no back
                // chevron rides here.
                let (hdr_new, hdr_create, hdr_join) = Self::calls_panel_header_row(ui, t);
                if hdr_new {
                    new_call = true;
                }
                if hdr_create {
                    self.calls.link_create_open = true;
                    self.calls.link_created = None;
                }
                if hdr_join {
                    self.calls.link_join_open = true;
                    self.calls.link_preview = None;
                }
                ui.add_space(SP_2);
                // Search pill, the shared list-panel component:
                // directly under the header, the native panel
                // carries no chip row above it (N20).
                crate::widgets::search_pill(
                    ui,
                    t,
                    egui::Id::unique("calls_search"),
                    &crate::i18n::t("calls.search_hint"),
                    &crate::i18n::t("search.clear"),
                    &mut self.calls.search,
                );
                ui.add_space(SP_2);
                // The content region takes the rest of the
                // panel; there is no footer text under it (the
                // new call button explains itself).
                let width = ui.available_width();
                let content_h = ui.available_height();
                let fav_shown = calls_favorites::calls_panel_nav_begin(
                    ui,
                    favorites.len(),
                    rows.len(),
                    content_h,
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(width, content_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        if source_empty && self.session.live.as_ref().is_some_and(|s| s.syncing) {
                            crate::widgets::loading_rows(ui, t, 6, 64.0, 24.0);
                            content_bottom = Some(ui.cursor().bottom());
                        } else if source_empty {
                            crate::empty_states::calls_empty_state(ui, t);
                            content_bottom = Some(ui.cursor().bottom());
                        } else if rows.is_empty() {
                            crate::empty_states::calls_no_match(ui, t, None);
                            content_bottom = Some(ui.cursor().bottom());
                        } else {
                            if !favorites.is_empty() {
                                let section = draw_favorites_section(ui, t, &favorites, &photos);
                                fav_actions.absorb(section);
                                ui.add_space(SP_3_5);
                            }
                            ui.label(
                                RichText::new(crate::i18n::t("calls.recent"))
                                    .font(crate::theme::semibold(15.0))
                                    .color(rgb(t.text_primary)),
                            );
                            ui.add_space(SP_1);
                            let (clicked, bottom) = draw_recent_rows(
                                ui,
                                t,
                                "calls_recent_panel",
                                &rows,
                                &self.chatlist.chats,
                                &photos,
                                nav_inset,
                                fav_shown,
                            );
                            if clicked.is_some() {
                                open = clicked;
                            }
                            content_bottom = Some(bottom);
                        }
                    },
                );
                crate::widgets::list_nav_end(ui.ctx(), "calls_panel");
                if !self.shell.single_pane {
                    footer_under_content =
                        crate::empty_states::paint_panel_e2ee_footer_under_content(
                            ui,
                            content_bottom,
                            t,
                            &crate::i18n::t("e2ee.calls_prefix"),
                        );
                }
            });
        crate::widgets::soft_right_edge(root, panel.response.rect, t);
        // The encryption note at the foot of the Calls panel,
        // in its calls variant (NUI-9).
        if !self.shell.single_pane && !footer_under_content {
            crate::empty_states::paint_panel_e2ee_footer(
                root,
                panel.response.rect,
                t,
                &crate::i18n::t("e2ee.calls_prefix"),
            );
        }
        if new_call {
            self.calls.picker_search.clear();
            self.calls.picker_open = true;
        }
        if let Some((id, kind)) = open {
            self.call_chat(id, kind);
        }
        if fav_actions.see_all {
            set_favorites_all_open(root.ctx(), true);
        }
        if let Some(id) = fav_actions.open {
            self.open_call_target(id);
        }
        if let Some((id, video)) = fav_actions.call {
            self.call_chat_kind(id, video);
        }
        let ctx = root.ctx().clone();
        self.draw_call_picker(&ctx);
        calls_dial::draw_call_dial(self, &ctx);
    }

    /// The Calls panel's full favorites list, the Favorites
    /// section's "See all" destination: a back button and
    /// the section title over every favorite row, in the
    /// same panel shell and with the same encryption footer
    /// as the panel itself. Row actions are the section's:
    /// the video and phone actions start real calls, the row
    /// opens the chat (and leaves the list, like the Recent
    /// rows leave the log's context by opening theirs).
    fn draw_calls_favorites_page(&mut self, root: &mut egui::Ui) {
        let t = self.tokens();
        let query = self.calls.search.trim().to_lowercase();
        let favorites = favorite_identities(&self.chatlist.chats, &query);
        // Photos resolve only for the painted window, the
        // panel's rule (see draw_calls_panel); the list
        // itself is virtualized the same way Recent is.
        let window = photo_window_range(root.ctx(), "calls_favorites_page", favorites.len());
        let ids: Vec<u64> = favorites[window].iter().map(|c| c.id).collect();
        let photos = self.call_photos(root.ctx(), &ids);
        let nav_inset = self.nav_scroll_inset();
        let mut actions = calls_favorites::FavoriteActions::default();
        let panel = self
            .list_panel(root)
            .frame(
                egui::Frame::new()
                    .fill(rgb(t.bg_panel))
                    .inner_margin(Margin::symmetric(crate::theme::LIST_PANEL_INSET_X, 8)),
            )
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    if crate::widgets::icon_button(
                        ui,
                        t,
                        crate::icons::Icon::ArrowBack,
                        32.0,
                        &crate::i18n::t("calls.favorites"),
                        None,
                    )
                    .clicked()
                    {
                        actions.back = true;
                    }
                    crate::widgets::panel_title(ui, t, &crate::i18n::t("calls.favorites"));
                });
                ui.add_space(SP_2);
                let fav_area = calls_favorites::favorites_page_area(ui, favorites.len(), nav_inset);
                crate::widgets::show_scroll_rows_at_panel_edge(
                    ui,
                    "calls_favorites_page",
                    fav_area,
                    64.0,
                    favorites.len(),
                    |ui, range| {
                        calls_favorites::store_painted_range(
                            ui.ctx(),
                            "calls_favorites_page",
                            &range,
                        );
                        for (idx, chat) in
                            favorites.iter().enumerate().skip(range.start).take(range.len())
                        {
                            actions.absorb(calls_favorites::draw_favorite_row(
                                ui,
                                t,
                                chat,
                                photos.get(&chat.id).copied().unwrap_or_default(),
                                Some(idx),
                            ));
                        }
                    },
                );
                crate::widgets::list_nav_end(ui.ctx(), "calls_favorites_page");
            });
        crate::widgets::soft_right_edge(root, panel.response.rect, t);
        if !self.shell.single_pane {
            crate::empty_states::paint_panel_e2ee_footer(
                root,
                panel.response.rect,
                t,
                &crate::i18n::t("e2ee.calls_prefix"),
            );
        }
        if actions.back {
            set_favorites_all_open(root.ctx(), false);
        }
        if let Some(id) = actions.open {
            set_favorites_all_open(root.ctx(), false);
            self.open_call_target(id);
        }
        if let Some((id, video)) = actions.call {
            self.call_chat_kind(id, video);
        }
    }

    /// The portrait Calls screen, sliced from the owner's
    /// phone reference (the native dialer's call log): a big
    /// title with a search icon at the right; the All / Missed
    /// filter as a subordinate chip row; a bold "Recent"
    /// section header; and rows with the avatar, the name
    /// (the grouped count after it), a direction glyph with
    /// the day and time under it (a red Missed label for a
    /// missed call),
    /// and a call-back icon at the right edge. The new call
    /// action rides the tab's FAB (portrait.rs), the way the
    /// reference carries it, so the header holds no new call
    /// button. The reference's circles row mixes schedule and
    /// keypad actions with the favorites: the schedule and
    /// keypad actions have no counterpart here (the app has
    /// no call scheduling and no dialpad, and a recents row
    /// in their place was an invention), so the screen
    /// carries no circles row; the favorites themselves ride
    /// the shared Favorites section above Recent, the wide
    /// panel's construction, instead of the circles.
    fn draw_calls_panel_portrait(&mut self, root: &mut egui::Ui) {
        if favorites_all_open(root.ctx()) {
            self.draw_calls_favorites_page(root);
            return;
        }
        let t = self.tokens();
        // The Favorites section's chats, the wide panel's
        // construction: the Missed filter hides the section
        // (it filters the call log, and the section is not
        // part of the log), and the panel search narrows it
        // like it narrows the log.
        let query = self.calls.search.trim().to_lowercase();
        let favorites: Vec<Chat> = if self.calls.missed_only {
            Vec::new()
        } else {
            favorite_identities(&self.chatlist.chats, &query)
        };
        // Photos resolve only for the painted window, the
        // wide panel's rule (see draw_calls_panel).
        let source: &[CallEntry] =
            call_log_source(self.session.live_mode, &self.calls.live_entries, &self.calls.entries);
        let rows = self.visible_call_rows(source);
        let window = photo_window_range(root.ctx(), "calls_recent_page", rows.len());
        let mut photo_ids: Vec<u64> = rows[window].iter().map(|row| row.entry.chat_id).collect();
        photo_ids.extend(favorites.iter().take(FAVORITES_COLLAPSED).map(|c| c.id));
        let source_empty = source.is_empty();
        let photos = self.call_photos(root.ctx(), &photo_ids);
        let nav_inset = self.nav_scroll_inset();
        let mut open: Option<(u64, CallKind)> = None;
        let mut fav_actions = calls_favorites::FavoriteActions::default();
        let mut new_call = false;
        let panel = self
            .list_panel(root)
            .frame(egui::Frame::new().fill(rgb(t.bg_panel)).inner_margin(Margin::symmetric(16, 10)))
            .show(root, |ui| {
                // Header: the big title, and at the right edge
                // the New call primary button and a search icon
                // (the reference pattern). The search field
                // unfolds under the header while open; the panel's
                // other modes keep their always-open pill. The New
                // call button is the picker's only portrait trigger.
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(crate::i18n::t("nav.calls"))
                            .font(crate::theme::semibold(19.0))
                            .color(rgb(t.text_primary)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::widgets::button(
                            ui,
                            t,
                            &crate::i18n::t("calls.new_call"),
                            crate::widgets::Btn::Primary,
                        )
                        .clicked()
                        {
                            new_call = true;
                        }
                        if crate::widgets::icon_button(
                            ui,
                            t,
                            crate::icons::Icon::Search,
                            32.0,
                            &crate::i18n::t("calls.search_hint"),
                            None,
                        )
                        .clicked()
                        {
                            self.calls.search_open = !self.calls.search_open;
                        }
                    });
                });
                if self.calls.search_open {
                    ui.add_space(SP_2);
                    crate::widgets::search_pill(
                        ui,
                        t,
                        egui::Id::unique("calls_search"),
                        &crate::i18n::t("calls.search_hint"),
                        &crate::i18n::t("search.clear"),
                        &mut self.calls.search,
                    );
                }
                ui.add_space(SP_2_5);
                // The All / Missed filter as a chip row, the
                // phone reference's own strip.
                calls_filter_chips(ui, t, &mut self.calls.missed_only);
                ui.add_space(SP_3_5);
                let fav_shown = calls_favorites::calls_panel_nav_begin(
                    ui,
                    favorites.len(),
                    rows.len(),
                    ui.available_height(),
                );
                // The Favorites section above Recent, the
                // same shared section the wide panel draws:
                // the portrait reference carries the
                // favorites at the top of the page, and the
                // section is built from the roster, never
                // from the log, so it rides above Recent's
                // empty states instead of inside them: an
                // empty log, or a search that matches no log
                // row, hides Recent, never the favorites.
                if !favorites.is_empty() {
                    let section = draw_favorites_section(ui, t, &favorites, &photos);
                    fav_actions.absorb(section);
                    ui.add_space(SP_3_5);
                }
                if source_empty && self.session.live.as_ref().is_some_and(|s| s.syncing) {
                    crate::widgets::loading_rows(ui, t, 6, 64.0, 24.0);
                } else if source_empty {
                    crate::empty_states::calls_empty_state(ui, t);
                } else if rows.is_empty() {
                    crate::empty_states::calls_no_match(ui, t, Some(nav_inset));
                } else {
                    // The section header, bold like the
                    // reference's "Terbaru".
                    ui.label(
                        RichText::new(crate::i18n::t("calls.recent"))
                            .font(crate::theme::semibold(15.0))
                            .color(rgb(t.text_primary)),
                    );
                    ui.add_space(SP_1);
                    let (clicked, _) = draw_recent_rows(
                        ui,
                        t,
                        "calls_recent_page",
                        &rows,
                        &self.chatlist.chats,
                        &photos,
                        nav_inset,
                        fav_shown,
                    );
                    if clicked.is_some() {
                        open = clicked;
                    }
                }
                crate::widgets::list_nav_end(ui.ctx(), "calls_panel");
            });
        crate::widgets::soft_right_edge(root, panel.response.rect, t);
        if new_call {
            self.calls.picker_search.clear();
            self.calls.picker_open = true;
        }
        if let Some((id, kind)) = open {
            self.call_chat(id, kind);
        }
        if fav_actions.see_all {
            set_favorites_all_open(root.ctx(), true);
        }
        if let Some(id) = fav_actions.open {
            self.open_call_target(id);
        }
        if let Some((id, video)) = fav_actions.call {
            self.call_chat_kind(id, video);
        }
        let ctx = root.ctx().clone();
        self.draw_call_picker(&ctx);
        calls_dial::draw_call_dial(self, &ctx);
    }

    /// Resolves a looked-up person to the roster chat that
    /// stands for them: the chat the roster already holds
    /// under either of the person's address forms when there
    /// is one (its known title stands; the lookup never
    /// renames a chat the session already knows), otherwise
    /// the resolved chat entered through the normal upsert
    /// path. Returns the chat's id. Shared by the new-chat
    /// dialog's resolution and the dial sheet's.
    pub(crate) fn resolve_contact_chat(
        &mut self,
        chat: &backend::LiveChat,
        alt_jid: Option<&str>,
    ) -> u64 {
        let known = |jid: &str| {
            let id = crate::live::jid_id(jid);
            self.session.live.as_ref().is_some_and(|s| s.jids.contains_key(&id)).then_some(id)
        };
        let existing = known(&chat.jid).or_else(|| alt_jid.and_then(known));
        match existing {
            Some(id) => id,
            None => {
                let id = crate::live::jid_id(&chat.jid);
                self.apply_chat_upsert(chat);
                id
            }
        }
    }

    /// The dial sheet's lookup answered that the number is
    /// not on WhatsApp: the sheet shows the answer inline.
    pub(crate) fn apply_call_dial_not_found(&mut self, phone: String) {
        self.calls.dial.checking = None;
        self.calls.dial.not_found = Some(phone);
        self.calls.dial.error = None;
    }

    /// The dial sheet's lookup failed: the sheet shows the
    /// reason inline, never as a not-on-WhatsApp answer.
    pub(crate) fn apply_call_dial_failed(&mut self, message: String) {
        self.calls.dial.checking = None;
        self.calls.dial.error = Some(message);
    }

    /// Starts the dial sheet's lookup for the number as
    /// typed: the same LookupContact check the new-chat
    /// dialpad runs (design standard section 23). The sheet
    /// tracks the in-flight input so a late outcome for a
    /// replaced input is ignored by the event handlers.
    pub(crate) fn start_call_dial_lookup(&mut self) {
        let phone = self.calls.dial.number.trim().to_owned();
        if !crate::live::dialpad_can_submit(&phone) || self.calls.dial.checking.is_some() {
            return;
        }
        self.calls.dial.not_found = None;
        self.calls.dial.error = None;
        if self
            .send_backend_outcome(backend::BackendCommand::LookupContact { phone: phone.clone() })
        {
            self.calls.dial.checking = Some(phone);
        }
    }

    /// The dial sheet's lookup resolved to a person: the
    /// sheet closes and a voice call starts against the
    /// resolved chat through the picker's shared start path
    /// (which opens the chat first, like a picker choice).
    pub(crate) fn apply_call_dial_resolved(
        &mut self,
        chat: backend::LiveChat,
        alt_jid: Option<String>,
    ) {
        self.calls.dial.checking = None;
        self.calls.dial.not_found = None;
        self.calls.dial.error = None;
        let target = self.resolve_contact_chat(&chat, alt_jid.as_deref());
        self.calls.dial.open = false;
        self.call_chat_kind(target, false);
    }

    /// Closes the dial sheet and abandons its lookup claim:
    /// the outcome events key off the tracked input, which
    /// this clears, so a late answer changes nothing.
    fn close_call_dial(&mut self) {
        self.calls.dial.open = false;
        self.calls.dial.checking = None;
        self.calls.dial.not_found = None;
        self.calls.dial.error = None;
    }

    /// The new call contact picker: a centered dialog listing
    /// the DM and group chats with a search field. Every row
    /// carries trailing voice and video actions that start
    /// that kind of call through the shared start path; the
    /// row body itself only selects the row, a persistent
    /// highlight, and Enter on a selected row dials voice. A
    /// group target starts a group call through the same
    /// path. No Cancel row: the dialog's X and Escape close
    /// it. Works in both modes because it lists chats, not
    /// call history.
    fn draw_call_picker(&mut self, ctx: &egui::Context) {
        let t = self.shell.tokens;
        if !self.calls.picker_open {
            return;
        }
        // The chats themselves, not just titles: the rows
        // paint the same avatars the call list paints.
        let targets = picker_targets(&self.chatlist.chats, &self.calls.picker_search);
        let no_targets = targets.is_empty();
        let window = photo_window_range(ctx, "calls_picker", targets.len());
        let target_ids: Vec<u64> = targets[window].iter().map(|c| c.id).collect();
        let photos = self.call_photos(ctx, &target_ids);
        let mut chosen: Option<(u64, bool)> = None;
        let mut close = false;
        close |= crate::widgets::dialog_dismissed(ctx, "call_picker", t);
        // Enter dials voice on the selected row: the picker
        // has no other Enter consumer.
        if !close && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            if let Some(id) = self.calls.picker_selected {
                chosen = Some((id, false));
            }
        }
        egui::Window::new(crate::i18n::t("calls.new_call"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(
                crate::widgets::dialog_content_width(ctx) + 48.0,
                crate::widgets::dialog_height_for(ctx.content_rect().height(), 428.0),
            ))
            .frame(crate::widgets::dialog_frame(t))
            .show(ctx, |ui| {
                ui.set_width(crate::widgets::dialog_content_width(ctx));
                // Title row: the dialog title step, shared
                // icon close at the right edge.
                ui.horizontal(|ui| {
                    crate::widgets::dialog_title(ui, &crate::i18n::t("calls.new_call"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::widgets::icon_button(
                            ui,
                            t,
                            crate::icons::Icon::X,
                            28.0,
                            &crate::i18n::t("common.close"),
                            None,
                        )
                        .clicked()
                        {
                            close = true;
                        }
                    });
                });
                ui.add_space(SP_1_5);
                crate::widgets::text_field(
                    ui,
                    t,
                    &mut self.calls.picker_search,
                    &crate::i18n::t("calls.search_hint"),
                    crate::widgets::dialog_content_width(ctx) - 24.0,
                );
                ui.add_space(SP_1_5);
                if no_targets {
                    crate::empty_states::inline(
                        ui,
                        t,
                        crate::empty_states::Pictogram::Call,
                        &crate::i18n::t("calls.picker_empty"),
                    );
                } else {
                    crate::widgets::show_scroll_rows(
                        ui,
                        "calls_picker",
                        egui::ScrollArea::vertical().max_height(320.0).auto_shrink([false, true]),
                        44.0,
                        targets.len(),
                        |ui, range| {
                            calls_favorites::store_painted_range(ui.ctx(), "calls_picker", &range);
                            for chat in &targets[range] {
                                // One row per contact: avatar,
                                // name, and the trailing voice
                                // and video actions from
                                // `picker_call_actions`. A
                                // selected row keeps its fill
                                // at rest; a hovered row fills
                                // only while the pointer is
                                // over it.
                                let selected = self.calls.picker_selected == Some(chat.id);
                                let (rect, resp) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 44.0),
                                    Sense::click(),
                                );
                                let painter = ui.painter();
                                if selected {
                                    painter.rect_filled(
                                        rect,
                                        CornerRadius::same(t.radius.micro),
                                        crate::theme::glass_wash(t, t.accent, 36),
                                    );
                                } else if resp.hovered() {
                                    painter.rect_filled(
                                        rect,
                                        CornerRadius::same(t.radius.micro),
                                        rgb(t.bg_panel_alt),
                                    );
                                }
                                let avatar_center = Pos2::new(rect.left() + 20.0, rect.center().y);
                                crate::widgets::paint_chat_avatar_state(
                                    painter,
                                    avatar_center,
                                    13.0,
                                    chat,
                                    photos.get(&chat.id).copied().unwrap_or_default(),
                                );
                                let name_budget =
                                    (rect.right() - 76.0 - (rect.left() + 44.0)).max(0.0);
                                let name_text = crate::widgets::ellipsize(
                                    ui,
                                    &chat.title,
                                    crate::theme::medium(12.0),
                                    name_budget,
                                );
                                painter.text(
                                    Pos2::new(rect.left() + 44.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    name_text,
                                    crate::theme::medium(12.0),
                                    rgb(t.text_primary),
                                );
                                let action_chosen = picker_row_actions(
                                    ui,
                                    t,
                                    chat.id,
                                    rect,
                                    self.session.live_mode,
                                );
                                if let Some(video) = action_chosen {
                                    chosen = Some((chat.id, video));
                                } else if resp
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    // The row body selects
                                    // only: the discs dial.
                                    self.calls.picker_selected = Some(chat.id);
                                }
                            }
                        },
                    );
                }
            });
        if let Some((id, video)) = chosen {
            self.call_chat_kind(id, video);
            close = true;
        }
        if close {
            self.calls.picker_open = false;
            self.calls.picker_selected = None;
        }
    }

    /// Opens a call entry's chat in the right pane, with the
    /// same care a chat-list click takes in demo mode (working
    /// copy written back before the switch). The Calls panel
    /// itself stays.
    fn open_call_target(&mut self, id: u64) {
        if id == self.chatlist.selected_chat {
            // Already selected is not already presented: in
            // single-pane the conversation pane appears only when
            // a selection path opens it.
            self.shell.conversation_open = true;
            return;
        }
        if !self.session.live_mode {
            let previous = self.chatlist.selected_chat;
            self.write_back_conversation(previous);
        }
        self.panels.open_community = None;
        self.panels.community_home_from_overview = false;
        self.panels.community_origin = None;
        self.select_chat_now(id);
    }
}

impl App {
    /// The call-link dialogs: create (pick a kind and whether
    /// joining needs approval, get the URL, copy it or send it
    /// to a chat) and join (paste a link, it resolves in place
    /// to the join preview, then the Share and Join call
    /// actions). Both talk to the backend through the link
    /// commands; a create failure lands as the typed
    /// CallLinkFailed notice, a join resolution failure as the
    /// join dialog's inline error.
    pub(crate) fn draw_link_dialogs(&mut self, ctx: &egui::Context) {
        if self.calls.link_create_open {
            self.draw_link_create_dialog(ctx);
        }
        if self.calls.link_join_open {
            self.draw_link_join_dialog(ctx);
        }
        if self.calls.link_send_open {
            calls_link_send::draw_link_send_picker(self, ctx);
        }
    }

    /// Sends the call-link creation command. The busy flag
    /// arms only when the command actually left: it clears
    /// solely in the CallLinkCreated and CallLinkFailed
    /// event arms, which a command that never left cannot
    /// produce. Demo mode refuses with the live-mode
    /// notice, the same rule the join path follows.
    pub(crate) fn start_call_link_create(&mut self) {
        if !self.session.live_mode {
            self.shell.notice =
                Some(crate::state::Notice::info(crate::i18n::t("call.live_mode_only")));
            return;
        }
        let video = self.calls.link_create_video;
        if self.send_backend_outcome(backend::BackendCommand::CreateCallLink { video }) {
            self.calls.link_busy = true;
        }
    }

    /// Sends the call-link resolution command, under the same
    /// arm-on-dispatch rule as the creation. The resolution
    /// is the join dialog's only path to its preview: pasting
    /// a link or pressing Enter in the field lands here, and
    /// its answer (preview or failure) lands back in the
    /// dialog, as the preview state or as the inline error.
    pub(crate) fn start_call_link_preview(&mut self) {
        if !self.session.live_mode {
            self.shell.notice =
                Some(crate::state::Notice::info(crate::i18n::t("call.live_mode_only")));
            return;
        }
        let link = self.calls.link_input.trim().to_owned();
        if link.is_empty() {
            self.calls.link_error = Some(crate::i18n::t("call.link_error_empty"));
            return;
        }
        self.calls.link_preview = None;
        self.calls.link_error = None;
        self.calls.link_attempt = link.clone();
        if self.send_backend_outcome(backend::BackendCommand::PreviewCallLink { link }) {
            self.calls.link_busy = true;
        } else {
            self.calls.link_error = Some(crate::i18n::t("call.link_error_failed"));
        }
    }

    /// The Create call link dialog's title row: the dialog
    /// title step, shared icon close at the right edge.
    /// Returns true when the close button clicked.
    fn link_create_title_row(ui: &mut egui::Ui, t: core::theme::Tokens) -> bool {
        let mut close = false;
        ui.horizontal(|ui| {
            crate::widgets::dialog_title(ui, &crate::i18n::t("call.create_link"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::widgets::icon_button(
                    ui,
                    t,
                    crate::icons::Icon::X,
                    28.0,
                    &crate::i18n::t("common.close"),
                    None,
                )
                .clicked()
                {
                    close = true;
                }
            });
        });
        close
    }

    fn draw_link_create_dialog(&mut self, ctx: &egui::Context) {
        let t = self.shell.tokens;
        let mut close = false;
        let mut create = false;
        let mut copy: Option<String> = None;
        let mut send = false;
        close |= crate::widgets::dialog_dismissed(ctx, "call_link_create", t);
        egui::Window::new(crate::i18n::t("call.create_link"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(crate::widgets::dialog_frame(t))
            .show(ctx, |ui| {
                ui.set_width(crate::widgets::dialog_content_width(ctx));
                if Self::link_create_title_row(ui, t) {
                    close = true;
                }
                ui.add_space(SP_2);
                match self.calls.link_created.clone() {
                    Some((url, video)) => {
                        ui.label(
                            RichText::new(crate::i18n::t(if video {
                                "call.link_kind_video"
                            } else {
                                "call.link_kind_audio"
                            }))
                            .size(12.0)
                            .color(rgb(t.text_secondary)),
                        );
                        ui.add_space(SP_2);
                        ui.label(RichText::new(&url).size(15.0).color(rgb(t.text_primary)));
                        ui.add_space(SP_2);
                        ui.label(
                            RichText::new(crate::i18n::t("call.link_created_note"))
                                .size(12.0)
                                .color(rgb(t.text_secondary)),
                        );
                        ui.add_space(SP_6);
                        ui.horizontal(|ui| {
                            if crate::widgets::button(
                                ui,
                                t,
                                &crate::i18n::t("call.copy_link"),
                                crate::widgets::Btn::Quiet,
                            )
                            .clicked()
                            {
                                copy = Some(url.clone());
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if crate::widgets::button(
                                        ui,
                                        t,
                                        &crate::i18n::t("call.send_link_via_whatsapp"),
                                        crate::widgets::Btn::Primary,
                                    )
                                    .clicked()
                                    {
                                        send = true;
                                    }
                                },
                            );
                        });
                    }
                    None => {
                        // The link kind is the shared radio row,
                        // the same control the settings pages use,
                        // not the stock egui radio: one feedback
                        // family for one kind of choice.
                        if crate::widgets::radio_row(
                            ui,
                            t,
                            self.calls.link_create_video,
                            None,
                            &crate::i18n::t("call.link_kind_video"),
                            "",
                        ) {
                            self.calls.link_create_video = true;
                        }
                        if crate::widgets::radio_row(
                            ui,
                            t,
                            !self.calls.link_create_video,
                            None,
                            &crate::i18n::t("call.link_kind_audio"),
                            "",
                        ) {
                            self.calls.link_create_video = false;
                        }
                        ui.add_space(SP_SECTION);
                        link_create_approval_row(ui, t, &mut self.calls.link_create_approval);
                        ui.add_space(SP_SECTION);
                        if crate::widgets::button(
                            ui,
                            t,
                            &crate::i18n::t("call.create_link"),
                            crate::widgets::Btn::Primary,
                        )
                        .clicked()
                            && !self.calls.link_busy
                        {
                            create = true;
                        }
                    }
                }
            });
        if create {
            self.start_call_link_create();
        }
        if let Some(url) = copy {
            ctx.copy_text(url);
        }
        if send {
            // The send picker takes over from here; the
            // created link stays remembered, so closing the
            // picker without sending returns to it.
            if let Some((url, _video)) = self.calls.link_created.clone() {
                self.calls.link_send_url = url;
                self.calls.link_send_open = true;
                self.calls.link_create_open = false;
            }
        }
        if close {
            self.calls.link_create_open = false;
            self.calls.link_created = None;
            self.calls.link_create_approval = false;
        }
    }

    fn draw_link_join_dialog(&mut self, ctx: &egui::Context) {
        calls_link_join::draw_link_join_dialog(self, ctx);
    }
}
/// The picker targets: the DM and group chats, narrowed
/// by the search query (name or number digits, the
/// panel search's own rule). The
/// new-call picker and the Send link picker share this
/// list, so they agree on who can be called or sent to.
fn picker_targets(chats: &[Chat], query: &str) -> Vec<Chat> {
    let query = query.trim().to_lowercase();
    chats
        .iter()
        .filter(|c| c.kind == ChatKind::Dm || c.kind == ChatKind::Group)
        .filter(|c| call_search_matches(c, None, &query))
        .map(Chat::identity_clone)
        .collect()
}

/// The create-link approval row: the label and the
/// switch the waiting room uses, here at creation time.
/// The choice cannot change server state yet (the backend
/// exposes approval only through the live call handle), so
/// it is remembered with the created link and applied when
/// this device joins it.
fn link_create_approval_row(ui: &mut egui::Ui, t: core::theme::Tokens, approval: &mut bool) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(crate::i18n::t("call.require_approval"))
                .size(12.0)
                .color(rgb(t.text_primary)),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            crate::widgets::switch(ui, approval, t, &crate::i18n::t("call.require_approval"));
        });
    });
}

#[cfg(test)]
#[path = "calls_tests.rs"]
mod tests;

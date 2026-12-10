//! Polls: voting on a poll, sending a poll draft, and the poll builder popup.

use super::*;

impl App {
    /// Casts or changes my vote on a poll message (demo + live).
    pub(crate) fn vote_poll(&mut self, msg_id: u64, idx: usize) {
        // Channel polls vote through the channel contract:
        // the ballot is the set of option names, keyed by the
        // update's server ID, with its own settle/rollback
        // pair.
        if self.session.live_mode {
            if let Some(jid) = self.live_jid(self.chatlist.selected_chat) {
                if jid.ends_with("@newsletter") {
                    self.vote_channel_poll(msg_id, idx);
                    return;
                }
            }
        }
        let chat_id = self.chatlist.selected_chat;
        // My selection before this vote, captured before any
        // apply moves it: a PollVoteFailed re-applies it as my
        // ballot and the tally recomputes back.
        let previous_votes =
            self.conversation.conversation.iter().find(|m| m.id == msg_id).and_then(|m| {
                match &m.kind {
                    MessageKind::Poll { my_votes, .. } => Some(my_votes.clone()),
                    _ => None,
                }
            });
        // The post-vote state, computed before anything is
        // applied: in live mode the dispatch goes first, and a
        // command that never left applies nothing, locally or
        // durably.
        let computed =
            self.conversation.conversation.iter().find(|m| m.id == msg_id).and_then(|m| {
                match &m.kind {
                    MessageKind::Poll { options, my_votes, multiple, .. } => {
                        Some(core::rich::apply_vote(options, my_votes, *multiple, idx))
                    }
                    _ => None,
                }
            });
        if self.session.live_mode {
            if let (Some(jid), Some(proto)) = (
                self.session.live.as_ref().and_then(|s| s.jids.get(&chat_id).cloned()),
                self.session.protocol_ids.get(&msg_id).cloned(),
            ) {
                let Some((new_opts, new_mine)) = computed else {
                    return;
                };
                if !self.send_backend_outcome(BackendCommand::VotePoll {
                    chat_jid: jid.clone(),
                    message_id: proto.clone(),
                    options: new_mine.clone(),
                }) {
                    return;
                }
                if let Some(msg) =
                    self.conversation.conversation.iter_mut().find(|m| m.id == msg_id)
                {
                    if let MessageKind::Poll { options, my_votes, .. } = &mut msg.kind {
                        *options = new_opts;
                        *my_votes = new_mine.clone();
                    }
                }
                if let Some(previous) = previous_votes {
                    self.conversation.pending_poll_votes.entry(msg_id).or_insert(previous);
                }
                // My vote is durable at once, in the mirror and
                // the archive, not only when the server echoes it
                // back; the echo, when it arrives, re-applies the
                // identical selection and changes nothing.
                self.apply_poll_vote(&jid, &proto, "", true, &new_mine);
                return;
            }
        }
        if let Some((new_opts, new_mine)) = computed {
            if let Some(msg) = self.conversation.conversation.iter_mut().find(|m| m.id == msg_id) {
                if let MessageKind::Poll { options, my_votes, .. } = &mut msg.kind {
                    *options = new_opts;
                    *my_votes = new_mine;
                }
            }
        }
        // Mirror into the stored chat (demo) so the vote survives a
        // chat switch.
        if !self.session.live_mode {
            if let Some(chat) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
                if let Some(msg) = chat.messages.iter_mut().find(|m| m.id == msg_id) {
                    if let MessageKind::Poll { options, multiple, my_votes, .. } = &mut msg.kind {
                        let (opts, mine) =
                            core::rich::apply_vote(options, my_votes, *multiple, idx);
                        *options = opts;
                        *my_votes = mine;
                    }
                }
            }
        }
    }

    /// Casts or changes my vote on a channel poll: the same
    /// optimistic apply as a chat poll, then the channel
    /// command with the selected option names. Without the
    /// update's server ID the vote cannot be keyed, so the
    /// newest page is fetched and the user asked to tap
    /// again once it lands, instead of a vote that would
    /// silently go nowhere.
    pub(crate) fn vote_channel_poll(&mut self, msg_id: u64, idx: usize) {
        let chat_id = self.chatlist.selected_chat;
        let Some(jid) = self.live_jid(chat_id) else {
            return;
        };
        let server_id = self.session.live.as_ref().and_then(|s| {
            s.server_ids
                .iter()
                .find(|((cid, _), mid)| *cid == chat_id && **mid == msg_id)
                .map(|((_, sid), _)| *sid)
        });
        let Some(server_id) = server_id else {
            self.fetch_channel_page(&jid, None);
            self.shell.notice = Some(Notice::info(crate::i18n::t("poll.channel_loading")));
            return;
        };
        let previous_votes =
            self.conversation.conversation.iter().find(|m| m.id == msg_id).and_then(|m| {
                match &m.kind {
                    MessageKind::Poll { my_votes, .. } => Some(my_votes.clone()),
                    _ => None,
                }
            });
        let Some(previous) = previous_votes else {
            return;
        };
        // The post-vote state and the ballot names, computed
        // before anything is applied: the dispatch goes
        // first, and a command that never left applies
        // nothing, locally or in the mirror.
        let computed =
            self.conversation.conversation.iter().find(|m| m.id == msg_id).and_then(|m| {
                match &m.kind {
                    MessageKind::Poll { options, my_votes, multiple, .. } => {
                        Some(core::rich::apply_vote(options, my_votes, *multiple, idx))
                    }
                    _ => None,
                }
            });
        let Some((new_opts, new_mine)) = computed else {
            return;
        };
        let option_names: Vec<String> = new_mine
            .iter()
            .filter_map(|i| new_opts.get(*i))
            .map(|(name, _)| name.clone())
            .collect();
        if !self.send_backend_outcome(BackendCommand::VoteChannelPoll {
            jid,
            server_id,
            options: option_names,
        }) {
            return;
        }
        if let Some(msg) = self.conversation.conversation.iter_mut().find(|m| m.id == msg_id) {
            if let MessageKind::Poll { options, my_votes, .. } = &mut msg.kind {
                *options = new_opts;
                *my_votes = new_mine;
            }
        }
        // Mirror the optimistic vote into the session store,
        // the conversation's source on the next sync.
        if let Some(session) = &mut self.session.live {
            session.pending_channel_votes.entry(msg_id).or_insert(previous);
            if let Some(msgs) = session.messages.get_mut(&chat_id) {
                if let Some((_, msg)) = msgs.iter_mut().find(|(_, m)| m.id == msg_id) {
                    if let MessageKind::Poll { options, multiple, my_votes, .. } = &mut msg.kind {
                        let (opts, mine) =
                            core::rich::apply_vote(options, my_votes, *multiple, idx);
                        *options = opts;
                        *my_votes = mine;
                    }
                }
            }
        }
    }

    /// Sends a poll built in the composer builder.
    pub(crate) fn send_poll_draft(&mut self) {
        let Some(draft) = self.conversation.composer.poll_draft.take() else {
            return;
        };
        // Blank draft rows are dropped; the kept options
        // keep their draft order.
        let options: Vec<(String, u32)> = draft
            .options
            .iter()
            .map(|o| o.trim().to_owned())
            .filter(|o| !o.is_empty())
            .map(|o| (o, 0))
            .collect();
        if draft.question.trim().is_empty() || options.len() < 2 {
            self.shell.notice =
                Some(Notice::info(crate::i18n::t("poll.error_needs_question_and_options")));
            self.conversation.composer.poll_draft = Some(draft);
            return;
        }
        let multiple = draft.multiple;
        if self.session.live_mode {
            // One builder, two send contracts: a channel draft
            // posts through CreateChannelPoll (the poll lands
            // from the backend's history, its failure a
            // banner); a chat draft through CreatePoll.
            let chat_id = draft.channel.unwrap_or(self.chatlist.selected_chat);
            if let Some(jid) =
                self.session.live.as_ref().and_then(|s| s.jids.get(&chat_id).cloned())
            {
                let command = if draft.channel.is_some() {
                    BackendCommand::CreateChannelPoll {
                        jid,
                        question: draft.question.trim().to_owned(),
                        options: options.iter().map(|(o, _)| o.clone()).collect(),
                        multiple,
                    }
                } else {
                    BackendCommand::CreatePoll {
                        chat_jid: jid,
                        question: draft.question.trim().to_owned(),
                        options: options.iter().map(|(o, _)| o.clone()).collect(),
                        multiple,
                        correct: None,
                    }
                };
                let sent = self.send_backend_outcome(command);
                if !sent {
                    // The dispatch itself failed: no
                    // upsert or failure event can ever arrive,
                    // so the Busy notice would stand forever and
                    // the creation would vanish with the draft.
                    // The outcome path already set the error
                    // notice; give the draft back instead.
                    self.conversation.composer.poll_draft = Some(draft);
                    return;
                }
                // Busy while the create is in flight;
                // the poll's own upsert (or the failure event)
                // replaces it.
                self.shell.notice = Some(Notice::busy(crate::i18n::t("notice.creating_poll")));
            }
            return;
        }
        // Demo: local poll message, fully votable.
        self.conversation.sent_counter += 1;
        let msg = Message {
            kind: MessageKind::Poll {
                question: draft.question.trim().to_owned(),
                options,
                multiple,
                correct: None,
                my_votes: Vec::new(),
            },
            ..Message::mine(900 + self.conversation.sent_counter, String::new(), "19:36")
        };
        let chat_id = draft.channel.unwrap_or(self.chatlist.selected_chat);
        if chat_id == self.chatlist.selected_chat {
            self.conversation.conversation.push(msg.clone());
        }
        if let Some(chat) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
            chat.messages.push(msg);
        }
    }

    pub(crate) fn draw_poll_builder(&mut self, ctx: &egui::Context) {
        let t = self.shell.tokens;
        // Snapshot the draft while the builder is open: the exit
        // animation keeps drawing it for a few frames after the
        // draft itself has been sent or discarded.
        if let Some(draft) = &self.conversation.composer.poll_draft {
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("poll_snap"), draft.clone()));
        }
        let Some(menu_p) = crate::anim::popup_phase(
            ctx,
            "poll_builder",
            self.conversation.composer.poll_draft.is_some(),
        ) else {
            return;
        };
        let exiting = self.conversation.composer.poll_draft.is_none();
        let mut exit_draft = if exiting {
            ctx.data(|d| d.get_temp::<crate::state::PollDraft>(egui::Id::unique("poll_snap")))
        } else {
            None
        };
        let mut send = false;
        let mut cancel = false;
        if !exiting && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        }
        if crate::widgets::dialog_backdrop(ctx, "poll_builder", t, menu_p) && !exiting {
            cancel = true;
        }
        egui::Area::new(egui::Id::unique("poll_builder"))
            .pivot(Align2::CENTER_CENTER)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                if menu_p < 0.999 {
                    ui.set_opacity(menu_p);
                }
                show_popup(self.dialog_frame(), self.shell.tokens, ui, |ui| {
                    ui.set_width(crate::widgets::dialog_content_width(ctx));
                    // Native anatomy: title with a close X, no
                    // Cancel text button; sending is the round
                    // accent disc at the bottom right.
                    ui.horizontal(|ui| {
                        crate::widgets::dialog_title(ui, &crate::i18n::t("poll.create_title"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::widgets::icon_button(
                                ui,
                                t,
                                crate::icons::Icon::X,
                                26.0,
                                &crate::i18n::t("common.close"),
                                None,
                            )
                            .clicked()
                            {
                                cancel = true;
                            }
                        });
                    });
                    ui.add_space(SP_2);
                    let draft = if exiting {
                        exit_draft.as_mut()
                    } else {
                        self.conversation.composer.poll_draft.as_mut()
                    };
                    let valid =
                        draft.as_ref().is_some_and(|d| poll_draft_valid(&d.question, &d.options));
                    if let Some(draft) = draft {
                        poll_builder_fields(ui, t, draft);
                    }
                    ui.add_space(SP_2);
                    if poll_send_disc(ui, t, valid) {
                        send = true;
                    }
                });
            });
        crate::anim::popup_transform(
            ctx,
            egui::Id::unique("poll_builder"),
            ctx.content_rect().center(),
            menu_p,
        );
        if exiting {
            // The exit run only replays the last frame of the
            // form; its buttons and fields edit the snapshot.
        } else if send {
            self.send_poll_draft();
        } else if cancel {
            self.conversation.composer.poll_draft = None;
        }
    }
}

/// The round accent send disc at the builder's bottom
/// right, muted until the draft can send. True on a click
/// that may send. While the draft cannot send the disc is
/// hover-only: it must not wear the pointing hand, take
/// keyboard focus or swallow a click that does nothing.
fn poll_send_disc(ui: &mut egui::Ui, t: core::theme::Tokens, valid: bool) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.add_space((ui.available_width() - 48.0).max(0.0));
        let sense = if valid { egui::Sense::click() } else { egui::Sense::hover() };
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(48.0), sense);
        let hov = crate::anim::hover_factor(ui, "poll_send_disc", valid && resp.hovered());
        let press = crate::anim::press_scale_factor(
            ui,
            "poll_send_disc",
            valid && resp.is_pointer_button_down_on(),
        );
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, valid, crate::i18n::t("poll.send"))
        });
        let resp = resp.on_hover_text(crate::i18n::t("poll.send"));
        let resp = if valid { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
        let base = if valid { t.accent } else { t.bg_panel_alt };
        let fill = rgb(core::theme::mix(base, core::theme::hover_step(base), hov));
        ui.painter().circle_filled(rect.center(), 24.0 * (1.0 - 0.04 * press), fill);
        if valid && resp.has_focus() {
            ui.painter().circle_stroke(
                rect.center(),
                22.5,
                egui::Stroke::new(1.5_f32, rgb(t.text_primary)),
            );
        }
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Send,
            rect.center(),
            22.0,
            if valid { egui::Color32::WHITE } else { rgb(t.text_faint) },
            fill,
        );
        clicked = valid && resp.clicked();
    });
    clicked
}

/// The native option cap: a poll carries at most twelve
/// options, and the builder's counter states it.
pub(crate) const POLL_MAX_OPTIONS: usize = 12;

/// Whether a draft can send: a question and at least two
/// non-blank options, the same rule `send_poll_draft`
/// enforces. The send disc reads it for its enabled fill.
fn poll_draft_valid(question: &str, options: &[String]) -> bool {
    !question.trim().is_empty() && options.iter().filter(|o| !o.trim().is_empty()).count() >= 2
}

/// The native auto-grow rule for the option rows: the list
/// always ends in one blank row to type into (until the cap),
/// never carries a run of blank rows at the end, and never
/// drops below the two starting rows. Blank rows in the
/// middle stay: they are the user's to fill or drag past,
/// and the send drops them.
fn normalize_poll_options(options: &mut Vec<String>) {
    while options.len() > 2
        && options.last().is_some_and(|o| o.trim().is_empty())
        && options[options.len() - 2].trim().is_empty()
    {
        options.pop();
    }
    if options.len() < POLL_MAX_OPTIONS && options.last().is_some_and(|o| !o.trim().is_empty()) {
        options.push(String::new());
    }
    while options.len() < 2 {
        options.push(String::new());
    }
}

/// Moves the option at `from` to `to`, clamped into the
/// list: the drag handle's reorder, kept pure so the row
/// arithmetic is testable without a pointer.
fn move_poll_option(options: &mut Vec<String>, from: usize, to: usize) {
    if from >= options.len() {
        return;
    }
    let to = to.min(options.len() - 1);
    if from == to {
        return;
    }
    let item = options.remove(from);
    options.insert(to, item);
}

/// The poll builder's form fields: the question, the
/// auto-growing option rows with drag handles, the option
/// counter and the multiple-answer switch. The native
/// builder has no quiz mode, no add button and no numbered
/// rows. Split out of the builder popup so the popup itself
/// stays a thin shell.
fn poll_builder_fields(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    draft: &mut crate::state::PollDraft,
) {
    normalize_poll_options(&mut draft.options);
    let field_w = ui.available_width().max(120.0);
    crate::widgets::text_field(
        ui,
        t,
        &mut draft.question,
        &crate::i18n::t("poll.question"),
        field_w,
    )
    .on_hover_text(crate::i18n::t("poll.question"));
    // The options list scrolls between the pinned question
    // field above and the pinned switch and send disc below:
    // at 12 options the unscrolled content totals about
    // 620 px centred on the 480 minimum height, which pushed
    // the actions below the bottom edge. The cap follows the
    // same derivation: the screen height minus the dialog
    // chrome: title, question, counter, switch, the send
    // disc and the dialog padding take about 400 px at the
    // minimum height, measured on the 480 layout test.
    // The scroll area shrinks to its rows under the cap, so
    // a two-option poll is a short dialog, not a tall one.
    let options_max = (ui.ctx().content_rect().height() - 400.0).max(80.0);
    // Few rows render directly so the dialog hugs them; the
    // scroll area only stands when the rows outgrow the cap
    // (it otherwise claims the cap height for three rows).
    let mut drag_move: Option<(usize, usize)> = None;
    if (draft.options.len() as f32) * 40.0 <= options_max {
        drag_move = poll_option_rows(ui, t, draft, field_w);
    } else {
        egui::ScrollArea::vertical().max_height(options_max).show(ui, |ui| {
            drag_move = poll_option_rows(ui, t, draft, field_w);
        });
    }
    if let Some((from, to)) = drag_move {
        move_poll_option(&mut draft.options, from, to);
    }
    // The counter states the filled options against the cap,
    // the way the native builder counts them.
    let filled = draft.options.iter().filter(|o| !o.trim().is_empty()).count();
    ui.horizontal(|ui| {
        ui.add_space((ui.available_width() - 36.0).max(0.0));
        ui.label(
            egui::RichText::new(format!("{filled}/{POLL_MAX_OPTIONS}"))
                .size(12.0)
                .color(rgb(t.text_faint)),
        );
    });
    ui.horizontal(|ui| {
        ui.label(crate::i18n::t("poll.allow_multiple"));
        ui.add_space((ui.available_width() - 46.0).max(0.0));
        crate::widgets::switch(ui, &mut draft.multiple, t, &crate::i18n::t("poll.allow_multiple"));
    });
}

/// The option rows themselves: drag grip plus field, one
/// per option. Returns a pending drag reorder, if any.
fn poll_option_rows(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    draft: &mut crate::state::PollDraft,
    field_w: f32,
) -> Option<(usize, usize)> {
    let mut drag_move = None;
    for i in 0..draft.options.len() {
        ui.horizontal(|ui| {
            if let Some(moved) = poll_option_grip(ui, t, i, draft.options.len()) {
                drag_move = Some(moved);
            }
            let opt = &mut draft.options[i];
            crate::widgets::text_field(
                ui,
                t,
                opt,
                &crate::i18n::t("poll.option"),
                (field_w - 28.0).max(80.0),
            );
        });
    }
    drag_move
}

/// One option row's drag handle: six dots, the native grip.
/// Dragging it vertically asks for a reorder by whole row
/// heights (field plus row spacing), returned as
/// (from, to) for the caller to apply after the row loop.
fn poll_option_grip(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    i: usize,
    len: usize,
) -> Option<(usize, usize)> {
    let (grip, grip_resp) =
        ui.allocate_exact_size(Vec2::new(20.0, 36.0), egui::Sense::click_and_drag());
    grip_resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::t("poll.reorder_option"))
    });
    let grip_resp = grip_resp
        .on_hover_cursor(egui::CursorIcon::Grab)
        .on_hover_text(crate::i18n::t("poll.reorder_option"));
    if grip_resp.has_focus() {
        ui.painter().rect_stroke(
            grip.shrink(0.75),
            CornerRadius::same(t.radius.micro),
            egui::Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
        // The keyboard path beside the drag: arrows move
        // the focused row one place, clamped like the drag.
        if ui.input(|input| input.key_pressed(egui::Key::ArrowUp)) && i > 0 {
            return Some((i, i - 1));
        }
        if ui.input(|input| input.key_pressed(egui::Key::ArrowDown)) && i + 1 < len {
            return Some((i, i + 1));
        }
    }
    // The grip answers the pointer: the dots step up in tone
    // on hover and again while held, and the cursor closes
    // to Grabbing for the whole drag, including the frames
    // where the pointer has strayed off the grip itself.
    let hov = crate::anim::hover_factor(ui, ("poll_grip", i), grip_resp.hovered());
    let press = crate::anim::press_factor(
        ui,
        ("poll_grip", i),
        grip_resp.dragged() || grip_resp.is_pointer_button_down_on(),
    );
    if grip_resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    let dot = rgb(core::theme::mix(
        core::theme::mix(t.text_faint, t.text_secondary, hov),
        t.text_primary,
        press,
    ));
    for row in 0..3 {
        for col in 0..2 {
            ui.painter().circle_filled(
                grip.center() + Vec2::new((col as f32 - 0.5) * 7.0, (row as f32 - 1.0) * 7.0),
                1.8,
                dot,
            );
        }
    }
    let drag_key = egui::Id::unique("poll_option_drag");
    if grip_resp.drag_started() {
        ui.data_mut(|d| {
            d.insert_temp(drag_key, i);
            d.insert_temp(drag_key.with("dy"), 0.0_f32);
        });
    }
    if !grip_resp.dragged() {
        return None;
    }
    let from: usize = ui.data(|d| d.get_temp(drag_key)).unwrap_or(i);
    let dy: f32 =
        ui.data(|d| d.get_temp(drag_key.with("dy"))).unwrap_or(0.0) + grip_resp.drag_delta().y;
    ui.data_mut(|d| d.insert_temp(drag_key.with("dy"), dy));
    let steps = (dy / 44.0).round() as isize;
    if steps == 0 {
        return None;
    }
    let to = (from as isize + steps).clamp(0, len.saturating_sub(1) as isize) as usize;
    if to == from {
        return None;
    }
    ui.data_mut(|d| {
        d.insert_temp(drag_key, to);
        d.insert_temp(drag_key.with("dy"), 0.0_f32);
    });
    Some((from, to))
}

/// A fresh poll draft for the composer builder: an empty
/// question, two blank options, no toggles set. `channel`
/// targets the draft at a channel chat (the same builder,
/// the channel send contract); `None` targets the selected
/// chat.
pub(crate) fn new_poll_draft(channel: Option<u64>) -> crate::state::PollDraft {
    crate::state::PollDraft {
        question: String::new(),
        options: vec![String::new(), String::new()],
        multiple: false,
        channel,
    }
}

#[cfg(test)]
mod poll_builder_tests {
    use super::{move_poll_option, normalize_poll_options, poll_draft_valid};

    fn opts(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    /// Auto-grow: typing in the last row opens one blank row
    /// under it, a run of trailing blanks collapses to one,
    /// the two starting rows never drop, and the cap holds.
    #[test]
    fn poll_options_auto_grow_and_prune() {
        let mut o = opts(&["", ""]);
        normalize_poll_options(&mut o);
        assert_eq!(o, opts(&["", ""]));
        let mut o = opts(&["A", ""]);
        normalize_poll_options(&mut o);
        assert_eq!(o, opts(&["A", ""]));
        let mut o = opts(&["A", "B"]);
        normalize_poll_options(&mut o);
        assert_eq!(o, opts(&["A", "B", ""]));
        let mut o = opts(&["A", "", "", ""]);
        normalize_poll_options(&mut o);
        assert_eq!(o, opts(&["A", ""]));
        let mut full: Vec<String> = (0..12).map(|n| format!("o{n}")).collect();
        normalize_poll_options(&mut full);
        assert_eq!(full.len(), 12);
    }

    /// Drag reorder moves one row and clamps at both ends.
    #[test]
    fn poll_option_drag_reorders() {
        let mut o = opts(&["A", "B", "C"]);
        move_poll_option(&mut o, 0, 2);
        assert_eq!(o, opts(&["B", "C", "A"]));
        move_poll_option(&mut o, 2, 99);
        assert_eq!(o, opts(&["B", "C", "A"]));
        move_poll_option(&mut o, 9, 0);
        assert_eq!(o, opts(&["B", "C", "A"]));
    }

    /// The send disc enables exactly when the send rule
    /// passes: a question and two filled options.
    #[test]
    fn poll_draft_validity_matches_the_send_rule() {
        assert!(!poll_draft_valid("", &opts(&["A", "B"])));
        assert!(!poll_draft_valid("Q?", &opts(&["A", ""])));
        assert!(poll_draft_valid("Q?", &opts(&["A", "B", ""])));
    }
}

//! Events: answering an event, creating one from the builder,
//! and editing or canceling my own (P7, parity rows 47-50).

use super::*;

use crate::state::EventDraft;

/// The validated, wire-ready shape of the event form: parsed
/// from the draft's strict text fields at send time.
struct EventFields {
    name: String,
    description: String,
    start_time: i64,
    end_time: Option<i64>,
    location: Option<String>,
    join_link: Option<String>,
    scheduled_call: bool,
    extra_guests: bool,
}

/// Parses and validates one event draft. On failure the error
/// key is returned and the caller keeps the draft open with
/// the message inside the form; nothing is sent on a guess.
fn validate_event_draft(draft: &EventDraft) -> Result<EventFields, &'static str> {
    let name = draft.name.trim().to_owned();
    if name.is_empty() {
        return Err("event.error_name");
    }
    // The form's fields are local wall time; the parser
    // returns them encoded as if UTC, so convert to the
    // instant they name locally before anything compares
    // or sends them.
    let Some(start_wall) =
        core::rich::parse_event_datetime(draft.date.trim(), draft.start_time.trim())
    else {
        return Err("event.error_start");
    };
    let start_time = crate::live::unix_from_local_wall(start_wall);
    let end_time = if draft.end_time.trim().is_empty() {
        None
    } else {
        // The end carries its own date, so an event may run
        // past midnight; an empty end date reads as the start
        // date (the seeded shape before the user moves it).
        let end_date = if draft.end_date.trim().is_empty() {
            draft.date.trim()
        } else {
            draft.end_date.trim()
        };
        let Some(end_wall) = core::rich::parse_event_datetime(end_date, draft.end_time.trim())
        else {
            return Err("event.error_start");
        };
        let end = crate::live::unix_from_local_wall(end_wall);
        if end <= start_time {
            return Err("event.error_end");
        }
        Some(end)
    };
    let clean = |s: &str| {
        let s = s.trim();
        if s.is_empty() {
            None
        } else {
            Some(s.to_owned())
        }
    };
    Ok(EventFields {
        name,
        description: draft.description.trim().to_owned(),
        start_time,
        end_time,
        location: clean(&draft.location),
        join_link: clean(&draft.link),
        scheduled_call: draft.scheduled_call,
        extra_guests: draft.extra_guests,
    })
}

/// Builds a core event kind from validated fields, carrying
/// the tallies and my response of `previous` (an edit never
/// resets the answers).
fn event_kind(fields: &EventFields, previous: Option<&MessageKind>) -> MessageKind {
    let (my_rsvp, going, maybe, not_going, canceled) = match previous {
        Some(MessageKind::Event { my_rsvp, going, maybe, not_going, canceled, .. }) => {
            (*my_rsvp, *going, *maybe, *not_going, *canceled)
        }
        _ => (None, 0, 0, 0, false),
    };
    MessageKind::Event {
        name: fields.name.clone(),
        description: fields.description.clone(),
        start_time: fields.start_time,
        end_time: fields.end_time.unwrap_or(0),
        location: fields.location.clone().unwrap_or_default(),
        join_link: fields.join_link.clone().unwrap_or_default(),
        scheduled_call: fields.scheduled_call,
        extra_guests: fields.extra_guests,
        canceled,
        my_rsvp,
        going,
        maybe,
        not_going,
    }
}

impl App {
    /// Answers an event (Going / Maybe / Not going), or updates
    /// my extra-guest count with a Going answer (demo + live).
    /// Optimistic with the poll vote's settle/rollback pair: my
    /// previous answer is parked in `pending_event_rsvps`, the
    /// echo settles it, a failure re-applies it.
    pub(crate) fn respond_event(
        &mut self,
        msg_id: u64,
        response: core::model::EventRsvp,
        guests: Option<i32>,
    ) {
        let chat_id = self.chatlist.selected_chat;
        let previous =
            self.conversation.conversation.iter().find(|m| m.id == msg_id).and_then(|m| {
                match &m.kind {
                    MessageKind::Event { my_rsvp, .. } => Some(*my_rsvp),
                    _ => None,
                }
            });
        let Some(previous) = previous else {
            return;
        };
        // Optimistic apply on the open conversation copy: my
        // old answer leaves its bucket, the new one joins its
        // bucket (the full ballot-correct aggregation runs on
        // the mirror through apply_event_response in live mode).
        let apply_mine = |kind: &mut MessageKind, response: core::model::EventRsvp| {
            if let MessageKind::Event { going, maybe, not_going, my_rsvp, .. } = kind {
                let (mut g, mut m, mut n) = (*going, *maybe, *not_going);
                match *my_rsvp {
                    Some(core::model::EventRsvp::Going) => g = g.saturating_sub(1),
                    Some(core::model::EventRsvp::Maybe) => m = m.saturating_sub(1),
                    Some(core::model::EventRsvp::NotGoing) => n = n.saturating_sub(1),
                    None => {}
                }
                match response {
                    core::model::EventRsvp::Going => g += 1,
                    core::model::EventRsvp::Maybe => m += 1,
                    core::model::EventRsvp::NotGoing => n += 1,
                }
                *going = g;
                *maybe = m;
                *not_going = n;
                *my_rsvp = Some(response);
            }
        };
        if self.session.live_mode {
            if let (Some(jid), Some(proto)) = (
                self.session.live.as_ref().and_then(|s| s.jids.get(&chat_id).cloned()),
                self.session.protocol_ids.get(&msg_id).cloned(),
            ) {
                let backend_response = crate::live::rsvp_to_backend(response);
                // The dispatch goes first: a command that
                // never left applies nothing, locally or
                // durably.
                if !self.send_backend_outcome(BackendCommand::RespondEvent {
                    chat_jid: jid.clone(),
                    message_id: proto.clone(),
                    response: backend_response,
                    extra_guest_count: guests,
                }) {
                    return;
                }
                if let Some(msg) =
                    self.conversation.conversation.iter_mut().find(|m| m.id == msg_id)
                {
                    apply_mine(&mut msg.kind, response);
                }
                self.conversation
                    .pending_event_rsvps
                    .entry(msg_id)
                    .or_insert_with(|| previous.map(crate::live::rsvp_to_backend));
                // Durable at once in the mirror and the archive;
                // the echo re-applies the identical answer and
                // changes nothing.
                self.apply_event_response(&jid, &proto, "", true, backend_response);
                return;
            }
        }
        if let Some(msg) = self.conversation.conversation.iter_mut().find(|m| m.id == msg_id) {
            apply_mine(&mut msg.kind, response);
        }
        if !self.session.live_mode {
            // Demo: mirror into the stored chat so the answer
            // survives a chat switch, like a poll vote.
            if let Some(chat) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
                if let Some(msg) = chat.messages.iter_mut().find(|m| m.id == msg_id) {
                    apply_mine(&mut msg.kind, response);
                }
            }
        }
    }

    /// Sends the event built in the composer builder.
    pub(crate) fn send_event_draft(&mut self) {
        let Some(draft) = self.conversation.composer.event_draft.take() else {
            return;
        };
        let fields = match validate_event_draft(&draft) {
            Ok(fields) => fields,
            Err(key) => {
                let mut draft = draft;
                draft.error = Some(crate::i18n::t(key));
                self.conversation.composer.event_draft = Some(draft);
                return;
            }
        };
        if self.session.live_mode {
            let chat_id = self.chatlist.selected_chat;
            if let Some(jid) =
                self.session.live.as_ref().and_then(|s| s.jids.get(&chat_id).cloned())
            {
                let sent = self.send_backend_outcome(BackendCommand::CreateEvent {
                    chat_jid: jid,
                    name: fields.name,
                    description: fields.description,
                    start_time: fields.start_time,
                    end_time: fields.end_time.unwrap_or(0),
                    location: fields.location.unwrap_or_default(),
                    join_link: fields.join_link.unwrap_or_default(),
                    scheduled_call: fields.scheduled_call,
                    extra_guests: fields.extra_guests,
                });
                if !sent {
                    // The dispatch itself failed: no
                    // upsert or failure event can ever arrive,
                    // so the Busy notice would stand forever and
                    // the creation would vanish with the draft.
                    // The outcome path already set the error
                    // notice; give the draft back instead.
                    self.conversation.composer.event_draft = Some(draft);
                    return;
                }
                // Busy while the create is in flight;
                // the event's own upsert (or the failure event)
                // replaces it.
                self.shell.notice = Some(Notice::busy(crate::i18n::t("notice.creating_event")));
            }
            return;
        }
        // Demo: a local event message, fully answerable.
        self.conversation.sent_counter += 1;
        let msg = Message {
            kind: event_kind(&fields, None),
            ..Message::mine(900 + self.conversation.sent_counter, fields.name.clone(), "19:36")
        };
        self.conversation.conversation.push(msg.clone());
        let chat_id = self.chatlist.selected_chat;
        if let Some(chat) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
            chat.messages.push(msg);
        }
    }

    /// Opens the edit form for one of my events, pre-filled
    /// from the event itself.
    pub(crate) fn open_event_edit(&mut self, msg_id: u64) {
        let chat_id = self.chatlist.selected_chat;
        let Some(msg) = self.conversation.conversation.iter().find(|m| m.id == msg_id) else {
            return;
        };
        let MessageKind::Event {
            name,
            description,
            start_time,
            end_time,
            location,
            join_link,
            scheduled_call,
            extra_guests,
            ..
        } = &msg.kind
        else {
            return;
        };
        let (date, start) = crate::live::fmt_event_form_fields(*start_time);
        // The end keeps its own date, so a cross-day end
        // pre-fills whole instead of being dropped; no end
        // seeds the end date with the start date.
        let (end_date, end) = if *end_time > 0 {
            crate::live::fmt_event_form_fields(*end_time)
        } else {
            (date.clone(), String::new())
        };
        self.conversation.event_edit_draft = Some((
            chat_id,
            msg_id,
            EventDraft {
                name: name.clone(),
                description: description.clone(),
                date,
                start_time: start,
                end_date,
                end_time: end,
                location: location.clone(),
                link: join_link.clone(),
                scheduled_call: *scheduled_call,
                extra_guests: *extra_guests,
                error: None,
            },
        ));
    }

    /// Submits the open edit form: optimistic apply with the
    /// previous kind parked for exact rollback, then the
    /// EditEvent command (the protocol replaces the whole
    /// event payload, encrypted under its creation secret).
    pub(crate) fn submit_event_edit(&mut self) {
        let Some((chat_id, msg_id, mut draft)) = self.conversation.event_edit_draft.take() else {
            return;
        };
        // Moving the start date alone moves an untouched end
        // date by the same delta, so the end never lands
        // before the new start on a date-only edit.
        if let Some(msg) = self.conversation.conversation.iter().find(|m| m.id == msg_id) {
            if let MessageKind::Event { start_time, end_time, .. } = &msg.kind {
                if *end_time > 0 && !draft.end_time.trim().is_empty() {
                    let (orig_date, _) = crate::live::fmt_event_form_fields(*start_time);
                    let (orig_end_date, _) = crate::live::fmt_event_form_fields(*end_time);
                    if draft.end_date.trim() == orig_end_date {
                        if let (Some(a), Some(b)) = (
                            core::rich::parse_event_datetime(&orig_date, "00:00"),
                            core::rich::parse_event_datetime(draft.date.trim(), "00:00"),
                        ) {
                            let delta = (b - a) / 86_400;
                            if delta != 0 {
                                if let Some(shifted) =
                                    core::rich::shift_event_date(&draft.end_date, delta)
                                {
                                    draft.end_date = shifted;
                                }
                            }
                        }
                    }
                }
            }
        }
        let mut fields = match validate_event_draft(&draft) {
            Ok(fields) => fields,
            Err(key) => {
                let mut draft = draft;
                draft.error = Some(crate::i18n::t(key));
                self.conversation.event_edit_draft = Some((chat_id, msg_id, draft));
                return;
            }
        };
        // A time field the user did not touch keeps the
        // event's exact instant: in the repeated hour of
        // a fall-back transition the wall reading names
        // two instants, and re-converting it would move
        // the event to the other one. The end is retained
        // only while the draft still names the original
        // end's own date too: after a date move the clock
        // alone matching proves nothing, and the restored
        // end would land before the new start.
        if let Some(msg) = self.conversation.conversation.iter().find(|m| m.id == msg_id) {
            if let MessageKind::Event { start_time, end_time, .. } = &msg.kind {
                let (date, start) = crate::live::fmt_event_form_fields(*start_time);
                if draft.date.trim() == date && draft.start_time.trim() == start {
                    fields.start_time = *start_time;
                }
                if *end_time > 0
                    && !draft.end_time.trim().is_empty()
                    && draft.end_date.trim() == crate::live::fmt_event_form_fields(*end_time).0
                    && draft.end_time.trim() == crate::live::fmt_event_form_fields(*end_time).1
                {
                    fields.end_time = Some(*end_time);
                }
            }
        }
        // Restoration can pair a kept instant with a
        // re-converted one the validation never compared
        // (a kept fold-hour start restored past a changed
        // end that converted to the fold's first pass), so
        // the final pair is checked once more: a reversed
        // interval is rejected with the end error and the
        // draft stays open, like any other rejection.
        if let Some(end) = fields.end_time {
            if end <= fields.start_time {
                let mut draft = draft;
                draft.error = Some(crate::i18n::t("event.error_end"));
                self.conversation.event_edit_draft = Some((chat_id, msg_id, draft));
                return;
            }
        }
        self.apply_event_fields(chat_id, msg_id, &fields, false);
    }

    /// Cancels one of my events (the confirmed destructive
    /// action): the same whole-payload edit with `canceled`
    /// set, optimistic with exact rollback like any edit.
    pub(crate) fn cancel_event(&mut self, chat_id: u64, msg_id: u64) {
        let Some(msg) = self.conversation.conversation.iter().find(|m| m.id == msg_id) else {
            return;
        };
        let MessageKind::Event {
            name,
            description,
            start_time,
            end_time,
            location,
            join_link,
            scheduled_call,
            extra_guests,
            ..
        } = &msg.kind
        else {
            return;
        };
        let fields = EventFields {
            name: name.clone(),
            description: description.clone(),
            start_time: *start_time,
            end_time: if *end_time > 0 { Some(*end_time) } else { None },
            location: if location.is_empty() { None } else { Some(location.clone()) },
            join_link: if join_link.is_empty() { None } else { Some(join_link.clone()) },
            scheduled_call: *scheduled_call,
            extra_guests: *extra_guests,
        };
        self.apply_event_fields(chat_id, msg_id, &fields, true);
    }

    /// Shared tail of edit and cancel: park the previous kind,
    /// apply the new fields optimistically everywhere the
    /// event shows, and send the command in live mode.
    fn apply_event_fields(
        &mut self,
        chat_id: u64,
        msg_id: u64,
        fields: &EventFields,
        canceled: bool,
    ) {
        let previous_kind =
            self.conversation.conversation.iter().find(|m| m.id == msg_id).map(|m| m.kind.clone());
        let Some(previous_kind) = previous_kind else {
            return;
        };
        let mut new_kind = event_kind(fields, Some(&previous_kind));
        if let MessageKind::Event { canceled: c, .. } = &mut new_kind {
            *c = canceled;
        }
        if !self.session.live_mode {
            // Demo: the conversation copy and the stored chat
            // copy move together, like a poll vote.
            if let Some(msg) = self.conversation.conversation.iter_mut().find(|m| m.id == msg_id) {
                msg.kind = new_kind.clone();
            }
            if let Some(chat) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
                if let Some(msg) = chat.messages.iter_mut().find(|m| m.id == msg_id) {
                    msg.kind = new_kind;
                }
            }
            return;
        }
        let (Some(jid), Some(proto)) = (
            self.session.live.as_ref().and_then(|s| s.jids.get(&chat_id).cloned()),
            self.session.protocol_ids.get(&msg_id).cloned(),
        ) else {
            return;
        };
        // Dispatch first: the pending snapshot
        // and the optimistic apply arm only on success, like
        // the message edit.
        let sent = self.send_backend_outcome(BackendCommand::EditEvent {
            chat_jid: jid.clone(),
            message_id: proto.clone(),
            name: fields.name.clone(),
            description: fields.description.clone(),
            start_time: fields.start_time,
            end_time: fields.end_time.unwrap_or(0),
            location: fields.location.clone().unwrap_or_default(),
            join_link: fields.join_link.clone().unwrap_or_default(),
            scheduled_call: fields.scheduled_call,
            extra_guests: fields.extra_guests,
            canceled,
        });
        if !sent {
            return;
        }
        // Every in-flight edit parks its own snapshot, in
        // submit order: a second edit submitted before the
        // first settles must keep the rollback the first
        // edit's confirmation would otherwise consume.
        self.conversation.pending_event_edits.entry(msg_id).or_default().push_back(previous_kind);
        self.apply_event_edit(&jid, &proto, chat_id, msg_id, new_kind);
    }

    /// The event builder popup (create) and the event edit
    /// popup: one form shape, two hosts, mirroring the poll
    /// builder's snapshot/phase handling.
    pub(crate) fn draw_event_builder(&mut self, ctx: &egui::Context) {
        self.draw_event_form_popup(ctx, false);
        self.draw_event_form_popup(ctx, true);
    }

    fn draw_event_form_popup(&mut self, ctx: &egui::Context, edit: bool) {
        let t = self.shell.tokens;
        let (phase_key, snap_key, area_key) = if edit {
            ("event_edit", "event_edit_snap", "event_edit_area")
        } else {
            ("event_builder", "event_snap", "event_builder_area")
        };
        let open = if edit {
            self.conversation.event_edit_draft.is_some()
        } else {
            self.conversation.composer.event_draft.is_some()
        };
        // Snapshot the draft while the form is open: the exit
        // animation keeps drawing it for a few frames after the
        // draft itself has been sent or discarded.
        if open {
            let snap = if edit {
                self.conversation.event_edit_draft.as_ref().map(|(_, _, d)| d.clone())
            } else {
                self.conversation.composer.event_draft.clone()
            };
            if let Some(snap) = snap {
                ctx.data_mut(|d| d.insert_temp(egui::Id::unique(snap_key), snap));
            }
        }
        let Some(menu_p) = crate::anim::popup_phase(ctx, phase_key, open) else {
            return;
        };
        let exiting = !open;
        let mut exit_draft = if exiting {
            ctx.data(|d| d.get_temp::<EventDraft>(egui::Id::unique(snap_key)))
        } else {
            None
        };
        let mut submit = false;
        let mut cancel = false;
        if !exiting && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        }
        if crate::widgets::dialog_backdrop(ctx, area_key, self.shell.tokens, menu_p) && !exiting {
            cancel = true;
        }
        egui::Area::new(egui::Id::unique(area_key))
            .pivot(Align2::CENTER_CENTER)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                if menu_p < 0.999 {
                    ui.set_opacity(menu_p);
                }
                show_popup(self.dialog_frame(), self.shell.tokens, ui, |ui| {
                    ui.set_width(crate::widgets::dialog_content_width(ctx));
                    crate::widgets::dialog_title(
                        ui,
                        &crate::i18n::t(if edit {
                            "event.edit_title"
                        } else {
                            "event.create_title"
                        }),
                    );
                    ui.add_space(SP_2);
                    let draft = if exiting {
                        exit_draft.as_mut()
                    } else if edit {
                        self.conversation.event_edit_draft.as_mut().map(|(_, _, d)| d)
                    } else {
                        self.conversation.composer.event_draft.as_mut()
                    };
                    if let Some(draft) = draft {
                        event_form_fields(ui, t, draft, edit);
                    }
                    let (c, s) = crate::widgets::dialog_actions(
                        ui,
                        t,
                        &crate::i18n::t("common.cancel"),
                        &crate::i18n::t(if edit { "event.save" } else { "event.create" }),
                        crate::widgets::Btn::Primary,
                    );
                    cancel |= c;
                    submit |= s;
                });
            });
        crate::anim::popup_transform(
            ctx,
            egui::Id::unique(area_key),
            ctx.content_rect().center(),
            menu_p,
        );
        if exiting {
            // The exit run only replays the last frame of the
            // form; its buttons and fields edit the snapshot.
        } else if submit {
            if edit {
                self.submit_event_edit();
            } else {
                self.send_event_draft();
            }
        } else if cancel {
            if edit {
                self.conversation.event_edit_draft = None;
            } else {
                self.conversation.composer.event_draft = None;
            }
        }
    }
}

/// Renders the event form's fields into an open popup: name,
/// description, the start and end date fields with their
/// calendar pickers and day steppers, the time fields with
/// quarter-hour steppers
/// (typing still works in every field), location, link, the
/// two switches, and the validation error when one is parked
/// on the draft.
/// One date or time stepper: the native icon button (a
/// circular hover wash around the WDS minus or plus glyph)
/// in place of a raw egui text button, which read as a
/// foreign toolkit control inside the form.
fn event_stepper(ui: &mut egui::Ui, t: core::theme::Tokens, plus: bool, hint: &str) -> bool {
    crate::widgets::icon_button(
        ui,
        t,
        if plus { crate::icons::Icon::Plus } else { crate::icons::Icon::Minus },
        36.0,
        hint,
        None,
    )
    .clicked()
}

fn event_form_fields(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    draft: &mut EventDraft,
    edit: bool,
) {
    let field_w = ui.available_width().max(120.0);
    crate::widgets::text_field(ui, t, &mut draft.name, &crate::i18n::t("event.name"), field_w);
    crate::widgets::text_field(
        ui,
        t,
        &mut draft.description,
        &crate::i18n::t("event.description"),
        field_w,
    );
    ui.horizontal(|ui| {
        if event_stepper(ui, t, false, &crate::i18n::t("event.pick_date")) {
            if let Some(d) = core::rich::shift_event_date(&draft.date, -1) {
                draft.date = d;
            }
        }
        crate::widgets::text_field(
            ui,
            t,
            &mut draft.date,
            "YYYY-MM-DD",
            (field_w * 0.34).max(90.0),
        );
        if event_stepper(ui, t, true, &crate::i18n::t("event.pick_date")) {
            if let Some(d) = core::rich::shift_event_date(&draft.date, 1) {
                draft.date = d;
            }
        }
        if event_stepper(ui, t, false, &crate::i18n::t("event.start_hint")) {
            if let Some(v) = core::rich::shift_event_time(&draft.start_time, -15) {
                draft.start_time = v;
            }
        }
        crate::widgets::text_field(
            ui,
            t,
            &mut draft.start_time,
            &crate::i18n::t("event.start_hint"),
            (field_w * 0.22).max(70.0),
        );
        if event_stepper(ui, t, true, &crate::i18n::t("event.start_hint")) {
            if let Some(v) = core::rich::shift_event_time(&draft.start_time, 15) {
                draft.start_time = v;
            }
        }
    });
    event_calendar_picker(ui, t, &mut draft.date, edit, false);
    ui.horizontal(|ui| {
        if event_stepper(ui, t, false, &crate::i18n::t("event.pick_end_date")) {
            if let Some(d) = core::rich::shift_event_date(&draft.end_date, -1) {
                draft.end_date = d;
            }
        }
        crate::widgets::text_field(
            ui,
            t,
            &mut draft.end_date,
            "YYYY-MM-DD",
            (field_w * 0.34).max(90.0),
        );
        if event_stepper(ui, t, true, &crate::i18n::t("event.pick_end_date")) {
            if let Some(d) = core::rich::shift_event_date(&draft.end_date, 1) {
                draft.end_date = d;
            }
        }
        if event_stepper(ui, t, false, &crate::i18n::t("event.end_hint")) {
            if let Some(v) = core::rich::shift_event_time(&draft.end_time, -15) {
                draft.end_time = v;
            }
        }
        crate::widgets::text_field(
            ui,
            t,
            &mut draft.end_time,
            &crate::i18n::t("event.end_hint"),
            (field_w * 0.22).max(70.0),
        );
        if event_stepper(ui, t, true, &crate::i18n::t("event.end_hint")) {
            if let Some(v) = core::rich::shift_event_time(&draft.end_time, 15) {
                draft.end_time = v;
            }
        }
    });
    event_calendar_picker(ui, t, &mut draft.end_date, edit, true);
    crate::widgets::text_field(
        ui,
        t,
        &mut draft.location,
        &crate::i18n::t("event.location"),
        field_w,
    );
    crate::widgets::text_field(ui, t, &mut draft.link, &crate::i18n::t("event.link"), field_w);
    // The native video-call row: the videocam glyph the event
    // card itself wears, the Video call label, then the switch.
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::hover());
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Videocam,
            rect.center(),
            crate::icons::SIZE_MENU,
            rgb(t.text_secondary),
            rgb(t.bg_panel),
        );
        ui.label(crate::i18n::t("event.join_call"));
        crate::widgets::switch(
            ui,
            &mut draft.scheduled_call,
            t,
            &crate::i18n::t("event.join_call"),
        );
    });
    ui.horizontal(|ui| {
        crate::widgets::switch(
            ui,
            &mut draft.extra_guests,
            t,
            &crate::i18n::t("event.extra_guests"),
        );
        ui.label(crate::i18n::t("event.extra_guests"));
    });
    if let Some(error) = &draft.error {
        ui.label(RichText::new(error.clone()).size(12.0).color(rgb(t.danger)));
    }
}

/// The event form's calendar date picker: a toggle row opens
/// a Monday-first month grid (the native picker's shape);
/// the header steps whole months without touching the draft,
/// and tapping a day writes the date and closes the grid.
/// The shown month lives in temp data keyed by which form
/// (create or edit) hosts it, seeded from the draft's date
/// (today when the typed date is not a real day yet).
fn event_calendar_picker(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    date: &mut String,
    edit: bool,
    end: bool,
) {
    let key = egui::Id::unique(("event_calendar", edit, end));
    // The stored value is the Option itself (the insert at
    // the end of this function), so the read asks for that
    // exact type: egui temp keys include the value type,
    // and reading the bare month tuple would never hit,
    // closing the grid on the frame after it opens.
    let mut shown: Option<(i64, u32)> =
        ui.data(|d| d.get_temp::<Option<(i64, u32)>>(key)).flatten();
    let label = crate::i18n::t(if end { "event.pick_end_date" } else { "event.pick_date" });
    // The native date row: calendar glyph, label, and the
    // chevron that says the month grid opens under it, on
    // the shared row wash. A raw egui button wore the
    // toolkit frame instead.
    let row_w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(row_w, 44.0), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
    let hov = crate::anim::hover_factor(ui, ("event_pick_date", edit, end), resp.hovered());
    if hov > 0.001 {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(t.radius.small),
            rgb(core::theme::mix(t.bg_panel, t.bg_search, hov)),
        );
    }
    crate::icons::draw(
        ui.painter(),
        crate::icons::Icon::CalendarMonth,
        egui::pos2(rect.left() + 20.0, rect.center().y),
        crate::icons::SIZE_MENU,
        rgb(t.text_secondary),
        rgb(t.bg_panel),
    );
    ui.painter().text(
        egui::pos2(rect.left() + 40.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        &label,
        egui::FontId::proportional(crate::tokens::TEXT_BODY2),
        rgb(t.text_primary),
    );
    crate::icons::draw(
        ui.painter(),
        if shown.is_some() {
            crate::icons::Icon::ChevronUp
        } else {
            crate::icons::Icon::ChevronDown
        },
        egui::pos2(rect.right() - 16.0, rect.center().y),
        16.0,
        rgb(t.text_faint),
        rgb(t.bg_panel),
    );
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        shown = if shown.is_some() {
            None
        } else {
            let seed = core::rich::event_date_parts(date.trim())
                .or_else(|| core::rich::event_date_parts(&crate::state::today_string()));
            seed.map(|(year, month, _)| (year, month))
        };
    }
    if let Some((year, month)) = shown {
        if let Some((leading, days)) = core::rich::month_calendar(year, month) {
            ui.horizontal(|ui| {
                if crate::widgets::icon_button(
                    ui,
                    t,
                    crate::icons::Icon::ChevronLeft,
                    36.0,
                    &label,
                    None,
                )
                .clicked()
                {
                    shown = core::rich::shift_calendar_month(year, month, -1).or(shown);
                }
                ui.label(format!("{} {year}", crate::i18n::month_name(month)));
                if crate::widgets::icon_button(
                    ui,
                    t,
                    crate::icons::Icon::ChevronRight,
                    36.0,
                    &label,
                    None,
                )
                .clicked()
                {
                    shown = core::rich::shift_calendar_month(year, month, 1).or(shown);
                }
            });
            let cell_w = (ui.available_width() / 7.0).max(28.0);
            ui.horizontal(|ui| {
                for i in 0..7u32 {
                    let name: String =
                        crate::i18n::weekday_name((i + 1) % 7).chars().take(3).collect();
                    ui.add_sized(
                        [cell_w, 20.0],
                        egui::Label::new(
                            RichText::new(name).size(11.0).color(rgb(t.text_secondary)),
                        ),
                    );
                }
            });
            let selected = core::rich::event_date_parts(date.trim());
            let cells = leading + days;
            for row in 0..cells.div_ceil(7) {
                ui.horizontal(|ui| {
                    for col in 0..7u32 {
                        let index = row * 7 + col;
                        if index < leading || index >= cells {
                            ui.add_sized([cell_w, 36.0], egui::Label::new(""));
                            continue;
                        }
                        let day = index - leading + 1;
                        let is_selected = selected == Some((year, month, day));
                        // The native calendar cell: the
                        // selected day is a filled accent
                        // disc with white numerals, an
                        // unselected day rests bare and
                        // takes a circular hover wash. The
                        // raw egui button framed every day
                        // in the toolkit box.
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(cell_w, 36.0), egui::Sense::click());
                        resp.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                true,
                                format!("{year:04}-{month:02}-{day:02}"),
                            )
                        });
                        if is_selected {
                            ui.painter().circle_filled(rect.center(), 16.0, rgb(t.accent));
                        } else if resp.hovered() {
                            ui.painter().circle_filled(rect.center(), 16.0, rgb(t.bg_search));
                        }
                        if resp.has_focus() {
                            ui.painter().circle_stroke(
                                rect.center(),
                                16.0,
                                egui::Stroke::new(1.5_f32, rgb(t.accent)),
                            );
                        }
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            day.to_string(),
                            if is_selected {
                                crate::theme::medium(13.0)
                            } else {
                                egui::FontId::proportional(13.0)
                            },
                            if is_selected { egui::Color32::WHITE } else { rgb(t.text_primary) },
                        );
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            *date = format!("{year:04}-{month:02}-{day:02}");
                            shown = None;
                        }
                    }
                });
            }
        }
    }
    ui.data_mut(|d| d.insert_temp(key, shown));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(end_date: &str, end_time: &str) -> EventDraft {
        EventDraft {
            name: "Team sync".to_owned(),
            date: "2026-12-12".to_owned(),
            start_time: "10:00".to_owned(),
            end_date: end_date.to_owned(),
            end_time: end_time.to_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn event_end_may_run_past_midnight() {
        let fields = validate_event_draft(&draft("2026-12-13", "11:00")).expect("cross-day end");
        let end = fields.end_time.expect("end kept");
        assert!(end > fields.start_time + 23 * 3600, "end lands the next day");
    }

    #[test]
    fn event_end_before_the_start_is_rejected() {
        assert_eq!(
            validate_event_draft(&draft("2026-12-11", "11:00")).err(),
            Some("event.error_end")
        );
    }

    #[test]
    fn event_without_an_end_time_has_no_end() {
        let fields = validate_event_draft(&draft("2026-12-13", "")).expect("no end");
        assert_eq!(fields.end_time, None);
    }
}

#[cfg(test)]
mod calendar_tests {
    #[test]
    fn shown_month_round_trips_through_temp_data() {
        // The picker stores Option<(year, month)> and must
        // read that exact type back (egui temp keys include
        // the value type); the bare-tuple read this guards
        // against never hit, so the grid closed a frame
        // after opening .
        let ctx = egui::Context::default();
        let key = egui::Id::unique(("event_calendar", false, false));
        ctx.data_mut(|d| d.insert_temp(key, Some((2026_i64, 12_u32))));
        let shown: Option<(i64, u32)> =
            ctx.data(|d| d.get_temp::<Option<(i64, u32)>>(key)).flatten();
        assert_eq!(shown, Some((2026, 12)));
        ctx.data_mut(|d| d.insert_temp(key, None::<(i64, u32)>));
        let shown: Option<(i64, u32)> =
            ctx.data(|d| d.get_temp::<Option<(i64, u32)>>(key)).flatten();
        assert_eq!(shown, None);
    }
}

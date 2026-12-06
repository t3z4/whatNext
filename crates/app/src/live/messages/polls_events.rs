//! Poll and event mirror work: poll votes, event responses, edits and retractions, tally persistence and preview refresh. Split out of `messages.rs` under the module fences successor-swap pattern (see MODULES.md).

use super::*;
use crate::chat_list::preview_sender_for_label;

impl crate::state::App {
    /// Copies a poll's aggregated state from the session mirror into the open conversation's copy of the message. The
    /// mirror is where apply_poll_vote aggregates; the conversation is a separate rendering copy, and a rollback
    /// must move both.
    pub(crate) fn sync_poll_from_mirror(&mut self, chat_id: u64, mid: u64) {
        let restored = self
            .session
            .live
            .as_ref()
            .and_then(|s| s.messages.get(&chat_id))
            .and_then(|msgs| msgs.iter().find(|(_, m)| m.id == mid))
            .and_then(|(_, m)| match &m.kind {
                MessageKind::Poll { options, my_votes, .. } => {
                    Some((options.clone(), my_votes.clone()))
                }
                _ => None,
            });
        if let Some((options, my_votes)) = restored {
            for m in self.conversation.conversation.iter_mut().filter(|m| m.id == mid) {
                if let MessageKind::Poll { options: o, my_votes: v, .. } = &mut m.kind {
                    *o = options.clone();
                    *v = my_votes.clone();
                }
            }
        }
    }

    /// Points the chat list row at the mirror's newest surviving message (after a removal, expiry, or an in-place edit: the new
    /// newest becomes the preview, or the preview empties when none survive). Writes the row through to the archive so its stored
    /// preview cannot resurrect a removed or pre-edit body on the next start; the row's timestamp is the session's recorded
    /// one, so the chat keeps its list position.
    pub(crate) fn refresh_preview_from_mirror(&mut self, chat_id: u64) {
        // The newest survivor is judged by stamp, not by position: inside
        // a batch the vec is in arrival order, so last is not newest.
        let last = self.session.live.as_ref().and_then(|s| {
            s.messages
                .get(&chat_id)
                .and_then(|v| v.iter().max_by_key(|(ts, _)| *ts).map(|(ts, m)| (*ts, m.clone())))
        });
        // The selection this refresh just computed is the memoized
        // preview source the upsert judgment reads; the old entry's
        // JID leg names the sender the composed form was built from.
        let composed_sender = self.chatlist.preview_sources.get(&chat_id).and_then(|s| s.2.clone());
        let survivor_sender =
            last.as_ref().and_then(|(_, m)| self.session.sender_jids.get(&m.id).cloned());
        match &last {
            Some((ts, m)) => {
                self.chatlist.preview_sources.insert(chat_id, (*ts, m.id, survivor_sender.clone()));
            }
            None => {
                self.chatlist.preview_sources.remove(&chat_id);
            }
        }
        // The preview is a search input: a recompute that actually
        // moves it (or the row's time) is a roster change, or a
        // search over the removed message's text would match a ghost.
        let mut roster_changed = false;
        if let Some(chat) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
            match &last {
                Some((ts, m)) => {
                    // The preview form is one line: every other writer
                    // flattens (the upsert leg and the archive refresh
                    // through glanceable_text, the backend's chat upserts
                    // at emission), so this refresh flattens too
                    let new_preview = core::model::flatten_preview(&m.preview_text());
                    let new_time = fmt_time(*ts);
                    // The snippet anatomy follows the text: the survivor's
                    // ticks and media label, never the removed message's.
                    // A tombstone's preview is the placeholder alone.
                    let new_mine = m.is_mine();
                    let new_delivery = if new_mine { m.delivery } else { None };
                    let new_media =
                        if m.deleted { None } else { core::model::PreviewMedia::of(&m.kind) };
                    // The group prefix names the preview's sender and
                    // follows the survivor; the survivor's bare label
                    // carries no "~" provenance (see the helper).
                    let new_sender = if chat.kind == core::model::ChatKind::Group {
                        preview_sender_for_label(
                            chat.preview_sender.as_deref(),
                            composed_sender.as_deref(),
                            m.sender.clone(),
                            survivor_sender.as_deref(),
                        )
                    } else {
                        chat.preview_sender.clone()
                    };
                    roster_changed = chat.preview != new_preview
                        || chat.time != new_time
                        || chat.preview_mine != new_mine
                        || chat.preview_delivery != new_delivery
                        || chat.preview_media != new_media
                        || chat.preview_sender != new_sender;
                    chat.preview = new_preview;
                    chat.time = new_time;
                    chat.preview_mine = new_mine;
                    chat.preview_delivery = new_delivery;
                    chat.preview_media = new_media;
                    chat.preview_sender = new_sender;
                }
                None => {
                    let sender_clears =
                        chat.kind == core::model::ChatKind::Group && chat.preview_sender.is_some();
                    roster_changed = !chat.preview.is_empty()
                        || chat.preview_mine
                        || chat.preview_delivery.is_some()
                        || chat.preview_media.is_some()
                        || sender_clears;
                    chat.preview = String::new();
                    chat.preview_mine = false;
                    chat.preview_delivery = None;
                    chat.preview_media = None;
                    if sender_clears {
                        chat.preview_sender = None;
                    }
                }
            }
        }
        if roster_changed {
            if let Some(session) = &mut self.session.live {
                session.note_roster_change();
            }
        }
        self.persist_chat_row(chat_id);
    }

    /// Recomputes the chat row's preview from the archive's newest
    /// surviving message: the fallback for chats the mirror holds
    /// no row for, whose messages live beyond the seed window. A
    /// removal, a clear, or an expiry the mirror never saw still
    /// changed the archive, so the row (and its archived copy) must
    /// follow the archive's newest row, not a message that is gone.
    pub(crate) fn refresh_preview_from_archive(&mut self, chat_id: u64) {
        let newest = self.session.live.as_ref().and_then(|session| {
            let store = session.store.as_ref()?;
            let jid = session.jids.get(&chat_id)?;
            store.newest_message(jid).ok().flatten()
        });
        let newest = newest.filter(|(m, _)| m.sender_jid.as_deref() != Some("\u{1}corrupt"));
        // The mirror holds no row for this chat, so it has no
        // preview source to memoize; its JID leg still names its sender.
        let composed_sender = self.chatlist.preview_sources.remove(&chat_id).and_then(|s| s.2);
        let mut roster_changed = false;
        if let Some(chat) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
            let (preview, mine, delivery, media) = match &newest {
                Some((live, flags)) => (
                    if flags & store::FLAG_DELETED != 0 {
                        "This message was deleted".to_owned()
                    } else {
                        glanceable_text(live)
                    },
                    live.from_me,
                    if live.from_me {
                        Some(match live.delivery {
                            Some(backend::DeliveryState::Read) => Delivery::Read,
                            Some(backend::DeliveryState::Delivered) => Delivery::Delivered,
                            Some(backend::DeliveryState::Sent) | None => Delivery::Sent,
                            Some(backend::DeliveryState::Sending) => Delivery::Sending,
                            Some(backend::DeliveryState::Failed) => Delivery::Failed,
                        })
                    } else {
                        None
                    },
                    // A tombstone contributes no media label either:
                    // its preview is the placeholder alone.
                    if flags & store::FLAG_DELETED != 0 {
                        None
                    } else {
                        core::model::PreviewMedia::of(&to_kind(&live.kind))
                    },
                ),
                None => (String::new(), false, None, None),
            };
            // The group prefix follows the survivor here too, "~" included.
            let new_sender = if chat.kind == core::model::ChatKind::Group {
                let label = newest.as_ref().and_then(|(live, _)| live.sender.clone());
                let survivor_sender =
                    newest.as_ref().and_then(|(live, _)| live.sender_jid.as_deref());
                preview_sender_for_label(
                    chat.preview_sender.as_deref(),
                    composed_sender.as_deref(),
                    label,
                    survivor_sender,
                )
            } else {
                chat.preview_sender.clone()
            };
            roster_changed = chat.preview != preview
                || chat.preview_mine != mine
                || chat.preview_delivery != delivery
                || chat.preview_media != media
                || chat.preview_sender != new_sender;
            chat.preview = preview;
            if let Some((live, _)) = &newest {
                chat.time = fmt_time(live.timestamp);
            }
            chat.preview_mine = mine;
            chat.preview_delivery = delivery;
            chat.preview_media = media;
            chat.preview_sender = new_sender;
        }
        if roster_changed {
            if let Some(session) = &mut self.session.live {
                session.note_roster_change();
            }
        }
        self.persist_chat_row(chat_id);
    }

    /// Applies one decrypted poll vote: the voter's whole current
    /// selection replaces their previous ballot, so counts move by
    /// the difference only and re-applying the same ballot is a
    /// no-op. The mirror poll is updated first; a poll the mirror
    /// does not hold (its chat was never loaded this session) is
    /// updated straight in the archive. Either way the resulting
    /// tally snapshot is persisted, so the counts and the ballots
    /// they came from survive a restart.
    pub(crate) fn apply_poll_vote(
        &mut self,
        chat_jid: &str,
        poll_id: &str,
        voter: &str,
        from_me: bool,
        selected: &[usize],
    ) {
        let chat_id = jid_id(chat_jid);
        let mid = message_id(chat_jid, poll_id);
        let mut tally: Option<PollTallyWrite> = None;
        if let Some(session) = &mut self.session.live {
            let ballots = session.poll_ballots.get(&mid).cloned().unwrap_or_default();
            if let Some(entry) = session.messages.get_mut(&chat_id) {
                if let Some((_, msg)) = entry.iter_mut().find(|(_, m)| m.id == mid) {
                    if let MessageKind::Poll { options, my_votes, .. } = &mut msg.kind {
                        let core::rich::PollTally {
                            options: new_options,
                            my_votes: new_mine,
                            ballots: new_ballots,
                        } = core::rich::apply_poll_ballot(
                            options, my_votes, &ballots, voter, from_me, selected,
                        );
                        *options = new_options.clone();
                        *my_votes = new_mine.clone();
                        tally = Some(PollTallyWrite {
                            chat_jid: chat_jid.to_owned(),
                            message_id: poll_id.to_owned(),
                            counts: new_options.iter().map(|(_, c)| *c).collect(),
                            my_votes: new_mine,
                            ballots: new_ballots,
                        });
                    }
                }
            }
            if let Some(tally) = &tally {
                if tally.ballots.is_empty() {
                    session.poll_ballots.remove(&mid);
                } else {
                    session.poll_ballots.insert(mid, tally.ballots.clone());
                }
            }
        }
        if tally.is_none() {
            // The mirror never loaded this poll (its chat is not in
            // memory): aggregate against the archived copy and
            // write the tally straight back to the archive.
            if let Some(store) = self.session.live.as_ref().and_then(|s| s.store.as_ref()) {
                if let Ok(rows) = store.messages(chat_jid) {
                    if let Some((archived, _)) = rows.into_iter().find(|(m, _)| m.id == poll_id) {
                        if let backend::LiveMessageKind::Poll { options, my_votes, .. } =
                            &archived.kind
                        {
                            let core::rich::PollTally {
                                options: new_options,
                                my_votes: new_mine,
                                ballots: new_ballots,
                            } = core::rich::apply_poll_ballot(
                                options,
                                my_votes,
                                &archived.poll_ballots,
                                voter,
                                from_me,
                                selected,
                            );
                            let counts: Vec<u32> = new_options.iter().map(|(_, c)| *c).collect();
                            let _ = store.set_poll_tally(
                                chat_jid,
                                poll_id,
                                &counts,
                                &new_mine,
                                &new_ballots,
                            );
                        }
                    }
                }
            }
            return;
        }
        if let Some(tally) = tally {
            self.persist_poll_tally(tally);
        }
        if self.chatlist.selected_chat == chat_id {
            self.sync_conversation();
        }
    }

    /// Brings the open conversation's copy of one event back in
    /// line with the session mirror (the rollback path after a
    /// failed response re-applied the previous answer in the
    /// mirror). The event counterpart of
    /// [`App::sync_poll_from_mirror`].
    pub(crate) fn sync_event_from_mirror(&mut self, chat_id: u64, mid: u64) {
        let restored = self
            .session
            .live
            .as_ref()
            .and_then(|s| s.messages.get(&chat_id))
            .and_then(|msgs| msgs.iter().find(|(_, m)| m.id == mid))
            .and_then(|(_, m)| match &m.kind {
                MessageKind::Event { going, maybe, not_going, my_rsvp, .. } => {
                    Some((*going, *maybe, *not_going, *my_rsvp))
                }
                _ => None,
            });
        if let Some((going, maybe, not_going, my_rsvp)) = restored {
            for m in self.conversation.conversation.iter_mut().filter(|m| m.id == mid) {
                if let MessageKind::Event {
                    going: g,
                    maybe: mb,
                    not_going: ng,
                    my_rsvp: mine,
                    ..
                } = &mut m.kind
                {
                    *g = going;
                    *mb = maybe;
                    *ng = not_going;
                    *mine = my_rsvp;
                }
            }
        }
    }

    /// Applies one decrypted event response: the responder's
    /// whole current answer replaces their previous one, so
    /// re-applying the same answer is a no-op and a changed
    /// mind never counts twice. The mirror event is updated
    /// first; an event the mirror does not hold (its chat was
    /// never loaded this session) is updated straight in the
    /// archive. Either way the resulting tally snapshot is
    /// persisted, so the counts and the ballots they came from
    /// survive a restart. The event counterpart of
    /// [`App::apply_poll_vote`].
    pub(crate) fn apply_event_response(
        &mut self,
        chat_jid: &str,
        event_id: &str,
        responder: &str,
        from_me: bool,
        response: backend::EventRsvp,
    ) {
        let chat_id = jid_id(chat_jid);
        let mid = message_id(chat_jid, event_id);
        let mut tally: Option<EventTallyWrite> = None;
        if let Some(session) = &mut self.session.live {
            let ballots = session.event_ballots.get(&mid).cloned().unwrap_or_default();
            if let Some(entry) = session.messages.get_mut(&chat_id) {
                if let Some((_, msg)) = entry.iter_mut().find(|(_, m)| m.id == mid) {
                    if let MessageKind::Event { going, maybe, not_going, my_rsvp, .. } =
                        &mut msg.kind
                    {
                        let t = core::rich::apply_event_response(
                            *my_rsvp,
                            &ballots
                                .iter()
                                .map(|(j, r)| (j.clone(), crate::live::to_rsvp(*r)))
                                .collect::<Vec<_>>(),
                            responder,
                            from_me,
                            crate::live::to_rsvp(response),
                        );
                        *going = t.going;
                        *maybe = t.maybe;
                        *not_going = t.not_going;
                        *my_rsvp = t.my_rsvp;
                        tally = Some(EventTallyWrite {
                            chat_jid: chat_jid.to_owned(),
                            message_id: event_id.to_owned(),
                            going: t.going,
                            maybe: t.maybe,
                            not_going: t.not_going,
                            my_rsvp: t.my_rsvp.map(crate::live::rsvp_to_backend),
                            ballots: t
                                .ballots
                                .iter()
                                .map(|(j, r)| (j.clone(), crate::live::rsvp_to_backend(*r)))
                                .collect(),
                        });
                    }
                }
            }
            if let Some(tally) = &tally {
                if tally.ballots.is_empty() {
                    session.event_ballots.remove(&mid);
                } else {
                    session.event_ballots.insert(mid, tally.ballots.clone());
                }
            }
        }
        if tally.is_none() {
            // The mirror never loaded this event (its chat is not
            // in memory): aggregate against the archived copy and
            // write the tally straight back to the archive.
            if let Some(store) = self.session.live.as_ref().and_then(|s| s.store.as_ref()) {
                if let Ok(rows) = store.messages(chat_jid) {
                    if let Some((archived, _)) = rows.into_iter().find(|(m, _)| m.id == event_id) {
                        if let backend::LiveMessageKind::Event { my_rsvp: archived_mine, .. } =
                            &archived.kind
                        {
                            let t = core::rich::apply_event_response(
                                archived_mine.map(crate::live::to_rsvp),
                                &archived
                                    .event_ballots
                                    .iter()
                                    .map(|(j, r)| (j.clone(), crate::live::to_rsvp(*r)))
                                    .collect::<Vec<_>>(),
                                responder,
                                from_me,
                                crate::live::to_rsvp(response),
                            );
                            let ballots: Vec<(String, backend::EventRsvp)> = t
                                .ballots
                                .iter()
                                .map(|(j, r)| (j.clone(), crate::live::rsvp_to_backend(*r)))
                                .collect();
                            let _ = store.set_event_tally(
                                chat_jid,
                                event_id,
                                t.going,
                                t.maybe,
                                t.not_going,
                                t.my_rsvp.map(crate::live::rsvp_to_backend),
                                &ballots,
                            );
                        }
                    }
                }
            }
            return;
        }
        if let Some(tally) = tally {
            self.persist_event_tally(tally);
        }
        if self.chatlist.selected_chat == chat_id {
            self.sync_conversation();
        }
    }

    /// Retracts my own response on one event (the rollback for
    /// a failed first answer: there is no previous answer to
    /// re-apply, so mine is cleared and the tallies recomputed
    /// from the remaining ballots). Mirror first, archive
    /// fallback, persisted either way, exactly like
    /// [`App::apply_event_response`].
    pub(crate) fn apply_event_retraction(&mut self, chat_jid: &str, event_id: &str) {
        let chat_id = jid_id(chat_jid);
        let mid = message_id(chat_jid, event_id);
        let mut tally: Option<EventTallyWrite> = None;
        if let Some(session) = &mut self.session.live {
            let ballots = session.event_ballots.get(&mid).cloned().unwrap_or_default();
            if let Some(entry) = session.messages.get_mut(&chat_id) {
                if let Some((_, msg)) = entry.iter_mut().find(|(_, m)| m.id == mid) {
                    if let MessageKind::Event { going, maybe, not_going, my_rsvp, .. } =
                        &mut msg.kind
                    {
                        let t = core::rich::retract_event_response(
                            &ballots
                                .iter()
                                .map(|(j, r)| (j.clone(), crate::live::to_rsvp(*r)))
                                .collect::<Vec<_>>(),
                        );
                        *going = t.going;
                        *maybe = t.maybe;
                        *not_going = t.not_going;
                        *my_rsvp = None;
                        tally = Some(EventTallyWrite {
                            chat_jid: chat_jid.to_owned(),
                            message_id: event_id.to_owned(),
                            going: t.going,
                            maybe: t.maybe,
                            not_going: t.not_going,
                            my_rsvp: None,
                            ballots: t
                                .ballots
                                .iter()
                                .map(|(j, r)| (j.clone(), crate::live::rsvp_to_backend(*r)))
                                .collect(),
                        });
                    }
                }
            }
            if let Some(tally) = &tally {
                if tally.ballots.is_empty() {
                    session.event_ballots.remove(&mid);
                } else {
                    session.event_ballots.insert(mid, tally.ballots.clone());
                }
            }
        }
        if tally.is_none() {
            if let Some(store) = self.session.live.as_ref().and_then(|s| s.store.as_ref()) {
                if let Ok(rows) = store.messages(chat_jid) {
                    if let Some((archived, _)) = rows.into_iter().find(|(m, _)| m.id == event_id) {
                        if let backend::LiveMessageKind::Event { .. } = &archived.kind {
                            let t = core::rich::retract_event_response(
                                &archived
                                    .event_ballots
                                    .iter()
                                    .map(|(j, r)| (j.clone(), crate::live::to_rsvp(*r)))
                                    .collect::<Vec<_>>(),
                            );
                            let ballots: Vec<(String, backend::EventRsvp)> = t
                                .ballots
                                .iter()
                                .map(|(j, r)| (j.clone(), crate::live::rsvp_to_backend(*r)))
                                .collect();
                            let _ = store.set_event_tally(
                                chat_jid,
                                event_id,
                                t.going,
                                t.maybe,
                                t.not_going,
                                None,
                                &ballots,
                            );
                        }
                    }
                }
            }
            return;
        }
        if let Some(tally) = tally {
            self.persist_event_tally(tally);
        }
        if self.chatlist.selected_chat == chat_id {
            self.sync_conversation();
        }
    }

    /// Applies one event edit (mine confirmed, a peer's edit
    /// arriving from the wire, or the rollback restoring the
    /// previous fields): the descriptive fields of `new_kind`
    /// replace the event's, while its tallies and my response
    /// are preserved. The mirror, the open conversation copy
    /// and the archive row all move together.
    pub(crate) fn apply_event_edit(
        &mut self,
        chat_jid: &str,
        event_id: &str,
        chat_id: u64,
        mid: u64,
        new_kind: core::model::MessageKind,
    ) {
        let core::model::MessageKind::Event {
            name,
            description,
            start_time,
            end_time,
            location,
            join_link,
            scheduled_call,
            extra_guests,
            canceled,
            ..
        } = &new_kind
        else {
            return;
        };
        let (name, description, location, join_link) =
            (name.clone(), description.clone(), location.clone(), join_link.clone());
        let (start_time, end_time, scheduled_call, extra_guests, canceled) =
            (*start_time, *end_time, *scheduled_call, *extra_guests, *canceled);
        // An event message's body is its preview text, under
        // the backend's body rule for events (the name, or the
        // cancellation label when canceled): the edit moves
        // the body with the kind fields, the way a text edit
        // moves its body, or every preview derived
        // from the body keeps the pre-edit name.
        let new_body = if canceled {
            "Event canceled".to_owned()
        } else if name.is_empty() {
            "Event".to_owned()
        } else {
            name.clone()
        };
        let merge = |kind: &mut core::model::MessageKind| {
            if let core::model::MessageKind::Event {
                name: n,
                description: d,
                start_time: s,
                end_time: e,
                location: l,
                join_link: j,
                scheduled_call: sc,
                extra_guests: eg,
                canceled: c,
                ..
            } = kind
            {
                *n = name.clone();
                *d = description.clone();
                *s = start_time;
                *e = end_time;
                *l = location.clone();
                *j = join_link.clone();
                *sc = scheduled_call;
                *eg = extra_guests;
                *c = canceled;
            }
        };
        let mut mirrored = false;
        if let Some(entry) = self.session.live.as_mut().and_then(|s| s.messages.get_mut(&chat_id)) {
            for (_, m) in entry.iter_mut().filter(|(_, m)| m.id == mid) {
                merge(&mut m.kind);
                m.body = new_body.clone();
                mirrored = true;
            }
        }
        for m in self.conversation.conversation.iter_mut().filter(|m| m.id == mid) {
            merge(&mut m.kind);
            m.body = new_body.clone();
        }
        if self.session.event_batch.active {
            // Same deferral as the other message-row UPDATEs:
            // the event message's own upsert may still be
            // queued in this batch.
            self.session.event_batch.deferred_writes.push(DeferredStoreWrite::SetEventFields {
                chat_jid: chat_jid.to_owned(),
                message_id: event_id.to_owned(),
                name: name.clone(),
                description: description.clone(),
                start_time,
                end_time,
                location: location.clone(),
                join_link: join_link.clone(),
                scheduled_call,
                extra_guests,
                canceled,
                body: new_body.clone(),
            });
        } else if let Some(store) = self.session.live.as_ref().and_then(|s| s.store.as_ref()) {
            let _ = store.set_event_fields(
                chat_jid,
                event_id,
                &name,
                &description,
                start_time,
                end_time,
                &location,
                &join_link,
                scheduled_call,
                extra_guests,
                canceled,
                &new_body,
            );
        }
        // The chat row's preview follows the edited body,
        // with the MessageEdited path's discipline: from the
        // mirror when it holds the message, from the archive
        // when the mirror holds no row for the chat.
        if mirrored {
            self.refresh_preview_from_mirror(chat_id);
        } else if !self.session.event_batch.active {
            let mirror_empty = self
                .session
                .live
                .as_ref()
                .and_then(|s| s.messages.get(&chat_id))
                .is_none_or(|msgs| msgs.is_empty());
            if mirror_empty {
                self.refresh_preview_from_archive(chat_id);
            }
        }
        if self.chatlist.selected_chat == chat_id {
            self.sync_conversation();
        }
    }

    /// Routes one event tally snapshot to the archive, with the
    /// same batching contract as [`App::persist_poll_tally`].
    pub(crate) fn persist_event_tally(&mut self, tally: EventTallyWrite) {
        if self.session.event_batch.active {
            self.session.event_batch.event_tally_writes.push(tally);
            return;
        }
        if let Some(store) = self.session.live.as_ref().and_then(|s| s.store.as_ref()) {
            let _ = store.set_event_tally(
                &tally.chat_jid,
                &tally.message_id,
                tally.going,
                tally.maybe,
                tally.not_going,
                tally.my_rsvp,
                &tally.ballots,
            );
        }
    }

    /// Routes one poll tally snapshot to the archive: queued into
    /// the running event batch when there is one (its flush writes
    /// tallies after the batch's upserts), written immediately
    /// otherwise.
    pub(crate) fn persist_poll_tally(&mut self, tally: PollTallyWrite) {
        if self.session.event_batch.active {
            self.session.event_batch.poll_tally_writes.push(tally);
            return;
        }
        if let Some(store) = self.session.live.as_ref().and_then(|s| s.store.as_ref()) {
            let _ = store.set_poll_tally(
                &tally.chat_jid,
                &tally.message_id,
                &tally.counts,
                &tally.my_votes,
                &tally.ballots,
            );
        }
    }

    /// Keeps the preview memo honest when a collapse removes its
    /// source row: the entry retargets to the surviving row the
    /// cold selection would pick (greatest stamp, last among
    /// ties), or goes when none survives. Without this the entry
    /// keeps naming the removed echo, and the confirmed row's
    /// later edits validate against a row that no longer exists.
    pub(crate) fn retarget_preview_source(
        preview_sources: &mut std::collections::HashMap<u64, (i64, u64, Option<String>)>,
        sender_jids: &std::collections::HashMap<u64, String>,
        chat_id: u64,
        removed_id: u64,
        rows: Option<&Vec<(i64, Message)>>,
    ) {
        if preview_sources.get(&chat_id).map(|(_, id, _)| *id) != Some(removed_id) {
            return;
        }
        match rows.and_then(|rows| rows.iter().max_by_key(|(ts, _)| *ts)) {
            Some((ts, msg)) => {
                preview_sources.insert(chat_id, (*ts, msg.id, sender_jids.get(&msg.id).cloned()));
            }
            None => {
                preview_sources.remove(&chat_id);
            }
        }
    }

    /// Removes a Failed echo that a confirmed row has superseded:
    /// the echo's send was reported failed (unconfirmed), then
    /// the message turned out to have landed, and its confirmed
    /// row was filed under the protocol ID (`keep_id`) while the
    /// echo still sits under a synthetic ID bound to the same
    /// protocol ID in `protocol_ids`. Keeping both would show
    /// the message twice, once as failed and once as sent. The
    /// removal rebuilds the chat's position index from the final
    /// vec, so the index and the completeness mark stay truthful
    /// about every remaining row. Returns whether a row went.
    pub(crate) fn collapse_failed_echo(
        &mut self,
        chat_id: u64,
        proto_id: &str,
        keep_id: u64,
    ) -> bool {
        let Some(session) = &mut self.session.live else {
            return false;
        };
        // The confirmed row must actually be there: without it
        // the echo is the only copy of the message, and removing
        // it would delete the message, not deduplicate it. This
        // check comes first because it is the common case (a
        // receipt for a message with no Failed echo anywhere)
        // and it bounds everything below by this chat's rows.
        let confirmed_present = session
            .messages
            .get(&chat_id)
            .is_some_and(|rows| rows.iter().any(|(_, m)| m.id == keep_id));
        if !confirmed_present {
            return false;
        }
        // Only this chat's Failed own echoes can be the bound
        // echo, so walk those rows (bounded by the retention
        // window) and check each one's binding, instead of
        // scanning the whole binding map per receipt ID: the
        // map holds an entry per filed message, so a map
        // scan would make a receipt burst quadratic in the
        // map's size. The first matching row in row order is
        // the row a map scan would find.
        let found = session.messages.get(&chat_id).and_then(|entry| {
            entry.iter().position(|(_, m)| {
                m.id != keep_id
                    && m.delivery == Some(Delivery::Failed)
                    && m.is_mine()
                    && self.session.protocol_ids.get(&m.id).is_some_and(|p| p == proto_id)
            })
        });
        let Some(pos) = found else {
            return false;
        };
        let removed = session.messages.get_mut(&chat_id).map(|entry| entry.remove(pos));
        let Some((_, removed_msg)) = removed else {
            return false;
        };
        session.note_ephemeral(chat_id, removed_msg.id, removed_msg.expires_at, 0);
        // The removal shifted every later row: the index is
        // rebuilt from the final vec rather than patched, so no
        // entry can name a stale position.
        session.rebuild_msg_index(chat_id);
        Self::retarget_preview_source(
            &mut self.chatlist.preview_sources,
            &self.session.sender_jids,
            chat_id,
            removed_msg.id,
            session.messages.get(&chat_id),
        );
        true
    }
}

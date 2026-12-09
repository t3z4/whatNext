//! The message upsert: filing one incoming or echoed message into the mirror, the archive and the open conversation. Split out of `messages.rs` under the module fences successor-swap pattern (see MODULES.md).

use super::upsert_parts::*;
use super::*;

impl crate::state::App {
    /// Unarchives a chat on a new incoming message when the
    /// "Keep chats archived" setting is off: WhatsApp's rule
    /// is that a new incoming message brings an archived chat
    /// back to the main list.
    pub(crate) fn unarchive_on_incoming(&mut self, live: &LiveMessage, chat_id: u64) {
        // "Keep chats archived" OFF: a new incoming message brings
        // an archived chat back to the main list (WhatsApp's rule).
        if !live.from_me && !self.chatlist.keep_archived {
            let was_archived =
                self.chatlist.chats.iter().find(|c| c.id == chat_id).is_some_and(|c| c.archived);
            if was_archived {
                if let Some(c) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
                    c.archived = false;
                }
                if self.session.event_batch.active {
                    // The flush writes the row from the mirror,
                    // which already carries the unarchive above.
                    self.session.event_batch.chat_rows_dirty.insert(chat_id);
                } else {
                    let snapshot = self.session.live.as_ref().and_then(|session| {
                        let jid = session.jids.get(&chat_id)?.clone();
                        let ts = session.times.get(&chat_id).copied().unwrap_or(0);
                        let chat = self.chatlist.chats.iter().find(|c| c.id == chat_id)?.clone();
                        Some((chat, jid, ts))
                    });
                    if let (Some((chat, jid, ts)), Some(session)) = (snapshot, &self.session.live) {
                        if let Some(store) = &session.store {
                            let _ = store.upsert_chat(&self.chat_row_to_live(&chat, &jid, ts));
                        }
                    }
                }
            }
        }
    }

    /// Applies one backend message upsert. Returns true only when
    /// the upsert pushed a genuinely new incoming message (not an
    /// echo replacement and not a re-upsert of a known id).
    pub(crate) fn apply_message_upsert(&mut self, live: &LiveMessage) -> bool {
        if ignores_broadcast_message(live) {
            return false;
        }
        let chat_id = jid_id(&live.chat_jid);
        // The chat's activity stamp before this upsert records
        // the message's own: the chat list sorts on the stamp,
        // so an upsert that moves it can reorder the list even
        // when the row's display fields end up unchanged, which
        // makes it a roster change. Read now, before
        // the session block below overwrites it.
        let prev_activity = self.session.live.as_ref().and_then(|s| s.times.get(&chat_id).copied());
        // Whether this message's unread state is already counted
        // by its chat's history seed (see the badge increment
        // below): a history-marked message in a seeded chat.
        let counted_in_seed = live.from_history
            && self.session.live.as_ref().is_some_and(|s| s.seeded_unread.contains(&chat_id));
        // The session filing runs through the helpers in
        // upsert_parts.rs, in the original order; the outcome
        // carries what the legs below still need.
        let outcome = upsert_into_session(
            &mut self.session,
            &mut self.chatlist,
            &mut self.conversation,
            live,
            chat_id,
            prev_activity,
        );
        let SessionUpsertOutcome { new_incoming, placed_deleted, archive_write_error } = outcome;
        ensure_chat_row_for_upsert(self, live, chat_id, placed_deleted);
        if let Some(error) = &archive_write_error {
            self.surface_archive_write_failure(error);
        }
        let app_msg_id = note_upsert_protocol(self, live, chat_id, new_incoming);
        // Whether the message mentions the account holder:
        // the wire's mentioned JIDs against the account's own
        // JIDs, device parts aside. Computed once for its two
        // consumers below: the notification planner (a mention
        // is the one exception WhatsApp keeps to its rule that
        // archived chats do not notify) and the chat-list
        // mention badge, which rides the same arrival.
        let mentions_me = new_incoming && mentions_include(&live.mentions, &self.own_jids());
        queue_upsert_notification(self, live, chat_id, new_incoming, mentions_me);
        // Whether this upsert moved a field the chat filter
        // reads (the preview for search, the unread count for
        // the Unread filter) or the activity stamp the list
        // order reads: any of those is a roster change,
        // so the filtered views recompute instead of
        // serving positions computed from the old row.
        let (roster_changed, preview_moved) = refresh_chat_row_after_upsert(
            self,
            live,
            chat_id,
            app_msg_id,
            new_incoming,
            counted_in_seed,
            mentions_me,
            placed_deleted,
            prev_activity,
        );
        // The archive row must carry the badge the mirror now
        // shows: the increment above is the only place the count
        // grows, and the arrival upsert's own row write carries
        // the pre-increment count (merged from the known value,
        // see apply_chat_upsert), so without this write a restart
        // would reload a smaller count than the list showed. An
        // own message that moved the preview needs the same
        // write for the preview itself: its message row is
        // archived either way, but nothing else ever writes
        // the chat row for a send, so a restart would reload
        // the preview the chat had before it. A re-upsert of
        // an incoming message that moves the preview (an edit
        // of the newest message) needs it for the same reason:
        // nothing else writes the chat row for an edit either.
        // Inside a batch the write defers to the flush, like the
        // message rows.
        if new_incoming || preview_moved {
            if self.session.event_batch.active {
                self.session.event_batch.chat_rows_dirty.insert(chat_id);
            } else {
                self.persist_chat_row(chat_id);
            }
        }
        self.sort_live_chats();
        if roster_changed {
            if let Some(session) = &mut self.session.live {
                session.note_roster_change();
            }
        }
        if chat_id == self.chatlist.selected_chat {
            self.sync_conversation();
        }
        new_incoming
    }
}

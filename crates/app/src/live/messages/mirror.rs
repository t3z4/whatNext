//! Mirror bookkeeping around upserts: chat sorting, reactions, receipt pruning, message flags, view-once, revokes and typing indicators. Split out of `messages.rs` under the module fences successor-swap pattern (see MODULES.md).

use super::*;

impl crate::state::App {
    /// Sorts the chat list by latest activity. Inside an event
    /// batch the sort is deferred to the end of the batch (see
    /// [`EventBatch`]): a burst would otherwise re-sort the whole
    /// list per event. The list is only ever rendered between
    /// batches, so the deferral is invisible.
    pub(crate) fn sort_live_chats(&mut self) {
        if self.session.event_batch.active {
            self.session.event_batch.chats_dirty = true;
            return;
        }
        self.sort_live_chats_now();
    }

    /// The immediate chat-list sort behind [`App::sort_live_chats`].
    pub(crate) fn sort_live_chats_now(&mut self) {
        if let Some(session) = &self.session.live {
            let times = &session.times;
            self.chatlist.chats.sort_by(|a, b| {
                times.get(&b.id).copied().unwrap_or(0).cmp(&times.get(&a.id).copied().unwrap_or(0))
            });
        }
    }

    /// Writes my own reaction into the actor map and derives
    /// the message's counts from it, the exact bookkeeping the
    /// ReactionUpdate handler runs when the server reports a
    /// reaction. The optimistic send path and the failure
    /// rollback both go through here so local state has a single
    /// representation: when the server's echo of my change
    /// arrives it re-applies the identical write and nothing
    /// moves, and a rollback is the same write with the older
    /// value. `mine` is my current emoji, or None for no
    /// reaction.
    pub(crate) fn apply_my_reaction_to_actors(
        &mut self,
        chat_id: u64,
        msg_id: u64,
        mine: Option<&str>,
    ) {
        let key = format!("{chat_id}:{msg_id}");
        let counts = {
            let actors = self.conversation.reaction_actors.entry(key.clone()).or_default();
            match mine {
                Some(emoji) => {
                    actors.insert("Me".to_owned(), emoji.to_owned());
                }
                None => {
                    actors.remove("Me");
                }
            }
            count_reactions(actors)
        };
        if let Some(entry) = self.session.live.as_mut().and_then(|s| s.messages.get_mut(&chat_id)) {
            for (_, m) in entry.iter_mut() {
                if m.id == msg_id {
                    m.reactions = counts.clone();
                }
            }
        }
        if counts.is_empty() {
            self.conversation.reaction_actors.remove(&key);
        }
        if self.chatlist.selected_chat == chat_id {
            if let Some(msg) = self.conversation.conversation.iter_mut().find(|m| m.id == msg_id) {
                msg.reactions = counts;
            }
        }
    }

    /// Sets a message's reaction counts outright, in the
    /// session mirror and the open conversation. Channel
    /// updates carry aggregate counts with no actor list
    /// behind them, so their optimistic writes and rollbacks
    /// set the counts directly instead of deriving them from
    /// the actor map the way chat reactions do.
    pub(crate) fn set_message_reactions(
        &mut self,
        chat_id: u64,
        msg_id: u64,
        counts: Vec<(String, u32)>,
    ) {
        if let Some(entry) = self.session.live.as_mut().and_then(|s| s.messages.get_mut(&chat_id)) {
            for (_, m) in entry.iter_mut() {
                if m.id == msg_id {
                    m.reactions = counts.clone();
                }
            }
        }
        if self.chatlist.selected_chat == chat_id {
            if let Some(msg) = self.conversation.conversation.iter_mut().find(|m| m.id == msg_id) {
                msg.reactions = counts;
            }
        }
    }

    /// The receipt log's size cap: at most 4,096 message
    /// histories are kept. Past the cap the OLDEST histories
    /// drop, in first-insertion order, and the recent ones
    /// stay. Clearing wholesale at the cap would silently
    /// empty the Message info history of every message at
    /// once. Keys already forgotten leave
    /// a stale slot in the order queue; the prune skips them.
    pub(crate) fn prune_receipt_log(&mut self) {
        const RECEIPT_LOG_CAP: usize = 4096;
        while self.session.receipt_log.len() > RECEIPT_LOG_CAP {
            let Some(oldest) = self.session.receipt_log_order.pop_front() else { break };
            self.session.receipt_log.remove(&oldest);
        }
    }

    /// Drops every per-message helper entry kept for one live
    /// message: its protocol ID, sender JID, receipt log,
    /// reaction state, archive flags, and any pending read
    /// receipt. Called when a message leaves the session mirror
    /// (today: a disappearing message whose timer ran out), so
    /// the helper maps stay scoped to the messages the mirror
    /// actually holds instead of gaining an entry for every
    /// message ever seen. Nothing here is consulted for a
    /// message that is no longer rendered, so lookups for the
    /// messages that remain are unaffected.
    pub(crate) fn forget_live_message(
        &mut self,
        chat_id: u64,
        msg_id: u64,
        protocol_id: Option<&str>,
    ) {
        self.session.protocol_ids.remove(&msg_id);
        self.session.interactive_answers.remove(&msg_id);
        if let Some(session) = &mut self.session.live {
            session.photo_refs.remove(&msg_id);
            // Every per-message map goes: media refs
            // and thumbnails of every kind, mentions, poll
            // ballots. A forgotten message that leaves refs
            // behind keeps dead bytes and stale state the next
            // message with a recycled id would inherit.
            session.voice_refs.remove(&msg_id);
            session.video_refs.remove(&msg_id);
            session.remove_video_thumb(msg_id);
            session.poster_refs.remove(&msg_id);
            session.video_dims.remove(&msg_id);
            session.sticker_refs.remove(&msg_id);
            session.sticker_anim.remove(&msg_id);
            session.sticker_thumbs.remove(&msg_id);
            session.document_refs.remove(&msg_id);
            session.document_thumbs.remove(&msg_id);
            session.location_thumbs.remove(&msg_id);
            session.preview_thumbs.remove(&msg_id);
            session.remove_photo_thumb(msg_id);
            session.message_mentions.remove(&msg_id);
            session.poll_ballots.remove(&msg_id);
            // The ephemeral index entry goes too:
            // every removal path funnels through here, so this
            // one drop keeps the index scoped to the messages
            // the mirror holds.
            session.drop_ephemeral(chat_id, msg_id);
        }
        self.media.photo_fetch.remove(&msg_id);
        self.media.voice_fetch.remove(&msg_id);
        self.media.video_fetch.remove(&msg_id);
        self.media.poster_fetch.remove(&msg_id);
        self.media.sticker_fetch.remove(&msg_id);
        self.media.video_files.remove(&msg_id);
        self.media.video_bytes.remove(&msg_id);
        self.media.textures.remove(&msg_id);
        self.drop_sender_jid(msg_id);
        self.session.receipt_log.remove(&msg_id);
        self.session.receipt_log_order.retain(|id| *id != msg_id);
        self.conversation.my_reactions.remove(&msg_id);
        self.conversation.pending_reactions.remove(&msg_id);
        self.conversation.pending_channel_reactions.remove(&msg_id);
        // Pending action state for the forgotten message:
        // a star/pin/keep/vote outcome arriving later must
        // not resurrect bookkeeping for a message that is gone.
        self.conversation.pending_stars.remove(&msg_id);
        self.conversation.pending_pins.remove(&msg_id);
        self.conversation.pending_keeps.remove(&msg_id);
        self.conversation.pending_poll_votes.remove(&msg_id);
        self.conversation.pending_edits.remove(&msg_id);
        self.conversation.pending_revokes.remove(&msg_id);
        self.conversation.reaction_actors.remove(&format!("{chat_id}:{msg_id}"));
        if let Some(pid) = protocol_id {
            let mut drained = false;
            if let Some(pending) = self.session.unread_live.get_mut(&chat_id) {
                pending.retain(|p| p != pid);
                drained = pending.is_empty();
            }
            if drained {
                self.session.unread_live.remove(&chat_id);
            }
        }
        if let Some(session) = &mut self.session.live {
            session.flags.remove(&msg_id);
        }
    }

    /// Sets (or clears with `flags = 0`) archive flags for one
    /// message and persists them when a store row exists.
    pub(crate) fn set_live_flag(&mut self, chat_id: u64, msg_id: u64, bit: i64, on: bool) {
        let protocol_id = self.session.protocol_ids.get(&msg_id).cloned();
        if let Some(session) = &mut self.session.live {
            let flags = {
                let entry = session.flags.entry(msg_id).or_insert(0);
                if on {
                    *entry |= bit;
                } else {
                    *entry &= !bit;
                }
                *entry
            };
            if flags == 0 {
                // Absence and zero mean the same to every reader
                // (all read with `unwrap_or(0)`); keep the map
                // scoped to messages that actually carry flags.
                // The store write below still persists the zero.
                session.flags.remove(&msg_id);
            }
            // A flag change landing after the retention trim
            // drained this row writes through to the batch's
            // drain snapshot as well: the deferred
            // flush resolves a drained row's word from that
            // snapshot, so a change recorded only in the live
            // map (whose store write above matches no row
            // while the write is still queued) would be lost
            // or resurrected from the frozen word.
            if let Some(snapshot) = self.session.event_batch.trimmed_flags.get_mut(&msg_id) {
                if on {
                    *snapshot |= bit;
                } else {
                    *snapshot &= !bit;
                }
            }
            // Persist through a targeted flags-only UPDATE.
            // Rebuilding the whole row from the UI model would
            // zero the timestamp and erase quote, preview and
            // view-once data on every star/pin/revoke. The write changes
            // the one bit in the stored word rather than replacing
            // the word with the session map's: the map holds no
            // entry for a message the mirror no longer retains
            // (the trim removes it), so a word derived from the
            // map would start from zero and drop every other bit
            // the archive row carries.
            if let (Some(store), Some(jid), Some(pid)) =
                (&session.store, session.jids.get(&chat_id), protocol_id)
            {
                let _ = store.update_message_flag(jid, &pid, bit, on);
            }
            // A starred or deleted bit is one the Starred
            // panel renders from the archive. The bump is
            // unconditional for those two bits: for a message
            // the mirror no longer retains, the map above ends
            // byte-identical whether or not the archive row
            // carried the bit (an unstar from another device
            // creates the entry at zero, clears nothing, and
            // removes it again), while the store write still
            // cleared the bit in the archive, so the map cannot
            // witness whether the panel's source moved.
            // The other bits (pin, keep, view-once)
            // are not inputs of the panel's query or rows.
            if bit & (store::FLAG_STARRED | store::FLAG_DELETED) != 0 {
                session.note_archive_starred_change();
            }
        }
    }

    /// Marks a view-once message opened, in memory and in the
    /// archive. The in-memory set drives the bubble's opened
    /// presentation for this session; the stored flag
    /// ([`store::FLAG_VIEW_ONCE_OPENED`]) is what start_live
    /// seeds that set from after a restart, so an opened
    /// view-once message never presents as unopened again:
    /// once opened, it stays opened.
    pub(crate) fn mark_view_once_opened(&mut self, msg_id: u64) {
        if !self.media.opened_view_once.insert(msg_id) {
            return;
        }
        let chat_id = self.session.live.as_ref().and_then(|session| {
            session
                .messages
                .iter()
                .find(|(_, msgs)| msgs.iter().any(|(_, m)| m.id == msg_id))
                .map(|(chat_id, _)| *chat_id)
        });
        if let Some(chat_id) = chat_id {
            self.set_live_flag(chat_id, msg_id, store::FLAG_VIEW_ONCE_OPENED, true);
        }
    }

    /// Marks an incoming voice note played, in memory and in
    /// the archive. The in-memory set drives the bubble's
    /// unplayed dot and heard waveform fill for this session;
    /// the stored flag ([`store::FLAG_PLAYED`]) is what the
    /// archive load seeds that set from after a restart, so a
    /// played note never presents as unplayed again: once
    /// played, it stays played. The voice counterpart of
    /// [`App::mark_view_once_opened`].
    pub(crate) fn mark_voice_played(&mut self, msg_id: u64) {
        if !self.media.played_voice.insert(msg_id) {
            return;
        }
        let chat_id = self.session.live.as_ref().and_then(|session| {
            session
                .messages
                .iter()
                .find(|(_, msgs)| msgs.iter().any(|(_, m)| m.id == msg_id))
                .map(|(chat_id, _)| *chat_id)
        });
        if let Some(chat_id) = chat_id {
            self.set_live_flag(chat_id, msg_id, store::FLAG_PLAYED, true);
        }
    }

    /// Handles a delete-for-everyone for one message: the native
    /// behaviour, the message is replaced by the placeholder.
    pub(crate) fn apply_revoke(
        &mut self,
        chat_id: u64,
        chat_jid: &str,
        msg_id: u64,
        protocol_id: &str,
    ) {
        // The protocol-id bookkeeping an upsert would have done,
        // so the flag write-through below finds the archive row
        // even for a message this session has not re-upserted.
        // The seed creates entries only for the rows it seeds,
        // so without this insert a message beyond the seed
        // window had no entry at all: the write-through and the
        // file removal both resolved through the map and
        // silently did nothing for exactly that population.
        // The sibling settled verbs (star, pin, keep)
        // record the ID the same way; delete-for-me keys its
        // work by it directly.
        self.session.protocol_ids.insert(msg_id, protocol_id.to_owned());
        let mut mirrored = false;
        if let Some(entry) = self.session.live.as_mut().and_then(|s| s.messages.get_mut(&chat_id)) {
            for (_, m) in entry.iter_mut() {
                if m.id == msg_id {
                    m.deleted = true;
                    m.body = "This message was deleted".to_owned();
                    m.reactions.clear();
                    mirrored = true;
                }
            }
        }
        self.set_live_flag(chat_id, msg_id, store::FLAG_DELETED, true);
        // The message's saved download and cached playback file
        // go with the revoke: every other
        // deletion verb takes the plaintext file with the row,
        // and a revoked message in a chat without a timer never
        // becomes expiry-due, so no later pass could reach the
        // file. This runs at the settled-event site only: a
        // revoke the server rejected restores the message
        // without ever landing here, so its files stay. The
        // removal keys by the event's own JID and protocol ID,
        // as delete-for-me keys its work, so it reaches a
        // message the mirror no longer retains and one the
        // seed never created an entry for alike.
        backend::remove_download_for_message(&backend::data_dir(), chat_jid, protocol_id);
        // The revoked message's own preview text is now the
        // placeholder: a revoke of the newest message moves
        // the chat row's preview to it, or the list keeps
        // showing the revoked text.
        if mirrored {
            self.refresh_preview_from_mirror(chat_id);
        }
        if !mirrored {
            // A revoke for a message beyond the mirror, in a
            // chat the mirror holds no row for at all, still
            // moves the preview: the archive recompute renders
            // the placeholder for the tombstoned row instead
            // of leaving its text on the row.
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

    /// Sends a composing/paused chat-state for the selected live
    /// chat, only in live mode and only when the state actually
    /// changed (no per-keystroke spam). Tracked per
    /// chat: switching chats mid-composing pauses the old chat
    /// instead of orphaning its indicator.
    pub(crate) fn set_typing(&mut self, typing: bool) {
        if !self.session.live_mode {
            return;
        }
        let chat_id = self.chatlist.selected_chat;
        if typing {
            if self.conversation.typing_sent_for == Some(chat_id) {
                return;
            }
            if let Some(old) = self.conversation.typing_sent_for.take() {
                self.send_typing_to(old, false);
            }
            self.conversation.typing_sent_for = Some(chat_id);
            self.send_typing_to(chat_id, true);
        } else if let Some(old) = self.conversation.typing_sent_for.take() {
            self.send_typing_to(old, false);
        }
    }

    pub(crate) fn send_typing_to(&mut self, chat_id: u64, typing: bool) {
        if let Some(jid) = self.session.live.as_ref().and_then(|s| s.jids.get(&chat_id).cloned()) {
            self.send_backend(BackendCommand::SetTyping { chat_jid: jid, typing });
        }
    }

    /// Sends a recording/paused chat-state for the selected live
    /// chat, the voice-note counterpart of [`App::set_typing`]
    /// with the same discipline: live mode only, only on an
    /// actual change, tracked per chat so a chat switch pauses
    /// the chat the recording state was sent to instead of
    /// orphaning its indicator.
    pub(crate) fn set_recording(&mut self, recording: bool) {
        if !self.session.live_mode {
            return;
        }
        let chat_id = self.chatlist.selected_chat;
        if recording {
            if self.conversation.recording_sent_for == Some(chat_id) {
                return;
            }
            if let Some(old) = self.conversation.recording_sent_for.take() {
                self.send_recording_to(old, false);
            }
            self.conversation.recording_sent_for = Some(chat_id);
            self.send_recording_to(chat_id, true);
        } else if let Some(old) = self.conversation.recording_sent_for.take() {
            self.send_recording_to(old, false);
        }
    }

    pub(crate) fn send_recording_to(&mut self, chat_id: u64, recording: bool) {
        if let Some(jid) = self.session.live.as_ref().and_then(|s| s.jids.get(&chat_id).cloned()) {
            self.send_backend(BackendCommand::SetRecording { chat_jid: jid, recording });
        }
    }
}

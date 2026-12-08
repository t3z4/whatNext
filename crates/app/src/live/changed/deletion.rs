//! Chat and message deletion adoption: deleted and cleared chats, delete-for-me and the matching restores. Split out of `changed.rs` under the module fences successor-swap pattern (see MODULES.md).

use super::*;

impl crate::state::App {
    /// Applies a chat deletion the server reported: the chat
    /// was deleted on the phone, or my own DeleteChat command
    /// was confirmed back (section 24: a whole-chat removal is
    /// destructive, so its local apply waits for the outcome;
    /// a DeleteChatFailed leaves the chat fully in place). The
    /// adoption is the removal itself, everywhere the chat
    /// exists locally: the chat list, the detached slot, the
    /// session mirror and its per-message helper entries, the
    /// pending receipt queue (receipts for a deleted chat must
    /// never go out), the parked composer state (a chat that
    /// later reappears under the same JID starts clean), and
    /// the archive rows. The event's own JID keys the archive
    /// deletion, so a chat that exists only in the archive is
    /// removed too. If the deleted chat was open, the selection
    /// moves to the first remaining chat, as a live start does.
    pub(crate) fn apply_chat_deleted(&mut self, chat_id: u64, chat_jid: &str) {
        // Per-message helper entries go first, while the mirror
        // still lists the messages they belong to.
        let helpers: Vec<(u64, Option<String>)> = self
            .session
            .live
            .as_ref()
            .and_then(|s| s.messages.get(&chat_id))
            .map(|msgs| {
                msgs.iter()
                    .map(|(_, m)| (m.id, self.session.protocol_ids.get(&m.id).cloned()))
                    .collect()
            })
            .unwrap_or_default();
        for (msg_id, protocol_id) in helpers {
            self.forget_live_message(chat_id, msg_id, protocol_id.as_deref());
        }
        // Message rows for this chat still queued in the
        // open batch leave the queue: the flush's message
        // step inserts by JID with no chat-row check, so a
        // queued row would be archived after the deletion
        // removed the chat (the queued chat upserts got
        // the same treatment at the flush).
        self.session.event_batch.store_writes.retain(|row| row.chat_jid != chat_jid);
        self.chatlist.preview_sources.remove(&chat_id);
        if let Some(session) = &mut self.session.live {
            session.messages.remove(&chat_id);
            session.invalidate_msg_index(chat_id);
            session.jids.remove(&chat_id);
            session.times.remove(&chat_id);
            session.engaged_chats.remove(&chat_id);
            if let Some(store) = &session.store {
                if store.delete_chat(chat_jid).unwrap_or(false) {
                    // The chat's archive rows are gone,
                    // starred ones included. A chat that
                    // existed only in the archive is in neither
                    // the roster nor the mirror, so nothing the
                    // Starred panel's memo folds witnessed the
                    // removal.
                    session.note_archive_starred_change();
                }
            }
        }
        // Media the user saved from this chat sits in the
        // downloads folder as plaintext files of their own: the
        // chat's deletion takes them too, or the messages would
        // survive their own deletion indefinitely. Chat exports
        // are not touched: an export is
        // a document the user deliberately created, and the
        // Storage page already discloses that exports are not
        // encrypted.
        backend::remove_downloads_for_chat(&backend::data_dir(), chat_jid);
        self.session.unread_live.remove(&chat_id);
        self.session.live_typing.remove(&chat_id);
        self.session.pending_notifications.retain(|n| n.chat_id != chat_id);
        self.chatlist.chats.retain(|c| c.id != chat_id);
        if self.conversation.detached_chat.as_ref().is_some_and(|c| c.id == chat_id) {
            self.conversation.detached_chat = None;
        }
        self.conversation.composer.chat_drafts.remove(&chat_id);
        self.conversation.composer.chat_parked.remove(&chat_id);
        if self.chatlist.selected_chat == chat_id {
            let next = self.chatlist.chats.first().map_or(0, |c| c.id);
            self.switch_composer_chat(chat_id, next);
            // The switch parked the deleted chat's composer
            // state under its id; a deleted chat keeps nothing.
            self.conversation.composer.chat_drafts.remove(&chat_id);
            self.conversation.composer.chat_parked.remove(&chat_id);
            self.chatlist.selected_chat = next;
            self.sync_conversation();
        }
        // The deleted chat's draft leaves the persisted set
        // with the chat, or a restart would resurrect it.
        let _ = self.persist_settings();
    }

    /// Applies a chat clearing the server reported (the chat
    /// was cleared on the phone, or my own clear command was
    /// confirmed back). A clear from another device needs no
    /// local behavior to mirror and nothing is sent back; the
    /// adoption is the removal of the cleared messages,
    /// everywhere they live locally: the session mirror, the
    /// per-message helper entries, and the archive rows. The
    /// chat itself stays: its row, its recorded activity stamp
    /// (its list position), and its settings (pin, mute,
    /// archive, disappearing timer) are exactly as they were,
    /// and its unread state is untouched (clearing asserts
    /// nothing about read state; a read change arrives as its
    /// own sync event). The clear's own terms are honored:
    /// messages stamped after the bound are not the clear's to
    /// remove, and starred messages survive unless the
    /// clearing device deleted them too. The event's own JID
    /// keys the archive deletion, so rows the mirror does not
    /// hold are cleared too.
    pub(crate) fn apply_chat_cleared(
        &mut self,
        chat_id: u64,
        chat_jid: &str,
        delete_starred: bool,
        last_message_timestamp: Option<i64>,
    ) {
        // Collect the doomed messages first (app id + protocol
        // id), while the mirror still lists them: the helper
        // cleanup below needs both.
        let doomed: Vec<(u64, Option<String>)> = self
            .session
            .live
            .as_ref()
            .and_then(|s| s.messages.get(&chat_id))
            .map(|msgs| {
                msgs.iter()
                    .filter(|(ts, m)| {
                        last_message_timestamp.is_none_or(|bound| *ts <= bound)
                            && (delete_starred || !m.starred)
                    })
                    .map(|(_, m)| (m.id, self.session.protocol_ids.get(&m.id).cloned()))
                    .collect()
            })
            .unwrap_or_default();
        // Queued message rows the clear removes leave the
        // batch queue, or the flush would archive them
        // after the clear deleted the chat's messages. The
        // doomed set above is the authority: it was built
        // from the mirror's current state on the clear's
        // own terms, while a queued row's own fields are
        // frozen at upsert time (its star can have flipped
        // since, and flags are resolved from the session
        // flag map at the flush, never from the queue).
        let doomed_pids: std::collections::HashSet<&str> =
            doomed.iter().filter_map(|(_, pid)| pid.as_deref()).collect();
        self.session
            .event_batch
            .store_writes
            .retain(|row| !(row.chat_jid == chat_jid && doomed_pids.contains(row.id.as_str())));
        if let Some(session) = &mut self.session.live {
            if let Some(msgs) = session.messages.get_mut(&chat_id) {
                let doomed_ids: std::collections::HashSet<u64> =
                    doomed.iter().map(|(id, _)| *id).collect();
                msgs.retain(|(_, m)| !doomed_ids.contains(&m.id));
            }
            // Positions shifted: the chat's index rebuilds on
            // its next lookup.
            session.invalidate_msg_index(chat_id);
        }
        let mut archive_starred_moved = false;
        let mut cleared_ids: Vec<String> = Vec::new();
        if let Some(session) = &self.session.live {
            if let Some(store) = &session.store {
                if !delete_starred {
                    // One source of truth for "starred" at
                    // clear time: the store clear spares
                    // rows by their ARCHIVE flags, so a star
                    // known only from a live upsert (held in the
                    // session flag map, not yet persisted) is
                    // flushed into the archive first. Without
                    // this, the mirror kept a message the
                    // archive deleted.
                    let starred: Vec<(String, i64)> = session
                        .messages
                        .get(&chat_id)
                        .map(|msgs| {
                            msgs.iter()
                                .filter(|(_, m)| m.starred)
                                .filter_map(|(_, m)| {
                                    let pid = self.session.protocol_ids.get(&m.id)?;
                                    let flags = session.flags.get(&m.id).copied().unwrap_or(0)
                                        | store::FLAG_STARRED;
                                    Some((pid.clone(), flags))
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    // The flush can hand the archive a starred
                    // row it did not hold yet (the star lived
                    // only in the session map), which is an
                    // archive starred-set change of its own
                    archive_starred_moved = !starred.is_empty();
                    for (pid, flags) in starred {
                        let _ = store.set_message_flags(chat_jid, &pid, flags);
                    }
                }
                // The deletion is keyed by the event's JID, so
                // it also removes rows the mirror never held;
                // with `delete_starred` those can be starred
                // rows with no session flag entry, invisible to
                // everything the Starred panel's memo folds
                let cleared =
                    store.delete_chat_messages(chat_jid, !delete_starred, last_message_timestamp);
                archive_starred_moved |= cleared.as_ref().is_ok_and(|ids| !ids.is_empty());
                cleared_ids = cleared.unwrap_or_default();
            }
        }
        if archive_starred_moved {
            if let Some(session) = &mut self.session.live {
                session.note_archive_starred_change();
            }
        }
        for (msg_id, protocol_id) in &doomed {
            self.forget_live_message(chat_id, *msg_id, protocol_id.as_deref());
            // A cleared message's saved download goes with it;
            // kept (starred) messages are
            // not in `doomed`, so their downloads stay, exactly
            // like their archive rows.
            if let Some(protocol_id) = protocol_id {
                backend::remove_download_for_message(&backend::data_dir(), chat_jid, protocol_id);
            }
        }
        // The store clear also removed rows the mirror never
        // held, which the loop above cannot name; their saved
        // downloads and cached playback files go too. Rows
        // the clear spared (kept starred rows,
        // rows past the bound) are not in the removed set, so
        // their files stay, like their rows.
        if !cleared_ids.is_empty() {
            let mirrored: std::collections::HashSet<&str> =
                doomed.iter().filter_map(|(_, pid)| pid.as_deref()).collect();
            let data_dir = backend::data_dir();
            for id in &cleared_ids {
                if !mirrored.contains(id.as_str()) {
                    backend::remove_download_for_message(&data_dir, chat_jid, id);
                }
            }
        }
        let mirror_empty = self
            .session
            .live
            .as_ref()
            .and_then(|s| s.messages.get(&chat_id))
            .is_none_or(|msgs| msgs.is_empty());
        if mirror_empty && (!doomed.is_empty() || !cleared_ids.is_empty()) {
            // The mirror holds none of the chat's messages
            // (they live beyond the seed window), so the
            // mirror refresh has nothing to recompute from;
            // the archive's survivors (rows past the bound,
            // kept starred rows) are the preview's source.
            self.refresh_preview_from_archive(chat_id);
            if self.chatlist.selected_chat == chat_id {
                self.sync_conversation();
            }
        } else if !doomed.is_empty() {
            self.refresh_preview_from_mirror(chat_id);
            if self.chatlist.selected_chat == chat_id {
                self.sync_conversation();
            }
        }
    }

    /// Applies a delete-for-me: the server reported it (one
    /// message deleted for the account on the phone), or my own
    /// delete-for-me action applied it locally ahead of its
    /// command (section 24, the revoke precedent). Nothing is
    /// sent back from here; the adoption is the removal of
    /// exactly that
    /// message: from the session mirror, from its per-message
    /// helper entries, and from the archive. The store
    /// deletion is keyed by the event's own JID and protocol
    /// ID, so a row the mirror does not hold is removed too.
    /// Neighbouring messages, the chat, and its settings are
    /// untouched.
    pub(crate) fn apply_message_deleted_for_me(
        &mut self,
        chat_id: u64,
        chat_jid: &str,
        msg_id: u64,
        protocol_id: &str,
    ) {
        // A queued write of this very message leaves the
        // batch queue, or the flush would archive it after
        // the deletion below removed it.
        self.session
            .event_batch
            .store_writes
            .retain(|row| !(row.chat_jid == chat_jid && row.id.as_str() == protocol_id));
        let mut removed_newest = false;
        let mut mirror_had_rows = false;
        if let Some(msgs) = self.session.live.as_mut().and_then(|s| s.messages.get_mut(&chat_id)) {
            mirror_had_rows = !msgs.is_empty();
            if let Some(pos) = msgs.iter().position(|(_, m)| m.id == msg_id) {
                // Inside a batch the vec is in arrival order
                // (the sort is deferred), so position says
                // nothing about newest: the removed message
                // is the preview's source when no row carries
                // a later stamp.
                let removed_ts = msgs[pos].0;
                removed_newest = msgs.iter().all(|(ts, _)| *ts <= removed_ts);
                msgs.remove(pos);
            }
        }
        let mut archive_row_deleted = false;
        if let Some(session) = &self.session.live {
            if let Some(store) = &session.store {
                archive_row_deleted = store.delete_message(chat_jid, protocol_id).unwrap_or(false);
            }
        }
        if archive_row_deleted {
            // The deleted row may be a starred message the
            // mirror no longer retains: it has no session flag
            // entry, so nothing the Starred panel's memo folds
            // witnessed its archive row leaving.
            if let Some(session) = &mut self.session.live {
                session.note_archive_starred_change();
            }
        }
        // The message's saved download, if any, goes with it
        backend::remove_download_for_message(&backend::data_dir(), chat_jid, protocol_id);
        self.forget_live_message(chat_id, msg_id, Some(protocol_id));
        if removed_newest {
            self.refresh_preview_from_mirror(chat_id);
        } else if !mirror_had_rows && archive_row_deleted {
            // The mirror holds none of the chat's messages
            // (they live beyond the seed window), so it cannot
            // say whether the deleted row was the preview's
            // source; the archive's survivors can.
            self.refresh_preview_from_archive(chat_id);
        }
        if self.chatlist.selected_chat == chat_id {
            self.sync_conversation();
        }
    }

    /// Rolls a chat action back after a ChatActionFailed: the
    /// fields the failed action owns (archive, pin, or the mute
    /// pair) return to the snapshot taken when the action was
    /// sent, in the mirror and the archive alike. Fields other
    /// actions own are untouched, so a settled sibling action
    /// keeps its state.
    pub(crate) fn restore_chat_action(
        &mut self,
        chat_id: u64,
        group: &str,
        snapshot: (bool, bool, bool, i64),
    ) {
        let (archived, pinned, muted, mute_until) = snapshot;
        let until = u64::try_from(mute_until).unwrap_or(0);
        // The archive and pin groups own filter inputs, so a
        // rollback that flips one back is a roster change like
        // the change it undoes; the mute group owns
        // none.
        let mut flipped = false;
        if let Some(c) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
            match group {
                "archive" => {
                    flipped = c.archived != archived;
                    c.archived = archived;
                }
                "pin" => {
                    flipped = c.pinned != pinned;
                    c.pinned = pinned;
                }
                _ => {
                    c.muted = muted;
                    c.mute_until = until;
                }
            }
        }
        if flipped {
            if let Some(session) = &mut self.session.live {
                session.note_roster_change();
            }
        }
        if let Some(c) = self.conversation.detached_chat.as_mut().filter(|c| c.id == chat_id) {
            match group {
                "archive" => c.archived = archived,
                "pin" => c.pinned = pinned,
                _ => {
                    c.muted = muted;
                    c.mute_until = until;
                }
            }
        }
        self.persist_chat_row(chat_id);
    }

    /// Puts a message back after a DeleteForMeFailed: the
    /// delete never reached the server, so the message is still
    /// the account's. Its archived row is written back first;
    /// then the session mirror re-adopts it with the helper
    /// entries its upsert would have built (media refs,
    /// thumbnails, mentions, flags, protocol bookkeeping), the
    /// row preview is recomputed, and the open conversation
    /// re-syncs. The message's saved download, removed by the
    /// optimistic apply, is not restored: it is a local copy of
    /// media the message still names, fetchable again.
    pub(crate) fn restore_deleted_for_me(
        &mut self,
        chat_id: u64,
        row: &backend::LiveMessage,
        flags: i64,
    ) {
        if let Some(session) = &self.session.live {
            if let Some(store) = &session.store {
                if let Err(error) = store.upsert_message(row, flags) {
                    self.surface_archive_write_failure(&error);
                }
            }
        }
        let msg_id = message_id(&row.chat_jid, &row.id);
        if let Some(session) = &mut self.session.live {
            if let Some(reference) = &row.photo_ref {
                session.photo_refs.insert(msg_id, reference.clone());
            }
            if let Some(reference) = &row.voice_ref {
                session.voice_refs.insert(msg_id, reference.clone());
            }
            if let Some(reference) = &row.video_ref {
                session.video_refs.insert(msg_id, reference.clone());
            }
            if let Some(thumb) = &row.video_thumbnail {
                session.put_video_thumb(msg_id, thumb.clone());
            }
            if let Some(reference) = &row.poster_ref {
                session.poster_refs.insert(msg_id, reference.clone());
            }
            if let (Some(w), Some(h)) = (row.video_width, row.video_height) {
                session.video_dims.insert(msg_id, (w, h));
            }
            if let Some(reference) = &row.sticker_ref {
                session.sticker_refs.insert(msg_id, reference.clone());
            }
            if let Some(thumb) = &row.photo_thumbnail {
                session.put_photo_thumb(msg_id, thumb.clone());
            }
            if let Some(reference) = &row.document_ref {
                session.document_refs.insert(msg_id, reference.clone());
            }
            if let Some(thumb) = &row.document_thumbnail {
                session.document_thumbs.insert(msg_id, thumb.clone());
            }
            if row.gif_playback {
                session.gif_videos.insert(msg_id);
            }
            if row.sticker_animated || row.sticker_lottie {
                session.sticker_anim.insert(msg_id, (row.sticker_animated, row.sticker_lottie));
            }
            if let Some(thumb) = &row.sticker_thumbnail {
                session.sticker_thumbs.insert(msg_id, thumb.clone());
            }
            if let Some(thumb) = &row.location_thumbnail {
                session.location_thumbs.insert(msg_id, thumb.clone());
            }
            if let Some(thumb) = row.link_preview.as_ref().and_then(|p| p.thumbnail.as_ref()) {
                session.preview_thumbs.insert(msg_id, thumb.clone());
            }
            if row.view_once {
                session.view_once_ids.insert(msg_id);
            }
            if let (Some(jid), Some(name)) = (&row.sender_jid, &row.sender_verified_name) {
                session.verified_names.insert(jid.clone(), name.clone());
                session.verified_checked.insert(jid.clone());
            }
            if let (Some(jid), Some(level)) = (&row.sender_jid, &row.sender_verified_level) {
                session.verified_levels.insert(jid.clone(), level.clone());
            }
            if !row.mentions.is_empty() {
                session.message_mentions.insert(msg_id, row.mentions.clone());
            }
            if flags != 0 {
                session.flags.insert(msg_id, flags);
            }
            let entry = session.messages.entry(chat_id).or_default();
            let mut restored_expires = None;
            if !entry.iter().any(|(_, m)| m.id == msg_id) {
                let restored = to_message_with_flags(row, flags);
                restored_expires = Some(restored.expires_at);
                entry.push((row.timestamp, restored));
                entry.sort_by_key(|(ts, _)| *ts);
                // The vec changed shape and order: rebuild the
                // position index from the final vec.
                session.rebuild_msg_index(chat_id);
            }
            // The restored row's expiry rejoins the ephemeral
            // index with it.
            if let Some(expires_at) = restored_expires {
                session.seed_ephemeral(chat_id, msg_id, expires_at);
            }
        }
        self.session.protocol_ids.insert(msg_id, row.id.clone());
        if let Some(jid) = &row.sender_jid {
            self.note_sender_jid(msg_id, jid);
        }
        self.refresh_preview_from_mirror(chat_id);
        if self.chatlist.selected_chat == chat_id {
            self.sync_conversation();
        }
    }
}

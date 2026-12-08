//! Helpers for `App::apply_message_upsert`, split out of
//! `upsert.rs` under RIF-129: each helper is one leg of the
//! filing, and the orchestrator in `upsert.rs` calls them
//! in the original order. No behavior change.

use super::*;

use crate::state::{App, ChatListState, ConversationState, SessionState};

/// What one session filing hands back to the orchestrator:
/// whether a genuinely new incoming message arrived,
/// whether the placed row is a tombstone, and any archive
/// write failure to surface after the session borrow ends.
pub(crate) struct SessionUpsertOutcome {
    pub(crate) new_incoming: bool,
    pub(crate) placed_deleted: bool,
    pub(crate) archive_write_error: Option<store::StoreError>,
}

pub(crate) fn file_message_refs(
    session: &mut LiveSession,
    live: &LiveMessage,
    chat_id: u64,
    msg_id: u64,
) {
    if let Some(server_id) = live.server_id {
        session.server_ids.insert((chat_id, server_id), msg_id);
    }
    if let Some(reference) = &live.photo_ref {
        session.photo_refs.insert(msg_id, reference.clone());
    }
    if let Some(reference) = &live.voice_ref {
        session.voice_refs.insert(msg_id, reference.clone());
    }
    if let Some(reference) = &live.video_ref {
        session.video_refs.insert(msg_id, reference.clone());
    }
    if let Some(thumb) = &live.video_thumbnail {
        session.put_video_thumb(msg_id, thumb.clone());
    }
    if let Some(reference) = &live.poster_ref {
        session.poster_refs.insert(msg_id, reference.clone());
    }
    if let (Some(w), Some(h)) = (live.video_width, live.video_height) {
        session.video_dims.insert(msg_id, (w, h));
    }
    if let Some(reference) = &live.sticker_ref {
        session.sticker_refs.insert(msg_id, reference.clone());
    }
    if let Some(thumb) = &live.photo_thumbnail {
        session.put_photo_thumb(msg_id, thumb.clone());
    }
    if let Some(reference) = &live.document_ref {
        session.document_refs.insert(msg_id, reference.clone());
    }
    if let Some(thumb) = &live.document_thumbnail {
        session.document_thumbs.insert(msg_id, thumb.clone());
    }
    if live.gif_playback {
        session.gif_videos.insert(msg_id);
    }
    if live.sticker_animated || live.sticker_lottie {
        session.sticker_anim.insert(msg_id, (live.sticker_animated, live.sticker_lottie));
    }
    if let Some(thumb) = &live.sticker_thumbnail {
        session.sticker_thumbs.insert(msg_id, thumb.clone());
    }
    if let Some(thumb) = &live.location_thumbnail {
        session.location_thumbs.insert(msg_id, thumb.clone());
    }
    if let Some(thumb) = live.link_preview.as_ref().and_then(|p| p.thumbnail.as_ref()) {
        session.preview_thumbs.insert(msg_id, thumb.clone());
    }
    if live.view_once {
        session.view_once_ids.insert(msg_id);
    }
    if let (Some(jid), Some(name)) = (&live.sender_jid, &live.sender_verified_name) {
        session.verified_names.insert(jid.clone(), name.clone());
        session.verified_checked.insert(jid.clone());
    }
    if let (Some(jid), Some(level)) = (&live.sender_jid, &live.sender_verified_level) {
        session.verified_levels.insert(jid.clone(), level.clone());
    }
    if !live.mentions.is_empty() {
        session.message_mentions.insert(msg_id, live.mentions.clone());
    }
    // The sender's resolved name joins the name
    // directory under the sender's JID and under every
    // counterpart form the session knows for them,
    // so a mention of this sender
    // resolves under whichever form it carries.
    if let (Some(jid), Some(name)) = (&live.sender_jid, &live.sender) {
        if !name.is_empty() && !is_unresolved_identifier(name) {
            session.insert_name_all_forms(jid, name);
        }
    }
}

pub(crate) fn resolve_message_flags(
    session: &mut LiveSession,
    conversation: &mut ConversationState,
    live: &LiveMessage,
    msg_id: u64,
) -> i64 {
    let mut flags = session.flags.get(&msg_id).copied().unwrap_or(0);
    if live.starred {
        flags |= store::FLAG_STARRED;
    }
    if live.pinned {
        flags |= store::FLAG_PINNED_MESSAGE;
    }
    // Keep state lives only in the archive's flag
    // word: a backend copy never carries it, so when
    // the resolved word lacks the keep bit (the
    // session map has no entry for this message, or
    // only a partial one: a server star or pin report
    // for an unmirrored message creates an entry
    // holding just that bit), a re-upsert of a kept
    // disappearing message would place it as unkept
    // with its own past expiry and the expiry tick
    // would delete the archive row the store's own
    // expiry pass exempts (items 101/103). Fold the
    // stored keep bit in.
    if flags & store::FLAG_KEPT == 0 && live.expires_at != 0 {
        if let Some(store) = &session.store {
            if let Ok(stored) = store.message_flags(&live.chat_jid, &live.id) {
                flags |= stored & store::FLAG_KEPT;
            }
        }
    }
    // The deleted bit folds the same way:
    // a message revoked in a previous session carries
    // its tombstone only in the archive's flag word,
    // so a re-upsert whose session entry is absent or
    // partial would otherwise place the row live and
    // quote its body in the preview again.
    if flags & store::FLAG_DELETED == 0 {
        if let Some(store) = &session.store {
            if let Ok(stored) = store.message_flags(&live.chat_jid, &live.id) {
                flags |= stored & store::FLAG_DELETED;
            }
        }
    }
    // A server copy already carrying the state a pending
    // star or pin change was aiming at settles that
    // change: the backend accepted it, so a failure
    // report arriving later for it must not roll anything
    // back. A copy showing neither state settles nothing
    // (it may predate the change). No event reports a
    // message pin adopted elsewhere, so this adoption is
    // the pin's only confirmation path.
    if live.starred && conversation.pending_stars.get(&msg_id) == Some(&false) {
        conversation.pending_stars.remove(&msg_id);
    }
    if live.pinned && conversation.pending_pins.get(&msg_id) == Some(&false) {
        conversation.pending_pins.remove(&msg_id);
    }
    if flags != session.flags.get(&msg_id).copied().unwrap_or(0) {
        if flags == 0 {
            // Same rule as `set_live_flag`: the flag map
            // holds only messages that carry flags.
            session.flags.remove(&msg_id);
        } else {
            session.flags.insert(msg_id, flags);
        }
    }
    flags
}

pub(crate) fn write_message_archive(
    session: &mut LiveSession,
    event_batch: &mut EventBatch,
    live: &LiveMessage,
    flags: i64,
) -> Option<store::StoreError> {
    let mut archive_write_error = None;
    if session.store.is_some() {
        if event_batch.active {
            // Deferred to the batch flush, which writes
            // every queued upsert in one transaction; the
            // flags are resolved there, not captured here.
            // A message the flush's own trim drains before
            // the write step resolves from the trim's
            // flag snapshot instead.
            event_batch.store_writes.push(live.clone());
        } else if let Some(store) = &session.store {
            if let Err(error) = store.upsert_message(live, flags) {
                archive_write_error = Some(error);
            }
        }
    }
    archive_write_error
}

pub(crate) fn note_chat_stamp(
    session: &mut LiveSession,
    live: &LiveMessage,
    chat_id: u64,
    prev_activity: Option<i64>,
) {
    session.jids.entry(chat_id).or_insert_with(|| live.chat_jid.clone());
    // Monotonic, like the archive's stamp and the
    // chat upsert's (see apply_chat_upsert): filing
    // an older message must not move the stamp back.
    let stamp = prev_activity.map_or(live.timestamp, |prev| prev.max(live.timestamp));
    session.times.insert(chat_id, stamp);
}

pub(crate) fn locate_existing_rows(
    session: &mut LiveSession,
    protocol_ids: &HashMap<u64, String>,
    live: &LiveMessage,
    chat_id: u64,
    msg_id: u64,
) -> (Option<usize>, Option<u64>) {
    // One position lookup serves the poll merge, the
    // delivery merge and the placement below: scanning
    // the chat's vec separately for each would make
    // filing a history burst quadratic per chat. Nothing
    // mutates the vec between here and the
    // placement, so the position stays valid.
    let existing_pos = session.message_position(chat_id, msg_id);
    // The synthetic ID of a Failed echo bound to this
    // upsert's protocol ID, when one exists: the send
    // was reported failed (unconfirmed) and this upsert
    // is the evidence it landed after all, so the echo
    // reconciles with this row instead of duplicating
    // it. Found by walking this chat's rows (bounded by
    // the retention window) and checking the rare Failed
    // rows against the binding map: the map itself holds
    // an entry per filed message, so scanning IT per
    // outgoing upsert made filing a burst quadratic in
    // the map's size.
    let failed_bound_id: Option<u64> = if live.from_me {
        session.messages.get(&chat_id).and_then(|rows| {
            rows.iter()
                .filter(|(_, m)| m.delivery == Some(Delivery::Failed) && m.is_mine())
                .find(|(_, m)| protocol_ids.get(&m.id).is_some_and(|p| p == &live.id))
                .map(|(_, m)| m.id)
        })
    } else {
        None
    };
    (existing_pos, failed_bound_id)
}

pub(crate) fn collapse_duplicate_echo(
    session: &mut LiveSession,
    preview_sources: &mut HashMap<u64, (i64, u64, Option<String>)>,
    sender_jids: &HashMap<u64, String>,
    chat_id: u64,
    msg_id: u64,
    mut existing_pos: Option<usize>,
    failed_bound_id: Option<u64>,
) -> Option<usize> {
    // Duplicate collapse: the confirmed row for this
    // protocol ID is already filed (existing_pos), and a
    // Failed echo bound to the same ID still sits under
    // its synthetic ID. The echo is the same message in
    // an unconfirmed state, so it goes; the index is
    // rebuilt over the final vec and the confirmed row's
    // position is looked up again on the rebuilt index.
    if existing_pos.is_some() {
        if let Some(bound_id) = failed_bound_id.filter(|bound_id| *bound_id != msg_id) {
            let dup_pos = session.messages.get(&chat_id).and_then(|rows| {
                rows.iter().position(|(_, m)| {
                    m.id == bound_id && m.delivery == Some(Delivery::Failed) && m.is_mine()
                })
            });
            if let Some(dup_pos) = dup_pos {
                let removed = session.messages.get_mut(&chat_id).map(|rows| rows.remove(dup_pos));
                if let Some((_, removed_msg)) = removed {
                    session.note_ephemeral(chat_id, removed_msg.id, removed_msg.expires_at, 0);
                    session.rebuild_msg_index(chat_id);
                    crate::state::App::retarget_preview_source(
                        preview_sources,
                        sender_jids,
                        chat_id,
                        removed_msg.id,
                        session.messages.get(&chat_id),
                    );
                    existing_pos = session.message_position(chat_id, msg_id);
                }
            }
        }
    }
    existing_pos
}

pub(crate) fn convert_and_merge_redelivery(
    rows: &[(i64, Message)],
    live: &LiveMessage,
    flags: i64,
    existing_pos: Option<usize>,
) -> (Message, bool) {
    let mut converted = to_message_with_flags(live, flags);
    let placed_deleted = super::comment::borrow_comment_quote(&mut converted, rows);
    // A poll creation re-delivered (history sync, a
    // receipt-driven re-upsert) carries zero counts and no
    // ballots: keep the tallies the mirror has already
    // aggregated, the same merge the archive write applies.
    if let MessageKind::Poll { options: new_options, my_votes: new_mine, .. } = &mut converted.kind
    {
        if let Some((_, old)) = existing_pos.and_then(|pos| rows.get(pos)) {
            if let MessageKind::Poll { options: old_options, my_votes: old_mine, .. } = &old.kind {
                if old_options.len() == new_options.len() {
                    for (new, old_count) in new_options.iter_mut().zip(old_options.iter()) {
                        new.1 = old_count.1;
                    }
                    *new_mine = old_mine.clone();
                }
            }
        }
    }
    // Reactions merge like polls: a re-delivered
    // creation (history sync, a receipt-driven
    // re-upsert) carries no reactions, because
    // reactions arrive as their own updates, so letting
    // its empty summary replace the row would erase
    // every reaction the mirror has collected. A copy
    // that states a summary (a channel aggregate) wins;
    // silence keeps the known counts.
    if converted.reactions.is_empty() {
        if let Some((_, old)) = existing_pos.and_then(|pos| rows.get(pos)) {
            if !old.reactions.is_empty() {
                converted.reactions = old.reactions.clone();
            }
        }
    }
    // Delivery merges monotonically across re-upserts,
    // the same discipline as the poll tallies above: a
    // re-delivered copy carries at best the state its
    // payload states, and a Read the receipts already
    // proved must never fall back to a lesser tick.
    if converted.delivery.is_some() {
        if let Some((_, old)) = existing_pos.and_then(|pos| rows.get(pos)) {
            let rank = |d: Delivery| match d {
                Delivery::Failed | Delivery::Sending => 0,
                Delivery::Sent => 1,
                Delivery::Delivered => 2,
                Delivery::Read => 3,
            };
            if let (Some(new_d), Some(old_d)) = (converted.delivery, old.delivery) {
                if rank(old_d) > rank(new_d) {
                    converted.delivery = Some(old_d);
                }
            }
        }
    }
    (converted, placed_deleted)
}

pub(crate) fn find_retiring_echo(
    rows: &[(i64, Message)],
    live: &LiveMessage,
    converted: &Message,
    failed_bound_id: Option<u64>,
) -> Option<usize> {
    // Replace a pending local echo of this outgoing message.
    // Text echoes match on body; media echoes match on kind,
    // because their display bodies legitimately differ
    // between the echo and the backend upsert (a sticker
    // echoes as "Sticker" but upserts as "[sticker]", so
    // body matching could never retire it).
    // Oldest-first, so quick repeats retire in send order.
    if live.from_me {
        rows.iter().position(|(_, m)| {
            // A Sending echo retires by content, as
            // before. A Failed echo retires only when it
            // is the echo bound to THIS protocol ID: its
            // failure was unconfirmed, and this upsert is
            // the confirmation, so the upsert takes its
            // slot instead of filing a second row.
            // Comment parentage must match too, or a body match retires the wrong send.
            (m.delivery == Some(Delivery::Sending)
                || (Some(m.id) == failed_bound_id && m.delivery == Some(Delivery::Failed)))
                && m.comment_parent == converted.comment_parent
                && (m.body == live.body
                    || (!matches!(converted.kind, MessageKind::Text)
                        && std::mem::discriminant(&m.kind)
                            == std::mem::discriminant(&converted.kind)))
        })
    } else {
        None
    }
}

pub(crate) fn ensure_preview_memo(
    rows: &[(i64, Message)],
    preview_sources: &mut HashMap<u64, (i64, u64, Option<String>)>,
    sender_jids: &HashMap<u64, String>,
    chat_id: u64,
) -> Option<(i64, u64, Option<String>)> {
    // The memoized preview source, maintained across the
    // placement below: an absent entry is computed once.
    if let std::collections::hash_map::Entry::Vacant(slot) = preview_sources.entry(chat_id) {
        if let Some((ts, m)) = rows.iter().max_by_key(|(ts, _)| *ts) {
            slot.insert((*ts, m.id, sender_jids.get(&m.id).cloned()));
        }
    }
    // Rows also arrive by direct append (echoes and system
    // rows via push_message), which no placement maintains
    // the memo for: an appended row stamped at or past the
    // memo's stamp is the selection (last among ties), so
    // adopt it before the judgment below reads the memo.
    let prev_source = match preview_sources.get(&chat_id).cloned() {
        Some((cts, cid, cjid)) => match rows.last() {
            Some((lts, lm)) if *lts > cts || (*lts == cts && lm.id != cid) => {
                Some((*lts, lm.id, sender_jids.get(&lm.id).cloned()))
            }
            _ => Some((cts, cid, cjid)),
        },
        None => None,
    };
    prev_source
}

pub(crate) fn place_converted_row(
    session: &mut LiveSession,
    chat_id: u64,
    msg_id: u64,
    live: &LiveMessage,
    converted: Message,
    existing_pos: Option<usize>,
    echo_pos: Option<usize>,
) -> (bool, Option<(u64, u64)>, u64) {
    let entry = session.messages.entry(chat_id).or_default();
    let mut replaced_expires = 0;
    let mut retired_echo: Option<(u64, u64)> = None;
    let mut is_new_push = false;
    if let Some(pos) = existing_pos {
        // The exact-ID row is authoritative: since
        // echoes are filed under the send's protocol
        // ID, the confirming upsert lands here, and a
        // content-matched echo of a different send
        // must not be retired in its place.
        replaced_expires = entry[pos].1.expires_at;
        entry[pos] = (live.timestamp, converted);
    } else if let Some(pos) = echo_pos {
        // The echo's local ID gives its slot to the real
        // message: the index follows the swap, so the
        // slot keeps exactly one faithful entry.
        let echo_msg_id = entry[pos].1.id;
        let echo_expires = entry[pos].1.expires_at;
        entry[pos] = (live.timestamp, converted);
        retired_echo = Some((echo_msg_id, echo_expires));
        if let Some(index) = session.msg_index.get_mut(&chat_id) {
            index.remove(&echo_msg_id);
            index.insert(msg_id, pos);
        }
    } else {
        entry.push((live.timestamp, converted));
        is_new_push = true;
        // The push appends without moving any other
        // row, so the new row's position can join the
        // index at once: the next upsert for this chat
        // (a receipt, a redelivery) finds it in O(1)
        // instead of scanning.
        session.msg_index.entry(chat_id).or_default().insert(msg_id, entry.len() - 1);
    }

    (is_new_push, retired_echo, replaced_expires)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn finalize_placement(
    session: &mut LiveSession,
    event_batch: &mut EventBatch,
    chat_id: u64,
    msg_id: u64,
    is_new_push: bool,
    live: &LiveMessage,
    placed_delivery: Option<Delivery>,
    retired_echo: Option<(u64, u64)>,
    replaced_expires: u64,
    placed_expires: u64,
) -> bool {
    let new_incoming = is_new_push && !live.from_me;
    if event_batch.active {
        // Sorted once when the batch finishes. In-batch
        // readers of this vec look messages up by ID or
        // by minimum timestamp, never by position, so the
        // deferral cannot change what they find.
        event_batch.unsorted_chats.insert(chat_id);
        if let Some(d) = placed_delivery {
            event_batch.record_delivery(msg_id, backend_delivery(d));
        }
    } else {
        if let Some(entry) = session.messages.get_mut(&chat_id) {
            entry.sort_by_key(|(ts, _)| *ts);
        }
        // The sort may have moved rows: rebuild the
        // chat's position index from the final order
        // (the entry borrow ends here, before the
        // rebuild takes the session again).
        session.rebuild_msg_index(chat_id);
        // The placement may have grown the vec past
        // the retention window: trim after
        // the sort, so the rows that leave are the
        // oldest by position, not by arrival.
        session.trim_chat_window(chat_id, None);
    }
    // The ephemeral index follows the placement: a retired
    // echo's entry goes, the placed message's names its expiry.
    if let Some((echo_msg_id, echo_expires)) = retired_echo {
        session.note_ephemeral(chat_id, echo_msg_id, echo_expires, 0);
    }
    session.note_ephemeral(chat_id, msg_id, replaced_expires, placed_expires);
    new_incoming
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn select_preview_source_after(
    session: &LiveSession,
    preview_sources: &mut HashMap<u64, (i64, u64, Option<String>)>,
    chat_id: u64,
    prev_source: Option<(i64, u64, Option<String>)>,
    live: &LiveMessage,
    msg_id: u64,
    is_new_push: bool,
    retired_echo: Option<(u64, u64)>,
) {
    // The placed row is the preview's source exactly when
    // it is the row the shared selection names after this
    // placement: a newer stamp, or a tied stamp when the
    // row landed after the old source (a fresh push appends
    // last; a re-upsert of the source, or the retirement
    // of the echo that was the source, keeps the slot).
    let source_after = match prev_source {
        None => (live.timestamp, msg_id, live.sender_jid.clone()),
        Some((cts, cid, cjid)) => {
            if live.timestamp > cts
                || (live.timestamp == cts
                    && (is_new_push
                        || cid == msg_id
                        || retired_echo.is_some_and(|(echo_id, _)| echo_id == cid)))
            {
                (live.timestamp, msg_id, live.sender_jid.clone())
            } else if retired_echo.is_some_and(|(echo_id, _)| echo_id == cid) {
                // The retired echo was the source and the
                // confirmed row stamps lower: the memo must
                // name a living row, so it follows the shared
                // selection instead of keeping the dead entry.
                // The selection is read here, from the
                // post-placement mirror, only on this leg:
                // computing it for every placement made each
                // upsert scan the chat's whole retained vec,
                // and a paged chat retains without bound. The
                // stable sort keeps tied rows in placement
                // order and the trim drains the oldest.
                session
                    .messages
                    .get(&chat_id)
                    .and_then(|rows| {
                        rows.iter().max_by_key(|(ts, _)| *ts).map(|(ts, m)| (*ts, m.id, None))
                    })
                    .unwrap_or((live.timestamp, msg_id, live.sender_jid.clone()))
            } else {
                (cts, cid, cjid)
            }
        }
    };
    preview_sources.insert(chat_id, source_after);
}

/// Files one upsert into the live session: refs, flags,
/// archive write, stamp, dedup, conversion, placement,
/// and the preview memo, in the original order.
pub(crate) fn upsert_into_session(
    session_state: &mut SessionState,
    chatlist: &mut ChatListState,
    conversation: &mut ConversationState,
    live: &LiveMessage,
    chat_id: u64,
    prev_activity: Option<i64>,
) -> SessionUpsertOutcome {
    let Some(session) = &mut session_state.live else {
        return SessionUpsertOutcome {
            new_incoming: false,
            placed_deleted: false,
            archive_write_error: None,
        };
    };
    let msg_id = message_id(&live.chat_jid, &live.id);
    file_message_refs(session, live, chat_id, msg_id);
    let flags = resolve_message_flags(session, conversation, live, msg_id);
    let archive_write_error =
        write_message_archive(session, &mut session_state.event_batch, live, flags);
    note_chat_stamp(session, live, chat_id, prev_activity);
    let (existing_pos, failed_bound_id) =
        locate_existing_rows(session, &session_state.protocol_ids, live, chat_id, msg_id);
    let existing_pos = collapse_duplicate_echo(
        session,
        &mut chatlist.preview_sources,
        &session_state.sender_jids,
        chat_id,
        msg_id,
        existing_pos,
        failed_bound_id,
    );
    let rows: &[(i64, Message)] = session.messages.get(&chat_id).map(Vec::as_slice).unwrap_or(&[]);
    let (converted, placed_deleted) = convert_and_merge_redelivery(rows, live, flags, existing_pos);
    let echo_pos = find_retiring_echo(rows, live, &converted, failed_bound_id);
    let placed_delivery = converted.delivery;
    let placed_expires = converted.expires_at;
    let prev_source = ensure_preview_memo(
        rows,
        &mut chatlist.preview_sources,
        &session_state.sender_jids,
        chat_id,
    );
    let (is_new_push, retired_echo, replaced_expires) =
        place_converted_row(session, chat_id, msg_id, live, converted, existing_pos, echo_pos);
    let new_incoming = finalize_placement(
        session,
        &mut session_state.event_batch,
        chat_id,
        msg_id,
        is_new_push,
        live,
        placed_delivery,
        retired_echo,
        replaced_expires,
        placed_expires,
    );
    select_preview_source_after(
        session,
        &mut chatlist.preview_sources,
        chat_id,
        prev_source,
        live,
        msg_id,
        is_new_push,
        retired_echo,
    );
    SessionUpsertOutcome { new_incoming, placed_deleted, archive_write_error }
}

/// Whether this upsert is not a conversation message at
/// all: a status post, or a broadcast-list message.
pub(crate) fn ignores_broadcast_message(live: &LiveMessage) -> bool {
    if live.chat_jid == "status@broadcast" {
        // A status post is not a message in a conversation
        // (the backend drops these at translation; this is
        // the same rule at the app boundary, so no source
        // can file one as a fake DM): no mirror row, no
        // archive write, no unread, no notification. The
        // Updates feed round owns received statuses.
        return true;
    }
    if live.chat_jid.ends_with("@broadcast") {
        // A broadcast list message is not a conversation
        // message either (the backend drops these at
        // translation; the same rule at the app boundary):
        // broadcast lists are not openable conversations
        // on a linked device, so nothing files, archives,
        // or notifies for one.
        return true;
    }
    false
}

pub(crate) fn note_upsert_protocol(
    app: &mut App,
    live: &LiveMessage,
    chat_id: u64,
    new_incoming: bool,
) -> u64 {
    // Protocol-id bookkeeping (receipts, reactions, read marks).
    // Read-by-action: a new incoming message queues for a read
    // receipt even when its chat is the one on screen. Arrival
    // alone never sends the receipt; the queue drains only
    // after a real user action (see `note_read_engagement`).
    let app_msg_id = message_id(&live.chat_jid, &live.id);
    app.session.protocol_ids.insert(app_msg_id, live.id.clone());
    if let Some(jid) = &live.sender_jid {
        app.note_sender_jid(app_msg_id, jid);
    }
    if new_incoming {
        app.session.unread_live.entry(chat_id).or_default().push(live.id.clone());
    }
    app_msg_id
}

pub(crate) fn ensure_chat_row_for_upsert(
    app: &mut App,
    live: &LiveMessage,
    chat_id: u64,
    placed_deleted: bool,
) {
    app.unarchive_on_incoming(live, chat_id);
    // Keep the chat list preview in step even without a ChatUpsert.
    if !app.chatlist.chats.iter().any(|c| c.id == chat_id) {
        app.apply_chat_upsert(&LiveChat {
            jid: live.chat_jid.clone(),
            title: live.sender.clone().unwrap_or_else(|| "Live chat".to_owned()),
            kind: if live.chat_jid.ends_with("@g.us") {
                LiveChatKind::Group
            } else if live.chat_jid.ends_with("@newsletter") {
                LiveChatKind::Channel
            } else {
                LiveChatKind::Dm
            },
            preview: if placed_deleted {
                "This message was deleted".to_owned()
            } else {
                glanceable_text(live)
            },
            preview_sender: if live.chat_jid.ends_with("@g.us") && !live.from_me {
                live.sender.clone()
            } else {
                None
            },
            timestamp: live.timestamp,
            unread: 0,
            unread_reported: false,
            archived: false,
            locked: false,
            pinned: false,
            ephemeral_secs: 0,
            muted: false,
            mute_until: 0,
            parent_jid: None,
            is_parent: false,
            from_history: false,
        });
    }
}

pub(crate) fn queue_upsert_notification(
    app: &mut App,
    live: &LiveMessage,
    chat_id: u64,
    new_incoming: bool,
    mentions_me: bool,
) {
    // Queue the OS notification for a genuinely new incoming
    // message; the per-frame drain applies the user's settings
    // (toggles, mute, preview, focus) before firing. History
    // never queues: a message stamped before this connection
    // came up is first-sync or offline catch-up, and a popup
    // for it would be noise about the past. The fake backend
    // is exempt: its clock is scripted, so the stamp
    // comparison is meaningless there and the demo keeps its
    // previous behavior.
    let history = app
        .session
        .live
        .as_ref()
        .is_some_and(|s| !s.fake && crate::notify::is_history(live.timestamp, s.connected_at));
    if new_incoming && !history {
        if let Some(chat) = app.chatlist.chats.iter().find(|c| c.id == chat_id) {
            // Blocked state gates the popup like mute does:
            // the chat itself for a direct chat with a
            // blocked contact, the message's sender inside a
            // group. The server stops delivering a blocked
            // contact's messages, but anything already in
            // flight or synced can still land here.
            let blocked = app.session.blocked_chats.contains(&chat_id)
                || live
                    .sender_jid
                    .as_deref()
                    .is_some_and(|j| app.session.blocked_chats.contains(&jid_id(j)));
            app.session.pending_notifications.push(crate::notify::NotifyRequest {
                chat_id,
                title: chat.title.clone(),
                kind: chat.kind,
                muted: chat.muted,
                blocked,
                locked: chat.locked,
                archived: chat.archived,
                mentions_me,
                sender: live.sender.clone(),
                // The queued body is the only text the popup
                // planner can ever show, so a view-once
                // message queues its placeholder here: its
                // caption cannot reach a popup (or the lock
                // screen) whatever the preview toggle says.
                body: glanceable_text(live),
            });
        }
    }
}

pub(crate) fn apply_fresh_preview(
    chat: &mut Chat,
    live: &LiveMessage,
    placed_deleted: bool,
) -> bool {
    let mut changed = false;
    // A tombstone's preview is the placeholder
    // alone, as in both refresh helpers (items
    // 38/56): a re-upsert of a revoked message
    // must not resurrect its body here.
    let new_preview =
        if placed_deleted { "This message was deleted".to_owned() } else { glanceable_text(live) };
    let new_time = fmt_time(live.timestamp);
    changed = changed || chat.preview != new_preview || chat.time != new_time;
    chat.preview = new_preview;
    chat.time = new_time;
    // Snippet anatomy for the row: ticks when the
    // latest message is ours, a media label when
    // it is not text.
    chat.preview_mine = live.from_me;
    chat.preview_delivery = if live.from_me {
        Some(match live.delivery {
            Some(backend::DeliveryState::Read) => Delivery::Read,
            Some(backend::DeliveryState::Delivered) => Delivery::Delivered,
            Some(backend::DeliveryState::Sent) | None => Delivery::Sent,
            Some(backend::DeliveryState::Sending) => Delivery::Sending,
            Some(backend::DeliveryState::Failed) => Delivery::Failed,
        })
    } else {
        None
    };
    chat.preview_media =
        if placed_deleted { None } else { core::model::PreviewMedia::of(&to_kind(&live.kind)) };
    // The group prefix follows the placed message
    // like the rest of the anatomy: an
    // upsert with no paired ChatUpsert (an
    // undecryptable placeholder, an own poll, event
    // or forward) otherwise keeps the previous
    // sender's name over the new text, in the row
    // and in the persisted copy.
    if chat.kind == core::model::ChatKind::Group {
        let new_sender = if live.from_me { None } else { live.sender.clone() };
        changed = changed || chat.preview_sender != new_sender;
        chat.preview_sender = new_sender;
    }
    changed
}

pub(crate) fn apply_arrival_badges(
    chat: &mut Chat,
    new_incoming: bool,
    counted_in_seed: bool,
    mentions_me: bool,
) {
    if new_incoming {
        if !counted_in_seed {
            // Saturating: a history seed can carry the
            // wire's own maximum count, and one more
            // arrival must not wrap the badge back to zero.
            chat.unread = chat.unread.saturating_add(1);
        }
        // The mention badge rides the same arrival,
        // seeded chats included: the seed's count
        // already holds this message, but the seed
        // never carried a mention count (the chat
        // conversion zeroes it), so the badge counts
        // the message here, once, on its first filing.
        // Clamped to the unread count: the badge never
        // names more messages than the unread tail
        // holds (the core model's invariant).
        if mentions_me {
            chat.mentions = chat.mentions.saturating_add(1).min(chat.unread);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn refresh_chat_row_after_upsert(
    app: &mut App,
    live: &LiveMessage,
    chat_id: u64,
    app_msg_id: u64,
    new_incoming: bool,
    counted_in_seed: bool,
    mentions_me: bool,
    placed_deleted: bool,
    prev_activity: Option<i64>,
) -> (bool, bool) {
    let mut roster_changed = prev_activity.is_some_and(|prev| prev != live.timestamp);
    let mut preview_moved = false;
    if let Some(chat) = app.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
        // The preview names the chat's newest message, the
        // same rule the archive's write enforces through
        // its stamp gate: an older message filing late (a
        // replayed history chunk, an on-demand page) must
        // not move it, because the write-through below is
        // stamped with the chat's current activity stamp
        // and would otherwise cement the old preview into
        // the archive past that gate. Newest is judged
        // against the messages the mirror still holds,
        // not against the session's activity stamp: the
        // stamp is monotonic and keeps naming a message
        // a delete has since removed, so an edit of the
        // surviving newest message would never move the
        // preview again. The upsert is the preview's
        // source only when it is the row the removal
        // refresh's own selection would name, the last
        // row among those tied for the newest stamp: an
        // edit of a tied message the preview does not
        // name must not steal the preview from the tied
        // message it does name. The selection is the
        // memoized preview source (maintained at placement
        // and at every removal refresh), so the judgment
        // is O(1) even for paged chats whose mirror holds
        // the whole history; the scan below is only the
        // cold path for a chat whose entry was never set.
        let preview_fresh = match app.session.live.as_ref().and_then(|s| s.messages.get(&chat_id)) {
            Some(msgs) if !msgs.is_empty() => {
                let source = match app.chatlist.preview_sources.get(&chat_id) {
                    Some(s) => s.clone(),
                    None => {
                        let s = msgs
                            .iter()
                            .max_by_key(|(ts, _)| *ts)
                            .map(|(ts, m)| (*ts, m.id, None))
                            .unwrap_or((live.timestamp, app_msg_id, live.sender_jid.clone()));
                        app.chatlist.preview_sources.insert(chat_id, s.clone());
                        s
                    }
                };
                source.0 == live.timestamp && source.1 == app_msg_id
            }
            _ => prev_activity.is_none_or(|prev| live.timestamp >= prev),
        };
        if preview_fresh {
            preview_moved = true;
            let fresh_changed = apply_fresh_preview(chat, live, placed_deleted);
            roster_changed = roster_changed || fresh_changed;
        }
        roster_changed = roster_changed || (new_incoming && !counted_in_seed);
        // Only a genuinely new message raises the unread badge;
        // re-upserts (edits, votes, stars) must not. The
        // badge also rises in the currently open chat: under
        // read-by-action the message is not read yet just
        // because it arrived while the screen was open, and it
        // clears when the user acts (see the flush in
        // conversation.rs). A history message in a chat the
        // history payload seeded is already counted by that
        // seed: it files and queues for receipts like any
        // arrival, but the badge must not count it twice
        apply_arrival_badges(chat, new_incoming, counted_in_seed, mentions_me);
    }
    (roster_changed, preview_moved)
}

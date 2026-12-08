use super::*;
use crate::state::App;

// The budget gate between work units: the first unit of
// a call always runs (the starvation rule above), later
// units run only while the frame budget lasts.
pub(crate) fn batch_budget_spent(units: usize, started: std::time::Instant) -> bool {
    units > 0 && started.elapsed() >= EVENT_FRAME_BUDGET
}

// Stops this call mid-flush: the batch keeps its cursor
// and its remaining queues, marked pending so the next
// drain resumes it before any newer event.
pub(crate) fn defer_flush(app: &mut App) -> bool {
    app.session.event_batch.flush_pending = true;
    true
}

pub(crate) fn flush_sort_messages(
    app: &mut App,
    units: &mut usize,
    started: std::time::Instant,
) -> bool {
    while let Some(chat_id) = app.session.event_batch.unsorted_chats.iter().next().copied() {
        if batch_budget_spent(*units, started) {
            return defer_flush(app);
        }
        app.session.event_batch.unsorted_chats.remove(&chat_id);
        // The trim records the drained rows'
        // flag words into the batch's snapshot:
        // their archive writes are still queued
        // for this flush's write step, which
        // resolves a drained row's flags from the
        // snapshot, not from the flag map the
        // trim empties. The map is
        // taken out for the length of the session
        // borrow and put back after.
        let mut trimmed_flags = std::mem::take(&mut app.session.event_batch.trimmed_flags);
        if let Some(session) = &mut app.session.live {
            if let Some(entry) = session.messages.get_mut(&chat_id) {
                entry.sort_by_key(|(ts, _)| *ts);
            }
            // The vec is sorted and final for this
            // batch: (re)build its position index
            // so the next upserts find their rows
            // in O(1).
            session.rebuild_msg_index(chat_id);
            // The batch may have grown the vec
            // past the retention window:
            // trim here, after this step's store
            // writes are already queued from the
            // untrimmed rows, so the archive keeps
            // every message the mirror drops.
            session.trim_chat_window(chat_id, Some(&mut trimmed_flags));
        }
        app.session.event_batch.trimmed_flags = trimmed_flags;
        *units += 1;
    }
    app.session.event_batch.flush_step = FlushStep::ChatUpserts;
    false
}

// Resolve the queued chat rows' titles, previews and stamps
// from the mirror at flush time, exactly as the message
// flags below are resolved, so the archive row ends where
// event order says it should.
pub(crate) fn resolve_chat_upsert_rows(
    session: &mut LiveSession,
    chats: &[Chat],
    rows: &mut [LiveChat],
) {
    // A rename that landed later in this
    // batch (a heal, a confirmed group
    // subject) wrote the store directly
    // and updated the mirror, but the
    // queued copy still carries the
    // older title: resolve titles from
    // the mirror at flush time, exactly
    // as the message flags below are
    // resolved, so the archive row ends
    // where event order says it should.
    // The preview fields resolve the
    // same way: the collapse above keeps
    // the last queued row, which may be
    // a stale upsert whose preview the
    // mirror rejected, and stamping the
    // row with the chat's current
    // activity stamp lets the archive
    // adopt the preview the mirror
    // actually shows instead of the
    // stale one, or none at all when
    // the stale row's own stamp falls
    // under the archive's stamp gate
    // and the fresh row was collapsed
    // away.
    // The mirror lookup goes through the
    // session's chat position map
    // instead of a scan per row.
    // It runs before the store borrow
    // below: the lookup repairs the map
    // and needs the session mutably.
    for row in rows.iter_mut() {
        let chat_id = jid_id(&row.jid);
        if let Some(pos) = session.chat_position(chats, chat_id) {
            row.title = chats[pos].title.clone();
            row.preview = chats[pos].preview.clone();
            row.preview_sender = chats[pos].preview_sender.clone();
            // The flag fields resolve
            // from the mirror too: a
            // chat action taken while
            // this flush was deferred
            // writes the mirror and the
            // archive directly, and the
            // queued snapshot would
            // revert it here.
            row.archived = chats[pos].archived;
            row.locked = chats[pos].locked;
            row.pinned = chats[pos].pinned;
            row.ephemeral_secs = chats[pos].ephemeral_secs;
            row.muted = chats[pos].muted;
            row.mute_until = i64::try_from(chats[pos].mute_until).unwrap_or(0);
            // The unread count resolves
            // the same way: a read-state
            // change in the window wrote
            // the mirror and the archive
            // directly, and the store's
            // stamp guard passes on the
            // re-stamped row below, so
            // the snapshot's frozen count
            // would revert it.
            row.unread = chats[pos].unread;
        }
        if let Some(stamp) = session.times.get(&chat_id) {
            row.timestamp = *stamp;
        }
    }
}

pub(crate) fn flush_chat_upserts(
    app: &mut App,
    units: &mut usize,
    started: std::time::Instant,
) -> bool {
    if !app.session.event_batch.chat_upserts.is_empty() {
        if batch_budget_spent(*units, started) {
            return defer_flush(app);
        }
        let queued = std::mem::take(&mut app.session.event_batch.chat_upserts);
        if let Some(session) = &mut app.session.live {
            if session.store.is_some() {
                // Chat rows first, before the batch's
                // message upserts, preserving the
                // order the old immediate writes
                // produced. Repeated upserts of one
                // chat collapse to the last queued
                // row.
                let mut latest: HashMap<String, LiveChat> = HashMap::new();
                let mut order: Vec<String> = Vec::new();
                for chat in queued {
                    if !latest.contains_key(&chat.jid) {
                        order.push(chat.jid.clone());
                    }
                    latest.insert(chat.jid.clone(), chat);
                }
                let mut rows: Vec<LiveChat> =
                    order.into_iter().filter_map(|jid| latest.remove(&jid)).collect();
                // A chat deleted later in this
                // batch is already gone from the
                // session's JID map, and its
                // archive row went with the
                // delete's own immediate write:
                // its queued row must not
                // re-insert it here.
                rows.retain(|row| session.jids.contains_key(&jid_id(&row.jid)));
                resolve_chat_upsert_rows(session, &app.chatlist.chats, &mut rows);
                if let Some(store) = &session.store {
                    intake::upsert_chats_logged(store, &rows);
                }
            }
        }
        *units += 1;
    }
    app.session.event_batch.flush_step = FlushStep::Favorites;
    false
}

pub(crate) fn flush_favorites(
    app: &mut App,
    units: &mut usize,
    started: std::time::Instant,
) -> bool {
    // After the chat upserts above: the favorite
    // writer UPDATEs the chat row, so its row must
    // exist first (a first link can deliver the
    // roster and the favorites in one batch). One
    // store call per row, so the budget is checked
    // per row and the rest stays queued.
    let writes = std::mem::take(&mut app.session.event_batch.favorite_writes);
    let mut rest = writes.into_iter();
    let mut stopped = false;
    while !rest.as_slice().is_empty() {
        if batch_budget_spent(*units, started) {
            stopped = true;
            break;
        }
        let (jid, favorite) = rest.next().expect("the queue was checked");
        // A toggle taken while this flush was
        // deferred already wrote the mirror and
        // the archive directly: the queued value
        // is a snapshot, so the write resolves
        // from the mirror like the ChatUpserts
        // step above.
        let favorite = app
            .chatlist
            .chats
            .iter()
            .find(|c| app.live_jid(c.id).as_deref() == Some(jid.as_str()))
            .map_or(favorite, |c| c.favorite);
        let mut write_error = None;
        if let Some(session) = &app.session.live {
            if let Some(store) = &session.store {
                if let Err(error) = store.set_chat_favorite(&jid, favorite) {
                    write_error = Some(error);
                }
            }
        }
        if let Some(error) = write_error {
            app.surface_archive_write_failure(&error);
        }
        *units += 1;
    }
    app.session.event_batch.favorite_writes = rest.collect();
    if stopped {
        return defer_flush(app);
    }
    app.session.event_batch.flush_step = FlushStep::StoreWrites;
    false
}

// Collapse repeated upserts of one message inside the batch
// to the newest copy, with flags resolved once per message id.
pub(crate) fn collapse_queued_messages(
    batch: &mut EventBatch,
    session: &LiveSession,
    queued: Vec<LiveMessage>,
) -> Vec<(LiveMessage, i64)> {
    // Repeated upserts of one message
    // inside the batch collapse to the
    // newest copy. Flags are read from
    // the flag map as it stands now, so
    // a star or revoke applied later in
    // the batch is part of the stored
    // row, with one exception: a message
    // this flush's trim already drained
    // has no map entry left, so its word
    // comes from the trim's snapshot,
    // taken at drain time when the map
    // still held every in-batch change
    // The word is resolved
    // once per message id and shared by
    // every queued copy of it: the
    // snapshot is consumed by the
    // resolution, so a second copy
    // resolving on its own would fall
    // through to the emptied map and
    // store 0 over the first copy's
    // word. Delivery advances
    // the batch applied after an upsert
    // (a receipt in the same burst) live
    // in the mirror, not in the upsert
    // copy the batch recorded; overlay
    // them so the flush cannot write a
    // stale tick state over the receipt's
    // own store write. The overlay is
    // recorded incrementally where each
    // advance happens, so the flush no
    // longer rescans the whole mirror to
    // rebuild it.
    let mut latest: HashMap<u64, (LiveMessage, i64)> = HashMap::new();
    let mut order: Vec<u64> = Vec::new();
    let mut resolved_flags: HashMap<u64, i64> = HashMap::new();
    for mut msg in queued {
        let mid = message_id(&msg.chat_jid, &msg.id);
        if !latest.contains_key(&mid) {
            order.push(mid);
        }
        if let Some(d) = batch.delivery_overlay.get(&mid) {
            msg.delivery = backend::DeliveryState::max_opt(msg.delivery, Some(*d));
        }
        let flags = match resolved_flags.get(&mid) {
            Some(word) => *word,
            None => {
                let word = match batch.trimmed_flags.remove(&mid) {
                    Some(word) => {
                        // A keep can land
                        // after the drain
                        // the
                        // snapshot predates
                        // it, so a snapshot
                        // word without the
                        // keep bit takes the
                        // bit from the live
                        // word, as the
                        // fold does.
                        if word & store::FLAG_KEPT == 0 {
                            match session.flags.get(&mid) {
                                Some(live) => word | (live & store::FLAG_KEPT),
                                None => word,
                            }
                        } else {
                            word
                        }
                    }
                    None => session.flags.get(&mid).copied().unwrap_or(0),
                };
                resolved_flags.insert(mid, word);
                word
            }
        };
        latest.insert(mid, (msg, flags));
    }
    let rows: Vec<(LiveMessage, i64)> =
        order.into_iter().filter_map(|mid| latest.remove(&mid)).collect();
    rows
}

pub(crate) fn flush_store_writes(
    app: &mut App,
    units: &mut usize,
    started: std::time::Instant,
) -> bool {
    if !app.session.event_batch.store_writes.is_empty() {
        if batch_budget_spent(*units, started) {
            return defer_flush(app);
        }
        let queued = std::mem::take(&mut app.session.event_batch.store_writes);
        if let Some(session) = &mut app.session.live {
            if let Some(store) = &session.store {
                let rows = collapse_queued_messages(&mut app.session.event_batch, session, queued);
                let mut recheck_jids: Vec<&str> = Vec::new();
                for (msg, _) in &rows {
                    if !recheck_jids.contains(&msg.chat_jid.as_str()) {
                        recheck_jids.push(msg.chat_jid.as_str());
                    }
                }
                if let Err(error) = store.upsert_messages(&rows) {
                    app.surface_archive_write_failure(&error);
                }
                // One preview recheck per chat
                // lands with the deferred writes
                // below: an upsert that is older
                // than a newer archive-only row
                // takes the preview at apply time,
                // and only the archive, read after
                // these writes land, can give it
                // back.
                for jid in recheck_jids {
                    app.session
                        .event_batch
                        .deferred_writes
                        .push(DeferredStoreWrite::PreviewRecheck { chat_jid: jid.to_owned() });
                }
            }
        }
        *units += 1;
    }
    app.session.event_batch.flush_step = FlushStep::DeliveryWrites;
    false
}

pub(crate) fn flush_delivery_writes(
    app: &mut App,
    units: &mut usize,
    started: std::time::Instant,
) -> bool {
    if !app.session.event_batch.delivery_writes.is_empty() {
        if batch_budget_spent(*units, started) {
            return defer_flush(app);
        }
        let queued = std::mem::take(&mut app.session.event_batch.delivery_writes);
        if let Some(session) = &app.session.live {
            if let Some(store) = &session.store {
                // After the upserts, so a receipt for
                // a message this same batch filed
                // lands on the row the flush just
                // wrote. Repeated advances of one
                // message collapse to the strongest
                // state (the store write is monotonic
                // anyway; collapsing just skips the
                // dead reads).
                let mut latest: HashMap<(String, String), backend::DeliveryState> = HashMap::new();
                let mut order: Vec<(String, String)> = Vec::new();
                for (chat_jid, pid, state) in queued {
                    let key = (chat_jid, pid);
                    if !latest.contains_key(&key) {
                        order.push(key.clone());
                    }
                    let entry = latest.entry(key).or_insert(state);
                    *entry =
                        backend::DeliveryState::max_opt(Some(*entry), Some(state)).unwrap_or(state);
                }
                let rows: Vec<(String, String, backend::DeliveryState)> = order
                    .into_iter()
                    .filter_map(|key| latest.remove(&key).map(|state| (key.0, key.1, state)))
                    .collect();
                if let Err(error) = store.set_message_deliveries(&rows) {
                    app.surface_archive_write_failure(&error);
                }
            }
        }
        *units += 1;
    }
    app.session.event_batch.flush_step = FlushStep::PollTallies;
    false
}

pub(crate) fn flush_poll_tallies(
    app: &mut App,
    units: &mut usize,
    started: std::time::Instant,
) -> bool {
    // After the upserts, per the batch contract: a
    // tally for a poll created in this same batch
    // lands on the row the flush just wrote. One
    // store call per tally, budgeted per tally.
    let writes = std::mem::take(&mut app.session.event_batch.poll_tally_writes);
    let mut rest = writes.into_iter();
    let mut stopped = false;
    while !rest.as_slice().is_empty() {
        if batch_budget_spent(*units, started) {
            stopped = true;
            break;
        }
        let tally = rest.next().expect("the queue was checked");
        let mut write_error = None;
        if let Some(session) = &app.session.live {
            if let Some(store) = &session.store {
                if let Err(error) = store.set_poll_tally(
                    &tally.chat_jid,
                    &tally.message_id,
                    &tally.counts,
                    &tally.my_votes,
                    &tally.ballots,
                ) {
                    write_error = Some(error);
                }
            }
        }
        if let Some(error) = write_error {
            app.surface_archive_write_failure(&error);
        }
        *units += 1;
    }
    app.session.event_batch.poll_tally_writes = rest.collect();
    if stopped {
        return defer_flush(app);
    }
    app.session.event_batch.flush_step = FlushStep::EventTallies;
    false
}

pub(crate) fn flush_event_tallies(
    app: &mut App,
    units: &mut usize,
    started: std::time::Instant,
) -> bool {
    // Same contract as the poll tallies above:
    // after the upserts, last snapshot wins.
    let writes = std::mem::take(&mut app.session.event_batch.event_tally_writes);
    let mut rest = writes.into_iter();
    let mut stopped = false;
    while !rest.as_slice().is_empty() {
        if batch_budget_spent(*units, started) {
            stopped = true;
            break;
        }
        let tally = rest.next().expect("the queue was checked");
        let mut write_error = None;
        if let Some(session) = &app.session.live {
            if let Some(store) = &session.store {
                if let Err(error) = store.set_event_tally(
                    &tally.chat_jid,
                    &tally.message_id,
                    tally.going,
                    tally.maybe,
                    tally.not_going,
                    tally.my_rsvp,
                    &tally.ballots,
                ) {
                    write_error = Some(error);
                }
            }
        }
        if let Some(error) = write_error {
            app.surface_archive_write_failure(&error);
        }
        *units += 1;
    }
    app.session.event_batch.event_tally_writes = rest.collect();
    if stopped {
        return defer_flush(app);
    }
    app.session.event_batch.flush_step = FlushStep::ChatRows;
    false
}

pub(crate) fn flush_chat_rows(
    app: &mut App,
    units: &mut usize,
    started: std::time::Instant,
) -> bool {
    if !app.session.event_batch.chat_rows_dirty.is_empty() {
        if batch_budget_spent(*units, started) {
            return defer_flush(app);
        }
        let dirty = std::mem::take(&mut app.session.event_batch.chat_rows_dirty);
        if let Some(session) = &mut app.session.live {
            if session.store.is_some() {
                // Written from the mirror as it
                // stands now, so the stored count is
                // the badge the list shows after the
                // whole batch, whatever order the
                // increments and read changes arrived
                // in. A chat the batch went on to
                // delete is no longer in the list and
                // is skipped: its rows are already
                // gone. One transaction for the whole
                // set. The mirror lookup
                // goes through the session's chat
                // position map instead of a scan per
                // row; it runs before the
                // store borrow below because the
                // lookup repairs the map and needs
                // the session mutably.
                let mut rows: Vec<LiveChat> = Vec::new();
                for chat_id in &dirty {
                    let Some(pos) = session.chat_position(&app.chatlist.chats, *chat_id) else {
                        continue;
                    };
                    let Some(jid) = session.jids.get(chat_id) else {
                        continue;
                    };
                    let ts = session.times.get(chat_id).copied().unwrap_or(0);
                    // The batch flush is a
                    // write-through like any other:
                    // the row carries the
                    // community parentage the
                    // session knows
                    // resolved here
                    // because the flush holds the
                    // session mutably.
                    let mut row = chat_to_live(&app.chatlist.chats[pos], jid, ts);
                    if let Some(parent_id) = app.session.chat_parents.get(chat_id).copied() {
                        row.is_parent = parent_id == *chat_id;
                        row.parent_jid = session.jids.get(&parent_id).cloned();
                    }
                    rows.push(row);
                }
                if !rows.is_empty() {
                    if let Some(store) = &session.store {
                        intake::upsert_chats_logged(store, &rows);
                    }
                }
            }
        }
        *units += 1;
    }
    app.session.event_batch.flush_step = FlushStep::DeferredWrites;
    false
}

pub(crate) fn flush_deferred_renames(
    app: &mut App,
    units: &mut usize,
    started: std::time::Instant,
) -> bool {
    if app
        .session
        .event_batch
        .deferred_writes
        .iter()
        .any(|w| matches!(w, DeferredStoreWrite::RenameSender { .. }))
    {
        if batch_budget_spent(*units, started) {
            return defer_flush(app);
        }
        let mut renames: Vec<(String, String)> = Vec::new();
        let mut others: Vec<DeferredStoreWrite> = Vec::new();
        for write in std::mem::take(&mut app.session.event_batch.deferred_writes) {
            match write {
                DeferredStoreWrite::RenameSender { sender_jid, name } => {
                    renames.push((sender_jid, name));
                }
                other => others.push(other),
            }
        }
        app.session.event_batch.deferred_writes = others;
        if let Some(session) = &app.session.live {
            if let Some(store) = &session.store {
                if let Err(error) = store.rename_senders(&renames) {
                    app.surface_archive_write_failure(&error);
                }
            }
        }
        *units += 1;
    }
    false
}

// Land one deferred SetEventFields write and note the chat when the
pub(crate) fn apply_deferred_set_event_fields(
    session: &LiveSession,
    store: &store::Store,
    write: DeferredStoreWrite,
    preview_recompute_chats: &mut Vec<u64>,
) -> Option<store::StoreError> {
    let DeferredStoreWrite::SetEventFields {
        chat_jid,
        message_id,
        name,
        description,
        start_time,
        end_time,
        location,
        join_link,
        scheduled_call,
        extra_guests,
        canceled,
        body,
    } = write
    else {
        return None;
    };
    let mut write_error = None;
    if let Err(error) = store.set_event_fields(
        &chat_jid,
        &message_id,
        &name,
        &description,
        start_time,
        end_time,
        &location,
        &join_link,
        scheduled_call,
        extra_guests,
        canceled,
        &body,
    ) {
        write_error = Some(error);
    }
    let edited_chat = jid_id(&chat_jid);
    let edited_mid = crate::live::message_id(&chat_jid, &message_id);
    // The gate judges the
    // mirror row's content,
    // not just its presence:
    // a same-batch pre-edit
    // upsert of the edited
    // message puts the mid in
    // the mirror without the
    // edit, and presence
    // alone would cancel the
    // recompute the preview
    // is owed.
    let mirror_stale = session
        .messages
        .get(&edited_chat)
        .and_then(|msgs| msgs.iter().find(|(_, m)| m.id == edited_mid))
        .is_none_or(|(_, m)| {
            m.body != body
                || !matches!(
                    &m.kind,
                    core::model::MessageKind::Event {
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
                    } if *n == name
                        && *d == description
                        && *s == start_time
                        && *e == end_time
                        && *l == location
                        && *j == join_link
                        && *sc == scheduled_call
                        && *eg == extra_guests
                        && *c == canceled
                )
        });
    if mirror_stale && !preview_recompute_chats.contains(&edited_chat) {
        preview_recompute_chats.push(edited_chat);
    }
    write_error
}

// Land one deferred SetMessageBody write and note the chat when the
pub(crate) fn apply_deferred_set_message_body(
    session: &LiveSession,
    store: &store::Store,
    write: DeferredStoreWrite,
    preview_recompute_chats: &mut Vec<u64>,
) -> Option<store::StoreError> {
    let DeferredStoreWrite::SetMessageBody { chat_jid, message_id, body } = write else {
        return None;
    };
    let mut write_error = None;
    if let Err(error) = store.set_message_body(&chat_jid, &message_id, &body) {
        write_error = Some(error);
    }
    let edited_chat = jid_id(&chat_jid);
    let edited_mid = crate::live::message_id(&chat_jid, &message_id);
    // The same content rule
    // as the event fields
    // above: the recompute is
    // owed when the mirror
    // holds no row for the
    // edited message, or the
    // row it holds still
    // carries the pre-edit
    // body.
    let mirror_stale = session
        .messages
        .get(&edited_chat)
        .and_then(|msgs| msgs.iter().find(|(_, m)| m.id == edited_mid))
        .is_none_or(|(_, m)| m.body != body);
    if mirror_stale && !preview_recompute_chats.contains(&edited_chat) {
        preview_recompute_chats.push(edited_chat);
    }
    write_error
}

// Land one deferred PreviewRecheck write and note the chat when the
pub(crate) fn apply_deferred_preview_recheck(
    session: &LiveSession,
    store: &store::Store,
    write: DeferredStoreWrite,
    preview_recompute_chats: &mut Vec<u64>,
) -> Option<store::StoreError> {
    let DeferredStoreWrite::PreviewRecheck { chat_jid } = write else {
        return None;
    };
    let mut write_error = None;
    // The batch's upserts
    // for this chat have
    // landed: if the
    // archive's newest row is
    // newer than every row
    // the mirror holds and
    // is not itself mirrored,
    // an older upsert in
    // this batch took a
    // preview that belongs
    // to that row (item
    // 277's lone-upsert leg).
    let recheck_chat = jid_id(&chat_jid);
    let newest = store
        .newest_message(&chat_jid)
        .ok()
        .flatten()
        .filter(|(m, _)| m.sender_jid.as_deref() != Some("\u{1}corrupt"));
    if let Some((newest, _)) = newest {
        let newest_mid = crate::live::message_id(&chat_jid, &newest.id);
        let (mirrored, mirror_max) =
            session.messages.get(&recheck_chat).map_or((false, None), |msgs| {
                (msgs.iter().any(|(_, m)| m.id == newest_mid), msgs.iter().map(|(ts, _)| *ts).max())
            });
        if !mirrored
            && mirror_max.is_none_or(|ts| newest.timestamp > ts)
            && !preview_recompute_chats.contains(&recheck_chat)
        {
            preview_recompute_chats.push(recheck_chat);
        }
    }
    write_error
}

// Land one deferred write that is a single store call with no
// mirror follow-up: reactions, media path or video thumbnail.
pub(crate) fn apply_simple_deferred_write(
    store: &store::Store,
    write: DeferredStoreWrite,
) -> Option<store::StoreError> {
    match write {
        DeferredStoreWrite::SetMessageReactions {
            chat_jid,
            message_id,
            reactions,
            my_reaction,
        } => store
            .set_message_reactions(&chat_jid, &message_id, &reactions, my_reaction.as_deref())
            .err(),
        DeferredStoreWrite::MediaDirectPath { chat_jid, message_id, direct_path } => {
            store.update_media_direct_path(&chat_jid, &message_id, &direct_path).err()
        }
        DeferredStoreWrite::VideoThumbnail { chat_jid, message_id, bytes } => {
            store.set_video_thumbnail(&chat_jid, &message_id, &bytes).err()
        }
        _ => None,
    }
}

// Drain the deferred writes queue until the budget runs out,
// then re-queue the unprocessed rest behind any renames the
// defensive arm re-queued above, matching this step's
// renames-first order.
pub(crate) fn drain_deferred_writes(
    app: &mut App,
    units: &mut usize,
    started: std::time::Instant,
) -> (bool, Vec<u64>) {
    let writes = std::mem::take(&mut app.session.event_batch.deferred_writes);
    let mut rest = writes.into_iter();
    let mut stopped = false;
    // Chats whose edited fields or bodies
    // this pass lands for a message the mirror
    // holds no current copy of, plus the chats
    // the StoreWrites step marked for a
    // recheck, deduplicated: their chat-row
    // previews are recomputed below, once the
    // writes they depend on are in the archive
    let mut preview_recompute_chats: Vec<u64> = Vec::new();
    while !rest.as_slice().is_empty() {
        if batch_budget_spent(*units, started) {
            stopped = true;
            break;
        }
        let write = rest.next().expect("the queue was checked");
        let mut write_error = None;
        if let Some(session) = &app.session.live {
            if let Some(store) = &session.store {
                match write {
                    DeferredStoreWrite::RenameSender { sender_jid, name } => {
                        // The renames were collected
                        // into the batch call above, so
                        // this arm only covers a rename
                        // queued after that collection
                        // (a refill while the flush sat
                        // pending). Re-queue it: the
                        // flush's end-of-pass check
                        // runs this step again and its
                        // batch call applies it.
                        app.session
                            .event_batch
                            .deferred_writes
                            .push(DeferredStoreWrite::RenameSender { sender_jid, name });
                    }
                    write @ DeferredStoreWrite::SetEventFields { .. } => {
                        write_error = apply_deferred_set_event_fields(
                            session,
                            store,
                            write,
                            &mut preview_recompute_chats,
                        );
                    }
                    write @ DeferredStoreWrite::SetMessageBody { .. } => {
                        write_error = apply_deferred_set_message_body(
                            session,
                            store,
                            write,
                            &mut preview_recompute_chats,
                        );
                    }
                    write @ DeferredStoreWrite::SetMessageReactions { .. }
                    | write @ DeferredStoreWrite::MediaDirectPath { .. }
                    | write @ DeferredStoreWrite::VideoThumbnail { .. } => {
                        write_error = apply_simple_deferred_write(store, write);
                    }
                    write @ DeferredStoreWrite::PreviewRecheck { .. } => {
                        write_error = apply_deferred_preview_recheck(
                            session,
                            store,
                            write,
                            &mut preview_recompute_chats,
                        );
                    }
                }
            }
        }
        if let Some(error) = write_error {
            app.surface_archive_write_failure(&error);
        }
        *units += 1;
    }
    // Renames re-queued by the defensive arm above
    // stay ahead of the unprocessed rest, matching
    // this step's renames-first order.
    let mut remaining = std::mem::take(&mut app.session.event_batch.deferred_writes);
    remaining.extend(rest);
    app.session.event_batch.deferred_writes = remaining;
    (stopped, preview_recompute_chats)
}

pub(crate) fn flush_deferred_writes(
    app: &mut App,
    units: &mut usize,
    started: std::time::Instant,
) -> bool {
    if flush_deferred_renames(app, units, started) {
        return true;
    }
    let (stopped, preview_recompute_chats) = drain_deferred_writes(app, units, started);
    // The edits this pass landed (an
    // EventEdited apply or an EventEditFailed
    // rollback alike: both defer SetEventFields,
    // and a MessageEdited apply defers
    // SetMessageBody) move their chats' previews
    // only now that the archive body carries the
    // edited fields. apply_event_edit could not
    // refresh them when the edit applied: inside
    // the batch its archive refresh is gated off,
    // because the write had not landed yet, and
    // this flush's ChatRows step already ran on
    // the pre-edit row. Following the
    // MessageEdited discipline, a chat whose
    // edited message the mirror does not hold
    // with the edited content takes its preview
    // from the archive's newest row; the refresh
    // dirties the chat row, and the flush's
    // end-of-pass check runs ChatRows again for
    // it, so the archived preview moves too. A
    // chat whose edited message is mirrored with
    // the edited content already took its
    // preview from the mirror when the edit
    // applied, so only the stale or unmirrored
    // edits were collected above: a mirror
    // holding some other row for the chat does
    // not cancel the refresh it is owed. The
    // recheck markers the StoreWrites step
    // queued collect under the same rule: the
    // archive's newest row, when the mirror
    // cannot name it, is the preview's source.
    for chat_id in preview_recompute_chats {
        app.refresh_preview_from_archive(chat_id);
    }
    if stopped {
        return defer_flush(app);
    }
    app.session.event_batch.flush_step = FlushStep::SortChats;
    false
}

pub(crate) fn flush_sort_chats(
    app: &mut App,
    units: &mut usize,
    started: std::time::Instant,
) -> bool {
    if app.session.event_batch.chats_dirty || app.session.event_batch.force_chat_sort {
        if batch_budget_spent(*units, started) {
            return defer_flush(app);
        }
        // During a sync episode the full sort runs
        // on a cadence instead of every flush
        // a
        // completion in this batch forces it, and
        // outside an episode every flush sorts as
        // before.
        let syncing = app.session.live.as_ref().is_some_and(|s| s.syncing);
        let (run, next) = chat_sort_cadence(
            syncing,
            app.session.event_batch.force_chat_sort,
            app.session.event_batch.flushes_since_sort,
        );
        app.session.event_batch.flushes_since_sort = next;
        if run {
            app.sort_live_chats_now();
            // The sort just rewrote every position
            // in the list: rebuild the position map
            // from the final order.
            if let Some(session) = &mut app.session.live {
                session.rebuild_chat_positions(&app.chatlist.chats);
            }
        }
        app.session.event_batch.chats_dirty = false;
        app.session.event_batch.force_chat_sort = false;
        *units += 1;
    }
    app.session.event_batch.flush_step = FlushStep::Conversation;
    false
}

pub(crate) fn flush_conversation(
    app: &mut App,
    units: &mut usize,
    started: std::time::Instant,
) -> bool {
    if app.session.event_batch.conversation_dirty {
        if batch_budget_spent(*units, started) {
            return defer_flush(app);
        }
        app.sync_conversation_now();
        app.session.event_batch.conversation_dirty = false;
        *units += 1;
    }
    app.session.event_batch.flush_step = FlushStep::Done;
    false
}

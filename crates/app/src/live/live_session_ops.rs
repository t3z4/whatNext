//! Operations on the live session value: media thumb and avatar caches, the message index, ephemeral tracking, roster name resolution and the QR connect flow. Split out of `live/mod.rs` under the module fences successor-swap pattern (see MODULES.md).

use super::*;

impl LiveSession {
    /// Drops the held QR payload and its validity window. Every
    /// transition that ends the payload's session (connect,
    /// logout, ban, connection loss, worker crash, failure,
    /// expiry) goes through here, so a dead code can never linger
    /// as if it were still scannable.
    pub(crate) fn clear_qr(&mut self) {
        self.qr = None;
        self.qr_expires_at = None;
    }

    /// Inserts one photo's thumbnail bytes, accounting them
    /// against the combined media thumbnail budget and evicting
    /// the oldest thumbnails (photo or video, whichever was
    /// inserted first) until the budget holds again. The only
    /// write path for `photo_thumbs`.
    pub(crate) fn put_photo_thumb(&mut self, id: u64, bytes: Vec<u8>) {
        let new_bytes = bytes.len();
        let replaced = self.photo_thumbs.insert(id, bytes).map(|old| old.len());
        self.media_thumb_budget.track_insert(MediaThumbKey::Photo(id), replaced, new_bytes);
        self.evict_media_thumbs_over_budget();
    }

    /// Inserts one video's thumbnail bytes under the same
    /// combined budget as [`Self::put_photo_thumb`]. The only
    /// write path for `video_thumbs`.
    pub(crate) fn put_video_thumb(&mut self, id: u64, bytes: Vec<u8>) {
        let new_bytes = bytes.len();
        let replaced = self.video_thumbs.insert(id, bytes).map(|old| old.len());
        self.media_thumb_budget.track_insert(MediaThumbKey::Video(id), replaced, new_bytes);
        self.evict_media_thumbs_over_budget();
    }

    /// Inserts one identity's staged profile picture bytes,
    /// accounting them against the avatar budget and evicting
    /// the oldest pictures until the budget holds again. The
    /// only write path for `avatar_bytes`.
    pub(crate) fn put_avatar_bytes(&mut self, jid: String, bytes: Vec<u8>) {
        let new_bytes = bytes.len();
        let replaced = self.avatar_bytes.insert(jid.clone(), bytes).map(|old| old.len());
        self.avatar_byte_budget.track_insert(jid, replaced, new_bytes);
        while self.avatar_byte_budget.over_budget() {
            let Some(oldest) = self.avatar_byte_budget.oldest() else { break };
            let removed = self.avatar_bytes.remove(&oldest).map_or(0, |old| old.len());
            self.avatar_byte_budget.track_eviction(removed);
        }
    }

    /// Evicts oldest-inserted media thumbnails until the
    /// combined budget holds. Only the byte entry goes: the
    /// message's references and stated dimensions stay, because
    /// they are the fallback that makes an evicted thumbnail a
    /// plain cold miss (a video re-asks for its poster through
    /// `poster_refs`, a photo tile paints its placeholder and
    /// full-bytes fetch as it does for a thumbnail-less photo),
    /// and the decoded texture caches are capped separately.
    /// An entry larger than the whole budget evicts itself, so
    /// it is simply never cached. Each pass removes one tracked
    /// key, so the loop always terminates even if a key's map
    /// entry is already gone.
    pub(super) fn evict_media_thumbs_over_budget(&mut self) {
        while self.media_thumb_budget.over_budget() {
            let Some(key) = self.media_thumb_budget.oldest() else { break };
            let removed = match key {
                MediaThumbKey::Photo(id) => self.photo_thumbs.remove(&id),
                MediaThumbKey::Video(id) => self.video_thumbs.remove(&id),
            }
            .map_or(0, |old| old.len());
            self.media_thumb_budget.track_eviction(removed);
        }
    }

    /// Removes one photo's thumbnail bytes and drops their
    /// accounting. The remove counterpart of
    /// [`Self::put_photo_thumb`].
    pub(crate) fn remove_photo_thumb(&mut self, id: u64) {
        if let Some(old) = self.photo_thumbs.remove(&id) {
            self.media_thumb_budget.track_remove(&MediaThumbKey::Photo(id), old.len());
        }
    }

    /// Removes one video's thumbnail bytes and drops their
    /// accounting. The remove counterpart of
    /// [`Self::put_video_thumb`].
    pub(crate) fn remove_video_thumb(&mut self, id: u64) {
        if let Some(old) = self.video_thumbs.remove(&id) {
            self.media_thumb_budget.track_remove(&MediaThumbKey::Video(id), old.len());
        }
    }

    /// Removes one identity's staged picture bytes and drops
    /// their accounting. The remove counterpart of
    /// [`Self::put_avatar_bytes`]; an evicted or dropped picture
    /// is re-fetched by `ensure_avatar`, exactly as on a cold
    /// start, because neither the negative cache nor the
    /// in-flight mark is set for it.
    pub(crate) fn remove_avatar_bytes(&mut self, jid: &str) {
        if let Some(old) = self.avatar_bytes.remove(jid) {
            let removed = old.len();
            self.avatar_byte_budget.track_remove(&jid.to_owned(), removed);
        }
    }

    /// The position of one message in its chat's vec, through
    /// the validated position index: a cached
    /// position counts only when the row there still carries
    /// the ID; on any doubt the vec is scanned, so the answer
    /// is always the scan's answer, just usually faster. A scan
    /// that finds the row corrects only that one index entry:
    /// rebuilding the whole index per miss made filing a burst
    /// of genuinely new messages quadratic again (each new
    /// message missed, scanned, and rebuilt), which is why the
    /// index is otherwise maintained incrementally (push sites
    /// record their row; sort sites rebuild once per sort).
    pub(crate) fn message_position(&mut self, chat_id: u64, msg_id: u64) -> Option<usize> {
        let entry = self.messages.get(&chat_id)?;
        if let Some(pos) =
            self.msg_index.get(&chat_id).and_then(|index| index.get(&msg_id)).copied()
        {
            if entry.get(pos).is_some_and(|(_, m)| m.id == msg_id) {
                return Some(pos);
            }
            // A cached position that fails validation is a
            // bookkeeping bug somewhere: the scan below decides,
            // never the stale entry.
        } else if self.msg_index.contains_key(&chat_id)
            && self.msg_index_complete.contains(&chat_id)
        {
            // A complete index that lacks the ID proves the row
            // is absent (the index maps every row of this vec):
            // a genuinely new message costs one hash lookup, not
            // a scan of the whole chat.
            return None;
        }
        let found = entry.iter().position(|(_, m)| m.id == msg_id);
        if let Some(pos) = found {
            self.msg_index.entry(chat_id).or_default().insert(msg_id, pos);
        }
        found
    }

    /// Rebuilds one chat's position index from its whole vec
    /// and marks it complete: the only operation that may set
    /// the completeness mark, called where a vec's final order
    /// for now is known (a sort, the archive load, a restore).
    pub(crate) fn rebuild_msg_index(&mut self, chat_id: u64) {
        if let Some(entry) = self.messages.get(&chat_id) {
            let index: HashMap<u64, usize> =
                entry.iter().enumerate().map(|(pos, (_, m))| (m.id, pos)).collect();
            self.msg_index.insert(chat_id, index);
            self.msg_index_complete.insert(chat_id);
        }
    }

    /// Moves one chat's index entry from an old message ID to
    /// a new one at the same position, in step with an in-place
    /// ID bind (a local echo taking its protocol ID). The row
    /// count does not change, so a complete index stays
    /// truthfully complete; leaving the entry on the old ID
    /// would make the completeness mark lie about both IDs,
    /// and `message_position` would then prove a false absence
    /// for the protocol ID.
    pub(crate) fn reindex_message_id(
        &mut self,
        chat_id: u64,
        pos: usize,
        old_id: u64,
        new_id: u64,
    ) {
        if let Some(index) = self.msg_index.get_mut(&chat_id) {
            index.remove(&old_id);
            index.insert(new_id, pos);
        }
    }

    /// Appends one row to a chat's vec and records it in the
    /// position index at the new last position, the push
    /// discipline of `apply_message_upsert` as one operation
    /// for the append sites outside it (local echoes, system
    /// notices). Appending moves no other row, so a complete
    /// index stays truthfully complete. The
    /// caller must push an ID that is unique in the chat: the
    /// index maps one position per ID, and the echo bands the
    /// callers draw from are monotonic counters, so no two
    /// live rows share one.
    pub(crate) fn push_message(
        &mut self,
        chat_id: u64,
        ts: i64,
        msg: Message,
        snapshot: Option<&mut std::collections::HashMap<u64, i64>>,
    ) {
        let msg_id = msg.id;
        let expires_at = msg.expires_at;
        let entry = self.messages.entry(chat_id).or_default();
        entry.push((ts, msg));
        let pos = entry.len() - 1;
        self.msg_index.entry(chat_id).or_default().insert(msg_id, pos);
        self.note_ephemeral(chat_id, msg_id, 0, expires_at);
        // The push grew the vec: the retention window applies
        // here like at every mirror growth point.
        // The snapshot follows the trim contract: a caller
        // whose archive writes for drained rows are still
        // queued (a deferred batch flush) passes the batch's
        // snapshot map, or the drained rows' flag words are
        // lost to the flush and to the expiry purge's keep
        // check.
        self.trim_chat_window(chat_id, snapshot);
    }

    /// Registers one message's expiry in the ephemeral
    /// index, moving its entry when the expiry changed: the
    /// old bucket is named by the caller (the mirror row being
    /// replaced), so the hot upsert path never scans. An
    /// unchanged expiry keeps the existing entry; a zero new
    /// expiry registers nothing.
    pub(crate) fn note_ephemeral(
        &mut self,
        chat_id: u64,
        msg_id: u64,
        old_expires_at: u64,
        new_expires_at: u64,
    ) {
        if old_expires_at != 0 && old_expires_at != new_expires_at {
            self.drop_ephemeral_entry(chat_id, msg_id, old_expires_at);
        }
        if new_expires_at != 0 && old_expires_at != new_expires_at {
            self.ephemeral_index.entry(new_expires_at).or_default().push((chat_id, msg_id));
        }
    }

    /// Registers one message's expiry without disturbing any
    /// existing entry, for rows that are new to the mirror
    /// (the archive apply's seeded rows, a restored
    /// delete-for-me, an un-keep): a duplicate pair is not
    /// added twice.
    pub(crate) fn seed_ephemeral(&mut self, chat_id: u64, msg_id: u64, expires_at: u64) {
        if expires_at == 0 {
            return;
        }
        let bucket = self.ephemeral_index.entry(expires_at).or_default();
        if !bucket.contains(&(chat_id, msg_id)) {
            bucket.push((chat_id, msg_id));
        }
    }

    /// Removes one message's entry from the bucket its expiry
    /// names, pruning the bucket when it empties.
    pub(crate) fn drop_ephemeral_entry(&mut self, chat_id: u64, msg_id: u64, expires_at: u64) {
        if expires_at == 0 {
            return;
        }
        if let Some(bucket) = self.ephemeral_index.get_mut(&expires_at) {
            bucket.retain(|&pair| pair != (chat_id, msg_id));
            if bucket.is_empty() {
                self.ephemeral_index.remove(&expires_at);
            }
        }
    }

    /// Removes every entry naming one message, wherever it
    /// sits: the removal paths' version, which does not know
    /// the message's expiry (the row may already be gone).
    /// The index holds only ephemeral messages, so the scan
    /// is bounded by their count, not the mirror's.
    pub(crate) fn drop_ephemeral(&mut self, chat_id: u64, msg_id: u64) {
        self.ephemeral_index.retain(|_, bucket| {
            bucket.retain(|&pair| pair != (chat_id, msg_id));
            !bucket.is_empty()
        });
    }

    /// Takes every indexed pair whose expiry has arrived at
    /// `now`, leaving later buckets in place. The caller
    /// verifies each pair against the mirror before acting:
    /// an entry can outlive its message (a keep that landed
    /// after registration), and verification is what makes a
    /// stale entry harmless.
    pub(crate) fn take_due_ephemeral(&mut self, now: u64) -> Vec<(u64, u64)> {
        let rest = self.ephemeral_index.split_off(&now.saturating_add(1));
        let due = std::mem::replace(&mut self.ephemeral_index, rest);
        due.into_values().flatten().collect()
    }

    /// Drops one chat's position index and its completeness
    /// mark together, after a structural mutation the index
    /// does not track (a purge, a delete, an expiry sweep).
    /// Lookups for the chat fall back to scans until the next
    /// rebuild.
    pub(crate) fn invalidate_msg_index(&mut self, chat_id: u64) {
        self.msg_index.remove(&chat_id);
        self.msg_index_complete.remove(&chat_id);
    }

    /// Trims one chat's mirrored vec to the background
    /// retention window (see [`MIRROR_RETENTION_BACKGROUND`]):
    /// the oldest rows beyond the cap leave the RAM copy only. The archive store already
    /// holds every row (writes are write-through, and this runs
    /// after the batch flush's store writes in the flush order,
    /// or outside a batch entirely), so a trimmed row is a
    /// paged read away, never lost. Called at the mirror's
    /// growth choke points: the push sites, the upsert
    /// placement's sort, the batch flush's sort step, and the
    /// archive seed's install.
    ///
    /// The position index is rebuilt over the retained vec, so
    /// its completeness mark stays truthful (it covers exactly
    /// the current vec, semantics). The drained rows'
    /// per-message session state goes with them: ephemeral
    /// index entries (the sweep verifies against the mirror,
    /// but a dead entry would still fire a lookup per due
    /// bucket), media references and thumbnails, mentions,
    /// ballots, flags and the view-once and GIF sets. App-level
    /// state keyed by message ID (protocol IDs, sender JIDs,
    /// the receipt log) deliberately stays: its consumers are
    /// all driven by mirrored rows or verify against the
    /// mirror first, and a late receipt for a trimmed message
    /// must still resolve its protocol ID (the receipt arm's
    /// echo-bind fallback is guarded on exactly this, see
    /// `events.rs`). Chats in [`Self::paged_chats`] are never
    /// trimmed: the user extended their window on purpose.
    ///
    /// A caller whose archive writes for the drained rows are
    /// still queued (the batch flush, whose sort step trims
    /// before its write step runs) passes a snapshot map: each
    /// drained message's flag word is recorded there before its
    /// flag-map entry goes, so the queued write can still
    /// resolve the flags the trim is about to forget.
    /// Callers whose writes already landed pass None.
    pub(crate) fn trim_chat_window(
        &mut self,
        chat_id: u64,
        drained_flags: Option<&mut std::collections::HashMap<u64, i64>>,
    ) {
        if self.paged_chats.contains(&chat_id) {
            return;
        }
        let drained: Vec<(i64, Message)> = {
            let Some(entry) = self.messages.get_mut(&chat_id) else {
                return;
            };
            if entry.len() <= MIRROR_RETENTION_BACKGROUND {
                return;
            }
            let excess = entry.len() - MIRROR_RETENTION_BACKGROUND;
            entry.drain(..excess).collect()
        };
        if drained.is_empty() {
            return;
        }
        let drained_ids: std::collections::HashSet<u64> =
            drained.iter().map(|(_, m)| m.id).collect();
        let mut drained_flags = drained_flags;
        for (_, m) in &drained {
            // The flag word goes to the caller's snapshot (if
            // any) before its map entry goes: the snapshot is
            // the only copy a still-queued archive write for
            // this row can resolve from.
            if let Some(snapshot) = drained_flags.as_deref_mut() {
                snapshot.insert(m.id, self.flags.get(&m.id).copied().unwrap_or(0));
            }
            // The by-message removal, not the by-expiry one:
            // a trimmed message must leave no entry behind
            // even if its row's recorded expiry and the index
            // ever drifted apart.
            self.drop_ephemeral(chat_id, m.id);
            self.photo_refs.remove(&m.id);
            self.voice_refs.remove(&m.id);
            self.video_refs.remove(&m.id);
            self.remove_video_thumb(m.id);
            self.poster_refs.remove(&m.id);
            self.video_dims.remove(&m.id);
            self.sticker_refs.remove(&m.id);
            self.sticker_anim.remove(&m.id);
            self.sticker_thumbs.remove(&m.id);
            self.document_refs.remove(&m.id);
            self.document_thumbs.remove(&m.id);
            self.location_thumbs.remove(&m.id);
            self.preview_thumbs.remove(&m.id);
            self.remove_photo_thumb(m.id);
            self.message_mentions.remove(&m.id);
            self.poll_ballots.remove(&m.id);
            self.event_ballots.remove(&m.id);
            self.flags.remove(&m.id);
            self.view_once_ids.remove(&m.id);
            self.gif_videos.remove(&m.id);
        }
        self.server_ids
            .retain(|(chat, _), msg_id| *chat != chat_id || !drained_ids.contains(msg_id));
        // The vec changed shape at the front: rebuild the
        // position index over exactly the retained rows.
        self.rebuild_msg_index(chat_id);
    }

    /// Records one roster change (see
    /// [`Self::roster_generation`]): event application changed
    /// a filter input or a list position. Every mutation path
    /// that writes a filter-relevant chat field or a chat's
    /// activity timestamp must call this when the value
    /// actually moves; a write that restates the current value
    /// must not, so identical re-deliveries stay free.
    pub(crate) fn note_roster_change(&mut self) {
        self.roster_generation = self.roster_generation.wrapping_add(1);
    }

    /// Records one archive starred-set change (see
    /// [`Self::archive_starred_generation`]): an apply path
    /// changed the rows the archive's starred query returns,
    /// or a returned row's starred/deleted bits, outside the
    /// session flag map's witness. Callers bump on the write
    /// landing, never on a write that was skipped or failed,
    /// so a session whose archive never moves never pays a
    /// panel rebuild for it.
    pub(crate) fn note_archive_starred_change(&mut self) {
        self.archive_starred_generation = self.archive_starred_generation.wrapping_add(1);
    }

    /// Resolves a JID recorded in a stored list (the status
    /// privacy list above all) to the canonical person key
    /// it names now. The current report's form map answers
    /// first. A form that map no longer knows may be one a
    /// re-point retired, in which case the retired-form
    /// chain leads to the person, followed transitively (a
    /// second number change retires the first target the
    /// same way) until a form the current map knows or the
    /// chain's end. A form neither map knows passes through
    /// unchanged: it names nobody this device can identify,
    /// which is the foreign-written entry case by design.
    pub(crate) fn resolve_stored_jid(&self, jid: &str) -> String {
        let mut current = jid;
        let mut seen = std::collections::HashSet::new();
        loop {
            if let Some(canonical) = self.saved_contact_forms.get(current) {
                return canonical.clone();
            }
            if !seen.insert(current) {
                break;
            }
            match self.retired_contact_forms.get(current) {
                Some((next, _step)) => current = next.as_str(),
                None => break,
            }
        }
        current.to_owned()
    }

    /// Every other JID form this session knows for the person
    /// `jid` names: the saved-contacts form
    /// map pairs each alternate form with the person's
    /// canonical JID, so the counterparts of a form are the
    /// canonical key itself plus every form mapped to it. A
    /// JID no report has paired has no known counterpart and
    /// the result is empty.
    pub(crate) fn counterpart_jids(&self, jid: &str) -> Vec<String> {
        let canonical = self.resolve_stored_jid(jid);
        let mut forms: Vec<String> = self
            .saved_contact_forms
            .iter()
            .filter(|(_, target)| *target == &canonical)
            .map(|(form, _)| form.clone())
            .collect();
        if canonical != jid && !forms.contains(&canonical) {
            forms.push(canonical);
        }
        forms.retain(|form| form != jid);
        forms
    }

    /// Feeds one display name into the name directory under
    /// the JID it arrived with and under every counterpart
    /// form the session knows for that person: a mention
    /// of the person can carry either
    /// form, and the directory is keyed by exact JID, so a
    /// single-form insert leaves the other form's mentions
    /// unresolved even though the session knows the name.
    pub(crate) fn insert_name_all_forms(&mut self, jid: &str, name: &str) {
        self.names.insert(jid.to_owned(), name.to_owned());
        for form in self.counterpart_jids(jid) {
            self.names.insert(form, name.to_owned());
        }
    }

    /// Resolves a display name for a JID through the name
    /// directory, following the person's counterpart forms
    /// when the exact form carries no entry:
    /// the read-side half of the both-forms rule, for names
    /// that entered the directory before the form pairing was
    /// learned.
    pub(crate) fn names_resolve(&self, jid: &str) -> Option<&str> {
        if let Some(name) = self.names.get(jid) {
            return Some(name.as_str());
        }
        self.counterpart_jids(jid).iter().find_map(|form| self.names.get(form).map(String::as_str))
    }

    /// Resolves the asserted verification tier for a JID
    /// through the level book, across every form the session
    /// knows for the person: an
    /// assertion is recorded under the form the message
    /// envelope carried, which need not be the form the chat
    /// is keyed by, so an exact-form-only read under-badges a
    /// person the session knows under two forms. Every known
    /// form's entry folds in, the exact form included, and
    /// entries that disagree resolve to the lower tier: the
    /// badge is granted only on an unambiguous top-tier
    /// assertion, and a downgrade asserted under either form
    /// withholds it, even while the other form's older
    /// top-tier entry stands.
    pub(crate) fn verified_level_resolve(&self, jid: &str) -> Option<&str> {
        let mut found: Option<&str> = self.verified_levels.get(jid).map(String::as_str);
        for form in self.counterpart_jids(jid) {
            if let Some(level) = self.verified_levels.get(&form) {
                match found {
                    None => found = Some(level.as_str()),
                    Some(prev) if prev != level.as_str() && prev == "high" => {
                        found = Some(level.as_str());
                    }
                    _ => {}
                }
            }
        }
        found
    }

    /// An order-independent fold of the asserted-tier book:
    /// any assertion landing or changing moves
    /// the fold, so the chat list's badge memo rebuilds on a
    /// downgrade even when the roster and the name book stand
    /// still. A wrapping sum of per-entry hashes: HashMap
    /// iteration order cannot move it.
    pub(crate) fn verified_levels_fold(&self) -> u64 {
        self.verified_levels
            .iter()
            .map(|(jid, level)| {
                let mut h: u64 = 0xcbf2_9ce4_8422_2325;
                for b in jid.bytes().chain(level.bytes()) {
                    h ^= u64::from(b);
                    h = h.wrapping_mul(0x0100_0000_01b3);
                }
                h
            })
            .fold(0u64, u64::wrapping_add)
    }

    /// Resolves a stored-list entry the way a heal at
    /// data-landing time must: the retired-form chain is
    /// consulted BEFORE the current form map. The two
    /// resolutions differ only for a form the current map
    /// knows that also carries a retired edge, and by the
    /// learning discipline that combination exists only in
    /// the window after the report that learned the edge: a
    /// form that changed hands inside one report step (its
    /// old owner re-pointed and the form was re-saved under
    /// a new contact in the same step) is in the new map
    /// under its new holder, with a fresh edge to its old
    /// owner. An entry recorded before that step names the
    /// old owner, so a heal reads it through the edge; an
    /// entry written after the step names the current
    /// holder, which is why the post-time and editor paths
    /// keep [`Self::resolve_stored_jid`]'s current-map-first
    /// order and only the heals (the report migration and
    /// the account-record adoption, the two places an
    /// entry's vintage is known to predate the report) use
    /// this one.
    ///
    /// The chain is followed transitively under the step
    /// discipline each edge is stamped with (see
    /// [`Self::retired_contact_forms`]): the first edge is
    /// unconstrained, and an edge out of a node the walk
    /// arrived at is followed only when its step is strictly
    /// later than the step of the edge that arrived there.
    /// A same-step or older edge ends the walk at the
    /// arrived-at node, which the closing lookup then
    /// settles through the current form map. The step is
    /// what separates the two ways an edge can sit out of a
    /// key the walk lands on. Learned in the SAME step as
    /// the arriving edge, it is a different person's move:
    /// a follow target is by construction a canonical key
    /// of the report that learned the arriving edge, so the
    /// walk has landed on the entry's person's current key,
    /// and an edge out of that key learned with the same
    /// report is its previous holder vacating it (the
    /// number handoff); following it would retarget the
    /// entry one person too far. A same-step swap is the
    /// same shape twice over, and the walk ends at the
    /// first key reached, the entry's own person's new key.
    /// Learned in a LATER step, the edge speaks for the
    /// person who stood under that key once the arriving
    /// move landed: they moved again in a subsequent
    /// report, and a heal that runs later still (an account
    /// record first fetched after both moves) follows both
    /// edges to reach them, even when the intermediate key
    /// has since been recycled to another contact, whose
    /// claim on it the current map records but who did not
    /// make the later move the edge records. The cycle
    /// guard remains only as a net for shapes the learning
    /// discipline does not produce.
    pub(crate) fn resolve_stored_jid_follow_first(&self, jid: &str) -> String {
        let mut current = jid;
        let mut seen = std::collections::HashSet::new();
        let mut arrived_step: Option<u64> = None;
        loop {
            if !seen.insert(current) {
                break;
            }
            match self.retired_contact_forms.get(current) {
                Some((next, step)) => {
                    if arrived_step.is_some_and(|arrived| *step <= arrived) {
                        break;
                    }
                    arrived_step = Some(*step);
                    current = next.as_str();
                }
                None => break,
            }
        }
        if let Some(canonical) = self.saved_contact_forms.get(current) {
            return canonical.clone();
        }
        current.to_owned()
    }

    /// Carries one stored-list entry across a saved-contacts
    /// report (or an account-record adoption): the healed
    /// form of the entry, or `None` when the entry names
    /// nobody any more and must drop out of the list. An
    /// entry carrying a retired edge follows its person
    /// through [`Self::resolve_stored_jid_follow_first`]. An
    /// entry naming an orphaned form (see
    /// [`Self::orphaned_contact_forms`]) drops: its person
    /// left the saved set, the form belongs to someone else
    /// now, and no follow exists, so keeping the entry would
    /// retarget it to the form's new holder. Any other entry
    /// the current report knows is left exactly as recorded,
    /// and one no map knows resolves through the post-time
    /// resolution (the retired chain for a form that retired
    /// in an earlier step, else the entry itself, the
    /// foreign-written case).
    pub(crate) fn heal_stored_entry(&self, jid: &str) -> Option<String> {
        if self.retired_contact_forms.contains_key(jid) {
            return Some(self.resolve_stored_jid_follow_first(jid));
        }
        if self.orphaned_contact_forms.contains(jid) {
            return None;
        }
        if self.saved_contact_forms.contains_key(jid) {
            return Some(jid.to_owned());
        }
        Some(self.resolve_stored_jid(jid))
    }

    /// Records one unit of sync work being applied: any event
    /// the drain applies while the episode's reported progress
    /// sits at its ceiling. The work still landing then (a
    /// tail of receipts, messages and history chunks, not just
    /// app-state patches) is the finishing phase: the flag the
    /// status row reads for its "finishing" label. Work applied
    /// before the ceiling, or outside an episode, changes
    /// nothing. The flag is a phase label only: no progress
    /// value is extrapolated or invented here.
    pub(crate) fn note_sync_work_applied(&mut self) {
        if self.syncing && self.sync_percent == Some(99) {
            self.sync_finishing = true;
        }
    }

    /// Records one app-state patch event (an archive, pin, mute,
    /// star or read-state change) being applied: the patch arms'
    /// share of [`Self::note_sync_work_applied`], kept as its
    /// own entry point because a patch can also be applied
    /// outside the drain's per-event note.
    pub(crate) fn note_app_state_patch(&mut self) {
        self.note_sync_work_applied();
    }

    /// The position of one chat in the app's chat list, through
    /// the validated position map (see [`Self::chat_positions`]):
    /// a cached position counts only when the row there still
    /// carries the ID; on any doubt the list is scanned and the
    /// map repaired from the scan, so the answer is always the
    /// scan's answer, just usually faster.
    pub(crate) fn chat_position(&mut self, chats: &[Chat], chat_id: u64) -> Option<usize> {
        if let Some(pos) = self.chat_positions.get(&chat_id).copied() {
            if chats.get(pos).is_some_and(|c| c.id == chat_id) {
                return Some(pos);
            }
        }
        let found = chats.iter().position(|c| c.id == chat_id);
        match found {
            Some(pos) => {
                self.chat_positions.insert(chat_id, pos);
            }
            None => {
                self.chat_positions.remove(&chat_id);
            }
        }
        found
    }

    /// Rebuilds the chat position map from the whole list, at
    /// the points where the list's order is final for now (the
    /// flush's own sort, a removal the event path applied):
    /// every position the map then serves is exact until the
    /// next reorder.
    pub(crate) fn rebuild_chat_positions(&mut self, chats: &[Chat]) {
        self.chat_positions = chats.iter().enumerate().map(|(pos, c)| (c.id, pos)).collect();
    }
}

/// What the connect screen's QR area may present, decided from
/// session state alone. This is the pairing gate: the `Live`
/// variant, the only one that carries a matrix to paint, is
/// reachable only while a session is in a pairable status AND
/// holds a payload that session's backend delivered (and whose
/// validity window the expiry sweep has not yet closed). Every
/// other state presents words, never a code-shaped graphic, so a
/// dead QR with a waiting-for-scan status is impossible by
/// construction rather than by painter discipline.
pub(crate) enum ConnectQr<'a> {
    /// A current server-issued payload is on screen.
    Live(&'a QrMatrix),
    /// A live start was attempted and failed before any session
    /// existed; carries the plain-language reason.
    StartFailed(&'a str),
    /// A session exists and is working toward a payload (or a
    /// fresh one, after a rotation gap).
    Connecting,
    /// The session is down, ended, or already linked: pairing is
    /// not possible from it right now. Carries the status so the
    /// screen can name it.
    Unavailable(&'a LinkStatus),
    /// No live start was ever requested (demo mode): pairing here
    /// is not real and must say so.
    Demo,
    /// A session ended by logging out and none has started
    /// since: the device is unlinked and can link again.
    LoggedOut,
}

impl crate::state::App {
    /// The connect screen's QR-area state (see [`ConnectQr`]).
    pub(crate) fn connect_qr(&self) -> ConnectQr<'_> {
        if let Some(message) = &self.session.live_start_error {
            return ConnectQr::StartFailed(message);
        }
        let Some(session) = &self.session.live else {
            if self.session.logged_out {
                return ConnectQr::LoggedOut;
            }
            return ConnectQr::Demo;
        };
        match session.status {
            LinkStatus::Starting => ConnectQr::Connecting,
            LinkStatus::WaitingQr | LinkStatus::CodeReady => match &session.qr {
                Some(matrix) => ConnectQr::Live(matrix),
                None => ConnectQr::Connecting,
            },
            _ => ConnectQr::Unavailable(&session.status),
        }
    }

    /// Drops the held QR payload once its validity window has
    /// closed. Runs beside the pairing-code expiry in the
    /// per-frame backend poll: a rotation normally replaces the
    /// payload long before this fires, so it is the backstop for
    /// a library that goes quiet without an exhaustion event.
    pub(super) fn sweep_qr_expiry(&mut self) {
        if let Some(session) = &mut self.session.live {
            let expired = session.qr.is_some()
                && session.qr_expires_at.is_some_and(|at| at <= std::time::Instant::now());
            if expired {
                session.clear_qr();
            }
        }
    }
}

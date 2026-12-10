//! Business surfaces' live wiring (parity P10): the apply
//! side of the backend's business, label and quick-reply
//! events, the user actions that send the matching commands,
//! and the archive write-through that makes the synced sets
//! survive a restart.
//!
//! Discipline, per the design standard: label and quick
//! reply saves and toggles apply optimistically with a
//! pending snapshot and roll back on the family's typed
//! failure event; deletions wait for their ack (the
//! clear-chat discipline), because the sync echo of a delete
//! is indistinguishable from another device's. Fetches answer
//! with typed Fetched/Failed pairs and are never optimistic.

use super::*;
use crate::state::{OrderDialog, OrderDialogState};

/// The cutoff a fresh removal of `filehash` is recorded
/// with: the newest archived occurrence's timestamp when
/// the archive scan holds the sticker, so the removal
/// covers the occurrences the archive knows and no more;
/// `now` when it holds none, so occurrences that arrive
/// later through history sync still land on the right
/// side of the removal (their timestamps predate the
/// arrival; a later use postdates it).
fn recent_removal_cutoff(
    scan: &[(String, backend::StickerRef, i64)],
    filehash: &str,
    now: i64,
) -> i64 {
    scan.iter().find(|(hash, _, _)| hash == filehash).map_or(now, |(_, _, ts)| *ts)
}

/// Whether the synced removal of `filehash` suppresses
/// its newest archived occurrence at `newest_ts`: the
/// removal covers occurrences at or before its cutoff,
/// and a use after the cutoff is recent again
pub(crate) fn recent_sticker_suppressed(
    removals: &std::collections::HashMap<String, i64>,
    filehash: &str,
    newest_ts: i64,
) -> bool {
    removals.get(filehash).is_some_and(|cutoff| newest_ts <= *cutoff)
}

impl crate::state::App {
    /// Loads the persisted label and quick-reply sets from
    /// the archive at live start: the launch seed the sync
    /// events then correct. The synced sticker sets load here
    /// too, on the same discipline: they are archive-persisted
    /// account sets the sync events keep current.
    pub(super) fn load_business_archive(&mut self, store: &store::Store) {
        let labels_loaded = match store.labels() {
            Ok(labels) => {
                self.panels.business.labels = labels;
                true
            }
            Err(_) => false,
        };
        if let Ok(rows) = store.chat_labels() {
            for (label_id, chat_jid) in rows {
                self.panels.business.chat_labels.entry(chat_jid).or_default().insert(label_id);
            }
        }
        if let Ok(rows) = store.message_labels() {
            for (label_id, chat_jid, message_id) in rows {
                self.panels
                    .business
                    .message_labels
                    .entry((chat_jid, message_id))
                    .or_default()
                    .insert(label_id);
            }
        }
        // Associations whose label no longer exists leave
        // with the load: an archive written before the
        // deletion guard can hold them, and no surface can
        // remove an association for a label that is not
        // there. The prune runs only when the definitions
        // load succeeded: on its error the label list is
        // empty for a reason that says nothing about the
        // associations, and pruning against it would delete
        // every one of them from the archive.
        if labels_loaded {
            let defined: std::collections::HashSet<&str> =
                self.panels.business.labels.iter().map(|l| l.id.as_str()).collect();
            let mut orphan_chats: Vec<(String, String)> = Vec::new();
            for (chat_jid, set) in &mut self.panels.business.chat_labels {
                set.retain(|label_id| {
                    let keep = defined.contains(label_id.as_str());
                    if !keep {
                        orphan_chats.push((label_id.clone(), chat_jid.clone()));
                    }
                    keep
                });
            }
            for (label_id, chat_jid) in orphan_chats {
                let _ = store.set_chat_label(&label_id, &chat_jid, false);
            }
            let mut orphan_messages: Vec<(String, String, String)> = Vec::new();
            for ((chat_jid, message_id), set) in &mut self.panels.business.message_labels {
                set.retain(|label_id| {
                    let keep = defined.contains(label_id.as_str());
                    if !keep {
                        orphan_messages.push((
                            label_id.clone(),
                            chat_jid.clone(),
                            message_id.clone(),
                        ));
                    }
                    keep
                });
            }
            for (label_id, chat_jid, message_id) in orphan_messages {
                let _ = store.set_message_label(&label_id, &chat_jid, &message_id, false);
            }
        }
        if let Ok(replies) = store.quick_replies() {
            self.panels.business.quick_replies = replies;
        }
        if let Ok(favorites) = store.sticker_favorites() {
            self.session.synced_sticker_favorites = favorites.into_iter().collect();
        }
        if let Ok(removals) = store.recent_sticker_removal_cutoffs() {
            // A cutoff stored before cutoffs existed is
            // unresolved: resolve it against the archive
            // scan the way a fresh removal resolves, and
            // write the resolved map back so the migration
            // happens once.
            let scan = store.sticker_refs_by_filehash().unwrap_or_default();
            let now = i64::try_from(unix_now_secs()).unwrap_or(0);
            let mut migrated = false;
            for (hash, cutoff) in removals {
                let cutoff = match cutoff {
                    Some(cutoff) => cutoff,
                    None => {
                        migrated = true;
                        recent_removal_cutoff(&scan, &hash, now)
                    }
                };
                self.session.synced_recent_sticker_removals.insert(hash, cutoff);
            }
            if migrated {
                self.persist_recent_sticker_removals(store);
            }
        }
    }

    /// Writes the removal map through to the archive in
    /// stored (sorted) order, so the persisted copy always
    /// mirrors the in-memory one.
    fn persist_recent_sticker_removals(&self, store: &store::Store) {
        let mut removals: Vec<(String, i64)> = self
            .session
            .synced_recent_sticker_removals
            .iter()
            .map(|(hash, cutoff)| (hash.clone(), *cutoff))
            .collect();
        removals.sort();
        let _ = store.set_recent_sticker_removal_cutoffs(&removals);
    }

    fn business_store(&self) -> Option<&store::Store> {
        self.session.live.as_ref().and_then(|s| s.store.as_ref())
    }

    // Stickers: sync adoption

    /// Adopts one synced sticker-favorite change: the set is
    /// the picker's Favorites section membership, and every
    /// change writes through to the archive, so a restart
    /// shows the same set the sync last reported.
    pub(super) fn apply_sticker_favorite_changed(&mut self, filehash: String, favorite: bool) {
        if favorite {
            self.session.synced_sticker_favorites.insert(filehash);
        } else {
            self.session.synced_sticker_favorites.remove(&filehash);
        }
        if let Some(store) = self.business_store() {
            let favorites: Vec<String> =
                self.session.synced_sticker_favorites.iter().cloned().collect();
            let _ = store.set_sticker_favorites(&favorites);
        }
    }

    /// Adopts one synced recent-sticker removal: the
    /// filehash joins the persisted removal map with the
    /// cutoff its occurrences are judged against, so
    /// the removal suppresses the uses that predate it and
    /// a later use revives the sticker in Recents. A repeat
    /// removal keeps the later cutoff: it covers at least
    /// everything the earlier one did.
    pub(super) fn apply_recent_sticker_removed(&mut self, filehash: String) {
        let now = i64::try_from(unix_now_secs()).unwrap_or(0);
        let cutoff = self
            .business_store()
            .and_then(|store| store.sticker_refs_by_filehash().ok())
            .map_or(now, |scan| recent_removal_cutoff(&scan, &filehash, now));
        let entry = self.session.synced_recent_sticker_removals.entry(filehash).or_insert(cutoff);
        *entry = (*entry).max(cutoff);
        if let Some(store) = self.business_store() {
            self.persist_recent_sticker_removals(store);
        }
    }

    // Labels: sync adoption

    /// Adopts one label definition report: a save, a rename
    /// or recolor from any device, a deletion, or one line of
    /// the pairing-time full sync. Also settles a pending own
    /// save for the same label: the sync state is the truth
    /// either way.
    pub(super) fn apply_label_edited(
        &mut self,
        label_id: String,
        name: Option<String>,
        color: Option<i32>,
        predefined_id: Option<i32>,
        list_type: Option<i32>,
        deleted: bool,
    ) {
        self.panels.business.pending_label_saves.remove(&label_id);
        if self
            .panels
            .business
            .label_editor
            .as_ref()
            .is_some_and(|f| f.id.as_deref() == Some(&label_id))
        {
            self.panels.business.label_editor = None;
            self.panels.business.label_editor_error = None;
        }
        if deleted {
            self.remove_label_everywhere(&label_id);
            return;
        }
        self.panels.business.deleted_label_ids.remove(&label_id);
        let label = backend::LiveLabel {
            id: label_id.clone(),
            name: name.unwrap_or_default(),
            color: color.unwrap_or(0),
            predefined_id,
            list_type,
        };
        match self.panels.business.labels.iter_mut().find(|l| l.id == label_id) {
            Some(slot) => *slot = label.clone(),
            None => self.panels.business.labels.push(label.clone()),
        }
        if let Some(store) = self.business_store() {
            let _ = store.set_label(&label);
        }
    }

    /// Removes a label and every association it had, from the
    /// mirror and the archive. Shared by the sync deletion
    /// report and the delete ack. The id is tombstoned here,
    /// on the shared path, so a late association report is
    /// refused whichever of the two reported the deletion.
    fn remove_label_everywhere(&mut self, label_id: &str) {
        self.panels.business.deleted_label_ids.insert(label_id.to_owned());
        // The editor for the deleted label closes with it,
        // on this shared path: a save submitted from a stale
        // editor would recreate the label server-side (the
        // backend maps a save for an unknown id to a create).
        if self
            .panels
            .business
            .label_editor
            .as_ref()
            .is_some_and(|f| f.id.as_deref() == Some(label_id))
        {
            self.panels.business.label_editor = None;
            self.panels.business.label_editor_error = None;
        }
        self.panels.business.labels.retain(|l| l.id != label_id);
        for set in self.panels.business.chat_labels.values_mut() {
            set.remove(label_id);
        }
        for set in self.panels.business.message_labels.values_mut() {
            set.remove(label_id);
        }
        if self.panels.business.label_filter.as_deref() == Some(label_id) {
            self.panels.business.label_filter = None;
        }
        // In-flight own actions for the label die with it:
        // a failure landing after the deletion must find
        // no snapshot to roll back over it.
        self.panels.business.pending_label_saves.remove(label_id);
        self.panels.business.pending_chat_labels.retain(|(id, _), _| id.as_str() != label_id);
        self.panels.business.pending_message_labels.retain(|(id, _, _), _| id.as_str() != label_id);
        if let Some(store) = self.business_store() {
            let _ = store.delete_label(label_id);
        }
    }

    /// Adopts one chat-label association report and settles a
    /// pending own toggle for the same pair.
    pub(super) fn apply_chat_label_changed(
        &mut self,
        label_id: String,
        chat_jid: String,
        labeled: bool,
    ) {
        self.panels.business.pending_chat_labels.remove(&(label_id.clone(), chat_jid.clone()));
        if labeled && self.panels.business.deleted_label_ids.contains(&label_id) {
            return;
        }
        set_association(
            &mut self.panels.business.chat_labels,
            chat_jid.clone(),
            &label_id,
            labeled,
        );
        if let Some(store) = self.business_store() {
            let _ = store.set_chat_label(&label_id, &chat_jid, labeled);
        }
    }

    /// Adopts one message-label association report and
    /// settles a pending own toggle for the same triple.
    pub(super) fn apply_message_label_changed(
        &mut self,
        label_id: String,
        chat_jid: String,
        message_id: String,
        labeled: bool,
    ) {
        self.panels.business.pending_message_labels.remove(&(
            label_id.clone(),
            chat_jid.clone(),
            message_id.clone(),
        ));
        if labeled && self.panels.business.deleted_label_ids.contains(&label_id) {
            return;
        }
        set_association(
            &mut self.panels.business.message_labels,
            (chat_jid.clone(), message_id.clone()),
            &label_id,
            labeled,
        );
        if let Some(store) = self.business_store() {
            let _ = store.set_message_label(&label_id, &chat_jid, &message_id, labeled);
        }
    }

    /// Rolls one failed label action back to its pending
    /// snapshot and says so: the optimistic apply is undone
    /// exactly, never approximated.
    pub(super) fn apply_label_action_failed(
        &mut self,
        action: backend::LabelAction,
        message: String,
    ) {
        match action {
            backend::LabelAction::Save { label_id, .. } => {
                if let Some(previous) = self.panels.business.pending_label_saves.remove(&label_id) {
                    if !self.panels.business.deleted_label_ids.contains(&label_id) {
                        match previous {
                            Some(label) => {
                                match self
                                    .panels
                                    .business
                                    .labels
                                    .iter_mut()
                                    .find(|l| l.id == label_id)
                                {
                                    Some(slot) => *slot = label,
                                    None => self.panels.business.labels.push(label),
                                }
                            }
                            None => self.panels.business.labels.retain(|l| l.id != label_id),
                        }
                    }
                }
                if self.panels.business.label_editor.is_some()
                    && !self.panels.business.deleted_label_ids.contains(&label_id)
                {
                    self.panels.business.label_editor_error = Some(message.clone());
                    self.panels.business.label_editor_error_reportable = true;
                }
            }
            backend::LabelAction::SetChat { label_id, chat_jid, .. } => {
                if let Some(was) = self
                    .panels
                    .business
                    .pending_chat_labels
                    .remove(&(label_id.clone(), chat_jid.clone()))
                {
                    if !self.panels.business.deleted_label_ids.contains(&label_id) {
                        set_association(
                            &mut self.panels.business.chat_labels,
                            chat_jid,
                            &label_id,
                            was,
                        );
                    }
                }
            }
            backend::LabelAction::SetMessage { label_id, chat_jid, message_id, .. } => {
                if let Some(was) = self.panels.business.pending_message_labels.remove(&(
                    label_id.clone(),
                    chat_jid.clone(),
                    message_id.clone(),
                )) {
                    if !self.panels.business.deleted_label_ids.contains(&label_id) {
                        set_association(
                            &mut self.panels.business.message_labels,
                            (chat_jid, message_id),
                            &label_id,
                            was,
                        );
                    }
                }
            }
        }
        self.shell.notice = Some(crate::state::Notice::error(message));
    }

    /// The delete ack: the label goes everywhere at once.
    pub(super) fn apply_label_deleted(&mut self, label_id: String) {
        self.remove_label_everywhere(&label_id);
    }

    /// A delete the server refused: nothing was applied, so
    /// there is nothing to roll back; the failure is spoken.
    pub(super) fn apply_label_delete_failed(&mut self, message: String) {
        self.shell.notice = Some(crate::state::Notice::error(message));
    }

    // Labels: user actions

    /// Generates an id for a new label or quick reply:
    /// session-unique without a clock read at the call site.
    fn next_business_id(&mut self, prefix: &str) -> String {
        self.panels.business.id_counter += 1;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        format!("{prefix}-{stamp}-{}", self.panels.business.id_counter)
    }

    /// Submits the label editor: validates, applies at once
    /// with a snapshot, and sends the save.
    pub(crate) fn submit_label_editor(&mut self) {
        let (draft_name, draft_id, color) = match &self.panels.business.label_editor {
            Some(form) => (form.name.clone(), form.id.clone(), form.color),
            None => return,
        };
        let name = draft_name.trim().to_owned();
        let labels = &self.panels.business.labels;
        if let Some(key) = crate::labels::label_name_error(labels, draft_id.as_deref(), &name) {
            self.panels.business.label_editor_error = Some(crate::i18n::t(key));
            self.panels.business.label_editor_error_reportable = false;
            return;
        }
        let (id, is_new) = match draft_id {
            Some(id) => (id, false),
            None => (self.next_business_id("label"), true),
        };
        // Dispatch first: the apply below is
        // local state the failure event would roll back,
        // and that event can only answer a command that
        // left.
        if !self.send_backend_outcome(backend::BackendCommand::SaveLabel {
            label_id: id.clone(),
            name: name.clone(),
            color,
        }) {
            return;
        }
        let label = backend::LiveLabel {
            id: id.clone(),
            name: name.clone(),
            color,
            predefined_id: None,
            list_type: None,
        };
        let previous = self.panels.business.labels.iter().find(|l| l.id == id).cloned();
        if !is_new {
            if let Some(slot) = self.panels.business.labels.iter_mut().find(|l| l.id == id) {
                slot.name = name.clone();
                slot.color = color;
            }
        } else {
            self.panels.business.labels.push(label);
        }
        // The first in-flight save's snapshot stands: a
        // second submit from the still-open editor
        // must not overwrite it with the optimistic value,
        // or a double failure restores the rejected edit.
        self.panels.business.pending_label_saves.entry(id.clone()).or_insert(previous);
        self.panels.business.label_editor_error = None;
        if let Some(form) = &mut self.panels.business.label_editor {
            form.id = Some(id.clone());
        }
    }

    /// Asks for the delete confirmation for one label.
    pub(crate) fn request_delete_label(&mut self, label_id: &str) {
        let name = self
            .panels
            .business
            .labels
            .iter()
            .find(|l| l.id == label_id)
            .map_or_else(|| label_id.to_owned(), |l| l.name.clone());
        self.shell.ui_confirm =
            Some(crate::state::UiConfirm::DeleteLabel { label_id: label_id.to_owned(), name });
    }

    /// Sends the confirmed label deletion. Nothing is applied
    /// locally: the ack (or the sync deletion report) removes
    /// the label.
    pub(crate) fn delete_label_confirmed(&mut self, label_id: &str) {
        self.send_backend(backend::BackendCommand::DeleteLabel { label_id: label_id.to_owned() });
    }

    /// Toggles one label on one chat: optimistic, with the
    /// previous state snapshotted for the failure rollback.
    pub(crate) fn set_chat_label(&mut self, label_id: &str, chat_id: u64, labeled: bool) {
        let Some(chat_jid) = self.live_jid(chat_id) else { return };
        let was = self
            .panels
            .business
            .chat_labels
            .get(&chat_jid)
            .is_some_and(|set| set.contains(label_id));
        if was == labeled {
            return;
        }
        // Dispatch first, the label editor's
        // discipline.
        if !self.send_backend_outcome(backend::BackendCommand::SetChatLabel {
            label_id: label_id.to_owned(),
            chat_jid: chat_jid.clone(),
            labeled,
        }) {
            return;
        }
        self.panels
            .business
            .pending_chat_labels
            .entry((label_id.to_owned(), chat_jid.clone()))
            .or_insert(was);
        set_association(&mut self.panels.business.chat_labels, chat_jid, label_id, labeled);
    }

    /// Toggles one label on one message: optimistic, like the
    /// chat toggle. The message is addressed by its protocol
    /// id, resolved from the session's binding.
    pub(crate) fn set_message_label(
        &mut self,
        label_id: &str,
        chat_id: u64,
        msg_id: u64,
        labeled: bool,
    ) {
        let (Some(chat_jid), Some(proto_id)) =
            (self.live_jid(chat_id), self.session.protocol_ids.get(&msg_id).cloned())
        else {
            return;
        };
        let key = (chat_jid.clone(), proto_id.clone());
        let was =
            self.panels.business.message_labels.get(&key).is_some_and(|set| set.contains(label_id));
        if was == labeled {
            return;
        }
        // Dispatch first, the label editor's
        // discipline.
        if !self.send_backend_outcome(backend::BackendCommand::SetMessageLabel {
            label_id: label_id.to_owned(),
            chat_jid: chat_jid.clone(),
            message_id: proto_id.clone(),
            labeled,
        }) {
            return;
        }
        self.panels
            .business
            .pending_message_labels
            .entry((label_id.to_owned(), chat_jid.clone(), proto_id.clone()))
            .or_insert(was);
        set_association(&mut self.panels.business.message_labels, key, label_id, labeled);
    }

    // Quick replies: sync adoption and actions

    /// Adopts one quick reply report (a save from any device,
    /// a deletion, or one line of the full sync) and settles
    /// a pending own save for the same id.
    pub(super) fn apply_quick_reply_edited(
        &mut self,
        reply: backend::LiveQuickReply,
        deleted: bool,
    ) {
        self.panels.business.pending_quick_saves.remove(&reply.id);
        if deleted {
            self.panels.business.quick_replies.retain(|r| r.id != reply.id);
            if let Some(store) = self.business_store() {
                let _ = store.delete_quick_reply(&reply.id);
            }
            return;
        }
        match self.panels.business.quick_replies.iter_mut().find(|r| r.id == reply.id) {
            Some(slot) => *slot = reply.clone(),
            None => self.panels.business.quick_replies.push(reply.clone()),
        }
        if let Some(store) = self.business_store() {
            let _ = store.set_quick_reply(&reply);
        }
    }

    /// Rolls one failed quick reply save back to its snapshot.
    pub(super) fn apply_quick_reply_failed(&mut self, id: String, message: String) {
        if let Some(previous) = self.panels.business.pending_quick_saves.remove(&id) {
            match previous {
                Some(reply) => {
                    match self.panels.business.quick_replies.iter_mut().find(|r| r.id == id) {
                        Some(slot) => *slot = reply,
                        None => self.panels.business.quick_replies.push(reply),
                    }
                }
                None => self.panels.business.quick_replies.retain(|r| r.id != id),
            }
        }
        self.shell.notice = Some(crate::state::Notice::error(message));
    }

    /// The quick reply delete ack.
    pub(super) fn apply_quick_reply_deleted(&mut self, id: String) {
        self.panels.business.quick_replies.retain(|r| r.id != id);
        if let Some(store) = self.business_store() {
            let _ = store.delete_quick_reply(&id);
        }
    }

    /// A quick reply delete the server refused.
    pub(super) fn apply_quick_reply_delete_failed(&mut self, message: String) {
        self.shell.notice = Some(crate::state::Notice::error(message));
    }

    // Business profiles, catalogs, orders: fetches

    /// Asks for one chat's business profile unless it is
    /// already here or on its way. Called when a DM's profile
    /// dock opens.
    pub(crate) fn ensure_business_profile(&mut self, chat_jid: &str) {
        // A recorded failure latches: the caller
        // runs every frame while the dock paints, so an
        // unlatched failure re-dispatched at frame rate.
        // The latch clears when the dock closes, so a
        // reopened dock asks again. The fetching mark arms
        // only on a dispatched outcome.
        if self.session.live.is_none()
            || self.panels.business.profiles.contains_key(chat_jid)
            || self.panels.business.profile_fetching.contains(chat_jid)
            || self.panels.business.profiles_failed.contains_key(chat_jid)
        {
            return;
        }
        if self.send_backend_outcome(backend::BackendCommand::FetchBusinessProfile {
            chat_jid: chat_jid.to_owned(),
        }) {
            self.panels.business.profile_fetching.insert(chat_jid.to_owned());
        } else {
            self.panels
                .business
                .profiles_failed
                .insert(chat_jid.to_owned(), crate::i18n::t("notice.dispatch_failed"));
        }
    }

    /// Adopts one business profile answer.
    pub(super) fn apply_business_profile_fetched(
        &mut self,
        chat_jid: String,
        profile: Option<backend::LiveBusinessProfile>,
    ) {
        self.panels.business.profile_fetching.remove(&chat_jid);
        self.panels.business.profiles_failed.remove(&chat_jid);
        self.panels.business.profiles.insert(chat_jid, profile);
    }

    /// Records one business profile fetch failure.
    pub(super) fn apply_business_profile_fetch_failed(
        &mut self,
        chat_jid: String,
        message: String,
    ) {
        self.panels.business.profile_fetching.remove(&chat_jid);
        self.panels.business.profiles_failed.insert(chat_jid, message);
    }

    /// Opens the dock's catalog view for one business and
    /// starts its first page and collections fetches.
    /// Adopts one catalog page: products append, hidden ones
    /// are dropped at the door (they are merchant-side data,
    /// not customer-facing).
    pub(super) fn apply_catalog_fetched(
        &mut self,
        chat_jid: String,
        products: Vec<backend::LiveProduct>,
        after_cursor: Option<String>,
    ) {
        let state = self.panels.business.catalogs.entry(chat_jid).or_insert_with(|| {
            crate::state::CatalogState {
                products: Vec::new(),
                after: None,
                loading: false,
                failed: None,
                collections: None,
                collections_failed: None,
                collections_loading: false,
                landed: false,
            }
        });
        state.loading = false;
        state.failed = None;
        state.landed = true;
        for product in products {
            // A page that answers twice lands once: the same
            // product id never appends again.
            if !product.hidden && !state.products.iter().any(|p| p.id == product.id) {
                state.products.push(product);
            }
        }
        state.after = after_cursor;
    }

    /// Records one catalog page failure.
    pub(super) fn apply_catalog_fetch_failed(&mut self, chat_jid: String, message: String) {
        // The entry is created here too: the
        // openers insert no state, so a first-page failure
        // had nowhere to land and the panel loaded forever.
        let state = self.panels.business.catalogs.entry(chat_jid).or_insert_with(|| {
            crate::state::CatalogState {
                products: Vec::new(),
                after: None,
                loading: false,
                failed: None,
                collections: None,
                collections_failed: None,
                collections_loading: false,
                landed: false,
            }
        });
        state.loading = false;
        state.failed = Some(message);
    }

    /// Adopts one collections answer.
    pub(super) fn apply_collections_fetched(
        &mut self,
        chat_jid: String,
        collections: Vec<backend::LiveCollection>,
    ) {
        let state = self.panels.business.catalogs.entry(chat_jid).or_insert_with(|| {
            crate::state::CatalogState {
                products: Vec::new(),
                after: None,
                loading: false,
                failed: None,
                collections: None,
                collections_failed: None,
                collections_loading: false,
                landed: false,
            }
        });
        state.collections = Some(collections);
        state.collections_failed = None;
        state.collections_loading = false;
    }

    /// Records one collections failure.
    pub(super) fn apply_collections_fetch_failed(&mut self, chat_jid: String, message: String) {
        // Same rule as the catalog failure: the
        // entry is created here too, or a collections failure
        // landing before any success is dropped.
        let state = self.panels.business.catalogs.entry(chat_jid).or_insert_with(|| {
            crate::state::CatalogState {
                products: Vec::new(),
                after: None,
                loading: false,
                failed: None,
                collections: None,
                collections_failed: None,
                collections_loading: false,
                landed: false,
            }
        });
        state.collections_loading = false;
        state.collections_failed = Some(message);
    }

    /// Ensures one product image is on its way, called by the
    /// catalog tiles that paint it.
    /// Adopts one product image's bytes: decoded here, where
    /// a graphics context exists, like avatar bytes.
    pub(super) fn apply_product_image_bytes(
        &mut self,
        ctx: &egui::Context,
        url: String,
        bytes: Vec<u8>,
    ) {
        let state = match crate::media::decode_photo(ctx, &bytes) {
            Some(tex) => crate::state::ProductImageState::Ready(tex),
            None => crate::state::ProductImageState::Failed,
        };
        self.panels.business.product_images.insert(url, state);
    }

    /// Records one product image failure.
    pub(super) fn apply_product_image_fetch_failed(&mut self, url: String) {
        self.panels.business.product_images.insert(url, crate::state::ProductImageState::Failed);
    }

    /// Opens the order details dialog for one order message
    /// and starts the details fetch. A message whose payload
    /// carried no token cannot authorize a fetch: the dialog
    /// opens on the summary alone and says why there is no
    /// more to load.
    pub(crate) fn open_order_dialog(&mut self, chat_id: u64, msg_id: u64) {
        let Some(chat) = self.conversation.conversation.iter().find(|m| m.id == msg_id) else {
            return;
        };
        let core::model::MessageKind::Order {
            order_id,
            token,
            item_count,
            total_amount_1000,
            currency,
            status,
        } = &chat.kind
        else {
            return;
        };
        let (order_id, token) = (order_id.clone(), token.clone());
        let (item_count, total_amount_1000, currency, status) =
            (*item_count, *total_amount_1000, currency.clone(), status.clone());
        let Some(chat_jid) = self.live_jid(chat_id) else { return };
        // Dispatch first: the Loading state arms
        // only when the fetch actually left, since only its
        // answer events can move the dialog out of Loading.
        // A failed dispatch settles the dialog to Failed.
        let state = if token.is_empty() {
            OrderDialogState::Failed(crate::i18n::t("business.order_no_token"))
        } else if self.send_backend_outcome(backend::BackendCommand::FetchOrderDetails {
            chat_jid: chat_jid.clone(),
            order_id: order_id.clone(),
            token,
        }) {
            OrderDialogState::Loading
        } else {
            OrderDialogState::Failed(crate::i18n::t("notice.dispatch_failed"))
        };
        self.panels.business.order_dialog = Some(OrderDialog {
            chat_jid: chat_jid.clone(),
            order_id: order_id.clone(),
            item_count,
            total_amount_1000,
            currency,
            status,
            state,
        });
    }

    /// Adopts one order details answer, if the dialog it
    /// belongs to is still open on that order.
    pub(super) fn apply_order_details_fetched(
        &mut self,
        chat_jid: String,
        order_id: String,
        order: backend::LiveOrder,
    ) {
        if let Some(dialog) = &mut self.panels.business.order_dialog {
            if dialog.chat_jid == chat_jid && dialog.order_id == order_id {
                dialog.state = OrderDialogState::Loaded(order);
            }
        }
    }

    /// Records one order details failure, same matching.
    pub(super) fn apply_order_details_fetch_failed(
        &mut self,
        chat_jid: String,
        order_id: String,
        message: String,
    ) {
        if let Some(dialog) = &mut self.panels.business.order_dialog {
            if dialog.chat_jid == chat_jid && dialog.order_id == order_id {
                dialog.state = OrderDialogState::Failed(message);
            }
        }
    }

    // Own business profile

    /// Asks for the account's own business profile unless it
    /// is already here. Called when the own profile is
    /// re-read after a save landed.
    pub(crate) fn ensure_own_business_profile(&mut self) {
        // The in-flight flag and the failure latch gate
        // the ask: the caller runs every frame
        // while the settings page paints, so an ungated
        // failure re-dispatched at frame rate.
        if self.session.live.is_none()
            || self.panels.business.own_profile.is_some()
            || self.panels.business.own_profile_fetching
            || self.panels.business.own_profile_failed.is_some()
        {
            return;
        }
        if self.send_backend_outcome(backend::BackendCommand::FetchOwnBusinessProfile) {
            self.panels.business.own_profile_fetching = true;
        } else {
            self.panels.business.own_profile_failed =
                Some(crate::i18n::t("notice.dispatch_failed"));
        }
    }

    /// Re-asks for the own business profile after a
    /// failure: the failure latch clears first, so the
    /// ensure below actually dispatches instead of
    /// reading the latch as its answer.
    pub(crate) fn retry_own_business_profile(&mut self) {
        self.panels.business.own_profile_failed = None;
        self.ensure_own_business_profile();
    }

    /// Adopts the own business profile answer.
    pub(super) fn apply_own_business_fetched(
        &mut self,
        profile: Option<backend::LiveBusinessProfile>,
    ) {
        self.panels.business.own_profile_fetching = false;
        self.panels.business.own_profile_failed = None;
        self.panels.business.own_profile = Some(profile);
    }

    /// Records the own profile fetch failure.
    pub(super) fn apply_own_business_fetch_failed(&mut self, message: String) {
        self.panels.business.own_profile_fetching = false;
        self.panels.business.own_profile_failed = Some(message);
    }

    /// Adopts the business category directory answer: the
    /// directory replaces the stored one whole (the backend
    /// reports the full flattened directory, like the saved
    /// contacts report), and a landed fetch clears any
    /// recorded failure and the in-flight flag.
    pub(super) fn apply_business_categories_fetched(
        &mut self,
        categories: Vec<backend::LiveBusinessCategory>,
    ) {
        self.panels.business.business_categories = Some(categories);
        self.panels.business.business_categories_fetching = false;
        self.panels.business.business_categories_failed = None;
    }

    /// Records the business category directory fetch
    /// failure. A directory fetched earlier stays: the
    /// failure says the refresh failed, not that the
    /// directory is empty (the catalog failure's rule).
    /// The in-flight flag clears, so the picker can retry.
    pub(super) fn apply_business_categories_fetch_failed(&mut self, message: String) {
        self.panels.business.business_categories_fetching = false;
        self.panels.business.business_categories_failed = Some(message);
    }

    /// Asks for the business category directory unless it
    /// is already here or in flight. Called when the own
    /// business editor's category picker opens; a fetch
    /// that failed before may be asked again (the picker
    /// retries on reopen), so the failure latch does not
    /// gate the ask.
    pub(crate) fn ensure_business_categories(&mut self) {
        if self.session.live.is_none()
            || self.panels.business.business_categories.is_some()
            || self.panels.business.business_categories_fetching
        {
            return;
        }
        if self
            .send_backend_outcome(backend::BackendCommand::FetchBusinessCategories { query: None })
        {
            self.panels.business.business_categories_fetching = true;
            self.panels.business.business_categories_failed = None;
        } else {
            self.panels.business.business_categories_failed =
                Some(crate::i18n::t("notice.dispatch_failed"));
        }
    }

    /// Opens the own business profile field editor in the
    /// Edit profile panel: the draft seeds from the
    /// fetched own profile. The fetch is asked for when it
    /// has not landed yet; the summary paints no pencils
    /// until it does, so an open with no profile cannot
    /// happen through the panel. Which field is open lives
    /// in the draw's frame data, not here: this method only
    /// seeds the draft the open field edits.
    pub(crate) fn begin_own_business_field(&mut self) {
        // A save in place is still landing: never reseed over its draft.
        if self.panels.business.own_saving {
            return;
        }
        self.panels.business.own_save_failed = None;
        if let Some(Some(profile)) = &self.panels.business.own_profile {
            let profile = profile.clone();
            let account_name = self.own_display_name();
            self.panels.business.own_editor =
                Some(crate::state::OwnBusinessForm::seed(&profile, &account_name));
        } else {
            self.ensure_own_business_profile();
        }
    }

    /// Cancels the open own business field editor without
    /// saving: the draft goes, the fetched profile stays.
    pub(crate) fn cancel_own_business_field(&mut self) {
        self.panels.business.own_editor = None;
        self.panels.business.own_save_failed = None;
    }

    /// Submits the open own business field editor: builds
    /// the delta for that field alone from the draft
    /// against the fetched profile and sends
    /// `UpdateOwnBusinessProfile` with exactly that
    /// field's change. A draft with no change in the field
    /// closes the editor without sending anything. The
    /// saving flag arms only on a dispatched command; a
    /// failed dispatch and an invalid hours field land in
    /// the editor's own failure slot, and the backend's
    /// save failure event lands there too (see
    /// `apply_own_business_save_failed`). The editor stays
    /// open while the save is in flight; the save's
    /// landing closes it (see `apply_own_business_saved`).
    pub(crate) fn commit_own_business_field(&mut self, field: crate::state::OwnBusinessField) {
        // The business name travels on UpdateOwnProfile,
        // not the business delta: the contract profile
        // carries no name, and the name is the account
        // name (the native business info panel lists it
        // first). An unchanged name closes the editor
        // without sending anything; an empty one is
        // refused in the editor, the way invalid hours
        // are, instead of a round trip the server refuses.
        if field == crate::state::OwnBusinessField::Name {
            let Some(form) = self.panels.business.own_editor.clone() else {
                return;
            };
            let current = self.own_display_name();
            match form.name_delta(&current) {
                Ok(Some(name)) => {
                    if self.send_backend_outcome(backend::BackendCommand::UpdateOwnProfile {
                        name: Some(name),
                        about: None,
                        about_emoji: None,
                        about_expiry_secs: None,
                        photo: None,
                    }) {
                        self.panels.business.own_saving = true;
                        self.panels.business.own_name_saving = true;
                        self.panels.business.own_save_failed = None;
                    } else {
                        self.panels.business.own_save_failed =
                            Some(crate::i18n::t("notice.dispatch_failed"));
                    }
                }
                Ok(None) => {
                    self.cancel_own_business_field();
                }
                Err(()) => {
                    self.panels.business.own_save_failed =
                        Some(crate::i18n::t("business.own_name_empty"));
                }
            }
            return;
        }
        let (Some(form), Some(Some(profile))) =
            (self.panels.business.own_editor.clone(), self.panels.business.own_profile.clone())
        else {
            return;
        };
        let update = match form.build_field_update(field, &profile) {
            Ok(Some(update)) => update,
            Ok(None) => {
                self.cancel_own_business_field();
                return;
            }
            Err(invalid) => {
                self.panels.business.own_save_failed = Some(crate::i18n::t(match invalid {
                    crate::state::OwnBusinessInvalid::Hours => "business.own_hours_invalid",
                    crate::state::OwnBusinessInvalid::Email => "business.own_email_invalid",
                    crate::state::OwnBusinessInvalid::Websites => "business.own_website_invalid",
                }));
                return;
            }
        };
        if self.send_backend_outcome(backend::BackendCommand::UpdateOwnBusinessProfile { update }) {
            self.panels.business.own_saving = true;
            self.panels.business.own_save_failed = None;
        } else {
            self.panels.business.own_save_failed = Some(crate::i18n::t("notice.dispatch_failed"));
        }
    }

    /// The own profile save landed: the editor closes, the
    /// saving flag clears, and the profile is re-read, so
    /// the app shows what the server kept.
    pub(super) fn apply_own_business_saved(&mut self) {
        self.panels.business.own_saving = false;
        self.panels.business.own_editor = None;
        self.panels.business.own_save_failed = None;
        self.panels.business.own_profile = None;
        self.panels.business.own_profile_failed = None;
        self.ensure_own_business_profile();
    }

    /// The own profile save failed: the failure is spoken
    /// as a notice, and when the editor is open it lands in
    /// the editor too, with the draft kept for a retry.
    pub(super) fn apply_own_business_save_failed(&mut self, message: String) {
        self.panels.business.own_saving = false;
        if self.panels.business.own_editor.is_some() {
            self.panels.business.own_save_failed = Some(message.clone());
        }
        self.shell.notice = Some(crate::state::Notice::error(message));
    }
}

/// Sets or clears one association in a JID-keyed map,
/// dropping empty sets so the maps only carry live pairs.
fn set_association<K: std::hash::Hash + Eq>(
    map: &mut std::collections::HashMap<K, std::collections::HashSet<String>>,
    key: K,
    label_id: &str,
    labeled: bool,
) {
    if labeled {
        map.entry(key).or_default().insert(label_id.to_owned());
    } else if let Some(set) = map.get_mut(&key) {
        set.remove(label_id);
    }
}

/// The slash fragment a quick-reply chooser opens for, in
/// the text up to the caret: the byte index of the slash and
/// the fragment typed after it. A slash starts a fragment
/// only at the start of the text or right after whitespace,
/// and the fragment runs to the end of the given text with
/// no whitespace in it: a slash inside a word, or a fragment
/// the caret has already moved past a space, is plain text.
/// Pure, so the chooser's trigger is testable without a
/// frame.
pub(crate) fn quick_reply_fragment(text: &str) -> Option<(usize, &str)> {
    let slash = text.rfind('/')?;
    let before = &text[..slash];
    if !before.is_empty() && !before.ends_with(char::is_whitespace) {
        return None;
    }
    let fragment = &text[slash + 1..];
    if fragment.contains(char::is_whitespace) {
        return None;
    }
    Some((slash, fragment))
}

/// The synced replies one fragment matches: the replies
/// whose shortcut starts with the fragment or whose keywords
/// start with it, most-used first, capped at six.
pub(crate) fn quick_reply_matches_for(
    replies: &[backend::LiveQuickReply],
    fragment: &str,
) -> Vec<backend::LiveQuickReply> {
    let token = fragment.to_lowercase();
    // Rank indices and clone only the six shown: the popup
    // re-runs this per frame, and cloning every hit (with
    // its message body) to truncate the list was waste.
    // ASCII shortcuts and keywords match in place instead
    // of allocating a lowercased copy per reply per frame.
    let starts = |text: &str| {
        if text.is_ascii() && token.is_ascii() {
            text.len() >= token.len()
                && text.as_bytes()[..token.len()].eq_ignore_ascii_case(token.as_bytes())
        } else {
            text.to_lowercase().starts_with(&token)
        }
    };
    let mut hits: Vec<usize> = replies
        .iter()
        .enumerate()
        .filter(|(_, r)| starts(&r.shortcut) || r.keywords.iter().any(|k| starts(k)))
        .map(|(index, _)| index)
        .collect();
    hits.sort_by_key(|&index| std::cmp::Reverse(replies[index].count));
    hits.truncate(6);
    hits.into_iter().map(|index| replies[index].clone()).collect()
}

/// The composer's quick-reply matches for a draft: the
/// replies for the draft's slash fragment, when the draft
/// ends inside one. Pure, so the popup's behavior is
/// testable without a frame.
pub(crate) fn quick_reply_matches(
    replies: &[backend::LiveQuickReply],
    draft: &str,
) -> Vec<backend::LiveQuickReply> {
    match quick_reply_fragment(draft) {
        Some((_, fragment)) => quick_reply_matches_for(replies, fragment),
        None => Vec::new(),
    }
}

/// The label palette: the wire's color index mapped through
/// core's fixed table (`core::theme::LABEL_PALETTE`, kept in
/// core so its contrast tests can pin every color). Indices
/// outside the table wrap, so a color a newer client chose
/// still paints deterministically.
pub(crate) fn label_color(index: i32) -> core::theme::Rgb {
    let wrapped = usize::try_from(index.rem_euclid(20)).unwrap_or(0);
    core::theme::LABEL_PALETTE[wrapped]
}

/// Formats an amount in thousandths of a currency unit:
/// the currency code, the grouped whole part, and the
/// fraction only when there is one.
pub(crate) fn format_money(amount_1000: i64, currency: &str) -> String {
    let sign = if amount_1000 < 0 { "-" } else { "" };
    let abs = amount_1000.unsigned_abs();
    let whole = abs / 1000;
    let frac = abs % 1000;
    let digits = whole.to_string();
    let mut grouped = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    let dec_sep = '.';
    let amount = if frac == 0 {
        grouped
    } else if frac.is_multiple_of(10) {
        format!("{grouped}{dec_sep}{:02}", frac / 10)
    } else {
        format!("{grouped}{dec_sep}{frac:03}")
    };
    if currency.is_empty() {
        format!("{sign}{amount}")
    } else {
        format!("{currency} {sign}{amount}")
    }
}

#[cfg(test)]
mod tests;

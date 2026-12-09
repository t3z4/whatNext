//! Chat actions taken from menus and panels: favorites,
//! clear and delete, mute durations, contact cards, channel
//! paging and the new-chat lookup.

use super::*;

pub(crate) mod username_lookup;

/// A picker row's second line, from a cached About: its
/// line breaks become spaces, the rest of the text
/// preserved. The row's snippet slot is single-line, so
/// a multiline About would paint outside its row; the
/// cache itself keeps the full text for the profile dock.
fn picker_about_line(about: &str) -> String {
    about.lines().collect::<Vec<_>>().join(" ").trim().to_owned()
}

/// The saved name for a roster chat's address: the direct
/// saved entry first, then the entry under its canonical
/// form, so a LID-addressed chat whose phone form is saved
/// still resolves. `None` means the address book does not
/// know this person.
fn picker_saved_name<'a>(
    session: Option<&'a crate::live::LiveSession>,
    jid: Option<&str>,
) -> Option<&'a String> {
    session.and_then(|s| {
        let direct = jid.and_then(|j| s.saved_contacts.get(j));
        let via_form = jid
            .and_then(|j| s.saved_contact_forms.get(j))
            .and_then(|canonical| s.saved_contacts.get(canonical));
        direct.or(via_form)
    })
}

/// The known @username for one picker contact, from the
/// session's contact-info cache: the contact's own address
/// first, then its canonical saved-contact form, then a
/// phone form mapping to it, the same identity walk the
/// About line takes. Empty when no fetched identity has
/// named one yet; the picker search matches it whenever
/// it is known, so searching a saved person's handle
/// finds their row instead of only offering a fresh
/// lookup for someone already in the list.
fn picker_username(
    app: &crate::state::App,
    session: Option<&crate::live::LiveSession>,
    jid: Option<&str>,
    phone_forms: &std::collections::HashMap<&str, &str>,
) -> String {
    let canonical = jid.and_then(|j| session.and_then(|s| s.saved_contact_forms.get(j)));
    let phone_form = jid.and_then(|j| phone_forms.get(j).copied());
    [jid, canonical.map(String::as_str), phone_form]
        .into_iter()
        .flatten()
        .find_map(|form| {
            app.session
                .contact_info
                .get(form)
                .and_then(|info| info.username.clone())
                .filter(|username| !username.trim().is_empty())
        })
        .unwrap_or_default()
}

impl crate::state::App {
    /// Applies a favorite toggle for one chat: the mirror flips at once, in live mode the flag is written through to the
    /// archive so it survives restarts, and the change goes out through the backend as a chat action: favorites are an
    /// account property carried by one app-state record holding the complete list, which the backend rewrites with this
    /// chat added or removed (refusing, as a ChatActionFailed, when this session has not received the account's
    /// favorites sync yet, so a rewrite can never drop favorites set on other devices). The confirming report is the
    /// FavoritesSync the rewrite echoes back as; a ChatActionFailed restores the flag from the pending
    /// snapshot. In demo mode there is no session and no archive: the toggle is the in-memory fixture flip only,
    /// like every other demo interaction.
    pub(crate) fn apply_favorite(&mut self, chat_id: u64, favorite: bool) {
        if !super::favorites::begin_favorite_toggle(self, chat_id, favorite) {
            return;
        }
        // The favorite flag is the Favorites filter's input,
        // so a toggle that flips the list row is a roster
        // change.
        let mut flipped = false;
        if let Some(c) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
            flipped = c.favorite != favorite;
            c.favorite = favorite;
        }
        if flipped {
            if let Some(session) = &mut self.session.live {
                session.note_roster_change();
            }
        }
        if let Some(c) = self.conversation.detached_chat.as_mut().filter(|c| c.id == chat_id) {
            c.favorite = favorite;
        }
        if let Some(session) = &self.session.live {
            if self.session.event_batch.active {
                // Same rule as apply_favorites_sync: the chat
                // row may still be queued in this batch, and
                // set_chat_favorite UPDATEs the row, so writing
                // now would land nowhere. Queue the write; the
                // batch flush applies it after the chat upserts.
                if let Some(jid) = session.jids.get(&chat_id) {
                    self.session.event_batch.favorite_writes.push((jid.clone(), favorite));
                }
            } else if let (Some(store), Some(jid)) = (&session.store, session.jids.get(&chat_id)) {
                let _ = store.set_chat_favorite(jid, favorite);
            }
        }
    }

    /// Applies the archive's recorded favorite flags to the chat mirror. The chat conversion cannot carry them (the
    /// synced chat row has no favorite field), so a live session overlays them from the archive's own record when it loads
    /// the chat list; every chat the archive does not flag is set unfavorited, so the mirror never inherits a flag from
    /// anywhere else (least of all from demo fixtures).
    pub(crate) fn apply_stored_favorites(&mut self) {
        match self.session.live.as_ref().and_then(|session| session.store.as_ref()) {
            Some(store) => self.apply_stored_favorites_read(store.chat_favorites()),
            // No archive behind the session: the empty set
            // applies, so the mirror never inherits a flag
            // from anywhere else (least of all from demo
            // fixtures), exactly as before.
            None => self.apply_favorite_set(std::collections::HashSet::new()),
        }
    }

    /// Applies one stored-favorites read to the mirror. A
    /// read error is not an empty set: it says nothing
    /// about which chats are favorites, so the existing
    /// flags stand untouched and the failure is surfaced
    /// instead of silently clearing every favorite for
    /// the session.
    pub(crate) fn apply_stored_favorites_read(
        &mut self,
        read: Result<Vec<String>, store::StoreError>,
    ) {
        match read {
            Ok(jids) => {
                self.apply_favorite_set(jids.iter().map(|j| jid_id(j)).collect());
            }
            Err(error) => {
                tracing::warn!("stored favorites could not be read: {error}");
                if self.shell.notice.is_none() {
                    self.shell.notice = Some(Notice::error(format!(
                        "Favorite chats could not be read from the local archive ({error}). The favorites shown may be out of date."
                    )));
                }
            }
        }
    }

    /// Sets the mirror's favorite flags to exactly the
    /// given set of chat ids.
    fn apply_favorite_set(&mut self, favorites: std::collections::HashSet<u64>) {
        // Any row whose flag actually flips is a roster
        // change: the Favorites filter reads it.
        let mut flipped = false;
        for chat in &mut self.chatlist.chats {
            let favorite = favorites.contains(&chat.id);
            flipped = flipped || chat.favorite != favorite;
            chat.favorite = favorite;
        }
        if flipped {
            if let Some(session) = &mut self.session.live {
                session.note_roster_change();
            }
        }
        if let Some(c) = self.conversation.detached_chat.as_mut() {
            c.favorite = favorites.contains(&c.id);
        }
    }

    /// Adopts the phone's synced favorite set: the list the
    /// backend reports is complete, so every chat not in it is
    /// unfavorited. The mirror and the archive are both updated
    /// (the archive through the same per-chat accessor the local
    /// toggle uses).
    pub(crate) fn apply_favorites_sync(&mut self, chat_jids: &[String]) {
        // The sync adopts the complete set, so any
        // favorite action of mine still unsettled is
        // settled by it, whichever device sent it.
        self.conversation.pending_favorites.clear();
        let favorites: std::collections::HashSet<u64> =
            chat_jids.iter().map(|j| jid_id(j)).collect();
        // Any row whose flag actually flips is a roster
        // change: the Favorites filter reads it.
        let mut flipped = false;
        for chat in &mut self.chatlist.chats {
            let favorite = favorites.contains(&chat.id);
            flipped = flipped || chat.favorite != favorite;
            chat.favorite = favorite;
        }
        if flipped {
            if let Some(session) = &mut self.session.live {
                session.note_roster_change();
            }
        }
        if let Some(c) = self.conversation.detached_chat.as_mut() {
            c.favorite = favorites.contains(&c.id);
        }
        if let Some(session) = &self.session.live {
            let writes: Vec<(String, bool)> = session
                .jids
                .iter()
                .map(|(id, jid)| (jid.clone(), favorites.contains(id)))
                .collect();
            if self.session.event_batch.active {
                // The chat rows these flags belong to may still
                // be queued in this very batch (a first link
                // delivers the roster and the favorites together):
                // set_chat_favorite UPDATEs the row, so writing
                // now would land nowhere. The batch flush applies
                // the flags after the chat upserts.
                self.session.event_batch.favorite_writes.extend(writes);
            } else if let Some(store) = &session.store {
                for (jid, favorite) in &writes {
                    let _ = store.set_chat_favorite(jid, *favorite);
                }
            }
        }
    }

    /// Inserts the placeholder for a message the wire could not
    /// decrypt (its failure mode said to show one), but only
    /// when the message is genuinely absent: a stored or
    /// in-memory copy always wins, and a later successful
    /// decryption upserts the real message over the placeholder
    /// through the normal path.
    pub(crate) fn apply_message_unavailable(
        &mut self,
        chat_jid: &str,
        proto_id: &str,
        sender_jid: Option<String>,
        from_me: bool,
        timestamp: i64,
    ) {
        let chat_id = jid_id(chat_jid);
        let mid = message_id(chat_jid, proto_id);
        if let Some(session) = &self.session.live {
            if session
                .messages
                .get(&chat_id)
                .is_some_and(|rows| rows.iter().any(|(_, m)| m.id == mid))
            {
                return;
            }
            if let Some(store) = &session.store {
                if store.has_message(chat_jid, proto_id).unwrap_or(false) {
                    return;
                }
            }
        } else {
            return;
        }
        let sender_name = sender_jid.as_deref().and_then(|jid| {
            self.session.live.as_ref().and_then(|s| s.names_resolve(jid).map(str::to_owned))
        });
        // The placeholder is its own kind, never a fake text
        // message: it carries no body, so nothing downstream
        // can quote, copy, search, or preview it as content.
        // Every surface that shows it derives the standard
        // sentence from the kind.
        let mut placeholder = backend::LiveMessage::text(
            proto_id.to_owned(),
            chat_jid.to_owned(),
            sender_name,
            String::new(),
            timestamp,
            from_me,
        );
        placeholder.kind = backend::LiveMessageKind::Unavailable;
        self.apply_message_upsert(&placeholder);
    }

    /// Applies a chat lock or unlock: locally at once (the
    /// chat leaves or re-enters the ordinary lists
    /// immediately), and through the backend in live mode,
    /// where the lock state syncs to the account like archive
    /// and pin do. The confirming report is LockChanged; a
    /// ChatActionFailed for the action restores the flag from
    /// the pending snapshot (design standard section 27).
    pub(crate) fn apply_lock_chat(&mut self, chat_id: u64, locked: bool) {
        let in_chats = self.chatlist.chats.iter().any(|c| c.id == chat_id);
        let was_locked = self
            .chatlist
            .chats
            .iter()
            .find(|c| c.id == chat_id)
            .or_else(|| self.conversation.detached_chat.as_ref().filter(|c| c.id == chat_id))
            .map_or(locked, |c| c.locked);
        if locked == was_locked {
            return;
        }
        // Dispatch first: the flip below and its
        // archive write-through are durable, while the
        // failure event that would roll them back can only
        // answer a command that left.
        if in_chats && self.session.live.is_some() {
            if let Some(jid) = self.live_jid(chat_id) {
                use backend::{BackendCommand, ChatAction};
                if !self.send_backend_outcome(BackendCommand::ChatAction {
                    chat_jid: jid,
                    action: if locked { ChatAction::Lock } else { ChatAction::Unlock },
                }) {
                    return;
                }
            }
        }
        if self.session.live.is_some() {
            self.conversation.pending_lock_actions.entry(chat_id).or_insert(was_locked);
        }
        if let Some(c) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
            c.locked = locked;
        } else if let Some(c) = self.conversation.detached_chat.as_mut().filter(|c| c.id == chat_id)
        {
            c.locked = locked;
        }
        // The locked flag is a filter input: the optimistic
        // flip (the early return above guarantees it is one)
        // is a roster change.
        if in_chats {
            if let Some(session) = &mut self.session.live {
                session.note_roster_change();
            }
        }
        // Write the new state through to the archive, the same
        // write the confirmed path performs (a no-op without a
        // live session, like the sibling actions).
        if in_chats {
            self.persist_chat_row(chat_id);
        }
    }

    /// The lock entry point the menus call. Locking with no
    /// code set first runs the create-code prompt: the folder
    /// the chat is about to join is gated by that code, and an
    /// ungated folder never exists. Unlocking never asks for
    /// the code: the menu is only reachable where the chat is
    /// already visible.
    pub(crate) fn request_lock_chat(&mut self, chat_id: u64, locked: bool) {
        if locked && self.session.lock_code.is_none() {
            self.open_code_prompt(crate::state::CodePrompt::CreateThenLock(chat_id));
            return;
        }
        self.apply_lock_chat(chat_id, locked);
    }

    /// Opens the code prompt fresh: empty fields, no stale
    /// error.
    pub(crate) fn open_code_prompt(&mut self, prompt: crate::state::CodePrompt) {
        self.session.code_prompt = Some(prompt);
        self.session.code_entry.clear();
        self.session.code_entry_repeat.clear();
        self.session.code_error = None;
    }

    /// Closes the code prompt and wipes the typed code.
    pub(crate) fn close_code_prompt(&mut self) {
        self.session.code_prompt = None;
        self.session.code_entry.clear();
        self.session.code_entry_repeat.clear();
        self.session.code_error = None;
    }

    /// Turns app lock on from Settings > Advanced: with
    /// a code already set it simply enables; with no
    /// code, the create prompt runs first and enabling
    /// is its completion. The window does not lock on
    /// the spot: the user is in Settings making the
    /// choice, and the gate applies at launch and on
    /// the manual Lock action.
    pub(crate) fn request_enable_app_lock(&mut self) {
        if self.session.lock_code.is_some() {
            self.settings.app_lock_enabled = true;
            let _ = self.persist_settings();
        } else {
            self.open_code_prompt(crate::state::CodePrompt::CreateThenEnableAppLock);
        }
    }

    /// Turns app lock off: the code prompt verifies
    /// first (see `submit_code_prompt`), so the gate
    /// cannot be switched off by a casual hand on the
    /// unlocked window.
    pub(crate) fn request_disable_app_lock(&mut self) {
        self.open_code_prompt(crate::state::CodePrompt::DisableAppLock);
    }

    /// Locks the whole window now (the account menu's
    /// and Advanced settings' Lock action). Only a
    /// configured gate can lock: enabled and a code
    /// set, so the lock screen always has a way out.
    pub(crate) fn lock_app_now(&mut self) {
        if self.settings.app_lock_enabled && self.session.lock_code.is_some() {
            self.session.app_locked = true;
            self.session.app_lock_entry.clear();
            self.session.app_lock_error = false;
            self.session.app_lock_attempts = 0;
            self.shell.account_menu_open = false;
            self.session.folder_unlocked = false;
        }
    }

    /// Submits the lock screen's code. A match opens
    /// the window; a miss keeps it shut, clears the
    /// field, and counts the attempt honestly.
    pub(crate) fn submit_app_unlock(&mut self) {
        let ok =
            self.session.lock_code.as_ref().is_some_and(|c| c.verify(&self.session.app_lock_entry));
        self.session.app_lock_entry.clear();
        if ok {
            self.session.app_locked = false;
            self.session.app_lock_error = false;
            self.session.app_lock_attempts = 0;
        } else {
            self.session.app_lock_error = true;
            self.session.app_lock_attempts += 1;
        }
    }

    /// Enters the locked-chats folder: the code prompt opens
    /// directly over the chat list (the native one-step flow:
    /// row, prompt, folder), and only a passing code switches
    /// the screen to the folder (see `submit_code_prompt`). No
    /// gate page stands in front of the prompt: a cancelled
    /// prompt leaves the list exactly as it was.
    #[allow(dead_code)]
    pub(crate) fn request_locked_folder(&mut self) {
        if self.session.folder_unlocked {
            self.enter_locked_folder();
            return;
        }
        self.open_code_prompt(if self.session.lock_code.is_some() {
            crate::state::CodePrompt::OpenFolder
        } else {
            crate::state::CodePrompt::CreateThenFolder
        });
    }

    /// Switches the list into the locked-chats folder: the
    /// screen and the filter both move, so the folder's rows
    /// are what the list paints.
    fn enter_locked_folder(&mut self) {
        self.shell.screen = crate::state::Screen::Locked;
        self.chatlist.filter = core::filter::ChatFilter::Locked;
    }

    /// Submits the open code prompt: verifies or creates
    /// the code, then performs the prompt's action. A failed
    /// submit keeps it open with its inline error.
    pub(crate) fn submit_code_prompt(&mut self) {
        let Some(prompt) = self.session.code_prompt.clone() else {
            return;
        };
        match prompt {
            crate::state::CodePrompt::OpenFolder | crate::state::CodePrompt::DisableAppLock => {
                if self
                    .session
                    .lock_code
                    .as_ref()
                    .is_some_and(|c| c.verify(&self.session.code_entry))
                {
                    match prompt {
                        crate::state::CodePrompt::OpenFolder => {
                            self.session.folder_unlocked = true;
                            self.enter_locked_folder();
                        }
                        crate::state::CodePrompt::DisableAppLock => {
                            self.settings.app_lock_enabled = false;
                            let _ = self.persist_settings();
                        }
                        _ => {}
                    }
                    self.close_code_prompt();
                } else {
                    self.session.code_error = Some(crate::state::CodeError::Wrong);
                }
            }
            crate::state::CodePrompt::CreateThenFolder
            | crate::state::CodePrompt::CreateThenEnableAppLock
            | crate::state::CodePrompt::CreateThenLock(_) => {
                if let Err(error) = crate::state::validate_new_code(
                    &self.session.code_entry,
                    &self.session.code_entry_repeat,
                ) {
                    self.session.code_error = Some(error);
                    return;
                }
                match crate::state::create_lock_code(&self.session.code_entry) {
                    Ok(code) => self.session.lock_code = Some(code),
                    Err(error) => {
                        self.session.code_error = Some(error);
                        return;
                    }
                }
                let _ = self.persist_settings();
                match prompt {
                    crate::state::CodePrompt::CreateThenFolder => {
                        self.session.folder_unlocked = true;
                        self.enter_locked_folder();
                    }
                    crate::state::CodePrompt::CreateThenLock(chat_id) => {
                        self.apply_lock_chat(chat_id, true);
                    }
                    crate::state::CodePrompt::CreateThenEnableAppLock => {
                        self.settings.app_lock_enabled = true;
                        let _ = self.persist_settings();
                    }
                    crate::state::CodePrompt::OpenFolder
                    | crate::state::CodePrompt::DisableAppLock => {}
                }
                self.close_code_prompt();
            }
        }
    }

    /// Applies archive/pin/mute state to one chat: locally at once,
    /// and through the backend in live mode (the archive store is
    /// written by the same path, so the state survives restarts).
    pub(crate) fn apply_chat_action(
        &mut self,
        chat_id: u64,
        archived: bool,
        pinned: bool,
        muted: bool,
    ) {
        let in_chats = self.chatlist.chats.iter().any(|c| c.id == chat_id);
        let (was_archived, was_pinned, was_muted, was_mute_until) = self
            .chatlist
            .chats
            .iter()
            .find(|c| c.id == chat_id)
            .or_else(|| self.conversation.detached_chat.as_ref().filter(|c| c.id == chat_id))
            .map_or((archived, pinned, muted, 0), |c| {
                (c.archived, c.pinned, c.muted, c.mute_until)
            });
        // Dispatch first: the flips below and
        // their archive write-through are durable, while the
        // failure events that would roll them back can only
        // answer commands that left. Every changed action
        // must leave before any of them applies.
        // The backend dispatch below only runs for a chat
        // found in the list: in live mode the detached slot
        // is always None, and the guard makes that explicit.
        if in_chats && self.session.live.is_some() {
            if let Some(jid) = self.live_jid(chat_id) {
                use backend::{BackendCommand, ChatAction};
                let mut actions = Vec::new();
                if archived != was_archived {
                    actions.push(if archived {
                        ChatAction::Archive
                    } else {
                        ChatAction::Unarchive
                    });
                }
                if pinned != was_pinned {
                    actions.push(if pinned { ChatAction::Pin } else { ChatAction::Unpin });
                }
                if muted != was_muted {
                    actions.push(if muted { ChatAction::Mute } else { ChatAction::Unmute });
                }
                for action in actions {
                    if !self.send_backend_outcome(BackendCommand::ChatAction {
                        chat_jid: jid.clone(),
                        action,
                    }) {
                        return;
                    }
                }
            }
        }
        // Snapshot the pre-action state per field group, so a
        // ChatActionFailed can restore exactly the fields its
        // action owns. First change wins: a second action on the
        // same group while the first is unsettled rolls back to
        // the state before both, the last server-known state.
        if self.session.live.is_some() {
            let snap =
                (was_archived, was_pinned, was_muted, i64::try_from(was_mute_until).unwrap_or(0));
            if archived != was_archived {
                self.conversation.pending_chat_actions.entry((chat_id, "archive")).or_insert(snap);
            }
            if pinned != was_pinned {
                self.conversation.pending_chat_actions.entry((chat_id, "pin")).or_insert(snap);
            }
            if muted != was_muted {
                self.conversation.pending_chat_actions.entry((chat_id, "mute")).or_insert(snap);
            }
        }
        if let Some(c) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
            c.archived = archived;
            c.pinned = pinned;
            c.muted = muted;
            // This path only ever sets an indefinite mute or an
            // unmute; a timed mute goes through apply_mute_for.
            // Either way any previous timed end is spent.
            c.mute_until = 0;
        } else if let Some(c) = self.conversation.detached_chat.as_mut().filter(|c| c.id == chat_id)
        {
            // The detached announcement chat lives outside the
            // chat list, so the header menu actions fall back to
            // it instead of silently doing nothing.
            c.archived = archived;
            c.pinned = pinned;
            c.muted = muted;
            c.mute_until = 0;
        }
        // The archive and pin flags are filter inputs: an
        // optimistic flip of either is a roster change,
        // or the filtered views would keep serving
        // the pre-action membership until some unrelated event
        // invalidated them.
        if in_chats && (archived != was_archived || pinned != was_pinned) {
            if let Some(session) = &mut self.session.live {
                session.note_roster_change();
            }
        }
        // Write the new list state through to the archive. Only
        // a chat found in the list reaches this write-through;
        // the detached fallback above is a local-only mutation.
        let snapshot = if in_chats {
            self.session.live.as_ref().and_then(|session| {
                let jid = session.jids.get(&chat_id)?.clone();
                let ts = session.times.get(&chat_id).copied().unwrap_or(0);
                let chat = self.chatlist.chats.iter().find(|c| c.id == chat_id)?.clone();
                Some((chat, jid, ts))
            })
        } else {
            None
        };
        if let (Some((chat, jid, ts)), Some(session)) = (snapshot, &self.session.live) {
            if let Some(store) = &session.store {
                let _ = store.upsert_chat(&self.chat_row_to_live(&chat, &jid, ts));
            }
        }
    }

    /// Marks a chat as unread (design standard section 24):
    /// the badge appears at once and persists through the
    /// archive, and the wire state follows through the chat
    /// actions facade (the read-state action with read =
    /// false), never through the receipt path, which would
    /// tell the sender their messages were read. Demo mode
    /// applies the same local change with no command behind it.
    pub(crate) fn mark_chat_unread(&mut self, chat_id: u64) {
        let current = self.chatlist.chats.iter().find(|c| c.id == chat_id).map_or(0, |c| c.unread);
        // Dispatch first: the badge below
        // persists through the archive, while the failure
        // event that would roll it back can only answer a
        // command that left.
        if self.session.live.is_some() {
            if let Some(jid) = self.live_jid(chat_id) {
                if !self.send_backend_outcome(BackendCommand::MarkChatUnread { chat_jid: jid }) {
                    return;
                }
            }
        }
        if self.session.live.is_some() {
            self.conversation.pending_unread.entry(chat_id).or_insert(current);
        }
        self.apply_chat_read_changed(chat_id, false, current);
    }

    /// Clears a chat's messages (design standard section 24),
    /// after the confirmation modal. In live mode the command
    /// goes first and NOTHING is deleted locally yet: the local
    /// apply is the confirming ChatCleared report's, through
    /// the same adoption an inbound clear takes, and a
    /// ClearChatFailed leaves every message in place. A clear
    /// whose local half ran before its outcome existed could
    /// destroy the archive copy of messages the server still
    /// holds; that trade is never made. `keep_starred` is the
    /// modal's checkbox choice, honored on both sides.
    pub(crate) fn clear_chat(&mut self, chat_id: u64, keep_starred: bool) {
        if let Some(jid) = self.live_jid(chat_id) {
            // Dispatch first: the pending clear and
            // the Busy notice arm only on success.
            if !self.send_backend_outcome(BackendCommand::ClearChat { chat_jid: jid, keep_starred })
            {
                return;
            }
            self.conversation.pending_clears.insert(chat_id, keep_starred);
            self.shell.notice = Some(Notice::busy(crate::i18n::t("notice.clearing_chat")));
        } else if !self.session.live_mode {
            // Demo mode: the chat's messages live in the model
            // itself; the same keep-starred rule applies.
            if let Some(chat) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
                chat.messages.retain(|m| keep_starred && m.starred);
                chat.preview = String::new();
            }
            if self.chatlist.selected_chat == chat_id {
                self.conversation.conversation.retain(|m| keep_starred && m.starred);
            }
        }
    }

    /// Deletes a chat (design standard section 24), after the
    /// confirmation modal. Live mode follows the same rule as
    /// clear: the command goes first, the local removal is the
    /// confirming ChatDeleted report's, and a DeleteChatFailed
    /// leaves the chat fully in place.
    pub(crate) fn delete_chat(&mut self, chat_id: u64) {
        if let Some(jid) = self.live_jid(chat_id) {
            // Dispatch first: the pending delete and
            // the Busy notice arm only on success.
            if !self.send_backend_outcome(BackendCommand::DeleteChat { chat_jid: jid }) {
                return;
            }
            self.conversation.pending_chat_deletes.insert(chat_id);
            self.shell.notice = Some(Notice::busy(crate::i18n::t("notice.deleting_chat")));
        } else if self.session.live_mode {
            // A live session whose address book does not know
            // this chat: nothing to delete against, and no
            // silent pretend-delete.
        } else {
            // Demo mode: the chat exists only locally.
            self.chatlist.chats.retain(|c| c.id != chat_id);
            if self.chatlist.selected_chat == chat_id {
                self.chatlist.selected_chat = 0;
            }
        }
    }

    /// Applies one of the mute duration choices (design
    /// standard section 24): 8 hours, 1 week, or always. The
    /// mirror updates at once with the end the wire will carry;
    /// the per-second tick lifts a timed mute when its end
    /// passes, and the archive row persists both fields. The
    /// chat-row context menu's three mute rows call it (see
    /// [`MuteChoice`]), as do the mute tests.
    pub(crate) fn apply_mute_for(&mut self, chat_id: u64, choice: MuteChoice) {
        let now = unix_now_secs();
        let (until, action) = match choice {
            MuteChoice::Hours8 => {
                let until = now + 8 * 3_600;
                (
                    until,
                    ChatAction::MuteUntil(i64::try_from(until).unwrap_or(0).saturating_mul(1000)),
                )
            }
            MuteChoice::Week => {
                let until = now + 7 * 86_400;
                (
                    until,
                    ChatAction::MuteUntil(i64::try_from(until).unwrap_or(0).saturating_mul(1000)),
                )
            }
            MuteChoice::Always => (0, ChatAction::Mute),
        };
        // Dispatch first: the mirror move below
        // persists through the archive, while the failure
        // event that would roll it back can only answer a
        // command that left.
        if self.session.live.is_some() {
            if let Some(jid) = self.live_jid(chat_id) {
                if !self.send_backend_outcome(BackendCommand::ChatAction { chat_jid: jid, action })
                {
                    return;
                }
            }
        }
        // The mute snapshot a ChatActionFailed restores,
        // taken before the mirror moves (see apply_chat_action).
        if self.session.live.is_some() {
            if let Some(c) = self.chatlist.chats.iter().find(|c| c.id == chat_id) {
                let snap =
                    (c.archived, c.pinned, c.muted, i64::try_from(c.mute_until).unwrap_or(0));
                self.conversation.pending_chat_actions.entry((chat_id, "mute")).or_insert(snap);
            }
        }
        if let Some(c) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
            c.muted = true;
            c.mute_until = until;
        }
        if let Some(c) = self.conversation.detached_chat.as_mut().filter(|c| c.id == chat_id) {
            c.muted = true;
            c.mute_until = until;
        }
        self.persist_chat_row(chat_id);
    }

    /// Sends a contact card into a chat (design standard
    /// section 24). Live mode goes through the backend's
    /// generic send under a protocol ID minted here, with
    /// the local echo every other live send files: the
    /// backend's upsert for the same message replaces the
    /// echo when it arrives. An unminted send would leave
    /// its confirmation nothing to bind to, and the
    /// confirmation fallback would bind another send's
    /// pending echo instead. Demo mode appends the card
    /// locally, the way the demo's other sends land.
    pub(crate) fn send_contact_card(&mut self, chat_id: u64, name: &str, phone: &str) {
        if self.session.live.is_some() {
            if let Some(jid) = self.live_jid(chat_id) {
                let ephemeral_secs = self
                    .chatlist
                    .chats
                    .iter()
                    .find(|c| c.id == chat_id)
                    .map_or(0, |c| c.ephemeral_secs);
                let proto_id = backend::mint_message_id();
                let dispatched = self.send_backend_outcome(BackendCommand::SendContact {
                    chat_jid: jid.clone(),
                    send_id: Some(proto_id.clone()),
                    name: name.to_owned(),
                    phone: phone.to_owned(),
                    ephemeral_secs,
                });
                self.echo_live_media(
                    chat_id,
                    MessageKind::Contact { name: name.to_owned(), phone: phone.to_owned() },
                    name,
                    &proto_id,
                );
                if !dispatched {
                    self.fail_chat_sending_echo(&jid, &proto_id);
                }
                if dispatched {
                    // Busy while the send is in flight;
                    // on a dispatch failure the error notice
                    // send_backend_outcome set must stand: no
                    // event can arrive to clear a Busy for a
                    // command that never left.
                    self.shell.notice =
                        Some(Notice::busy(crate::i18n::t("notice.sending_contact")));
                }
            }
        } else if !self.session.live_mode {
            // Demo mode: append the card locally, the shape the
            // demo's other sends take (the location send in
            // attach.rs is the model).
            self.conversation.sent_counter += 1;
            let (stamp, expires_at) = self.demo_send_stamp();
            let msg = Message {
                kind: MessageKind::Contact { name: name.to_owned(), phone: phone.to_owned() },
                expires_at,
                ..Message::mine(900 + self.conversation.sent_counter, name.to_owned(), stamp)
            };
            if self.chatlist.selected_chat == chat_id {
                self.conversation.conversation.push(msg.clone());
            }
            if let Some(chat) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
                chat.messages.push(msg);
                chat.sync_preview_from_last();
            }
        }
    }

    /// The live JID for a chat id, when known.
    pub(crate) fn live_jid(&self, chat_id: u64) -> Option<String> {
        self.session.live.as_ref().and_then(|s| s.jids.get(&chat_id).cloned())
    }

    /// Asks the phone for the page of history older than the
    /// oldest message on hand for one chat (design standard
    /// section 22). The anchor is the oldest archived message:
    /// its protocol identity, direction and timestamp are what
    /// the phone pages from. Firing marks the chat Fetching
    /// (the stream's loading row keys off it) and disarms the
    /// scroll trigger; the outcome events move the state from
    /// there. A chat that cannot be anchored (nothing archived
    /// yet) is left idle and disarmed, never marked fetching
    /// for a request that was not sent.
    /// Asks the backend for one page of a channel's history
    /// (the newest page when `before` is None, else the page
    /// older than that server ID), under the channel_history
    /// latch: a page already in flight is never duplicated,
    /// and an exhausted channel is never re-asked.
    pub(crate) fn fetch_channel_page(&mut self, jid: &str, before: Option<u64>) {
        let chat_id = jid_id(jid);
        let idle = self.session.live.as_ref().is_some_and(|session| {
            !matches!(
                session.channel_history.get(&chat_id),
                Some(HistoryFetch::Fetching) | Some(HistoryFetch::Exhausted)
            )
        });
        if !idle {
            return;
        }
        // The channel's display name rides along so the backend
        // can attribute posts without an admin profile to the
        // channel instead of the viewer: the name the
        // header already shows, from the channel metadata when
        // it landed, else the chat list title. The chat list
        // lives on the app, not the session: LiveSession has
        // no chats field, so the fallback reads it from the
        // chat list by chat id.
        let channel_name = self
            .session
            .live
            .as_ref()
            .and_then(|session| session.channel_meta.get(jid).map(|channel| channel.name.clone()))
            .or_else(|| {
                self.chatlist
                    .chats
                    .iter()
                    .find(|chat| chat.id == chat_id)
                    .map(|chat| chat.title.clone())
            })
            .unwrap_or_default();
        if self.send_backend_outcome(BackendCommand::FetchChannelHistory {
            jid: jid.to_owned(),
            channel_name,
            count: 30,
            before,
        }) {
            if let Some(session) = &mut self.session.live {
                session.channel_history.insert(chat_id, HistoryFetch::Fetching);
            }
        }
    }

    /// Opens a channel's backend record: live updates are
    /// armed (the backend dedupes repeat watches) and, while
    /// the channel's history state is idle, its newest page
    /// is fetched, because the roster only carries the latest
    /// post. Called from chat selection for channel chats.
    pub(crate) fn open_channel(&mut self, chat_id: u64) {
        let Some(jid) = self.live_jid(chat_id) else {
            return;
        };
        // The role drives the composer; if this channel's
        // metadata has not landed yet, ask for the list that
        // carries it.
        let meta_missing =
            self.session.live.as_ref().is_some_and(|s| !s.channel_meta.contains_key(&jid));
        if meta_missing && self.send_backend_outcome(BackendCommand::FetchChannels) {
            if let Some(session) = &mut self.session.live {
                session.channels_list_requested = true;
            }
        }
        // The list-grade metadata is not the per-channel
        // answer: its follower count can land
        // as zero and would be displayed as fact forever,
        // because nothing ever refreshed it. Opening a channel
        // therefore also asks for the per-channel metadata,
        // once per session per channel; the ChannelInfoFetched
        // apply path writes it into channel_meta, so the
        // header upgrades to the fetched count.
        let info_unrequested =
            self.session.live.as_ref().is_some_and(|s| !s.channel_info_requested.contains(&jid));
        if info_unrequested
            && self.send_backend_outcome(BackendCommand::FetchChannelInfo { jid: jid.clone() })
        {
            if let Some(session) = &mut self.session.live {
                session.channel_info_requested.insert(jid.clone());
            }
        }
        self.send_backend(BackendCommand::WatchChannel { jid: jid.clone() });
        let idle =
            self.session.live.as_ref().is_some_and(|s| !s.channel_history.contains_key(&chat_id));
        if idle {
            self.fetch_channel_page(&jid, None);
        }
    }

    /// The stream's scroll-to-top trigger for a channel: the
    /// page older than the oldest server ID on hand. Channels
    /// page on server IDs, not protocol anchors, so this is
    /// separate from the chat history path.
    pub(crate) fn request_older_channel_page(&mut self, chat_id: u64) {
        let Some(jid) = self.live_jid(chat_id) else {
            return;
        };
        let before = self.session.live.as_ref().and_then(|s| {
            s.server_ids.keys().filter(|(cid, _)| *cid == chat_id).map(|(_, sid)| *sid).min()
        });
        self.fetch_channel_page(&jid, before);
    }

    /// Applies one channel live-update counter payload: the
    /// update is resolved by (chat, server ID), its reaction
    /// counts are replaced, and its poll tallies are matched
    /// back to option names by their protocol hash. Counters
    /// for an update this session has not loaded change
    /// nothing; the next history fetch carries the same
    /// numbers from the server's record.
    pub(crate) fn apply_channel_counters(&mut self, counters: &backend::LiveChannelCounters) {
        use sha2::Digest as _;
        let chat_id = jid_id(&counters.jid);
        let Some(mid) = self
            .session
            .live
            .as_ref()
            .and_then(|s| s.server_ids.get(&(chat_id, counters.server_id)).copied())
        else {
            return;
        };
        let mut changed = false;
        if let Some(session) = &mut self.session.live {
            if let Some(msgs) = session.messages.get_mut(&chat_id) {
                if let Some((_, msg)) = msgs.iter_mut().find(|(_, m)| m.id == mid) {
                    msg.reactions = counters.reactions.clone();
                    if let core::model::MessageKind::Poll { options, .. } = &mut msg.kind {
                        for (hash, count) in &counters.poll_votes {
                            for (name, votes) in options.iter_mut() {
                                if sha2::Sha256::digest(name.as_bytes()).as_slice()
                                    == hash.as_slice()
                                {
                                    *votes = *count;
                                }
                            }
                        }
                    }
                    changed = true;
                }
            }
        }
        if changed && self.chatlist.selected_chat == chat_id {
            self.sync_conversation();
        }
    }

    /// Sets my selection on a channel poll message in the
    /// session store and, when it is the open conversation,
    /// the visible copy: the rollback half of the channel
    /// vote pair. Tallies move by the difference between the
    /// current selection and the one being restored, the
    /// same arithmetic a fresh vote applies.
    pub(crate) fn set_poll_my_votes(&mut self, chat_id: u64, msg_id: u64, votes: &[usize]) {
        fn apply(msg: &mut Message, votes: &[usize]) {
            if let MessageKind::Poll { options, my_votes, .. } = &mut msg.kind {
                for (idx, (_, count)) in options.iter_mut().enumerate() {
                    let was = my_votes.contains(&idx);
                    let now = votes.contains(&idx);
                    if now && !was {
                        *count = count.saturating_add(1);
                    } else if was && !now {
                        *count = count.saturating_sub(1);
                    }
                }
                *my_votes = votes.to_vec();
            }
        }
        if let Some(session) = &mut self.session.live {
            if let Some(msgs) = session.messages.get_mut(&chat_id) {
                if let Some((_, msg)) = msgs.iter_mut().find(|(_, m)| m.id == msg_id) {
                    apply(msg, votes);
                }
            }
        }
        if self.chatlist.selected_chat == chat_id {
            if let Some(msg) = self.conversation.conversation.iter_mut().find(|m| m.id == msg_id) {
                apply(msg, votes);
            }
        }
    }

    /// Pages one older slice of a chat's history from the
    /// archive store into the mirror: the retained
    /// window grows at the front by up to [`MIRROR_PAGE`] rows
    /// strictly older than the oldest row currently mirrored.
    /// Returns how many rows were prepended. The chat joins
    /// `paged_chats`, so the retention trim leaves its extended
    /// window alone for the rest of the session, and a short
    /// or empty page latches `paged_to_start`, so later
    /// scroll-to-top triggers go straight to the phone fetch
    /// instead of re-reading a page that cannot exist.
    ///
    /// The paged rows get the archive seed's full treatment
    /// (`seed_archived_message`: protocol IDs, media
    /// references, ballots, poll and event secret
    /// re-registration), because a row the user can scroll to
    /// must be as actionable as one the startup seed filed.
    /// Rows already mirrored are filtered out by ID: the
    /// store orders by (timestamp, id) and the mirror by
    /// timestamp alone, so a same-timestamp row can straddle
    /// the boundary in both.
    pub(crate) fn load_older_from_store(&mut self, chat_id: u64) -> usize {
        let boundary = self.session.live.as_ref().and_then(|session| {
            let jid = session.jids.get(&chat_id)?.clone();
            let (oldest_ts, oldest_pid) = match session.messages.get(&chat_id) {
                Some(rows) if !rows.is_empty() => {
                    let (ts, m) = rows.first()?;
                    // A mirrored row without a protocol ID
                    // (a local system notice) cannot name the
                    // boundary: fall back to its timestamp with
                    // an ID that sorts after every real one, so
                    // the page covers its whole timestamp and
                    // the ID filter below drops the duplicates.
                    let pid = self
                        .session
                        .protocol_ids
                        .get(&m.id)
                        .cloned()
                        .unwrap_or_else(|| "\u{10ffff}".to_owned());
                    (*ts, pid)
                }
                // Nothing mirrored yet: the page is the
                // archive's newest slice, bounded by a
                // timestamp no real row reaches.
                _ => (i64::MAX, String::new()),
            };
            Some((jid, oldest_ts, oldest_pid))
        });
        let Some((jid, before_ts, before_pid)) = boundary else {
            return 0;
        };
        let page = self.session.live.as_ref().and_then(|session| {
            session.store.as_ref()?.messages_before(&jid, before_ts, &before_pid, MIRROR_PAGE).ok()
        });
        let Some(page) = page else {
            return 0;
        };
        let page_len = page.len();
        let Some(mut session) = self.session.live.take() else {
            return 0;
        };
        session.paged_chats.insert(chat_id);
        if page_len < MIRROR_PAGE {
            session.paged_to_start.insert(chat_id);
        }
        let existing: std::collections::HashSet<u64> = session
            .messages
            .get(&chat_id)
            .map(|rows| rows.iter().map(|(_, m)| m.id).collect())
            .unwrap_or_default();
        let mut poll_secrets: Vec<BackendCommand> = Vec::new();
        let mut prepended: Vec<(i64, Message)> = Vec::new();
        for (row, flags) in &page {
            let app_id = message_id(&row.chat_jid, &row.id);
            if existing.contains(&app_id) {
                continue;
            }
            self.seed_archived_message(&mut session, row, *flags, &mut poll_secrets);
            let converted = to_message_with_flags(row, *flags);
            session.seed_ephemeral(chat_id, converted.id, converted.expires_at);
            prepended.push((row.timestamp, converted));
        }
        let count = prepended.len();
        if count > 0 {
            let mut merged = prepended;
            if let Some(old) = session.messages.remove(&chat_id) {
                merged.extend(old);
            }
            // The store page is (timestamp, id) ordered and
            // the old vec is timestamp ordered; a stable sort
            // by timestamp alone merges the two honestly.
            merged.sort_by_key(|(ts, _)| *ts);
            session.messages.insert(chat_id, merged);
            session.rebuild_msg_index(chat_id);
        }
        self.session.live = Some(session);
        for cmd in poll_secrets {
            self.send_backend(cmd);
        }
        if count > 0 && self.chatlist.selected_chat == chat_id {
            self.sync_conversation();
        }
        count
    }

    /// Pages a chat's whole archived history into the mirror:
    /// the full-history consumers that read the conversation
    /// (export, the profile dock's counts and gallery, in-chat
    /// search) call this first, so what they present is the
    /// archive's history, not the retained window.
    /// Bounded by the store itself: the loop ends when a page
    /// comes back short, which `load_older_from_store`
    /// latches, and each iteration either prepends a full
    /// page or stops.
    pub(crate) fn page_chat_fully(&mut self, chat_id: u64) {
        loop {
            let done =
                self.session.live.as_ref().is_some_and(|s| s.paged_to_start.contains(&chat_id));
            if done || self.load_older_from_store(chat_id) == 0 {
                return;
            }
        }
    }

    pub(crate) fn request_older_page(&mut self, chat_id: u64) {
        if let Some(session) = &mut self.session.live {
            session.history_armed.remove(&chat_id);
        }
        let anchor = self.session.live.as_ref().and_then(|session| {
            let jid = session.jids.get(&chat_id)?.clone();
            let store = session.store.as_ref()?;
            let rows = store.messages(&jid).ok()?;
            rows.into_iter()
                .min_by_key(|(m, _)| m.timestamp)
                .map(|(m, _)| (jid, m.id, m.from_me, m.timestamp))
        });
        let Some((chat_jid, oldest_message_id, oldest_from_me, oldest_ts)) = anchor else {
            return;
        };
        // The Fetching latch arms only when the command
        // actually left: it clears only in the
        // fetch's event arms, which a dead channel can never
        // produce, and the stream refuses to re-ask while it
        // stands.
        if self.send_backend_outcome(BackendCommand::FetchOlderMessages {
            chat_jid,
            oldest_message_id,
            oldest_from_me,
            oldest_timestamp_ms: oldest_ts.saturating_mul(1000),
        }) {
            if let Some(session) = &mut self.session.live {
                session.history.insert(chat_id, HistoryFetch::Fetching);
            }
        }
    }

    /// Starts the new-chat dialog's lookup for the number as
    /// typed (design standard section 23). The dialog tracks
    /// the in-flight input so a late outcome for a replaced
    /// input is ignored by the event handlers.
    pub(crate) fn start_new_chat_lookup(&mut self) {
        let phone = self.panels.new_chat.phone.trim().to_owned();
        if phone.is_empty() || self.panels.new_chat.checking.is_some() {
            return;
        }
        // The latest lookup is the standing intent: a
        // username check still in flight loses its claim,
        // so its late success cannot open that chat over
        // this number (its session slot still frees when
        // the outcome lands).
        self.panels.new_chat.username_checking = None;
        self.panels.new_chat.username_not_found = None;
        self.panels.new_chat.username_error = None;
        self.panels.new_chat.username_error_for = None;
        self.panels.new_chat.username_key_required = None;
        self.panels.new_chat.not_found = None;
        self.panels.new_chat.error = None;
        if self.send_backend_outcome(BackendCommand::LookupContact { phone: phone.clone() }) {
            self.panels.new_chat.checking = Some(phone);
        }
    }

    /// A number lookup resolved to a person (design standard
    /// section 23): the conversation opens. One person, one
    /// chat: when the roster already holds a chat under either
    /// of the person's address forms, that chat is selected
    /// as-is (its known title stands; the lookup never renames
    /// a chat the session already knows). Otherwise the
    /// resolved chat enters through the normal upsert path and
    /// is selected, and its picture is asked for through the
    /// avatar pipeline.
    pub(crate) fn apply_contact_resolved(
        &mut self,
        chat: backend::LiveChat,
        alt_jid: Option<String>,
    ) {
        self.panels.new_chat.clear_lookup_state();
        let target = self.resolve_contact_chat(&chat, alt_jid.as_deref());
        // A locked target stays behind the locked folder's
        // gate, exactly as the contact list treats it: the
        // lookup must not route around the gate by opening
        // the chat directly. The dialog closes with no
        // selection made; the chat opens from the folder
        // once the folder itself is unlocked.
        let target_locked = chat.locked
            || self.chatlist.chats.iter().find(|c| c.id == target).is_some_and(|c| c.locked);
        self.close_new_chat();
        if target_locked && !self.session.folder_unlocked {
            return;
        }
        self.select_chat_now(target);
    }

    /// Closes the new-chat popup and resets it to a fresh picker:
    /// no half-typed form, no stale lookup outcome, no half-built
    /// group draft, and an in-flight check or save abandoned (their
    /// outcome events key off the tracked inputs, which this
    /// clears, so a late answer changes nothing).
    pub(crate) fn close_new_chat(&mut self) {
        self.panels.new_chat.open = false;
        crate::rich_ui::group_create::reset_group_draft(self);
        self.panels.new_chat.step = crate::state::NewChatStep::Picker;
        self.panels.new_chat.search.clear();
        self.panels.new_chat.phone.clear();
        self.panels.new_chat.clear_lookup_state();
        self.panels.new_chat.first_name.clear();
        self.panels.new_chat.last_name.clear();
        self.panels.new_chat.sync_to_phone = true;
        self.panels.new_chat.form_country_iso.clear();
        self.panels.new_chat.form_phone.clear();
        self.panels.new_chat.form_dirty = false;
        self.panels.new_chat.country_search.clear();
        self.panels.new_chat.saving = None;
        self.panels.new_chat.save_error = None;
    }

    /// The new-chat popup's contact list: every saved person
    /// the user can start a chat with, merged from the roster's
    /// direct chats and the session's saved contacts, sorted
    /// by name. In a live session a roster chat lists only
    /// when the person is saved; a past chat with an unsaved
    /// number is not a contact . A roster chat and a
    /// saved contact for the same person merge into one row
    /// (the saved name wins); a saved contact with no chat yet
    /// resolves through the lookup path on click. With no live
    /// session (demo mode) there is no saved signal to gate
    /// on, so the demo roster lists as before. The self chat
    /// is not a row here, and locked chats stay gated.
    pub(crate) fn new_chat_contacts(&self) -> Vec<crate::state::NewChatContact> {
        let own_jids = self.own_jids();
        let own: Vec<&str> = own_jids.iter().map(String::as_str).collect();
        let session = self.session.live.as_ref();
        let mut out: Vec<crate::state::NewChatContact> = Vec::new();
        // Canonical saved-contact keys the roster pass has
        // already represented, so the saved pass does not
        // add the same person twice.
        let mut represented: std::collections::HashSet<String> = std::collections::HashSet::new();
        // Identities of locked direct chats (their own JID
        // and their canonical saved-contact key): the saved
        // pass must not reintroduce a locked person as a
        // lookup row, or the picker would route around the
        // locked folder's gate.
        let mut locked_keys: std::collections::HashSet<String> = std::collections::HashSet::new();
        // Canonical key -> phone-number form, for contacts
        // keyed by a non-number address (their number still
        // searches and dials). Both passes below read it.
        let mut phone_forms: std::collections::HashMap<&str, &str> =
            std::collections::HashMap::new();
        if let Some(s) = session {
            for (form, canonical) in &s.saved_contact_forms {
                if form.ends_with("@s.whatsapp.net") {
                    phone_forms.insert(canonical.as_str(), form.as_str());
                }
            }
        }
        for chat in &self.chatlist.chats {
            if chat.kind != core::model::ChatKind::Dm {
                continue;
            }
            let jid = session.and_then(|s| s.jids.get(&chat.id)).map(String::as_str);
            if chat.locked {
                if let (Some(jid), Some(s)) = (jid, session) {
                    locked_keys.insert(jid.to_owned());
                    if let Some(canonical) = s.saved_contact_forms.get(jid) {
                        locked_keys.insert(canonical.clone());
                    }
                }
                continue;
            }
            if crate::chat_list::is_self_chat(chat, &own, jid, &self.own_display_name()) {
                continue;
            }
            if let Some(jid) = jid {
                if let Some(s) = session {
                    if let Some(canonical) = s.saved_contact_forms.get(jid) {
                        represented.insert(canonical.clone());
                    }
                    represented.insert(jid.to_owned());
                }
            }
            let saved_name = picker_saved_name(session, jid);
            // Saved people only in a live session:
            // an unsaved number is a past chat, not a contact.
            if session.is_some() && saved_name.is_none() {
                continue;
            }
            let name = saved_name.cloned().unwrap_or_else(|| chat.title.clone());
            let phone = match jid {
                Some(j) if j.ends_with("@s.whatsapp.net") => {
                    j.split('@').next().unwrap_or("").to_owned()
                }
                Some(j) => {
                    // The chat is addressed by a non-number
                    // JID: the number lives on the saved
                    // contact's canonical form, or on a number
                    // form that maps to this JID as canonical.
                    let via_canonical = session
                        .and_then(|s| s.saved_contact_forms.get(j))
                        .filter(|c| c.ends_with("@s.whatsapp.net"))
                        .map(|c| c.split('@').next().unwrap_or("").to_owned());
                    via_canonical
                        .or_else(|| {
                            phone_forms.get(j).map(|f| f.split('@').next().unwrap_or("").to_owned())
                        })
                        .unwrap_or_default()
                }
                None => String::new(),
            };
            // The About line rides the session's About
            // cache, resolved like the saved name above:
            // the chat's own address first, then its
            // canonical saved-contact form, folded to one
            // line: the row's snippet slot is single-line.
            let about = jid
                .and_then(|j| self.session.contact_about.get(j))
                .or_else(|| {
                    jid.and_then(|j| session.and_then(|s| s.saved_contact_forms.get(j)))
                        .and_then(|canonical| self.session.contact_about.get(canonical))
                })
                .map(|about| picker_about_line(about))
                .unwrap_or_default();
            let username = picker_username(self, session, jid, &phone_forms);
            out.push(crate::state::NewChatContact {
                name,
                phone,
                username,
                chat_id: Some(chat.id),
                jid: jid.map(str::to_owned).unwrap_or_default(),
                about,
            });
        }
        if let Some(s) = session {
            for (jid, name) in &s.saved_contacts {
                if represented.contains(jid) || locked_keys.contains(jid) {
                    continue;
                }
                let phone = if jid.ends_with("@s.whatsapp.net") {
                    jid.split('@').next().unwrap_or("").to_owned()
                } else if let Some(form) = phone_forms.get(jid.as_str()) {
                    form.split('@').next().unwrap_or("").to_owned()
                } else {
                    String::new()
                };
                let username = picker_username(self, session, Some(jid), &phone_forms);
                out.push(crate::state::NewChatContact {
                    name: name.clone(),
                    phone,
                    username,
                    chat_id: None,
                    jid: jid.clone(),
                    about: self
                        .session
                        .contact_about
                        .get(jid)
                        .map(|about| picker_about_line(about))
                        .unwrap_or_default(),
                });
            }
        }
        out.sort_by(|a, b| {
            a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.phone.cmp(&b.phone))
        });
        out
    }

    /// Asks the backend for the About text of each picker
    /// contact being shown, one single-contact fetch per
    /// person: the native picker rows carry the person's
    /// About as their second line, and the data exists only
    /// behind the user-info query. The pickers pass the
    /// contacts they are about to paint (their filtered
    /// list), so a contact is only ever asked about when
    /// its row is actually shown, never the whole address
    /// book up front in one bulk fetch. Each ask rides the
    /// session's shared fetch-once set, the profile dock's
    /// own: the single answer fills the one cache both
    /// surfaces read, a contact already answered or already
    /// in flight is skipped, and a dispatch that never left
    /// releases its mark, like the dock's own dispatch does.
    /// Called from the pickers' draw, the verified-badge
    /// precedent.
    pub(crate) fn ensure_picker_abouts(&mut self, contacts: &[crate::state::NewChatContact]) {
        if !self.session.live_mode {
            return;
        }
        for contact in contacts {
            if contact.jid.is_empty()
                || !contact.about.is_empty()
                || self.session.contact_about.contains_key(&contact.jid)
            {
                continue;
            }
            if !self.session.contact_about_requested.insert(contact.jid.clone()) {
                continue;
            }
            let sent = self.send_backend_outcome(backend::BackendCommand::FetchContactAbout {
                chat_jid: contact.jid.clone(),
            });
            if !sent {
                self.session.contact_about_requested.remove(&contact.jid);
            }
        }
    }

    /// Opens the chat for one picker contact row: an
    /// existing roster chat is selected directly; a saved
    /// contact with no chat yet goes through the number
    /// lookup, whose resolution opens the chat (the popup
    /// stays open meanwhile and shows the check's state).
    pub(crate) fn open_new_chat_contact(&mut self, contact: &crate::state::NewChatContact) {
        if let Some(id) = contact.chat_id {
            self.close_new_chat();
            self.select_chat_now(id);
            return;
        }
        if contact.phone.is_empty() {
            return;
        }
        self.panels.new_chat.phone = contact.phone.clone();
        self.start_new_chat_lookup();
    }

    /// Opens the self chat from the popup's own entry: the
    /// roster's self chat when one exists, else a lookup of
    /// the account's own number through the same path a
    /// contact takes.
    pub(crate) fn open_new_chat_self(&mut self) {
        let own_jids = self.own_jids();
        let own: Vec<&str> = own_jids.iter().map(String::as_str).collect();
        let own_name = self.own_display_name();
        let found = self.chatlist.chats.iter().find(|chat| {
            let jid =
                self.session.live.as_ref().and_then(|s| s.jids.get(&chat.id)).map(String::as_str);
            crate::chat_list::is_self_chat(chat, &own, jid, &own_name)
        });
        if let Some(chat) = found {
            // A locked self chat stays behind the locked
            // folder's gate: the popup does not open it, and
            // the number lookup below must not route around
            // the gate either.
            if chat.locked {
                return;
            }
            let id = chat.id;
            self.close_new_chat();
            self.select_chat_now(id);
            return;
        }
        if let Some(pn) = own_jids.iter().find(|j| j.ends_with("@s.whatsapp.net")) {
            self.panels.new_chat.phone = pn.split('@').next().unwrap_or("").to_owned();
            self.start_new_chat_lookup();
        }
    }

    /// The new-contact form's Message action: start a chat
    /// with the number without saving anything, through the
    /// same lookup a picker row uses.
    pub(crate) fn do_new_contact_message(&mut self) {
        if self.panels.new_chat.saving.is_some() {
            return;
        }
        self.panels.new_chat.save_error = None;
        self.start_new_chat_lookup();
    }

    /// The new-contact form's Save action: dispatch the save
    /// with the names as collected (the full name is the first
    /// name and last name joined, the pair the contact
    /// mutation carries). The save's outcome event drives
    /// what happens next: a landed save continues into the
    /// number lookup that opens the chat; a failure stays in
    /// the form with the reason inline.
    pub(crate) fn do_new_contact_save(&mut self) {
        if self.panels.new_chat.saving.is_some() || self.panels.new_chat.checking.is_some() {
            return;
        }
        let first = self.panels.new_chat.first_name.trim().to_owned();
        if first.is_empty() {
            self.panels.new_chat.save_error =
                Some(crate::i18n::t("chats.save_name_required").clone());
            return;
        }
        let phone = self.panels.new_chat.phone.trim().to_owned();
        if phone.is_empty() {
            return;
        }
        let last = self.panels.new_chat.last_name.trim();
        let full_name = if last.is_empty() { first.clone() } else { format!("{first} {last}") };
        self.panels.new_chat.save_error = None;
        self.panels.new_chat.error = None;
        self.panels.new_chat.not_found = None;
        self.panels.new_chat.save_seq += 1;
        let request_id = self.panels.new_chat.save_seq;
        if self.send_backend_outcome(backend::BackendCommand::SaveContact {
            phone: phone.clone(),
            full_name,
            first_name: first,
            save_on_primary: self.panels.new_chat.sync_to_phone,
            request_id,
        }) {
            self.panels.new_chat.saving = Some((phone, request_id));
        }
    }

    /// A contact save landed (the ContactSaved handler): the
    /// form continues into the number lookup that opens the
    /// chat, so saving and starting the chat read as one
    /// action, as the form's button promises.
    pub(crate) fn apply_contact_saved(&mut self, phone: &str, request_id: u64) {
        if self.panels.new_chat.saving.as_ref().map(|(p, id)| (p.as_str(), *id))
            != Some((phone, request_id))
        {
            return;
        }
        self.panels.new_chat.saving = None;
        self.panels.new_chat.save_error = None;
        self.start_new_chat_lookup();
    }
}

/// The longest international number, in digits: the
/// E.164 ceiling every WhatsApp number sits under. The
/// dialpad stops taking digits there, and a pasted number
/// past it cannot submit, instead of sending a lookup or
/// a contact save the server can only refuse.
pub(crate) const MAX_PHONE_DIGITS: usize = 15;

/// One dialpad key press applied to the number being typed:
/// a digit appends (until the E.164 ceiling), `+` starts
/// the international form (it is only meaningful at the
/// head, so a press anywhere else, or a second one, changes
/// nothing), and `<` is the backspace key (it removes the
/// last character, a no-op when empty). Pure over the
/// string so the keypad's behavior is testable without a
/// frame.
pub(crate) fn dialpad_press(phone: &mut String, key: &str) {
    match key {
        "<" => {
            phone.pop();
        }
        "+" => {
            if phone.is_empty() {
                phone.push('+');
            }
        }
        digit => {
            if phone.chars().filter(char::is_ascii_digit).count() < MAX_PHONE_DIGITS {
                phone.push_str(digit);
            }
        }
    }
}

/// Whether the dialpad's typed number may start a chat:
/// seven to fifteen digits (any `+` or formatting does not
/// count), the same plausibility range the panel's Enter
/// confirm, the picker's number-to-form handoff, and the
/// new-contact form's Save gate all use.
pub(crate) fn dialpad_can_submit(phone: &str) -> bool {
    (7..=MAX_PHONE_DIGITS).contains(&phone.chars().filter(char::is_ascii_digit).count())
}

/// Splits an international number into the country its dial
/// code names and the national remainder, for the new-contact
/// form's Country row and national field. The match is the
/// longest dial code in the country table that prefixes the
/// number's digits; when several countries share that code
/// (the +1 zone above all), the locale's own country wins if
/// it is among them, then the zone's main country, then the
/// table's first. A number no dial
/// code prefixes (or no digits at all) splits as the locale's
/// country with every digit national. Pure over the country
/// table so the split is testable without a frame.
pub(crate) fn split_international(number: &str) -> (&'static crate::countries::Country, String) {
    let digits: String = number.chars().filter(char::is_ascii_digit).collect();
    let mut best: Option<&'static crate::countries::Country> = None;
    for country in crate::countries::COUNTRIES {
        if digits.starts_with(country.dial)
            && best.is_none_or(|b| country.dial.len() > b.dial.len())
        {
            best = Some(country);
        }
    }
    let Some(head) = best else {
        return (crate::countries::default_country(), digits);
    };
    let zone: Vec<&'static crate::countries::Country> =
        crate::countries::COUNTRIES.iter().filter(|c| c.dial == head.dial).collect();
    let chosen = if zone.len() == 1 {
        head
    } else {
        // A shared zone code names several countries; the
        // zone's main country (the libphonenumber convention:
        // +1 is the US, +44 the UK, +7 Russia) reads as the
        // number's country, the locale's own country wins
        // when it shares the zone, and the table's first is
        // the last resort.
        const ZONE_MAIN: &[(&str, &str)] = &[
            ("1", "US"),
            ("7", "RU"),
            ("39", "IT"),
            ("44", "GB"),
            ("47", "NO"),
            ("61", "AU"),
            ("358", "FI"),
        ];
        let local = crate::countries::default_country();
        zone.iter()
            .copied()
            .find(|c| c.iso == local.iso)
            .or_else(|| {
                ZONE_MAIN
                    .iter()
                    .find(|(dial, _)| *dial == head.dial)
                    .and_then(|(_, iso)| zone.iter().copied().find(|c| c.iso == *iso))
            })
            .unwrap_or(head)
    };
    (chosen, digits[chosen.dial.len()..].to_owned())
}

/// Whether the new-contact form's Save may run: a first name
/// and a composed number that passes the same seven-digit
/// threshold every other number entry in the panel uses. The
/// native form's disabled-until-valid Save, on the app's own
/// plausibility rule.
pub(crate) fn new_contact_can_save(first_name: &str, dial: &str, national: &str) -> bool {
    !first_name.trim().is_empty()
        && dialpad_can_submit(&crate::countries::compose_number(dial, national))
}

/// Filters the new-chat popup's contact list by the search
/// text: a case-insensitive name substring, or a digit
/// substring of the number when the query carries digits
/// (so typing a number fragment finds the person by number,
/// as the official pickers do). An empty query keeps the
/// whole list.
pub(crate) fn filter_new_chat_contacts(
    contacts: &[crate::state::NewChatContact],
    query: &str,
) -> Vec<crate::state::NewChatContact> {
    let query = query.trim();
    if query.is_empty() {
        return contacts.to_vec();
    }
    let needle = query.to_lowercase();
    let digits: String = query.chars().filter(char::is_ascii_digit).collect();
    contacts
        .iter()
        .filter(|c| {
            c.name.to_lowercase().contains(&needle)
                || (!c.username.is_empty()
                    && c.username.to_lowercase().contains(needle.trim_start_matches('@')))
                || (!digits.is_empty() && c.phone.contains(&digits))
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod channel_tests;

#[cfg(test)]
mod channel_admin_tests;

#[cfg(test)]
#[cfg(test)]
mod new_chat_tests;

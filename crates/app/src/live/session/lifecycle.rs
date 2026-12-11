//! Session lifecycle while live: presence, the backend command channel, log out and session teardown. Split out of `session.rs` under the module fences successor-swap pattern (see MODULES.md).

use super::*;

impl crate::state::App {
    /// Publishes this account's own presence from the app's
    /// foreground state, once per frame from `poll_backend`.
    /// Available is earned only while the session is linked, the
    /// window is in the foreground, and the account's fetched
    /// `online` privacy value allows being seen online: with
    /// `online` set to `none` the app never announces available
    /// at all, so a stored privacy choice is never contradicted
    /// (the server enforces the same setting for watchers, this
    /// is the sending side honoring it too). While the privacy
    /// state has not been fetched yet nothing is announced
    /// either: an unknown value must not be read as permission.
    /// Leaving the foreground, losing the link, or tightening
    /// the privacy value publishes unavailable; a dropped link
    /// also forgets what was sent, so the next link starts from
    /// a clean slate instead of trusting a stale marker.
    pub(crate) fn sync_own_presence(&mut self, ctx: &egui::Context) {
        let foreground = ctx.input(|i| i.viewport().focused.unwrap_or(false))
            && crate::chat_list::window_visible(ctx);
        self.sync_own_presence_foreground(foreground);
    }

    pub(crate) fn sync_own_presence_foreground(&mut self, foreground: bool) {
        let linked = self.session.live.as_ref().is_some_and(|s| s.status.is_linked());
        if !linked {
            self.session.own_presence_sent = None;
            return;
        }
        let privacy_allows = !self.session.privacy_state.is_empty()
            && self.session.privacy_state.get("online").map(String::as_str) != Some("none");
        let desired = foreground && privacy_allows;
        if self.session.own_presence_sent == Some(desired) {
            return;
        }
        if !desired && self.session.own_presence_sent.is_none() {
            // Nothing was ever announced this link, so there is
            // no availability to withdraw: the state is recorded
            // without a send, and a later foreground earns the
            // real transition.
            self.session.own_presence_sent = Some(false);
            return;
        }
        // The marker stands only when the command actually
        // left, like the presence watch: on a dead channel
        // nothing was published, and a later frame re-earns it.
        if self.send_backend_outcome(BackendCommand::SetOwnPresence { available: desired }) {
            self.session.own_presence_sent = Some(desired);
        }
    }

    /// Dispatches one command and reports whether it
    /// reached the backend worker. Send paths that file a
    /// local echo read the outcome: an echo filed for a
    /// command that never left the app must not sit at
    /// Sending forever.
    pub(crate) fn send_backend_outcome(&mut self, cmd: BackendCommand) -> bool {
        if self.shell.debug.mode {
            let name = format!("{cmd:?}");
            let name = name.split([' ', '{', '(']).next().unwrap_or("Command");
            self.trace_push("command", &format!("Command {name} sent to backend"), None);
        }
        if let Some(session) = &self.session.live {
            // A failed dispatch is never silent: the
            // channel only fails when the backend worker is
            // gone, and a user action vanishing without a word
            // reads as the app ignoring the click. The failure
            // is logged with the command's name and surfaced
            // once per burst (the notice is only replaced when
            // it is not already this one).
            #[cfg(test)]
            let injected_failure = FAIL_BACKEND_SEND_AFTER.with(|slot| match slot.get() {
                Some(0) => {
                    slot.set(None);
                    true
                }
                Some(n) => {
                    slot.set(Some(n - 1));
                    false
                }
                None => false,
            });
            #[cfg(not(test))]
            let injected_failure = false;
            let send_failed = injected_failure || session.channels.commands.send(cmd).is_err();
            if send_failed {
                tracing::warn!("backend command could not be dispatched (worker gone)");
                let text = crate::i18n::t("notice.dispatch_failed");
                if self.shell.notice.as_ref().map(|n| n.text.as_str()) != Some(text.as_str()) {
                    self.shell.notice = Some(Notice::error(text));
                }
                return false;
            }
        }
        true
    }

    /// Starts the new-chat picker's username lookup (see
    /// `crate::live::actions::username_lookup`).
    pub(crate) fn start_username_lookup(&mut self, username: String) {
        crate::live::actions::username_lookup::start_username_lookup(self, username);
    }

    pub(crate) fn send_backend(&mut self, cmd: BackendCommand) {
        let _ = self.send_backend_outcome(cmd);
    }

    /// Whether the account menu may offer Log out: a session
    /// exists and this device is linked (connected now, or
    /// temporarily disconnected, in which case the backend still
    /// holds the link to end). A session that is still pairing
    /// has nothing to unlink, and a dead session cannot act.
    pub(crate) fn can_log_out(&self) -> bool {
        self.session.live.as_ref().is_some_and(|session| {
            !session.logout_requested
                && matches!(session.status, LinkStatus::Linked | LinkStatus::Lost(_))
        })
    }

    /// Logs the linked device out; the account menu parks the
    /// confirmation and its confirm button lands here. Sends the
    /// backend's disconnect command exactly once: the request is
    /// latched on the session, so a repeat call sends nothing.
    /// The backend unlinks the device and deletes its sign-in
    /// data when the run ends; the session object itself is
    /// dropped by [`App::end_live_session`] once the backend has
    /// finished reporting, so a deregistration failure it emits
    /// is applied (and shown) before the teardown.
    pub(crate) fn log_out(&mut self) {
        let ready = self.session.live.as_ref().is_some_and(|session| {
            !session.logout_requested
                && matches!(session.status, LinkStatus::Linked | LinkStatus::Lost(_))
        });
        if !ready {
            return;
        }
        // The disconnect is dispatched before any state moves:
        // on a dead channel the dispatch fails (and
        // send_backend_outcome surfaces it), the latch stays
        // unspent and the session stays linked, so the logout
        // can be re-issued instead of being stranded.
        if !self.send_backend_outcome(BackendCommand::Disconnect) {
            return;
        }
        if let Some(session) = &mut self.session.live {
            session.logout_requested = true;
            session.status = LinkStatus::LoggingOut;
            session.clear_qr();
        }
        self.panels.my_profile_open = false;
        // The logout plays out on the connect screen: its status
        // line names the in-flight state, then the logged-out
        // state once the session is gone.
        self.shell.screen = crate::state::Screen::Connect;
    }

    /// Releases every in-flight operation whose outcome was
    /// settled only by the run that just ended, whether it
    /// ended by logout ([`App::end_live_session`]) or by a
    /// backend crash (the Crashed arm in events.rs): the dead
    /// run's outcome events can never arrive, so a stranded
    /// snapshot, flag or Loading entry would be spent by, or
    /// would suppress, the next run instead. Failure latches
    /// are deliberately not touched: they are the retry
    /// gestures' state, not in-flight state.
    pub(crate) fn release_in_flight_state(&mut self) {
        // In-flight group saves and the member-label set are
        // settled only by the ended session's outcome events,
        // which can never arrive now: the queued subjects go
        // with it, or the next session's first GroupInfoSaved
        // would spend a stale subject on the roster and the
        // archive (items 191/221), and the pending flag goes
        // with it, or it would disable that group's
        // member-label Save for good, Save being the only
        // dispatch that could ever clear it.
        self.conversation.pending_group_info.clear();
        // A username lookup task of the ended session can
        // still finish into the void: its in-flight slot
        // goes with the session, or it would refuse every
        // lookup of the next session forever.
        self.session.username_lookup_in_flight = None;
        self.panels.groups.member_label_pending = None;
        // The self-read adoption ledger is this session's
        // memory: the next session re-seeds its badges from the
        // archive and must be free to adopt the same messages
        // against those fresh counts.
        self.session.self_read_adopted.clear();
        // The mark-unread and edit rollback snapshots are
        // settled only by the ended session's outcome events
        // too, so they go with it: a stale snapshot would be
        // spent by the next session's first failure instead
        // of that session's own pre-edit state.
        self.conversation.pending_unread.clear();
        self.conversation.pending_event_edits.clear();
        self.conversation.pending_edits.clear();
        // Fetched group member state and any channel create
        // in flight belonged to the ended session; both go.
        self.panels.channel_create_pending = false;
        self.panels.pending_channel_create_picture = None;
        self.panels.groups.live_members.clear();
        self.panels.groups.own_admin.clear();
        self.panels.groups.own_member_labels.clear();
        self.panels.groups.members_requested.clear();
        // A status post in flight belonged to the ended
        // session; its flag and staged media go with it.
        // The composer open state is the user's own and stays.
        self.panels.updates.posting = false;
        self.panels.updates.pending_media = None;
        // Media fetches in flight belonged to the ended
        // session: their outcome events can never arrive now,
        // and every ensure_*_fetch early-returns on an entry
        // that is already present, so a stranded Loading entry
        // would spin its tile forever in the next session.
        // Only the Loading entries go: a Failed entry is the
        // retry gestures' latch and stays, and landed bytes
        // live in the texture and file maps, not here.
        self.media.photo_fetch.retain(|_, state| *state != crate::state::PhotoFetchState::Loading);
        self.media
            .sticker_fetch
            .retain(|_, state| *state != crate::state::PhotoFetchState::Loading);
        self.media.voice_fetch.retain(|_, state| *state != crate::state::VoiceFetchState::Loading);
        self.media.video_fetch.retain(|_, state| *state != crate::state::PhotoFetchState::Loading);
        self.media.poster_fetch.retain(|_, state| *state != crate::state::PhotoFetchState::Loading);
        // The synced sticker picker's in-flight set follows
        // the same rule: its outcome arms belonged to the
        // ended session, so a stranded hash is never re-asked.
        // The failed latch stays, like the media maps above.
        self.conversation.picker.synced_sticker_fetching.clear();
        // Business profile fetches in flight belonged to the
        // ended session too: their fetched and failed arms can
        // never land now, and both ensure fns gate on these
        // marks every frame, so a stranded mark would keep
        // that profile from ever being fetched again. The
        // failure latches (profiles_failed, own_profile_failed)
        // are not touched: items 157/225 govern those.
        self.panels.business.profile_fetching.clear();
        self.panels.business.own_profile_fetching = false;
        // Catalog page fetches in flight belonged to the
        // ended session: no fetched or failed arm can land
        // now, so the loading flag releases, leaving the
        // loaded pages, the cursor and any recorded failure
        // exactly as they were. A surviving cursor offers
        // its page again through the load-more row, which
        // gates on this flag. Product images in flight get
        // the media rule above: the Loading entries go, so
        // the catalog paint can ask again, and Ready and
        // Failed entries stay.
        for state in self.panels.business.catalogs.values_mut() {
            state.loading = false;
            // A collections fetch in flight belonged to the
            // ended session too: releasing its flag
            // is what puts the missing collections back in the
            // reopen plan, since a landed answer is `Some`.
            state.collections_loading = false;
        }
        self.panels
            .business
            .product_images
            .retain(|_, state| !matches!(state, crate::state::ProductImageState::Loading));
        // Poll votes and event RSVPs in flight belonged to
        // the ended run too: their rollback snapshots are
        // settled only by that run's outcome events, so they
        // go with it, or the next run's first failure would
        // roll back to a vote or RSVP it never made.
        self.conversation.pending_poll_votes.clear();
        self.conversation.pending_event_rsvps.clear();
        // A call-link create or preview in flight belonged
        // to the ended run: its answer can never arrive now,
        // and the busy flag gates every later link action.
        self.calls.link_busy = false;
        // The outgoing call's adoption flags belonged to
        // the ended run too: they are remembered only until
        // the run's first phase event adopts the call, an
        // event that can never arrive now, and a surviving
        // flag would be adopted by the next run's first
        // unrelated call instead, claiming a video or
        // call-link call that is neither.
        self.calls.outgoing_video = false;
        self.calls.outgoing_link = false;
        // The remaining optimistic rollback snapshots are
        // settled only by the ended run's outcome events,
        // exactly like the edit, unread, poll and RSVP
        // snapshots above: a survivor would be spent by
        // the next run instead, and the send paths take
        // their snapshots first-wins (entry().or_insert),
        // so a stale snapshot is not even overwritten by
        // the next run's own send before its failure
        // restores it. The set: reactions and channel
        // reactions, stars, pins, keeps, chat actions,
        // lock actions, blocks, leaves, disappearing
        // timers, revokes, delete-for-me rows, and the
        // business saves and toggles (label definitions,
        // chat and message label toggles, quick replies).
        self.conversation.pending_reactions.clear();
        self.conversation.pending_channel_reactions.clear();
        self.conversation.pending_stars.clear();
        self.conversation.pending_pins.clear();
        self.conversation.pending_keeps.clear();
        self.conversation.pending_chat_actions.clear();
        self.conversation.pending_lock_actions.clear();
        self.conversation.pending_favorites.clear();
        self.conversation.pending_blocks.clear();
        self.conversation.pending_leave.clear();
        self.conversation.pending_timers.clear();
        self.conversation.pending_revokes.clear();
        self.conversation.pending_delete_for_me.clear();
        self.panels.business.pending_label_saves.clear();
        self.panels.business.pending_chat_labels.clear();
        self.panels.business.pending_message_labels.clear();
        self.panels.business.pending_quick_saves.clear();
        pending_waits::clear_pending_chat_waits(self);
        // A group create in flight belonged to the ended
        // run: the first group upsert of the next run
        // would otherwise claim the create's outcome and
        // speak its notice for a group this run did not
        // create (the hazard the backend Error arm already
        // guards for its own path). The add-participant
        // wait is settled by the ended run's refreshed
        // member list the same way.
        self.panels.groups.create_pending = false;
        self.panels.groups.pending_create_picture = None;
        self.panels.groups.participant_add_awaiting = None;
        // Channel follow and create waits belonged to the
        // ended run too: their outcome events can
        // never arrive now, so a surviving follow mark would
        // refuse that channel's next follow forever and a
        // surviving create mark would refuse every later
        // channel create, with its staged picture applied to
        // a channel this run did not create.
        self.panels.channel_follow_pending.clear();
        self.panels.channel_create_pending = false;
        self.panels.pending_channel_create_picture = None;
        // An open order dialog belonged to the ended run:
        // its answer can never arrive now, and the dialog's
        // Loading state has no other way out.
        self.panels.business.order_dialog = None;
        // Media downloads in flight belonged to the ended
        // run: their MediaSaved answers can never arrive
        // now, and a surviving entry spins its message's
        // download chip in the next run forever (the
        // backend Error arm clears the set for its path;
        // the boundary is the same shape).
        self.media.downloads.clear();
        // Status reactions in flight and the status
        // audience adoption latch belonged to the ended
        // run: a surviving reaction snapshot would be
        // restored by the next run's first status
        // reaction failure, and a surviving latch would
        // suppress the next session's one audience ask,
        // leaving the previous session's adopted audience
        // standing as the new session's own. The adopted
        // values themselves are left to the next
        // session's privacy state to re-adopt.
        self.panels.updates.reaction_pending.clear();
        self.panels.updates.status_privacy_synced = false;
        // The About fetch-once marks belonged to the
        // ended session, like the group member marks
        // above: a surviving mark suppresses the next
        // session's ask for that contact forever. The
        // fetched texts are a mirror and go at logout
        // (see end_live_session).
        self.session.contact_about_requested.clear();
        self.session.contact_info_requested.clear();
        // A number lookup in flight belonged to the
        // ended run: its outcome events carry the number
        // back, and none can arrive now, so the dialog's
        // checking state would wait forever.
        self.panels.new_chat.checking = None;
        self.panels.new_chat.username_checking = None;
        // A contact save in flight belonged to the ended
        // run the same way: its answer can never arrive
        // now, and the saving flag gates the form's save
        // and paints its progress text, so the form would
        // sit on "Saving the contact…" and refuse a
        // retry. The draft itself stays so the user can
        // retry by hand; the write is not replayed, since
        // it may already have landed.
        self.panels.new_chat.saving = None;
    }

    /// Ends the current live session for good after a logout:
    /// the session object is dropped, the live data mirrors are
    /// cleared so nothing from the unlinked account is presented
    /// as current, and the app lands on the connect screen, from
    /// which a fresh link starts on its own (see
    /// `draw_connect`): a logged-out device returns to the plain
    /// login page, not to a panel. The ended account's archive
    /// goes with it: logging out ends the link and the local
    /// archive with it, so the next start mints a fresh empty
    /// archive instead of reloading the unlinked account's
    /// history . A fake session owns no archive and
    /// leaves the file alone.
    pub(crate) fn end_live_session(&mut self) {
        self.end_live_session_inner(true, true);
    }

    /// The shared teardown behind a logout and a park (see
    /// `accounts.rs`): a logout deletes the ended slot's
    /// archive and lands logged out; a park keeps both, so
    /// the stored session resumes exactly as it was.
    pub(crate) fn end_live_session_inner(&mut self, delete_archive: bool, logged_out: bool) {
        // The live call's history entry is written before the
        // session (and its archive handle) goes: no end event
        // can arrive for it after teardown, and the archive on
        // disk is exactly what survives a logout.
        self.record_active_call_at_boundary();
        // A parked link belongs to the session being ended: it
        // was parked because that session was not ready to act
        // on it, so it must not survive into the next session,
        // where it could select a matching chat or prefill an
        // invite the next account did not open. Clearing it
        // before the early return covers a link parked while
        // the session was still starting, when there is no live
        // session object left to take.
        self.services.pending_link = None;
        // The inbox files are the parked link's on-disk
        // counterpart: a file a second process forwarded but
        // no poll drained yet would be taken by the next
        // session's first poll, so logout discards them too.
        crate::deep_link::discard_link_inbox(&backend::data_dir());
        // The archive is removed below only for a real session:
        // a fake session never linked a real account, so its
        // logout must not delete the on-disk archive.
        let ended_real_session = self.session.live.as_ref().is_some_and(|session| !session.fake);
        if self.session.live.take().is_none() {
            return;
        }
        // The ended session takes the pair-code shown latch
        // with it.
        self.session.pair_code_shown = false;
        crate::community::community_query::reset_query_state(self);
        // A staged send belongs to the account that staged
        // it: the staged files, their pending reads and the
        // send itself all die with this session, so a file
        // staged under one account can never be submitted
        // under the next one that signs in.
        self.conversation.staged_send = None;
        self.release_in_flight_state();
        // A load still in flight belonged to the ended session:
        // dropping its receiver discards the late snapshot (and
        // the store it carries) instead of letting it land in
        // whatever session starts next.
        self.session.archive_load = None;
        // The ended account's archive must not outlive the link:
        // the store handle went with the session above and the
        // load's receiver went just above, so removing the file
        // now cannot strand a live writer. A fake session never
        // owned an archive and skips this (see above).
        if ended_real_session && delete_archive {
            teardown::clear_ended_session_store(self);
        }
        self.session.logged_out = logged_out;
        self.chatlist.chats = Vec::new();
        self.conversation.conversation = Vec::new();
        // The presence feed belonged to the ended session: the
        // watch is dropped without an unsubscribe (the backend
        // is gone; there is nothing left to answer it) and the
        // reported state goes with it.
        self.session.presence_watch = None;
        self.session.live_presence.clear();
        self.sync_conversation();
        // The call history mirror goes with the chats: it is
        // reloaded from the archive when the next session starts.
        self.calls.live_entries = Vec::new();
        self.calls.recorded_ids.clear();
        // The live call goes with the session too: its control
        // sends settle only on the ended session's events, which
        // can never arrive now, and a surviving card would stand
        // into the next session refusing every later call, its
        // action latch armed against a call that no longer
        // exists.
        self.calls.active = None;
        self.calls.pending_incoming = None;
        self.calls.media = crate::call_ui::CallMediaState::default();
        self.calls.invite_open = false;
        self.panels.my_profile.forget_account();
        self.panels.my_profile_open = false;
        // The new-chat panel goes with the session too: its
        // group draft carries contact snapshots copied from
        // the ended account's roster, so a panel left open
        // would present (and could submit) the previous
        // account's picks under the next account that links
        // in this instance. Closing it returns the flow to
        // its pristine picker state and empties the draft.
        self.close_new_chat();
        // The lock code goes with the session: it is the
        // documented recovery for a forgotten code (log out to
        // unlink), and a fresh link starts without one. The
        // chats' lock state itself is account state and is
        // untouched; only this device's local gate is removed.
        if logged_out && self.session.lock_code.is_some() {
            self.session.lock_code = None;
            // App lock shares the code, so it goes with
            // it: a gate with no verifier must never
            // survive to lock the next session shut.
            self.settings.app_lock_enabled = false;
            self.session.app_locked = false;
            let _ = self.persist_settings();
        }
        teardown::clear_status_mirror(self);
        session_mirrors::clear_contact_and_privacy_mirrors(&mut self.session); // The account's own business profile goes with
                                                                               // the account, like my_profile above: its ensure
                                                                               // gates on the value being present, so a survivor
                                                                               // would stand as the next account's own profile
                                                                               // and suppress its fetch for good.
        self.panels.business.own_profile = None;
        self.panels.business.own_profile_failed = None;
        self.panels.business.own_editor = None;
        self.panels.business.own_saving = false;
        self.panels.business.own_save_failed = None;
        self.shell.screen = crate::state::Screen::Connect;
    }

    /// Keeps the presence watch on the open conversation. The
    /// watch is a single subscription: the DM chat currently
    /// open, while the session is linked. Moving it unsubscribes
    /// the chat being left and drops its reported presence, so
    /// the header only ever shows presence that is still being
    /// fed. Runs once per frame from `poll_backend`; every
    /// selection path (chat list, search, calls, notifications)
    /// is covered without each one having to know.
    ///
    /// The same reconciliation asks for the open group's member
    /// list the first time it is needed: the header's group line
    /// is the real member count, and the list is shared with the
    /// profile panel (same request set, same answers).
    pub(crate) fn sync_presence_watch(&mut self) {
        let desired: Option<(u64, String)> = self.session.live.as_ref().and_then(|session| {
            if !session.status.is_linked() {
                return None;
            }
            let id = self.chatlist.selected_chat;
            let chat = self.chatlist.chats.iter().find(|c| c.id == id)?;
            if chat.kind != ChatKind::Dm {
                return None;
            }
            session.jids.get(&id).map(|jid| (id, jid.clone()))
        });
        if desired != self.session.presence_watch {
            if let Some((old_id, old_jid)) = self.session.presence_watch.take() {
                self.session.live_presence.remove(&old_id);
                self.send_backend(BackendCommand::SetPresenceSubscription {
                    chat_jid: old_jid,
                    subscribed: false,
                });
            }
            if let Some((id, jid)) = desired {
                // The watch is armed only when the subscription
                // actually left, like the group
                // members fetch below: on a dead
                // channel nothing was subscribed, so the watch
                // stays unarmed and a later frame can re-earn it.
                if self.send_backend_outcome(BackendCommand::SetPresenceSubscription {
                    chat_jid: jid.clone(),
                    subscribed: true,
                }) {
                    self.session.presence_watch = Some((id, jid));
                }
            }
        }
        let group_jid: Option<String> = self.session.live.as_ref().and_then(|session| {
            if !session.status.is_linked() {
                return None;
            }
            let id = self.chatlist.selected_chat;
            let chat = self.chatlist.chats.iter().find(|c| c.id == id)?;
            if chat.kind != ChatKind::Group || self.panels.groups.members_requested.contains(&id) {
                return None;
            }
            session.jids.get(&id).cloned()
        });
        if let Some(jid) = group_jid {
            // The fetch-once mark stands only when the fetch
            // actually left.
            if self.send_backend_outcome(BackendCommand::FetchGroupMembers { chat_jid: jid }) {
                self.panels.groups.members_requested.insert(self.chatlist.selected_chat);
            }
        }
    }

    /// The conversation header's second line for a chat. Demo
    /// chats carry their own (presence text for DMs, member
    /// names for groups). For live chats the line is derived
    /// from live state only: the watched contact's presence for
    /// a DM, the fetched member names for a group, and nothing
    /// for a channel (the backend surfaces no channel counts).
    /// A live chat whose state has not arrived gets an empty
    /// line, never a placeholder.
    pub(crate) fn header_subtitle(&self, chat: &Chat) -> String {
        if self.session.live.is_none() {
            return chat.subtitle.clone();
        }
        match chat.kind {
            ChatKind::Dm => match self.session.live_presence.get(&chat.id) {
                Some(presence) if presence.online => crate::i18n::t("presence.online"),
                Some(presence) => presence.last_seen.map(last_seen_label).unwrap_or_default(),
                None => String::new(),
            },
            ChatKind::Group => self
                .panels
                .groups
                .live_members
                .get(&chat.id)
                .map(|rows| {
                    // The native group line is the member
                    // names, comma-separated, in the fetched
                    // order; the account's own row reads
                    // "You", like the member list in the
                    // info dock. The header ellipsizes a
                    // long list, so no cap is applied here.
                    // Self is matched on the full address
                    // or the user part alone, the same
                    // comparison the member list uses.
                    let own = self.own_jids();
                    let own_users: Vec<&str> = own
                        .iter()
                        .map(|j| j.split(['@', ':']).next().unwrap_or(j.as_str()))
                        .collect();
                    rows.iter()
                        .map(|row| {
                            let user = row
                                .address
                                .split(['@', ':'])
                                .next()
                                .unwrap_or(row.address.as_str());
                            let is_self =
                                own.iter().any(|j| j == &row.address) || own_users.contains(&user);
                            if is_self {
                                crate::i18n::t("profile.you")
                            } else {
                                row.label.clone()
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default(),
            ChatKind::Channel => String::new(),
        }
    }

    /// Requests a pairing code for the typed phone number (digits
    /// only, the protocol wants international format without `+`).
    /// Asks the backend for a pairing code. Reports whether
    /// the command actually left, so the caller can arm the
    /// code-shown latch only for a code that is coming
    pub(crate) fn request_pair_code(&mut self) -> bool {
        let digits: String = self.session.pair_phone.chars().filter(char::is_ascii_digit).collect();
        if digits.is_empty() {
            self.shell.notice = Some(Notice::info(crate::i18n::t("connect.enter_number_first")));
            return false;
        }
        self.send_backend_outcome(BackendCommand::ConnectPairCode { phone: digits })
    }
}

// Account slots and the demo session: the methods live
// here, with the rest of the session lifecycle impl, and
// the pure slot logic in `accounts.rs`.
impl crate::state::App {
    /// Refreshes the switcher's slot list from disk and
    /// records the running account's label when it is known.
    pub(crate) fn refresh_known_accounts(&mut self) {
        if !self.session.live_mode {
            return;
        }
        let data_dir = backend::data_dir();
        let mut slots = super::accounts::discover_accounts(&data_dir);
        if self.session.live_mode
            && !slots
                .iter()
                .any(|slot| super::accounts::same_slot_id(&slot.id, &self.session.account_id))
        {
            slots.push(crate::state::AccountSlot {
                id: self.session.account_id.clone(),
                label: String::new(),
            });
        }
        if let Some(session) = &self.session.live {
            if session.status.is_linked() && !session.account.is_empty() {
                if let Some(slot) = slots
                    .iter_mut()
                    .find(|s| super::accounts::same_slot_id(&s.id, &self.session.account_id))
                {
                    slot.label = session.account.clone();
                }
            }
        }
        self.session.known_accounts = slots;
        let _ = std::fs::create_dir_all(&data_dir);
        // The registry is shared with the GPUI binary:
        // its slot lines ride through this rewrite
        // verbatim, even though this roster never lists
        // them.
        let registry = super::accounts::registry_path(&data_dir);
        let preserved = std::fs::read_to_string(&registry)
            .map(|text| super::accounts::preserved_gpui_registry_lines(&text))
            .unwrap_or_default();
        let _ = std::fs::write(
            &registry,
            format!(
                "{}{preserved}",
                super::accounts::format_registry(&self.session.known_accounts)
            ),
        );
    }

    /// Parks the running live session without unlinking it:
    /// the backend shuts down (never the disconnect that
    /// ends the link), the mirrors clear like a logout's,
    /// and the slot's session store and archive stay on disk
    /// exactly as they were, ready to resume.
    pub(crate) fn park_live_session(&mut self) {
        if self.session.live.is_some() {
            self.send_backend(BackendCommand::Shutdown);
            self.end_live_session_inner(false, false);
        }
        self.session.live_mode = false;
        self.session.logged_out = false;
    }

    /// Add account: always a fresh pairing in a fresh slot.
    /// The account already linked on this device is parked
    /// untouched and named as the way back; the connect
    /// screen then pairs the new slot from an empty store,
    /// so it shows a new QR code (or phone-code flow),
    /// never the existing account's linked state.
    pub(crate) fn add_account(&mut self, ctx: &egui::Context) {
        let fake = self.session.live_fake;
        if self.session.live_mode && self.session.live.is_some() {
            self.refresh_known_accounts();
            let previous = self.session.account_id.clone();
            let taken: Vec<String> =
                self.session.known_accounts.iter().map(|slot| slot.id.clone()).collect();
            let fresh = super::accounts::next_account_id(&taken);
            self.park_live_session();
            self.session.return_account = Some(previous);
            self.session.account_id = fresh;
        }
        self.session.demo_active = false;
        self.session.demo_resume_account = None;
        self.session.pair_mode = crate::state::PairMode::Qr;
        self.session.pair_code_shown = false;
        self.shell.screen = crate::state::Screen::Connect;
        self.start_live(ctx, fake, false);
    }

    /// Backs out of an added account's pairing and resumes
    /// the account that was parked for it.
    pub(crate) fn cancel_add_account(&mut self, ctx: &egui::Context) {
        let Some(previous) = self.session.return_account.take() else {
            return;
        };
        let fake = self.session.live_fake;
        self.park_live_session();
        self.session.account_id = previous;
        self.shell.screen = crate::state::Screen::Connect;
        self.start_live(ctx, fake, false);
        if self.session.stored_session && self.session.live.is_some() {
            self.session.restore_gate = Some(std::time::Instant::now());
        }
    }

    /// Switches the running session to another stored slot:
    /// the current account parks untouched, the chosen one
    /// resumes from its own store and archive.
    pub(crate) fn switch_account(&mut self, ctx: &egui::Context, account_id: &str) {
        // The GPUI binary's slots are never this shell's
        // to open, however the id arrived.
        if super::accounts::is_gpui_slot_id(account_id) {
            return;
        }
        if account_id == self.session.account_id && self.session.live.is_some() {
            self.shell.screen = crate::state::Screen::Chats;
            return;
        }
        let fake = self.session.live_fake;
        self.park_live_session();
        self.session.return_account = None;
        self.session.demo_active = false;
        self.session.demo_resume_account = None;
        self.session.account_id = account_id.to_owned();
        self.shell.screen = crate::state::Screen::Connect;
        self.start_live(ctx, fake, false);
        if self.session.stored_session && self.session.live.is_some() {
            self.session.restore_gate = Some(std::time::Instant::now());
        }
    }

    /// Enters the in-app demo session from the connect
    /// screen: no pairing, the seeded demo dataset, clearly
    /// marked by the shell banner. A pairing flow in
    /// progress parks first and resumes on exit, so looking
    /// at the demo never costs the user their place.
    pub(crate) fn enter_demo_session(&mut self) {
        if self.session.live.is_some() {
            self.session.demo_resume_account = Some(self.session.account_id.clone());
            self.park_live_session();
        }
        let (chats, conversation) = crate::state::demo_seed_chats();
        self.chatlist.chats = chats;
        self.conversation.conversation = conversation;
        self.session.live_mode = false;
        self.session.demo_active = true;
        self.shell.screen = crate::state::Screen::Chats;
        self.select_chat_now(1);
    }

    /// Leaves the demo session back to the connection
    /// screen, restarting the pairing flow it interrupted
    /// (a fresh QR code for that slot) when there was one.
    pub(crate) fn exit_demo_session(&mut self, ctx: &egui::Context) {
        self.session.demo_active = false;
        self.chatlist.chats = Vec::new();
        self.conversation.conversation = Vec::new();
        self.shell.screen = crate::state::Screen::Connect;
        if let Some(account_id) = self.session.demo_resume_account.take() {
            self.session.account_id = account_id;
            let fake = self.session.live_fake;
            self.start_live(ctx, fake, false);
            // A stored session resumes behind the same
            // restore gate account switching uses, so
            // leaving the demo never flashes a pairing QR
            // for an account that is already linked.
            if self.session.stored_session && self.session.live.is_some() {
                self.session.restore_gate = Some(std::time::Instant::now());
            }
        }
    }
}

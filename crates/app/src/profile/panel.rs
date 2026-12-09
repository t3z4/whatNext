//! The profile dock itself: `App::draw_profile_dock` composes the
//! building blocks from `super::dock` into the per-kind info
//! surface, and the App methods under it apply the actions the
//! dock gathers (group edits, participant ops, block toggles).

mod dock_group;
mod dock_intents;
mod dock_parts;

use dock_intents::*;
use dock_parts::*;

use super::{profile_kind, ProfileKind};
use crate::state::{App, Notice};
use core::model::{Chat, ChatKind, Community};
use eframe::egui;

/// Right-edge gutter for the profile dock body: the contents
/// sit this far in from the scroll area's right edge, so the
/// floating bar rides over the gutter instead of over the
/// body's cards and rows (owner ruling, 6 Dec 2026).
const DOCK_BODY_GUTTER: i8 = 12;

impl App {
    /// Whether a group member row names the contact whose
    /// dock this is. Member rows carry full JIDs (the backend
    /// emits them and the member resolver preserves them), so
    /// the comparison is JID to JID, never against a bare
    /// user part: device suffixes are stripped on both sides,
    /// and the session's saved contact forms bridge the
    /// phone and LID forms of the same person.
    pub(crate) fn member_row_is_contact(&self, address: &str, contact_jid: &str) -> bool {
        fn bare(jid: &str) -> String {
            match jid.split_once('@') {
                Some((user, server)) => {
                    format!("{}@{server}", user.split(':').next().unwrap_or(user))
                }
                None => jid.to_owned(),
            }
        }
        let address = bare(address);
        let contact = bare(contact_jid);
        if address == contact {
            return true;
        }
        if let Some(session) = &self.session.live {
            let canonical = |j: &str| {
                session.saved_contact_forms.get(j).map_or_else(|| j.to_owned(), Clone::clone)
            };
            if canonical(&address) == canonical(&contact) {
                return true;
            }
        }
        false
    }

    /// The phone number to prefill for a contact JID, or an
    /// empty string when the contact has no known number
    /// form: the JID itself when it is a number JID, else the
    /// saved form that resolves to or from it. An @lid JID's
    /// own digits are not a phone number and never land in
    /// the phone field.
    pub(crate) fn contact_phone_form(&self, jid: &str) -> String {
        let digits = |j: &str| j.split(['@', ':']).next().unwrap_or(j).to_owned();
        if jid.ends_with("@s.whatsapp.net") {
            return digits(jid);
        }
        if let Some(session) = &self.session.live {
            if let Some(canonical) =
                session.saved_contact_forms.get(jid).filter(|c| c.ends_with("@s.whatsapp.net"))
            {
                return digits(canonical);
            }
            if let Some((form, _)) = session
                .saved_contact_forms
                .iter()
                .find(|(form, canonical)| canonical == &jid && form.ends_with("@s.whatsapp.net"))
            {
                return digits(form);
            }
        }
        String::new()
    }

    /// The messages the profile dock's counts and gallery
    /// describe: the loaded conversation, falling back to the
    /// chat's archived messages when nothing is loaded, so a
    /// count can never contradict the conversation it
    /// describes.
    pub(crate) fn profile_count_source<'a>(
        &'a self,
        chat: &'a core::model::Chat,
    ) -> &'a [core::model::Message] {
        if self.conversation.conversation.is_empty() {
            &chat.messages
        } else {
            &self.conversation.conversation
        }
    }

    /// Resolves the chat the profile dock describes, with
    /// its kind and its community when the selected chat is
    /// a community's announcement chat, and pages the
    /// archive into the mirror: the dock's counts and
    /// gallery index the chat's whole history, so both would
    /// silently describe only the retained window
    /// otherwise. The announcement chat never joins the chat
    /// list: it lives in the detached slot, and it is
    /// resolved there only when the selected chat is a known
    /// community's announcement chat, so no other detached
    /// chat (the offered Meta AI chat uses the same slot)
    /// gains a dock it never had. None when no chat
    /// resolves: the caller closes the dock.
    fn profile_chat(&mut self) -> Option<(Chat, ProfileKind, Option<Community>)> {
        // The communities on hand, resolved once: the kind
        // classification and the detached-slot lookup below
        // both key off them.
        let communities = self.communities();
        let chat = self
            .chatlist
            .chats
            .iter()
            .find(|c| c.id == self.chatlist.selected_chat)
            .cloned()
            .or_else(|| {
                let id = self.chatlist.selected_chat;
                self.conversation
                    .detached_chat
                    .as_ref()
                    .filter(|c| {
                        c.id == id && communities.iter().any(|cm| cm.announcement_chat_id == id)
                    })
                    .cloned()
            })?;
        let kind = profile_kind(&chat, &communities);
        // The community this dock describes, when the selected
        // chat is a community's announcement chat. It is Some
        // exactly when the kind is Community, by the
        // classification above.
        let community = communities.iter().find(|c| c.announcement_chat_id == chat.id).cloned();
        // The latch makes the repeat calls here no-ops.
        if self.session.live_mode {
            self.page_chat_fully(chat.id);
        }
        Some((chat, kind, community))
    }

    /// Fetches the live member list for a group chat once
    /// per opening. The community arm shows no member list,
    /// so it fetches none: the announcement chat's members
    /// are the community's, not a list this dock renders.
    fn fetch_group_members_once(&mut self, chat: &Chat, kind: ProfileKind) {
        if chat.kind == ChatKind::Group
            && kind != ProfileKind::Community
            && self.session.live.is_some()
            && !self.panels.groups.members_requested.contains(&chat.id)
        {
            if let Some(jid) = self.live_jid(chat.id) {
                // The fetch-once mark stands only when the
                // fetch actually left.
                if self.send_backend_outcome(backend::BackendCommand::FetchGroupMembers {
                    chat_jid: jid,
                }) {
                    self.panels.groups.members_requested.insert(chat.id);
                }
            }
        }
    }

    /// The chat info surface, drawn into the docked right panel
    /// the conversation reserves for it (see `draw_conversation`,
    /// which owns the panel and its width animation). The dock
    /// header carries the info title and the close button; the
    /// body below scrolls inside the panel. While `exiting` (the
    /// close animation is playing out) the body still renders, so
    /// the panel never blanks mid-slide, but every intent it
    /// gathers is discarded, the same contract the old popup
    /// exit used.
    pub(crate) fn draw_profile_dock(&mut self, ui: &mut egui::Ui, exiting: bool) {
        let Some((chat, kind, community)) = self.profile_chat() else {
            self.panels.profile_open = false;
            return;
        };
        let egui_ctx = ui.ctx().clone();
        let mut dock = ProfileDockCtx::new(self, egui_ctx, chat, kind, community, exiting);
        draw_profile_dock_header(self, ui, &mut dock);
        profile_dock_escape(self, &mut dock);
        crate::widgets::show_scroll_area_inset_right(
            ui,
            "profile_dock_scroll",
            egui::ScrollArea::vertical(),
            DOCK_BODY_GUTTER,
            |ui| {
                draw_profile_dock_body(self, ui, &mut dock);
            },
        );
        if exiting {
            // The exit run only replays the panel; every intent
            // gathered during it is discarded.
            return;
        }
        apply_profile_dock_actions(self, &mut dock);
        apply_profile_dock_confirm(self, &mut dock);
        apply_profile_dock_close(self, &mut dock);
    }

    /// Sends the commands a dock draw queued. A catalog
    /// fetch whose dispatch fails releases its loading flag
    /// here: the flag arms during draw, and only
    /// the fetch's answer events clear it, which a dead
    /// channel can never produce. The failure lands as the
    /// catalog's failure text, so the load-more row (or a
    /// reopen) is the retry. The collections leg follows
    /// the same rule: clearing the collections
    /// loading flag is what puts the leg back
    /// in the reopen fetch plan, since fetch_plan asks for
    /// collections that never landed and are not in flight.
    /// A product image fetch that never left settles its
    /// image to Failed,
    /// releasing the Loading state the catalog
    /// paint armed for it. A contact About fetch that never
    /// left releases its fetch-once mark, so a
    /// later dock opening asks again.
    pub(crate) fn dispatch_dock_commands(&mut self, commands: Vec<backend::BackendCommand>) {
        for cmd in commands {
            if let backend::BackendCommand::FetchCatalog { chat_jid, .. } = &cmd {
                let chat_jid = chat_jid.clone();
                if !self.send_backend_outcome(cmd) {
                    if let Some(state) = self.panels.business.catalogs.get_mut(&chat_jid) {
                        state.loading = false;
                        state.failed = Some(crate::i18n::t("notice.dispatch_failed"));
                    }
                }
                continue;
            }
            if let backend::BackendCommand::FetchCollections { chat_jid } = &cmd {
                let chat_jid = chat_jid.clone();
                if !self.send_backend_outcome(cmd) {
                    if let Some(state) = self.panels.business.catalogs.get_mut(&chat_jid) {
                        state.collections_loading = false;
                        // Recorded like the catalog leg: a
                        // cleared flag alone left the view
                        // reading as loading forever, with
                        // no failure to retry from.
                        state.collections_failed =
                            Some(crate::i18n::t("notice.dispatch_failed"));
                    }
                } else {
                    // The fetch is in flight from here: the
                    // entry is created if the answer
                    // arms would be its first sight of the chat,
                    // like the failure entries.
                    let state =
                        self.panels.business.catalogs.entry(chat_jid).or_insert_with(|| {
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
                    state.collections_loading = true;
                }
                continue;
            }
            if let backend::BackendCommand::FetchProductImage { url } = &cmd {
                let url = url.clone();
                if !self.send_backend_outcome(cmd) {
                    self.panels
                        .business
                        .product_images
                        .insert(url, crate::state::ProductImageState::Failed);
                }
                continue;
            }
            let cmd = match super::identity::dispatch_contact_fetch(self, cmd) {
                Some(cmd) => cmd,
                None => continue,
            };
            self.send_backend(cmd);
        }
    }

    /// Sets one chat's disappearing-messages timer from the
    /// info dock. State, archive and the system notice update
    /// immediately in both modes through
    /// [`App::apply_disappearing_changed`]; live mode also sends
    /// the protocol command, whose DisappearingChanged echo then
    /// finds the value already in place and stays silent.
    pub(crate) fn set_disappearing_timer(&mut self, chat_id: u64, duration_secs: u32) {
        let previous = self.ephemeral_secs_of(chat_id);
        if previous == duration_secs {
            return;
        }
        // Dispatch first: the apply below writes
        // state and archive at once, while the failure event
        // that would roll it back can only answer a command
        // that left.
        if let Some(jid) = self.live_jid(chat_id) {
            if !self.send_backend_outcome(backend::BackendCommand::SetDisappearingTimer {
                chat_jid: jid,
                duration_secs,
            }) {
                return;
            }
        }
        if self.session.live.is_some() {
            self.conversation.pending_timers.entry(chat_id).or_insert(previous);
        }
        self.apply_disappearing_changed(chat_id, duration_secs);
    }

    /// Saves the edited group subject/description through the
    /// backend (live groups only). Nothing is claimed at click
    /// time: the title keeps its previous value and no notice
    /// speaks until the backend answers, GroupInfoSaved
    /// applying the new title with the saved notice and
    /// GroupInfoFailed speaking the failure. A title asserted
    /// before its outcome existed was a fake success.
    /// Saves from the description pencil editor, which opens
    /// only the description field: the command carries no
    /// subject, so a stale subject buffer can never revert a
    /// rename made elsewhere while the editor stood open.
    pub(crate) fn save_group_description(&mut self, chat_id: u64) {
        let Some(jid) = self.live_jid(chat_id) else {
            return;
        };
        let description = self.panels.group_desc_edit.trim().to_owned();
        let description = if description.is_empty() { None } else { Some(description) };
        if !self.send_backend_outcome(backend::BackendCommand::SetGroupInfo {
            chat_jid: jid,
            subject: None,
            description,
        }) {
            return;
        }
        // The pending queue settles saves in order; this save
        // carries no subject, so its slot applies none.
        let previous_title = self
            .chatlist
            .chats
            .iter()
            .find(|c| c.id == chat_id)
            .map(|c| c.title.clone())
            .unwrap_or_default();
        let entry = self
            .conversation
            .pending_group_info
            .entry(chat_id)
            .or_insert_with(|| (previous_title, std::collections::VecDeque::new()));
        entry.1.push_back(None);
    }

    pub(crate) fn save_group_info(&mut self, chat_id: u64) {
        let Some(jid) = self.live_jid(chat_id) else {
            return;
        };
        let subject = self.panels.group_subject_edit.trim().to_owned();
        let description = self.panels.group_desc_edit.trim().to_owned();
        let previous_title = self
            .chatlist
            .chats
            .iter()
            .find(|c| c.id == chat_id)
            .map(|c| c.title.clone())
            .unwrap_or_default();
        let new_subject = if subject.is_empty() { None } else { Some(subject) };
        // An empty field keeps the current description; the
        // form never clears it implicitly (data-loss guard).
        let description = if description.is_empty() { None } else { Some(description) };
        // Dispatch first: the pending snapshot
        // below is the rollback the failure event restores
        // from, and that event can only answer a command
        // that left. A snapshot filed for a save that never
        // left would poison the next save's rollback.
        if !self.send_backend_outcome(backend::BackendCommand::SetGroupInfo {
            chat_jid: jid,
            subject: new_subject.clone(),
            description,
        }) {
            return;
        }
        // A save filed while an earlier one is unsettled
        // queues behind it: the first save's
        // previous title stays the entry's rollback anchor,
        // and each save's subject waits its turn, so each
        // outcome settles the oldest queued save and applies
        // or spends only that save's subject.
        let entry = self
            .conversation
            .pending_group_info
            .entry(chat_id)
            .or_insert_with(|| (previous_title, std::collections::VecDeque::new()));
        entry.1.push_back(new_subject);
    }

    /// Sets or removes a group's profile picture through the
    /// backend (design standard section 23). `image` is the
    /// prepared square JPEG (the own-profile preparation), or
    /// None to remove. The write can outlast a breath, so a
    /// Busy notice starts it; the outcome events replace it:
    /// GroupPictureChanged refreshes the picture through the
    /// avatar pipeline, GroupPictureFailed surfaces the
    /// refusal or the transport failure in the backend's words.
    pub(crate) fn set_group_picture(&mut self, chat_id: u64, image: Option<Vec<u8>>) {
        let Some(jid) = self.live_jid(chat_id) else {
            return;
        };
        let removing = image.is_none();
        // The Busy notice arms only when the command
        // actually left: the outcome events are
        // the only thing that can replace it, and a failed
        // dispatch produces none, so arming it
        // unconditionally overwrote the dispatch error with
        // a Busy nothing could clear.
        if !self
            .send_backend_outcome(backend::BackendCommand::SetGroupPicture { chat_jid: jid, image })
        {
            return;
        }
        self.shell.notice = Some(Notice::busy(crate::i18n::t(if removing {
            "profile.group_picture_removing"
        } else {
            "profile.group_picture_updating"
        })));
    }

    /// One participant operation from the profile panel. `address`
    /// None means: take the address from the add-participant input.
    pub(crate) fn group_participant_op(
        &mut self,
        chat_id: u64,
        address: Option<String>,
        op: backend::ParticipantOp,
    ) {
        let Some(jid) = self.live_jid(chat_id) else {
            return;
        };
        let target = address.unwrap_or_else(|| self.panels.add_participant_input.trim().to_owned());
        if target.is_empty() {
            self.shell.notice =
                Some(Notice::info("Type a phone number or address first.".to_owned()));
            return;
        }
        let is_add = matches!(op, backend::ParticipantOp::Add);
        if is_add && self.panels.groups.share_history {
            // Add with history (row 64): the records come from
            // this device's archive, and the outcome arrives
            // as a GroupHistoryReported event (the refreshed
            // member list still lands through the fetch below).
            let history = self.history_records(&jid);
            if self.send_backend_outcome(backend::BackendCommand::AddGroupParticipantsWithHistory {
                chat_jid: jid.clone(),
                participants: vec![target.clone()],
                history,
            }) {
                // The refresh is outcome-gated too: the
                // awaiting flag, the cached list's removal and
                // the Busy notice settle only in the
                // GroupMembers arm, so all three arm only when
                // the refresh actually left. On a failed
                // dispatch the error send_backend_outcome set
                // stands and the cached list stays.
                if self.send_backend_outcome(backend::BackendCommand::FetchGroupMembers {
                    chat_jid: jid,
                }) {
                    self.panels.groups.participant_add_awaiting = Some((chat_id, target));
                    self.panels.groups.live_members.remove(&chat_id);
                    self.shell.notice =
                        Some(Notice::busy(crate::i18n::t("notice.updating_members")));
                }
            }
            return;
        }
        let dispatched = self.send_backend_outcome(backend::BackendCommand::GroupParticipants {
            chat_jid: jid.clone(),
            participants: vec![target.clone()],
            op,
        });
        if !dispatched {
            return;
        }
        // Refresh the member list so the panel shows the
        // result. The refresh is outcome-gated, like the
        // history leg above: the awaiting flag, the cached
        // list's removal and the Busy notice settle only in
        // the GroupMembers arm, so all three arm only when
        // the refresh actually left. On a failed dispatch
        // the error send_backend_outcome set stands and the
        // cached list stays, for every op sharing this tail.
        if !self.send_backend_outcome(backend::BackendCommand::FetchGroupMembers { chat_jid: jid })
        {
            return;
        }
        if is_add {
            // The input clears when the refreshed member list
            // lands, not now: at send time the outcome
            // is unknown, and clearing here would eat the typed
            // address of a failed add.
            self.panels.groups.participant_add_awaiting = Some((chat_id, target));
        }
        self.panels.groups.live_members.remove(&chat_id);
        self.shell.notice = Some(Notice::busy(crate::i18n::t("notice.updating_members")));
    }

    /// The shareable history records for a group, from this
    /// device's archive (row 64): plain-text messages only,
    /// the newest 100, oldest first, in the exact shapes the
    /// backend contract carries. The library applies its own
    /// eligibility rules on top; this only bounds and shapes
    /// what the archive can offer.
    fn history_records(&self, chat_jid: &str) -> Vec<backend::HistoryMessageRecord> {
        let Some(store) = self.session.live.as_ref().and_then(|session| session.store.as_ref())
        else {
            return Vec::new();
        };
        let Ok(messages) = store.messages(chat_jid) else {
            return Vec::new();
        };
        let mut records: Vec<backend::HistoryMessageRecord> = messages
            .into_iter()
            .map(|(message, _)| message)
            .filter(|message| {
                matches!(message.kind, backend::LiveMessageKind::Text)
                    && !message.body.trim().is_empty()
            })
            .map(|message| backend::HistoryMessageRecord {
                id: message.id,
                author_jid: message.sender_jid,
                from_me: message.from_me,
                timestamp: message.timestamp,
                body: message.body,
                mentions: message.mentions,
                delivery: message.delivery,
            })
            .collect();
        let excess = records.len().saturating_sub(100);
        records.drain(..excess);
        records
    }

    /// Sends the member-label editor's draft for a group
    /// (row 65): the trimmed text, empty clearing the label.
    /// The outcome event speaks and clears the pending flag;
    /// nothing is applied locally before it lands.
    pub(crate) fn set_own_member_label(&mut self, chat_id: u64) {
        let Some(jid) = self.live_jid(chat_id) else {
            return;
        };
        let label = self.panels.groups.member_label_draft.trim().to_owned();
        // The pending flag arms only when the command
        // actually left: it clears only in the
        // outcome events, and the editor's Save stays
        // disabled while it stands.
        if self.send_backend_outcome(backend::BackendCommand::SetOwnMemberLabel {
            chat_jid: jid,
            label,
        }) {
            self.panels.groups.member_label_pending = Some(chat_id);
        }
    }

    /// Leaves a live group and archives the local row. The
    /// archive is optimistic: a LeaveGroupFailed restores the
    /// row's previous archived flag, since a failed leave means
    /// the account is still a member.
    pub(crate) fn leave_group(&mut self, chat_id: u64) {
        if let Some(jid) = self.live_jid(chat_id) {
            // Dispatch first: the archive flip
            // below persists, while the failure event that
            // would roll it back can only answer a command
            // that left.
            if !self.send_backend_outcome(backend::BackendCommand::LeaveGroup { chat_jid: jid }) {
                return;
            }
            let previous =
                self.chatlist.chats.iter().find(|c| c.id == chat_id).is_some_and(|c| c.archived);
            self.conversation.pending_leave.entry(chat_id).or_insert(previous);
        }
        // Archive locally WITHOUT routing through apply_chat_action:
        // its three-way diff also fired Unpin/Unmute (and a backend
        // Archive) for a group the user simply left (logic review
        // F19). Local state + archive write only.
        let mut flipped = false;
        if let Some(c) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
            flipped = !c.archived;
            c.archived = true;
        }
        // The archived flag is a filter input, so an archive
        // that actually flips it is a roster change: without
        // the bump the visible-chats memo would keep serving
        // the left group under the unarchived filters
        // (mirroring the LeaveGroupFailed rollback).
        if flipped {
            if let Some(session) = &mut self.session.live {
                session.note_roster_change();
            }
        }
        let snapshot = self.session.live.as_ref().and_then(|session| {
            let jid = session.jids.get(&chat_id)?.clone();
            let ts = session.times.get(&chat_id).copied().unwrap_or(0);
            let chat = self.chatlist.chats.iter().find(|c| c.id == chat_id)?.clone();
            Some((chat, jid, ts))
        });
        if let Some((chat, jid, ts)) = snapshot {
            // The parentage-preserving conversion: the
            // plain one strips community
            // parentage on this write path too.
            let row = self.chat_row_to_live(&chat, &jid, ts);
            if let Some(session) = &self.session.live {
                if let Some(store) = &session.store {
                    let _ = store.upsert_chat(&row);
                }
            }
        }
    }

    /// Reports a DM contact from the info dock's Report row.
    /// The report flow is the message menu's own: a
    /// confirmation modal naming the contact, then the
    /// ReportSpam command over a real message. The dock names
    /// no message, so the chat's latest incoming message with
    /// an archived protocol identity carries the report (the
    /// report sends the message with it, as the modal's text
    /// says). A chat with nothing reportable answers with the
    /// honest refusal instead of opening a modal that could
    /// only fail; until this routing existed, the dock's
    /// Report row blocked the contact, which its label never
    /// said.
    pub(crate) fn report_chat(&mut self, chat_id: u64) {
        if self.session.live.is_none() {
            self.shell.notice =
                Some(Notice::error(crate::i18n::t("notice.report_needs_connection")));
            return;
        }
        let candidate = self
            .session
            .live
            .as_ref()
            .and_then(|s| s.messages.get(&chat_id))
            .and_then(|msgs| msgs.iter().rev().find(|(_, m)| m.sender.is_some()).map(|(_, m)| m.id))
            .filter(|id| self.session.protocol_ids.contains_key(id));
        let Some(msg_id) = candidate else {
            self.shell.notice = Some(Notice::error(crate::i18n::t("notice.report_unavailable")));
            return;
        };
        let name = self
            .chatlist
            .chats
            .iter()
            .find(|c| c.id == chat_id)
            .map(|c| c.title.clone())
            .unwrap_or_else(|| "this contact".to_owned());
        self.shell.ui_confirm = Some(crate::state::UiConfirm::ReportSpam { chat_id, msg_id, name });
    }

    /// Blocks/unblocks a DM contact: local state plus the backend
    /// command in live mode. The set flips at once and the flip
    /// is the feedback (the panel and the chat's blocked bar show
    /// the new state); in live mode a BlockFailed restores the
    /// set and speaks as an error, so no success toast is needed
    /// in either mode: a "Contact blocked." spoken at click
    /// time was a claim the server had not yet agreed to.
    pub(crate) fn toggle_block_contact(&mut self, chat_id: u64) {
        let was_blocked = self.session.blocked_chats.contains(&chat_id);
        let now_blocked = !was_blocked;
        if let Some(jid) = self.live_jid(chat_id) {
            // Dispatch first: the set flip below
            // is persisted at once, while the failure event
            // that would roll it back can only answer a
            // command that left.
            if !self.send_backend_outcome(backend::BackendCommand::BlockContact {
                chat_jid: jid,
                block: now_blocked,
            }) {
                return;
            }
            self.conversation.pending_blocks.entry(chat_id).or_insert(was_blocked);
        }
        if was_blocked {
            self.session.blocked_chats.remove(&chat_id);
        } else {
            self.session.blocked_chats.insert(chat_id);
        }
        // The set is persisted (to the encrypted archive store)
        // so the panel still shows the right
        // state after a restart, before (or without) the
        // backend's connect-time blocklist fetch.
        self.persist_blocked_chats();
    }
}

impl App {
    /// Applies the gallery clicks gathered during the dock
    /// draw (section 25): section switches, photo viewing,
    /// message location, the per-item message actions
    /// (star, forward, delete), display fetches.
    pub(crate) fn apply_gallery_actions(
        &mut self,
        gallery_actions: super::gallery::GalleryActions,
    ) {
        if gallery_actions.back {
            self.panels.gallery_section = None;
        }
        if let Some(section) = gallery_actions.section {
            self.panels.gallery_section = Some(section);
        }
        if let Some(id) = gallery_actions.view_photo {
            self.media.viewing_photo = Some(id);
        }
        if let Some(id) = gallery_actions.locate {
            self.conversation.scroll_to_message = Some(id);
            self.conversation.highlight_message = Some(id);
            self.conversation.highlight_started = None;
        }
        if let Some(id) = gallery_actions.download {
            self.download_media(id);
        }
        if let Some(id) = gallery_actions.star {
            self.toggle_star_message(id);
        }
        if let Some(id) = gallery_actions.forward {
            self.open_forward_picker(id);
        }
        if let Some(id) = gallery_actions.delete {
            // The same delete forms the bubble menu offers:
            // everyone for mine (or a group admin on another
            // member's message), for-me outside channels.
            // The pick dialog is the confirmation step, and
            // apply_delete_pick rechecks eligibility.
            let chat_id = self.chatlist.selected_chat;
            let in_channel = self
                .chatlist
                .chats
                .iter()
                .find(|c| c.id == chat_id)
                .is_some_and(|c| c.kind == ChatKind::Channel);
            let mine = self
                .conversation
                .conversation
                .iter()
                .find(|m| m.id == id)
                .is_some_and(|m| m.sender.is_none());
            let admin_can_delete = !mine
                && self.live_jid(chat_id).is_some_and(|j| j.ends_with("@g.us"))
                && self.panels.groups.own_admin.get(&chat_id) == Some(&true);
            let everyone = mine || admin_can_delete;
            let for_me = !in_channel;
            if everyone || for_me {
                self.open_delete_forms(id, everyone, for_me);
            }
        }
        for id in gallery_actions.fetch_photos {
            self.ensure_photo_fetch(id);
        }
        for id in gallery_actions.fetch_stickers {
            self.ensure_sticker_fetch(id);
        }
    }
}

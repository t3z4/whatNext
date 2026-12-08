//! Rich-message UI: the per-message action implementations
//! (react, edit, delete, forward, star, pin) and the shared
//! popup helpers live here; the pickers are in
//! `pickers`, the menus and dialogs in `menus`, and polls in
//! `poll`. Everything here drives real state; demo and live
//! share the same code paths wherever the backend supports them.

mod channel_confirm;
mod contact_confirm;
mod cross_chat;
pub(crate) mod emoji;
mod event;
pub(crate) mod group_create;
pub(crate) mod group_join;
mod interactive;
mod menus;
mod pickers;
mod poll;
mod sticker_manage;
mod sticker_pack;

use backend::BackendCommand;
use core::model::{Message, MessageKind};
use eframe::egui::{self, Align2, CornerRadius, Margin, RichText, Vec2};

use crate::state::{App, ConfirmFocusGuard, Notice, UiConfirm};
use crate::theme::{rgb, SP_1, SP_1_5, SP_2, SP_2_5, SP_6};

/// The six quick reactions offered by the picker (WhatsApp's set).
pub(crate) const QUICK_REACTIONS: [&str; 6] = ["👍", "❤️", "😂", "😮", "😢", "🙏"];

/// Runs a picker tile add with per-state fills: a resting
/// panel-alt fill, one hover step and one pressed step, the
/// same derivation the shared chip uses. The stock tile
/// buttons otherwise gave no pointer feedback at all.
///
/// The fills are set on the caller's own Ui and restored
/// afterwards, never in a child scope: a scope is a child
/// Ui, and a wrapping row's placer cannot know a child
/// Ui's size before placing it, so its wrap check never
/// fires for one. Through a scope every tile landed on a
/// single row, the row's minimum width grew to the whole
/// unwrapped line, and the picker panel (whose scroll
/// area follows its content) stretched to fit it, clean
/// across the window on a long sticker row. Setting the
/// fills on the row's own Ui for the duration of the add
/// keeps each tile a direct, pre-sized child of the row,
/// so wrapping works and the panel keeps its bounds.
fn tile_add<R>(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let saved = ui.visuals().widgets.clone();
    {
        let v = ui.visuals_mut();
        v.widgets.inactive.bg_fill = rgb(t.bg_panel_alt);
        v.widgets.inactive.corner_radius = CornerRadius::same(8);
        v.widgets.hovered.bg_fill = rgb(core::theme::hover_step(t.bg_panel_alt));
        v.widgets.hovered.corner_radius = CornerRadius::same(8);
        v.widgets.active.bg_fill = rgb(core::theme::pressed_step(t.bg_panel_alt));
        v.widgets.active.corner_radius = CornerRadius::same(8);
    }
    let out = add(ui);
    ui.visuals_mut().widgets = saved;
    out
}

/// Shows a popup frame and paints its glass specular edge once the
/// frame's rect is known. A free function, not a method, so the
/// caller can pass `self.popup_frame()` (whose borrow of self ends
/// as soon as the frame is built) alongside a closure that borrows
/// self mutably.
fn show_popup<R>(
    frame: egui::Frame,
    _t: core::theme::Tokens,
    ui: &mut egui::Ui,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let inner = frame.show(ui, add);
    inner.inner
}

impl App {
    /// Opens the reaction picker for a message, anchored to
    /// the bubble rect the stream last painted for it (the
    /// same anchor the context menu hangs from). A message
    /// with no painted rect yet opens unanchored and the
    /// picker falls back to the content centre for that
    /// frame, the context menu's own fallback.
    pub(crate) fn open_reaction_picker(&mut self, ctx: &egui::Context, msg_id: u64) {
        let anchor = ctx
            .data(|d| d.get_temp::<(u64, egui::Rect)>(egui::Id::unique("bubble_menu_anchor")))
            .filter(|(id, _)| *id == msg_id)
            .map(|(_, rect)| rect);
        self.conversation.reaction_picker_anchor = anchor;
        self.conversation.reaction_picker_expanded = false;
        self.conversation.reaction_picker_id = Some(msg_id);
    }

    /// Closes the reaction picker and drops its anchoring
    /// state, so a later open never inherits a stale bubble
    /// rect or the expanded grid.
    pub(crate) fn close_reaction_picker(&mut self) {
        self.conversation.reaction_picker_id = None;
        self.conversation.reaction_picker_anchor = None;
        self.conversation.reaction_picker_expanded = false;
    }

    /// Toggles my reaction on a message (demo + live).
    pub(crate) fn apply_reaction(&mut self, msg_id: u64, emoji: &str) {
        let current = self.conversation.my_reactions.get(&msg_id).cloned();
        // The message's counts before the optimistic write: a
        // channel update whose server ID is not loaded yet
        // cannot be reacted to, and its rollback restores
        // exactly this.
        let previous_reactions = self
            .conversation
            .conversation
            .iter()
            .find(|m| m.id == msg_id)
            .map(|m| m.reactions.clone());
        let mut new_reactions: Option<Vec<(String, u32)>> = None;
        let mut new_mine: Option<String> = None;
        if let Some(msg) = self.conversation.conversation.iter().find(|m| m.id == msg_id) {
            let (reactions, mine) =
                core::rich::apply_my_reaction(&msg.reactions, current.as_deref(), emoji);
            new_reactions = Some(reactions);
            new_mine = mine;
        }
        // The optimistic write itself lands at the end of
        // this function: in live mode the dispatch
        // goes first, because the failure event that would
        // roll the write back can only answer a command that
        // left.
        if self.session.live_mode {
            let chat_id = self.chatlist.selected_chat;
            let from_me = self
                .conversation
                .conversation
                .iter()
                .find(|m| m.id == msg_id)
                .is_some_and(|m| m.sender.is_none());
            if let Some(jid) =
                self.session.live.as_ref().and_then(|s| s.jids.get(&chat_id).cloned())
            {
                if jid.ends_with("@newsletter") {
                    // Channel reactions key on the update's
                    // server ID, not the protocol ID, and
                    // settle through their own event pair. The
                    // counts are aggregates with no actor list
                    // behind them, so the computed counts are
                    // mirrored verbatim and their snapshot kept
                    // for the rollback, never re-derived from
                    // the actor map. Without a
                    // server ID the update's page is fetched
                    // and the user asked to tap again, never a
                    // silent no-op.
                    let server_id = self.session.live.as_ref().and_then(|s| {
                        s.server_ids
                            .iter()
                            .find(|((cid, _), mid)| *cid == chat_id && **mid == msg_id)
                            .map(|((_, sid), _)| *sid)
                    });
                    match server_id {
                        Some(server_id) => {
                            if !self.send_backend_outcome(BackendCommand::ReactToChannelUpdate {
                                jid,
                                server_id,
                                emoji: new_mine.clone().unwrap_or_default(),
                            }) {
                                self.close_reaction_picker();
                                return;
                            }
                            self.conversation
                                .pending_reactions
                                .entry(msg_id)
                                .or_insert_with(|| current.clone());
                            if let (Some(prev), Some(new)) = (&previous_reactions, &new_reactions) {
                                self.conversation
                                    .pending_channel_reactions
                                    .entry(msg_id)
                                    .or_insert_with(|| prev.clone());
                                self.set_message_reactions(chat_id, msg_id, new.clone());
                            }
                            // The channel path returns from
                            // here, so the optimistic write
                            // lands inline.
                            if let Some(msg) =
                                self.conversation.conversation.iter_mut().find(|m| m.id == msg_id)
                            {
                                if let Some(r) = &new_reactions {
                                    msg.reactions = r.clone();
                                }
                            }
                            match &new_mine {
                                Some(e) => {
                                    self.conversation.my_reactions.insert(msg_id, e.clone());
                                }
                                None => {
                                    self.conversation.my_reactions.remove(&msg_id);
                                }
                            }
                        }
                        None => {
                            // Nothing was sent and nothing
                            // was applied, so the bubble never
                            // shows a reaction the server does
                            // not have.
                            self.fetch_channel_page(&jid, None);
                            self.shell.notice = Some(Notice::info(
                                "Loading this channel's updates. Try the reaction again in a moment."
                                    .to_owned(),
                            ));
                        }
                    }
                    self.close_reaction_picker();
                    return;
                }
            }
            if let (Some(jid), Some(proto)) = (
                self.session.live.as_ref().and_then(|s| s.jids.get(&chat_id).cloned()),
                self.session.protocol_ids.get(&msg_id).cloned(),
            ) {
                // A group reaction must name the message's
                // author: the library builds the target key's
                // participant from it and refuses a group target
                // authored by someone else without one. The
                // author is the JID recorded for the message
                // when it arrived (or seeded from the archive).
                // My own messages need none (the library resolves
                // my group identity itself), and neither do direct
                // chats, whose keys carry no participant.
                let sender_jid = if !from_me && jid.ends_with("@g.us") {
                    self.session.sender_jids.get(&msg_id).cloned()
                } else {
                    None
                };
                if !self.send_backend_outcome(BackendCommand::React {
                    chat_jid: jid,
                    message_id: proto,
                    sender_jid,
                    from_me,
                    emoji: new_mine.clone().unwrap_or_default(),
                }) {
                    self.close_reaction_picker();
                    return;
                }
                // Remember what my reaction was before this
                // change until the backend settles it: the echo
                // confirms, a ReactionFailed restores this value.
                // An unsettled earlier change keeps its older
                // snapshot.
                self.conversation
                    .pending_reactions
                    .entry(msg_id)
                    .or_insert_with(|| current.clone());
                // The optimistic write goes through the actor
                // map, the same representation the server's echo
                // reconciles into, so the two cannot drift apart
                // or count me twice.
                self.apply_my_reaction_to_actors(chat_id, msg_id, new_mine.as_deref());
            }
        }
        if let Some(msg) = self.conversation.conversation.iter_mut().find(|m| m.id == msg_id) {
            if let Some(r) = &new_reactions {
                msg.reactions = r.clone();
            }
        }
        match &new_mine {
            Some(e) => {
                self.conversation.my_reactions.insert(msg_id, e.clone());
            }
            None => {
                self.conversation.my_reactions.remove(&msg_id);
            }
        }
        if !self.session.live_mode {
            let chat_id = self.chatlist.selected_chat;
            if let Some(chat) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
                if let Some(msg) = chat.messages.iter_mut().find(|m| m.id == msg_id) {
                    if let Some(r) = &new_reactions {
                        msg.reactions = r.clone();
                    }
                }
            }
        }
        self.close_reaction_picker();
    }

    /// Starts editing one of my own text messages. An echo whose send has not settled (still
    /// Sending, or Failed) cannot be edited: the message does not exist on the server yet (or
    /// never landed), and the edit command is not routed through the chat's send queue, so it
    /// would race the queued original or name a nonexistent message, leaving the local apply
    /// with nothing honest behind it. The context menu hides Edit for the same states; this is
    /// the backstop behind that gate. A settled message never returns to these states, so an
    /// edit armed here can never rot underneath the composer.
    pub(crate) fn start_edit(&mut self, msg_id: u64) {
        if let Some(msg) = self.conversation.conversation.iter().find(|m| m.id == msg_id) {
            if matches!(
                msg.delivery,
                Some(core::model::Delivery::Sending | core::model::Delivery::Failed)
            ) {
                return;
            }
            self.conversation.composer.draft = msg.body.clone();
            self.conversation.composer.editing_id = Some(msg_id);
            // The edit target replaces any armed reply or comment target: the three composer
            // targets are mutually exclusive, and the submit takes the edit first, so a target left armed here would fire on the next plain send instead.
            self.conversation.composer.reply_to = None;
            self.conversation.composer.comment_to = None;
        }
    }

    /// Applies the composer edit to the message being edited.
    pub(crate) fn apply_edit(&mut self, msg_id: u64, new_body: &str) {
        // The edit target must live in the OPEN conversation.
        // The composer takes the target from whichever chat the
        // edit started in; without this check the live branch
        // below would pair the open chat's JID with another
        // chat's protocol id and edit a message in the wrong
        // conversation. A target that is not here (its chat was
        // left, or it was revoked meanwhile) refuses silently:
        // the composer has already consumed the edit state, so
        // nothing stale survives either.
        if !self.in_open_conversation(msg_id) {
            return;
        }
        // The pre-edit state, captured before the local apply:
        // an EditMessageFailed restores it verbatim.
        let previous = self
            .conversation
            .conversation
            .iter()
            .find(|m| m.id == msg_id)
            .map(|m| (m.body.clone(), m.edited));
        if self.session.live_mode {
            let chat_id = self.chatlist.selected_chat;
            if let (Some(jid), Some(proto)) = (
                self.session.live.as_ref().and_then(|s| s.jids.get(&chat_id).cloned()),
                self.session.protocol_ids.get(&msg_id).cloned(),
            ) {
                // Dispatch first: the failure
                // event that would roll the local apply back
                // can only answer a command that left. The
                // backend edits the message for real; the
                // local update below is the immediate view
                // and the archive follows the backend's edit
                // event.
                let sent = if jid.ends_with("@newsletter") {
                    // A channel update edits through the
                    // channel contract (the wire ID keys it);
                    // its failure restores from the same
                    // pending snapshot.
                    self.send_backend_outcome(BackendCommand::EditChannelUpdate {
                        jid,
                        message_id: proto,
                        text: new_body.to_owned(),
                    })
                } else {
                    self.send_backend_outcome(BackendCommand::EditMessage {
                        chat_jid: jid,
                        message_id: proto,
                        new_body: new_body.to_owned(),
                    })
                };
                if !sent {
                    return;
                }
                if let Some(previous) = previous {
                    self.conversation.pending_edits.entry(msg_id).or_insert(previous);
                }
            }
        }
        for msg in &mut self.conversation.conversation {
            if msg.id == msg_id {
                msg.body = new_body.to_owned();
                msg.edited = true;
            }
        }
        if !self.session.live_mode {
            let chat_id = self.chatlist.selected_chat;
            if let Some(chat) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
                for msg in &mut chat.messages {
                    if msg.id == msg_id {
                        msg.body = new_body.to_owned();
                        msg.edited = true;
                    }
                }
            }
        }
    }

    /// Deletes one of my messages for everyone (local state +
    /// backend command; the backend's library limitation is
    /// surfaced as an event, not hidden).
    pub(crate) fn delete_for_everyone(&mut self, msg_id: u64) {
        // The message's author, for the revoke target: the
        // backend branches on it (my own message revokes as the
        // sender; another member's group message revokes as an
        // admin delete, design standard section 24). The menu
        // only offers the action where the role allows it; the
        // plumbing here just names the author honestly, the
        // same rule star and pin follow.
        let msg = self.conversation.conversation.iter().find(|m| m.id == msg_id).cloned();
        // Dispatch first: the tombstone below is
        // durable local state, while the failure event that
        // would roll it back can only answer a command that
        // left. A target with no protocol id keeps the
        // local-only apply.
        if self.session.live_mode {
            let chat_id = self.chatlist.selected_chat;
            if let (Some(jid), Some(proto)) = (
                self.session.live.as_ref().and_then(|s| s.jids.get(&chat_id).cloned()),
                self.session.protocol_ids.get(&msg_id).cloned(),
            ) {
                let from_me = msg.as_ref().is_some_and(|m| m.sender.is_none());
                let sender_jid = if !from_me && jid.ends_with("@g.us") {
                    self.session.sender_jids.get(&msg_id).cloned()
                } else {
                    None
                };
                let sent = if jid.ends_with("@newsletter") {
                    // A channel update revokes through the
                    // channel contract; its failure restores
                    // from the same pending snapshot.
                    self.send_backend_outcome(BackendCommand::RevokeChannelUpdate {
                        jid,
                        message_id: proto,
                    })
                } else {
                    self.send_backend_outcome(BackendCommand::RevokeMessage {
                        chat_jid: jid,
                        message_id: proto,
                        sender_jid,
                        from_me,
                    })
                };
                if !sent {
                    return;
                }
                // The pre-revoke deleted flag (the clone above
                // predates the local apply): a
                // RevokeMessageFailed restores it.
                self.conversation
                    .pending_revokes
                    .entry(msg_id)
                    .or_insert(msg.as_ref().is_some_and(|m| m.deleted));
            }
        }
        for msg in &mut self.conversation.conversation {
            if msg.id == msg_id {
                msg.deleted = true;
            }
        }
        if !self.session.live_mode {
            let chat_id = self.chatlist.selected_chat;
            if let Some(chat) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
                for msg in &mut chat.messages {
                    if msg.id == msg_id {
                        msg.deleted = true;
                    }
                }
            }
        }
    }

    /// Deletes a message for me only (design standard section
    /// 24): it leaves this account's chats on every device and
    /// stays untouched for everyone else. The local apply runs
    /// through the same adoption an inbound delete-for-me
    /// takes; the command follows. In demo mode the removal is
    /// local only, like the demo's other message actions.
    pub(crate) fn delete_for_me(&mut self, msg_id: u64) {
        let chat_id = self.chatlist.selected_chat;
        let msg = self.conversation.conversation.iter().find(|m| m.id == msg_id).cloned();
        if !self.session.live_mode {
            // Demo mode: the removal is local only, out of the
            // rendered conversation and the stored copy alike.
            self.conversation.conversation.retain(|m| m.id != msg_id);
            if let Some(chat) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
                chat.messages.retain(|m| m.id != msg_id);
            }
            if let Some(detached) =
                self.conversation.detached_chat.as_mut().filter(|c| c.id == chat_id)
            {
                detached.messages.retain(|m| m.id != msg_id);
            }
            return;
        }
        // The command's plumbing is captured BEFORE the local
        // apply: the adoption removes the archive row and forgets
        // the message's helper entries (protocol id, author), so
        // reading them afterwards would find nothing and the
        // command would never be sent.
        let plumbing =
            self.session.live.as_ref().and_then(|s| s.jids.get(&chat_id).cloned()).and_then(
                |jid| {
                    let proto = self.session.protocol_ids.get(&msg_id).cloned()?;
                    let from_me = msg.as_ref().is_some_and(|m| m.sender.is_none());
                    let sender_jid = if !from_me && jid.ends_with("@g.us") {
                        self.session.sender_jids.get(&msg_id).cloned()
                    } else {
                        None
                    };
                    // The message's archive row, read once for both
                    // of its uses: the wire timestamp the facade
                    // stamps the app-state patch with, and the
                    // rollback snapshot a DeleteForMeFailed restores
                    // (the local apply below deletes this very row,
                    // so it must be captured first).
                    let archived = self.session.live.as_ref().and_then(|s| {
                        let store = s.store.as_ref()?;
                        let rows = store.messages(&jid).ok()?;
                        rows.iter().find(|(m, _)| m.id == proto).map(|(m, f)| (m.clone(), *f))
                    });
                    let message_timestamp = archived.as_ref().map(|(m, _)| m.timestamp);
                    Some((jid, proto, sender_jid, from_me, message_timestamp, archived))
                },
            );
        if let Some((jid, proto, sender_jid, from_me, message_timestamp, archived)) = plumbing {
            // Dispatch first: the local apply
            // deletes the archive row itself, while the
            // failure event that would roll it back can only
            // answer a command that left.
            if !self.send_backend_outcome(BackendCommand::DeleteMessageForMe {
                chat_jid: jid.clone(),
                message_id: proto.clone(),
                sender_jid,
                from_me,
                delete_media: true,
                message_timestamp,
            }) {
                return;
            }
            if let Some((row, flags)) = archived {
                self.conversation
                    .pending_delete_for_me
                    .entry(msg_id)
                    .or_insert((chat_id, row, flags));
            }
            self.apply_message_deleted_for_me(chat_id, &jid, msg_id, &proto);
        }
    }

    /// Keeps (or stops keeping) a disappearing message in the
    /// chat (design standard section 24), following the star
    /// toggle's shape: optimistic apply, a pending snapshot a
    /// KeepFailed restores, flag write-through, demo mirror.
    #[allow(dead_code)]
    pub(crate) fn toggle_keep_message(&mut self, msg_id: u64) {
        let Some(pos) = self.conversation.conversation.iter().position(|m| m.id == msg_id) else {
            return;
        };
        let msg = self.conversation.conversation[pos].clone();
        let on = !msg.kept;
        // Dispatch first, the star toggle's
        // discipline: the flips, the ephemeral index move
        // and the flag write-through apply only once the
        // command has left.
        if self.session.live.is_some() {
            if let (Some(jid), Some(pid)) = (
                self.live_jid(self.chatlist.selected_chat),
                self.session.protocol_ids.get(&msg_id).cloned(),
            ) {
                let from_me = msg.sender.is_none();
                let sender_jid = if !from_me && jid.ends_with("@g.us") {
                    self.session.sender_jids.get(&msg_id).cloned()
                } else {
                    None
                };
                if !self.send_backend_outcome(backend::BackendCommand::KeepMessage {
                    chat_jid: jid,
                    message_id: pid,
                    sender_jid,
                    from_me,
                    keep: on,
                }) {
                    return;
                }
                self.conversation.pending_keeps.entry(msg_id).or_insert(msg.kept);
            }
        }
        self.conversation.conversation[pos].kept = on;
        if !self.session.live_mode {
            let chat_id = self.chatlist.selected_chat;
            if let Some(chat) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
                if let Some(m) = chat.messages.iter_mut().find(|m| m.id == msg_id) {
                    m.kept = on;
                }
            }
        }
        if let Some(msgs) = self
            .session
            .live
            .as_mut()
            .and_then(|s| s.messages.get_mut(&self.chatlist.selected_chat))
        {
            for (_, m) in msgs.iter_mut() {
                if m.id == msg_id {
                    m.kept = on;
                }
            }
        }
        // The ephemeral index follows the keep, the
        // same discipline as the server-reported keep change.
        if let Some(session) = &mut self.session.live {
            if on {
                session.drop_ephemeral_entry(self.chatlist.selected_chat, msg_id, msg.expires_at);
            } else {
                session.seed_ephemeral(self.chatlist.selected_chat, msg_id, msg.expires_at);
            }
        }
        if self.session.live.is_some() {
            self.set_live_flag(self.chatlist.selected_chat, msg_id, store::FLAG_KEPT, on);
        }
    }

    /// Sends the spam report the confirmation modal approved
    /// (design standard section 24). The report names the
    /// message by its archived timestamp; a message the archive
    /// cannot timestamp is refused with an honest notice rather
    /// than reported with an invented one. The outcome arrives
    /// as SpamReported or SpamReportFailed.
    pub(crate) fn report_spam(&mut self, chat_id: u64, msg_id: u64) {
        let Some(jid) = self.live_jid(chat_id) else {
            self.shell.notice =
                Some(Notice::error(crate::i18n::t("notice.report_needs_connection")));
            return;
        };
        let Some(pid) = self.session.protocol_ids.get(&msg_id).cloned() else {
            // The same honest refusal as the un-timestampable
            // case below: a report that cannot name its message
            // is an error the user hears about, never a silent
            // no-op behind a confirmed modal.
            self.shell.notice = Some(Notice::error(crate::i18n::t("notice.report_unavailable")));
            return;
        };
        let timestamp = self.session.live.as_ref().and_then(|s| {
            let store = s.store.as_ref()?;
            let rows = store.messages(&jid).ok()?;
            rows.iter().find(|(m, _)| m.id == pid).map(|(m, _)| m.timestamp)
        });
        let Some(message_timestamp) = timestamp else {
            self.shell.notice = Some(Notice::error(crate::i18n::t("notice.report_unavailable")));
            return;
        };
        let sender_jid = if jid.ends_with("@g.us") {
            self.session.sender_jids.get(&msg_id).cloned()
        } else {
            None
        };
        self.send_backend(backend::BackendCommand::ReportSpam {
            chat_jid: jid,
            message_id: pid,
            sender_jid,
            message_timestamp,
        });
    }

    /// Sends the report-to-admins the confirmation modal
    /// approved (row 65). The report names the message by its
    /// protocol identity; a message this device cannot name
    /// is refused with an honest notice, exactly like the
    /// spam report. The outcome arrives as
    /// MessageReportedToAdmins or ReportToAdminsFailed.
    pub(crate) fn report_to_admins(&mut self, chat_id: u64, msg_id: u64) {
        let Some(jid) = self.live_jid(chat_id) else {
            self.shell.notice =
                Some(Notice::error(crate::i18n::t("notice.report_needs_connection")));
            return;
        };
        let Some(pid) = self.session.protocol_ids.get(&msg_id).cloned() else {
            self.shell.notice = Some(Notice::error(crate::i18n::t("notice.report_unavailable")));
            return;
        };
        self.send_backend(backend::BackendCommand::ReportMessageToAdmins {
            chat_jid: jid,
            message_id: pid,
        });
    }

    /// The under-bubble strip: the flag lines (pinned, kept)
    /// and the small flag chip (retained after delete).
    /// Rendered by the conversation under each
    /// bubble; returns nothing but draws into `ui`. Starred state
    /// is deliberately not a strip line: it lives in the bubble's
    /// own meta row (the small star beside the time) and in the
    /// message menu, so a permanent pill under every starred
    /// message would read as a debug annotation, not product UI.
    /// The forwarded label is not a strip line either: it lives
    /// inside the bubble's head, where the native client puts
    /// it (see `bubble::forwarded_label`).
    pub(crate) fn draw_message_strip(&self, ui: &mut egui::Ui, msg: &Message) {
        let t = self.shell.tokens;
        let mine = msg.sender.is_none();
        // Flag chips carry an icon-font glyph beside the word,
        // never an emoji: the strip is permanent chrome, and
        // chrome speaks the one icon language.
        let mut texts: Vec<(crate::icons::Icon, &'static str)> = Vec::new();
        if msg.pinned {
            texts.push((crate::icons::Icon::Pin, "Pinned"));
        }
        if msg.kept {
            texts.push((crate::icons::Icon::Bookmark, "Kept"));
        }
        if texts.is_empty() {
            return;
        }
        ui.with_layout(
            if mine {
                egui::Layout::right_to_left(egui::Align::Min)
            } else {
                egui::Layout::left_to_right(egui::Align::Min)
            },
            |ui| {
                ui.vertical(|ui| {
                    for (icon, text) in texts {
                        egui::Frame::new()
                            .fill(rgb(t.bg_panel_alt))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (rect, _) = ui.allocate_exact_size(
                                        egui::Vec2::splat(crate::icons::SIZE_BADGE),
                                        egui::Sense::hover(),
                                    );
                                    crate::icons::draw(
                                        ui.painter(),
                                        icon,
                                        rect.center(),
                                        crate::icons::SIZE_BADGE,
                                        rgb(t.text_secondary),
                                        rgb(t.bg_panel_alt),
                                    );
                                    ui.label(
                                        RichText::new(text).size(12.0).color(rgb(t.text_secondary)),
                                    );
                                });
                            });
                    }
                });
            },
        );
    }

    /// All conversation popups: context menu, reaction picker,
    /// message info, poll builder, rich menu, picker shell, and
    /// the quote chip. (Group creation is not here: it is a
    /// pair of pages inside the new-chat panel, so it renders
    /// with no conversation open too.)
    pub(crate) fn draw_conversation_popups(&mut self, ctx: &egui::Context) {
        self.draw_join_group_dialog(ctx);
        self.draw_context_menu(ctx);
        self.draw_failed_menu(ctx);
        self.draw_menu_choice(ctx);
        self.draw_forward_picker(ctx);
        self.draw_reaction_picker(ctx);
        self.draw_message_info(ctx);
        self.draw_sticker_pack_view(ctx);
        self.draw_rich_menu(ctx);
        self.draw_camera_capture(ctx);
        self.draw_poll_builder(ctx);
        self.draw_event_builder(ctx);
        self.draw_location_dialog(ctx);
        self.draw_contact_picker(ctx);
        self.draw_picker(ctx);
    }

    /// The attach-menu location form: place name plus editable
    /// coordinates, on the shared dialog shell (tinted scrim,
    /// dialog frame, dialog title and action row) like every
    /// centered dialog.
    fn draw_location_dialog(&mut self, ctx: &egui::Context) {
        let open = self.conversation.composer.location_draft.is_some();
        let Some(p) = crate::anim::popup_phase(ctx, "location_dialog", open) else {
            return;
        };
        let t = self.shell.tokens;
        if open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.conversation.composer.location_draft = None;
        }
        if crate::widgets::dialog_backdrop(ctx, "location_dialog", t, p) && open {
            self.conversation.composer.location_draft = None;
        }
        let mut cancel = false;
        let mut send = false;
        egui::Area::new(egui::Id::unique("location_dialog"))
            .pivot(Align2::CENTER_CENTER)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                if p < 0.999 {
                    ui.set_opacity(p);
                }
                show_popup(self.dialog_frame(), t, ui, |ui| {
                    ui.set_width(crate::widgets::dialog_content_width(ctx));
                    let Some(draft) = self.conversation.composer.location_draft.as_mut() else {
                        return;
                    };
                    crate::widgets::dialog_title(ui, &crate::i18n::t("attach.location"));
                    ui.add_space(SP_2);
                    ui.label(
                        RichText::new(crate::i18n::t("attach.location_name"))
                            .font(crate::theme::medium(12.0)),
                    );
                    crate::widgets::text_field(
                        ui,
                        t,
                        &mut draft.name,
                        &crate::i18n::t("attach.location_name_hint"),
                        ui.available_width(),
                    );
                    ui.add_space(SP_1);
                    ui.horizontal(|ui| {
                        let half = (ui.available_width() - 12.0) / 2.0;
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(crate::i18n::t("attach.lat"))
                                    .font(crate::theme::medium(12.0)),
                            );
                            crate::widgets::text_field(ui, t, &mut draft.latitude, "-6.2", half);
                        });
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(crate::i18n::t("attach.lon"))
                                    .font(crate::theme::medium(12.0)),
                            );
                            crate::widgets::text_field(ui, t, &mut draft.longitude, "106.8", half);
                        });
                    });
                    let (c, s) = crate::widgets::dialog_actions(
                        ui,
                        t,
                        &crate::i18n::t("common.cancel"),
                        &crate::i18n::t("attach.location_send"),
                        crate::widgets::Btn::Primary,
                    );
                    cancel |= c;
                    send |= s;
                });
            });
        if cancel {
            self.conversation.composer.location_draft = None;
        }
        if send {
            self.send_location_draft();
        }
    }

    /// Drains the capture session's channels before
    /// painting: the setup or terminal-failure result,
    /// then the latest frame (the texture is rebuilt from
    /// it). A failure reports itself and clears `ready`,
    /// which disables Take photo, so a frozen frame is
    /// never staged as fresh; a disconnected frame channel
    /// with no failure post reports the same way.
    fn drain_camera_capture(
        capture: &mut Option<crate::state::CameraCapture>,
        ctx: &egui::Context,
    ) {
        let Some(capture) = capture else { return };
        if let Ok(result) = capture.setup_rx.try_recv() {
            match result {
                Ok(()) => capture.ready = true,
                // A setup failure, or the worker's
                // terminal failure after a live preview:
                // report it and disable Take photo (the
                // button keys off `ready`), so a frozen
                // frame is never staged as a fresh photo.
                Err(note) => {
                    capture.ready = false;
                    capture.error = Some(note);
                }
            }
        }
        loop {
            match capture.frame_rx.try_recv() {
                Ok(frame) => {
                    capture.preview_size = (frame.1, frame.2);
                    capture.last_frame = Some(frame.clone());
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [frame.1 as usize, frame.2 as usize],
                        &frame.0,
                    );
                    capture.preview_texture = Some(ctx.load_texture(
                        "camera_preview",
                        image,
                        egui::TextureOptions::LINEAR,
                    ));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    // The worker ended without a terminal
                    // result (its failure post already set
                    // the error when it sent one).
                    if capture.error.is_none() {
                        capture.ready = false;
                        capture.error = Some(crate::i18n::t("attach.camera_failed"));
                    }
                    break;
                }
            }
        }
    }

    /// The attach Camera row's capture dialog (RIF-195): a
    /// live preview from the capture session, Take photo to
    /// stage the frame as a photo, Cancel (or Escape, or a
    /// click on the scrim) to close without staging. While the
    /// camera is still opening it says so; when no camera
    /// could be opened it says so and offers nothing to take.
    /// The preview is the session's texture, rebuilt on each
    /// new frame (the call preview's load_texture per frame).
    fn draw_camera_capture(&mut self, ctx: &egui::Context) {
        let open = self.conversation.composer.camera_capture.is_some();
        let Some(p) = crate::anim::popup_phase(ctx, "camera_dialog", open) else {
            return;
        };
        let t = self.shell.tokens;
        if open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.conversation.composer.camera_capture = None;
        }
        if crate::widgets::dialog_backdrop(ctx, "camera_dialog", t, p) && open {
            self.conversation.composer.camera_capture = None;
        }
        Self::drain_camera_capture(&mut self.conversation.composer.camera_capture, ctx);
        let mut cancel = false;
        let mut take = false;
        egui::Area::new(egui::Id::unique("camera_dialog"))
            .pivot(Align2::CENTER_CENTER)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                if p < 0.999 {
                    ui.set_opacity(p);
                }
                show_popup(self.dialog_frame(), t, ui, |ui| {
                    ui.set_width(crate::widgets::dialog_content_width(ctx));
                    let Some(capture) = self.conversation.composer.camera_capture.as_ref() else {
                        return;
                    };
                    crate::widgets::dialog_title(ui, &crate::i18n::t("attach.camera_title"));
                    ui.add_space(SP_2);
                    if let Some(error) = &capture.error {
                        ui.label(error);
                    } else if !capture.ready {
                        ui.label(crate::i18n::t("attach.camera_starting"));
                    } else if let Some(texture) = &capture.preview_texture {
                        let (w, h) = capture.preview_size;
                        // The preview keeps the frame's aspect
                        // at the dialog width.
                        let width = ui.available_width();
                        let height = width * h as f32 / w as f32;
                        ui.add(egui::Image::new((texture.id(), Vec2::new(width, height))));
                    }
                    ui.add_space(SP_6);
                    ui.horizontal(|ui| {
                        if crate::widgets::button(
                            ui,
                            t,
                            &crate::i18n::t("common.cancel"),
                            crate::widgets::Btn::Quiet,
                        )
                        .clicked()
                        {
                            cancel = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            // No frame yet means no photo: the
                            // button stays disabled until the
                            // preview is live.
                            let enabled = capture.ready && capture.last_frame.is_some();
                            if crate::widgets::button_enabled(
                                ui,
                                t,
                                &crate::i18n::t("attach.camera_take_photo"),
                                crate::widgets::Btn::Primary,
                                enabled,
                            )
                            .clicked()
                            {
                                take = true;
                            }
                        });
                    });
                });
            });
        if cancel {
            self.conversation.composer.camera_capture = None;
        }
        if take {
            self.take_camera_photo(ctx);
        }
    }

    /// The attach menu's contact picker (design standard
    /// section 24): the contacts this account's roster knows by
    /// phone number, one row each; picking one sends its card
    /// into the open chat. The roster is the app's own contact
    /// knowledge (direct chats with a phone-form address); a
    /// contact known only by a privacy address has no number
    /// to put on a card and is not listed, and an empty roster
    /// says so instead of showing a dead list.
    fn draw_contact_picker(&mut self, ctx: &egui::Context) {
        let Some(p) =
            crate::anim::popup_phase(ctx, "contact_picker", self.panels.contact_picker_open)
        else {
            return;
        };
        let exiting = !self.panels.contact_picker_open;
        let t = self.shell.tokens;
        if !exiting && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.panels.contact_picker_open = false;
        }
        let contacts: Vec<(u64, String, String)> = self
            .chatlist
            .chats
            .iter()
            .filter(|c| c.kind == core::model::ChatKind::Dm)
            .filter_map(|c| {
                let jid = self.live_jid(c.id)?;
                let user = jid.strip_suffix("@s.whatsapp.net")?;
                if user.chars().all(|ch| ch.is_ascii_digit())
                    && !crate::live::is_unresolved_identifier(&c.title)
                {
                    Some((c.id, c.title.clone(), user.to_owned()))
                } else {
                    None
                }
            })
            .collect();
        let mut picked: Option<(String, String)> = None;
        if crate::widgets::dialog_backdrop(ctx, "contact_picker", t, p) && !exiting {
            self.panels.contact_picker_open = false;
        }
        egui::Area::new(egui::Id::unique("contact_picker"))
            .pivot(Align2::CENTER_CENTER)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                if p < 0.999 {
                    ui.set_opacity(p);
                }
                show_popup(self.dialog_frame(), t, ui, |ui| {
                    ui.set_width(crate::widgets::dialog_content_width(ctx));
                    ui.add_enabled_ui(!exiting, |ui| {
                        crate::widgets::dialog_title(ui, &crate::i18n::t("attach.contact"));
                        ui.add_space(SP_2);
                        // Native picker search (RIF-221): the
                        // query lives in egui temp data, keyed
                        // to this picker, and filters by name
                        // or number as it is typed.
                        let query_id = egui::Id::unique("contact_picker_query");
                        let mut query: String =
                            ui.ctx().data(|d| d.get_temp(query_id)).unwrap_or_default();
                        crate::widgets::search_pill(
                            ui,
                            t,
                            egui::Id::unique("contact_picker_search"),
                            &crate::i18n::t("attach.contact_search"),
                            &mut query,
                        );
                        ui.ctx().data_mut(|d| d.insert_temp(query_id, query.clone()));
                        ui.add_space(SP_2);
                        let needle = query.trim().to_lowercase();
                        let shown: Vec<&(u64, String, String)> = contacts
                            .iter()
                            .filter(|(_, name, phone)| {
                                needle.is_empty()
                                    || name.to_lowercase().contains(&needle)
                                    || phone.contains(&needle)
                            })
                            .collect();
                        if shown.is_empty() {
                            ui.label(
                                RichText::new(crate::i18n::t(if contacts.is_empty() {
                                    "attach.contact_empty"
                                } else {
                                    "search.no_results"
                                }))
                                .size(12.0)
                                .color(rgb(t.text_secondary)),
                            );
                        }
                        for (chat_id, name, phone) in shown {
                            // The native row: the contact's
                            // photo (or initials avatar), the
                            // name, and the number under it.
                            let row = crate::widgets::list_row_std(
                                ui,
                                t,
                                ("contact_picker_row", *chat_id),
                                false,
                                egui::Sense::click(),
                            );
                            let photo = self.chat_avatar_photo_for(
                                ui.ctx(),
                                *chat_id,
                                core::model::ChatKind::Dm,
                                name,
                            );
                            if let Some(tex) = photo {
                                crate::widgets::paint_photo_avatar(
                                    ui.painter(),
                                    row.avatar_center(),
                                    25.0,
                                    tex,
                                );
                            } else {
                                crate::widgets::paint_avatar(
                                    ui.painter(),
                                    row.avatar_center(),
                                    25.0,
                                    name,
                                    false,
                                    menus::new_chat_seed(name, phone),
                                );
                            }
                            crate::widgets::paint_row_title(
                                ui,
                                &row,
                                name,
                                crate::theme::medium(17.0),
                                rgb(t.text_primary),
                                row.rect.width() - 86.0,
                            );
                            crate::widgets::paint_row_snippet(
                                ui,
                                &row,
                                &format!("+{phone}"),
                                egui::FontId::proportional(14.0),
                                rgb(t.text_secondary),
                                row.rect.right() - 14.0,
                            );
                            if row.response.clicked() {
                                picked = Some((name.clone(), phone.clone()));
                            }
                        }
                    });
                });
            });
        if let Some((name, phone)) = picked {
            self.panels.contact_picker_open = false;
            let chat_id = self.chatlist.selected_chat;
            self.send_contact_card(chat_id, &name, &phone);
        }
    }

    /// The house confirmation modal for actions parked in
    /// `ui_confirm` (removing a group member, leaving a group,
    /// replacing a privacy exception list): a centered opaque
    /// dialog at the WDS dialog radius and padding over the
    /// tinted modal backdrop, naming its target, the safe
    /// action first and the confirming action last. The
    /// confirming button takes the danger treatment only when
    /// the variant is destructive
    /// ([`UiConfirm::is_destructive`]); the rest confirm with
    /// the accent primary. Escape or a click on the backdrop
    /// cancels, Enter confirms, and the safe action takes the
    /// initial focus; only the confirm action performs the
    /// parked action, so the click that asked (a dock row, a
    /// kebab menu item) can never be the click that fires it.
    pub(crate) fn draw_ui_confirm(&mut self, ctx: &egui::Context) {
        let t = self.shell.tokens;
        // Snapshot the parked action while it exists, like the
        // other popups: the phase machine keeps drawing through
        // the exit after the decision clears the field.
        if let Some(confirm) = &self.shell.ui_confirm {
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("ui_confirm_snap"), confirm.clone()));
        }
        // Observe the parked confirm for the focus guard
        // BEFORE the phase early return below: with Motion
        // off a closed dialog's phase is None instantly, so
        // anything placed after that return never runs for a
        // close, and a direct swap has no close at all. The
        // guard is keyed to the confirm itself, so this one
        // observation per frame keeps the first-frame rule
        // correct under every motion setting and every swap.
        let focus_frame = ctx.data_mut(|d| {
            d.get_temp_mut_or_default::<ConfirmFocusGuard>(egui::Id::unique(
                "ui_confirm_focus_guard",
            ))
            .observe(self.shell.ui_confirm.as_ref())
        });
        let Some(p) = crate::anim::modal_phase(ctx, "ui_confirm", self.shell.ui_confirm.is_some())
        else {
            return;
        };
        let exiting = self.shell.ui_confirm.is_none();
        let Some(confirm) =
            ctx.data(|d| d.get_temp::<UiConfirm>(egui::Id::unique("ui_confirm_snap")))
        else {
            return;
        };
        let (title, body, confirm_label) = match &confirm {
            UiConfirm::RemoveMember { name, group, .. } => (
                crate::i18n::tf("profile.remove_member_title", "name", name)
                    .replace("{group}", group),
                String::new(),
                crate::i18n::t("common.remove"),
            ),
            UiConfirm::RemoveGroupPhoto { .. } => (
                crate::i18n::t("profile.remove_group_photo_title"),
                String::new(),
                crate::i18n::t("common.remove"),
            ),
            UiConfirm::LeaveGroup { name, .. } => (
                crate::i18n::tf("profile.leave_group_title", "name", name),
                crate::i18n::t("profile.leave_group_body"),
                crate::i18n::t("profile.exit_confirm"),
            ),
            UiConfirm::ReplaceExceptionList { .. } => (
                crate::i18n::t("privacy.exceptions_title"),
                String::new(),
                crate::i18n::t("privacy.exceptions_confirm"),
            ),
            UiConfirm::LogOut => (
                crate::i18n::t("account.log_out_title"),
                crate::i18n::t("account.log_out_body"),
                crate::i18n::t("account.log_out"),
            ),
            UiConfirm::StartFresh => (
                crate::i18n::t("connect.start_fresh_title"),
                crate::i18n::t("connect.start_fresh_body"),
                crate::i18n::t("connect.start_fresh"),
            ),
            UiConfirm::RemoveContact { name, .. } => contact_confirm::remove_contact_texts(name),
            UiConfirm::UnlinkCommunityGroup { name, .. } => (
                crate::i18n::tf("community.unlink_title", "name", name),
                String::new(),
                crate::i18n::t("community.unlink_confirm"),
            ),
            UiConfirm::RemoveCommunityMember { name, group, .. } => (
                crate::i18n::tf("community.remove_member_title", "name", name)
                    .replace("{group}", group),
                String::new(),
                crate::i18n::t("common.remove"),
            ),
            UiConfirm::DeactivateCommunity { name, .. } => (
                crate::i18n::tf("community.deactivate_title", "name", name),
                crate::i18n::t("community.deactivate_body"),
                crate::i18n::t("community.deactivate_confirm"),
            ),
            UiConfirm::ReportSpam { name, .. } => (
                crate::i18n::t("chat.report_title"),
                crate::i18n::tf("chat.report_body", "name", name),
                crate::i18n::t("chat.report_confirm"),
            ),
            UiConfirm::ReportToAdmins { name, .. } => (
                crate::i18n::t("group.report_admins_title"),
                crate::i18n::tf("group.report_admins_body", "name", name),
                crate::i18n::t("group.report_admins_confirm"),
            ),
            UiConfirm::DeleteStickerPack { .. } => (
                crate::i18n::t("stickers.delete_pack_title"),
                String::new(),
                crate::i18n::t("common.delete"),
            ),
            UiConfirm::DeleteStatus { .. } => (
                crate::i18n::t("updates.delete_title"),
                crate::i18n::t("updates.delete_body"),
                crate::i18n::t("common.delete"),
            ),
            UiConfirm::DeleteLabel { .. } => (
                crate::i18n::t("labels.delete_title"),
                String::new(),
                crate::i18n::t("common.delete"),
            ),
            UiConfirm::CancelEvent { .. } => (
                crate::i18n::t("event.cancel_title"),
                String::new(),
                crate::i18n::t("event.cancel_confirm"),
            ),
            _ => channel_confirm::pre_confirm_text(&confirm).unwrap_or_default(),
        };
        // Initial-focus bookkeeping, decided by the guard
        // observed before the phase return above: the safe
        // action is focused on the first frame of an opening,
        // and Enter only confirms from the second frame of
        // that same opening on, so the keystroke (or click)
        // that opened the dialog can never be the one that
        // confirms it.
        let mut decision: Option<bool> = None;
        if !exiting && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            decision = Some(false);
        }
        if !exiting && focus_frame.enter_allowed && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            decision = Some(true);
        }
        egui::Area::new(egui::Id::unique("ui_confirm_dim"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::Pos2::ZERO)
            .show(ctx, |ui| {
                let screen = ui.ctx().content_rect();
                let resp = ui.allocate_rect(screen, egui::Sense::click());
                ui.painter().rect_filled(screen, 0.0, crate::theme::modal_backdrop(t, p));
                if resp.clicked() && !exiting {
                    decision = Some(false);
                }
            });
        egui::Area::new(egui::Id::unique("ui_confirm"))
            .pivot(Align2::CENTER_CENTER)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                if p < 0.999 {
                    ui.set_opacity(p);
                }
                // A decision gets an opaque card: a translucent
                // fill lets a bright surface behind ghost
                // through, and nothing behind a Remove or Leave
                // question may compete with its text. The frame
                // is the dialog frame (WDS radius 32, 24 pt
                // padding), and the content width makes the
                // whole dialog 400 pt, the native dialog class.
                let frame = crate::theme::dialog_frame(t).fill(crate::theme::popup_fill(t));
                show_popup(frame, t, ui, |ui| {
                    ui.set_width(crate::widgets::dialog_content_width(ctx));
                    ui.add_enabled_ui(!exiting, |ui| {
                        ui.label(RichText::new(&title).size(20.0).strong());
                        if !body.is_empty() {
                            // Dialogs whose native form carries
                            // no body render the title alone; an
                            // empty label would leave a phantom
                            // gap under it.
                            ui.add_space(SP_2);
                            ui.label(RichText::new(&body).size(15.0).color(rgb(t.text_secondary)));
                        }
                        if matches!(confirm, UiConfirm::ClearChat { .. }) {
                            // The keep-starred choice the wire
                            // supports (section 24): it opens at
                            // the user's last choice, default
                            // OFF, the native dialog's unmade
                            // choice; no open site re-arms it.
                            ui.add_space(SP_1_5);
                            ui.checkbox(
                                &mut self.shell.clear_keep_starred,
                                crate::i18n::t("chat.keep_starred"),
                            );
                        }
                        ui.add_space(SP_6);
                        // Dialog convention: the safe action
                        // first (left), the confirming action
                        // last (right), never adjacent to the
                        // surface that asked for it. Cancel is
                        // the native quiet outline, and it takes
                        // the initial focus on the opening frame
                        // so the keyboard lands on the safe
                        // action, not the destructive one.
                        ui.horizontal(|ui| {
                            let cancel_resp = crate::widgets::button(
                                ui,
                                t,
                                &crate::i18n::t("common.cancel"),
                                crate::widgets::Btn::Quiet,
                            );
                            if !exiting && focus_frame.focus_cancel {
                                cancel_resp.request_focus();
                            }
                            if cancel_resp.clicked() {
                                decision = Some(false);
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let confirm_kind = if confirm.is_destructive() {
                                        crate::widgets::Btn::Danger
                                    } else {
                                        crate::widgets::Btn::Primary
                                    };
                                    if crate::widgets::button(ui, t, &confirm_label, confirm_kind)
                                        .clicked()
                                    {
                                        decision = Some(true);
                                    }
                                },
                            );
                        });
                    });
                });
            });
        crate::anim::modal_transform(
            ctx,
            egui::Id::unique("ui_confirm"),
            ctx.content_rect().center(),
            p,
        );
        match decision {
            Some(true) => self.execute_ui_confirm(ctx),
            Some(false) => {
                self.shell.ui_confirm = None;
            }
            None => {}
        }
    }

    /// Performs the action the confirmation modal's confirm
    /// button approved: the parked action is taken and
    /// dispatched to the operation its asking surface named.
    /// Split from the modal's draw so a test can drive a
    /// confirmation without painting the modal.
    pub(crate) fn execute_ui_confirm(&mut self, ctx: &egui::Context) {
        let confirm = self.shell.ui_confirm.take();
        if confirm.as_ref().is_some_and(|c| crate::channel_admin::apply_channel_confirm(self, c)) {
            return;
        }
        match confirm {
            Some(UiConfirm::RemoveMember { chat_id, address, .. }) => {
                self.group_participant_op(chat_id, Some(address), backend::ParticipantOp::Remove);
            }
            Some(UiConfirm::RemoveGroupPhoto { chat_id, .. }) => {
                self.set_group_picture(chat_id, None);
            }
            Some(UiConfirm::LeaveGroup { chat_id, .. }) => {
                self.leave_group(chat_id);
                self.panels.profile_open = false;
                self.panels.profile_form_for = None;
                self.panels.groups.members_requested.remove(&chat_id);
            }
            Some(UiConfirm::ReplaceExceptionList { category, target, .. }) => match target {
                Some(value) => self.set_privacy(&category, &value),
                None => self.cycle_privacy(&category),
            },
            Some(UiConfirm::LogOut) => {
                self.log_out();
            }
            Some(UiConfirm::StartFresh) => {
                self.start_fresh(ctx);
            }
            Some(UiConfirm::ClearChat { chat_id, .. }) => {
                let keep_starred = self.shell.clear_keep_starred;
                self.clear_chat(chat_id, keep_starred);
            }
            Some(UiConfirm::DeleteChat { chat_id, .. }) => {
                self.delete_chat(chat_id);
            }
            Some(UiConfirm::RemoveContact { chat_id, .. }) => {
                crate::profile::remove_contact::remove_contact_confirmed(self, chat_id);
            }
            Some(UiConfirm::UnlinkCommunityGroup { parent_id, group_id, .. }) => {
                self.unlink_community_group(parent_id, group_id);
            }
            Some(UiConfirm::RemoveCommunityMember { parent_id, address, .. }) => {
                self.remove_community_member(parent_id, address);
            }
            Some(UiConfirm::DeactivateCommunity { parent_id, .. }) => {
                self.deactivate_community(parent_id);
            }
            Some(UiConfirm::ReportSpam { chat_id, msg_id, .. }) => {
                self.report_spam(chat_id, msg_id);
            }
            Some(UiConfirm::ReportToAdmins { chat_id, msg_id, .. }) => {
                self.report_to_admins(chat_id, msg_id);
            }
            Some(UiConfirm::DeleteStatus { message_id }) => {
                self.delete_my_status(&message_id);
            }
            Some(UiConfirm::DeleteLabel { label_id, .. }) => {
                self.delete_label_confirmed(&label_id);
            }
            Some(UiConfirm::CancelEvent { chat_id, msg_id, .. }) => {
                self.cancel_event(chat_id, msg_id);
            }
            Some(UiConfirm::DeleteStickerPack { dir, .. }) => {
                // A pack that failed to delete stays listed,
                // and the user hears why instead of watching a
                // button silently do nothing; a pack that
                // deleted is its own announcement (it leaves
                // the list), so only the failure is spoken.
                match stickers::delete_pack(&dir) {
                    Ok(()) => {
                        self.refresh_sticker_packs();
                    }
                    Err(e) => {
                        self.shell.notice = Some(Notice::error(e));
                        // A delete that failed partway may
                        // still have removed files; the
                        // cache re-reads so what is listed
                        // matches what is on disk.
                        self.refresh_sticker_packs();
                    }
                }
            }
            // Channel confirmations already ran; confirming again is a no-op.
            Some(UiConfirm::UnfollowChannel { .. })
            | Some(UiConfirm::TransferChannelOwnership { .. })
            | Some(UiConfirm::DemoteChannelAdmin { .. })
            | Some(UiConfirm::RemoveChannelPicture { .. }) => {}
            None => {}
        }
    }

    fn popup_frame(&self) -> egui::Frame {
        // The one shared frame lives in theme.rs so dialogs
        // outside this module frame identically.
        crate::theme::popup_frame(self.shell.tokens)
    }

    fn dialog_frame(&self) -> egui::Frame {
        // The centered-dialog frame (ui-kit widgets::dialog):
        // the WDS dialog radius and padding, for the centered
        // modals that are dialogs, not menus or popovers.
        crate::widgets::dialog_frame(self.shell.tokens)
    }
}

impl App {
    /// Forwards one message into another chat. Live mode relays
    /// through the backend (session-scoped); demo mode copies the
    /// message locally with the forwarded flag set.
    pub(crate) fn do_forward(&mut self, msg_id: u64, target_chat: u64) {
        self.do_forward_from(msg_id, target_chat, self.chatlist.selected_chat);
    }

    /// Stars/unstars one message: local state + archive flag +
    /// backend command in live mode.
    pub(crate) fn toggle_star_message(&mut self, msg_id: u64) {
        let Some(pos) = self.conversation.conversation.iter().position(|m| m.id == msg_id) else {
            return;
        };
        let msg = self.conversation.conversation[pos].clone();
        let on = !msg.starred;
        // Dispatch first: the flips below and the
        // flag write-through are durable, while the failure
        // event that would roll them back can only answer a
        // command that left. A target with no protocol id
        // keeps the local-only apply.
        if self.session.live.is_some() {
            if let (Some(jid), Some(pid)) = (
                self.live_jid(self.chatlist.selected_chat),
                self.session.protocol_ids.get(&msg_id).cloned(),
            ) {
                // A group star must name the message's author:
                // the library builds the target key's participant
                // from it and refuses a group target authored by
                // someone else without one. The author is the JID
                // recorded for the message when it arrived (or
                // seeded from the archive). My own messages need
                // none (the library resolves my group identity
                // itself), and neither do direct chats, whose
                // keys carry no participant. The same rule
                // reactions follow.
                let from_me = msg.sender.is_none();
                let sender_jid = if !from_me && jid.ends_with("@g.us") {
                    self.session.sender_jids.get(&msg_id).cloned()
                } else {
                    None
                };
                if !self.send_backend_outcome(backend::BackendCommand::StarMessage {
                    chat_jid: jid,
                    message_id: pid,
                    sender_jid,
                    from_me,
                    star: on,
                }) {
                    return;
                }
                // Remember the pre-change value until the
                // backend settles it: a server report confirms,
                // a StarFailed restores this value. An unsettled
                // earlier change keeps its older snapshot.
                self.conversation.pending_stars.entry(msg_id).or_insert(msg.starred);
            }
        }
        self.conversation.conversation[pos].starred = on;
        // Demo mode: mirror into the store copy too, or switching
        // chats through a path that calls select_chat_now directly
        // (community home, info dock) reloads the conversation
        // from the store copy and silently reverts the star. The
        // listed chat wins when it has the message; otherwise the
        // detached announcement chat is the store copy.
        if !self.session.live_mode {
            let chat_id = self.chatlist.selected_chat;
            let mut mirrored = false;
            if let Some(chat) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
                if let Some(m) = chat.messages.iter_mut().find(|m| m.id == msg_id) {
                    m.starred = on;
                    mirrored = true;
                }
            }
            if !mirrored {
                if let Some(detached) =
                    self.conversation.detached_chat.as_mut().filter(|c| c.id == chat_id)
                {
                    if let Some(m) = detached.messages.iter_mut().find(|m| m.id == msg_id) {
                        m.starred = on;
                    }
                }
            }
        }
        // Mirror into the live session copy too, or the next
        // sync_conversation rebuild un-flips the star (logic
        // review F15).
        if let Some(msgs) = self
            .session
            .live
            .as_mut()
            .and_then(|s| s.messages.get_mut(&self.chatlist.selected_chat))
        {
            for (_, m) in msgs.iter_mut() {
                if m.id == msg_id {
                    m.starred = on;
                }
            }
        }
        if self.session.live.is_some() {
            self.set_live_flag(self.chatlist.selected_chat, msg_id, store::FLAG_STARRED, on);
        }
    }

    /// Pins/unpins one message: same wiring as star.
    pub(crate) fn toggle_pin_message(&mut self, msg_id: u64, duration: backend::PinDuration) {
        let Some(pos) = self.conversation.conversation.iter().position(|m| m.id == msg_id) else {
            return;
        };
        let msg = self.conversation.conversation[pos].clone();
        let on = !msg.pinned;
        // Dispatch first, the star toggle's
        // discipline: the flips and the flag write-through
        // apply only once the command has left.
        if self.session.live.is_some() {
            if let (Some(jid), Some(pid)) = (
                self.live_jid(self.chatlist.selected_chat),
                self.session.protocol_ids.get(&msg_id).cloned(),
            ) {
                // The author-naming rule is the same as for
                // stars (and reactions): a group pin target
                // authored by someone else is refused without
                // its participant, my own messages and direct
                // chats need no sender.
                let from_me = msg.sender.is_none();
                let sender_jid = if !from_me && jid.ends_with("@g.us") {
                    self.session.sender_jids.get(&msg_id).cloned()
                } else {
                    None
                };
                if !self.send_backend_outcome(backend::BackendCommand::PinMessage {
                    chat_jid: jid,
                    message_id: pid,
                    sender_jid,
                    from_me,
                    pin: on,
                    duration,
                }) {
                    return;
                }
                // The pre-change snapshot a PinFailed restores;
                // an unsettled earlier change keeps its older
                // snapshot.
                self.conversation.pending_pins.entry(msg_id).or_insert(msg.pinned);
            }
        }
        self.conversation.conversation[pos].pinned = on;
        // Demo mode: mirror into the store copy too, the same
        // rule as toggle_star_message, or a direct select_chat_now
        // switch silently reverts the pin.
        if !self.session.live_mode {
            let chat_id = self.chatlist.selected_chat;
            let mut mirrored = false;
            if let Some(chat) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
                if let Some(m) = chat.messages.iter_mut().find(|m| m.id == msg_id) {
                    m.pinned = on;
                    mirrored = true;
                }
            }
            if !mirrored {
                if let Some(detached) =
                    self.conversation.detached_chat.as_mut().filter(|c| c.id == chat_id)
                {
                    if let Some(m) = detached.messages.iter_mut().find(|m| m.id == msg_id) {
                        m.pinned = on;
                    }
                }
            }
        }
        // Mirror into the live session copy too (logic review F15).
        if let Some(msgs) = self
            .session
            .live
            .as_mut()
            .and_then(|s| s.messages.get_mut(&self.chatlist.selected_chat))
        {
            for (_, m) in msgs.iter_mut() {
                if m.id == msg_id {
                    m.pinned = on;
                }
            }
        }
        if self.session.live.is_some() {
            self.set_live_flag(self.chatlist.selected_chat, msg_id, store::FLAG_PINNED_MESSAGE, on);
        }
    }

    /// Asks the backend to download a media message's bytes
    /// (session-scoped; the reply arrives as a MediaSaved event).
    /// View-once media is refused here, before any command is
    /// sent: it is viewed inside the app only, never saved.
    pub(crate) fn download_media(&mut self, msg_id: u64) {
        // The session's view-once set covers the kinds whose
        // own flag cannot: voice notes, documents, stickers.
        let msg = self.conversation.conversation.iter().find(|m| m.id == msg_id);
        if msg.is_some_and(|m| m.is_view_once())
            || self.session.live.as_ref().is_some_and(|s| s.view_once_ids.contains(&msg_id))
        {
            self.shell.notice = Some(Notice::info("View-once media cannot be saved.".to_owned()));
            return;
        }
        if self.media.downloads.contains(&msg_id) {
            // Already in flight: the chip on the message is
            // spinning and the Busy notice is standing; a second
            // command would only double the work.
            return;
        }
        if let (Some(jid), Some(pid)) = (
            self.live_jid(self.chatlist.selected_chat),
            self.session.protocol_ids.get(&msg_id).cloned(),
        ) {
            // The in-flight mark and the Busy notice arm
            // only when the command actually left (item
            // 143): both clear only in the download's event
            // arms, which a dead channel can never produce.
            if self.send_backend_outcome(backend::BackendCommand::DownloadMedia {
                chat_jid: jid,
                message_id: pid,
                document_ref: self
                    .session
                    .live
                    .as_ref()
                    .and_then(|s| s.document_refs.get(&msg_id).cloned()),
            }) {
                self.media.downloads.insert(msg_id);
                self.shell.notice = Some(Notice::busy("Downloading…".to_owned()));
            }
        } else {
            self.shell.notice =
                Some(Notice::info("That media is not available in this session.".to_owned()));
        }
    }
}

impl App {
    /// Executes the create-group form. Returns false when
    /// validation fails; the group-info page then stays open
    /// with the error shown inline instead of closing on a
    /// transient notice.
    pub(crate) fn do_create_group(&mut self) -> bool {
        let name = self.panels.groups.create_name.trim().to_owned();
        if name.is_empty() {
            self.panels.groups.create_error = Some(crate::i18n::t("groups.name_required").clone());
            return false;
        }
        self.panels.groups.create_error = None;
        // Participants come from the picker page, never typed text.
        let participants =
            group_create::participant_addresses(&self.panels.groups.create_participants);
        if self.session.live.is_some() {
            let dispatched = self.send_backend_outcome(backend::BackendCommand::CreateGroup {
                name: name.clone(),
                participants,
            });
            if !dispatched {
                // The form keeps its contents and no pending
                // flag is armed: an unanswered Busy would
                // strand, and the next group upsert would
                // falsely claim this creation.
                return false;
            }
            self.panels.groups.create_name.clear();
            self.panels.groups.create_participants.clear();
            // The pick waits for the answering upsert
            // (creation carries no picture).
            self.panels.groups.pending_create_picture =
                self.panels.groups.create_picture.take().map(|(bytes, _)| bytes);
            // Busy while the command is in flight; the
            // answering group upsert replaces it with the Info
            // outcome, so the banner never reads "Creating…"
            // after the group exists.
            self.panels.groups.create_pending = true;
            self.shell.notice = Some(Notice::busy(format!("Creating group \"{name}\"…")));
            return true;
        }
        self.panels.groups.create_name.clear();
        self.panels.groups.create_participants.clear();
        // Demo: a local group entry; the pick drops (no photo store).
        self.panels.groups.create_picture = None;
        let new_id = self.chatlist.chats.iter().map(|c| c.id).max().unwrap_or(0) + 1;
        let subtitle = if participants.is_empty() {
            "Group created in demo mode".to_owned()
        } else {
            participants.join(", ")
        };
        self.chatlist.chats.insert(
            0,
            core::model::Chat {
                id: new_id,
                kind: core::model::ChatKind::Group,
                title: name.clone(),
                subtitle,
                preview: "Group created".to_owned(),
                preview_sender: None,
                preview_mine: false,
                preview_delivery: None,
                preview_media: None,
                time: "now".to_owned(),
                unread: 0,
                mentions: 0,
                pinned: false,
                muted: false,
                mute_until: 0,
                favorite: false,
                avatar_seed: (new_id % 251) as u8,
                verified: false,
                meta_ai: false,
                community: None,
                archived: false,
                locked: false,
                // The account default timer from Settings >
                // Privacy applies to groups created here, the
                // same rule WhatsApp applies to new chats.
                ephemeral_secs: self.settings.default_ephemeral_secs,
                messages: Vec::new(),
            },
        );
        true
    }
}

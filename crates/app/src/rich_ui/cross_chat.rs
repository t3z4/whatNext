//! Cross-chat message actions: the forward and star
//! operations generalised from the open conversation to a
//! message living in any chat. `App::do_forward` and
//! `App::toggle_star_message` are the selected-chat forms;
//! the forms here name the chat explicitly, for a caller
//! whose message does not live in the open conversation
//! (the Starred panel's unstar). This module is the
//! successor home of the two operations the removed
//! global media hub (RIF-86) also rode; the hub is gone,
//! the primitives stay.

use crate::state::{App, Notice};
use core::model::Message;

impl App {
    /// Forwards one message from an explicit source chat:
    /// [`App::do_forward`] with the source named, for a
    /// caller whose message does not live in the open
    /// conversation. The source resolves like the profile
    /// dock's source: the open conversation for the
    /// selected chat, else stored.
    pub(crate) fn do_forward_from(&mut self, msg_id: u64, target_chat: u64, source_chat: u64) {
        let msg = if source_chat == self.chatlist.selected_chat {
            self.conversation.conversation.iter().find(|m| m.id == msg_id).cloned()
        } else {
            self.chatlist
                .chats
                .iter()
                .find(|c| c.id == source_chat)
                .and_then(|c| c.messages.iter().find(|m| m.id == msg_id).cloned())
        };
        let Some(msg) = msg else {
            return;
        };
        // View-once media is never relayed, in either mode: the
        // sender marked it to be viewed once, in place. (The menu
        // also hides Forward for these; this is the backstop for
        // every other entry point, and the backend refuses too.)
        if msg.is_view_once() {
            self.shell.notice =
                Some(Notice::info("View-once media cannot be forwarded.".to_owned()));
            return;
        }
        if self.session.live.is_some() {
            let (Some(from_jid), Some(to_jid), Some(pid)) = (
                self.live_jid(source_chat),
                self.live_jid(target_chat),
                self.session.protocol_ids.get(&msg_id).cloned(),
            ) else {
                self.shell.notice = Some(Notice::info(
                    "That message cannot be forwarded in this session.".to_owned(),
                ));
                return;
            };
            let sent = self.send_backend_outcome(backend::BackendCommand::ForwardMessage {
                from_chat_jid: from_jid,
                message_id: pid,
                to_chat_jid: to_jid,
            });
            if !sent {
                // The dispatch itself failed: no
                // upsert or failure event can ever arrive, so
                // the Busy notice would stand forever. The
                // outcome path already set the error notice.
                return;
            }
            // The forward is in flight: its upsert in
            // the target chat (or the failure event) is the
            // outcome; until then the Busy marker stands.
            self.shell.notice = Some(Notice::busy(crate::i18n::t("notice.forwarding")));
            // No optimistic copy: the forwarded message appears when
            // the backend confirms it with its own upsert. A local
            // copy used a synthetic id the real message never
            // matched, so forwards showed twice.
            return;
        }
        // Demo: append a copy to the target chat's stored messages.
        let new_id = self
            .chatlist
            .chats
            .iter()
            .flat_map(|c| c.messages.iter().map(|m| m.id))
            .chain(self.conversation.conversation.iter().map(|m| m.id))
            .max()
            .unwrap_or(0)
            + 1;
        let mut copy = msg.clone();
        copy.id = new_id;
        copy.sender = None;
        copy.forwarded = true;
        // The copy joins the forwarding chain: one more hop,
        // the same count the wire context carries.
        if msg.forwarded {
            copy.forwarding_score = msg.forwarding_score.saturating_add(1);
        }
        copy.delivery = Some(core::model::Delivery::Read);
        copy.reactions = Vec::new();
        if target_chat == source_chat && source_chat == self.chatlist.selected_chat {
            self.conversation.conversation.push(copy);
        } else if let Some(chat) = self.chatlist.chats.iter_mut().find(|c| c.id == target_chat) {
            chat.messages.push(copy.clone());
            chat.preview = msg.preview_text();
            if target_chat == self.chatlist.selected_chat {
                self.conversation.conversation.push(copy);
            }
        }
        // A landed forward needs no toast: the copy
        // appearing in the target chat is the outcome.
    }

    /// One chat's message source: the open conversation
    /// for the selected chat (the profile dock's rule, see
    /// `profile_count_source`), the stored messages for
    /// every other chat.
    fn chat_message_source<'a>(&'a self, chat: &'a core::model::Chat) -> &'a [Message] {
        if chat.id == self.chatlist.selected_chat {
            self.profile_count_source(chat)
        } else {
            &chat.messages
        }
    }

    /// The message a (chat, message) pair names, resolved
    /// in its own chat (open conversation or stored copy).
    fn message_in_chat(&self, chat_id: u64, msg_id: u64) -> Option<Message> {
        let chat = self.chatlist.chats.iter().find(|c| c.id == chat_id)?;
        self.chat_message_source(chat).iter().find(|m| m.id == msg_id).cloned()
    }

    /// The archive's starred row for one message: live
    /// mode's Starred panel lists stars the archive
    /// holds, and a row the loaded conversation never
    /// saw resolves only here, so an unstar from that
    /// panel must look the target up in the same source
    /// the panel reads from.
    fn archived_star(
        &self,
        chat_id: u64,
        msg_id: u64,
    ) -> Option<(backend::LiveMessage, i64)> {
        let store = self.session.live.as_ref()?.store.as_ref()?;
        store.starred_messages().ok()?.into_iter().find(|(live, _)| {
            crate::live::jid_id(&live.chat_jid) == chat_id
                && crate::live::message_id(&live.chat_jid, &live.id) == msg_id
        })
    }

    /// Stars or unstars one message in a named chat:
    /// `App::toggle_star_message` generalised from the
    /// selected chat to the message's own chat. The
    /// Starred panel's unstar rides this: its rows live
    /// in any chat, not just the open one.
    pub(crate) fn toggle_star_in_chat(&mut self, chat_id: u64, msg_id: u64) {
        // A starred row the loaded conversation never
        // saw resolves in the archive instead: in live
        // mode the Starred panel lists stars the archive
        // holds, so an unstar from that panel must not
        // return silently when the in-memory lookup
        // misses. The archived row also seeds the
        // protocol identity the live send and the
        // archive write key on: an unmirrored row was
        // never filed through the mirror, so neither
        // session map knows it yet.
        let (msg, archived_sender_jid) = match self.message_in_chat(chat_id, msg_id) {
            Some(msg) => (msg, None),
            None => {
                let Some((live, flags)) = self.archived_star(chat_id, msg_id) else {
                    return;
                };
                let sender_jid = live.sender_jid.clone();
                // The maps live in two places: the protocol
                // identity on the session, the chat JID on
                // the live connection (`set_live_flag` reads
                // the store write's JID from there).
                if self.session.live.is_some() {
                    self.session.protocol_ids.insert(msg_id, live.id.clone());
                    if let Some(live_session) = &mut self.session.live {
                        live_session.jids.entry(chat_id).or_insert_with(|| live.chat_jid.clone());
                    }
                }
                (crate::live::to_message_with_flags(&live, flags), sender_jid)
            }
        };
        let on = !msg.starred;
        if self.session.live.is_some() {
            if let (Some(jid), Some(pid)) =
                (self.live_jid(chat_id), self.session.protocol_ids.get(&msg_id).cloned())
            {
                let from_me = msg.sender.is_none();
                let sender_jid = if !from_me && jid.ends_with("@g.us") {
                    self.session.sender_jids.get(&msg_id).cloned().or(archived_sender_jid)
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
                self.conversation.pending_stars.entry(msg_id).or_insert(msg.starred);
            }
        }
        self.set_starred_in_chat(chat_id, msg_id, on);
        if self.session.live.is_some() {
            self.set_live_flag(chat_id, msg_id, store::FLAG_STARRED, on);
        }
    }

    /// Writes a star state into every local copy of a
    /// message: open conversation, stored chat copy,
    /// detached chat and live session mirror.
    fn set_starred_in_chat(&mut self, chat_id: u64, msg_id: u64, on: bool) {
        if chat_id == self.chatlist.selected_chat {
            if let Some(m) = self.conversation.conversation.iter_mut().find(|m| m.id == msg_id) {
                m.starred = on;
            }
        }
        if let Some(chat) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
            if let Some(m) = chat.messages.iter_mut().find(|m| m.id == msg_id) {
                m.starred = on;
            }
        }
        if let Some(detached) = self.conversation.detached_chat.as_mut().filter(|c| c.id == chat_id)
        {
            if let Some(m) = detached.messages.iter_mut().find(|m| m.id == msg_id) {
                m.starred = on;
            }
        }
        if let Some(msgs) = self.session.live.as_mut().and_then(|s| s.messages.get_mut(&chat_id)) {
            for (_, m) in msgs.iter_mut() {
                if m.id == msg_id {
                    m.starred = on;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::state::{App, Args};

    fn demo_app() -> App {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        App::new(Args::for_test(), &ctx)
    }

    /// A media message that lives outside the selected
    /// chat, with its owning chat's id.
    fn foreign_media(app: &App) -> (u64, u64) {
        for chat in &app.chatlist.chats {
            if chat.id == app.chatlist.selected_chat {
                continue;
            }
            if let Some(msg) = chat.messages.iter().find(|m| !m.is_view_once()) {
                return (chat.id, msg.id);
            }
        }
        panic!("demo data carries a message outside the selected chat");
    }

    #[test]
    fn forward_from_names_the_source_chat() {
        let mut app = demo_app();
        // Forward a message that lives in a non-selected
        // chat into the selected chat, through the
        // generalised forward the picker path uses.
        let (source_chat, msg_id) = foreign_media(&app);
        let target = app.chatlist.selected_chat;
        let before = app
            .chatlist
            .chats
            .iter()
            .find(|c| c.id == target)
            .map(|c| c.messages.len())
            .unwrap_or(0);
        app.do_forward_from(msg_id, target, source_chat);
        let after = app
            .chatlist
            .chats
            .iter()
            .find(|c| c.id == target)
            .map(|c| c.messages.len())
            .unwrap_or(0);
        assert!(after > before, "the forwarded copy lands in the target chat");
    }

    #[test]
    fn toggle_star_in_chat_acts_in_the_items_own_chat() {
        let mut app = demo_app();
        // A message from a chat that is not the selected
        // one: the star must land in that chat, not in the
        // open conversation (the Starred panel's unstar
        // rides this path).
        let (chat_id, msg_id) = foreign_media(&app);
        let was = app
            .chatlist
            .chats
            .iter()
            .find(|c| c.id == chat_id)
            .expect("chat exists")
            .messages
            .iter()
            .find(|m| m.id == msg_id)
            .expect("message exists")
            .starred;
        app.toggle_star_in_chat(chat_id, msg_id);
        let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).expect("chat exists");
        assert_eq!(
            chat.messages.iter().find(|m| m.id == msg_id).expect("message exists").starred,
            !was,
            "the star flips in the item's own chat"
        );
    }
}

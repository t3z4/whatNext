//! Community link and join-request event handlers split out
//! of the group family's try_apply. The group try_apply
//! consults this handler first; an event it does not claim
//! comes back for the group's own match, exactly as before.

use super::*;
use crate::state::App;

/// Applies one join-request or community-link event.
/// Returns the event back when it belongs to another family.
pub(super) fn try_apply(app: &mut App, event: BackendEvent) -> Option<BackendEvent> {
    match event {
        BackendEvent::JoinRequests { chat_jid, requests } => {
            let rows = app.resolve_request_rows(requests);
            app.panels.groups.join_requests = Some((jid_id(&chat_jid), rows));
        }
        BackendEvent::ChatCommunity { chat_jid, parent_jid, is_parent } => {
            let chat_id = jid_id(&chat_jid);
            if is_parent {
                app.session.chat_parents.insert(chat_id, chat_id);
            }
            if let Some(parent) = &parent_jid {
                app.session.chat_parents.insert(chat_id, jid_id(parent));
            }
            // The child's community tag is the parent's
            // title; the parent's tag is its own title.
            let tag = if is_parent {
                app.chatlist.chats.iter().find(|c| c.id == chat_id).map(|c| c.title.clone())
            } else if let Some(parent) = &parent_jid {
                let pid = jid_id(parent);
                app.chatlist.chats.iter().find(|c| c.id == pid).map(|c| c.title.clone())
            } else {
                None
            };
            if let Some(tag) = tag.filter(|t| !t.is_empty() && !is_unresolved_identifier(t)) {
                if let Some(chat) = app.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
                    chat.community = Some(tag);
                }
            }
            if !is_parent && parent_jid.is_none() {
                // A group reporting no community stands
                // alone: an unlink (or a deactivation the
                // server already applied) clears the mapping
                // and the tag an earlier link had set.
                app.session.chat_parents.remove(&chat_id);
                if let Some(chat) = app.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
                    chat.community = None;
                }
            }
        }
        event => return Some(event),
    }
    None
}

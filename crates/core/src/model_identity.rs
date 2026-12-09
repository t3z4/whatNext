//! Identity-only chat copies for row surfaces.

use super::*;

impl Chat {
    /// A copy carrying identity and list fields only, with
    /// no message history: surfaces that paint rows inside
    /// closures that cannot borrow the roster clone this
    /// instead of the whole chat, so opening a panel never
    /// copies every favorite's history on every frame.
    pub fn identity_clone(&self) -> Chat {
        // Field by field, never `self.clone()` first: cloning
        // the whole chat and clearing the history afterwards
        // still deep-copies every message (and every string
        // in it) on every call, which is exactly the per-frame
        // cost this copy exists to avoid.
        Chat {
            id: self.id,
            kind: self.kind,
            title: self.title.clone(),
            subtitle: self.subtitle.clone(),
            preview: self.preview.clone(),
            preview_sender: self.preview_sender.clone(),
            preview_mine: self.preview_mine,
            preview_delivery: self.preview_delivery,
            preview_media: self.preview_media,
            time: self.time.clone(),
            unread: self.unread,
            mentions: self.mentions,
            pinned: self.pinned,
            muted: self.muted,
            mute_until: self.mute_until,
            favorite: self.favorite,
            avatar_seed: self.avatar_seed,
            verified: self.verified,
            meta_ai: self.meta_ai,
            community: self.community.clone(),
            archived: self.archived,
            locked: self.locked,
            ephemeral_secs: self.ephemeral_secs,
            messages: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Regression for the Calls Recent / Bug Center hang:
    /// panel row clones must not carry message history, or
    /// every frame copies it again.
    #[test]
    fn identity_clone_drops_message_history() {
        let mut chat = demo_chats().into_iter().next().expect("a demo chat");
        chat.messages.push(Message::theirs(1, "Sarah", "hello", "10:00"));
        let clone = chat.identity_clone();
        assert_eq!(clone.id, chat.id);
        assert_eq!(clone.title, chat.title);
        assert_eq!(clone.subtitle, chat.subtitle);
        assert_eq!(clone.preview, chat.preview);
        assert_eq!(clone.time, chat.time);
        assert_eq!(clone.unread, chat.unread);
        assert_eq!(clone.community, chat.community);
        assert_eq!(clone.ephemeral_secs, chat.ephemeral_secs);
        assert!(clone.messages.is_empty(), "row clones carry no history");
        assert_eq!(chat.messages.len(), 1, "the source keeps its history");
    }
    #[test]
    fn identity_clone_preserves_every_list_field_of_every_demo_chat() {
        for mut chat in demo_chats() {
            // Flip every flag the row surfaces read, so a
            // field dropped from the copy cannot hide behind
            // a default value.
            chat.pinned = !chat.pinned;
            chat.muted = !chat.muted;
            chat.favorite = !chat.favorite;
            chat.verified = !chat.verified;
            chat.meta_ai = !chat.meta_ai;
            chat.archived = !chat.archived;
            chat.locked = !chat.locked;
            chat.preview_mine = !chat.preview_mine;
            chat.unread += 7;
            chat.mentions += 3;
            chat.mute_until += 3600;
            chat.ephemeral_secs += 86400;
            let clone = chat.identity_clone();
            let mut expected = chat.clone();
            expected.messages.clear();
            assert_eq!(clone, expected, "chat {}", chat.id);
            // Cloning the clone is stable.
            assert_eq!(clone.identity_clone(), clone);
        }
    }

    #[test]
    fn older_archives_load_with_defaulted_newer_fields() {
        // A chat and message serialized before the newer
        // fields existed: removing those keys must load
        // with defaults, not fail the whole archive.
        let chat = demo_chats().into_iter().next().expect("a demo chat");
        let mut value = serde_json::to_value(&chat).unwrap();
        let object = value.as_object_mut().unwrap();
        for key in ["preview_mine", "preview_delivery", "preview_media"] {
            object.remove(key);
        }
        if let Some(messages) = object.get_mut("messages").and_then(|m| m.as_array_mut()) {
            for message in messages {
                let message = message.as_object_mut().unwrap();
                for key in ["day", "quoted_id", "kept"] {
                    message.remove(key);
                }
            }
        }
        let loaded: Chat = serde_json::from_value(value).unwrap();
        assert_eq!(loaded.id, chat.id);
        assert!(!loaded.preview_mine);
        assert_eq!(loaded.preview_delivery, None);
        assert!(loaded.messages.iter().all(|m| m.day.is_empty()));
        assert!(loaded.messages.iter().all(|m| m.quoted_id.is_none()));
        assert!(loaded.messages.iter().all(|m| !m.kept));
        // A full round trip is exact.
        let json = serde_json::to_string(&chat).unwrap();
        let back: Chat = serde_json::from_str(&json).unwrap();
        assert_eq!(back, chat);
    }

}

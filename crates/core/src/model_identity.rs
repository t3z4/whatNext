//! Identity-only chat copies for row surfaces.

use super::*;

impl Chat {
    /// A copy carrying identity and list fields only, with
    /// no message history: surfaces that paint rows inside
    /// closures that cannot borrow the roster clone this
    /// instead of the whole chat, so opening a panel never
    /// copies every favorite's history on every frame.
    pub fn identity_clone(&self) -> Chat {
        let mut chat = self.clone();
        chat.messages.clear();
        chat.messages.shrink_to_fit();
        chat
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
        assert!(clone.messages.is_empty(), "row clones carry no history");
        assert_eq!(chat.messages.len(), 1, "the source keeps its history");
    }

}

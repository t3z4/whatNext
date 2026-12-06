//! Quote jump target resolution: which message a quote
//! block's click travels to, decided from the conversation
//! alone so it is testable without a window.
//!
//! The native client names the quoted message by ID (the
//! wire quote context's stanza ID, carried here as
//! [`Message::quoted_id`]); that ID is the target whenever
//! the message carries one, even when the original is not
//! in the retained window: the stream's locate pages the
//! archive in for a named target it does not hold, and a
//! target the archive does not hold either leaves the
//! locate a no-op. Quotes filed before the identity was
//! carried (older archives, demo rows) resolve by matching
//! the quoted sender and excerpt against the messages
//! before the quoting one, nearest first: a quote always
//! points backwards, and among repeated texts the nearest
//! earlier match is the one a reader means.

use core::model::{Message, MessageKind};

/// The message ID a click on `quoting`'s quote block jumps
/// to, or `None` when nothing in `messages` can be named as
/// the original: the click then does nothing, rather than
/// travelling to a guess.
pub(crate) fn resolve_quote_target(messages: &[Message], quoting: &Message) -> Option<u64> {
    if let Some(target) = quoting.quoted_id {
        // A message never quotes itself; a self-named target
        // is corrupt data, not a jump. The refusal is outright:
        // a self-quote does not fall through to the text
        // fallback, which could name a different message that
        // happens to carry the same words.
        if target == quoting.id {
            return None;
        }
        return Some(target);
    }
    let sender = quoting.quoted_sender.as_deref()?;
    let excerpt = quoting.quoted_body.as_deref().filter(|e| !e.is_empty())?;
    let pos = messages.iter().position(|m| m.id == quoting.id)?;
    messages[..pos]
        .iter()
        .rev()
        .find(|candidate| {
            quote_sender_matches(candidate, sender) && quote_text_matches(candidate, excerpt)
        })
        .map(|candidate| candidate.id)
}

/// Whether `candidate` is a message the quote's sender line
/// can name: another sender by their display name, or one of
/// my own messages under the "you" label the quote header
/// gives them (the localized label the reply path stamps,
/// or the plain English word the fixtures and the wire-side
/// fallbacks use).
fn quote_sender_matches(candidate: &Message, quoted_sender: &str) -> bool {
    match &candidate.sender {
        Some(name) => name == quoted_sender,
        None => quoted_sender == "You" || quoted_sender == crate::i18n::t("viewer.you"),
    }
}

/// Whether `candidate`'s text is the text the excerpt quotes:
/// the whole body, the body the excerpt was truncated from
/// (a prefix), an excerpt cut from the middle of the body
/// (the demo quote of a long message reads this way), or a
/// media caption standing in for its message. A deleted
/// candidate matches on the tombstone its body was replaced
/// with, which is what a quote of it carries.
fn quote_text_matches(candidate: &Message, excerpt: &str) -> bool {
    let text: &str = match &candidate.kind {
        MessageKind::Image { caption, .. } | MessageKind::Video { caption, .. }
            if !caption.is_empty() =>
        {
            caption
        }
        _ => &candidate.body,
    };
    if text.is_empty() {
        return false;
    }
    if text == excerpt {
        return true;
    }
    // Every partial match (a prefix in either direction, or
    // the excerpt cut from the middle of the body) only
    // counts when the shorter side is long enough to be
    // distinctive: a two-letter body like "ok" is the prefix
    // of countless longer excerpts ("ok sure"), and a
    // two-letter excerpt appears inside countless bodies, so
    // neither may claim a match on its own.
    let shorter = text.len().min(excerpt.len());
    shorter >= MIN_PREFIX_MATCH_CHARS
        && (text.starts_with(excerpt) || excerpt.starts_with(text) || text.contains(excerpt))
}

/// The shortest shorter side a prefix match between a
/// candidate body and a quote excerpt may have: below this
/// many characters a prefix is too common to name a message.
const MIN_PREFIX_MATCH_CHARS: usize = 8;

#[cfg(test)]
mod tests {
    use super::*;

    fn quoting(id: u64, sender: &str, excerpt: &str) -> Message {
        let mut msg = Message::theirs(id, "David", "the reply itself", "17:44");
        msg.quoted_sender = Some(sender.to_owned());
        msg.quoted_body = Some(excerpt.to_owned());
        msg
    }

    #[test]
    fn a_carried_id_is_the_target_even_outside_the_window() {
        // The original is not among the loaded messages:
        // the ID still names the target, and the stream's
        // locate pages the archive in for it (or no-ops when
        // the archive does not hold it either).
        let mut quote = quoting(105, "Sarah", "the plan so far is in the pinned post");
        quote.quoted_id = Some(101);
        let messages = vec![quote.clone()];
        assert_eq!(resolve_quote_target(&messages, &quote), Some(101));
    }

    #[test]
    fn a_carried_id_beats_a_text_match() {
        let original =
            Message::theirs(101, "Sarah", "the plan so far is in the pinned post", "17:32");
        let decoy = Message::theirs(103, "Sarah", "the plan so far is in the pinned post", "17:40");
        let mut quote = quoting(105, "Sarah", "the plan so far is in the pinned post");
        quote.quoted_id = Some(101);
        let messages = vec![original, decoy, quote.clone()];
        assert_eq!(resolve_quote_target(&messages, &quote), Some(101));
    }

    #[test]
    fn a_self_named_target_is_refused() {
        let mut quote = quoting(105, "Sarah", "the plan so far is in the pinned post");
        quote.quoted_id = Some(105);
        let messages = vec![quote.clone()];
        assert_eq!(resolve_quote_target(&messages, &quote), None);
    }

    #[test]
    fn a_refused_self_quote_does_not_fall_through_to_a_text_match() {
        // The quoting message names itself; an earlier message
        // carries the same words and would match the text
        // fallback, but a refused self-quote returns no target
        // outright instead of travelling to that other message.
        let earlier =
            Message::theirs(101, "Sarah", "the plan so far is in the pinned post", "17:32");
        let mut quote = quoting(105, "Sarah", "the plan so far is in the pinned post");
        quote.quoted_id = Some(105);
        let messages = vec![earlier, quote.clone()];
        assert_eq!(resolve_quote_target(&messages, &quote), None);
    }

    #[test]
    fn a_short_body_does_not_prefix_match_a_longer_excerpt() {
        // Regression: "ok" is a prefix of "ok sure", but the
        // short body is not distinctive enough to be the
        // message the longer excerpt quotes.
        let short = Message::theirs(101, "Sarah", "ok", "17:32");
        let quote = quoting(105, "Sarah", "ok sure");
        let messages = vec![short, quote.clone()];
        assert_eq!(resolve_quote_target(&messages, &quote), None);
    }

    #[test]
    fn a_short_excerpt_does_not_prefix_match_a_longer_body() {
        let original = Message::theirs(101, "Sarah", "ok sure, see you there", "17:32");
        let quote = quoting(105, "Sarah", "ok");
        let messages = vec![original, quote.clone()];
        assert_eq!(resolve_quote_target(&messages, &quote), None);
    }

    #[test]
    fn a_short_excerpt_contained_mid_body_does_not_match() {
        // The contains direction, not the prefix one: "in"
        // sits inside the body twice over (mid-word in
        // "pinned", mid-sentence before it), but a two-letter
        // excerpt is too common to name a message on its own,
        // so the length floor refuses it like any other
        // partial match.
        let original = Message::theirs(
            101,
            "Sarah",
            "the plan so far is in the pinned post",
            "17:32",
        );
        let quote = quoting(105, "Sarah", "in");
        let messages = vec![original, quote.clone()];
        assert_eq!(resolve_quote_target(&messages, &quote), None);
    }

    #[test]
    fn the_excerpt_cut_from_a_longer_body_resolves() {
        // The demo conversation's own shape: David quotes a
        // phrase from the middle of Sarah's longer message.
        let original = Message::theirs(
            101,
            "Sarah",
            "okay it's official, Christmas at the lake house is ON, the plan so far is in the pinned post",
            "17:32",
        );
        let quote = quoting(105, "Sarah", "the plan so far is in the pinned post");
        let messages = vec![original, quote.clone()];
        assert_eq!(resolve_quote_target(&messages, &quote), Some(101));
    }

    #[test]
    fn the_nearest_earlier_duplicate_wins() {
        let first = Message::theirs(101, "Sarah", "same words", "17:32");
        let second = Message::theirs(103, "Sarah", "same words", "17:40");
        let quote = quoting(105, "Sarah", "same words");
        let messages = vec![first, second, quote.clone()];
        assert_eq!(resolve_quote_target(&messages, &quote), Some(103));
    }

    #[test]
    fn a_later_message_is_never_the_target() {
        let quote = quoting(101, "Sarah", "same words");
        let later = Message::theirs(105, "Sarah", "same words", "17:44");
        let messages = vec![quote.clone(), later];
        assert_eq!(resolve_quote_target(&messages, &quote), None);
    }

    #[test]
    fn another_senders_identical_text_does_not_match() {
        let other = Message::theirs(101, "Mike", "same words", "17:32");
        let quote = quoting(105, "Sarah", "same words");
        let messages = vec![other, quote.clone()];
        assert_eq!(resolve_quote_target(&messages, &quote), None);
    }

    #[test]
    fn my_own_message_matches_under_the_you_label() {
        let mine = Message::mine(101, "Sure, this is my reply (local echo)", "17:32");
        let quote = quoting(105, "You", "Sure, this is my reply (local echo)");
        let messages = vec![mine, quote.clone()];
        assert_eq!(resolve_quote_target(&messages, &quote), Some(101));
    }

    #[test]
    fn a_truncated_excerpt_resolves_to_its_full_body() {
        let original =
            Message::theirs(101, "Sarah", "a long announcement about the hall booking", "17:32");
        let quote = quoting(105, "Sarah", "a long announcement about the hall");
        let messages = vec![original, quote.clone()];
        assert_eq!(resolve_quote_target(&messages, &quote), Some(101));
    }

    #[test]
    fn a_media_caption_is_the_quoted_text() {
        let mut photo = Message::theirs(101, "Sarah", "Photo", "17:32");
        photo.kind = MessageKind::Image {
            caption: "last christmas at the cabin".to_owned(),
            view_once: false,
        };
        let quote = quoting(105, "Sarah", "last christmas at the cabin");
        let messages = vec![photo, quote.clone()];
        assert_eq!(resolve_quote_target(&messages, &quote), Some(101));
    }

    #[test]
    fn an_unmatched_quote_resolves_to_nothing() {
        let other = Message::theirs(101, "Sarah", "unrelated words", "17:32");
        let quote = quoting(105, "Sarah", "the plan so far is in the pinned post");
        let messages = vec![other, quote.clone()];
        assert_eq!(resolve_quote_target(&messages, &quote), None);
    }
}

//! Conversation count edge-case tests, kept apart so
//! the model file stays under its fence.

use super::*;

#[test]
fn deleted_and_view_once_content_stays_out_of_counts_and_links() {
    let mut deleted_photo = Message::theirs(1, "Sarah", "", "10:00");
    deleted_photo.kind =
        MessageKind::Image { caption: "see https://example.com/gone".to_owned(), view_once: false };
    deleted_photo.deleted = true;
    let mut deleted_doc = Message::theirs(2, "Sarah", "https://example.com/doc", "10:01");
    deleted_doc.kind =
        MessageKind::Document { name: "gone.pdf".to_owned(), size_bytes: 1, page_count: None };
    deleted_doc.deleted = true;
    let mut sealed = Message::theirs(3, "Sarah", "", "10:02");
    sealed.kind = MessageKind::Video {
        caption: "see https://example.com/sealed".to_owned(),
        view_once: true,
        secs: 3,
    };
    let msgs = [deleted_photo, deleted_doc, sealed];
    // The view-once row itself is media; its caption link is not.
    assert_eq!(conversation_counts(&msgs), ConversationCounts { media: 1, links: 0, docs: 0 });
    assert!(gallery_links(&msgs).is_empty());
    assert!(gallery_docs(&msgs).is_empty());
}

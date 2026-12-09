//! Pure selection rules of the archive, tested directly
//! rather than through a stored row: which text of a
//! message the search index carries.

use super::*;

fn data(kind: backend::LiveMessageKind) -> MessageData {
    MessageData { kind: Some(kind), ..MessageData::default() }
}

fn media(media: backend::MediaKind, caption: &str) -> backend::LiveMessageKind {
    backend::LiveMessageKind::Media {
        media,
        caption: caption.to_owned(),
        seconds: 0,
        size_bytes: 0,
    }
}

#[test]
fn searchable_text_follows_the_visible_text_of_each_kind() {
    assert_eq!(searchable_text("hello", &MessageData::default()).as_deref(), Some("hello"));
    let text = data(backend::LiveMessageKind::Text);
    assert_eq!(searchable_text("hello", &text).as_deref(), Some("hello"));
    for kind in [backend::MediaKind::Photo, backend::MediaKind::Video] {
        let row = data(media(kind, "the caption"));
        assert_eq!(searchable_text("Photo", &row).as_deref(), Some("the caption"));
    }
    for kind in [backend::MediaKind::Voice, backend::MediaKind::Audio, backend::MediaKind::Sticker]
    {
        let row = data(media(kind, "0:42"));
        assert_eq!(searchable_text("Voice", &row), None, "{kind:?} carries no search text");
    }
    let unsupported = data(backend::LiveMessageKind::Unsupported("poll".into()));
    assert_eq!(searchable_text("Poll", &unsupported).as_deref(), Some("Poll"));
    let other = data(backend::LiveMessageKind::Other("contact".into()));
    assert_eq!(searchable_text("Contact", &other), None);
    let empty_caption = data(media(backend::MediaKind::Photo, ""));
    assert_eq!(searchable_text("Photo", &empty_caption).as_deref(), Some(""));
    assert_eq!(search_text_value("Photo", &empty_caption), "");
    let poll = data(backend::LiveMessageKind::Poll {
        question: "Lunch where?".into(),
        options: vec![("Canteen".into(), 2)],
        multiple: false,
        my_votes: Vec::new(),
        correct: None,
    });
    assert_eq!(searchable_text("Lunch where?", &poll), None);
    let event = data(backend::LiveMessageKind::Event {
        name: "Standup".into(),
        description: "Daily sync".into(),
        start_time: 1_700_000_000,
        end_time: 0,
        location: String::new(),
        join_link: String::new(),
        scheduled_call: false,
        extra_guests: false,
        canceled: false,
        my_rsvp: None,
        going: 0,
        maybe: 0,
        not_going: 0,
    });
    assert_eq!(searchable_text("Standup", &event), None);
    let notice = data(backend::LiveMessageKind::Notice(backend::LiveNoticeKind::Encryption));
    assert_eq!(searchable_text("Messages are end-to-end encrypted", &notice), None);
    let unavailable = data(backend::LiveMessageKind::Unavailable);
    assert_eq!(searchable_text("Waiting for this message", &unavailable), None);
}

#[test]
fn a_document_searches_by_its_name_with_a_plain_fallback() {
    let mut named = data(media(backend::MediaKind::Document, "quarterly numbers"));
    named.document_name = Some("Report.PDF".into());
    assert_eq!(searchable_text("ignored body", &named).as_deref(), Some("Report.PDF"));
    assert_eq!(search_text_value("ignored body", &named), "report.pdf");
    let mut empty = data(media(backend::MediaKind::Document, "caption"));
    empty.document_name = Some(String::new());
    assert_eq!(searchable_text("body", &empty).as_deref(), Some("Document"));
    let nameless = data(media(backend::MediaKind::Document, "caption"));
    assert_eq!(searchable_text("body", &nameless).as_deref(), Some("Document"));
}

#[test]
fn search_text_value_lowercases_and_empties_unsearchable_rows() {
    assert_eq!(search_text_value("HeLLo Äpfel", &MessageData::default()), "hello äpfel");
    let voice = data(media(backend::MediaKind::Voice, "0:42"));
    assert_eq!(search_text_value("Voice", &voice), "");
}

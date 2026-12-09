//! Tests for the conversation stream (split from stream.rs).
use super::{
    assign_sender_colors, clock_minutes, mention_display_spans, prepass_fold, presentation_engages,
    quote_target_missing, quoted_media_message, scroll_gesture_active, substitute_mentions,
    time_chip_between,
};
use core::model::Message;
use core::theme::Tokens;

#[test]
fn sender_colors_never_collide_inside_one_conversation() {
    // Mike and Emma are a collision pair: their
    // name byte sums land on the same palette entry under
    // the old per-name hash. Assigned per conversation in
    // first-appearance order, they must differ.
    let t = Tokens::dark();
    let map = assign_sender_colors(["Mike", "Emma", "Sarah", "Mike"].into_iter(), t);
    assert_eq!(map.len(), 3, "repeat senders keep their first color");
    assert_ne!(map["Mike"], map["Emma"]);
    assert_ne!(map["Emma"], map["Sarah"]);
    assert_ne!(map["Mike"], map["Sarah"]);
}

/// Mentions render the person's name when the directory
/// knows it, the formatted number for a phone-form mention
/// without a name, and a masked span for a LID nothing can
/// name: a raw LID never paints. A shorter mention never
/// rewrites a longer one.
#[test]
fn mentions_substitute_names_then_numbers() {
    let mut names = std::collections::HashMap::new();
    names.insert("31525865312407@lid".to_owned(), "Alexander Exampleton".to_owned());
    let body = "halo @31525865312407 dan @6281234567890 cc @999";
    let mentions = vec![
        "31525865312407@lid".to_owned(),
        "6281234567890@s.whatsapp.net".to_owned(),
        "999@lid".to_owned(),
    ];
    assert_eq!(
        substitute_mentions(body, &mentions, &names),
        "halo @Alexander Exampleton dan @+6281234567890 cc @••••••"
    );
    // Prefix safety: 6281 is a prefix of 6281234567890; the
    // longer span is replaced first and stays intact.
    let mentions = vec!["6281@lid".to_owned(), "6281234567890@s.whatsapp.net".to_owned()];
    assert_eq!(
        substitute_mentions("ping @6281234567890", &mentions, &names),
        "ping @+6281234567890"
    );
}

/// The spans handed to the paint layer are exactly the
/// texts the substitution put into the body, longest
/// first: the evidence message resolves two multi-word
/// names (suffix and punctuation included) and one
/// number-form mention the directory cannot name, which
/// falls back to the formatted number.
#[test]
fn mention_spans_carry_full_names_and_number_fallback() {
    let mut names = std::collections::HashMap::new();
    names.insert("6281111111111@s.whatsapp.net".to_owned(), "Alexander Exampleton".to_owned());
    names.insert("6282222222222@s.whatsapp.net".to_owned(), "Samantha Exampleton".to_owned());
    let mentions = vec![
        "6281111111111@s.whatsapp.net".to_owned(),
        "6283333333333@s.whatsapp.net".to_owned(),
        "6282222222222@s.whatsapp.net".to_owned(),
    ];
    let body = "@6281111111111 @6283333333333 @6282222222222 wokk";
    assert_eq!(
        substitute_mentions(body, &mentions, &names),
        "@Alexander Exampleton @+6283333333333 @Samantha Exampleton wokk"
    );
    assert_eq!(
        mention_display_spans(&mentions, &names),
        vec![
            "@Alexander Exampleton".to_owned(),
            "@Samantha Exampleton".to_owned(),
            "@+6283333333333".to_owned(),
        ]
    );
}

/// A number-form mention of a participant the identity
/// book DOES know resolves to that display name (span
/// included), never to the raw number: the number fallback
/// is only for participants the book cannot name.
#[test]
fn mention_spans_resolve_known_number_to_display_name() {
    let mut names = std::collections::HashMap::new();
    names.insert("6283333333333@s.whatsapp.net".to_owned(), "Josephine Exampleton".to_owned());
    let mentions = vec!["6283333333333@s.whatsapp.net".to_owned()];
    assert_eq!(
        substitute_mentions("@6283333333333 WOKKK", &mentions, &names),
        "@Josephine Exampleton WOKKK"
    );
    assert_eq!(mention_display_spans(&mentions, &names), vec!["@Josephine Exampleton".to_owned()]);
}

/// The pre-pass memo key must be stable for an unchanged
/// conversation and must move when any input the tables
/// read changes, including a same-length edit in the
/// middle (same count, same first and last IDs), which
/// the explicit key fields alone cannot see.
#[test]
fn prepass_fold_is_stable_and_detects_middle_edits() {
    let jids = std::collections::HashMap::new();
    let convo = vec![
        Message::theirs(1, "Ana", "hello", "10:00"),
        Message::mine(2, "middle body", "10:01"),
        Message::theirs(3, "Ana", "bye", "10:02"),
    ];
    let base = prepass_fold(&convo, &jids, None, 7);
    assert_eq!(base, prepass_fold(&convo, &jids, None, 7), "unchanged input, same key");
    let mut edited = convo.clone();
    edited[1].body = "middle EDIT".to_owned();
    assert_ne!(base, prepass_fold(&edited, &jids, None, 7), "a middle edit moves the key");
    assert_ne!(base, prepass_fold(&convo, &jids, None, 8), "another chat moves the key");
    let mut appended = convo.clone();
    appended.push(Message::mine(4, "more", "10:03"));
    assert_ne!(base, prepass_fold(&appended, &jids, None, 7), "an append moves the key");
}

#[test]
fn scroll_gesture_gate_reads_each_evidence_source() {
    // A quiet frame: no correction stands down.
    assert!(!scroll_gesture_active(0.0, false, 0.0));
    assert!(!scroll_gesture_active(0.0, false, 0.5));
    // Any one source marks the gesture: a smoothed delta,
    // a wheel event, or a coasting velocity past the
    // epsilon, in either direction.
    assert!(scroll_gesture_active(-12.0, false, 0.0));
    assert!(scroll_gesture_active(0.0, true, 0.0));
    assert!(scroll_gesture_active(0.0, false, 42.0));
    assert!(scroll_gesture_active(0.0, false, -42.0));
}

#[test]
fn presentation_engages_only_at_the_bottom_of_a_focused_window() {
    // The ordinary open: newest messages presented in the
    // window the user is looking at.
    assert!(presentation_engages(true, true));
    // Presented scrolled up: the newest are not on screen.
    assert!(!presentation_engages(false, true));
    // Left open in a background window: nothing is read.
    assert!(!presentation_engages(true, false));
    assert!(!presentation_engages(false, false));
}

fn media_quoting(id: u64, quoted_id: Option<u64>, sender: &str, excerpt: &str) -> Message {
    let mut msg = Message::theirs(id, "David", "the reply itself", "17:44");
    msg.quoted_sender = Some(sender.to_owned());
    msg.quoted_body = Some(excerpt.to_owned());
    msg.quoted_id = quoted_id;
    msg
}

#[test]
fn quoted_media_resolution_finds_a_photo_target() {
    let mut photo = Message::theirs(101, "Sarah", "", "17:32");
    photo.kind = core::model::MessageKind::Image {
        caption: "last christmas at the cabin".to_owned(),
        view_once: false,
    };
    let quote = media_quoting(105, Some(101), "Sarah", "last christmas at the cabin");
    let messages = vec![photo, quote.clone()];
    let found = quoted_media_message(&messages, &quote).expect("the photo is the target");
    assert_eq!(found.id, 101);
    assert!(!quote_target_missing(&messages, &quote));
}

#[test]
fn quoted_media_resolution_finds_a_video_target_by_excerpt() {
    let mut video = Message::theirs(101, "Sarah", "", "17:32");
    video.kind = core::model::MessageKind::Video {
        caption: "the dock at golden hour".to_owned(),
        view_once: false,
        secs: 34,
    };
    let quote = media_quoting(105, None, "Sarah", "the dock at golden hour");
    let messages = vec![video, quote.clone()];
    let found = quoted_media_message(&messages, &quote).expect("the video is the target");
    assert_eq!(found.id, 101);
}

#[test]
fn quoted_media_resolution_ignores_a_text_target() {
    let text = Message::theirs(101, "Sarah", "plain words", "17:32");
    let quote = media_quoting(105, Some(101), "Sarah", "plain words");
    let messages = vec![text, quote.clone()];
    assert!(quoted_media_message(&messages, &quote).is_none());
    assert!(!quote_target_missing(&messages, &quote), "the text target is in the window");
}

#[test]
fn quoted_media_resolution_reports_a_target_outside_the_window() {
    // The carried ID names a photo that the retained
    // window does not hold: no thumbnail can resolve
    // yet, and the missing check is what makes the draw
    // page the archive in for it.
    let quote = media_quoting(105, Some(101), "Sarah", "last christmas at the cabin");
    let messages = vec![quote.clone()];
    assert!(quoted_media_message(&messages, &quote).is_none());
    assert!(quote_target_missing(&messages, &quote));
}

#[test]
fn a_self_refused_quote_does_not_page_the_archive() {
    // A quote naming itself is refused outright: it names
    // no target, so no thumbnail is at stake and the draw
    // must not spend the archive page on it.
    let quote = media_quoting(105, Some(105), "Sarah", "last christmas at the cabin");
    let messages = vec![quote.clone()];
    assert!(!quote_target_missing(&messages, &quote));
}

#[test]
fn an_unresolvable_text_quote_does_not_page_the_archive() {
    // No message in the window matches the excerpt, and
    // the quote carries no ID naming one outside it: a
    // text quote with nothing to thumbnail must not page
    // the archive in either.
    let quote = media_quoting(105, None, "Sarah", "words no message carries");
    let messages = vec![quote.clone()];
    assert!(!quote_target_missing(&messages, &quote));
}

#[test]
fn clock_minutes_parses_the_stream_clock() {
    assert_eq!(clock_minutes("17:44"), Some(17 * 60 + 44));
    assert_eq!(clock_minutes("0:00"), Some(0));
    assert_eq!(clock_minutes("23:59"), Some(23 * 60 + 59));
    assert_eq!(clock_minutes("…"), None);
    assert_eq!(clock_minutes("24:00"), None);
    // Lenient about unpadded parts: "9:5" is 9:05.
    assert_eq!(clock_minutes("9:5"), Some(9 * 60 + 5));
}

#[test]
fn time_chip_appears_after_a_real_pause_only() {
    let earlier = Message::mine(1, String::new(), "17:10");
    let later = Message::mine(2, String::new(), "17:41");
    assert!(time_chip_between(&earlier, &later), "31 minutes apart");
    let soon = Message::mine(3, String::new(), "17:20");
    assert!(!time_chip_between(&earlier, &soon), "10 minutes apart");
    let midnight_next = Message::mine(4, String::new(), "0:05");
    assert!(time_chip_between(&earlier, &midnight_next), "wraps past midnight");
    let echo = Message::mine(5, String::new(), "…");
    assert!(!time_chip_between(&earlier, &echo), "unparseable clock");
}

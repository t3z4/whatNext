//! Tests for the communities panel (split from communities.rs).
use super::{
    community_query::collapsed_description, joinable_member_line, member_count_from_subtitle,
    DESC_COLLAPSED_CHARS,
};

#[test]
fn short_description_is_unchanged() {
    assert_eq!(collapsed_description("A small community."), "A small community.");
    assert_eq!(collapsed_description(""), "");
}

#[test]
fn member_count_from_subtitle_counts_named_plus_extra() {
    assert_eq!(member_count_from_subtitle("Members, Sarah, Mike, +84"), Some(86));
    assert_eq!(member_count_from_subtitle("Members, David, Emma, +42"), Some(44));
    assert_eq!(member_count_from_subtitle("Members, Solo"), Some(1));
}

#[test]
fn member_count_from_subtitle_rejects_other_shapes() {
    assert_eq!(member_count_from_subtitle(""), None);
    assert_eq!(member_count_from_subtitle("Members"), None);
    assert_eq!(member_count_from_subtitle("Members, A, +x"), None);
    assert_eq!(member_count_from_subtitle("Members, A, "), None);
    assert_eq!(member_count_from_subtitle("Sarah, Mike, +84"), None);
}

#[test]
fn joinable_member_line_uses_the_demo_member_list() {
    let groups = core::model::demo_community_other_groups(1);
    assert_eq!(joinable_member_line(&groups[0]), "86 members");
    assert_eq!(joinable_member_line(&groups[1]), "44 members");
}

#[test]
fn joinable_member_line_uses_the_live_server_count() {
    // A live subgroup chat carries no subtitle and no
    // preview sender; the server count sits in the preview
    // slot. The demo fixture stands in for that shape with
    // its own fields cleared.
    let mut chat = core::model::demo_community_other_groups(1).remove(0);
    chat.subtitle = String::new();
    chat.preview = "267 members".to_owned();
    chat.preview_sender = None;
    assert_eq!(joinable_member_line(&chat), "267 members");
}

#[test]
fn joinable_member_line_is_empty_when_the_count_is_unknown() {
    let mut chat = core::model::demo_community_other_groups(1).remove(0);
    chat.subtitle = String::new();
    chat.preview = String::new();
    chat.preview_sender = None;
    assert_eq!(joinable_member_line(&chat), "");
}

#[test]
fn exactly_at_limit_description_is_unchanged() {
    let desc = "a".repeat(DESC_COLLAPSED_CHARS);
    assert_eq!(collapsed_description(&desc), desc);
}

#[test]
fn long_description_is_truncated_with_ellipsis() {
    let desc = "a".repeat(DESC_COLLAPSED_CHARS + 40);
    let out = collapsed_description(&desc);
    assert_eq!(out, format!("{}...", "a".repeat(DESC_COLLAPSED_CHARS)));
}

#[test]
fn truncation_never_splits_a_cluster() {
    // A ZWJ family emoji straddling the cut goes whole or
    // not at all; the raw char take left a dangling joiner.
    let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
    let desc = format!("{}{family}{}", "a".repeat(136), "b".repeat(50));
    assert_eq!(collapsed_description(&desc), format!("{}...", "a".repeat(136)));
    // A flag is a regional-indicator pair: half a flag is
    // not a flag.
    let flag = "\u{1f1ee}\u{1f1e9}";
    let desc = format!("{}{flag}{}", "a".repeat(139), "b".repeat(50));
    assert_eq!(collapsed_description(&desc), format!("{}...", "a".repeat(139)));
}

#[test]
fn truncation_cuts_on_a_char_boundary() {
    // Multi-byte characters: the cut must land on a char
    // boundary, never inside a character.
    let desc = "é".repeat(DESC_COLLAPSED_CHARS + 10);
    let out = collapsed_description(&desc);
    assert_eq!(out, format!("{}...", "é".repeat(DESC_COLLAPSED_CHARS)));
}

#[test]
fn truncation_lands_on_a_word_boundary() {
    // Ten-letter words separated by spaces: the raw char cut
    // would land inside the thirteenth word, so the collapsed
    // text backs up to the end of the twelfth word instead.
    let desc = ["abcdefghij"; 20].join(" ");
    let out = collapsed_description(&desc);
    let words = ["abcdefghij"; 12].join(" ");
    assert_eq!(out, format!("{words}..."));
}

#[test]
fn truncation_trims_trailing_space_before_the_ellipsis() {
    let mut desc = "a".repeat(DESC_COLLAPSED_CHARS - 1);
    desc.push(' ');
    desc.push_str(&"b".repeat(20));
    let out = collapsed_description(&desc);
    assert_eq!(out, format!("{}...", "a".repeat(DESC_COLLAPSED_CHARS - 1)));
}

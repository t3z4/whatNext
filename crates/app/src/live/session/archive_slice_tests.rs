//! The staged apply's slice boundary arithmetic:
//! a slice seeds the rest of a small chat, never more than
//! the cap in total, and nothing once the cap is spent.

use super::{archive_slice_len, ARCHIVE_SLICE_MESSAGE_CAP};

#[test]
fn an_empty_chat_seeds_nothing() {
    assert_eq!(archive_slice_len(0, 0), 0);
}

#[test]
fn a_chat_within_the_cap_seeds_in_one_slice() {
    assert_eq!(archive_slice_len(3, 0), 3);
    assert_eq!(archive_slice_len(ARCHIVE_SLICE_MESSAGE_CAP, 0), ARCHIVE_SLICE_MESSAGE_CAP);
}

#[test]
fn a_large_chat_is_capped() {
    assert_eq!(archive_slice_len(ARCHIVE_SLICE_MESSAGE_CAP + 1, 0), ARCHIVE_SLICE_MESSAGE_CAP);
    assert_eq!(archive_slice_len(usize::MAX, 0), ARCHIVE_SLICE_MESSAGE_CAP);
}

#[test]
fn messages_seeded_earlier_in_the_slice_consume_the_cap() {
    assert_eq!(archive_slice_len(100, ARCHIVE_SLICE_MESSAGE_CAP - 40), 40);
    assert_eq!(archive_slice_len(10, ARCHIVE_SLICE_MESSAGE_CAP - 40), 10);
}

#[test]
fn a_spent_cap_seeds_nothing_more() {
    assert_eq!(archive_slice_len(100, ARCHIVE_SLICE_MESSAGE_CAP), 0);
    assert_eq!(archive_slice_len(100, ARCHIVE_SLICE_MESSAGE_CAP + 5), 0);
}

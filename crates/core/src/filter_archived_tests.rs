//! Archived-chat filter tests, split out of `filter.rs`.

use super::*;
use crate::model::demo_chats;

#[test]
fn archived_chats_only_show_under_the_archived_filter() {
    let mut chats = demo_chats();
    chats[1].archived = true;
    let all = filter_chats(&chats, ChatFilter::All, "");
    assert!(!all.iter().any(|c| c.id == chats[1].id));
    let unread = filter_chats(&chats, ChatFilter::Unread, "");
    assert!(!unread.iter().any(|c| c.id == chats[1].id));
    let archived = filter_chats(&chats, ChatFilter::Archived, "");
    assert_eq!(archived.len(), 1);
    assert_eq!(archived[0].id, chats[1].id);
}

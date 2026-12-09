use super::*;
use crate::model::demo_chats;

#[test]
fn folded_search_matches_the_lowercase_definition() {
    // The ASCII fast path and the Unicode fallback must agree
    // with the old definition: lowercase both sides, substring.
    let cases: [(&str, &str, bool); 10] = [
        ("Hello World", "hello", true),
        ("Hello World", "WORLD", true),
        ("Hello World", "mars", false),
        ("plain", "", true),
        ("", "x", false),
        ("Résumé Café", "café", true),
        ("Résumé Café", "RÉSUMÉ", true),
        ("Straße", "strasse", false),
        ("İSTANBUL", "istanbul", false),
        ("MixedCASE Text", "case tex", true),
    ];
    for (haystack, raw_needle, expected) in cases {
        let needle = raw_needle.trim().to_lowercase();
        assert_eq!(
            contains_folded(haystack, &needle),
            haystack.to_lowercase().contains(&needle),
            "definition agreement for {haystack:?} / {raw_needle:?}"
        );
        assert_eq!(contains_folded(haystack, &needle), expected, "{haystack:?} / {raw_needle:?}");
    }
}

#[test]
fn channel_chats_live_only_in_the_channels_filter() {
    let mut chats = demo_chats();
    let target = chats.iter_mut().find(|c| c.kind != ChatKind::Channel).unwrap();
    target.kind = ChatKind::Channel;
    target.unread = 7;
    target.favorite = true;
    let channel_id = target.id;
    let channel = chats.iter().find(|c| c.id == channel_id).unwrap().clone();
    // The Channels preset admits it; every other chat-list
    // preset hides it, including the ones its own fields
    // (unread, favorite) would otherwise pass.
    assert!(ChatFilter::Channels.matches(&channel));
    for filter in [
        ChatFilter::All,
        ChatFilter::Unread,
        ChatFilter::Private,
        ChatFilter::Favorites,
        ChatFilter::Groups,
    ] {
        assert!(!filter.matches(&channel), "{filter:?} must hide a channel chat");
    }
    // The state folders still own it in their states.
    let mut archived = channel.clone();
    archived.archived = true;
    assert!(ChatFilter::Archived.matches(&archived));
    assert!(!ChatFilter::Channels.matches(&archived));
    let mut locked = channel.clone();
    locked.locked = true;
    assert!(ChatFilter::Locked.matches(&locked));
    assert!(!ChatFilter::Channels.matches(&locked));
    // Channel unread posts stay out of the Chats badge.
    let baseline: u32 = chats
        .iter()
        .filter(|c| c.id != channel_id && !c.locked && c.kind != ChatKind::Channel)
        .map(|c| c.unread)
        .sum();
    assert_eq!(total_unread(&chats), baseline);
    // Non-channel chats are unaffected by the channel rule.
    let dm = chats.iter().find(|c| c.kind == ChatKind::Dm).unwrap();
    assert!(ChatFilter::All.matches(dm));
    assert!(!ChatFilter::Channels.matches(dm));
}

#[test]
fn channels_have_unread_answers_only_for_live_unread_channels() {
    let mut chats = demo_chats();
    for chat in &mut chats {
        chat.unread = 0;
    }
    assert!(!channels_have_unread(&chats));
    // An unread direct chat never lights the channel signal.
    let dm = chats.iter_mut().find(|c| c.kind == ChatKind::Dm).unwrap();
    dm.unread = 3;
    assert!(!channels_have_unread(&chats));
    // A live channel with unread posts does.
    let channel = chats.iter_mut().find(|c| c.kind != ChatKind::Dm).unwrap();
    channel.kind = ChatKind::Channel;
    channel.unread = 2;
    channel.muted = false;
    channel.archived = false;
    channel.locked = false;
    assert!(channels_have_unread(&chats));
    // Muted, archived and locked channels stay quiet: the
    // user has already put each of those out of the way.
    for quiet in ["muted", "archived", "locked"] {
        let mut chats = chats.clone();
        let channel = chats.iter_mut().find(|c| c.kind == ChatKind::Channel).unwrap();
        match quiet {
            "muted" => channel.muted = true,
            "archived" => channel.archived = true,
            _ => channel.locked = true,
        }
        assert!(!channels_have_unread(&chats), "{quiet} channel must stay quiet");
    }
}

#[test]
fn locked_chats_live_only_in_the_locked_filter() {
    let mut chats = demo_chats();
    let target = chats.iter_mut().find(|c| !c.archived).unwrap();
    target.locked = true;
    target.unread = 5;
    let locked_id = target.id;
    // The folder admits it; every other filter hides it.
    assert!(ChatFilter::Locked.matches(chats.iter().find(|c| c.id == locked_id).unwrap()));
    for filter in [
        ChatFilter::All,
        ChatFilter::Unread,
        ChatFilter::Private,
        ChatFilter::Favorites,
        ChatFilter::Groups,
        ChatFilter::Channels,
        ChatFilter::Archived,
    ] {
        assert!(
            !filter.matches(chats.iter().find(|c| c.id == locked_id).unwrap()),
            "{filter:?} must hide a locked chat"
        );
    }
    // The badge total excludes the locked chat's unread
    // (and the channels, which never count toward it),
    // and the folder count sees exactly it.
    let baseline: u32 = chats
        .iter()
        .filter(|c| c.id != locked_id && !c.locked && c.kind != ChatKind::Channel)
        .map(|c| c.unread)
        .sum();
    assert_eq!(total_unread(&chats), baseline);
    assert_eq!(locked_count(&chats), 1);
    // Both archived and locked: the folder owns it.
    let both = chats.iter_mut().find(|c| c.id == locked_id).unwrap();
    both.archived = true;
    assert!(ChatFilter::Locked.matches(both));
    assert!(!ChatFilter::Archived.matches(both));
}

#[test]
fn search_matches_visible_text_only() {
    use crate::model::{Message, MessageKind};
    let mut text = Message::theirs(1, "Ana", "The report is ready", "10:00");
    assert!(message_text_matches(&text, "REPORT"), "case-insensitive substring");
    assert!(!message_text_matches(&text, "invoice"));
    assert!(!message_text_matches(&text, "  "), "an empty query matches nothing");
    // A photo's caption is its searchable text.
    text.kind = MessageKind::Image { caption: "report cover".to_owned(), view_once: false };
    text.body = "Photo".to_owned();
    assert!(message_text_matches(&text, "report"));
    assert!(!message_text_matches(&text, "photo"), "the kind label is not content");
    // A view-once caption is sealed: never a match.
    text.kind = MessageKind::Image { caption: "report cover".to_owned(), view_once: true };
    assert!(!message_text_matches(&text, "report"));
    // A document matches by file name.
    text.kind = MessageKind::Document {
        name: "report.pdf".to_owned(),
        size_bytes: 12 * 1024,
        page_count: None,
    };
    assert!(message_text_matches(&text, "report"));
    // A deleted message never matches.
    text.deleted = true;
    assert!(!message_text_matches(&text, "report"));
}

#[test]
fn date_jump_lands_on_the_first_message_of_the_day_or_after() {
    use crate::model::Message;
    let today = civil_day_ordinal(2026, 11, 23);
    let mut msgs: Vec<Message> = Vec::new();
    for (i, day) in
        ["20 November 2026", "20 November 2026", "22 November 2026", "Today"].iter().enumerate()
    {
        let mut m = Message::theirs(i as u64 + 1, "Ana", "x", "10:00");
        m.day = (*day).to_owned();
        msgs.push(m);
    }
    // Exact day: its first message.
    assert_eq!(jump_to_date_index(&msgs, civil_day_ordinal(2026, 11, 20), today), Some(0));
    // A day with no messages: the next day that has some.
    assert_eq!(jump_to_date_index(&msgs, civil_day_ordinal(2026, 11, 21), today), Some(2));
    // Before the archive: the oldest message.
    assert_eq!(jump_to_date_index(&msgs, civil_day_ordinal(2026, 11, 1), today), Some(0));
    // After the archive: the newest message.
    assert_eq!(jump_to_date_index(&msgs, civil_day_ordinal(2027, 1, 1), today), Some(3));
    // Today resolves through the relative label.
    assert_eq!(jump_to_date_index(&msgs, today, today), Some(3));
    // Empty conversation: no landing.
    assert_eq!(jump_to_date_index(&[], today, today), None);
}

#[test]
fn counts_format_exact_below_a_thousand_and_compact_above() {
    assert_eq!(format_count(0), "0");
    assert_eq!(format_count(7), "7");
    assert_eq!(format_count(999), "999");
    assert_eq!(format_count(1_000), "1K+");
    assert_eq!(format_count(2_075), "2K+");
    assert_eq!(format_count(999_999), "999K+");
    assert_eq!(format_count(1_000_000), "1M+");
    assert_eq!(format_count(2_500_000), "2M+");
}

#[test]
fn pinned_comes_first() {
    let chats = demo_chats();
    let out = filter_chats(&chats, ChatFilter::All, "");
    assert!(out[0].pinned);
    // The All list carries every chat except the channels,
    // which live under their own preset.
    assert_eq!(out.len(), chats.iter().filter(|c| c.kind != ChatKind::Channel).count());
}

#[test]
fn unread_filter_only_keeps_unread() {
    let chats = demo_chats();
    let out = filter_chats(&chats, ChatFilter::Unread, "");
    assert!(!out.is_empty());
    assert!(out.iter().all(|c| c.unread > 0));
}

#[test]
fn rail_views_are_presets() {
    let chats = demo_chats();
    let groups = filter_chats(&chats, ChatFilter::Groups, "");
    assert!(groups.iter().all(|c| c.kind == ChatKind::Group));
    let channels = filter_chats(&chats, ChatFilter::Channels, "");
    assert!(channels.iter().all(|c| c.kind == ChatKind::Channel));
    let private = filter_chats(&chats, ChatFilter::Private, "");
    assert!(private.iter().all(|c| c.kind == ChatKind::Dm));
}

#[test]
fn search_matches_title_preview_and_sender() {
    let chats = demo_chats();
    assert_eq!(filter_chats(&chats, ChatFilter::All, "handover").len(), 1);
    assert_eq!(filter_chats(&chats, ChatFilter::All, "ETHAN").len(), 1);
    assert_eq!(filter_chats(&chats, ChatFilter::All, "yoga").len(), 1);
    assert!(filter_chats(&chats, ChatFilter::All, "no-such-chat").is_empty());
}

#[test]
fn search_matches_words_in_any_order_across_fields() {
    let chats = demo_chats();
    // Word order does not matter inside the title.
    let found = filter_chats(&chats, ChatFilter::All, "johnson mike");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].title, "Mike Johnson");
    // One word from the title, one from the preview.
    let found = filter_chats(&chats, ChatFilter::All, "handover sarah");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].title, "Sarah Miller");
    // Every word must land somewhere: a word no field
    // carries keeps the chat out.
    assert!(filter_chats(&chats, ChatFilter::All, "mike yoga").is_empty());
    // Extra spacing between words changes nothing.
    assert_eq!(filter_chats(&chats, ChatFilter::All, "  mike   johnson ").len(), 1);
}

/// A title query on the plain list finds archived chats
/// (PR #233 follow-up, CodeRabbit 6203168273): the Archived
/// panel carries no search control, matching native, so the
/// plain-list search is the one path that can find an
/// archived chat by title. The native rule is WA Web's: a
/// typed query with no kind filter matches archived chats
/// by title, while the unsearched list still hides them and
/// kind-filtered search still does. Locked chats and
/// channels stay out of the plain search in every case.
#[test]
fn plain_list_search_finds_archived_chats_by_title() {
    let mut chats = demo_chats();
    let mike = chats
        .iter_mut()
        .find(|c| c.title == "Mike Johnson")
        .expect("the demo roster carries Mike Johnson");
    mike.archived = true;
    // The unsearched plain list still hides archived chats.
    assert!(
        filter_chats(&chats, ChatFilter::All, "").iter().all(|c| c.title != "Mike Johnson"),
        "an unsearched All list must not surface archived chats"
    );
    // A title query on the plain list surfaces the archived chat.
    let found = filter_chats(&chats, ChatFilter::All, "mike");
    assert!(
        found.iter().any(|c| c.title == "Mike Johnson"),
        "a plain-list title query must find the archived chat, got {:?}",
        found.iter().map(|c| c.title.as_str()).collect::<Vec<_>>()
    );
    // A kind-filtered search still hides archived chats.
    assert!(
        filter_chats(&chats, ChatFilter::Unread, "mike").iter().all(|c| c.title != "Mike Johnson"),
        "a kind-filtered search must not surface archived chats"
    );
    assert!(
        filter_chats(&chats, ChatFilter::Favorites, "mike")
            .iter()
            .all(|c| c.title != "Mike Johnson"),
        "a kind-filtered search must not surface archived chats"
    );
    // Locked chats stay out of the plain search even archived.
    let mut locked = chats.clone();
    locked
        .iter_mut()
        .find(|c| c.title == "Mike Johnson")
        .expect("the demo roster carries Mike Johnson")
        .locked = true;
    assert!(
        filter_chats(&locked, ChatFilter::All, "mike").iter().all(|c| c.title != "Mike Johnson"),
        "a locked chat must stay out of the plain search"
    );
    // An archived channel stays out too: channels live under
    // their own preset, never in the plain search.
    let mut channelled = chats.clone();
    let mike_channel = channelled
        .iter_mut()
        .find(|c| c.title == "Mike Johnson")
        .expect("the demo roster carries Mike Johnson");
    mike_channel.kind = ChatKind::Channel;
    assert!(
        filter_chats(&channelled, ChatFilter::All, "mike")
            .iter()
            .all(|c| c.title != "Mike Johnson"),
        "an archived channel must stay out of the plain search"
    );
}

/// Two wire-maximum counts must saturate the total,
/// not overflow it.
#[test]
fn total_unread_saturates_over_two_max_counts() {
    let mut chats = demo_chats();
    for c in &mut chats {
        c.unread = 0;
    }
    chats[0].unread = u32::MAX;
    chats[1].unread = u32::MAX;
    chats[0].locked = false;
    chats[1].locked = false;
    chats[0].kind = ChatKind::Dm;
    chats[1].kind = ChatKind::Dm;
    assert_eq!(total_unread(&chats), u32::MAX);
}

#[test]
fn total_unread_sums() {
    let chats = demo_chats();
    // The Chats badge total: every chat's unread except
    // the channels, whose posts count on their own surface.
    let manual: u32 = chats.iter().filter(|c| c.kind != ChatKind::Channel).map(|c| c.unread).sum();
    assert_eq!(total_unread(&chats), manual);
    assert!(manual > 0);
}

#[test]
fn archived_unread_count_only_counts_archived_with_unread() {
    let mut chats = demo_chats();
    assert_eq!(archived_unread_count(&chats), 0);
    // Archive a chat with unread and one without.
    for c in &mut chats {
        if c.id == 4 {
            c.archived = true; // unread 2
        }
        if c.id == 11 {
            c.archived = true; // unread 0
        }
    }
    assert_eq!(archived_unread_count(&chats), 1);
}

#[test]
fn archived_unread_count_hides_locked_chats() {
    let mut chats = demo_chats();
    for c in &mut chats {
        c.archived = false;
        c.locked = false;
        c.unread = 0;
    }
    chats[0].archived = true;
    chats[0].unread = 3;
    chats[1].archived = true;
    chats[1].locked = true;
    chats[1].unread = 5;
    assert_eq!(archived_unread_count(&chats), 1);
}

#[test]
fn starred_sort_ignores_impossible_day_and_clock_labels() {
    let mut chats = demo_chats();
    chats.truncate(1);
    let mut impossible = crate::model::Message::theirs(1, "Ana", "x", "99:99");
    impossible.starred = true;
    impossible.day = "31 February 2026".to_owned();
    let mut leap = crate::model::Message::theirs(2, "Ana", "y", "00:01");
    leap.starred = true;
    leap.day = "29 February 2024".to_owned();
    let mut not_leap = crate::model::Message::theirs(3, "Ana", "z", "23:59");
    not_leap.starred = true;
    not_leap.day = "29 February 2026".to_owned();
    chats[0].messages = vec![impossible, not_leap, leap];
    let starred = starred_messages(&chats);
    // The one real date ranks first; impossible labels sort
    // as the oldest day instead of a neighbouring real date.
    assert_eq!(starred[0].2.id, 2);
    assert_eq!(message_day_ordinal(&chats[0].messages[0], 20_000), None);
    assert!(message_day_ordinal(&chats[0].messages[2], 20_000).is_some());
}

#[test]
fn starred_messages_flat_newest_first_across_chats() {
    let mut chats = demo_chats();
    for c in &mut chats {
        c.messages = crate::model::demo_messages_for(c.id);
    }
    // Star one message in each of chats 1, 2 and 3: 102 is
    // Yesterday 17:35, 3003 is Today 17:05, 2003 is Today
    // 17:48 (the demo sets chat 1's early days to Yesterday
    // and leaves the other chats' days empty, which the day
    // label resolves to Today).
    for c in &mut chats {
        for m in &mut c.messages {
            if matches!(m.id, 102 | 2003 | 3003) {
                m.starred = true;
            }
        }
    }
    let out = starred_messages(&chats);
    assert_eq!(out.len(), 3);
    // One flat chronological list, newest first, not grouped
    // by chat: today's later clock beats today's earlier one,
    // and both beat yesterday's.
    assert_eq!(out[0].2.id, 2003);
    assert_eq!(out[1].2.id, 3003);
    assert_eq!(out[2].2.id, 102);
    // The triples still carry their source chat.
    assert_eq!(out[0].0, 2);
    assert_eq!(out[1].0, 3);
    assert_eq!(out[2].0, 1);
    // Unstarred messages are skipped.
    assert!(out.iter().all(|(_, _, m)| m.starred));
}

#[test]
fn starred_messages_orders_full_date_labels_by_calendar() {
    let mut chats = demo_chats();
    for c in &mut chats {
        c.messages = crate::model::demo_messages_for(c.id);
    }
    // Give the starred messages full-date day labels: the
    // calendar date decides first, the clock breaks the tie
    // between the two messages sharing a date.
    for c in &mut chats {
        for m in &mut c.messages {
            match m.id {
                102 => {
                    m.starred = true;
                    m.day = "10 November 2026".to_owned();
                    m.time = "23:59".to_owned();
                }
                2003 => {
                    m.starred = true;
                    m.day = "14 November 2026".to_owned();
                    m.time = "09:00".to_owned();
                }
                3003 => {
                    m.starred = true;
                    m.day = "14 November 2026".to_owned();
                    m.time = "18:00".to_owned();
                }
                _ => {}
            }
        }
    }
    let out = starred_messages(&chats);
    assert_eq!(out.len(), 3);
    assert_eq!(out[0].2.id, 3003);
    assert_eq!(out[1].2.id, 2003);
    assert_eq!(out[2].2.id, 102);
}

#[test]
fn calls_sort_newest_first_and_filter_missed() {
    use crate::model::{CallDirection, CallEntry, CallKind};
    let entry = |id: u64, missed: bool, timestamp: i64| CallEntry {
        id,
        chat_id: 2,
        kind: CallKind::Voice,
        direction: CallDirection::Incoming,
        missed,
        duration_secs: 0,
        timestamp,
    };
    // Deliberately unordered input.
    let entries =
        vec![entry(1, false, 100), entry(2, true, 300), entry(3, false, 200), entry(4, true, 50)];
    let all = filter_calls(&entries, false);
    assert_eq!(
        all.iter().map(|e| e.id).collect::<Vec<_>>(),
        vec![2, 3, 1, 4],
        "newest first regardless of input order"
    );
    let missed = filter_calls(&entries, true);
    assert_eq!(missed.iter().map(|e| e.id).collect::<Vec<_>>(), vec![2, 4]);
    assert!(missed.iter().all(|e| e.missed));
}

#[test]
fn starred_messages_empty_when_nothing_starred() {
    let chats = demo_chats();
    assert!(starred_messages(&chats).is_empty());
}

#[test]
fn filter_parse_names_the_chip_and_destination_filters() {
    assert_eq!(ChatFilter::parse("all"), Some(ChatFilter::All));
    assert_eq!(ChatFilter::parse("unread"), Some(ChatFilter::Unread));
    assert_eq!(ChatFilter::parse("favorites"), Some(ChatFilter::Favorites));
    assert_eq!(ChatFilter::parse("Favorites"), Some(ChatFilter::Favorites));
    assert_eq!(ChatFilter::parse("favourites"), Some(ChatFilter::Favorites));
    assert_eq!(ChatFilter::parse("groups"), Some(ChatFilter::Groups));
    assert_eq!(ChatFilter::parse("channels"), Some(ChatFilter::Channels));
    assert_eq!(ChatFilter::parse("archived"), Some(ChatFilter::Archived));
    assert_eq!(ChatFilter::parse("locked"), Some(ChatFilter::Locked));
    assert_eq!(ChatFilter::parse("personal"), Some(ChatFilter::Private));
    assert_eq!(ChatFilter::parse("starred"), None);
    assert_eq!(ChatFilter::parse(""), None);
}

/// Owner report 9 Dec 2026: archives written before the
/// backend stopped filing phantom history conversations
/// still hold DM rows previewing only the encryption
/// notice. The list hides those rows without deleting
/// data; real rows and real-signal rows stay.
#[test]
fn phantom_dm_rows_are_hidden_from_the_list() {
    let chats = demo_chats();
    let dm = chats.iter().find(|c| c.kind == ChatKind::Dm).unwrap().clone();

    let mut phantom = dm.clone();
    phantom.preview = "Messages and calls are end-to-end encrypted.".to_owned();
    phantom.unread = 0;
    phantom.pinned = false;
    phantom.favorite = false;
    phantom.meta_ai = false;
    phantom.archived = false;
    phantom.locked = false;
    for filter in [ChatFilter::All, ChatFilter::Private, ChatFilter::Unread, ChatFilter::Favorites]
    {
        assert!(!filter.matches(&phantom), "{filter:?} must hide a phantom DM row");
    }
    // The empty-preview shape is the same phantom.
    let mut empty = phantom.clone();
    empty.preview = String::new();
    assert!(!ChatFilter::All.matches(&empty));

    // Real signals keep the row.
    let mut unread = phantom.clone();
    unread.unread = 1;
    assert!(ChatFilter::All.matches(&unread));
    let mut pinned = phantom.clone();
    pinned.pinned = true;
    assert!(ChatFilter::All.matches(&pinned));
    let mut favorite = phantom.clone();
    favorite.favorite = true;
    assert!(ChatFilter::All.matches(&favorite));
    let mut meta_ai = phantom.clone();
    meta_ai.meta_ai = true;
    assert!(ChatFilter::All.matches(&meta_ai));
    // The state folders still own their rows.
    let mut archived = phantom.clone();
    archived.archived = true;
    assert!(ChatFilter::Archived.matches(&archived));
    let mut locked = phantom.clone();
    locked.locked = true;
    assert!(ChatFilter::Locked.matches(&locked));
    // A real preview is untouched, and groups never take
    // the phantom exit.
    let mut real = phantom.clone();
    real.preview = "halo".to_owned();
    assert!(ChatFilter::All.matches(&real));
    let mut group = phantom.clone();
    group.kind = ChatKind::Group;
    assert!(ChatFilter::All.matches(&group));
    assert!(ChatFilter::Groups.matches(&group));
}

/// The whole filter matrix at once: every combination of
/// kind, archived, locked, pinned, favorite, and unread
/// must land in exactly the folders the rules state, with
/// no combination leaking into a list it does not belong
/// to or vanishing from its state folder.
#[test]
fn every_chat_state_lands_in_exactly_its_folders() {
    let base = demo_chats().into_iter().find(|c| c.kind == ChatKind::Dm).unwrap();
    let mut chats = Vec::new();
    let mut id = 0u64;
    for kind in [ChatKind::Dm, ChatKind::Group, ChatKind::Channel] {
        for archived in [false, true] {
            for locked in [false, true] {
                for pinned in [false, true] {
                    for favorite in [false, true] {
                        for unread in [0u32, 3] {
                            id += 1;
                            let mut chat = base.clone();
                            chat.id = id;
                            chat.kind = kind;
                            chat.archived = archived;
                            chat.locked = locked;
                            chat.pinned = pinned;
                            chat.favorite = favorite;
                            chat.unread = unread;
                            chat.preview = "halo".to_owned();
                            chat.meta_ai = false;
                            chats.push(chat);
                        }
                    }
                }
            }
        }
    }
    assert_eq!(chats.len(), 96);
    for chat in &chats {
        let state = format!(
            "{:?} archived={} locked={} pinned={} favorite={} unread={}",
            chat.kind, chat.archived, chat.locked, chat.pinned, chat.favorite, chat.unread
        );
        // The state folders are exact.
        assert_eq!(ChatFilter::Locked.matches(chat), chat.locked, "{state}");
        assert_eq!(ChatFilter::Archived.matches(chat), chat.archived && !chat.locked, "{state}");
        // No ordinary list ever shows a locked or archived
        // chat, whatever its other fields say.
        for filter in [
            ChatFilter::All,
            ChatFilter::Unread,
            ChatFilter::Private,
            ChatFilter::Favorites,
            ChatFilter::Groups,
            ChatFilter::Channels,
        ] {
            if chat.locked || chat.archived {
                assert!(!filter.matches(chat), "{filter:?} leaked {state}");
            }
        }
        if !chat.locked && !chat.archived {
            assert_eq!(
                ChatFilter::Channels.matches(chat),
                chat.kind == ChatKind::Channel,
                "{state}"
            );
            if chat.kind != ChatKind::Channel {
                assert!(ChatFilter::All.matches(chat), "{state}");
                assert_eq!(ChatFilter::Unread.matches(chat), chat.unread > 0, "{state}");
                assert_eq!(ChatFilter::Private.matches(chat), chat.kind == ChatKind::Dm, "{state}");
                assert_eq!(
                    ChatFilter::Groups.matches(chat),
                    chat.kind == ChatKind::Group,
                    "{state}"
                );
                assert_eq!(ChatFilter::Favorites.matches(chat), chat.favorite, "{state}");
            }
        }
    }
    // The badge counts agree with the same matrix.
    assert_eq!(locked_count(&chats), 48);
    // Archived and locked belongs to the locked folder, so
    // its unread state stays out of the archived badge.
    assert_eq!(archived_unread_count(&chats), 12);
    let expected_unread: u32 =
        chats.iter().filter(|c| !c.locked && c.kind != ChatKind::Channel).map(|c| c.unread).sum();
    assert_eq!(total_unread(&chats), expected_unread);
    // A plain-list search over the matrix finds archived
    // chats by title but never locked chats or channels.
    let found = filter_chats(&chats, ChatFilter::All, "halo");
    assert!(found.iter().all(|c| !c.locked && c.kind != ChatKind::Channel));
    assert!(found.iter().any(|c| c.archived), "archived chats are findable");
    let unsearched = filter_chats(&chats, ChatFilter::All, "");
    assert!(unsearched.iter().all(|c| !c.archived && !c.locked));
    // Pinned chats lead, in their original relative order.
    let pinned_ids: Vec<u64> = found.iter().filter(|c| c.pinned).map(|c| c.id).collect();
    let lead_ids: Vec<u64> = found.iter().take(pinned_ids.len()).map(|c| c.id).collect();
    assert_eq!(lead_ids, pinned_ids);
}

#[test]
fn count_formatting_holds_at_every_boundary() {
    for (count, expected) in [
        (0u64, "0"),
        (9, "9"),
        (999, "999"),
        (1_000, "1K+"),
        (1_999, "1K+"),
        (999_999, "999K+"),
        (1_000_000, "1M+"),
        (12_345_678, "12M+"),
    ] {
        assert_eq!(format_count(count), expected, "{count}");
    }
    assert!(format_count(u64::MAX).ends_with("M+"));
}

#[test]
fn day_labels_must_name_a_real_day() {
    use crate::model::Message;
    let today = civil_day_ordinal(2026, 11, 23);
    let ordinal = |day: &str| {
        let mut m = Message::theirs(1, "Ana", "x", "10:00");
        m.day = day.to_owned();
        message_day_ordinal(&m, today)
    };
    assert_eq!(ordinal("20 November 2026"), Some(civil_day_ordinal(2026, 11, 20)));
    assert_eq!(ordinal("Yesterday"), Some(today - 1));
    // An empty label is the model's spelling of today.
    assert_eq!(ordinal(""), Some(today));
    for bad in [
        "32 November 2026",
        "0 November 2026",
        "20 November 0",
        "20 November 10000",
        "20 November 2026 extra",
        "20 Nov 2026",
        "November 20 2026",
    ] {
        assert_eq!(ordinal(bad), None, "{bad:?} names no day");
    }
}

#[test]
fn starred_sort_ignores_impossible_clocks() {
    use crate::model::Message;
    // A malformed clock sorts as minute zero of its day, so
    // it can never outrank a real late-evening message.
    let mut bad = Message::theirs(1, "Ana", "bad clock", "99:99");
    bad.day = "Today".to_owned();
    bad.starred = true;
    let mut late = Message::theirs(2, "Ana", "late", "23:59");
    late.day = "Today".to_owned();
    late.starred = true;
    let messages = [bad, late];
    let out = starred_in_messages(&messages);
    assert_eq!(out[0].body, "late");
    assert_eq!(out[1].body, "bad clock");
}

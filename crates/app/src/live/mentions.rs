//! Mention logic for the composer: the `@` fragment a mention
//! chooser opens for, the roster rows one fragment matches, and
//! the mention set a finished draft sends with. Pure functions
//! over the group roster the backend already fetched
//! (`GroupsState::live_members`), so the chooser's behavior is
//! testable without a frame, the same split the quick-reply
//! helpers use (`quick_reply_fragment` in `business`).

use crate::state::{MemberRow, MentionPick};

/// The `@` fragment a mention chooser opens for, in the text up
/// to the caret: the byte index of the `@` and the fragment typed
/// after it. An `@` starts a fragment only at the start of the
/// text or right after whitespace, and the fragment runs to the
/// end of the given text with no whitespace in it: an `@` inside
/// a word (an email address), or a fragment the caret has already
/// moved past a space, is plain text. Mirrors
/// `quick_reply_fragment` with the mention trigger.
pub(crate) fn mention_fragment(text: &str) -> Option<(usize, &str)> {
    let at = text.rfind('@')?;
    let before = &text[..at];
    if !before.is_empty() && !before.ends_with(char::is_whitespace) {
        return None;
    }
    let fragment = &text[at + 1..];
    if fragment.contains(char::is_whitespace) {
        return None;
    }
    Some((at, fragment))
}

/// Whether a wire mention list names the account holder: any
/// entry matching any of the account's own address forms,
/// device parts aside on both sides. The one comparison every
/// mention surface shares (the notification planner's
/// exception, the chat-list badge, the read adoptions), so
/// the forms can never drift apart. An empty `own` set (the
/// account's addresses are not known yet) names nobody.
pub(crate) fn mentions_include(mentions: &[String], own: &[String]) -> bool {
    !own.is_empty()
        && mentions.iter().any(|mentioned| {
            own.iter().any(|own_jid| {
                crate::chat_list::strip_device_part(own_jid)
                    == crate::chat_list::strip_device_part(mentioned)
            })
        })
}

/// The body span a pick inserts for one participant: `@` plus the
/// JID's user part, the exact form the receive side's mention
/// substitution matches against `mentionedJid` entries.
pub(crate) fn mention_span_for(jid: &str) -> String {
    let user = jid.split('@').next().unwrap_or(jid);
    let user = user.split(':').next().unwrap_or(user);
    format!("@{user}")
}

/// The roster rows one fragment matches, best first, capped at
/// eight (the native picker's visible depth). A row matches when
/// its display name contains the fragment (case-insensitive) or
/// its digits do: the number shown under the name, or the JID's
/// own user part for a row that shows none. Name matches that
/// start with the fragment rank above name matches that merely
/// contain it, which rank above number-only matches; roster order
/// is kept inside each rank. The account's own rows never appear:
/// native offers no self-mention, and `own` carries the account's
/// addresses in every form the session knows (device parts are
/// ignored on both sides).
pub(crate) fn mention_matches(
    members: &[MemberRow],
    fragment: &str,
    own: &[String],
) -> Vec<MemberRow> {
    let token = fragment.to_lowercase();
    let digits: String = fragment.chars().filter(|c| c.is_ascii_digit()).collect();
    let own: Vec<String> =
        own.iter().map(|j| crate::chat_list::strip_device_part(j).into_owned()).collect();
    // Rank row indices, not cloned rows: the chooser re-runs
    // this per frame while it is open, and a large group
    // roster cloned every matching row (strings and all) only
    // to truncate the list to the eight it paints.
    let mut ranked: Vec<(u8, usize)> = Vec::new();
    for (index, row) in members.iter().enumerate() {
        if own.iter().any(|j| j == crate::chat_list::strip_device_part(&row.address).as_ref()) {
            continue;
        }
        let rank = if !token.is_empty() && label_starts_with(&row.label, &token) {
            0
        } else if !token.is_empty() && label_contains(&row.label, &token) {
            1
        } else if !digits.is_empty()
            && (row.detail.as_deref().is_some_and(|d| digits_contain(d, &digits))
                || row.address.split('@').next().is_some_and(|u| digits_contain(u, &digits)))
        {
            2
        } else if token.is_empty() {
            // A bare `@` lists the whole roster.
            1
        } else {
            continue;
        };
        ranked.push((rank, index));
    }
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.truncate(8);
    ranked.into_iter().map(|(_, index)| members[index].clone()).collect()
}

/// Case-insensitive label prefix against the lowercased
/// token, without allocating a lowercased label for the
/// common ASCII name.
fn label_starts_with(label: &str, token: &str) -> bool {
    if label.is_ascii() && token.is_ascii() {
        label.len() >= token.len()
            && label.as_bytes()[..token.len()].eq_ignore_ascii_case(token.as_bytes())
    } else {
        label.to_lowercase().starts_with(token)
    }
}

/// Case-insensitive label substring, same allocation rule
/// as [`label_starts_with`].
fn label_contains(label: &str, token: &str) -> bool {
    if label.is_ascii() && token.is_ascii() {
        label
            .as_bytes()
            .windows(token.len())
            .any(|window| window.eq_ignore_ascii_case(token.as_bytes()))
    } else {
        label.to_lowercase().contains(token)
    }
}

/// Whether the digit sequence inside `text` (formatting
/// ignored) contains `digits`, without collecting the
/// digits into a fresh string per row.
fn digits_contain(text: &str, digits: &str) -> bool {
    let total = text.chars().filter(|c| c.is_ascii_digit()).count();
    let mut start = 0;
    loop {
        let mut hay = text.chars().filter(|c| c.is_ascii_digit()).skip(start);
        let mut needle = digits.chars();
        let matched = loop {
            match (hay.next(), needle.next()) {
                (_, None) => break true,
                (Some(h), Some(n)) if h == n => {}
                _ => break false,
            }
        };
        if matched {
            return true;
        }
        // Advance one digit; stop when fewer digits remain
        // than the needle needs.
        start += 1;
        if total < start + digits.len() {
            return false;
        }
    }
}

/// The mention set a finished draft sends: the JID of every pick
/// whose inserted span still stands in the body, ordered by the
/// span's first appearance, deduplicated. A pick whose span was
/// edited away attaches nothing, and a span typed by hand was
/// never a pick, so it attaches nothing either: only a chooser
/// choice carries metadata, like native.
pub(crate) fn mention_send_set(body: &str, picks: &[MentionPick]) -> Vec<String> {
    let mut standing: Vec<(usize, &str)> = picks
        .iter()
        .filter_map(|pick| {
            // The span must stand as its own token: a longer
            // digit run that merely starts with the picked
            // number (the pick edited into another number, or
            // a hand-typed longer number) is a different
            // address and attaches nothing.
            body.match_indices(&pick.span)
                .find(|(at, span)| {
                    !body[at + span.len()..].starts_with(|c: char| c.is_ascii_digit())
                })
                .map(|(at, _)| (at, pick.jid.as_str()))
        })
        .collect();
    standing.sort_by_key(|(at, _)| *at);
    let mut set: Vec<String> = Vec::with_capacity(standing.len());
    for (_, jid) in standing {
        if !set.iter().any(|j| j == jid) {
            set.push(jid.to_owned());
        }
    }
    set
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(address: &str, label: &str, detail: Option<&str>) -> MemberRow {
        MemberRow {
            address: address.to_owned(),
            label: label.to_owned(),
            detail: detail.map(str::to_owned),
            admin: false,
            member_label: None,
        }
    }

    fn roster() -> Vec<MemberRow> {
        vec![
            member("628111111111@s.whatsapp.net", "Ana Putri", Some("+62 811-1111-111")),
            member("628122222222@s.whatsapp.net", "Bima Ana", Some("+62 812-2222-222")),
            member("628133333333@s.whatsapp.net", "Citra Dewi", Some("+62 813-3333-333")),
            member("9988776655@lid", "Damar", None),
            member("628100000000@s.whatsapp.net", "Me Myself", Some("+62 810-0000-000")),
        ]
    }

    const OWN: &[&str] = &["628100000000@s.whatsapp.net"];

    fn own() -> Vec<String> {
        OWN.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn fragment_opens_at_text_start_and_after_whitespace() {
        assert_eq!(mention_fragment("@"), Some((0, "")));
        assert_eq!(mention_fragment("@an"), Some((0, "an")));
        assert_eq!(mention_fragment("hi @an"), Some((3, "an")));
        assert_eq!(mention_fragment("hi\n@an"), Some((3, "an")));
    }

    #[test]
    fn fragment_refuses_an_at_inside_a_word_and_past_a_space() {
        assert_eq!(mention_fragment("mail@example.com"), None);
        assert_eq!(mention_fragment("hi @an then"), None);
        assert_eq!(mention_fragment("no trigger"), None);
        assert_eq!(mention_fragment(""), None);
    }

    #[test]
    fn span_is_the_jid_user_part() {
        assert_eq!(mention_span_for("628122222222@s.whatsapp.net"), "@628122222222");
        assert_eq!(mention_span_for("9988776655@lid"), "@9988776655");
        assert_eq!(mention_span_for("628122222222:4@s.whatsapp.net"), "@628122222222");
    }

    #[test]
    fn matches_rank_name_starts_with_then_contains_then_number() {
        let hits = mention_matches(&roster(), "ana", &own());
        let labels: Vec<&str> = hits.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, vec!["Ana Putri", "Bima Ana"]);
    }

    #[test]
    fn matches_find_a_member_by_number_digits() {
        let hits = mention_matches(&roster(), "813333", &own());
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].label, "Citra Dewi");
        // A LID row shows no number; its JID digits still match.
        let hits = mention_matches(&roster(), "998877", &own());
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].label, "Damar");
    }

    #[test]
    fn matches_exclude_the_account_itself() {
        let hits = mention_matches(&roster(), "", &own());
        assert!(hits.iter().all(|r| r.label != "Me Myself"));
        assert_eq!(hits.len(), 4);
        // A device part on the roster address still excludes.
        let mut roster = roster();
        roster[4].address = "628100000000:2@s.whatsapp.net".to_owned();
        let hits = mention_matches(&roster, "myself", &own());
        assert!(hits.is_empty());
    }

    #[test]
    fn matches_cap_at_eight() {
        let many: Vec<MemberRow> = (0..12)
            .map(|i| {
                member(&format!("62812000000{i:03}@s.whatsapp.net"), &format!("Member {i}"), None)
            })
            .collect();
        assert_eq!(mention_matches(&many, "member", &[]).len(), 8);
    }

    fn pick(jid: &str) -> MentionPick {
        MentionPick { jid: jid.to_owned(), span: mention_span_for(jid) }
    }

    #[test]
    fn include_matches_either_own_form_ignoring_device_parts() {
        let own = vec!["628100000000@s.whatsapp.net".to_owned(), "9988776655@lid".to_owned()];
        assert!(mentions_include(&["628100000000:3@s.whatsapp.net".to_owned()], &own));
        assert!(mentions_include(&["9988776655@lid".to_owned()], &own));
        assert!(!mentions_include(&["628122222222@s.whatsapp.net".to_owned()], &own));
        assert!(!mentions_include(&[], &own));
        // No known own address names nobody, not even a
        // string-equal entry: the set is the authority.
        assert!(!mentions_include(&["628100000000@s.whatsapp.net".to_owned()], &[]));
    }

    #[test]
    fn send_set_keeps_only_spans_still_standing_in_body_order() {
        let picks = vec![
            pick("628122222222@s.whatsapp.net"),
            pick("628111111111@s.whatsapp.net"),
            pick("628133333333@s.whatsapp.net"),
        ];
        // Citra's span was edited away; Ana's span stands first in
        // the body even though Bima was picked first.
        let body = "hi @628111111111 and @628122222222 !";
        assert_eq!(
            mention_send_set(body, &picks),
            vec![
                "628111111111@s.whatsapp.net".to_owned(),
                "628122222222@s.whatsapp.net".to_owned(),
            ]
        );
    }

    #[test]
    fn send_set_dedupes_and_ignores_hand_typed_spans() {
        let picks = vec![pick("628111111111@s.whatsapp.net"), pick("628111111111@s.whatsapp.net")];
        let body = "@628111111111 @628111111111 cc @628199999999";
        assert_eq!(
            mention_send_set(body, &picks),
            vec!["628111111111@s.whatsapp.net".to_owned()],
            "one entry per participant; the hand-typed span was never picked"
        );
        // A longer digit run starting with the picked number
        // is not the picked span.
        assert!(mention_send_set("@6281111111119 hi", &picks).is_empty());
        // The real span later in the body still counts, and
        // orders by its own position.
        assert_eq!(
            mention_send_set("@6281111111119 then @628111111111", &picks),
            vec!["628111111111@s.whatsapp.net".to_owned()]
        );
        assert!(mention_send_set("plain text", &picks).is_empty());
        assert!(mention_send_set("@628111111111", &[]).is_empty());
    }
}

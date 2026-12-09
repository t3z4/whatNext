//! Chat-list filtering and searching, the logic behind the filter chips
//! and the navigation rail views (Chats / Channels / Groups are presets
//! over the same list, not separate data).

use crate::model::{Chat, ChatKind};

/// A chat-list filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ChatFilter {
    /// Everything except archived chats. A typed search
    /// query on this filter still matches an archived chat
    /// by title (see `filter_chats`); the unsearched list
    /// hides them.
    #[default]
    All,
    /// Only chats with unread messages.
    Unread,
    /// Only one-to-one chats.
    Private,
    /// Only favorites.
    Favorites,
    /// Only groups.
    Groups,
    /// Only channels.
    Channels,
    /// Only archived chats (the main list hides them everywhere else).
    Archived,
    /// Only locked chats (the locked folder; every other list
    /// hides them, exactly as it hides archived chats).
    Locked,
}

impl ChatFilter {
    /// Parses a filter name from a QA hook value (`--filter favorites`).
    /// The names are the screen names the rail and the filter chips
    /// already use, lowercased; anything else is not a filter.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "all" => Some(Self::All),
            "unread" => Some(Self::Unread),
            "private" | "personal" => Some(Self::Private),
            "favorites" | "favourites" => Some(Self::Favorites),
            "groups" => Some(Self::Groups),
            "channels" => Some(Self::Channels),
            "archived" => Some(Self::Archived),
            "locked" => Some(Self::Locked),
            _ => None,
        }
    }

    /// Whether a chat passes this filter.
    #[must_use]
    pub fn matches(self, chat: &Chat) -> bool {
        match self {
            Self::Locked => chat.locked,
            // Locked chats leave every other list until
            // unlocked: the folder behind the lock code is
            // their only home, and a chat that is both
            // archived and locked belongs to the folder.
            _ if chat.locked => false,
            Self::Archived => chat.archived,
            // Archived chats leave every other list until unarchived.
            _ if chat.archived => false,
            // Phantom direct rows: a DM whose preview is only
            // the encryption notice (or empty) is a history
            // record for someone never messaged, not a real
            // conversation (owner report 9 Dec 2026). The
            // backend no longer files these, but archives
            // written before that fix still hold them, so the
            // list hides them here without deleting any data:
            // a real message moves the preview and the row
            // returns on its own. Unread, pinned, favorite and
            // Meta AI rows are real by those signals; archived
            // and locked rows already settled above keep their
            // folders.
            _ if chat.kind == ChatKind::Dm
                && !chat.meta_ai
                && chat.unread == 0
                && !chat.pinned
                && !chat.favorite
                && matches!(
                    chat.preview.trim(),
                    "" | "Messages and calls are end-to-end encrypted."
                        | "Messages and calls are now end-to-end encrypted."
                ) =>
            {
                false
            }
            // Channels live in the Channels list, not in the
            // chat lists: a channel chat passes only the
            // Channels preset (the archived and locked states
            // above are already settled by their own guards,
            // so an archived or locked channel still lands in
            // its state folder).
            _ if chat.kind == ChatKind::Channel => self == Self::Channels,
            Self::All => true,
            Self::Unread => chat.unread > 0,
            Self::Private => chat.kind == ChatKind::Dm,
            Self::Favorites => chat.favorite,
            Self::Groups => chat.kind == ChatKind::Group,
            Self::Channels => chat.kind == ChatKind::Channel,
        }
    }
}

/// Case-insensitive substring test where `needle` is already
/// lowercased. The ASCII path searches bytes in place, so a search
/// over a roster allocates nothing per chat; non-ASCII text falls
/// back to the allocating Unicode lowercase, exactly as before.
fn contains_folded(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle.is_ascii() {
        // Candidate scan: only positions whose first byte
        // folds to the needle's first byte pay the full
        // comparison, instead of a window comparison (with
        // its length check) at every offset.
        let hay = haystack.as_bytes();
        let needle = needle.as_bytes();
        if needle.len() > hay.len() {
            return false;
        }
        let first = needle[0];
        hay[..=hay.len() - needle.len()].iter().enumerate().any(|(i, b)| {
            b.eq_ignore_ascii_case(&first)
                && hay[i + 1..i + needle.len()].eq_ignore_ascii_case(&needle[1..])
        })
    } else {
        haystack.to_lowercase().contains(needle)
    }
}

/// Filters and searches chats, keeping pinned chats first and otherwise
/// preserving the input order (which the provider keeps recency-sorted).
///
/// The search matches the chat title, the preview text, and the preview
/// sender, case-insensitively. A multi-word query matches word by
/// word in any order, each word against any of those fields, so
/// "johnson mike" and a name plus a word from the preview both
/// find the chat the way the native search does.
///
/// A typed query on the plain (All) list also matches archived chats:
/// the Archived panel carries no search control, matching native, so
/// the plain-list search is the one path that finds an archived chat
/// by title. This is the WA Web rule: a query with no kind filter
/// matches archived chats, while the unsearched list still hides them
/// and a kind-filtered search still does. Locked chats and channels
/// never surface here: locked chats live behind the lock code, and
/// channels live under their own preset.
#[must_use]
pub fn filter_chats<'a>(chats: &'a [Chat], filter: ChatFilter, query: &str) -> Vec<&'a Chat> {
    let tokens: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut matched: Vec<&Chat> = chats
        .iter()
        .filter(|c| {
            filter.matches(c)
                || (filter == ChatFilter::All
                    && !tokens.is_empty()
                    && c.archived
                    && !c.locked
                    && c.kind != ChatKind::Channel)
        })
        .filter(|c| {
            tokens.iter().all(|token| {
                contains_folded(&c.title, token)
                    || contains_folded(&c.preview, token)
                    || c.preview_sender.as_deref().is_some_and(|s| contains_folded(s, token))
            })
        })
        .collect();
    // Stable partition: pinned first, original order kept inside each part.
    matched.sort_by_key(|c| !c.pinned);
    matched
}

/// Total unread across chats (for the tray / rail badge).
/// Locked chats are excluded: their unread count is itself
/// behind the lock code, so the badge must not carry it.
/// Channel chats are excluded too: their unread posts belong
/// to the Channels surface, not to the Chats badge.
#[must_use]
pub fn total_unread(chats: &[Chat]) -> u32 {
    // Each count is adopted verbatim from the wire,
    // so the total saturates instead of overflowing.
    chats
        .iter()
        .filter(|c| !c.locked && c.kind != ChatKind::Channel)
        .fold(0u32, |total, c| total.saturating_add(c.unread))
}

/// Whether any channel carries unread posts the user has
/// not muted or archived away. The portrait Updates tab
/// folds Status and Channels into one surface, so its
/// unviewed dot reads this beside the status signal; the
/// desktop rail keeps its Channels entry unmarked and does
/// not consult it.
#[must_use]
pub fn channels_have_unread(chats: &[Chat]) -> bool {
    chats.iter().any(|c| {
        c.kind == ChatKind::Channel && c.unread > 0 && !c.muted && !c.archived && !c.locked
    })
}

/// How many chats are locked (the locked folder's entry
/// count; a count of chats, not of their messages).
#[must_use]
pub fn locked_count(chats: &[Chat]) -> u32 {
    chats.iter().filter(|c| c.locked).count() as u32
}

/// How many archived chats still have unread messages (the
/// Archived rail badge count). Locked chats are excluded,
/// like [`total_unread`]: a chat that is both archived and
/// locked belongs to the locked folder, and its unread state
/// stays behind the lock code.
#[must_use]
pub fn archived_unread_count(chats: &[Chat]) -> u32 {
    chats.iter().filter(|c| c.archived && !c.locked && c.unread > 0).count() as u32
}

/// The one display format for a count on a badge or a count chip
/// (design standard: count formatting). Exact below 1000; above
/// that, compact with a floor and a plus: thousands as `NK+`
/// (2075 reads "2K+"), millions as `NM+`. A badge never renders
/// the raw integer at 1000 or beyond: four digits overflow the
/// pill, and the exact figure carries no information a badge
/// reader can act on. Every badge and count chip in the app
/// formats through here, so the rule cannot drift per surface.
#[must_use]
pub fn format_count(count: u64) -> String {
    match count {
        0..=999 => count.to_string(),
        1_000..=999_999 => format!("{}K+", count / 1_000),
        _ => format!("{}M+", count / 1_000_000),
    }
}

/// The text of a message its reader can see, for search
/// (design standard section 25): a text message's body, a
/// photo or video's caption, a document's file name. Every
/// other kind has no searchable text of its own (a poll's
/// question, a location's name and a kind label are not
/// message text), and a view-once message's caption is part
/// of its sealed payload, so it reads as empty here.
#[must_use]
pub fn visible_text(message: &crate::model::Message) -> &str {
    match &message.kind {
        crate::model::MessageKind::Text => &message.body,
        crate::model::MessageKind::Image { caption, view_once }
        | crate::model::MessageKind::Video { caption, view_once, .. } => {
            if *view_once {
                ""
            } else {
                caption
            }
        }
        crate::model::MessageKind::Document { name, .. } => name,
        _ => "",
    }
}

/// Whether a message matches a search query: its visible text
/// contains the query as a case-insensitive substring. The
/// query is trimmed first; an empty query matches nothing.
/// Deleted messages never match (their media and text are
/// gone; the placeholder is not content). This is the one
/// matcher every search surface uses, so the in-chat search,
/// the demo global search and the archive search can never
/// disagree about what a match is.
#[must_use]
pub fn message_text_matches(message: &crate::model::Message, query: &str) -> bool {
    message_text_matches_folded(message, &query.trim().to_lowercase())
}

/// [`message_text_matches`] against a needle the caller has
/// already trimmed and lowercased: a search over a whole
/// conversation folds the query once instead of paying a
/// fresh lowercase allocation for every message it tests.
#[must_use]
pub fn message_text_matches_folded(message: &crate::model::Message, needle: &str) -> bool {
    !needle.is_empty() && !message.deleted && contains_folded(visible_text(message), needle)
}

/// Call history for the Calls panel: newest first, optionally
/// only the missed calls. The input order does not matter; the
/// sort is stable, so entries with equal timestamps keep their
/// input order.
#[must_use]
pub fn filter_calls(
    entries: &[crate::model::CallEntry],
    missed_only: bool,
) -> Vec<&crate::model::CallEntry> {
    let mut out: Vec<&crate::model::CallEntry> =
        entries.iter().filter(|e| !missed_only || e.missed).collect();
    out.sort_by_key(|e| std::cmp::Reverse(e.timestamp));
    out
}

/// Starred messages across `chats`, as (chat id, chat title,
/// message) triples in one flat list, newest first: the Starred
/// panel is a single chronological list, not grouped by chat.
///
/// The ordering key is built from the message's own display
/// labels, which are all the model carries: the day label
/// resolves to a day ordinal ("Today" and "Yesterday" rank above
/// every full date, because the label producer only ever writes
/// a full date for days before yesterday) and the "HH:MM" clock
/// to a minute of day. The sort is stable, so messages that tie
/// keep their collection order (chat list order, then stored
/// order within the chat).
#[must_use]
pub fn starred_messages(chats: &[Chat]) -> Vec<(u64, &str, &crate::model::Message)> {
    let mut out = Vec::new();
    for chat in chats {
        for msg in &chat.messages {
            if msg.starred {
                out.push((chat.id, chat.title.as_str(), msg));
            }
        }
    }
    out.sort_by_key(|entry| std::cmp::Reverse(starred_sort_key(entry.2)));
    out
}

/// The starred messages of one message list, newest first:
/// [`starred_messages`] for a borrowed slice, so a caller
/// holding only the messages (the profile dock reads the
/// open chat's working copy) does not have to rebuild a
/// chat around them just to filter and order them.
#[must_use]
pub fn starred_in_messages(messages: &[crate::model::Message]) -> Vec<&crate::model::Message> {
    let mut out: Vec<&crate::model::Message> = messages.iter().filter(|msg| msg.starred).collect();
    out.sort_by_key(|msg| std::cmp::Reverse(starred_sort_key(msg)));
    out
}

/// The chronological key for one starred message: (day ordinal,
/// minute of day). Relative day labels get ordinals far above
/// any real civil date, keeping "Today" first and "Yesterday"
/// right behind it; a full-date label ("14 November 2026", the
/// shape the app's day formatter writes) converts to its true
/// days-from-civil ordinal, and anything unparseable sorts as
/// the oldest day with minute 0.
fn starred_sort_key(msg: &crate::model::Message) -> (i64, i64) {
    const RELATIVE_TODAY: i64 = 1_000_000_000;
    let day = match msg.day_label() {
        "Today" => RELATIVE_TODAY,
        "Yesterday" => RELATIVE_TODAY - 1,
        label => parse_full_date(label).map_or(0, |(y, m, d)| days_from_civil(y, m, d)),
    };
    let minute = parse_clock(&msg.time).map_or(0, |(h, m)| i64::from(h) * 60 + i64::from(m));
    (day, minute)
}

/// The days-from-civil ordinal of a calendar date, the same
/// scale [`starred_sort_key`] orders by, exposed so a date
/// jump can express its target on that scale.
#[must_use]
pub fn civil_day_ordinal(y: i64, m: u32, d: u32) -> i64 {
    days_from_civil(y, m, d)
}

/// The day ordinal of one message's day label, on the
/// days-from-civil scale, with the relative labels resolved
/// against the caller's today: "Today" is `today_ordinal`,
/// "Yesterday" one below it, a full-date label its civil
/// ordinal. `None` when the label names no day at all.
#[must_use]
pub fn message_day_ordinal(message: &crate::model::Message, today_ordinal: i64) -> Option<i64> {
    match message.day_label() {
        "Today" => Some(today_ordinal),
        "Yesterday" => Some(today_ordinal - 1),
        label => parse_full_date(label).map(|(y, m, d)| days_from_civil(y, m, d)),
    }
}

/// The index a jump to a day lands on (design standard
/// section 25): the first message whose day is at or after
/// the target day. A target past the newest message lands on
/// the last message; a target before the archive lands on
/// the first message at or after it, which is the oldest
/// message of the earliest reachable day. Messages are
/// assumed in conversation (chronological) order. `None`
/// for an empty conversation.
#[must_use]
pub fn jump_to_date_index(
    messages: &[crate::model::Message],
    target_ordinal: i64,
    today_ordinal: i64,
) -> Option<usize> {
    if messages.is_empty() {
        return None;
    }
    for (i, message) in messages.iter().enumerate() {
        if let Some(day) = message_day_ordinal(message, today_ordinal) {
            if day >= target_ordinal {
                return Some(i);
            }
        }
    }
    Some(messages.len() - 1)
}

/// Parses a "14 November 2026" day label into (year, month, day),
/// with the full English month names the day formatter writes.
fn parse_full_date(label: &str) -> Option<(i64, u32, u32)> {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let mut parts = label.split_whitespace();
    let d: u32 = parts.next()?.parse().ok()?;
    let month = parts.next()?;
    let m = MONTHS.iter().position(|name| *name == month)? as u32 + 1;
    let y: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=9999).contains(&y) {
        return None;
    }
    // A real calendar day only: "31 February 2026" names no
    // day, so it sorts and jumps as unparseable instead of
    // landing on a neighbouring real date.
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let month_len =
        [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][(m - 1) as usize];
    (d >= 1 && d <= month_len).then_some((y, m, d))
}

/// Parses an "HH:MM" display clock into (hour, minute).
fn parse_clock(time: &str) -> Option<(u32, u32)> {
    let (h, m) = time.split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

/// Days since the unix epoch for a civil date (Howard Hinnant's
/// days-from-civil, the inverse of the conversion the app uses
/// to compose day labels).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = i64::from(if m > 2 { m - 3 } else { m + 9 });
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
#[path = "filter_tests.rs"]
mod tests;

#[cfg(test)]
mod archived_tests {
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
}

//! Rich-message logic shared by the demo driver and the live
//! driver, so both follow ONE state machine: poll voting, reaction
//! toggling, and link-preview parsing.
//!
//! Everything here is pure and deterministic, the app applies
//! these reducers to local state immediately (optimistic UI) and
//! the backend echoes authoritative state back as upserts.

/// Applies my vote for option `idx` to a poll.
///
/// Returns the new `(options, my_votes)`. Rules:
///
/// - single-choice: voting a different option moves my vote
///   (old option −1, new option +1); voting the same option again
///   retracts it;
/// - multiple-choice: voting toggles that option only.
///
/// Total vote counts change by at most one per call, and my votes
/// always point at options whose counts include me.
#[must_use]
pub fn apply_vote(
    options: &[(String, u32)],
    my_votes: &[usize],
    multiple: bool,
    idx: usize,
) -> (Vec<(String, u32)>, Vec<usize>) {
    let mut options = options.to_vec();
    // A stored selection with duplicates or indices outside
    // the poll is normalized first, so one vote can never
    // decrement an option twice on its way out.
    let mut mine: Vec<usize> = my_votes.iter().copied().filter(|i| *i < options.len()).collect();
    mine.sort_unstable();
    mine.dedup();
    if idx >= options.len() {
        return (options, mine);
    }
    if mine.contains(&idx) {
        // Retract.
        options[idx].1 = options[idx].1.saturating_sub(1);
        mine.retain(|&i| i != idx);
        return (options, mine);
    }
    if !multiple {
        for old in mine.drain(..) {
            if old < options.len() {
                options[old].1 = options[old].1.saturating_sub(1);
            }
        }
    }
    options[idx].1 = options[idx].1.saturating_add(1);
    mine.push(idx);
    mine.sort_unstable();
    (options, mine)
}

/// A poll's aggregated state: the per-option tallies, my own
/// current selection, and the latest ballot per voter the
/// tallies were derived from.
pub struct PollTally {
    /// (label, votes) pairs, in poll order.
    pub options: Vec<(String, u32)>,
    /// Option indices I currently vote for.
    pub my_votes: Vec<usize>,
    /// Latest ballot per voter, keyed by voter JID.
    pub ballots: Vec<(String, Vec<usize>)>,
}

/// Applies one voter's ballot to a poll's tallies, replacing that
/// voter's previous ballot (last-vote-wins, the protocol's rule:
/// a vote message carries the voter's whole current selection,
/// and an empty selection clears the vote).
///
/// `ballots` holds the latest known selection per voter, keyed by
/// voter JID; my own ballot lives in `my_votes` instead and is the
/// one replaced when `from_me` is set. Counts move by the
/// difference between the voter's old and new selections only, so
/// re-applying the same ballot is a no-op and a voter who changes
/// their mind never counts twice. Selections pointing outside
/// `options` are dropped. Returns the new tally state.
#[must_use]
pub fn apply_poll_ballot(
    options: &[(String, u32)],
    my_votes: &[usize],
    ballots: &[(String, Vec<usize>)],
    voter: &str,
    from_me: bool,
    selected: &[usize],
) -> PollTally {
    let mut options = options.to_vec();
    let mut mine: Vec<usize> = my_votes.iter().copied().filter(|i| *i < options.len()).collect();
    mine.sort_unstable();
    mine.dedup();
    // One ballot per voter, last one wins, each selection
    // deduplicated and in range: a duplicated stored ballot
    // must not decrement its options twice when replaced.
    let mut normalized: Vec<(String, Vec<usize>)> = Vec::new();
    for (name, selection) in ballots {
        let mut selection: Vec<usize> =
            selection.iter().copied().filter(|i| *i < options.len()).collect();
        selection.sort_unstable();
        selection.dedup();
        if let Some(entry) = normalized.iter_mut().find(|(v, _)| v == name) {
            entry.1 = selection;
        } else {
            normalized.push((name.clone(), selection));
        }
    }
    let mut ballots = normalized;
    let mut selected: Vec<usize> =
        selected.iter().copied().filter(|i| *i < options.len()).collect();
    selected.sort_unstable();
    selected.dedup();
    let old: Vec<usize> = if from_me {
        mine.clone()
    } else {
        ballots.iter().find(|(v, _)| v == voter).map(|(_, s)| s.clone()).unwrap_or_default()
    };
    for idx in &old {
        if let Some(entry) = options.get_mut(*idx) {
            entry.1 = entry.1.saturating_sub(1);
        }
    }
    for idx in &selected {
        options[*idx].1 = options[*idx].1.saturating_add(1);
    }
    if from_me {
        mine = selected;
    } else if selected.is_empty() {
        ballots.retain(|(v, _)| v != voter);
    } else if let Some(entry) = ballots.iter_mut().find(|(v, _)| v == voter) {
        entry.1 = selected;
    } else {
        ballots.push((voter.to_owned(), selected));
    }
    PollTally { options, my_votes: mine, ballots }
}

/// An event's aggregated state: the response tallies, my own
/// current response, and the latest response per responder the
/// tallies were derived from.
#[derive(Debug, Clone, PartialEq)]
pub struct EventTally {
    /// Responses counted Going.
    pub going: u32,
    /// Responses counted Maybe.
    pub maybe: u32,
    /// Responses counted Not going.
    pub not_going: u32,
    /// My current response, when I have answered.
    pub my_rsvp: Option<crate::model::EventRsvp>,
    /// Latest response per responder (excluding me), keyed by
    /// responder JID.
    pub ballots: Vec<(String, crate::model::EventRsvp)>,
}

/// One response per responder, last one wins: a duplicated
/// stored ballot counts once, never twice.
fn dedup_event_ballots(
    ballots: &[(String, crate::model::EventRsvp)],
) -> Vec<(String, crate::model::EventRsvp)> {
    let mut out: Vec<(String, crate::model::EventRsvp)> = Vec::new();
    for (responder, response) in ballots {
        if let Some(entry) = out.iter_mut().find(|(v, _)| v == responder) {
            entry.1 = *response;
        } else {
            out.push((responder.clone(), *response));
        }
    }
    out
}

/// Applies one responder's answer to an event's tallies,
/// replacing that responder's previous answer (last-response-
/// wins, the protocol's rule: a response message carries the
/// responder's whole current answer). The tallies are
/// recomputed from the ballots plus my own answer, so
/// re-applying the same answer is a no-op and a responder who
/// changes their mind never counts twice. My own ballot lives
/// in `my_rsvp`, never in `ballots` (the same split
/// [`apply_poll_ballot`] keeps for polls).
#[must_use]
pub fn apply_event_response(
    my_rsvp: Option<crate::model::EventRsvp>,
    ballots: &[(String, crate::model::EventRsvp)],
    responder: &str,
    from_me: bool,
    response: crate::model::EventRsvp,
) -> EventTally {
    let mut mine = my_rsvp;
    let mut ballots = dedup_event_ballots(ballots);
    if from_me {
        mine = Some(response);
    } else if let Some(entry) = ballots.iter_mut().find(|(v, _)| v == responder) {
        entry.1 = response;
    } else {
        ballots.push((responder.to_owned(), response));
    }
    let (mut going, mut maybe, mut not_going) = (0_u32, 0_u32, 0_u32);
    let mut count = |r: crate::model::EventRsvp| match r {
        crate::model::EventRsvp::Going => going += 1,
        crate::model::EventRsvp::Maybe => maybe += 1,
        crate::model::EventRsvp::NotGoing => not_going += 1,
    };
    for (_, r) in &ballots {
        count(*r);
    }
    if let Some(r) = mine {
        count(r);
    }
    EventTally { going, maybe, not_going, my_rsvp: mine, ballots }
}

/// Retracts my own event response (the rollback twin of
/// [`apply_event_response`]): my answer is cleared and the
/// tallies are recomputed from the remaining ballots.
#[must_use]
pub fn retract_event_response(ballots: &[(String, crate::model::EventRsvp)]) -> EventTally {
    let ballots = dedup_event_ballots(ballots);
    let (mut going, mut maybe, mut not_going) = (0_u32, 0_u32, 0_u32);
    for (_, r) in &ballots {
        match r {
            crate::model::EventRsvp::Going => going += 1,
            crate::model::EventRsvp::Maybe => maybe += 1,
            crate::model::EventRsvp::NotGoing => not_going += 1,
        }
    }
    EventTally { going, maybe, not_going, my_rsvp: None, ballots }
}

/// Days since the unix epoch for a civil date (Howard
/// Hinnant's days-from-civil, the inverse of the civil-from-
/// days conversion the app displays with).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + (d - 1) as i64;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Parses the event form's strict date and time text
/// (`YYYY-MM-DD`, `HH:MM`) into unix seconds on the UTC grid
/// the whole app displays on. Anything malformed, out of
/// range, or not a real calendar day (31 February, month 13)
/// is None: the form keeps the draft and shows the error
/// instead of sending a guessed instant.
#[must_use]
pub fn parse_event_datetime(date: &str, time: &str) -> Option<i64> {
    let mut dparts = date.split('-');
    let year: i64 = dparts.next()?.parse().ok()?;
    let month: u32 = dparts.next()?.parse().ok()?;
    let day: u32 = dparts.next()?.parse().ok()?;
    if dparts.next().is_some()
        || !(1..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || day == 0
    {
        return None;
    }
    if day > month_len(year, month) {
        return None;
    }
    let mut tparts = time.split(':');
    let hour: i64 = tparts.next()?.parse().ok()?;
    let minute: i64 = tparts.next()?.parse().ok()?;
    if tparts.next().is_some() || !(0..24).contains(&hour) || !(0..60).contains(&minute) {
        return None;
    }
    Some(days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60)
}

/// Civil date for days since the unix epoch (Hinnant's
/// civil-from-days, inverse of [`days_from_civil`]).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Days in one month of one year (the leap rule the event
/// parser validates by). Callers pass a real month, 1-12.
fn month_len(year: i64, month: u32) -> u32 {
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][(month - 1) as usize]
}

/// The parts of a strict `YYYY-MM-DD` date the event form
/// carries, when it names a real calendar day.
#[must_use]
pub fn event_date_parts(date: &str) -> Option<(i64, u32, u32)> {
    let secs = parse_event_datetime(date, "00:00")?;
    Some(civil_from_days(secs.div_euclid(86_400)))
}

/// One month's calendar shape for the event form's date
/// picker: the blank cells before the 1st in a Monday-first
/// grid, and the month's day count. None outside the years
/// the form's parser accepts.
#[must_use]
pub fn month_calendar(year: i64, month: u32) -> Option<(u32, u32)> {
    if !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    // Day 0 of the epoch was a Thursday, index 3 Monday-first.
    let leading = (days_from_civil(year, month, 1) + 3).rem_euclid(7) as u32;
    Some((leading, month_len(year, month)))
}

/// Moves a calendar month by whole months for the date
/// picker's navigation; None when the move leaves the years
/// the form's parser accepts.
#[must_use]
pub fn shift_calendar_month(year: i64, month: u32, months: i64) -> Option<(i64, u32)> {
    if !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    let total = (year * 12 + i64::from(month) - 1).checked_add(months)?;
    let (year, month) = (total.div_euclid(12), total.rem_euclid(12) as u32 + 1);
    (1..=9999).contains(&year).then_some((year, month))
}

/// Shifts a strict `YYYY-MM-DD` date by whole days for the
/// event form's date stepper; None when the text is not a
/// real date or the shifted date leaves the years the parser
/// accepts (1 to 9999), so the stepper never invents one.
#[must_use]
pub fn shift_event_date(date: &str, days: i64) -> Option<String> {
    let secs = parse_event_datetime(date, "00:00")?;
    let day = secs.div_euclid(86_400).checked_add(days)?;
    // The shifted date must stay inside the years the parser
    // accepts, so a step past either end is None rather than
    // text the form itself would reject on the way back in.
    if !(days_from_civil(1, 1, 1)..=days_from_civil(9999, 12, 31)).contains(&day) {
        return None;
    }
    let (y, m, d) = civil_from_days(day);
    Some(format!("{y:04}-{m:02}-{d:02}"))
}

/// Shifts a strict `HH:MM` time by minutes for the event
/// form's time stepper, wrapping inside the day; None when
/// the text is not a real time.
#[must_use]
pub fn shift_event_time(time: &str, minutes: i64) -> Option<String> {
    let secs = parse_event_datetime("2026-01-01", time)?;
    // Reduce the shift first so an extreme minute count wraps
    // inside the day instead of overflowing the addition.
    let total = (secs.rem_euclid(86_400) / 60 + minutes.rem_euclid(24 * 60)).rem_euclid(24 * 60);
    Some(format!("{:02}:{:02}", total / 60, total % 60))
}

/// Percentage (0–100, rounded) of the total vote for each option.
#[must_use]
pub fn poll_percents(options: &[(String, u32)]) -> Vec<u32> {
    // The total is u64: each count may itself be u32::MAX
    // (the backend clamps per option), so a u32 sum of two
    // large counts overflows.
    let total: u64 = options.iter().map(|(_, v)| u64::from(*v)).sum();
    if total == 0 {
        return vec![0; options.len()];
    }
    options.iter().map(|(_, v)| ((u64::from(*v) * 100 + total / 2) / total) as u32).collect()
}

/// Applies tapping `tapped` in the reaction picker, given my
/// current reaction (`None` = none). Returns the new aggregate
/// counts and my new reaction. Tapping my current reaction removes
/// it; tapping another moves mine.
#[must_use]
pub fn apply_my_reaction(
    reactions: &[(String, u32)],
    current_mine: Option<&str>,
    tapped: &str,
) -> (Vec<(String, u32)>, Option<String>) {
    let mut out: Vec<(String, u32)> = reactions.to_vec();
    let adjust = |emoji: &str, delta: i64, out: &mut Vec<(String, u32)>| {
        if let Some(entry) = out.iter_mut().find(|(e, _)| e == emoji) {
            entry.1 = (i64::from(entry.1) + delta).clamp(0, i64::from(u32::MAX)) as u32;
        } else if delta > 0 {
            out.push((emoji.to_string(), delta as u32));
        }
    };
    if current_mine == Some(tapped) {
        adjust(tapped, -1, &mut out);
        out.retain(|(_, n)| *n > 0);
        return (out, None);
    }
    if let Some(old) = current_mine {
        adjust(old, -1, &mut out);
    }
    adjust(tapped, 1, &mut out);
    out.retain(|(_, n)| *n > 0);
    (out, Some(tapped.to_string()))
}

/// The first `http(s)` URL in a text, if any (used for link
/// previews). Trailing punctuation is trimmed.
#[must_use]
pub fn first_url(text: &str) -> Option<String> {
    // Scan for the scheme itself, not a word that starts with
    // it: a link in parentheses or quotes is still the first
    // link, and the earlier of an http and an https link wins.
    let start = [text.find("https://"), text.find("http://")].into_iter().flatten().min()?;
    let rest = &text[start..];
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let trimmed = rest[..end].trim_end_matches(['.', ',', ')', ']', '!', '?', '"', '\'', '>']);
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// A parsed OpenGraph preview (title + optional description).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OgData {
    /// `og:title` (or `<title>` fallback).
    pub title: String,
    /// `og:description` / meta description, if present.
    pub description: String,
}

/// Parses OpenGraph metadata out of an HTML document. Deliberately
/// small: string search over `<meta>` tags, `property` or `name`
/// attributes in either order, single or double quotes. Returns
/// `None` when no title can be found.
#[must_use]
pub fn parse_open_graph(html: &str) -> Option<OgData> {
    let title = meta_content(html, "og:title").or_else(|| html_title(html))?;
    let description = meta_content(html, "og:description")
        .or_else(|| meta_content(html, "description"))
        .unwrap_or_default();
    Some(OgData { title: decode_entities(&title), description: decode_entities(&description) })
}

/// Byte offset of `needle` in `hay` at or after `from`, comparing ASCII
/// case-insensitively. All needles used here are ASCII, so byte offsets
/// stay valid in the original string (no length-changing lowercase pass).
/// Shared with the crash scrubbers, which need the same guarantee.
pub(crate) fn find_ci(hay: &str, needle: &str, from: usize) -> Option<usize> {
    let hay_b = hay.as_bytes();
    let needle_b = needle.as_bytes();
    if needle_b.is_empty() || hay_b.len() < needle_b.len() || from > hay_b.len() - needle_b.len() {
        return None;
    }
    (from..=hay_b.len() - needle_b.len())
        .find(|&i| hay_b[i..i + needle_b.len()].eq_ignore_ascii_case(needle_b))
}

fn meta_content(html: &str, key: &str) -> Option<String> {
    let mut search_from = 0;
    while let Some(start) = find_ci(html, "<meta", search_from) {
        let end = html[start..].find('>').map_or(html.len(), |e| start + e + 1);
        let tag = &html[start..end];
        if find_ci(tag, &format!("\"{key}\""), 0).is_some()
            || find_ci(tag, &format!("'{key}'"), 0).is_some()
        {
            if let Some(content) = attr_value(tag, "content") {
                return Some(content);
            }
        }
        search_from = end;
    }
    None
}

fn attr_value(tag: &str, attr: &str) -> Option<String> {
    let needle = format!("{attr}=");
    let pos = find_ci(tag, &needle, 0)? + needle.len();
    let rest = &tag[pos..];
    let first = rest.chars().next()?;
    if first == '"' || first == '\'' {
        rest[1..].find(first).map(|e| rest[1..=e].to_string())
    } else {
        let end = rest.find(|c: char| c.is_whitespace() || c == '>').unwrap_or(rest.len());
        Some(rest[..end].to_string())
    }
}

fn html_title(html: &str) -> Option<String> {
    let start = find_ci(html, "<title>", 0)? + "<title>".len();
    let end = find_ci(html, "</title>", start)?;
    let raw = html[start..end].trim();
    if raw.is_empty() {
        None
    } else {
        Some(raw.to_string())
    }
}

fn decode_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

#[cfg(test)]
#[path = "rich_tests.rs"]
mod tests;

//! Edge-case tests for the rich-message reducers, kept
//! apart so the reducer file stays under its fence.

use super::*;

fn options() -> Vec<(String, u32)> {
    vec![("A".to_string(), 3), ("B".to_string(), 5), ("C".to_string(), 0)]
}

#[test]
fn duplicated_selections_and_ballots_count_once() {
    // A stored selection with a duplicate index retracts
    // one vote, not two.
    let (opts, mine) = apply_vote(&options(), &[1, 1], false, 2);
    assert_eq!(opts[1].1, 4);
    assert_eq!(opts[2].1, 1);
    assert_eq!(mine, vec![2]);
    // A duplicated voter ballot: the last one is the
    // voter's selection, and replacing it moves one vote.
    let ballots = vec![("voter".to_owned(), vec![0]), ("voter".to_owned(), vec![1, 1])];
    let PollTally { options: opts, ballots, .. } =
        apply_poll_ballot(&options(), &[], &ballots, "voter", false, &[2]);
    assert_eq!(opts[0].1, 3, "the stale first ballot never counted");
    assert_eq!(opts[1].1, 4);
    assert_eq!(opts[2].1, 1);
    assert_eq!(ballots, vec![("voter".to_owned(), vec![2])]);
    // Event ballots dedupe the same way.
    let tally = apply_event_response(
        None,
        &[
            ("a".to_owned(), crate::model::EventRsvp::Going),
            ("a".to_owned(), crate::model::EventRsvp::Maybe),
        ],
        "b",
        false,
        crate::model::EventRsvp::Going,
    );
    assert_eq!((tally.going, tally.maybe, tally.not_going), (1, 1, 0));
    assert_eq!(tally.ballots.len(), 2);
    let retracted = retract_event_response(&tally.ballots);
    assert_eq!((retracted.going, retracted.maybe), (1, 1));
}

#[test]
fn event_date_and_time_steps_stay_in_range() {
    assert_eq!(shift_event_date("2026-12-31", 1).as_deref(), Some("2027-01-01"));
    assert_eq!(shift_event_date("9999-12-31", 1), None);
    assert_eq!(shift_event_date("0001-01-01", -1), None);
    assert_eq!(shift_event_date("2026-01-01", i64::MAX), None);
    assert_eq!(shift_event_date("2026-01-01", i64::MIN), None);
    assert_eq!(shift_calendar_month(2026, 12, 1), Some((2027, 1)));
    assert_eq!(shift_calendar_month(2026, 1, i64::MAX), None);
    assert_eq!(shift_calendar_month(2026, 1, i64::MIN), None);
    assert_eq!(shift_event_time("23:45", 15).as_deref(), Some("00:00"));
    assert_eq!(
        shift_event_time("10:00", i64::MAX).as_deref(),
        shift_event_time("10:00", i64::MAX.rem_euclid(24 * 60)).as_deref()
    );
}

#[test]
fn first_url_takes_the_earliest_scheme_and_keeps_balanced_brackets() {
    assert_eq!(
        first_url("see https://a.example/x then http://b.example/y").as_deref(),
        Some("https://a.example/x")
    );
    assert_eq!(
        first_url("(HTTPS://Example.com/Path).").as_deref(),
        Some("HTTPS://Example.com/Path")
    );
    assert_eq!(
        first_url("https://en.wikipedia.org/wiki/X_(disambiguation) done").as_deref(),
        Some("https://en.wikipedia.org/wiki/X_(disambiguation)")
    );
    assert_eq!(first_url("a bare https:// in prose"), None);
    assert_eq!(first_url("xhttps://example.com is a word"), None);
    assert_eq!(
        first_url("bare https:// then https://real.example").as_deref(),
        Some("https://real.example")
    );
}

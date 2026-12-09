//! Tests for rich text parsing (split from rich.rs).
use super::*;

/// A vote on a wire-supplied u32::MAX tally saturates
/// instead of overflowing.
#[test]
fn a_vote_on_a_wire_max_poll_tally_saturates() {
    let (options, mine) = apply_vote(&[("A".to_owned(), u32::MAX)], &[], false, 0);
    assert_eq!(options[0].1, u32::MAX);
    assert_eq!(mine, vec![0]);
}

/// A reaction on a wire-supplied u32::MAX count stays
/// at the maximum instead of wrapping to 0 and losing
/// the row.
#[test]
fn a_reaction_on_a_wire_max_count_saturates() {
    let (out, mine) = apply_my_reaction(&[("\u{1f44d}".to_owned(), u32::MAX)], None, "\u{1f44d}");
    assert_eq!(out, vec![("\u{1f44d}".to_owned(), u32::MAX)]);
    assert_eq!(mine.as_deref(), Some("\u{1f44d}"));
}

fn options() -> Vec<(String, u32)> {
    vec![("A".to_string(), 3), ("B".to_string(), 5), ("C".to_string(), 0)]
}

#[test]
fn single_choice_vote_moves_exactly_one_vote() {
    let (opts, mine) = apply_vote(&options(), &[], false, 1);
    assert_eq!(opts[1].1, 6);
    assert_eq!(mine, vec![1]);
    // Switch: B loses one, C gains one, total conserved.
    let (opts, mine) = apply_vote(&opts, &mine, false, 2);
    assert_eq!(opts[1].1, 5);
    assert_eq!(opts[2].1, 1);
    assert_eq!(opts.iter().map(|(_, v)| v).sum::<u32>(), 9);
    assert_eq!(mine, vec![2]);
    // Retract by voting the same option again.
    let (opts, mine) = apply_vote(&opts, &mine, false, 2);
    assert_eq!(opts[2].1, 0);
    assert!(mine.is_empty());
}

#[test]
fn multiple_choice_toggles_independently() {
    let (opts, mine) = apply_vote(&options(), &[], true, 0);
    let (opts, mine) = apply_vote(&opts, &mine, true, 2);
    assert_eq!(mine, vec![0, 2]);
    assert_eq!(opts[0].1, 4);
    assert_eq!(opts[2].1, 1);
    let (opts, mine) = apply_vote(&opts, &mine, true, 0);
    assert_eq!(mine, vec![2]);
    assert_eq!(opts[0].1, 3);
}

#[test]
fn poll_ballot_replaces_the_voters_previous_selection() {
    let ballots: Vec<(String, Vec<usize>)> = Vec::new();
    // A voter's first ballot adds to the baseline counts.
    let PollTally { options: opts, my_votes: mine, ballots } =
        apply_poll_ballot(&options(), &[], &ballots, "voter@s.whatsapp.net", false, &[1]);
    assert_eq!(opts[1].1, 6);
    assert!(mine.is_empty());
    // The same voter changing their mind moves the vote, it
    // never counts twice.
    let PollTally { options: opts, ballots, .. } =
        apply_poll_ballot(&opts, &mine, &ballots, "voter@s.whatsapp.net", false, &[2]);
    assert_eq!(opts[1].1, 5);
    assert_eq!(opts[2].1, 1);
    assert_eq!(opts.iter().map(|(_, v)| v).sum::<u32>(), 9);
    // Re-applying the identical ballot is a no-op.
    let PollTally { options: opts, ballots, .. } =
        apply_poll_ballot(&opts, &[], &ballots, "voter@s.whatsapp.net", false, &[2]);
    assert_eq!(opts.iter().map(|(_, v)| v).sum::<u32>(), 9);
    // An empty selection clears the ballot and its count.
    let PollTally { options: opts, ballots, .. } =
        apply_poll_ballot(&opts, &[], &ballots, "voter@s.whatsapp.net", false, &[]);
    assert_eq!(opts[2].1, 0);
    assert!(ballots.is_empty());
}

#[test]
fn poll_ballot_from_me_replaces_my_votes_not_a_ballot() {
    let PollTally { options: opts, my_votes: mine, ballots } =
        apply_poll_ballot(&options(), &[0], &[], "10000000001@s.whatsapp.net", true, &[2]);
    assert_eq!(opts[0].1, 2);
    assert_eq!(opts[2].1, 1);
    assert_eq!(mine, vec![2]);
    assert!(ballots.is_empty());
    // Out-of-range selections are dropped, never counted; the
    // ballot they replace is still retracted.
    let PollTally { options: opts, my_votes: mine, .. } =
        apply_poll_ballot(&opts, &mine, &ballots, "x", true, &[9]);
    assert!(mine.is_empty());
    assert_eq!(opts.iter().map(|(_, v)| v).sum::<u32>(), 7);
}

#[test]
fn poll_percents_round_and_handle_zero() {
    assert_eq!(poll_percents(&options()), vec![38, 63, 0]);
    assert_eq!(poll_percents(&[("X".into(), 0)]), vec![0]);
}

#[test]
fn poll_percents_survive_wire_maximum_counts() {
    let maxed = [("A".to_owned(), u32::MAX), ("B".to_owned(), u32::MAX)];
    assert_eq!(poll_percents(&maxed), vec![50, 50]);
}

#[test]
fn reaction_toggle_adds_moves_and_removes() {
    let base = vec![("👍".to_string(), 2u32)];
    let (out, mine) = apply_my_reaction(&base, None, "❤️");
    assert_eq!(mine.as_deref(), Some("❤️"));
    assert!(out.contains(&("❤️".to_string(), 1)));
    // Move mine from ❤️ to 👍.
    let (out, mine) = apply_my_reaction(&out, mine.as_deref(), "👍");
    assert_eq!(mine.as_deref(), Some("👍"));
    assert!(!out.iter().any(|(e, _)| e == "❤️"), "old reaction removed at zero");
    assert!(out.contains(&("👍".to_string(), 3)));
    // Tap again to remove.
    let (out, mine) = apply_my_reaction(&out, mine.as_deref(), "👍");
    assert_eq!(mine, None);
    assert!(out.contains(&("👍".to_string(), 2)));
}

#[test]
fn first_url_trims_trailing_punctuation() {
    assert_eq!(
        first_url("cek https://example.com/a?b=1, bagus").as_deref(),
        Some("https://example.com/a?b=1")
    );
    assert_eq!(first_url("no link in this text"), None);
}

#[test]
fn open_graph_survives_unicode_before_the_meta_tags() {
    // U+0130 lowercases to two chars; a lowercase-then-slice parser
    // panics or misreads here. The parser must keep original offsets.
    let html = "<html><head><title>\u{130}stanbul Guide</title><meta property=\"og:description\" content=\"A City Guide\"></head></html>";
    let og = parse_open_graph(html).expect("og data");
    assert_eq!(og.description, "A City Guide");
    assert!(og.title.contains("stanbul Guide"));
}

#[test]
fn event_responses_aggregate_last_response_wins() {
    use crate::model::EventRsvp::{Going, Maybe, NotGoing};
    // Two responders answer; tallies derive from ballots.
    let t = apply_event_response(None, &[], "a@s.whatsapp.net", false, Going);
    assert_eq!((t.going, t.maybe, t.not_going), (1, 0, 0));
    let t = apply_event_response(None, &t.ballots, "b@s.whatsapp.net", false, Maybe);
    assert_eq!((t.going, t.maybe, t.not_going), (1, 1, 0));
    // A changed mind moves the count, never doubles it.
    let t = apply_event_response(None, &t.ballots, "a@s.whatsapp.net", false, NotGoing);
    assert_eq!((t.going, t.maybe, t.not_going), (0, 1, 1));
    // Re-applying the same answer is a no-op.
    let t2 = apply_event_response(None, &t.ballots, "a@s.whatsapp.net", false, NotGoing);
    assert_eq!(t, t2);
    // My own answer lives outside the ballots and counts.
    let t = apply_event_response(t.my_rsvp, &t.ballots, "", true, Going);
    assert_eq!((t.going, t.maybe, t.not_going), (1, 1, 1));
    assert_eq!(t.my_rsvp, Some(Going));
    assert_eq!(t.ballots.len(), 2, "my ballot never enters the responder list");
    // Retraction clears mine and recounts from the ballots.
    let t = retract_event_response(&t.ballots);
    assert_eq!((t.going, t.maybe, t.not_going), (0, 1, 1));
    assert_eq!(t.my_rsvp, None);
}

#[test]
fn event_datetime_parser_is_strict() {
    // 2026-11-29 19:00 UTC.
    assert_eq!(parse_event_datetime("2026-11-29", "19:00"), Some(1_795_978_800));
    assert_eq!(parse_event_datetime("2026-02-29", "10:00"), None, "2026 is not a leap year");
    assert!(parse_event_datetime("2024-02-29", "10:00").is_some(), "2024 is a leap year");
    assert_eq!(parse_event_datetime("2026-13-01", "10:00"), None);
    assert_eq!(parse_event_datetime("2026-11-31", "10:00"), None);
    assert_eq!(parse_event_datetime("2026-11-29", "24:00"), None);
    assert_eq!(parse_event_datetime("2026-11-29", "19:60"), None);
    assert_eq!(parse_event_datetime("29-11-2026", "19:00"), None);
    assert_eq!(parse_event_datetime("2026-11-29", "7pm"), None);
    assert_eq!(parse_event_datetime("", "19:00"), None);
}

#[test]
fn event_datetime_rejects_a_year_whose_seconds_overflow() {
    assert_eq!(parse_event_datetime("999999999999-01-01", "00:00"), None);
    assert_eq!(parse_event_datetime("300000000000-06-15", "12:30"), None);
    assert_eq!(shift_event_date("2026-12-31", 1).as_deref(), Some("2027-01-01"));
    assert_eq!(shift_event_date("2024-02-28", 1).as_deref(), Some("2024-02-29"));
    assert_eq!(shift_event_date("2026-03-01", -1).as_deref(), Some("2026-02-28"));
    assert_eq!(shift_event_date("not-a-date", 1), None);
    assert_eq!(shift_event_time("23:45", 15).as_deref(), Some("00:00"));
    assert_eq!(shift_event_time("00:00", -15).as_deref(), Some("23:45"));
    assert_eq!(shift_event_time("7pm", 15), None);
}

#[test]
fn month_calendar_shapes_the_picker_grid() {
    // 1 Dec 2026 is a Tuesday: one Monday-first blank.
    assert_eq!(month_calendar(2026, 12), Some((1, 31)));
    // February follows the leap rule.
    assert_eq!(month_calendar(2024, 2).map(|(_, days)| days), Some(29));
    assert_eq!(month_calendar(2026, 2).map(|(_, days)| days), Some(28));
    assert_eq!(month_calendar(2026, 13), None);
    assert_eq!(month_calendar(0, 1), None);
    assert_eq!(event_date_parts("2026-12-08"), Some((2026, 12, 8)));
    assert_eq!(event_date_parts("2026-02-29"), None);
    assert_eq!(shift_calendar_month(2026, 12, 1), Some((2027, 1)));
    assert_eq!(shift_calendar_month(2026, 1, -1), Some((2025, 12)));
    assert_eq!(shift_calendar_month(9999, 12, 1), None);
}

#[test]
fn calendar_shifts_round_trip_across_leap_and_century_years() {
    // Every month of a leap year, a plain year, a century
    // year that is not leap, and a 400-year leap: shifting
    // by the month's length lands on the same day of the
    // next month, and shifting back returns the start.
    for year in [1900, 2000, 2024, 2026, 2100] {
        for month in 1..=12u32 {
            let (_, days) = month_calendar(year, month).expect("calendar");
            let start = format!("{year:04}-{month:02}-01");
            let (next_year, next_month) = shift_calendar_month(year, month, 1).expect("next month");
            let shifted = shift_event_date(&start, i64::from(days)).expect("shift");
            assert_eq!(shifted, format!("{next_year:04}-{next_month:02}-01"), "{start}");
            assert_eq!(
                shift_event_date(&shifted, -i64::from(days)).as_deref(),
                Some(start.as_str())
            );
            assert_eq!(shift_calendar_month(next_year, next_month, -1), Some((year, month)));
        }
    }
}

#[test]
fn month_calendar_leading_blanks_advance_with_the_month_length() {
    // The Monday-first blank count of a month plus its day
    // count, modulo a week, is the next month's blank count:
    // the picker grid never gains or loses a weekday.
    for year in [1999, 2024, 2026, 2031] {
        for month in 1..=12u32 {
            let (leading, days) = month_calendar(year, month).expect("calendar");
            assert!(leading < 7, "{year}-{month} leading {leading}");
            let (next_year, next_month) = shift_calendar_month(year, month, 1).expect("next month");
            let (next_leading, _) = month_calendar(next_year, next_month).expect("next calendar");
            assert_eq!(next_leading, (leading + days) % 7, "{year}-{month}");
        }
    }
    assert_eq!(month_calendar(10000, 1), None);
    assert_eq!(month_calendar(2026, 0), None);
}

#[test]
fn calendar_shifts_refuse_to_leave_the_supported_years() {
    assert_eq!(shift_event_date("0001-01-01", -1), None);
    assert_eq!(shift_event_date("9999-12-31", 1), None);
    assert_eq!(shift_event_date("2026-01-01", i64::MAX), None);
    assert_eq!(shift_event_date("2026-01-01", i64::MIN), None);
    assert_eq!(shift_calendar_month(2026, 6, i64::MAX), None);
    assert_eq!(shift_calendar_month(2026, 6, i64::MIN), None);
    assert_eq!(shift_calendar_month(1, 1, -1), None);
    // The largest in-range month move still lands exactly.
    assert_eq!(shift_calendar_month(1, 1, 119_987), Some((9999, 12)));
    assert_eq!(shift_calendar_month(9999, 12, -119_987), Some((1, 1)));
}

#[test]
fn event_time_shifts_wrap_and_round_trip_at_any_magnitude() {
    for start in ["00:00", "00:14", "12:30", "23:45", "23:59"] {
        for minutes in [1i64, 15, 90, 1_439, 1_440, -1, -1_441, i64::MAX, i64::MIN] {
            let shifted = shift_event_time(start, minutes).expect("shift");
            // Shifting back by the same count, reduced the
            // same way, returns the start of the day cycle.
            let back = shift_event_time(&shifted, -minutes.rem_euclid(1_440)).expect("shift back");
            assert_eq!(back, start, "{start} by {minutes}");
        }
    }
    assert_eq!(shift_event_time("24:00", 15), None);
    assert_eq!(shift_event_time("12:60", 15), None);
    assert_eq!(shift_event_time("", 15), None);
}

#[test]
fn calendar_month_shifts_stay_inside_the_accepted_years() {
    assert_eq!(shift_calendar_month(2026, 6, 0), Some((2026, 6)));
    assert_eq!(shift_calendar_month(2026, 6, 25), Some((2028, 7)));
    assert_eq!(shift_calendar_month(2026, 6, -25), Some((2024, 5)));
    assert_eq!(shift_calendar_month(1, 1, -1), None);
    assert_eq!(shift_calendar_month(2026, 0, 1), None);
    assert_eq!(shift_calendar_month(2026, 13, 1), None);
    assert_eq!(shift_calendar_month(0, 6, 1), None);
    assert_eq!(shift_calendar_month(10_000, 6, -1), None);
    assert_eq!(shift_calendar_month(2026, 6, i64::MAX), None);
    assert_eq!(shift_calendar_month(2026, 6, i64::MIN), None);
}

#[test]
fn event_date_shifts_cross_leap_and_year_edges_only_inside_range() {
    assert_eq!(shift_event_date("2024-02-29", 365).as_deref(), Some("2025-02-28"));
    assert_eq!(shift_event_date("2026-01-31", 1).as_deref(), Some("2026-02-01"));
    assert_eq!(shift_event_date("2026-12-31", 0).as_deref(), Some("2026-12-31"));
    assert_eq!(shift_event_date("9999-12-31", 1), None);
    assert_eq!(shift_event_date("0001-01-01", -1), None);
    assert_eq!(shift_event_date("2026-06-15", i64::MAX), None);
    assert_eq!(shift_event_date("2026-06-15", i64::MIN), None);
    assert_eq!(shift_event_date("2026-02-29", 1), None);
    // Every shifted date parses back to the same parts.
    let shifted = shift_event_date("2026-06-15", 200).expect("in range");
    assert_eq!(event_date_parts(&shifted), Some((2027, 1, 1)));
}

#[test]
fn event_time_shifts_wrap_the_day_for_any_step() {
    assert_eq!(shift_event_time("12:30", 0).as_deref(), Some("12:30"));
    assert_eq!(shift_event_time("12:30", 24 * 60).as_deref(), Some("12:30"));
    assert_eq!(shift_event_time("12:30", -24 * 60 - 30).as_deref(), Some("12:00"));
    assert_eq!(shift_event_time("00:00", i64::MAX).as_deref(), Some("18:07"));
    assert_eq!(shift_event_time("00:00", i64::MIN).as_deref(), Some("05:52"));
    assert_eq!(shift_event_time("24:00", 15), None);
    assert_eq!(shift_event_time("12:60", 15), None);
    assert_eq!(shift_event_time("", 15), None);
}

#[test]
fn retracting_with_no_ballots_is_an_empty_tally() {
    let t = retract_event_response(&[]);
    assert_eq!((t.going, t.maybe, t.not_going), (0, 0, 0));
    assert_eq!(t.my_rsvp, None);
    assert!(t.ballots.is_empty());
}

#[test]
fn open_graph_parses_fixture_variants() {
    let html = r#"<html><head>
        <meta property="og:title" content="Judul &amp; Berita">
        <meta name="description" content="Ringkasan singkat">
        <meta property="og:description" content="Deskripsi OG">
    </head></html>"#;
    let og = parse_open_graph(html).expect("og");
    assert_eq!(og.title, "Judul & Berita");
    assert_eq!(og.description, "Deskripsi OG");
    // Attribute order flipped + single quotes.
    let html2 = "<meta content='Judul Lain' property='og:title'>";
    assert_eq!(parse_open_graph(html2).expect("og2").title, "Judul Lain");
    // Title-tag fallback.
    let html3 = "<html><head><title>  Hanya Title  </title></head></html>";
    assert_eq!(parse_open_graph(html3).expect("og3").title, "Hanya Title");
    assert_eq!(parse_open_graph("<p>kosong</p>"), None);
}
#[test]
fn poll_reducers_normalize_duplicated_stored_selections() {
    let options = vec![("A".to_owned(), 2u32), ("B".to_owned(), 1u32), ("C".to_owned(), 0u32)];
    // My stored selection repeats A and points outside
    // the poll: moving my vote decrements A once only.
    let (options, mine) = apply_vote(&options, &[0, 0, 99], false, 1);
    assert_eq!(options[0].1, 1);
    assert_eq!(options[1].1, 2);
    assert_eq!(mine, [1]);
    // Retracting a duplicated selection also moves once.
    let (options, mine) = apply_vote(&options, &[1, 1], false, 1);
    assert_eq!(options[1].1, 1);
    assert!(mine.is_empty());
    // An out-of-range vote changes no counts and still
    // returns a normalized selection.
    let (options, mine) = apply_vote(&options, &[2, 2, 7], true, 99);
    assert_eq!(options[2].1, 0);
    assert_eq!(mine, [2]);
}

#[test]
fn poll_ballots_are_idempotent_and_count_each_voter_once() {
    let options = vec![("A".to_owned(), 0u32), ("B".to_owned(), 0u32)];
    // Unsorted, duplicated, out-of-range selections
    // normalize; re-applying the same ballot is a no-op.
    let tally = apply_poll_ballot(&options, &[], &[], "ana", false, &[1, 0, 1, 42]);
    assert_eq!(tally.options[0].1, 1);
    assert_eq!(tally.options[1].1, 1);
    let again =
        apply_poll_ballot(&tally.options, &tally.my_votes, &tally.ballots, "ana", false, &[0, 1]);
    assert_eq!(again.options, tally.options);
    assert_eq!(again.ballots, tally.ballots);
    // A duplicated stored ballot for one voter counts
    // once when that voter clears their vote.
    let duplicated = vec![("ana".to_owned(), vec![0usize]), ("ana".to_owned(), vec![0usize, 1])];
    let cleared = apply_poll_ballot(&again.options, &[], &duplicated, "ana", false, &[]);
    assert_eq!(cleared.options[0].1, 0);
    assert_eq!(cleared.options[1].1, 0);
    assert!(cleared.ballots.is_empty());
    // Total votes always equal the sum of ballot sizes
    // plus my own selection.
    let tally = apply_poll_ballot(&cleared.options, &[0], &[], "me", true, &[1]);
    let tally =
        apply_poll_ballot(&tally.options, &tally.my_votes, &tally.ballots, "bima", false, &[0, 1]);
    let total: u32 = tally.options.iter().map(|(_, n)| n).sum();
    let ballots: usize = tally.ballots.iter().map(|(_, s)| s.len()).sum();
    assert_eq!(total as usize, ballots + tally.my_votes.len());
}

#[test]
fn event_tallies_count_each_responder_once() {
    use crate::model::EventRsvp::{Going, Maybe, NotGoing};
    // A duplicated stored ballot: last answer wins and
    // the responder counts once.
    let duplicated =
        vec![("ana".to_owned(), Going), ("bima".to_owned(), Maybe), ("ana".to_owned(), NotGoing)];
    let tally = apply_event_response(None, &duplicated, "citra", false, Going);
    assert_eq!((tally.going, tally.maybe, tally.not_going), (1, 1, 1));
    assert_eq!(tally.ballots.len(), 3);
    // Re-applying the same answers is a no-op.
    let again = apply_event_response(tally.my_rsvp, &tally.ballots, "ana", false, NotGoing);
    assert_eq!(again, tally);
    // Retraction also deduplicates what it keeps.
    let retracted = retract_event_response(&duplicated);
    assert_eq!((retracted.going, retracted.maybe, retracted.not_going), (0, 1, 1));
    assert_eq!(retracted.ballots.len(), 2);
}

#[test]
fn first_url_finds_wrapped_and_earlier_links() {
    assert_eq!(
        first_url("look (https://example.com/page).").as_deref(),
        Some("https://example.com/page")
    );
    assert_eq!(
        first_url("say \"https://example.com/a\" ok").as_deref(),
        Some("https://example.com/a")
    );
    assert_eq!(
        first_url("http://first.example/a https://second.example/b").as_deref(),
        Some("http://first.example/a")
    );
    assert_eq!(first_url("no scheme example.com/a"), None);
    assert_eq!(first_url(""), None);
}

#[test]
fn event_datetime_calendar_edges() {
    // Leap years follow the Gregorian rule, including the
    // century exceptions.
    assert!(parse_event_datetime("2024-02-29", "12:00").is_some());
    assert!(parse_event_datetime("2000-02-29", "12:00").is_some());
    assert!(parse_event_datetime("1900-02-29", "12:00").is_none());
    assert!(parse_event_datetime("2026-02-29", "12:00").is_none());
    assert!(parse_event_datetime("2026-04-31", "12:00").is_none());
    assert!(parse_event_datetime("2026-01-01", "24:00").is_none());
    assert!(parse_event_datetime("2026-01-01", "23:60").is_none());
    assert!(parse_event_datetime("0000-01-01", "00:00").is_none());
    assert!(parse_event_datetime("10000-01-01", "00:00").is_none());
    // The epoch itself, and one minute before it.
    assert_eq!(parse_event_datetime("1970-01-01", "00:00"), Some(0));
    assert_eq!(parse_event_datetime("1969-12-31", "23:59"), Some(-60));
    assert_eq!(event_date_parts("2026-12-09"), Some((2026, 12, 9)));
    assert_eq!(event_date_parts("2026-13-01"), None);
}

#[test]
fn calendar_shift_edges() {
    assert_eq!(month_calendar(2024, 2).unwrap().1, 29);
    assert_eq!(month_calendar(1900, 2).unwrap().1, 28);
    assert_eq!(month_calendar(2026, 13), None);
    assert_eq!(month_calendar(0, 1), None);
    assert_eq!(shift_calendar_month(2026, 12, 1), Some((2027, 1)));
    assert_eq!(shift_calendar_month(2026, 1, -1), Some((2025, 12)));
    assert_eq!(shift_calendar_month(9999, 12, 1), None);
    assert_eq!(shift_calendar_month(1, 1, -1), None);
    assert_eq!(shift_calendar_month(2026, 6, i64::MAX), None);
    assert_eq!(shift_event_date("2026-12-31", 1).as_deref(), Some("2027-01-01"));
    assert_eq!(shift_event_date("2024-02-28", 1).as_deref(), Some("2024-02-29"));
    assert_eq!(shift_event_date("9999-12-31", 1), None);
    assert_eq!(shift_event_date("not a date", 1), None);
    assert_eq!(shift_event_time("23:59", 1).as_deref(), Some("00:00"));
    assert_eq!(shift_event_time("00:00", -1).as_deref(), Some("23:59"));
    assert_eq!(shift_event_time("12:00", i64::MAX).as_deref(), Some("06:07"));
    assert_eq!(shift_event_time("25:00", 1), None);
}

#[test]
fn poll_percents_and_reaction_edges() {
    let options = vec![("a".to_owned(), 1), ("b".to_owned(), 1), ("c".to_owned(), 1)];
    assert_eq!(poll_percents(&options), vec![33, 33, 33]);
    assert_eq!(poll_percents(&[]), Vec::<u32>::new());
    assert_eq!(
        poll_percents(&[("a".to_owned(), u32::MAX), ("b".to_owned(), u32::MAX)]),
        vec![50, 50]
    );
    // A saturated count stays saturated instead of wrapping.
    let (out, mine) = apply_my_reaction(&[("x".to_owned(), u32::MAX)], None, "x");
    assert_eq!(out, vec![("x".to_owned(), u32::MAX)]);
    assert_eq!(mine.as_deref(), Some("x"));
    // Removing my only reaction drops the entry entirely.
    let (out, mine) = apply_my_reaction(&[("x".to_owned(), 1)], Some("x"), "x");
    assert!(out.is_empty());
    assert_eq!(mine, None);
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

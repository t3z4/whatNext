//! Time conversion and formatting: unix timestamps to local days and display strings. Split out of `live/mod.rs` under the module fences successor-swap pattern (see MODULES.md).

/// The device's local zone, resolved once: the `TZ`
/// environment variable when it names an IANA zone, else
/// the system zone. `None` when neither resolves, in
/// which case every helper below falls back to UTC.
pub(crate) fn local_zone() -> Option<tz::TimeZoneRef<'static>> {
    static ZONE: std::sync::OnceLock<Option<tz::TimeZoneRef<'static>>> = std::sync::OnceLock::new();
    *ZONE.get_or_init(|| {
        if let Ok(tz) = std::env::var("TZ") {
            let name = tz.trim().trim_start_matches(':');
            if !name.is_empty() {
                if let Some(zone) = tzdb::tz_by_name(name) {
                    return Some(zone);
                }
                // A TZ that names a zoneinfo file path
                // rather than a bare zone name.
                if let Some(idx) = name.rfind("zoneinfo/") {
                    if let Some(zone) = tzdb::tz_by_name(&name[idx + "zoneinfo/".len()..]) {
                        return Some(zone);
                    }
                }
            }
        }
        tzdb::local_tz()
    })
}

/// Seconds the zone is ahead of UTC at `timestamp`
/// (negative when behind), DST included.
pub(crate) fn utc_offset_in_zone(timestamp: i64, zone: Option<tz::TimeZoneRef<'static>>) -> i64 {
    zone.and_then(|zone| zone.find_local_time_type(timestamp).ok())
        .map_or(0, |local| i64::from(local.ut_offset()))
}

/// The local calendar day containing `timestamp`, as a
/// count of days since the unix epoch on the local
/// grid: the day a local reader would name for it.
pub(crate) fn local_day_in_zone(timestamp: i64, zone: Option<tz::TimeZoneRef<'static>>) -> i64 {
    (timestamp + utc_offset_in_zone(timestamp, zone)).div_euclid(86_400)
}

/// [`local_day_in_zone`] for the device's local zone.
pub(crate) fn local_day(timestamp: i64) -> i64 {
    local_day_in_zone(timestamp, local_zone())
}

/// The unix instant a local wall-clock reading names,
/// in the given zone. The input is a wall time encoded
/// as if it were UTC (the shape
/// `core::rich::parse_event_datetime` returns for the
/// event form's date and time fields).
///
/// A reading near a DST transition can name two
/// instants (the fall-back hour happens twice) or none
/// (the spring-forward hour is skipped). The candidates
/// come from every offset in force around the reading:
/// an exact occurrence wins, the earliest when there
/// are two; with no occurrence the reading shifts
/// forward out of the gap, the way the platform
/// calendars resolve it, so it displays as the reading
/// plus the skipped hour instead of an hour before it.
pub(crate) fn unix_from_wall_in_zone(wall: i64, zone: Option<tz::TimeZoneRef<'static>>) -> i64 {
    let mut offsets: Vec<i64> = Vec::new();
    for probe in [wall - 86_400, wall, wall + 86_400] {
        let offset = utc_offset_in_zone(probe, zone);
        if !offsets.contains(&offset) {
            offsets.push(offset);
        }
    }
    let mut candidates: Vec<i64> = offsets.iter().map(|offset| wall - offset).collect();
    candidates.sort_unstable();
    candidates.dedup();
    let renders = |ts: i64| ts + utc_offset_in_zone(ts, zone);
    if let Some(ts) = candidates.iter().copied().find(|ts| renders(*ts) == wall) {
        return ts;
    }
    if let Some(ts) =
        candidates.iter().copied().filter(|ts| renders(*ts) > wall).min_by_key(|ts| renders(*ts))
    {
        return ts;
    }
    wall - utc_offset_in_zone(wall, zone)
}

/// [`unix_from_wall_in_zone`] for the device's local zone.
pub(crate) fn unix_from_local_wall(wall: i64) -> i64 {
    unix_from_wall_in_zone(wall, local_zone())
}

/// The next whole hour on the zone's local wall clock
/// after `now`, as a unix instant: strictly after `now`,
/// and reading `HH:00` locally. Rounding on the local
/// grid, not the UTC grid, is what makes this hold in
/// zones whose offset is not a whole hour (Asia/Kolkata
/// at UTC+5:30 would otherwise open at `:30`). A next
/// hour that falls in a DST spring-forward gap resolves
/// forward out of the gap through
/// [`unix_from_wall_in_zone`], so it still reads as a
/// whole local hour.
pub(crate) fn next_local_round_hour_in_zone(
    now: i64,
    zone: Option<tz::TimeZoneRef<'static>>,
) -> i64 {
    let wall = now + utc_offset_in_zone(now, zone);
    let mut next_wall = (wall.div_euclid(3600) + 1) * 3600;
    loop {
        let ts = unix_from_wall_in_zone(next_wall, zone);
        if ts > now {
            return ts;
        }
        next_wall += 3600;
    }
}

/// [`next_local_round_hour_in_zone`] for the device's
/// local zone.
pub(crate) fn next_local_round_hour(now: i64) -> i64 {
    next_local_round_hour_in_zone(now, local_zone())
}

/// Unix seconds → "HH:MM" in the given zone (display only).
pub(crate) fn fmt_time_in_zone(timestamp: i64, zone: Option<tz::TimeZoneRef<'static>>) -> String {
    let secs = (timestamp + utc_offset_in_zone(timestamp, zone)).rem_euclid(86_400);
    format!("{:02}:{:02}", secs / 3600, (secs % 3600) / 60)
}

/// Unix seconds → "HH:MM" in the local zone (display
/// only): a message sent at 15:28 local reads 15:28,
/// like on every other client.
pub(crate) fn fmt_time(timestamp: i64) -> String {
    fmt_time_in_zone(timestamp, local_zone())
}

pub(crate) const MONTH_NAMES: [&str; 12] = [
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

/// Converts a count of days since the unix epoch into a
/// (year, month, day) civil date (the standard days-from-civil
/// inverse, valid across the whole timestamp range we handle).
pub(crate) fn civil_from_days(z: i64) -> (i64, u32, u32) {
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

/// The day-separator label core, with the zone and the
/// current instant passed in so tests can pin both:
/// "Today" or "Yesterday" relative to the current local
/// day, else the full date ("14 November 2026"). Day
/// boundaries follow the same local day grid [`fmt_time`]
/// uses, so a message's day label always agrees with its
/// clock time. Display form: the relative words and the
/// month name follow the active locale.
pub(crate) fn fmt_day_in_zone(
    timestamp: i64,
    now: i64,
    zone: Option<tz::TimeZoneRef<'static>>,
) -> String {
    let day = local_day_in_zone(timestamp, zone);
    let today = local_day_in_zone(now, zone);
    match day - today {
        0 => crate::i18n::t("time.today"),
        -1 => crate::i18n::t("time.yesterday"),
        _ => {
            let (y, m, d) = civil_from_days(day);
            format!("{d} {} {y}", crate::i18n::month_name(m))
        }
    }
}

/// The day-separator label for a unix timestamp.
pub(crate) fn fmt_day(timestamp: i64) -> String {
    fmt_day_in_zone(timestamp, crate::state::now_unix() as i64, local_zone())
}

/// The canonical form of [`fmt_day`]: the relative words are
/// always the English "Today"/"Yesterday" and the month names
/// always [`MONTH_NAMES`], whatever the active locale. This is
/// the only form that may be STORED as a message's day label:
/// the sort, jump, and compact-date code in `core::filter` and
/// the panels matches and parses those exact tokens, so a
/// localized label stored there ("Hari ini", "Kemarin") falls
/// through every match and the message sorts as the oldest day
/// and loses its clock in compact rows. Paint surfaces turn a
/// stored label back into the reader's language with
/// [`day_label_display`]. The day DECISION uses the same local
/// grid as [`fmt_day`]; only the words are canonical.
pub(crate) fn fmt_day_canonical(timestamp: i64) -> String {
    let day = local_day(timestamp);
    let today = local_day(crate::state::now_unix() as i64);
    match day - today {
        0 => "Today".to_owned(),
        -1 => "Yesterday".to_owned(),
        _ => {
            let (y, m, d) = civil_from_days(day);
            format!("{d} {} {y}", MONTH_NAMES[(m - 1) as usize])
        }
    }
}

/// The display form of a STORED (canonical) day label: the
/// relative words are translated into the active locale, and
/// a full-date label is re-rendered with the locale's month
/// name, so a stored label paints exactly what [`fmt_day`]
/// would say for the same day. A label that parses as neither
/// passes through unchanged.
#[must_use]
pub(crate) fn day_label_display(label: &str) -> String {
    match label {
        "Today" => crate::i18n::t("time.today"),
        "Yesterday" => crate::i18n::t("time.yesterday"),
        _ => {
            let mut parts = label.split_whitespace();
            let parsed = (parts.next(), parts.next(), parts.next(), parts.next());
            if let (Some(d), Some(month), Some(y), None) = parsed {
                if let Some(m) = MONTH_NAMES.iter().position(|name| *name == month) {
                    return format!("{d} {} {y}", crate::i18n::month_name(m as u32 + 1));
                }
            }
            label.to_owned()
        }
    }
}

/// The event card's when line for a unix-second start (and
/// optional end): "29 November 2026 · 19:00", with the end
/// appended as " – 22:00" on the same day or with its own
/// date across days. Same local grid as [`fmt_day`]/[`fmt_time`].
/// The event card's calendar tile parts for a start instant:
/// the month's short name and the day of the month, in local
/// time, the two lines the tile carries.
pub(crate) fn event_tile_parts(start_time: i64) -> (String, String) {
    let (_y, m, d) = civil_from_days(local_day(start_time));
    let month = crate::i18n::month_name(m);
    (month.chars().take(3).collect(), d.to_string())
}

pub(crate) fn fmt_event_when(start_time: i64, end_time: i64) -> String {
    let one = |ts: i64| {
        let (y, m, d) = civil_from_days(local_day(ts));
        format!("{d} {} {y} · {}", crate::i18n::month_name(m), fmt_time(ts))
    };
    match end_time {
        0 => one(start_time),
        end if local_day(end) == local_day(start_time) => {
            format!("{} – {}", one(start_time), fmt_time(end))
        }
        end => format!("{} – {}", one(start_time), one(end)),
    }
}

/// Splits a unix-second instant into the event form's strict
/// text fields (`YYYY-MM-DD`, `HH:MM`) in local time, the
/// inverse of `core::rich::parse_event_datetime` read as a
/// local wall time (see [`unix_from_local_wall`]), for
/// pre-filling the edit form.
pub(crate) fn fmt_event_form_fields(timestamp: i64) -> (String, String) {
    let (y, m, d) = civil_from_days(local_day(timestamp));
    (format!("{y:04}-{m:02}-{d:02}"), fmt_time(timestamp))
}

/// The header's last-seen line for a unix timestamp, in the
/// shape the demo data uses: today and yesterday get their
/// word, older reports get the full date.
pub(crate) fn last_seen_label(timestamp: i64) -> String {
    let day = local_day(timestamp);
    let today = local_day(crate::state::now_unix() as i64);
    let time = fmt_time(timestamp);
    match day - today {
        0 => crate::i18n::tf("presence.last_seen_today", "time", &time),
        -1 => crate::i18n::tf("presence.last_seen_yesterday", "time", &time),
        _ => crate::i18n::tf("presence.last_seen_date", "date", &fmt_day(timestamp))
            .replace("{time}", &time),
    }
}

//! Business opening-hours helpers: wire day names and
//! one day's hours as display text.

pub(super) fn day_key(day: &str) -> Option<&'static str> {
    Some(match day {
        "mon" => "business.day_mon",
        "tue" => "business.day_tue",
        "wed" => "business.day_wed",
        "thu" => "business.day_thu",
        "fri" => "business.day_fri",
        "sat" => "business.day_sat",
        "sun" => "business.day_sun",
        _ => return None,
    })
}

/// Sunday-first position of a wire day name, for the week
/// list's order; unknown names sort after the week.
pub(super) fn day_order(day: &str) -> usize {
    ["sun", "mon", "tue", "wed", "thu", "fri", "sat"].iter().position(|d| *d == day).unwrap_or(7)
}

/// A specific-hours interval the wire can actually mean:
/// both ends present, the open inside the day, the close
/// at or before midnight, and the two ends different (an
/// equal pair is not a 24 hour day; that is `open_24h`).
/// A close before the open is the overnight form.
pub(super) fn valid_interval(day: &backend::LiveBusinessDayHours) -> Option<(u32, u32)> {
    let (open, close) = (day.open_minutes?, day.close_minutes?);
    (open < 1440 && close <= 1440 && open != close).then_some((open, close))
}

/// One day's hours as display text: the mode word, or the
/// open and close times for specific hours.
pub(super) fn day_hours_text(day: &backend::LiveBusinessDayHours) -> String {
    match day.mode.as_str() {
        "open_24h" => crate::i18n::t("business.open_24h"),
        "appointment_only" => crate::i18n::t("business.appointment_only"),
        "specific_hours" => {
            let fmt = |mins: u32| format!("{:02}:{:02}", mins / 60, mins % 60);
            match valid_interval(day) {
                Some((o, c)) => format!("{} - {}", fmt(o), fmt(c)),
                // Stated as specific hours but carrying no
                // usable interval: name the mode, never
                // invent a 24 hour day for it.
                None => crate::i18n::t("business.day_specific"),
            }
        }
        "closed" => crate::i18n::t("business.closed"),
        // A mode this client does not know reads verbatim,
        // the own editor's rule, instead of as Closed.
        other => other.to_owned(),
    }
}

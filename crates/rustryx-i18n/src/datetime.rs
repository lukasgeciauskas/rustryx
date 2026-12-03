//! Dates, times and relative times, upstream's `Intl.DateTimeFormat` and
//! `Intl.RelativeTimeFormat` use in `Timestamp/formatInstant.ts` and
//! `formatRelativeTime.ts`.
//!
//! Zones, words, patterns and calendars come from rustryx-intl: jiff and ICU4X's CLDR
//! data (the data behind `Intl`) natively, the page's own `Intl` in a browser.

use icu_locale::Locale;
use rustryx_intl::{InstantStyle, RelativeUnit, ZoneNameStyle};

use crate::CalendarSystem;

/// The absolute formats of upstream `TimestampFormat` (and its tooltip's).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstantFormat {
    /// "Mar 21, 2025".
    Date,
    /// "March 21, 2025".
    DateLong,
    /// "Fri, Mar 21, 2025".
    DateWeekday,
    /// "Mar 21, 2025, 2:51 PM".
    DateTime,
    /// "2:51 PM".
    Time,
    /// "March 21, 2025 at 2:51:07 PM PDT": the tooltip's full time.
    Full,
    /// The full time with the zone spelled out, for accessible names:
    /// "March 21, 2025 at 2:51:07 PM Pacific Daylight Time".
    FullLongZone,
    /// "2025-03-21".
    SystemDate,
    /// "2025-03-21 14:51:07".
    SystemDateTime,
    /// "14:51:07".
    SystemTime,
    /// "1742593867".
    UnixSeconds,
}

/// The zone an absolute time is written in, upstream `timezoneID`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TimeZoneChoice {
    /// The system's zone (`'local'`, or omitted).
    #[default]
    Local,
    /// An IANA zone, such as `"UTC"` or `"America/Los_Angeles"`.
    Iana(String),
}

/// The zone a choice names: the system's (the browser's, on the web), or an IANA zone, UTC
/// when there is none by that name.
fn zone_of(zone: &TimeZoneChoice) -> rustryx_intl::Zone {
    match zone {
        TimeZoneChoice::Local => rustryx_intl::Zone::system(),
        TimeZoneChoice::Iana(id) => rustryx_intl::Zone::get(id).unwrap_or_default(),
    }
}

/// An instant's wall clock in a zone.
fn wall_clock_of(unix_seconds: i64, tz: &rustryx_intl::Zone) -> jiff::civil::DateTime {
    let timestamp =
        jiff::Timestamp::from_second(unix_seconds).unwrap_or(jiff::Timestamp::UNIX_EPOCH);
    tz.to_datetime(timestamp)
}

fn wall_clock(unix_seconds: i64, zone: &TimeZoneChoice) -> jiff::civil::DateTime {
    wall_clock_of(unix_seconds, &zone_of(zone))
}

/// The calendar day an instant falls on in `zone` (upstream
/// `unixSecondsToISODate`).
pub fn day_of_instant(unix_seconds: i64, zone: &TimeZoneChoice) -> crate::date::PlainDate {
    let dt = wall_clock(unix_seconds, zone);
    crate::date::PlainDate {
        year: dt.year() as i32,
        month: dt.month() as u8,
        day: dt.day() as u8,
    }
}

/// The instant of `date`'s midnight in `zone` (upstream
/// `isoDateToUnixSeconds`).
pub fn midnight_in_zone(date: crate::date::PlainDate, zone: &TimeZoneChoice) -> i64 {
    instant_in_zone(
        crate::date::PlainDateTime::new(
            date,
            crate::date::PlainTime {
                hour: 0,
                minute: 0,
                second: 0,
            },
        ),
        zone,
    )
}

/// An instant's wall-clock date and time in `zone`, to the minute
/// (upstream `unixSecondsToISODateTime`).
pub fn wall_clock_in_zone(unix_seconds: i64, zone: &TimeZoneChoice) -> crate::date::PlainDateTime {
    let dt = wall_clock(unix_seconds, zone);
    crate::date::PlainDateTime::new(
        crate::date::PlainDate {
            year: dt.year() as i32,
            month: dt.month() as u8,
            day: dt.day() as u8,
        },
        crate::date::PlainTime {
            hour: dt.hour() as u8,
            minute: dt.minute() as u8,
            second: 0,
        },
    )
}

/// The instant a wall-clock time names in `zone`; in a gap or an overlap
/// the compatible reading, as `Date` and `Temporal` take it (upstream
/// `isoDateTimeToUnixSeconds`).
pub fn instant_in_zone(at: crate::date::PlainDateTime, zone: &TimeZoneChoice) -> i64 {
    let civil = jiff::civil::date(
        i16::try_from(at.date.year).unwrap_or(1970),
        at.date.month as i8,
        at.date.day as i8,
    )
    .at(
        at.time.hour as i8,
        at.time.minute as i8,
        at.time.second as i8,
        0,
    );
    zone_of(zone)
        .to_timestamp(civil)
        .map_or(0, |instant| instant.as_second())
}

/// Formats an instant, upstream `formatInstant`.
pub fn format_instant(
    locale: &Locale,
    unix_seconds: i64,
    format: InstantFormat,
    zone: &TimeZoneChoice,
    show_zone: bool,
    calendar: CalendarSystem,
) -> String {
    let tz = zone_of(zone);
    let dt = wall_clock_of(unix_seconds, &tz);
    let pad = |n: i8| format!("{n:02}");
    let style = match format {
        InstantFormat::SystemDate => {
            return format!("{:04}-{}-{}", dt.year(), pad(dt.month()), pad(dt.day()));
        }
        InstantFormat::SystemDateTime => {
            return format!(
                "{:04}-{}-{} {}:{}:{}",
                dt.year(),
                pad(dt.month()),
                pad(dt.day()),
                pad(dt.hour()),
                pad(dt.minute()),
                pad(dt.second())
            );
        }
        InstantFormat::SystemTime => {
            return format!(
                "{}:{}:{}",
                pad(dt.hour()),
                pad(dt.minute()),
                pad(dt.second())
            );
        }
        InstantFormat::UnixSeconds => return unix_seconds.to_string(),
        InstantFormat::Date => InstantStyle::Date,
        InstantFormat::DateLong => InstantStyle::DateLong,
        InstantFormat::DateWeekday => InstantStyle::DateWeekday,
        InstantFormat::DateTime if show_zone => InstantStyle::DateTimeZone,
        InstantFormat::DateTime => InstantStyle::DateTime,
        InstantFormat::Time if show_zone => InstantStyle::TimeZone,
        InstantFormat::Time => InstantStyle::Time,
        InstantFormat::Full => InstantStyle::Full,
        InstantFormat::FullLongZone => InstantStyle::FullLongZone,
    };
    rustryx_intl::format_instant(
        unix_seconds,
        &tz,
        style,
        &locale.to_string(),
        calendar.identifier(),
    )
    .unwrap_or_else(|| format!("{} {}", dt.date(), dt.time()))
}

/// The long name of the zone an instant falls in ("Pacific Daylight
/// Time"), upstream `formatZoneName`.
pub fn format_zone_name(locale: &Locale, unix_seconds: i64, zone: &TimeZoneChoice) -> String {
    rustryx_intl::format_zone_name(
        unix_seconds,
        &zone_of(zone),
        ZoneNameStyle::Long,
        &locale.to_string(),
    )
    .unwrap_or_default()
}

/// Unix seconds from an ISO 8601 instant ("2025-03-21T21:51:07Z"), upstream
/// `value` as a string.
pub fn parse_iso(value: &str) -> Option<i64> {
    value.parse::<jiff::Timestamp>().ok().map(|t| t.as_second())
}

const MINUTE: i64 = 60;
const HOUR: i64 = 3600;
const DAY: i64 = 86_400;
const MONTH: i64 = 30 * DAY;
const YEAR: i64 = 365 * DAY;
/// Upstream `FUTURE_SKEW_TOLERANCE`: a time a little ahead reads as now.
const FUTURE_SKEW: i64 = 30;

/// A time relative to now, upstream `formatRelativeTime`: `ago_seconds` is
/// how long ago (negative for the future). Long style says "2 hours ago"
/// and "yesterday"; narrow says "2h ago".
pub fn format_relative(locale: &Locale, ago_seconds: i64, narrow: bool) -> String {
    let abs = ago_seconds.abs();
    let (value, unit, auto) = if abs < 10 || (ago_seconds < 0 && abs <= FUTURE_SKEW) {
        (0, RelativeUnit::Second, true)
    } else {
        let (count, unit) = if abs < MINUTE {
            (abs, RelativeUnit::Second)
        } else if abs < HOUR {
            (abs / MINUTE, RelativeUnit::Minute)
        } else if abs < DAY {
            (abs / HOUR, RelativeUnit::Hour)
        } else if abs < MONTH {
            (abs / DAY, RelativeUnit::Day)
        } else if abs < YEAR {
            (abs / MONTH, RelativeUnit::Month)
        } else {
            (abs / YEAR, RelativeUnit::Year)
        };
        let value = if ago_seconds < 0 { count } else { -count };
        let auto = !narrow && unit == RelativeUnit::Day && value == -1;
        (value, unit, auto)
    };
    match rustryx_intl::format_relative_time(value, unit, &locale.to_string(), narrow, auto) {
        Some(text) => text,
        None => format!("{value} {unit:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_instants_read_in_a_zone() {
        use crate::date::{PlainDate, PlainDateTime, PlainTime};
        let la = TimeZoneChoice::Iana("America/Los_Angeles".into());
        let utc = TimeZoneChoice::Iana("UTC".into());
        // 2024-03-05T03:00Z is still the 4th in Los Angeles.
        let t = 1_709_607_600;
        assert_eq!(day_of_instant(t, &utc), PlainDate::new(2024, 3, 5).unwrap());
        assert_eq!(day_of_instant(t, &la), PlainDate::new(2024, 3, 4).unwrap());
        // A day stored as its midnight reads back as the same day.
        let day = PlainDate::new(2024, 3, 10).unwrap();
        for zone in [&la, &utc] {
            assert_eq!(day_of_instant(midnight_in_zone(day, zone), zone), day);
        }
        assert_eq!(midnight_in_zone(day, &utc) % 86_400, 0);
        let at = PlainDateTime::new(day, PlainTime::new(14, 30, 0).unwrap());
        assert_eq!(wall_clock_in_zone(instant_in_zone(at, &la), &la), at);
    }

    fn en() -> Locale {
        "en".parse().unwrap()
    }

    /// 2025-03-21T21:51:07Z, 2:51:07 PM in Los Angeles (PDT).
    const T0: i64 = 1_742_593_867;

    fn la() -> TimeZoneChoice {
        TimeZoneChoice::Iana("America/Los_Angeles".into())
    }

    #[test]
    fn absolute_formats_match_upstreams_examples() {
        let f = |format, zone: &TimeZoneChoice, show| {
            format_instant(&en(), T0, format, zone, show, CalendarSystem::Gregory)
        };
        assert_eq!(f(InstantFormat::Date, &la(), false), "Mar 21, 2025");
        assert_eq!(f(InstantFormat::DateLong, &la(), false), "March 21, 2025");
        assert_eq!(
            f(InstantFormat::DateWeekday, &la(), false),
            "Fri, Mar 21, 2025"
        );
        assert_eq!(
            f(InstantFormat::DateTime, &la(), false),
            "Mar 21, 2025, 2:51\u{202f}PM"
        );
        assert_eq!(f(InstantFormat::Time, &la(), false), "2:51\u{202f}PM");
        assert_eq!(f(InstantFormat::Time, &la(), true), "2:51\u{202f}PM PDT");
        assert_eq!(
            f(InstantFormat::SystemDateTime, &la(), false),
            "2025-03-21 14:51:07"
        );
        let utc = TimeZoneChoice::Iana("UTC".into());
        assert_eq!(f(InstantFormat::SystemTime, &utc, false), "21:51:07");
        assert_eq!(f(InstantFormat::UnixSeconds, &utc, false), "1742593867");
    }

    #[test]
    fn a_locale_keyword_never_chooses_the_calendar() {
        let text = format_instant(
            &"th-TH-u-ca-buddhist".parse().unwrap(),
            T0,
            InstantFormat::Date,
            &la(),
            false,
            CalendarSystem::Gregory,
        );
        assert!(text.contains("2025"), "{text}");
    }

    #[test]
    fn calendars_come_from_the_keyword() {
        let persian = format_instant(
            &en(),
            T0,
            InstantFormat::Date,
            &la(),
            false,
            CalendarSystem::Persian,
        );
        assert!(
            persian.contains("1404") || persian.contains("1403"),
            "{persian}"
        );
    }

    #[test]
    fn relative_times_follow_upstream() {
        let r = |ago, narrow| format_relative(&en(), ago, narrow);
        assert_eq!(r(5, false), "now");
        assert_eq!(r(-20, false), "now");
        assert_eq!(r(45, false), "45 seconds ago");
        assert_eq!(r(2 * 3600 + 5, false), "2 hours ago");
        assert_eq!(r(DAY + 10, false), "yesterday");
        assert_eq!(r(3 * DAY, false), "3 days ago");
        assert_eq!(r(-2 * DAY, false), "in 2 days");
        assert_eq!(r(2 * 3600, true), "2h ago");
    }
}

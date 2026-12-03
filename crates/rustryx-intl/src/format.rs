//! Dates, times, instants, relative times and display names: what upstream asks
//! `Intl.DateTimeFormat`, `Intl.RelativeTimeFormat` and `Intl.DisplayNames` for.
//!
//! Each function is one question upstream puts to `Intl`, answered natively from ICU4X's
//! CLDR data (with the forms Node's `Intl` wrote at export time where ICU4X's own
//! patterns differ) and in a browser by the page's `Intl`. A calendar is its BCP 47
//! identifier (`"gregory"`, `"islamic-umalqura"`); `iso8601` is written with
//! `gregory`'s names, as `Intl` has none of its own. A `-u-ca-` keyword on a locale
//! never chooses the calendar: every answer is for the calendar given.

use crate::Zone;
#[cfg(not(target_family = "wasm"))]
use crate::native as imp;
#[cfg(target_family = "wasm")]
use crate::web as imp;

/// How wide a field is written, upstream's `'numeric' | 'narrow' | 'short' |
/// 'long'` option values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Width {
    /// As a number (`3`).
    Numeric,
    /// The narrowest name (`M`).
    Narrow,
    /// An abbreviated name (`Mar`).
    Short,
    /// The full name (`March`).
    Long,
}

/// The fields a date is written with, upstream's `Intl.DateTimeFormatOptions`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DateStyle {
    /// Whether the year is written.
    pub year: bool,
    /// How the month is written, if at all.
    pub month: Option<Width>,
    /// Whether the day of the month is written.
    pub day: bool,
    /// How the weekday is written, if at all.
    pub weekday: Option<Width>,
    /// How the era is written, if at all.
    pub era: Option<Width>,
}

impl DateStyle {
    /// "3/21/2026", upstream `{year, month, day: 'numeric'}`.
    pub const NUMERIC: Self = Self::ymd(Width::Numeric);
    /// "Mar 21, 2026", upstream `DATE_FORMAT_SHORT_WITH_YEAR` (`date`).
    pub const MEDIUM: Self = Self::ymd(Width::Short);
    /// "March 21, 2026", upstream `DATE_FORMAT_LONG` (`date_long`).
    pub const LONG: Self = Self::ymd(Width::Long);
    /// "Sat, Mar 21, 2026", upstream `DATE_FORMAT_SHORT_WITH_WEEKDAY`
    /// (`date_weekday`).
    pub const MEDIUM_WEEKDAY: Self = Self::MEDIUM.with_weekday(Width::Short);
    /// "Saturday, March 21, 2026", upstream `DATE_FORMAT_WITH_WEEKDAY`.
    pub const LONG_WEEKDAY: Self = Self::LONG.with_weekday(Width::Long);
    /// "March 2026", upstream `DATE_FORMAT_MONTH_YEAR`.
    pub const MONTH_YEAR: Self = Self {
        year: true,
        month: Some(Width::Long),
        day: false,
        weekday: None,
        era: None,
    };
    /// "Mar 2026", upstream charts' `monthYear` (`{month: 'short', year: 'numeric'}`).
    pub const SHORT_MONTH_YEAR: Self = Self {
        year: true,
        month: Some(Width::Short),
        day: false,
        weekday: None,
        era: None,
    };
    /// "March", upstream `DATE_FORMAT_MONTH_ONLY`.
    pub const MONTH: Self = Self::month(Width::Long);
    /// "Mar 21", upstream `DATE_FORMAT_SHORT`.
    pub const MONTH_DAY: Self = Self {
        year: false,
        month: Some(Width::Short),
        day: true,
        weekday: None,
        era: None,
    };
    /// "2026".
    pub const YEAR: Self = Self {
        year: true,
        month: None,
        day: false,
        weekday: None,
        era: None,
    };
    /// "Sun", upstream `DATE_FORMAT_WEEKDAY_ONLY`.
    pub const WEEKDAY: Self = Self::weekday(Width::Short);

    const fn ymd(month: Width) -> Self {
        Self {
            year: true,
            month: Some(month),
            day: true,
            weekday: None,
            era: None,
        }
    }

    /// The month alone.
    pub const fn month(width: Width) -> Self {
        Self {
            year: false,
            month: Some(width),
            day: false,
            weekday: None,
            era: None,
        }
    }

    /// The weekday alone.
    pub const fn weekday(width: Width) -> Self {
        Self {
            year: false,
            month: None,
            day: false,
            weekday: Some(width),
            era: None,
        }
    }

    /// The same fields with a weekday.
    #[must_use]
    pub const fn with_weekday(mut self, width: Width) -> Self {
        self.weekday = Some(width);
        self
    }

    /// The same fields with the era written.
    #[must_use]
    pub const fn with_era(mut self, width: Width) -> Self {
        self.era = Some(width);
        self
    }
}

/// What a piece of formatted date text is, upstream's
/// `Intl.DateTimeFormatPart` types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PartKind {
    /// Text between the fields, such as a separator.
    Literal,
    /// The era.
    Era,
    /// The year.
    Year,
    /// The Gregorian year a lunisolar year relates to.
    RelatedYear,
    /// A cyclic year's name.
    YearName,
    /// The month.
    Month,
    /// The day of the month.
    Day,
    /// The weekday.
    Weekday,
    /// AM or PM, or a day period such as "in the morning".
    DayPeriod,
    /// The hour.
    Hour,
    /// The minute.
    Minute,
    /// The second.
    Second,
    /// The time zone's name.
    TimeZoneName,
}

/// One piece of formatted date text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DatePart {
    /// What the piece is.
    pub kind: PartKind,
    /// Its text.
    pub value: String,
}

impl DatePart {
    /// A piece of text of a kind.
    pub fn new(kind: PartKind, value: impl Into<String>) -> Self {
        Self {
            kind,
            value: value.into(),
        }
    }
}

/// A day of the proleptic Gregorian calendar (ISO 8601): the day every calendar's label
/// names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct IsoDate {
    /// The year; 0 is 1 BC.
    pub year: i32,
    /// 1 through 12.
    pub month: u8,
    /// 1 through 31.
    pub day: u8,
}

impl IsoDate {
    /// The day `year`-`month`-`day` (not checked: a day that does not exist writes
    /// nothing).
    pub const fn new(year: i32, month: u8, day: u8) -> Self {
        Self { year, month, day }
    }
}

/// The parts of a date written in a calendar: `Intl.DateTimeFormat(locale, {...style,
/// calendar, timeZone: 'UTC'}).formatToParts(date)` for the date's UTC midnight
/// (upstream `plainDateFormatToParts`). `None` for a style with no field, or a date or
/// locale nothing can write.
///
/// Natively, ICU4X writes the calendar's own month and day, so names always agree with
/// ICU4X's calendar arithmetic; Gregorian styles take `Intl`'s form for the locale where
/// ICU4X's own pattern differs. In a browser the page's `Intl` writes them.
pub fn format_date_to_parts(
    date: IsoDate,
    style: DateStyle,
    locale: &str,
    calendar: &str,
) -> Option<Vec<DatePart>> {
    imp::date_to_parts(date, style, locale, calendar)
}

/// Two dates written as a range with `{year: 'numeric', month: 'short', day:
/// 'numeric'}`, `Intl.DateTimeFormat.formatRange`: the fields both dates share are
/// written once ("Mar 9 – 10, 2024"), one day alone when both fall on it.
///
/// Natively only `gregory` has range forms (ICU4X has no interval patterns; the forms are
/// Node's `Intl` output, exported), and `None` answers every other calendar and a locale
/// without forms. In a browser every calendar has them.
pub fn format_date_range(
    start: IsoDate,
    end: IsoDate,
    locale: &str,
    calendar: &str,
) -> Option<String> {
    imp::date_range(start, end, locale, calendar)
}

/// The locale's stand-alone weekday names, Sunday first, upstream
/// `plainDateWeekdayNames` (`{weekday: width}`; `Width::Numeric` is `short`). `None`
/// when there are none for the locale's language.
pub fn weekday_names(locale: &str, width: Width) -> Option<[String; 7]> {
    imp::weekday_names(locale, width)
}

/// A clock's hour cycle, `Intl`'s `hourCycle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HourCycle {
    /// 1 through 12, with a day period (`h12`).
    H12,
    /// 0 through 23 (`h23`).
    H23,
}

/// A time of day's parts, upstream `timeFormat.ts`'s formatter: the hour and two-digit
/// minutes (and seconds), in `hour_cycle` or the locale's own (a `-u-hc-` keyword
/// included). Empty when nothing can write it.
pub fn format_time_to_parts(
    time: jiff::civil::Time,
    locale: &str,
    hour_cycle: Option<HourCycle>,
    include_seconds: bool,
) -> Vec<DatePart> {
    imp::time_to_parts(time, locale, hour_cycle, include_seconds)
}

/// An hour alone ("9 AM", "09 Uhr"), upstream Schedule's `formatHour` (`{hour:
/// 'numeric'}`). `hour` is 0 through 23.
pub fn format_hour(hour: u8, locale: &str) -> Option<String> {
    imp::hour(hour, locale)
}

/// What [`format_instant`] writes: upstream `formatInstant`'s option bags.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InstantStyle {
    /// "Mar 21, 2025": `{year, month: 'short', day}`.
    Date,
    /// "March 21, 2025": `{year, month: 'long', day}`.
    DateLong,
    /// "Fri, Mar 21, 2025": `{year, month: 'short', day, weekday: 'short'}`.
    DateWeekday,
    /// "Mar 21, 2025, 2:51 PM": the date and `{hour, minute: '2-digit'}`.
    DateTime,
    /// "Mar 21, 2025, 2:51 PM PDT": [`InstantStyle::DateTime`] with `timeZoneName:
    /// 'short'`.
    DateTimeZone,
    /// "2:51 PM": `{hour, minute: '2-digit'}`.
    Time,
    /// "2:51 PM PDT": [`InstantStyle::Time`] with `timeZoneName: 'short'`.
    TimeZone,
    /// "March 21, 2025 at 2:51:07 PM PDT": the long date, the time with seconds and the
    /// short zone name.
    Full,
    /// "March 21, 2025 at 2:51:07 PM Pacific Daylight Time".
    FullLongZone,
    /// "May 11 at 9:00 AM": `{month: 'long', day, hour, minute: '2-digit'}`
    /// (upstream Schedule's `formatEventDateTimeRange` ends).
    MonthDayTime,
}

/// An instant written in a zone, upstream `formatInstant` (and Schedule's instant
/// labels): `Intl.DateTimeFormat(locale, {...style, calendar, timeZone})`. `None` when no
/// formatter can be made for the locale and style; the text is empty for an instant past
/// what can be written.
pub fn format_instant(
    unix_seconds: i64,
    zone: &Zone,
    style: InstantStyle,
    locale: &str,
    calendar: &str,
) -> Option<String> {
    imp::instant(unix_seconds, zone, style, locale, calendar)
}

/// How a zone's name is written, `Intl`'s `timeZoneName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ZoneNameStyle {
    /// "PDT", or "GMT-7" where the locale has no abbreviation.
    Short,
    /// "Pacific Daylight Time".
    Long,
}

/// The name of the zone an instant falls in: the `timeZoneName` part of
/// `Intl.DateTimeFormat(locale, {timeZone, timeZoneName}).formatToParts(instant)`
/// (upstream `formatZoneName` and Schedule's `formatTimezoneAbbreviation`).
pub fn format_zone_name(
    unix_seconds: i64,
    zone: &Zone,
    style: ZoneNameStyle,
    locale: &str,
) -> Option<String> {
    imp::zone_name(unix_seconds, zone, style, locale)
}

/// A unit of relative time, `Intl.RelativeTimeFormat`'s.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RelativeUnit {
    /// Seconds.
    Second,
    /// Minutes.
    Minute,
    /// Hours.
    Hour,
    /// Days.
    Day,
    /// Months.
    Month,
    /// Years.
    Year,
}

/// `value` units from now (negative in the past):
/// `Intl.RelativeTimeFormat(locale, {style, numeric}).format(value, unit)`, `style`
/// `narrow` or `long` and `numeric` `auto` ("yesterday") or `always` ("1 day ago").
pub fn format_relative_time(
    value: i64,
    unit: RelativeUnit,
    locale: &str,
    narrow: bool,
    auto: bool,
) -> Option<String> {
    imp::relative(value, unit, locale, narrow, auto)
}

/// A calendar's name in the locale ("Persian Calendar"):
/// `Intl.DisplayNames(locale, {type: 'calendar'}).of(calendar)`. Natively a locale without
/// one takes English's; `None` when neither has it.
pub fn calendar_display_name(calendar: &str, locale: &str) -> Option<String> {
    imp::calendar_name(calendar, locale)
}

/// The locale's name for the week-of-year field ("week", "Woche", "週"):
/// `Intl.DisplayNames(locale, {type: 'dateTimeField'}).of('weekOfYear')`.
pub fn week_field_name(locale: &str) -> Option<String> {
    imp::week_field_name(locale)
}

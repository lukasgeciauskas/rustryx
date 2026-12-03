//! Times of day, instants, zone names and relative times natively, from ICU4X's CLDR
//! data.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use icu_datetime::fieldsets::zone::{SpecificLong, SpecificShort};
use icu_datetime::fieldsets::{MD, T, YMD, YMDE};
use icu_datetime::input::{Date, DateTime, Time, TimeZone, UtcOffset, ZonedDateTime};
use icu_datetime::options::TimePrecision;
use icu_datetime::preferences::HourCycle as IcuHourCycle;
use icu_datetime::{DateTimeFormatter, DateTimeFormatterPreferences, NoCalendarFormatter};
use icu_decimal::input::Decimal;
use icu_experimental::relativetime::options::Numeric;
use icu_experimental::relativetime::{RelativeTimeFormatter, RelativeTimeFormatterOptions};
use icu_locale::Locale;
use icu_time::zone::ZoneNameTimestamp;
use writeable::Writeable as _;

use super::date::parts_of;
use super::parse_locale;
use crate::{DatePart, HourCycle, InstantStyle, RelativeUnit, Zone, ZoneNameStyle};

type TimeFormatterKey = (String, Option<HourCycle>, bool);
type TimeFormatterCache = HashMap<TimeFormatterKey, Option<Rc<NoCalendarFormatter<T>>>>;

thread_local! {
    static TIME_FORMATTERS: RefCell<TimeFormatterCache> = RefCell::new(HashMap::new());
}

fn time_formatter(
    locale: &str,
    hour_cycle: Option<HourCycle>,
    include_seconds: bool,
) -> Option<Rc<NoCalendarFormatter<T>>> {
    let key = (locale.to_string(), hour_cycle, include_seconds);
    TIME_FORMATTERS.with(|cache| {
        cache
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| {
                let parsed = parse_locale(locale);
                let mut prefs = DateTimeFormatterPreferences::from(&parsed);
                if let Some(cycle) = hour_cycle {
                    prefs.hour_cycle = Some(match cycle {
                        HourCycle::H12 => IcuHourCycle::H12,
                        HourCycle::H23 => IcuHourCycle::H23,
                    });
                }
                let set = if include_seconds { T::hms() } else { T::hm() };
                NoCalendarFormatter::try_new(prefs, set)
                    .or_else(|_| NoCalendarFormatter::try_new(Default::default(), set))
                    .ok()
                    .map(Rc::new)
            })
            .clone()
    })
}

/// [`crate::format_time_to_parts`]: CLDR's `hm` and `hms` time formats.
pub(crate) fn time_to_parts(
    time: jiff::civil::Time,
    locale: &str,
    hour_cycle: Option<HourCycle>,
    include_seconds: bool,
) -> Vec<DatePart> {
    let Some(formatter) = time_formatter(locale, hour_cycle, include_seconds) else {
        return Vec::new();
    };
    let Ok(input) = Time::try_new(
        time.hour() as u8,
        time.minute() as u8,
        time.second() as u8,
        0,
    ) else {
        return Vec::new();
    };
    parts_of(&formatter.format(&input))
}

/// [`crate::format_hour`]: a time format with the hour's precision.
pub(crate) fn hour(hour: u8, locale: &str) -> Option<String> {
    let locale = parse_locale(locale);
    let time = Time::try_new(hour, 0, 0, 0).ok()?;
    let fieldset = T::for_length(Default::default()).with_time_precision(TimePrecision::Hour);
    NoCalendarFormatter::try_new((&locale).into(), fieldset)
        .ok()
        .map(|f| f.format(&time).write_to_string().into_owned())
}

/// An instant's wall clock in a zone.
struct WallClock {
    datetime: jiff::civil::DateTime,
    offset_seconds: i32,
    iana: Option<String>,
}

fn wall_clock(unix_seconds: i64, zone: &Zone) -> WallClock {
    let timestamp =
        jiff::Timestamp::from_second(unix_seconds).unwrap_or(jiff::Timestamp::UNIX_EPOCH);
    WallClock {
        datetime: zone.to_datetime(timestamp),
        offset_seconds: zone.offset_seconds(timestamp),
        iana: zone.iana_name().map(str::to_string),
    }
}

fn icu_datetime_of(clock: &WallClock) -> Option<DateTime<icu_calendar::Iso>> {
    let dt = clock.datetime;
    Some(DateTime {
        date: Date::try_new_iso(dt.year() as i32, dt.month() as u8, dt.day() as u8).ok()?,
        time: Time::try_new(dt.hour() as u8, dt.minute() as u8, dt.second() as u8, 0).ok()?,
    })
}

fn icu_zone_of(
    clock: &WallClock,
    unix_seconds: i64,
) -> icu_datetime::input::TimeZoneInfo<icu_time::zone::models::AtTime> {
    let zone = clock
        .iana
        .as_deref()
        .map(TimeZone::from_iana_id)
        .unwrap_or(TimeZone::UNKNOWN);
    zone.with_offset(UtcOffset::try_from_seconds(clock.offset_seconds).ok())
        .with_zone_name_timestamp(ZoneNameTimestamp::from_epoch_seconds(unix_seconds))
}

/// The locale with its calendar keyword set to `calendar`: a `-u-ca-`
/// keyword the locale carries never chooses the calendar (AST-111 FR2).
fn with_calendar(locale: &Locale, calendar: &str) -> Locale {
    let mut locale = locale.clone();
    let id = if calendar == "iso8601" {
        "gregory"
    } else {
        calendar
    };
    if let Ok(value) = icu_locale::extensions::unicode::Value::try_from_str(id) {
        locale
            .extensions
            .unicode
            .keywords
            .set(icu_locale::extensions::unicode::key!("ca"), value);
    }
    locale
}

/// [`crate::format_instant`]: ICU4X's semantic field sets for upstream's option bags.
pub(crate) fn instant(
    unix_seconds: i64,
    zone: &Zone,
    style: InstantStyle,
    locale: &str,
    calendar: &str,
) -> Option<String> {
    let clock = wall_clock(unix_seconds, zone);
    let Some(datetime) = icu_datetime_of(&clock) else {
        return Some(String::new());
    };
    let prefs = with_calendar(&parse_locale(locale), calendar);
    let zoned = || ZonedDateTime {
        date: datetime.date,
        time: datetime.time,
        zone: icu_zone_of(&clock, unix_seconds),
    };
    match style {
        InstantStyle::Date => DateTimeFormatter::try_new((&prefs).into(), YMD::medium())
            .map(|f| f.format(&datetime.date).write_to_string().into_owned()),
        InstantStyle::DateLong => DateTimeFormatter::try_new((&prefs).into(), YMD::long())
            .map(|f| f.format(&datetime.date).write_to_string().into_owned()),
        InstantStyle::DateWeekday => DateTimeFormatter::try_new((&prefs).into(), YMDE::medium())
            .map(|f| f.format(&datetime.date).write_to_string().into_owned()),
        InstantStyle::DateTimeZone => DateTimeFormatter::try_new(
            (&prefs).into(),
            YMD::medium().with_time_hm().with_zone(SpecificShort),
        )
        .map(|f| f.format(&zoned()).write_to_string().into_owned()),
        InstantStyle::DateTime => {
            DateTimeFormatter::try_new((&prefs).into(), YMD::medium().with_time_hm())
                .map(|f| f.format(&datetime).write_to_string().into_owned())
        }
        InstantStyle::TimeZone => {
            // A calendar-free formatter takes no zoned input, so the zone
            // name follows the time as CLDR's "{time} {zone}" puts it.
            let time = NoCalendarFormatter::try_new((&prefs).into(), T::hm())
                .map(|f| f.format(&datetime.time).write_to_string().into_owned());
            let zone = NoCalendarFormatter::try_new((&prefs).into(), SpecificShort).map(|f| {
                f.format(&icu_zone_of(&clock, unix_seconds))
                    .write_to_string()
                    .into_owned()
            });
            time.map(|time| match zone {
                Ok(zone) => format!("{time} {zone}"),
                Err(_) => time,
            })
        }
        InstantStyle::Time => NoCalendarFormatter::try_new((&prefs).into(), T::hm())
            .map(|f| f.format(&datetime.time).write_to_string().into_owned()),
        InstantStyle::Full => DateTimeFormatter::try_new(
            (&prefs).into(),
            YMD::long().with_time_hms().with_zone(SpecificShort),
        )
        .map(|f| f.format(&zoned()).write_to_string().into_owned()),
        InstantStyle::FullLongZone => DateTimeFormatter::try_new(
            (&prefs).into(),
            YMD::long().with_time_hms().with_zone(SpecificLong),
        )
        .map(|f| f.format(&zoned()).write_to_string().into_owned()),
        InstantStyle::MonthDayTime => {
            DateTimeFormatter::try_new((&prefs).into(), MD::long().with_time_hm())
                .map(|f| f.format(&datetime).write_to_string().into_owned())
        }
    }
    .ok()
}

/// [`crate::format_zone_name`]: CLDR's specific zone names.
pub(crate) fn zone_name(
    unix_seconds: i64,
    zone: &Zone,
    style: ZoneNameStyle,
    locale: &str,
) -> Option<String> {
    let clock = wall_clock(unix_seconds, zone);
    let locale = parse_locale(locale);
    let info = icu_zone_of(&clock, unix_seconds);
    match style {
        ZoneNameStyle::Long => NoCalendarFormatter::try_new((&locale).into(), SpecificLong)
            .ok()
            .map(|f| f.format(&info).write_to_string().into_owned()),
        ZoneNameStyle::Short => NoCalendarFormatter::try_new((&locale).into(), SpecificShort)
            .ok()
            .map(|f| f.format(&info).write_to_string().into_owned()),
    }
}

fn relative_formatter(
    locale: &Locale,
    unit: RelativeUnit,
    narrow: bool,
    numeric: Numeric,
) -> Option<RelativeTimeFormatter> {
    let prefs = locale.into();
    let options = RelativeTimeFormatterOptions::default().with_numeric(numeric);
    let formatter = match (unit, narrow) {
        (RelativeUnit::Second, false) => RelativeTimeFormatter::try_new_long_second(prefs, options),
        (RelativeUnit::Minute, false) => RelativeTimeFormatter::try_new_long_minute(prefs, options),
        (RelativeUnit::Hour, false) => RelativeTimeFormatter::try_new_long_hour(prefs, options),
        (RelativeUnit::Day, false) => RelativeTimeFormatter::try_new_long_day(prefs, options),
        (RelativeUnit::Month, false) => RelativeTimeFormatter::try_new_long_month(prefs, options),
        (RelativeUnit::Year, false) => RelativeTimeFormatter::try_new_long_year(prefs, options),
        (RelativeUnit::Second, true) => {
            RelativeTimeFormatter::try_new_narrow_second(prefs, options)
        }
        (RelativeUnit::Minute, true) => {
            RelativeTimeFormatter::try_new_narrow_minute(prefs, options)
        }
        (RelativeUnit::Hour, true) => RelativeTimeFormatter::try_new_narrow_hour(prefs, options),
        (RelativeUnit::Day, true) => RelativeTimeFormatter::try_new_narrow_day(prefs, options),
        (RelativeUnit::Month, true) => RelativeTimeFormatter::try_new_narrow_month(prefs, options),
        (RelativeUnit::Year, true) => RelativeTimeFormatter::try_new_narrow_year(prefs, options),
    };
    formatter.ok()
}

/// [`crate::format_relative_time`]: ICU4X's relative time formatter.
pub(crate) fn relative(
    value: i64,
    unit: RelativeUnit,
    locale: &str,
    narrow: bool,
    auto: bool,
) -> Option<String> {
    let numeric = if auto { Numeric::Auto } else { Numeric::Always };
    relative_formatter(&parse_locale(locale), unit, narrow, numeric).map(|f| {
        f.format(Decimal::from(value))
            .write_to_string()
            .into_owned()
    })
}

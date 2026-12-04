//! The web half: the page's own `Intl`, asked as upstream asks it.
//!
//! Each `Intl` object is built once per locale and options and kept in a table of the
//! thread that uses it (building one costs far more than formatting with it; upstream's
//! `dateTimeFormatFor` keeps them the same way). A locale `Intl` refuses is written as
//! English, as upstream's time formatter does. Dates are their UTC midnight formatted in
//! UTC, so no answer depends on the zone the browser is in.

pub(crate) mod number;

use std::cell::RefCell;
use std::collections::HashMap;

use js_sys::{Array, Object, Reflect};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

use crate::{
    DatePart, DateStyle, HourCycle, InstantStyle, IsoDate, PartKind, RelativeUnit, Width, Zone,
    ZoneNameStyle,
};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = Intl, js_name = DateTimeFormat)]
    #[derive(Clone)]
    type DateTimeFormat;

    #[wasm_bindgen(catch, constructor, js_namespace = Intl, js_class = "DateTimeFormat")]
    fn new(locales: &JsValue, options: &Object) -> Result<DateTimeFormat, JsValue>;

    #[wasm_bindgen(catch, method)]
    fn format(this: &DateTimeFormat, date: &js_sys::Date) -> Result<String, JsValue>;

    #[wasm_bindgen(catch, method, js_name = formatToParts)]
    fn format_to_parts(this: &DateTimeFormat, date: &js_sys::Date) -> Result<Array, JsValue>;

    #[wasm_bindgen(catch, method, js_name = formatRange)]
    fn format_range(
        this: &DateTimeFormat,
        start: &js_sys::Date,
        end: &js_sys::Date,
    ) -> Result<String, JsValue>;

    #[wasm_bindgen(method, js_name = resolvedOptions)]
    fn resolved_options(this: &DateTimeFormat) -> Object;
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = Intl, js_name = RelativeTimeFormat)]
    #[derive(Clone)]
    type RelativeTimeFormat;

    #[wasm_bindgen(catch, constructor, js_namespace = Intl, js_class = "RelativeTimeFormat")]
    fn new(locales: &JsValue, options: &Object) -> Result<RelativeTimeFormat, JsValue>;

    #[wasm_bindgen(catch, method)]
    fn format(this: &RelativeTimeFormat, value: f64, unit: &str) -> Result<String, JsValue>;
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = Intl, js_name = DisplayNames)]
    #[derive(Clone)]
    type DisplayNames;

    #[wasm_bindgen(catch, constructor, js_namespace = Intl, js_class = "DisplayNames")]
    fn new(locales: &JsValue, options: &Object) -> Result<DisplayNames, JsValue>;

    #[wasm_bindgen(catch, method)]
    fn of(this: &DisplayNames, code: &str) -> Result<JsValue, JsValue>;
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = Intl, js_name = Locale)]
    type IntlLocale;

    #[wasm_bindgen(catch, constructor, js_namespace = Intl, js_class = "Locale")]
    fn new(tag: &str) -> Result<IntlLocale, JsValue>;

    #[wasm_bindgen(method, getter)]
    fn language(this: &IntlLocale) -> String;
}

type Options<'a> = [(&'a str, &'a str)];

thread_local! {
    /// Every `Intl` object made, by kind, locale and options (`None`: `Intl` refused).
    static OBJECTS: RefCell<HashMap<String, Option<JsValue>>> = RefCell::new(HashMap::new());
}

/// An `Intl` object of a kind for a locale and options, made on first use.
fn cached<T: JsCast + Clone>(
    kind: &str,
    locale: &str,
    options: &Options<'_>,
    make: impl Fn(&JsValue, &Object) -> Result<T, JsValue>,
) -> Option<T> {
    let mut key = format!("{kind}\u{0}{locale}");
    for (name, value) in options {
        key.push('\u{0}');
        key.push_str(name);
        key.push('=');
        key.push_str(value);
    }
    if let Some(found) = OBJECTS.with(|cache| cache.borrow().get(&key).cloned()) {
        return found.map(JsCast::unchecked_into);
    }
    let object = Object::new();
    for (name, value) in options {
        let _ = Reflect::set(&object, &JsValue::from_str(name), &JsValue::from_str(value));
    }
    let made = make(&JsValue::from_str(locale), &object)
        .or_else(|_| make(&JsValue::from_str("en"), &object))
        .ok();
    OBJECTS.with(|cache| cache.borrow_mut().insert(key, made.clone().map(Into::into)));
    made
}

fn date_time_format(locale: &str, options: &Options<'_>) -> Option<DateTimeFormat> {
    cached("DateTimeFormat", locale, options, DateTimeFormat::new)
}

/// Milliseconds since the epoch at a time of a day, UTC (a `Date` past its range is
/// invalid, and `Intl` refuses it).
fn utc_date(date: IsoDate, hour: u8, minute: u8, second: u8) -> js_sys::Date {
    // Days from the civil date (H. Hinnant's `days_from_civil`), for any i32 year.
    let year = i64::from(date.year) - i64::from(date.month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month = i64::from(date.month);
    let shifted = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * shifted + 2) / 5 + i64::from(date.day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    let seconds =
        days * 86_400 + i64::from(hour) * 3600 + i64::from(minute) * 60 + i64::from(second);
    js_sys::Date::new(&JsValue::from_f64(seconds as f64 * 1000.0))
}

fn instant_date(unix_seconds: i64) -> js_sys::Date {
    js_sys::Date::new(&JsValue::from_f64(unix_seconds as f64 * 1000.0))
}

/// `iso8601` has no names in `Intl`; its labels use `gregory` (upstream `labelCalendar`).
fn label_calendar(calendar: &str) -> &str {
    if calendar == "iso8601" {
        "gregory"
    } else {
        calendar
    }
}

fn part_kind(kind: &str) -> PartKind {
    match kind {
        "era" => PartKind::Era,
        "year" => PartKind::Year,
        "relatedYear" => PartKind::RelatedYear,
        "yearName" => PartKind::YearName,
        "month" => PartKind::Month,
        "day" => PartKind::Day,
        "weekday" => PartKind::Weekday,
        "dayPeriod" => PartKind::DayPeriod,
        "hour" => PartKind::Hour,
        "minute" => PartKind::Minute,
        "second" => PartKind::Second,
        "timeZoneName" => PartKind::TimeZoneName,
        _ => PartKind::Literal,
    }
}

/// `formatToParts`'s answer as parts.
fn parts_of(parts: &Array) -> Vec<DatePart> {
    let (type_key, value_key) = (JsValue::from_str("type"), JsValue::from_str("value"));
    let text = |part: &JsValue, key: &JsValue| {
        Reflect::get(part, key)
            .ok()
            .and_then(|v| v.as_string())
            .unwrap_or_default()
    };
    parts
        .iter()
        .map(|part| DatePart::new(part_kind(&text(&part, &type_key)), text(&part, &value_key)))
        .collect()
}

/// `Intl`'s name for a width; a numeric weekday or era is the short one.
fn width_name(width: Width) -> &'static str {
    match width {
        Width::Narrow => "narrow",
        Width::Long => "long",
        Width::Numeric | Width::Short => "short",
    }
}

/// A style's `Intl.DateTimeFormatOptions`; `None` for a style with no field, which
/// `Intl` would write as a numeric date.
fn date_options(style: DateStyle) -> Option<Vec<(&'static str, &'static str)>> {
    let mut options = Vec::new();
    if let Some(era) = style.era {
        options.push(("era", width_name(era)));
    }
    if style.year {
        options.push(("year", "numeric"));
    }
    if let Some(month) = style.month {
        let width = match month {
            Width::Numeric => "numeric",
            other => width_name(other),
        };
        options.push(("month", width));
    }
    if style.day {
        options.push(("day", "numeric"));
    }
    if let Some(weekday) = style.weekday {
        options.push(("weekday", width_name(weekday)));
    }
    (!options.is_empty()).then_some(options)
}

pub(crate) fn date_to_parts(
    date: IsoDate,
    style: DateStyle,
    locale: &str,
    calendar: &str,
) -> Option<Vec<DatePart>> {
    let mut options = date_options(style)?;
    options.push(("calendar", label_calendar(calendar)));
    options.push(("timeZone", "UTC"));
    let format = date_time_format(locale, &options)?;
    let parts = format.format_to_parts(&utc_date(date, 0, 0, 0)).ok()?;
    Some(parts_of(&parts))
}

pub(crate) fn date_range(
    start: IsoDate,
    end: IsoDate,
    locale: &str,
    calendar: &str,
) -> Option<String> {
    let options = [
        ("year", "numeric"),
        ("month", "short"),
        ("day", "numeric"),
        ("calendar", label_calendar(calendar)),
        ("timeZone", "UTC"),
    ];
    let format = date_time_format(locale, &options)?;
    format
        .format_range(&utc_date(start, 0, 0, 0), &utc_date(end, 0, 0, 0))
        .ok()
}

fn language(tag: &str) -> Option<String> {
    IntlLocale::new(tag).ok().map(|locale| locale.language())
}

/// Upstream `plainDateWeekdayNames`: `None` when `Intl` has no data for the language
/// and would answer in the host's default locale.
pub(crate) fn weekday_names(locale: &str, width: Width) -> Option<[String; 7]> {
    let options = [
        ("weekday", width_name(width)),
        ("calendar", "gregory"),
        ("timeZone", "UTC"),
    ];
    let format = date_time_format(locale, &options)?;
    let resolved = Reflect::get(&format.resolved_options(), &JsValue::from_str("locale"))
        .ok()?
        .as_string()?;
    if language(&resolved)? != language(locale)? {
        return None;
    }
    let mut out: [String; 7] = Default::default();
    for (day, slot) in out.iter_mut().enumerate() {
        // January 4, 1970 was a Sunday.
        let date = IsoDate::new(1970, 1, 4 + day as u8);
        *slot = format.format(&utc_date(date, 0, 0, 0)).ok()?;
    }
    Some(out)
}

/// Upstream `timeFormat.ts`'s formatter: a twelve-hour clock's hour unpadded, a
/// twenty-four-hour one's padded, `hourCycle` rather than `hour12` (which resolves to
/// h11 in `ja-JP` and writes noon as "午後0:30").
pub(crate) fn time_to_parts(
    time: jiff::civil::Time,
    locale: &str,
    hour_cycle: Option<HourCycle>,
    include_seconds: bool,
) -> Vec<DatePart> {
    let hour = if hour_cycle == Some(HourCycle::H23) {
        "2-digit"
    } else {
        "numeric"
    };
    let mut options = vec![("hour", hour), ("minute", "2-digit")];
    if include_seconds {
        options.push(("second", "2-digit"));
    }
    match hour_cycle {
        Some(HourCycle::H12) => options.push(("hourCycle", "h12")),
        Some(HourCycle::H23) => options.push(("hourCycle", "h23")),
        None => {}
    }
    options.push(("timeZone", "UTC"));
    let Some(format) = date_time_format(locale, &options) else {
        return Vec::new();
    };
    let at = utc_date(
        IsoDate::new(2000, 1, 1),
        time.hour() as u8,
        time.minute() as u8,
        time.second() as u8,
    );
    format
        .format_to_parts(&at)
        .map(|parts| parts_of(&parts))
        .unwrap_or_default()
}

/// Upstream Schedule's `formatHour`.
pub(crate) fn hour(hour: u8, locale: &str) -> Option<String> {
    let format = date_time_format(locale, &[("hour", "numeric"), ("timeZone", "UTC")])?;
    format
        .format(&utc_date(IsoDate::new(2026, 1, 1), hour, 0, 0))
        .ok()
}

/// Upstream `formatInstant`'s option bags (`FULL_OPTIONS`, `TIME_OPTIONS`,
/// `DATE_TIME_OPTIONS` and the shared date formats) and Schedule's.
pub(crate) fn instant(
    unix_seconds: i64,
    zone: &Zone,
    style: InstantStyle,
    locale: &str,
    calendar: &str,
) -> Option<String> {
    const TIME: [(&str, &str); 2] = [("hour", "numeric"), ("minute", "2-digit")];
    let mut options: Vec<(&str, &str)> = match style {
        InstantStyle::Date => vec![("year", "numeric"), ("month", "short"), ("day", "numeric")],
        InstantStyle::DateLong => vec![("year", "numeric"), ("month", "long"), ("day", "numeric")],
        InstantStyle::DateWeekday => vec![
            ("year", "numeric"),
            ("month", "short"),
            ("day", "numeric"),
            ("weekday", "short"),
        ],
        InstantStyle::DateTime | InstantStyle::DateTimeZone => {
            let mut options = vec![("year", "numeric"), ("month", "short"), ("day", "numeric")];
            options.extend(TIME);
            options
        }
        InstantStyle::Time | InstantStyle::TimeZone => TIME.to_vec(),
        InstantStyle::Full | InstantStyle::FullLongZone => {
            let mut options = vec![("year", "numeric"), ("month", "long"), ("day", "numeric")];
            options.extend(TIME);
            options.push(("second", "2-digit"));
            options
        }
        InstantStyle::MonthDayTime => {
            let mut options = vec![("month", "long"), ("day", "numeric")];
            options.extend(TIME);
            options
        }
    };
    match style {
        InstantStyle::DateTimeZone | InstantStyle::TimeZone | InstantStyle::Full => {
            options.push(("timeZoneName", "short"));
        }
        InstantStyle::FullLongZone => options.push(("timeZoneName", "long")),
        _ => {}
    }
    // `time` has no date, and upstream gives it no calendar.
    if !matches!(style, InstantStyle::Time | InstantStyle::TimeZone) {
        options.push(("calendar", label_calendar(calendar)));
    }
    options.push(("timeZone", zone.iana_name().unwrap_or("UTC")));
    let format = date_time_format(locale, &options)?;
    Some(
        format
            .format(&instant_date(unix_seconds))
            .unwrap_or_default(),
    )
}

pub(crate) fn zone_name(
    unix_seconds: i64,
    zone: &Zone,
    style: ZoneNameStyle,
    locale: &str,
) -> Option<String> {
    let name = match style {
        ZoneNameStyle::Short => "short",
        ZoneNameStyle::Long => "long",
    };
    let options = [
        ("timeZone", zone.iana_name().unwrap_or("UTC")),
        ("timeZoneName", name),
    ];
    let parts = date_time_format(locale, &options)?
        .format_to_parts(&instant_date(unix_seconds))
        .ok()?;
    parts_of(&parts)
        .into_iter()
        .find(|part| part.kind == PartKind::TimeZoneName)
        .map(|part| part.value)
}

/// Upstream `formatRelativeTime`'s formatter.
pub(crate) fn relative(
    value: i64,
    unit: RelativeUnit,
    locale: &str,
    narrow: bool,
    auto: bool,
) -> Option<String> {
    let options = [
        ("numeric", if auto { "auto" } else { "always" }),
        ("style", if narrow { "narrow" } else { "long" }),
    ];
    let format = cached(
        "RelativeTimeFormat",
        locale,
        &options,
        RelativeTimeFormat::new,
    )?;
    let unit = match unit {
        RelativeUnit::Second => "second",
        RelativeUnit::Minute => "minute",
        RelativeUnit::Hour => "hour",
        RelativeUnit::Day => "day",
        RelativeUnit::Month => "month",
        RelativeUnit::Year => "year",
    };
    format.format(value as f64, unit).ok()
}

fn display_name(kind: &str, code: &str, locale: &str) -> Option<String> {
    let names = cached("DisplayNames", locale, &[("type", kind)], DisplayNames::new)?;
    names
        .of(code)
        .ok()?
        .as_string()
        .filter(|name| !name.is_empty())
}

/// Upstream `calendarDisplayName`.
pub(crate) fn calendar_name(calendar: &str, locale: &str) -> Option<String> {
    display_name("calendar", calendar, locale)
}

/// Upstream `plainDateWeekFieldName`.
pub(crate) fn week_field_name(locale: &str) -> Option<String> {
    display_name("dateTimeField", "weekOfYear", locale)
}

//! The same tests natively (jiff, ICU4X and the exported CLDR forms) and in Node (`Intl`):
//! `cargo test -p rustryx-intl`, and `CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=
//! wasm-bindgen-test-runner TZ=America/Sao_Paulo cargo test -p rustryx-intl --target
//! wasm32-unknown-unknown`.
//!
//! Where the halves give the same answer, a test says so once. Where they legitimately
//! differ (ICU4X's CLDR beside the browser's, ICU4X's field sets beside `Intl`'s option
//! bags, V8's plain space where CLDR has a narrow no-break space), a case names the native
//! answer, and the web half is held to what Node's own `Intl` answers to upstream's call,
//! written out in JavaScript and run apart from the bindings under test.

#[cfg(target_family = "wasm")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use jiff::Timestamp;
use jiff::civil::{DateTime, date};

use crate::Zone;

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

fn zone(name: &str) -> Zone {
    Zone::get(name).unwrap_or_else(|| panic!("{name} is a zone"))
}

// Normalization: ICU4X natively, the page's `normalize` in Node; the same answers.
#[test]
fn text_normalizes_in_the_three_forms() {
    use crate::normalize::{nfc, nfd, nfkc};
    use std::borrow::Cow;
    assert_eq!(nfd("é"), "e\u{301}");
    assert_eq!(nfd("Ångström"), "A\u{30a}ngstro\u{308}m");
    assert_eq!(nfc("e\u{301}"), "é");
    assert_eq!(nfkc("１２３ ﬁ"), "123 fi");
    assert_eq!(nfkc("½"), "1⁄2");
    assert!(matches!(nfc("plain"), Cow::Borrowed(_)));
    assert!(matches!(nfc("é"), Cow::Borrowed(_)), "already composed");
}

#[test]
fn offsets_follow_each_zones_rules() {
    let new_york = zone("America/New_York");
    assert_eq!(
        new_york.offset_seconds(at("2026-01-15T12:00:00Z")),
        -5 * 3600
    );
    assert_eq!(
        new_york.offset_seconds(at("2026-07-01T12:00:00Z")),
        -4 * 3600
    );
    // A quarter-hour zone and a half-hour daylight saving.
    assert_eq!(
        zone("Asia/Kathmandu").offset_seconds(at("2026-07-01T00:00:00Z")),
        5 * 3600 + 45 * 60
    );
    let lord_howe = zone("Australia/Lord_Howe");
    assert_eq!(
        lord_howe.offset_seconds(at("2026-01-15T00:00:00Z")),
        11 * 3600
    );
    assert_eq!(
        lord_howe.offset_seconds(at("2026-07-15T00:00:00Z")),
        10 * 3600 + 30 * 60
    );
    // The moment a transition happens.
    assert_eq!(
        new_york.offset_seconds(at("2026-03-08T06:59:59Z")),
        -5 * 3600
    );
    assert_eq!(
        new_york.offset_seconds(at("2026-03-08T07:00:00Z")),
        -4 * 3600
    );
    assert_eq!(Zone::utc().offset_seconds(at("2026-07-01T00:00:00Z")), 0);
}

#[test]
fn wall_clocks() {
    let vilnius = zone("Europe/Vilnius");
    assert_eq!(
        vilnius.to_datetime(at("2026-12-02T22:30:15Z")),
        date(2026, 12, 3).at(0, 30, 15, 0)
    );
    assert_eq!(
        zone("America/Los_Angeles").to_datetime(at("2026-01-01T03:00:00Z")),
        date(2025, 12, 31).at(19, 0, 0, 0)
    );
}

#[test]
fn wall_clocks_read_back_as_date_reads_them() {
    let new_york = zone("America/New_York");
    let instant = |dt: DateTime| new_york.to_timestamp(dt).unwrap();
    assert_eq!(
        instant(date(2026, 7, 1).at(9, 30, 0, 0)),
        at("2026-07-01T13:30:00Z")
    );
    // 02:30 on the spring-forward day never happens: read in the offset before (EST), so
    // it is 03:30 EDT.
    assert_eq!(
        instant(date(2026, 3, 8).at(2, 30, 0, 0)),
        at("2026-03-08T07:30:00Z")
    );
    // 01:30 on the fall-back day happens twice: the earlier (EDT).
    assert_eq!(
        instant(date(2026, 11, 1).at(1, 30, 0, 0)),
        at("2026-11-01T05:30:00Z")
    );
    // Round trips away from transitions, in a zone east of Greenwich.
    let kathmandu = zone("Asia/Kathmandu");
    let wall = date(2026, 2, 28).at(23, 59, 59, 0);
    assert_eq!(
        kathmandu.to_datetime(kathmandu.to_timestamp(wall).unwrap()),
        wall
    );
}

#[test]
fn names() {
    assert!(Zone::get("Not/AZone").is_none());
    assert_eq!(
        zone("america/new_york").iana_name(),
        Some("America/New_York")
    );
    assert_eq!(
        Zone::utc().iana_name().map(|n| n.to_ascii_uppercase()),
        Some("UTC".into())
    );
    // The system's zone always answers something.
    let system = Zone::system();
    let now = at("2026-07-01T00:00:00Z");
    assert!(system.offset_seconds(now).abs() <= 14 * 3600);
}

/// In Node the system zone is the process's `TZ`, which a browser's user sets by being
/// somewhere: the build that read every "local" time as UTC must not come back.
#[cfg(target_family = "wasm")]
#[test]
fn the_browsers_zone_is_the_users() {
    let tz = js_sys::Reflect::get(&js_sys::global(), &"process".into())
        .and_then(|p| js_sys::Reflect::get(&p, &"env".into()))
        .and_then(|env| js_sys::Reflect::get(&env, &"TZ".into()))
        .ok()
        .and_then(|v| v.as_string());
    let system = Zone::system();
    if let Some(tz) = tz {
        assert_eq!(system.iana_name(), Some(tz.as_str()));
    }
    // The offset agrees with Date's own local clock.
    let ms = 1_782_000_000_000.0;
    let date = js_sys::Date::new(&ms.into());
    assert_eq!(
        system.offset_seconds(Timestamp::from_millisecond(ms as i64).unwrap()),
        -(date.get_timezone_offset() as i32) * 60
    );
}

// Dates, times, instants, relative times and display names.

use crate::{
    DatePart, DateStyle, HourCycle, InstantStyle, IsoDate, PartKind, RelativeUnit, Width,
    ZoneNameStyle, calendar_display_name, format_date_range, format_date_to_parts, format_hour,
    format_instant, format_relative_time, format_time_to_parts, format_zone_name, week_field_name,
    weekday_names,
};

/// 2025-03-21T21:51:07Z: 2:51:07 PM in Los Angeles (PDT), 22:51 in Berlin (CET).
const T0: i64 = 1_742_593_867;

fn joined(parts: &[DatePart]) -> String {
    parts.iter().map(|p| p.value.as_str()).collect()
}

/// Every white space as a plain space: CLDR puts a narrow no-break space before a day
/// period, which V8's `format` writes as a plain one, and thin spaces around a range's dash.
fn spaced(text: &str) -> String {
    text.replace(char::is_whitespace, " ")
}

fn time(hour: i8, minute: i8, second: i8) -> jiff::civil::Time {
    jiff::civil::Time::new(hour, minute, second, 0).unwrap()
}

/// What Node's own `Intl` answers to a JavaScript expression.
#[cfg(target_family = "wasm")]
fn js(expression: &str) -> Option<String> {
    js_sys::eval(expression).ok()?.as_string()
}

/// Natively the answer is `native`; in Node it is what Node's `Intl` answers to `node`.
#[track_caller]
fn check(ours: Option<String>, native: Option<&str>, node: &str) {
    #[cfg(not(target_family = "wasm"))]
    assert_eq!(ours.as_deref(), native, "{node}");
    #[cfg(target_family = "wasm")]
    {
        let _ = native;
        let node_answer = js(node);
        assert!(node_answer.is_some(), "Node answers {node}");
        assert_eq!(ours, node_answer, "{node}");
    }
}

/// `Intl`'s name for a part's kind.
#[cfg(target_family = "wasm")]
fn kind_name(kind: PartKind) -> &'static str {
    match kind {
        PartKind::Literal => "literal",
        PartKind::Era => "era",
        PartKind::Year => "year",
        PartKind::RelatedYear => "relatedYear",
        PartKind::YearName => "yearName",
        PartKind::Month => "month",
        PartKind::Day => "day",
        PartKind::Weekday => "weekday",
        PartKind::DayPeriod => "dayPeriod",
        PartKind::Hour => "hour",
        PartKind::Minute => "minute",
        PartKind::Second => "second",
        PartKind::TimeZoneName => "timeZoneName",
    }
}

/// Parts as [`check`] holds them: natively their text; in Node each part's kind and text,
/// against `formatToParts` (`node`, an array of parts).
#[track_caller]
fn check_parts(ours: Option<Vec<DatePart>>, native: Option<&str>, node: &str) {
    #[cfg(not(target_family = "wasm"))]
    check(ours.map(|parts| joined(&parts)), native, node);
    #[cfg(target_family = "wasm")]
    {
        let ours = ours.map(|parts| {
            parts
                .iter()
                .map(|p| format!("{}:{}", kind_name(p.kind), p.value))
                .collect::<Vec<_>>()
                .join("|")
        });
        check(
            ours,
            native,
            &format!("{node}.map(p => p.type + ':' + p.value).join('|')"),
        );
    }
}

/// `Intl` has no names for `iso8601`; its labels are `gregory`'s.
fn label(calendar: &str) -> &str {
    if calendar == "iso8601" {
        "gregory"
    } else {
        calendar
    }
}

// The answers the two halves share, whatever their CLDR versions.
#[test]
fn the_halves_agree_where_the_data_does() {
    let date = |locale, style, calendar| {
        format_date_to_parts(IsoDate::new(2024, 3, 9), style, locale, calendar)
            .map(|parts| joined(&parts))
    };
    assert_eq!(
        date("en-US", DateStyle::MEDIUM, "gregory").as_deref(),
        Some("Mar 9, 2024")
    );
    assert_eq!(
        date("de", DateStyle::MEDIUM, "gregory").as_deref(),
        Some("9. März 2024")
    );
    assert_eq!(
        date("ja", DateStyle::MEDIUM_WEEKDAY, "gregory").as_deref(),
        Some("2024年3月9日(土)")
    );
    assert_eq!(
        date("en", DateStyle::LONG, "persian").as_deref(),
        Some("Esfand 19, 1402 AP")
    );
    let range = format_date_range(
        IsoDate::new(2024, 3, 9),
        IsoDate::new(2024, 3, 10),
        "en",
        "gregory",
    );
    assert_eq!(
        range.as_deref().map(spaced).as_deref(),
        Some("Mar 9 – 10, 2024")
    );
    let clock = joined(&format_time_to_parts(
        time(14, 30, 0),
        "en-US",
        Some(HourCycle::H12),
        false,
    ));
    assert_eq!(spaced(&clock), "2:30 PM");
    let la = crate::Zone::get("America/Los_Angeles").unwrap();
    let full = format_instant(T0, &la, InstantStyle::Full, "en-US", "gregory").unwrap();
    assert_eq!(spaced(&full), "March 21, 2025 at 2:51:07 PM PDT");
    assert_eq!(
        format_zone_name(T0, &la, ZoneNameStyle::Long, "en-US").as_deref(),
        Some("Pacific Daylight Time")
    );
    let relative =
        |value, unit, narrow, auto| format_relative_time(value, unit, "en", narrow, auto);
    assert_eq!(
        relative(-2, RelativeUnit::Hour, false, false).as_deref(),
        Some("2 hours ago")
    );
    assert_eq!(
        relative(-1, RelativeUnit::Day, false, true).as_deref(),
        Some("yesterday")
    );
    assert_eq!(
        calendar_display_name("persian", "en").as_deref(),
        Some("Persian Calendar")
    );
    assert_eq!(week_field_name("de").as_deref(), Some("Woche"));
    assert_eq!(
        weekday_names("en", Width::Short)
            .map(|names| names.join(" "))
            .as_deref(),
        Some("Sun Mon Tue Wed Thu Fri Sat")
    );
}

#[test]
fn dates_in_every_calendar() {
    // Locale, calendar, style, date, upstream's option bag, and the native answer.
    #[allow(clippy::type_complexity)]
    let cases: &[(&str, &str, DateStyle, (i32, u8, u8), &str, Option<&str>)] = &[
        (
            "en-US",
            "gregory",
            DateStyle::MEDIUM,
            (2024, 3, 9),
            "year: 'numeric', month: 'short', day: 'numeric'",
            Some("Mar 9, 2024"),
        ),
        (
            "en-GB",
            "gregory",
            DateStyle::NUMERIC,
            (2024, 3, 9),
            "year: 'numeric', month: 'numeric', day: 'numeric'",
            Some("09/03/2024"),
        ),
        (
            "en-GB",
            "gregory",
            DateStyle::MEDIUM,
            (2026, 6, 15),
            "year: 'numeric', month: 'short', day: 'numeric'",
            Some("15 Jun 2026"),
        ),
        (
            "de",
            "gregory",
            DateStyle::MEDIUM,
            (2024, 3, 9),
            "year: 'numeric', month: 'short', day: 'numeric'",
            Some("9. März 2024"),
        ),
        (
            "de",
            "gregory",
            DateStyle::LONG_WEEKDAY,
            (2026, 6, 15),
            "year: 'numeric', month: 'long', day: 'numeric', weekday: 'long'",
            Some("Montag, 15. Juni 2026"),
        ),
        (
            "ja",
            "gregory",
            DateStyle::MEDIUM_WEEKDAY,
            (2024, 3, 9),
            "year: 'numeric', month: 'short', day: 'numeric', weekday: 'short'",
            Some("2024年3月9日(土)"),
        ),
        (
            "zh",
            "gregory",
            DateStyle::LONG,
            (2026, 6, 15),
            "year: 'numeric', month: 'long', day: 'numeric'",
            Some("2026年6月15日"),
        ),
        (
            "ar-EG",
            "gregory",
            DateStyle::LONG,
            (2024, 3, 9),
            "year: 'numeric', month: 'long', day: 'numeric'",
            Some("٩ مارس ٢٠٢٤"),
        ),
        (
            "fa",
            "gregory",
            DateStyle::MEDIUM,
            (2026, 6, 15),
            "year: 'numeric', month: 'short', day: 'numeric'",
            Some("۱۵ ژوئن ۲۰۲۶"),
        ),
        (
            "he",
            "gregory",
            DateStyle::LONG,
            (2024, 3, 9),
            "year: 'numeric', month: 'long', day: 'numeric'",
            Some("9 במרץ 2024"),
        ),
        (
            "en",
            "gregory",
            DateStyle::MONTH_YEAR,
            (2024, 3, 9),
            "year: 'numeric', month: 'long'",
            Some("March 2024"),
        ),
        (
            "en",
            "gregory",
            DateStyle::MONTH_DAY,
            (2024, 3, 9),
            "month: 'short', day: 'numeric'",
            Some("Mar 9"),
        ),
        (
            "en",
            "gregory",
            DateStyle::WEEKDAY,
            (2024, 3, 9),
            "weekday: 'short'",
            Some("Sat"),
        ),
        (
            "en",
            "gregory",
            DateStyle::month(Width::Narrow),
            (2024, 3, 9),
            "month: 'narrow'",
            Some("M"),
        ),
        (
            "en",
            "gregory",
            DateStyle::YEAR.with_era(Width::Long),
            (2024, 3, 9),
            "era: 'long', year: 'numeric'",
            Some("2024 Anno Domini"),
        ),
        (
            "en",
            "iso8601",
            DateStyle::MEDIUM,
            (2024, 3, 9),
            "year: 'numeric', month: 'short', day: 'numeric'",
            Some("Mar 9, 2024"),
        ),
        (
            "en",
            "islamic-umalqura",
            DateStyle::LONG,
            (2024, 3, 9),
            "year: 'numeric', month: 'long', day: 'numeric'",
            Some("Shaʻban 28, 1445 AH"),
        ),
        (
            "ar-EG",
            "islamic-umalqura",
            DateStyle::LONG,
            (2026, 6, 15),
            "year: 'numeric', month: 'long', day: 'numeric'",
            Some("٢٩ ذو الحجة ١٤٤٧ هـ"),
        ),
        (
            "en",
            "hebrew",
            DateStyle::LONG,
            (2024, 3, 9),
            "year: 'numeric', month: 'long', day: 'numeric'",
            Some("29 Adar I 5784"),
        ),
        (
            "he",
            "hebrew",
            DateStyle::LONG,
            (2024, 3, 9),
            "year: 'numeric', month: 'long', day: 'numeric'",
            Some("כ״ט באדר א׳ ה׳תשפ״ד"),
        ),
        (
            "en",
            "persian",
            DateStyle::LONG,
            (2024, 3, 9),
            "year: 'numeric', month: 'long', day: 'numeric'",
            Some("Esfand 19, 1402 AP"),
        ),
        (
            "fa",
            "persian",
            DateStyle::LONG,
            (2026, 6, 15),
            "year: 'numeric', month: 'long', day: 'numeric'",
            Some("۲۵ خرداد ۱۴۰۵"),
        ),
        (
            "ja",
            "japanese",
            DateStyle::LONG,
            (2024, 3, 9),
            "year: 'numeric', month: 'long', day: 'numeric'",
            Some("令和6年3月9日"),
        ),
        (
            "ja",
            "japanese",
            DateStyle::LONG.with_era(Width::Short),
            (2019, 4, 30),
            "era: 'short', year: 'numeric', month: 'long', day: 'numeric'",
            Some("平成31年4月30日"),
        ),
        (
            "th",
            "buddhist",
            DateStyle::LONG,
            (2026, 6, 15),
            "year: 'numeric', month: 'long', day: 'numeric'",
            Some("15 ม\u{e34}ถ\u{e38}นายน 2569"),
        ),
        (
            "en",
            "buddhist",
            DateStyle::MEDIUM,
            (2024, 3, 9),
            "year: 'numeric', month: 'short', day: 'numeric'",
            Some("Mar 9, 2567 BE"),
        ),
        (
            "zh",
            "chinese",
            DateStyle::LONG,
            (2024, 3, 9),
            "year: 'numeric', month: 'long', day: 'numeric'",
            Some("2024年正月廿九"),
        ),
        (
            "en",
            "chinese",
            DateStyle::MONTH_YEAR,
            (2026, 6, 15),
            "year: 'numeric', month: 'long'",
            Some("Fifth Month 2026(bing-wu)"),
        ),
    ];
    for &(locale, calendar, style, (y, m, d), options, native) in cases {
        let ours = format_date_to_parts(IsoDate::new(y, m, d), style, locale, calendar);
        let node = format!(
            "new Intl.DateTimeFormat({locale:?}, {{{options}, calendar: {:?}, timeZone: 'UTC'}})\
             .formatToParts(Date.UTC({y}, {m} - 1, {d}))",
            label(calendar)
        );
        check_parts(ours, native, &node);
    }
}

#[test]
fn parts_name_each_field() {
    let kinds = |locale, style, calendar, (y, m, d)| -> Vec<PartKind> {
        format_date_to_parts(IsoDate::new(y, m, d), style, locale, calendar)
            .unwrap()
            .iter()
            .map(|p| p.kind)
            .filter(|k| *k != PartKind::Literal)
            .collect()
    };
    assert_eq!(
        kinds("en", DateStyle::LONG, "persian", (2026, 10, 30)),
        [
            PartKind::Month,
            PartKind::Day,
            PartKind::Year,
            PartKind::Era
        ]
    );
    let parts = format_date_to_parts(IsoDate::new(2026, 10, 30), DateStyle::LONG, "en", "persian");
    assert_eq!(parts.unwrap()[0], DatePart::new(PartKind::Month, "Aban"));
    // A Chinese year relates to its Gregorian one.
    assert!(
        kinds("zh", DateStyle::LONG, "chinese", (2026, 6, 15)).contains(&PartKind::RelatedYear)
    );
    assert!(kinds("ja", DateStyle::LONG, "japanese", (2026, 6, 15)).contains(&PartKind::Era));
    assert_eq!(
        kinds("en", DateStyle::LONG_WEEKDAY, "gregory", (2026, 6, 15)),
        [
            PartKind::Weekday,
            PartKind::Month,
            PartKind::Day,
            PartKind::Year
        ]
    );
    // A style with no field writes nothing (Intl would write a numeric date).
    assert_eq!(
        format_date_to_parts(
            IsoDate::new(2026, 6, 15),
            DateStyle::default(),
            "en",
            "gregory"
        ),
        None
    );
}

// AST-111 FR2: the calendar given writes the date, whatever the locale's keyword says.
#[test]
fn a_locale_keyword_never_chooses_the_calendar() {
    let date = |locale, calendar| {
        joined(
            &format_date_to_parts(IsoDate::new(2026, 6, 15), DateStyle::LONG, locale, calendar)
                .unwrap(),
        )
    };
    let gregorian = date("th-TH-u-ca-buddhist", "gregory");
    assert!(gregorian.contains("2026"), "{gregorian}");
    let buddhist = date("th-TH", "buddhist");
    assert!(buddhist.contains("2569"), "{buddhist}");
    let persian = date("en-u-ca-persian", "gregory");
    assert!(persian.contains("2026"), "{persian}");
    let la = crate::Zone::get("America/Los_Angeles").unwrap();
    let instant = format_instant(
        T0,
        &la,
        InstantStyle::Date,
        "th-TH-u-ca-buddhist",
        "gregory",
    );
    assert!(instant.unwrap().contains("2025"));
}

#[test]
fn ranges() {
    // Locale, calendar, start, end, and the native answer: Gregorian dates have Intl's
    // exported forms; ICU4X has no interval patterns for another calendar.
    #[allow(clippy::type_complexity)]
    let cases: &[(&str, &str, (i32, u8, u8), (i32, u8, u8), Option<&str>)] = &[
        (
            "en",
            "gregory",
            (2024, 3, 9),
            (2024, 3, 10),
            Some("Mar 9\u{2009}–\u{2009}10, 2024"),
        ),
        (
            "en",
            "gregory",
            (2024, 12, 30),
            (2025, 1, 2),
            Some("Dec 30, 2024\u{2009}–\u{2009}Jan 2, 2025"),
        ),
        (
            "en",
            "gregory",
            (2024, 3, 9),
            (2024, 3, 9),
            Some("Mar 9, 2024"),
        ),
        (
            "en",
            "gregory",
            (2024, 3, 9),
            (2024, 4, 10),
            Some("Mar 9\u{2009}–\u{2009}Apr 10, 2024"),
        ),
        (
            "de",
            "gregory",
            (2024, 3, 9),
            (2024, 3, 10),
            Some("9.–10. März 2024"),
        ),
        (
            "ja",
            "gregory",
            (2024, 3, 9),
            (2024, 3, 10),
            Some("2024/03/09～2024/03/10"),
        ),
        (
            "en-GB",
            "gregory",
            (2024, 3, 9),
            (2024, 4, 10),
            Some("9 Mar\u{2009}–\u{2009}10 Apr 2024"),
        ),
        (
            "fa",
            "gregory",
            (2024, 3, 9),
            (2024, 3, 10),
            Some("۹ تا ۱۰ مارس ۲۰۲۴"),
        ),
        (
            "he",
            "gregory",
            (2024, 3, 9),
            (2024, 3, 10),
            Some("9–10 במרץ 2024"),
        ),
        (
            "zh",
            "gregory",
            (2024, 12, 30),
            (2025, 1, 2),
            Some("2024/12/30 – 2025/1/2"),
        ),
        ("en", "persian", (2024, 3, 9), (2024, 3, 10), None),
        ("en", "hebrew", (2024, 3, 9), (2024, 4, 10), None),
        (
            "ar-EG",
            "islamic-umalqura",
            (2024, 3, 9),
            (2024, 3, 10),
            None,
        ),
    ];
    for &(locale, calendar, (y, m, d), (y2, m2, d2), native) in cases {
        let ours = format_date_range(
            IsoDate::new(y, m, d),
            IsoDate::new(y2, m2, d2),
            locale,
            calendar,
        );
        let node = format!(
            "new Intl.DateTimeFormat({locale:?}, {{year: 'numeric', month: 'short', day: 'numeric', \
             calendar: {:?}, timeZone: 'UTC'}}).formatRange(Date.UTC({y}, {m} - 1, {d}), \
             Date.UTC({y2}, {m2} - 1, {d2}))",
            label(calendar)
        );
        check(ours, native, &node);
    }
}

#[test]
fn times_in_twelve_and_twenty_four_hours() {
    // Locale, hour cycle, seconds, time, and the native answer.
    #[allow(clippy::type_complexity)]
    let cases: &[(&str, Option<HourCycle>, bool, (i8, i8, i8), &str)] = &[
        (
            "en-US",
            Some(HourCycle::H12),
            false,
            (14, 30, 0),
            "2:30\u{202f}PM",
        ),
        ("en-US", Some(HourCycle::H23), false, (14, 30, 0), "14:30"),
        ("en-US", None, true, (9, 5, 7), "9:05:07\u{202f}AM"),
        ("en-GB", None, false, (14, 30, 0), "14:30"),
        ("de", Some(HourCycle::H23), false, (9, 5, 0), "09:05"),
        ("ja", Some(HourCycle::H12), false, (12, 30, 0), "午後12:30"),
        ("ko", Some(HourCycle::H12), false, (14, 30, 0), "오후 2:30"),
        ("ar-EG", Some(HourCycle::H23), false, (14, 30, 0), "١٤:٣٠"),
        ("ar-EG", Some(HourCycle::H12), false, (14, 30, 0), "٢:٣٠ م"),
        ("zh", None, false, (14, 30, 0), "14:30"),
        ("fa", None, false, (14, 30, 0), "۱۴:۳۰"),
        (
            "he",
            Some(HourCycle::H12),
            true,
            (23, 59, 59),
            "11:59:59 PM",
        ),
    ];
    for &(locale, cycle, seconds, (h, m, s), native) in cases {
        let ours = format_time_to_parts(time(h, m, s), locale, cycle, seconds);
        // Upstream `timeFormat.ts`'s formatter.
        let hour = if cycle == Some(HourCycle::H23) {
            "2-digit"
        } else {
            "numeric"
        };
        let second = if seconds { ", second: '2-digit'" } else { "" };
        let hour_cycle = match cycle {
            Some(HourCycle::H12) => ", hourCycle: 'h12'",
            Some(HourCycle::H23) => ", hourCycle: 'h23'",
            None => "",
        };
        let node = format!(
            "new Intl.DateTimeFormat({locale:?}, {{hour: '{hour}', minute: '2-digit'{second}\
             {hour_cycle}, timeZone: 'UTC'}}).formatToParts(Date.UTC(2000, 0, 1, {h}, {m}, {s}))"
        );
        check_parts(Some(ours), Some(native), &node);
    }
    // A day period where the clock has twelve hours, the locale's own or a `-u-hc-`.
    let has_period = |locale, cycle| {
        format_time_to_parts(time(13, 0, 0), locale, cycle, false)
            .iter()
            .any(|p| p.kind == PartKind::DayPeriod)
    };
    assert!(has_period("en-US", None));
    assert!(!has_period("en-GB", None));
    assert!(!has_period("en-US-u-hc-h23", None));
    assert!(has_period("de", Some(HourCycle::H12)));
    assert!(!has_period("en-US", Some(HourCycle::H23)));
    // Natively CLDR's narrow no-break space stays before the day period.
    #[cfg(not(target_family = "wasm"))]
    assert_eq!(
        joined(&format_time_to_parts(
            time(14, 30, 0),
            "en-US",
            Some(HourCycle::H12),
            false
        )),
        "2:30\u{202f}PM"
    );
}

#[test]
fn hours() {
    let cases: &[(u8, &str, Option<&str>)] = &[
        (9, "en-US", Some("9\u{202f}AM")),
        (0, "en-US", Some("12\u{202f}AM")),
        (13, "de", Some("13 Uhr")),
        (9, "ja", Some("9時")),
    ];
    for &(hour, locale, native) in cases {
        let node = format!(
            "new Intl.DateTimeFormat({locale:?}, {{hour: 'numeric', timeZone: 'UTC'}})\
             .format(Date.UTC(2026, 0, 1, {hour}))"
        );
        check(format_hour(hour, locale), native, &node);
    }
}

/// Upstream `formatInstant`'s option bags, and Schedule's.
fn instant_options(style: InstantStyle) -> &'static str {
    match style {
        InstantStyle::Date => "year: 'numeric', month: 'short', day: 'numeric'",
        InstantStyle::DateLong => "year: 'numeric', month: 'long', day: 'numeric'",
        InstantStyle::DateWeekday => {
            "year: 'numeric', month: 'short', day: 'numeric', weekday: 'short'"
        }
        InstantStyle::DateTime => {
            "year: 'numeric', month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit'"
        }
        InstantStyle::DateTimeZone => {
            "year: 'numeric', month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit', timeZoneName: 'short'"
        }
        InstantStyle::Time => "hour: 'numeric', minute: '2-digit'",
        InstantStyle::TimeZone => "hour: 'numeric', minute: '2-digit', timeZoneName: 'short'",
        InstantStyle::Full => {
            "year: 'numeric', month: 'long', day: 'numeric', hour: 'numeric', minute: '2-digit', second: '2-digit', timeZoneName: 'short'"
        }
        InstantStyle::FullLongZone => {
            "year: 'numeric', month: 'long', day: 'numeric', hour: 'numeric', minute: '2-digit', second: '2-digit', timeZoneName: 'long'"
        }
        InstantStyle::MonthDayTime => {
            "month: 'long', day: 'numeric', hour: 'numeric', minute: '2-digit'"
        }
    }
}

#[test]
fn instants_in_a_zone() {
    // Style, locale, zone, calendar, and the native answer (ICU4X's field sets, which write
    // a German medium date as numbers where Intl's option bag names the month).
    #[allow(clippy::type_complexity)]
    let cases: &[(InstantStyle, &str, &str, &str, Option<&str>)] = &[
        (
            InstantStyle::Date,
            "en-US",
            "America/Los_Angeles",
            "gregory",
            Some("Mar 21, 2025"),
        ),
        (
            InstantStyle::Date,
            "ja",
            "Asia/Tokyo",
            "japanese",
            Some("令和7年3月22日"),
        ),
        (
            InstantStyle::Date,
            "de",
            "Europe/Berlin",
            "gregory",
            Some("21.03.2025"),
        ),
        (
            InstantStyle::Date,
            "fa",
            "UTC",
            "persian",
            Some("۱ فروردین ۱۴۰۴"),
        ),
        (
            InstantStyle::Date,
            "he",
            "Asia/Jerusalem",
            "hebrew",
            Some("כ״א באדר ה׳תשפ״ה"),
        ),
        (
            InstantStyle::DateLong,
            "en-US",
            "America/Los_Angeles",
            "gregory",
            Some("March 21, 2025"),
        ),
        (
            InstantStyle::DateLong,
            "ja",
            "Asia/Tokyo",
            "japanese",
            Some("令和7年3月22日"),
        ),
        (
            InstantStyle::DateLong,
            "de",
            "Europe/Berlin",
            "gregory",
            Some("21. März 2025"),
        ),
        (
            InstantStyle::DateLong,
            "fa",
            "UTC",
            "persian",
            Some("۱ فروردین ۱۴۰۴"),
        ),
        (
            InstantStyle::DateLong,
            "he",
            "Asia/Jerusalem",
            "hebrew",
            Some("כ״א באדר ה׳תשפ״ה"),
        ),
        (
            InstantStyle::DateWeekday,
            "en-US",
            "America/Los_Angeles",
            "gregory",
            Some("Fri, Mar 21, 2025"),
        ),
        (
            InstantStyle::DateWeekday,
            "ja",
            "Asia/Tokyo",
            "japanese",
            Some("令和7年3月22日(土)"),
        ),
        (
            InstantStyle::DateWeekday,
            "de",
            "Europe/Berlin",
            "gregory",
            Some("Fr., 21.03.2025"),
        ),
        (
            InstantStyle::DateWeekday,
            "fa",
            "UTC",
            "persian",
            Some("جمعه ۱ فروردین ۱۴۰۴"),
        ),
        (
            InstantStyle::DateWeekday,
            "he",
            "Asia/Jerusalem",
            "hebrew",
            Some("יום ו׳, כ״א באדר ה׳תשפ״ה"),
        ),
        (
            InstantStyle::DateTime,
            "en-US",
            "America/Los_Angeles",
            "gregory",
            Some("Mar 21, 2025, 2:51\u{202f}PM"),
        ),
        (
            InstantStyle::DateTime,
            "ja",
            "Asia/Tokyo",
            "japanese",
            Some("令和7年3月22日 6:51"),
        ),
        (
            InstantStyle::DateTime,
            "de",
            "Europe/Berlin",
            "gregory",
            Some("21.03.2025, 22:51"),
        ),
        (
            InstantStyle::DateTime,
            "fa",
            "UTC",
            "persian",
            Some("۱ فروردین ۱۴۰۴، ۲۱:۵۱"),
        ),
        (
            InstantStyle::DateTime,
            "he",
            "Asia/Jerusalem",
            "hebrew",
            Some("כ״א באדר ה׳תשפ״ה, 23:51"),
        ),
        (
            InstantStyle::DateTimeZone,
            "en-US",
            "America/Los_Angeles",
            "gregory",
            Some("Mar 21, 2025, 2:51\u{202f}PM PDT"),
        ),
        (
            InstantStyle::DateTimeZone,
            "ja",
            "Asia/Tokyo",
            "japanese",
            Some("令和7年3月22日 6:51 JST"),
        ),
        (
            InstantStyle::DateTimeZone,
            "de",
            "Europe/Berlin",
            "gregory",
            Some("21.03.2025, 22:51 MEZ"),
        ),
        (
            InstantStyle::DateTimeZone,
            "fa",
            "UTC",
            "persian",
            Some("۱ فروردین ۱۴۰۴، ۲۱:۵۱ (UTC)"),
        ),
        (
            InstantStyle::DateTimeZone,
            "he",
            "Asia/Jerusalem",
            "hebrew",
            Some("כ״א באדר ה׳תשפ״ה, 23:51 GMT\u{200e}+2\u{200e}"),
        ),
        (
            InstantStyle::Time,
            "en-US",
            "America/Los_Angeles",
            "gregory",
            Some("2:51\u{202f}PM"),
        ),
        (
            InstantStyle::Time,
            "ja",
            "Asia/Tokyo",
            "japanese",
            Some("6:51"),
        ),
        (
            InstantStyle::Time,
            "de",
            "Europe/Berlin",
            "gregory",
            Some("22:51"),
        ),
        (InstantStyle::Time, "fa", "UTC", "persian", Some("۲۱:۵۱")),
        (
            InstantStyle::Time,
            "he",
            "Asia/Jerusalem",
            "hebrew",
            Some("23:51"),
        ),
        (
            InstantStyle::TimeZone,
            "en-US",
            "America/Los_Angeles",
            "gregory",
            Some("2:51\u{202f}PM PDT"),
        ),
        (
            InstantStyle::TimeZone,
            "ja",
            "Asia/Tokyo",
            "japanese",
            Some("6:51 JST"),
        ),
        (
            InstantStyle::TimeZone,
            "de",
            "Europe/Berlin",
            "gregory",
            Some("22:51 MEZ"),
        ),
        (
            InstantStyle::TimeZone,
            "fa",
            "UTC",
            "persian",
            Some("۲۱:۵۱ UTC"),
        ),
        (
            InstantStyle::TimeZone,
            "he",
            "Asia/Jerusalem",
            "hebrew",
            Some("23:51 GMT\u{200e}+2\u{200e}"),
        ),
        (
            InstantStyle::Full,
            "en-US",
            "America/Los_Angeles",
            "gregory",
            Some("March 21, 2025 at 2:51:07\u{202f}PM PDT"),
        ),
        (
            InstantStyle::Full,
            "ja",
            "Asia/Tokyo",
            "japanese",
            Some("令和7年3月22日 6:51:07 JST"),
        ),
        (
            InstantStyle::Full,
            "de",
            "Europe/Berlin",
            "gregory",
            Some("21. März 2025 um 22:51:07 MEZ"),
        ),
        (
            InstantStyle::Full,
            "fa",
            "UTC",
            "persian",
            Some("۱ فروردین ۱۴۰۴ ساعت ۲۱:۵۱:۰۷ (UTC)"),
        ),
        (
            InstantStyle::Full,
            "he",
            "Asia/Jerusalem",
            "hebrew",
            Some("כ״א באדר ה׳תשפ״ה בשעה 23:51:07 GMT\u{200e}+2\u{200e}"),
        ),
        (
            InstantStyle::FullLongZone,
            "en-US",
            "America/Los_Angeles",
            "gregory",
            Some("March 21, 2025 at 2:51:07\u{202f}PM Pacific Daylight Time"),
        ),
        (
            InstantStyle::FullLongZone,
            "ja",
            "Asia/Tokyo",
            "japanese",
            Some("令和7年3月22日 6:51:07 日本標準時"),
        ),
        (
            InstantStyle::FullLongZone,
            "de",
            "Europe/Berlin",
            "gregory",
            Some("21. März 2025 um 22:51:07 Mitteleuropäische Normalzeit"),
        ),
        (
            InstantStyle::FullLongZone,
            "fa",
            "UTC",
            "persian",
            Some("۱ فروردین ۱۴۰۴ ساعت ۲۱:۵۱:۰۷ (زمان هماهنگ جهانی)"),
        ),
        (
            InstantStyle::FullLongZone,
            "he",
            "Asia/Jerusalem",
            "hebrew",
            Some("כ״א באדר ה׳תשפ״ה בשעה 23:51:07 שעון ישראל (חורף)"),
        ),
        (
            InstantStyle::MonthDayTime,
            "en-US",
            "America/Los_Angeles",
            "gregory",
            Some("March 21 at 2:51\u{202f}PM"),
        ),
        (
            InstantStyle::MonthDayTime,
            "ja",
            "Asia/Tokyo",
            "japanese",
            Some("3月22日 6:51"),
        ),
        (
            InstantStyle::MonthDayTime,
            "de",
            "Europe/Berlin",
            "gregory",
            Some("21. März um 22:51"),
        ),
        (
            InstantStyle::MonthDayTime,
            "fa",
            "UTC",
            "persian",
            Some("۱ فروردین ساعت ۲۱:۵۱"),
        ),
        (
            InstantStyle::MonthDayTime,
            "he",
            "Asia/Jerusalem",
            "hebrew",
            Some("כ״א באדר בשעה 23:51"),
        ),
    ];
    for &(style, locale, zone, calendar, native) in cases {
        let ours = format_instant(
            T0,
            &crate::Zone::get(zone).unwrap(),
            style,
            locale,
            calendar,
        );
        // `time` has no date, and upstream gives it no calendar.
        let calendar = if matches!(style, InstantStyle::Time | InstantStyle::TimeZone) {
            String::new()
        } else {
            format!(", calendar: {calendar:?}")
        };
        let node = format!(
            "new Intl.DateTimeFormat({locale:?}, {{{}{calendar}, timeZone: {zone:?}}})\
             .format({T0} * 1000)",
            instant_options(style)
        );
        check(ours, native, &node);
    }
}

#[test]
fn zone_names() {
    let cases: &[(&str, &str, Option<&str>, Option<&str>)] = &[
        (
            "America/Los_Angeles",
            "en-US",
            Some("PDT"),
            Some("Pacific Daylight Time"),
        ),
        (
            "Europe/Berlin",
            "de",
            Some("MEZ"),
            Some("Mitteleuropäische Normalzeit"),
        ),
        (
            "Asia/Kolkata",
            "en",
            Some("GMT+5:30"),
            Some("India Standard Time"),
        ),
        ("Asia/Tokyo", "ja", Some("JST"), Some("日本標準時")),
        ("UTC", "en", Some("UTC"), Some("Coordinated Universal Time")),
        (
            "Asia/Jerusalem",
            "he",
            Some("GMT\u{200e}+2\u{200e}"),
            Some("שעון ישראל (חורף)"),
        ),
    ];
    for &(zone, locale, short, long) in cases {
        let at = crate::Zone::get(zone).unwrap();
        for (style, name, native) in [
            (ZoneNameStyle::Short, "short", short),
            (ZoneNameStyle::Long, "long", long),
        ] {
            let node = format!(
                "new Intl.DateTimeFormat({locale:?}, {{timeZone: {zone:?}, timeZoneName: '{name}'}})\
                 .formatToParts({T0} * 1000).find(p => p.type === 'timeZoneName').value"
            );
            check(format_zone_name(T0, &at, style, locale), native, &node);
        }
    }
}

#[test]
fn relative_times() {
    // Locale, value, unit, narrow, numeric `auto`, and the native answer.
    #[allow(clippy::type_complexity)]
    let cases: &[(&str, i64, RelativeUnit, bool, bool, Option<&str>)] = &[
        (
            "en",
            -2,
            RelativeUnit::Hour,
            false,
            false,
            Some("2 hours ago"),
        ),
        ("en", -1, RelativeUnit::Day, false, true, Some("yesterday")),
        ("en", 2, RelativeUnit::Day, false, false, Some("in 2 days")),
        ("en", -2, RelativeUnit::Hour, true, false, Some("2h ago")),
        ("en", 0, RelativeUnit::Second, false, true, Some("now")),
        (
            "de",
            -2,
            RelativeUnit::Hour,
            false,
            false,
            Some("vor 2 Stunden"),
        ),
        ("de", -1, RelativeUnit::Day, false, true, Some("gestern")),
        (
            "ar-EG",
            -3,
            RelativeUnit::Month,
            false,
            false,
            Some("قبل ٣ أشهر"),
        ),
        ("ja", 5, RelativeUnit::Year, true, false, Some("5年後")),
        (
            "fa",
            -45,
            RelativeUnit::Second,
            false,
            false,
            Some("۴۵ ثانیه پیش"),
        ),
        (
            "he",
            -3,
            RelativeUnit::Minute,
            false,
            false,
            Some("לפני 3 דקות"),
        ),
        ("zh", 1, RelativeUnit::Month, false, false, Some("1个月后")),
    ];
    for &(locale, value, unit, narrow, auto, native) in cases {
        let node = format!(
            "new Intl.RelativeTimeFormat({locale:?}, {{numeric: '{}', style: '{}'}})\
             .format({value}, '{}')",
            if auto { "auto" } else { "always" },
            if narrow { "narrow" } else { "long" },
            match unit {
                RelativeUnit::Second => "second",
                RelativeUnit::Minute => "minute",
                RelativeUnit::Hour => "hour",
                RelativeUnit::Day => "day",
                RelativeUnit::Month => "month",
                RelativeUnit::Year => "year",
            }
        );
        check(
            format_relative_time(value, unit, locale, narrow, auto),
            native,
            &node,
        );
    }
}

#[test]
fn display_names() {
    let calendars: &[(&str, &str, Option<&str>)] = &[
        ("persian", "en", Some("Persian Calendar")),
        ("hebrew", "he", Some("לוח השנה העברי")),
        ("persian", "fa", Some("تقویم هجری شمسی")),
        (
            "islamic-umalqura",
            "ar-EG",
            Some("التقويم الهجري (أم القرى)"),
        ),
        ("japanese", "ja", Some("和暦")),
        ("chinese", "zh", Some("农历")),
        ("gregory", "de", Some("Gregorianischer Kalender")),
        ("buddhist", "en-GB", Some("Buddhist Calendar")),
    ];
    for &(calendar, locale, native) in calendars {
        let node =
            format!("new Intl.DisplayNames({locale:?}, {{type: 'calendar'}}).of({calendar:?})");
        check(calendar_display_name(calendar, locale), native, &node);
    }
    let weeks: &[(&str, Option<&str>)] = &[
        ("en", Some("week")),
        ("de", Some("Woche")),
        ("ja", Some("週")),
        ("fa", Some("هفته")),
        ("he", Some("שבוע")),
        ("zh", Some("周")),
        ("ar-EG", Some("الأسبوع")),
        ("en-GB", Some("week")),
    ];
    for &(locale, native) in weeks {
        let node = format!(
            "new Intl.DisplayNames({locale:?}, {{type: 'dateTimeField'}}).of('weekOfYear')"
        );
        check(week_field_name(locale), native, &node);
    }
}

#[test]
fn weekday_names_start_on_sunday() {
    let cases: &[(&str, Width, &str, Option<&str>)] = &[
        (
            "en",
            Width::Short,
            "short",
            Some("Sun|Mon|Tue|Wed|Thu|Fri|Sat"),
        ),
        ("de", Width::Narrow, "narrow", Some("S|M|D|M|D|F|S")),
        ("ja", Width::Short, "short", Some("日|月|火|水|木|金|土")),
        (
            "fa",
            Width::Long,
            "long",
            Some("یکشنبه|دوشنبه|سه\u{200c}شنبه|چهارشنبه|پنجشنبه|جمعه|شنبه"),
        ),
        (
            "ar-EG",
            Width::Short,
            "short",
            Some("الأحد|الاثنين|الثلاثاء|الأربعاء|الخميس|الجمعة|السبت"),
        ),
        ("he", Width::Narrow, "narrow", Some("א׳|ב׳|ג׳|ד׳|ה׳|ו׳|ש׳")),
        (
            "zh",
            Width::Long,
            "long",
            Some("星期日|星期一|星期二|星期三|星期四|星期五|星期六"),
        ),
    ];
    for &(locale, width, name, native) in cases {
        let node = format!(
            "(() => {{ const f = new Intl.DateTimeFormat({locale:?}, {{weekday: '{name}', \
             calendar: 'gregory', timeZone: 'UTC'}}); return Array.from({{length: 7}}, \
             (_, d) => f.format(Date.UTC(1970, 0, 4 + d))).join('|'); }})()"
        );
        check(
            weekday_names(locale, width).map(|names| names.join("|")),
            native,
            &node,
        );
    }
}

// In a browser a language Intl has no data for answers in the host's locale, which upstream
// declines so the caller's own fallback stands.
#[cfg(target_family = "wasm")]
#[test]
fn a_language_without_data_has_no_weekday_names() {
    assert_eq!(weekday_names("xx", Width::Short), None);
}

// Numbers, percentages, compact numbers, durations, plural categories and lists.

use crate::{
    DurationUnit, FractionDigits, ListFormat, ListStyle, ListType, NumberFormat, NumberOptions,
    NumberStyle, PluralCategory, PluralRules, UnitDisplay,
};

fn number(locale: &str, options: NumberOptions, value: f64) -> Option<String> {
    NumberFormat::new(locale, options).map(|format| format.format(value))
}

/// `new Intl.NumberFormat(locale, {options}).format(value)`, as JavaScript.
fn intl_number(locale: &str, options: &str, value: &str) -> String {
    format!("new Intl.NumberFormat('{locale}', {{{options}}}).format({value})")
}

/// The web half's every digit: `maximumFractionDigits: 20`.
const EVERY_DIGIT: &str = "maximumFractionDigits: 20";

#[test]
fn numbers_keep_every_digit_of_the_shortest_decimal() {
    let o = NumberOptions::default();
    for (locale, value, js, native) in [
        ("en", 1234.5, "1234.5", "1,234.5"),
        ("en", 1.0 / 3.0, "1/3", "0.3333333333333333"),
        ("en", 0.1 + 0.2, "0.1 + 0.2", "0.30000000000000004"),
        ("en", 1e21, "1e21", "1,000,000,000,000,000,000,000"),
        ("en", 1e-7, "1e-7", "0.0000001"),
        ("en", -1234.5, "-1234.5", "-1,234.5"),
        ("en", 0.0, "0", "0"),
        ("de-DE", 1234.5, "1234.5", "1.234,5"),
        ("de-CH", 1234.5, "1234.5", "1'234.5"),
        ("fr-FR", 1234.5, "1234.5", "1\u{202f}234,5"),
        ("es", 1234.5, "1234.5", "1234,5"),
        ("es", 12345.5, "12345.5", "12.345,5"),
        ("hi", 12345678.0, "12345678", "1,23,45,678"),
        (
            "ar-EG",
            1234.5,
            "1234.5",
            "\u{661}\u{66c}\u{662}\u{663}\u{664}\u{66b}\u{665}",
        ),
        ("ja", 1234.5, "1234.5", "1,234.5"),
    ] {
        check(
            number(locale, o, value),
            Some(native),
            &intl_number(locale, EVERY_DIGIT, js),
        );
    }
    check(
        number("en", o.grouping(false), 1234567.25),
        Some("1234567.25"),
        &intl_number(
            "en",
            "useGrouping: false, maximumFractionDigits: 20",
            "1234567.25",
        ),
    );
}

#[test]
fn exact_fraction_digits_round_half_to_even() {
    let exactly = |digits: u8, grouping: bool| {
        NumberOptions::default()
            .grouping(grouping)
            .fraction_digits(FractionDigits::Exactly(digits))
    };
    let js = |digits: u8, grouping: bool| {
        format!(
            "minimumFractionDigits: {digits}, maximumFractionDigits: {digits}, roundingMode: 'halfEven'{}",
            if grouping { "" } else { ", useGrouping: false" }
        )
    };
    for (digits, grouping, value, native) in [
        (0, true, 2.5, "2"),
        (0, true, -2.5, "-2"),
        (0, true, 3.5, "4"),
        (2, true, 0.125, "0.12"),
        (1, true, 1.5, "1.5"),
        (3, true, 1.5, "1.500"),
        (2, true, 12345.6789, "12,345.68"),
        (2, false, 12345.6789, "12345.68"),
    ] {
        check(
            number("en", exactly(digits, grouping), value),
            Some(native),
            &intl_number("en", &js(digits, grouping), &value.to_string()),
        );
    }
    check(
        number("de", exactly(1, false), 1536.04),
        Some("1536,0"),
        &intl_number("de", &js(1, false), "1536.04"),
    );
}

#[test]
fn up_to_fraction_digits_round_half_away_from_zero() {
    let up_to = |digits| NumberOptions::default().fraction_digits(FractionDigits::UpTo(digits));
    for (digits, value, native) in [
        (3, 1.0005, "1.001"),
        (3, 1234.56789, "1,234.568"),
        (3, 2.1, "2.1"),
        (0, 2.5, "3"),
        (0, -2.5, "-3"),
        (1, 0.05, "0.1"),
    ] {
        check(
            number("en", up_to(digits), value),
            Some(native),
            &intl_number(
                "en",
                &format!("maximumFractionDigits: {digits}"),
                &value.to_string(),
            ),
        );
    }
}

#[test]
fn percentages() {
    // Charts' `percent`: a ratio, one fraction digit at most.
    let charts = NumberOptions::default()
        .style(NumberStyle::Percent)
        .fraction_digits(FractionDigits::UpTo(1));
    let js = "style: 'percent', maximumFractionDigits: 1";
    for (locale, value, native) in [
        ("en", 0.45, "45%"),
        ("en", 1.2, "120%"),
        ("en", 0.005, "0.5%"),
        ("en", 0.0049, "0.5%"),
        ("en", 0.12345, "12.3%"),
        ("en", -0.25, "-25%"),
        ("tr-TR", 0.5, "%50"),
        // CLDR moved French to a narrow no-break space; ICU4X's data still has a
        // no-break space.
        ("fr-FR", 0.125, "12,5\u{a0}%"),
    ] {
        check(
            number(locale, charts, value),
            Some(native),
            &intl_number(locale, js, &value.to_string()),
        );
    }
    // rustryx-i18n's `percent`: a value in percent units, every digit, moved two places
    // exactly (the string is read as an exact decimal).
    let percent = NumberOptions::default().style(NumberStyle::Percent);
    let scaled = |locale: &str, value: f64| {
        NumberFormat::new(locale, percent).map(|format| format.format_scaled(value, -2))
    };
    let js = "style: 'percent', maximumFractionDigits: 20";
    for (locale, value, native) in [
        ("en", 45.0, "45%"),
        ("en", 45.5, "45.5%"),
        ("en", 1.1, "1.1%"),
        ("en", 7.000000000000001, "7.000000000000001%"),
        ("en", 0.0, "0%"),
        ("ar-SA", 45.0, "\u{664}\u{665}\u{66a}"),
        ("fr-FR", 45.0, "45\u{a0}%"),
    ] {
        check(
            scaled(locale, value),
            Some(native),
            &intl_number(locale, js, &format!("'{value}e-2'")),
        );
    }
}

#[test]
fn compact_numbers() {
    let compact = NumberOptions::default()
        .compact(true)
        .fraction_digits(FractionDigits::UpTo(1));
    let js = "notation: 'compact', maximumFractionDigits: 1";
    for (locale, value, native) in [
        ("en", 0.0, "0"),
        ("en", 999.0, "999"),
        ("en", 1200.0, "1.2K"),
        ("en", -1234.5, "-1.2K"),
        ("en", 1_500_000.0, "1.5M"),
        // Rounding carries 999.95K into the millions.
        ("en", 999_950.0, "1M"),
        ("en", 999.95, "1K"),
        ("en", 1e12, "1T"),
        ("ja", 12345.6789, "1.2\u{4e07}"),
        ("de", 1_500_000.0, "1,5\u{a0}Mio."),
    ] {
        check(
            number(locale, compact, value),
            Some(native),
            &intl_number(locale, js, &value.to_string()),
        );
    }
}

#[test]
fn durations() {
    let unit = |unit, display, padded: bool| {
        NumberOptions::default()
            .style(NumberStyle::Unit(unit, display))
            .grouping(false)
            .minimum_integer_digits(if padded { 2 } else { 1 })
    };
    let js = |unit: &str, display: &str, padded: bool| {
        format!(
            "style: 'unit', unit: '{unit}', unitDisplay: '{display}', useGrouping: false{}",
            if padded {
                ", minimumIntegerDigits: 2"
            } else {
                ""
            }
        )
    };
    use DurationUnit::{Hour, Minute, Second};
    use UnitDisplay::{Long, Narrow};
    for (locale, u, name, display, display_name, padded, value, native) in [
        ("en", Second, "second", Narrow, "narrow", false, 5.0, "5s"),
        ("en", Second, "second", Narrow, "narrow", true, 5.0, "05s"),
        ("en", Minute, "minute", Narrow, "narrow", true, 0.0, "00m"),
        ("en", Hour, "hour", Narrow, "narrow", false, 2.0, "2h"),
        ("ja", Minute, "minute", Narrow, "narrow", false, 1.0, "1m"),
        ("en", Hour, "hour", Long, "long", false, 1.0, "1 hour"),
        (
            "en",
            Second,
            "second",
            Long,
            "long",
            false,
            5.0,
            "5 seconds",
        ),
        (
            "de",
            Minute,
            "minute",
            Long,
            "long",
            false,
            2.0,
            "2 Minuten",
        ),
    ] {
        check(
            number(locale, unit(u, display, padded), value),
            Some(native),
            &intl_number(locale, &js(name, display_name, padded), &value.to_string()),
        );
    }
    // Upstream never groups a count ("1000h"); ICU4X's unit formatter groups it natively.
    check(
        number("en", unit(Hour, Narrow, false), 1000.0),
        Some("1,000h"),
        &intl_number("en", &js("hour", "narrow", false), "1000"),
    );
}

fn category(category: PluralCategory) -> String {
    match category {
        PluralCategory::Zero => "zero",
        PluralCategory::One => "one",
        PluralCategory::Two => "two",
        PluralCategory::Few => "few",
        PluralCategory::Many => "many",
        PluralCategory::Other => "other",
    }
    .to_string()
}

#[test]
fn plural_categories() {
    for (locale, ordinal, value, js, native) in [
        ("en", false, 1.0, "1", "one"),
        ("en", false, 1.5, "1.5", "other"),
        // Every digit counts, as the number is written: 1.0004 is not "one".
        ("en", false, 1.0004, "1.0004", "other"),
        ("en", false, 0.0, "0", "other"),
        ("ru-RU", false, 1.0, "1", "one"),
        ("ru-RU", false, 3.0, "3", "few"),
        ("ru-RU", false, 5.0, "5", "many"),
        ("ru-RU", false, 1.5, "1.5", "other"),
        ("ar-SA", false, 0.0, "0", "zero"),
        ("ar-SA", false, 2.0, "2", "two"),
        ("ar-SA", false, 3.0, "3", "few"),
        ("ar-SA", false, 11.0, "11", "many"),
        ("ar-SA", false, 100.0, "100", "other"),
        ("pl", false, 22.0, "22", "few"),
        ("en", true, 1.0, "1", "one"),
        ("en", true, 2.0, "2", "two"),
        ("en", true, 3.0, "3", "few"),
        ("en", true, 4.0, "4", "other"),
        ("en", true, 11.0, "11", "other"),
        ("en", true, 21.0, "21", "one"),
        ("en", true, 22.0, "22", "two"),
    ] {
        let rules = if ordinal {
            PluralRules::ordinal(locale)
        } else {
            PluralRules::cardinal(locale)
        };
        let kind = if ordinal { "ordinal" } else { "cardinal" };
        check(
            rules.map(|rules| category(rules.select(value))),
            Some(native),
            &format!(
                "new Intl.PluralRules('{locale}', {{type: '{kind}', maximumFractionDigits: 20}}).select({js})"
            ),
        );
    }
    let en = PluralRules::cardinal("en").unwrap();
    assert_eq!(en.select(f64::NAN), PluralCategory::Other);
    assert_eq!(en.select(f64::INFINITY), PluralCategory::Other);
}

#[test]
fn lists() {
    let abc = ["a", "b", "c"];
    for (locale, kind, kind_name, style, style_name, items, native) in [
        (
            "en",
            ListType::Conjunction,
            "conjunction",
            ListStyle::Long,
            "long",
            &abc[..],
            "a, b, and c",
        ),
        (
            "en",
            ListType::Conjunction,
            "conjunction",
            ListStyle::Short,
            "short",
            &abc[..],
            "a, b, & c",
        ),
        (
            "en",
            ListType::Conjunction,
            "conjunction",
            ListStyle::Narrow,
            "narrow",
            &abc[..],
            "a, b, c",
        ),
        (
            "en",
            ListType::Conjunction,
            "conjunction",
            ListStyle::Long,
            "long",
            &abc[..1],
            "a",
        ),
        (
            "en",
            ListType::Conjunction,
            "conjunction",
            ListStyle::Long,
            "long",
            &abc[..0],
            "",
        ),
        (
            "en",
            ListType::Disjunction,
            "disjunction",
            ListStyle::Long,
            "long",
            &abc[..],
            "a, b, or c",
        ),
        (
            "en",
            ListType::Unit,
            "unit",
            ListStyle::Narrow,
            "narrow",
            &["2h", "03m"][..],
            "2h 03m",
        ),
        (
            "en",
            ListType::Unit,
            "unit",
            ListStyle::Long,
            "long",
            &["1 hour", "5 seconds"][..],
            "1 hour, 5 seconds",
        ),
        (
            "de",
            ListType::Conjunction,
            "conjunction",
            ListStyle::Long,
            "long",
            &abc[..2],
            "a und b",
        ),
        (
            "zh",
            ListType::Conjunction,
            "conjunction",
            ListStyle::Narrow,
            "narrow",
            &abc[..],
            "a\u{3001}b\u{3001}c",
        ),
        (
            "ja",
            ListType::Unit,
            "unit",
            ListStyle::Narrow,
            "narrow",
            &["1m", "05s"][..],
            "1m05s",
        ),
    ] {
        let js_items: Vec<String> = items.iter().map(|item| format!("'{item}'")).collect();
        check(
            ListFormat::new(locale, kind, style).map(|list| list.format(items.iter().copied())),
            Some(native),
            &format!(
                "new Intl.ListFormat('{locale}', {{type: '{kind_name}', style: '{style_name}'}}).format([{}])",
                js_items.join(", ")
            ),
        );
    }
}

/// A tag nothing knows is CLDR's root natively and English in a browser: the same digits
/// and separators either way.
#[test]
fn a_locale_nothing_knows() {
    let o = NumberOptions::default();
    assert_eq!(number("invalid!!", o, 1234.5).as_deref(), Some("1,234.5"));
    assert!(PluralRules::cardinal("invalid!!").is_some());
    assert!(ListFormat::new("invalid!!", ListType::Conjunction, ListStyle::Narrow).is_some());
}

// The answers the two halves share, whatever their CLDR versions.
#[test]
fn the_halves_agree_on_numbers_where_the_data_does() {
    let o = NumberOptions::default();
    assert_eq!(number("en", o, 1234.5).as_deref(), Some("1,234.5"));
    assert_eq!(number("de", o, 1234.5).as_deref(), Some("1.234,5"));
    let charts = o
        .style(NumberStyle::Percent)
        .fraction_digits(FractionDigits::UpTo(1));
    assert_eq!(number("en", charts, 0.005).as_deref(), Some("0.5%"));
    let compact = o.compact(true).fraction_digits(FractionDigits::UpTo(1));
    assert_eq!(number("en", compact, 999_950.0).as_deref(), Some("1M"));
    let percent = NumberFormat::new("en", o.style(NumberStyle::Percent)).unwrap();
    assert_eq!(percent.format_scaled(1.1, -2), "1.1%");
    let ru = PluralRules::cardinal("ru").unwrap();
    assert_eq!(ru.select(3.0), PluralCategory::Few);
    let list = ListFormat::new("en", ListType::Conjunction, ListStyle::Long).unwrap();
    assert_eq!(list.format(["a", "b", "c"]), "a, b, and c");
}

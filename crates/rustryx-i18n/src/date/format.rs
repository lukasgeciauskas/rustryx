//! Dates written as `Intl.DateTimeFormat` writes them: upstream's `plainDateFormat`,
//! `plainDateFormatToParts`, the shared date formats, weekday names and the date-field
//! and calendar display names.
//!
//! Upstream passes `Intl` option bags; [`DateStyle`] names the same fields, and
//! rustryx-intl writes them: ICU4X's CLDR data natively, the page's own `Intl` in a
//! browser. What upstream mends above `Intl` is mended here, on both: a locale's digits
//! where a calendar's pattern has another numbering, a Hebrew month's number, and in a
//! browser upstream's `withTemporalDay`. A locale's `-u-ca-` keyword never chooses the
//! calendar (AST-111 FR2): every date is written in the calendar it is given.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use icu_decimal::DecimalFormatter;
use icu_decimal::input::Decimal;
use icu_decimal::options::{DecimalFormatterOptions, GroupingStrategy};
use rustryx_intl::IsoDate;
use unicode_segmentation::UnicodeSegmentation as _;
use writeable::Writeable;

pub use rustryx_intl::{DatePart, DateStyle, PartKind, Width};

use super::PlainDate;
use crate::CalendarSystem;

#[rustfmt::skip]
#[allow(clippy::all)]
mod generated {
    include!("../generated/cldr.rs");
}

/// The text of a list of parts.
pub fn join_parts(parts: &[DatePart]) -> String {
    parts.iter().map(|p| p.value.as_str()).collect()
}

/// ICU4X's numeric Hebrew month: digits and an optional `a` or `b`.
fn is_month_code_number(text: &str) -> bool {
    let digits = text
        .chars()
        .take_while(|c| crate::number::digit_value(*c).is_some())
        .count();
    let rest: String = text.chars().skip(digits).collect();
    digits > 0 && matches!(rest.as_str(), "" | "a" | "b")
}

thread_local! {
    static DECIMALS: RefCell<HashMap<String, Option<Rc<DecimalFormatter>>>> =
        RefCell::new(HashMap::new());
}

fn iso_date(pd: PlainDate) -> IsoDate {
    IsoDate::new(pd.year, pd.month, pd.day)
}

/// The parts of a date written in a calendar, upstream
/// `plainDateFormatToParts` with `calendar`: the calendar's own month and day.
/// Natively ICU4X does the arithmetic and the names, so they always agree; in a browser
/// the names are `Intl`'s, and upstream's `withTemporalDay` mends a label that
/// disagrees with the arithmetic.
pub fn format_date_to_parts(
    pd: PlainDate,
    style: DateStyle,
    locale: &str,
    calendar: CalendarSystem,
) -> Vec<DatePart> {
    match rustryx_intl::format_date_to_parts(iso_date(pd), style, locale, calendar.identifier()) {
        Some(parts) => {
            #[cfg(target_family = "wasm")]
            let (parts, _) = with_temporal_day(parts, pd, style, locale, calendar);
            with_decimal_fields(parts, pd, locale, calendar)
        }
        None => vec![DatePart::new(PartKind::Literal, pd.to_iso())],
    }
}

/// The fields that name a month and its year.
#[cfg(target_family = "wasm")]
fn is_month_part(kind: PartKind) -> bool {
    matches!(
        kind,
        PartKind::Era
            | PartKind::Year
            | PartKind::RelatedYear
            | PartKind::YearName
            | PartKind::Month
    )
}

/// Upstream `withTemporalDay`: in a browser a label's names are `Intl`'s and the
/// calendar arithmetic ICU4X's (upstream's `Temporal`), and the two can disagree on where
/// a month of the Chinese or Dangi calendar starts. The label then takes its month and
/// year from the middle of ICU4X's month and its day from ICU4X, so it names the month and
/// day the grid shows. Also whether anything was mended.
#[cfg(target_family = "wasm")]
fn with_temporal_day(
    parts: Vec<DatePart>,
    pd: PlainDate,
    style: DateStyle,
    locale: &str,
    calendar: CalendarSystem,
) -> (Vec<DatePart>, bool) {
    if calendar.is_gregorian_aligned() {
        return (parts, false);
    }
    let id = calendar.identifier();
    let day = super::calendar::calendar_day_of_month(calendar, pd);
    let middle = super::calendar::calendar_month_of(calendar, pd).label_day();
    let middle_parts =
        rustryx_intl::format_date_to_parts(iso_date(middle), style, locale, id).unwrap_or_default();
    let day_only = DateStyle {
        day: true,
        ..DateStyle::default()
    };
    let intl_day = rustryx_intl::format_date_to_parts(iso_date(pd), day_only, "en-u-nu-latn", id)
        .and_then(|parts| parts.into_iter().find(|p| p.kind == PartKind::Day))
        .and_then(|part| part.value.parse::<u8>().ok());
    let month_key = |parts: &[DatePart]| -> Vec<String> {
        parts
            .iter()
            .filter(|p| is_month_part(p.kind))
            .map(|p| p.value.clone())
            .collect()
    };
    if intl_day == Some(day) && month_key(&parts) == month_key(&middle_parts) {
        return (parts, false);
    }
    let mended = parts
        .into_iter()
        .map(|part| match part.kind {
            PartKind::Day => DatePart::new(PartKind::Day, format_day_number(day.into(), locale)),
            kind if is_month_part(kind) => {
                // The last part of a kind, as a `Map` built from the parts keeps it.
                let value = middle_parts
                    .iter()
                    .rev()
                    .find(|p| p.kind == kind)
                    .map_or(part.value, |p| p.value.clone());
                DatePart::new(kind, value)
            }
            _ => part,
        })
        .collect();
    (mended, true)
}

/// Day and year numbers in the locale's digits. CLDR gives some calendars'
/// patterns a traditional numbering (Hebrew letters for Hebrew dates, Han
/// numerals for Chinese days), which ICU4X applies; `Intl` writes the
/// locale's digits there, and so do the grids and the text typed entry reads
/// back (AST-111 FR6, FR13). Japanese first years (元年) stay, as in `Intl`.
/// A numeric Hebrew month is its position in the year, as `Intl` writes it
/// and typed entry reads it (FR9); ICU4X writes month codes (`06a`, `06b`).
fn with_decimal_fields(
    mut parts: Vec<DatePart>,
    pd: PlainDate,
    locale: &str,
    calendar: CalendarSystem,
) -> Vec<DatePart> {
    let has_digit = |text: &str| {
        text.chars()
            .any(|c| crate::number::digit_value(c).is_some())
    };
    for part in &mut parts {
        match part.kind {
            PartKind::Day if !has_digit(&part.value) => {
                let day = super::calendar::calendar_day_of_month(calendar, pd);
                part.value = format_day_number(day as i64, locale);
            }
            PartKind::Year if calendar != CalendarSystem::Japanese && !has_digit(&part.value) => {
                let (_, year) = super::calendar::calendar_era_year(calendar, pd);
                part.value = format_day_number(year as i64, locale);
            }
            // `Intl`'s `year: 'numeric'` writes the whole year; some ICU4X
            // patterns keep two digits (`03.12.00 Minguo` for Minguo 100).
            PartKind::Year
                if !matches!(calendar, CalendarSystem::Chinese | CalendarSystem::Dangi) =>
            {
                let digits: String = part
                    .value
                    .chars()
                    .filter_map(|c| {
                        crate::number::digit_value(c).and_then(|d| char::from_digit(d, 10))
                    })
                    .collect();
                let (_, year) = super::calendar::calendar_era_year(calendar, pd);
                let full = year.unsigned_abs().to_string();
                if !digits.is_empty() && digits.len() < full.len() && full.ends_with(&digits) {
                    part.value = format_day_number(year.abs() as i64, locale);
                }
            }
            PartKind::Month
                if calendar == CalendarSystem::Hebrew && is_month_code_number(&part.value) =>
            {
                let width = part
                    .value
                    .chars()
                    .take_while(|c| crate::number::digit_value(*c).is_some())
                    .count();
                let month = super::calendar::calendar_month_of(calendar, pd);
                let ordinal = super::calendar::calendar_year_month_of(calendar, &month).month;
                let digits = format_day_number(ordinal as i64, locale);
                let zero = format_day_number(0, locale);
                let pad = width.saturating_sub(digits.chars().count());
                part.value = zero.repeat(pad) + &digits;
            }
            _ => {}
        }
    }
    parts
}

/// A date written in a calendar, upstream `plainDateFormat`.
pub fn format_date(
    pd: PlainDate,
    style: DateStyle,
    locale: &str,
    calendar: CalendarSystem,
) -> String {
    join_parts(&format_date_to_parts(pd, style, locale, calendar))
}

/// A range of two dates, upstream `formatCalendarInstantRange` with
/// `{year: 'numeric', month: 'short', day: 'numeric'}` (`Intl.DateTimeFormat`'s
/// `formatRange`): the fields both dates share are written once, in the locale's range
/// form ("Mar 9 – 10, 2024", "Dec 30, 2024 – Jan 2, 2025"), and one day alone when both
/// fall on it. Natively ICU4X has no interval patterns, so the forms are Node's `Intl`
/// output, exported, and only Gregorian dates have them: another calendar writes the two
/// dates around a dash. In a browser every calendar takes `Intl`'s `formatRange`, and a
/// range whose end upstream's `withTemporalDay` mends writes each end in full around
/// `Intl`'s separator, as upstream does.
pub fn format_date_range(
    start: PlainDate,
    end: PlainDate,
    locale: &str,
    calendar: CalendarSystem,
) -> String {
    let id = calendar.identifier();
    #[cfg(target_family = "wasm")]
    {
        let style = DateStyle::MEDIUM;
        let mended = |pd: PlainDate| {
            rustryx_intl::format_date_to_parts(iso_date(pd), style, locale, id)
                .is_some_and(|parts| with_temporal_day(parts, pd, style, locale, calendar).1)
        };
        if !calendar.is_gregorian_aligned() && (mended(start) || mended(end)) {
            let raw = |pd: PlainDate| {
                rustryx_intl::format_date_to_parts(iso_date(pd), style, locale, id)
                    .map(|parts| join_parts(&parts))
                    .unwrap_or_default()
            };
            // `Intl` writes a range of different years as two full dates around its
            // separator, which gives the separator to put between the two full ends.
            let far = start.add_days(400);
            let both = rustryx_intl::format_date_range(iso_date(start), iso_date(far), locale, id)
                .unwrap_or_default();
            let (from, to) = (raw(start), raw(far));
            let separator = if both.len() >= from.len() + to.len()
                && both.starts_with(&from)
                && both.ends_with(&to)
            {
                both[from.len()..both.len() - to.len()].to_string()
            } else {
                " – ".to_string()
            };
            let (first, last) = (
                format_date(start, style, locale, calendar),
                format_date(end, style, locale, calendar),
            );
            return if first == last {
                first
            } else {
                format!("{first}{separator}{last}")
            };
        }
    }
    if let Some(range) = rustryx_intl::format_date_range(iso_date(start), iso_date(end), locale, id)
    {
        return range;
    }
    let (a, b) = (
        format_date(start, DateStyle::MEDIUM, locale, calendar),
        format_date(end, DateStyle::MEDIUM, locale, calendar),
    );
    if start == end {
        a
    } else {
        format!("{a} – {b}")
    }
}

/// A number in the locale's digits with no grouping, upstream
/// `plainDateFormatDayNumber`: `15` in English, `۱۵` in Persian.
pub fn format_day_number(value: i64, locale: &str) -> String {
    let decimal = DECIMALS.with(|cache| {
        cache
            .borrow_mut()
            .entry(locale.to_string())
            .or_insert_with(|| {
                let parsed = crate::locale::parse_locale(locale);
                DecimalFormatter::try_new(
                    (&parsed).into(),
                    DecimalFormatterOptions::from(GroupingStrategy::Never),
                )
                .ok()
                .map(Rc::new)
            })
            .clone()
    });
    match decimal {
        Some(f) => f
            .format(&Decimal::from(value))
            .write_to_string()
            .into_owned(),
        None => value.to_string(),
    }
}

/// The first user-perceived character of a string.
pub(crate) fn first_character(text: &str) -> &str {
    text.graphemes(true).next().unwrap_or("")
}

/// The number of user-perceived characters in a string.
pub(crate) fn character_count(text: &str) -> usize {
    text.graphemes(true).count()
}

fn language(tag: &str) -> String {
    crate::locale::parse_locale(tag).id.language.to_string()
}

/// The month and year as a label that stands alone, such as a calendar
/// heading (upstream `plainDateFormatStandaloneMonthYear`): it starts with a
/// capital where CLDR titlecases a stand-alone month name.
pub fn format_standalone_month_year(
    pd: PlainDate,
    locale: &str,
    calendar: CalendarSystem,
) -> String {
    let label = format_date(pd, DateStyle::MONTH_YEAR, locale, calendar);
    capitalize_standalone(label, locale)
}

pub(crate) fn capitalize_standalone(label: String, locale: &str) -> String {
    if generated::STANDALONE_MONTH_CAPITALS
        .binary_search(&language(locale).as_str())
        .is_err()
    {
        return label;
    }
    let first = first_character(&label);
    let upper = if matches!(language(locale).as_str(), "tr" | "az") && first == "i" {
        "İ".to_string()
    } else {
        first.to_uppercase()
    };
    format!("{upper}{}", &label[first.len()..])
}

/// The platform's stand-alone weekday names, Sunday first, upstream
/// `plainDateWeekdayNames`: abbreviated (`Width::Short`) or narrow. English's when
/// there are none for the locale's language.
pub fn weekday_names(locale: &str, width: Width) -> [String; 7] {
    rustryx_intl::weekday_names(locale, width)
        .unwrap_or_else(|| ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"].map(String::from))
}

fn chain_lookup<T: Copy>(table: &[(&str, T)], locale: &str) -> Option<T> {
    let find = |tag: &str| {
        table
            .binary_search_by(|(t, _)| t.cmp(&tag))
            .ok()
            .map(|i| table[i].1)
    };
    crate::locale_chain(locale).iter().find_map(|tag| find(tag))
}

/// The longest abbreviated weekday name a header row takes.
pub const MAX_ABBREVIATED_HEADER_LENGTH: usize = 4;

/// A locale's weekday header names, Sunday first (upstream
/// `getWeekdayHeaderNames`'s rows, Calendar DD1): the generated CLDR row for
/// its tag or language, else its platform's abbreviated names when all seven
/// fit in four characters, else its narrow names.
pub fn weekday_header_names(locale: &str) -> [String; 7] {
    if let Some(row) = chain_lookup(generated::WEEKDAY_HEADER_NAMES, locale) {
        return row.map(String::from);
    }
    let abbreviated = weekday_names(locale, Width::Short);
    if abbreviated
        .iter()
        .all(|n| character_count(n) <= MAX_ABBREVIATED_HEADER_LENGTH)
    {
        return abbreviated;
    }
    weekday_names(locale, Width::Narrow)
}

/// The locale's name for the week-of-year field ("week", "Woche", "週"),
/// upstream `plainDateWeekFieldName`; English's for a locale without one.
pub fn week_field_name(locale: &str) -> String {
    rustryx_intl::week_field_name(locale).unwrap_or_else(|| "week".to_string())
}

/// The calendar's name in the locale, such as "Persian Calendar", upstream
/// `calendarDisplayName` (AST-111 DEC-8). English's for a locale without
/// one, then the identifier.
pub fn calendar_display_name(calendar: CalendarSystem, locale: &str) -> String {
    let id = calendar.identifier();
    rustryx_intl::calendar_display_name(id, locale).unwrap_or_else(|| id.to_string())
}

/// The date-only members of Timestamp's `format` vocabulary that a date
/// field shows, upstream `SharedDateFormat`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SharedDateFormat {
    /// "Mar 21, 2026".
    Date,
    /// "March 21, 2026".
    #[default]
    DateLong,
    /// "Wed, Mar 21, 2026".
    DateWeekday,
    /// "2026-03-21", the ISO date in every calendar.
    SystemDate,
}

impl SharedDateFormat {
    /// The style a named format writes, `None` for `system_date`
    /// (`SHARED_DATE_FORMAT_OPTIONS`).
    pub fn style(self) -> Option<DateStyle> {
        match self {
            SharedDateFormat::Date => Some(DateStyle::MEDIUM),
            SharedDateFormat::DateLong => Some(DateStyle::LONG),
            SharedDateFormat::DateWeekday => Some(DateStyle::MEDIUM_WEEKDAY),
            SharedDateFormat::SystemDate => None,
        }
    }
}

/// A date in a shared format, upstream `formatSharedDate`: in `calendar`,
/// except `system_date`, which is the Gregorian ISO date.
pub fn format_shared_date(
    pd: PlainDate,
    format: SharedDateFormat,
    locale: &str,
    calendar: CalendarSystem,
) -> String {
    match format.style() {
        None => pd.to_iso(),
        Some(style) => format_date(pd, style, locale, calendar),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u8, day: u8) -> PlainDate {
        PlainDate::new(y, m, day).unwrap()
    }

    #[test]
    fn shared_formats_match_upstreams_examples() {
        let pd = d(2026, 3, 21);
        let f = |format| format_shared_date(pd, format, "en", CalendarSystem::Gregory);
        assert_eq!(f(SharedDateFormat::Date), "Mar 21, 2026");
        assert_eq!(f(SharedDateFormat::DateLong), "March 21, 2026");
        assert_eq!(f(SharedDateFormat::DateWeekday), "Sat, Mar 21, 2026");
        assert_eq!(f(SharedDateFormat::SystemDate), "2026-03-21");
        assert_eq!(
            format_shared_date(
                pd,
                SharedDateFormat::SystemDate,
                "en",
                CalendarSystem::Persian
            ),
            "2026-03-21"
        );
        assert_eq!(
            format_date(
                d(2026, 11, 2),
                DateStyle::NUMERIC,
                "en",
                CalendarSystem::Gregory
            ),
            "11/2/2026"
        );
    }

    #[test]
    fn a_locale_keyword_never_chooses_the_calendar() {
        let gregorian = format_date(
            d(2026, 6, 15),
            DateStyle::LONG,
            "th-TH-u-ca-buddhist",
            CalendarSystem::Gregory,
        );
        assert!(gregorian.contains("2026"), "{gregorian}");
        let buddhist = format_date(
            d(2026, 6, 15),
            DateStyle::LONG,
            "th-TH",
            CalendarSystem::Buddhist,
        );
        assert!(buddhist.contains("2569"), "{buddhist}");
    }

    #[test]
    fn parts_name_each_field() {
        let parts = format_date_to_parts(
            d(2026, 10, 30),
            DateStyle::LONG,
            "en",
            CalendarSystem::Persian,
        );
        let kinds: Vec<PartKind> = parts.iter().map(|p| p.kind).collect();
        assert_eq!(join_parts(&parts), "Aban 8, 1405 AP");
        assert!(kinds.contains(&PartKind::Era));
        assert_eq!(parts[0], DatePart::new(PartKind::Month, "Aban"));
    }

    #[test]
    fn standalone_labels_capitalize_where_cldr_does() {
        assert_eq!(
            format_standalone_month_year(d(2026, 6, 1), "fr", CalendarSystem::Gregory),
            "Juin 2026"
        );
        assert_eq!(
            format_standalone_month_year(d(2026, 6, 1), "de", CalendarSystem::Gregory),
            "Juni 2026"
        );
        assert_eq!(
            format_standalone_month_year(d(2026, 6, 1), "en", CalendarSystem::Iso8601),
            "June 2026"
        );
    }

    #[test]
    fn weekday_headers_follow_dd1() {
        assert_eq!(weekday_header_names("en-US")[0], "Sun");
        assert_eq!(weekday_header_names("pt-PT")[1], "seg.");
        assert_eq!(weekday_header_names("pl-PL")[1], "pon");
        // No shipped row: the platform's names.
        let sw = weekday_header_names("sw-KE");
        assert!(sw.iter().all(|n| character_count(n) <= 4), "{sw:?}");
    }

    #[test]
    fn display_names_come_from_cldr() {
        assert_eq!(
            calendar_display_name(CalendarSystem::Persian, "en"),
            "Persian Calendar"
        );
        assert_eq!(
            calendar_display_name(CalendarSystem::Persian, "xx"),
            "Persian Calendar"
        );
        assert_eq!(week_field_name("de-DE"), "Woche");
        assert_eq!(week_field_name("en"), "week");
        assert_eq!(format_day_number(15, "fa"), "۱۵");
        assert_eq!(format_day_number(1234, "en"), "1234");
    }

    /// Every calendar system a provider can choose.
    const CALENDARS: [CalendarSystem; 16] = [
        CalendarSystem::Gregory,
        CalendarSystem::Iso8601,
        CalendarSystem::Buddhist,
        CalendarSystem::Roc,
        CalendarSystem::Japanese,
        CalendarSystem::Persian,
        CalendarSystem::Indian,
        CalendarSystem::Hebrew,
        CalendarSystem::Chinese,
        CalendarSystem::Dangi,
        CalendarSystem::Coptic,
        CalendarSystem::Ethiopic,
        CalendarSystem::Ethioaa,
        CalendarSystem::IslamicCivil,
        CalendarSystem::IslamicTbla,
        CalendarSystem::IslamicUmalqura,
    ];

    fn every_style() -> Vec<DateStyle> {
        let mut styles = vec![
            DateStyle::NUMERIC,
            DateStyle::MEDIUM,
            DateStyle::LONG,
            DateStyle::MEDIUM_WEEKDAY,
            DateStyle::LONG_WEEKDAY,
            DateStyle::MONTH_YEAR,
            DateStyle::MONTH,
            DateStyle::MONTH_DAY,
            DateStyle::YEAR,
            DateStyle::WEEKDAY,
        ];
        for width in [Width::Numeric, Width::Narrow, Width::Short, Width::Long] {
            styles.push(DateStyle::month(width));
            styles.push(DateStyle::weekday(width));
        }
        for width in [Width::Narrow, Width::Short, Width::Long] {
            styles.push(DateStyle::LONG.with_era(width));
            styles.push(DateStyle::MONTH_YEAR.with_era(width));
            styles.push(DateStyle::YEAR.with_era(width));
        }
        styles
    }

    /// Every shipped locale writes every field every style asks for, in every
    /// calendar: ICU4X's data once lost a year to literal text (Portuguese's
    /// and German's Gregorian era patterns) and a decimal formatter with it.
    #[test]
    fn every_style_writes_its_fields_in_every_shipped_locale_and_calendar() {
        let mut locales: Vec<&str> = crate::catalog::shipped_locales().collect();
        locales.push("en");
        assert!(locales.len() >= 31, "the 30 shipped locales and English");
        // A current date, and one old enough for ICU4X to pick the era patterns.
        let dates = [d(2026, 5, 13), d(1, 3, 4)];
        let is_year = |k: PartKind| {
            matches!(
                k,
                PartKind::Year | PartKind::RelatedYear | PartKind::YearName
            )
        };
        for locale in &locales {
            for calendar in CALENDARS {
                for style in every_style() {
                    for date in dates {
                        let parts = format_date_to_parts(date, style, locale, calendar);
                        let text = join_parts(&parts);
                        let at = format!("{locale} {calendar:?} {style:?} {date:?}: {text:?}");
                        let has = |want: fn(PartKind) -> bool| parts.iter().any(|p| want(p.kind));
                        assert!(!text.is_empty(), "{at}");
                        assert!(!style.year || has(is_year), "no year in {at}");
                        assert!(
                            style.month.is_none() || has(|k| k == PartKind::Month),
                            "no month in {at}"
                        );
                        assert!(!style.day || has(|k| k == PartKind::Day), "no day in {at}");
                        assert!(
                            style.weekday.is_none() || has(|k| k == PartKind::Weekday),
                            "no weekday in {at}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn portuguese_month_titles_keep_their_year() {
        let may = d(2026, 5, 13);
        for locale in ["pt", "pt-BR", "pt-PT"] {
            assert_eq!(
                format_date(may, DateStyle::MONTH_YEAR, locale, CalendarSystem::Gregory),
                "maio de 2026",
                "{locale}"
            );
            assert_eq!(
                format_standalone_month_year(may, locale, CalendarSystem::Gregory),
                "maio de 2026",
                "{locale}"
            );
            // `Intl.DateTimeFormat('pt-BR', {month: 'long', year: 'numeric', era: 'short'})`.
            assert_eq!(
                format_date(
                    may,
                    DateStyle::MONTH_YEAR.with_era(Width::Short),
                    locale,
                    CalendarSystem::Gregory
                ),
                "maio de 2026 d.C.",
                "{locale}"
            );
        }
        let first = format_date(
            d(1, 5, 13),
            DateStyle::MONTH_YEAR,
            "pt-BR",
            CalendarSystem::Gregory,
        );
        assert!(
            first.starts_with("maio de 1") && !first.contains('Y'),
            "{first}"
        );
        let german = format_date(
            d(1, 5, 13),
            DateStyle::LONG_WEEKDAY,
            "de-DE",
            CalendarSystem::Gregory,
        );
        // `Intl` writes no era for an early year (`new Intl.DateTimeFormat('de-DE',
        // {weekday: 'long', year: 'numeric', month: 'long', day: 'numeric'})`).
        assert_eq!(german, "Sonntag, 13. Mai 1");
    }
}

#[cfg(test)]
mod intl_form_tests {
    use super::{DateStyle, PlainDate, format_date};
    use crate::CalendarSystem;

    fn read(locale: &str, style: DateStyle) -> String {
        let date = PlainDate::new(2024, 3, 9).expect("a date");
        format_date(date, style, locale, CalendarSystem::Gregory)
    }

    // Upstream writes dates with `Intl.DateTimeFormat`; ICU4X's own German medium date
    // is numeric.
    #[test]
    fn a_style_writes_as_intl_does() {
        assert_eq!(read("en", DateStyle::MEDIUM), "Mar 9, 2024");
        assert_eq!(read("de", DateStyle::MEDIUM), "9. März 2024");
        assert_eq!(read("ru", DateStyle::MONTH_YEAR), "март 2024\u{202f}г.");
        assert_eq!(read("ja", DateStyle::MEDIUM_WEEKDAY), "2024年3月9日(土)");
        assert_eq!(
            read("en", DateStyle::LONG_WEEKDAY),
            "Saturday, March 9, 2024"
        );
        // A region that changes the date keeps ICU4X's form for it, as `Intl` does.
        assert_eq!(read("en-GB", DateStyle::MEDIUM), "9 Mar 2024");
        assert_eq!(read("en-GB", DateStyle::NUMERIC), "09/03/2024");
        assert_eq!(read("de-AT", DateStyle::MEDIUM), "9. März 2024");
        assert_eq!(read("en-IE", DateStyle::MEDIUM), "9 Mar 2024");
        // A region's own names in its language's form.
        assert_eq!(
            format_date(
                PlainDate::new(2024, 1, 5).expect("a date"),
                DateStyle::SHORT_MONTH_YEAR,
                "de-AT",
                CalendarSystem::Gregory
            ),
            "Jän. 2024"
        );
        assert!(
            read("fa", DateStyle::NUMERIC).contains('۲'),
            "Persian digits"
        );
    }
}

#[cfg(test)]
mod range_tests {
    use super::{PlainDate, format_date_range};
    use crate::CalendarSystem;

    fn d(y: i32, m: u8, day: u8) -> PlainDate {
        PlainDate::new(y, m, day).expect("a date")
    }

    fn read(locale: &str, a: PlainDate, b: PlainDate) -> String {
        format_date_range(a, b, locale, CalendarSystem::Gregory).replace(char::is_whitespace, " ")
    }

    // Upstream formatFilterValue.test.ts "a date range reads each part as its calendar day".
    #[test]
    fn a_range_writes_the_fields_both_days_share_once() {
        assert_eq!(
            read("en", d(2024, 3, 9), d(2024, 3, 10)),
            "Mar 9 – 10, 2024"
        );
        assert_eq!(
            read("en", d(2024, 12, 30), d(2025, 1, 2)),
            "Dec 30, 2024 – Jan 2, 2025"
        );
        assert_eq!(read("en", d(2024, 3, 9), d(2024, 3, 9)), "Mar 9, 2024");
        assert_eq!(
            read("en", d(2024, 3, 9), d(2024, 4, 10)),
            "Mar 9 – Apr 10, 2024"
        );
        assert_eq!(
            read("de", d(2024, 3, 9), d(2024, 3, 10)),
            "9.–10. März 2024"
        );
    }
}

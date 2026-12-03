//! Dates natively, from ICU4X's CLDR data: the patterns and names behind `Intl`.
//!
//! ICU4X's semantic field sets write a [`DateStyle`]'s fields in the locale's pattern, in
//! the calendar given. Gregorian styles take the form Node's `Intl` writes for the locale
//! (exported to [`generated::DATE_FORMS`]) where ICU4X's own pattern differs, and ranges
//! the forms of `formatRange` ([`generated::DATE_RANGE_MEDIUM`]): ICU4X has no interval
//! patterns.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use icu_calendar::Gregorian;
use icu_datetime::fieldsets::enums::{CalendarPeriodFieldSet, DateFieldSet};
use icu_datetime::fieldsets::{self, Y, YM};
use icu_datetime::input::Date;
use icu_datetime::options::{Length, YearStyle};
use icu_datetime::pattern::{DateTimeNames, DateTimePattern, FixedCalendarDateTimeNames};
use icu_datetime::{DateTimeFormatter, DateTimeFormatterPreferences};
use icu_locale::Locale;
use icu_locale::extensions::unicode::{Value, key};
use writeable::{Part, PartsWrite, TryWriteable, Writeable};

use super::{chain_lookup, digit_value, generated, locale_chain, parse_locale};
use crate::{DatePart, DateStyle, IsoDate, PartKind, Width};

const GREGORY: &str = "gregory";

/// The ICU4X length a style is written in.
fn icu_length(style: &DateStyle) -> Length {
    let width = style.month.or(style.weekday).or(style.era);
    match width {
        Some(Width::Long) => Length::Long,
        Some(Width::Numeric | Width::Narrow)
            if style.month.is_some() || style.weekday.is_none() =>
        {
            Length::Short
        }
        _ => Length::Medium,
    }
}

/// A numeric date needs ICU4X's `Full` for the whole year ("11/2/2026");
/// elsewhere `Auto` picks the patterns `Intl` picks, and a year it still
/// shortens is written out in full (rustryx-i18n's `with_decimal_fields`).
fn icu_year_style(style: &DateStyle) -> YearStyle {
    if style.era.is_some() {
        YearStyle::WithEra
    } else if style.month == Some(Width::Numeric) {
        YearStyle::Full
    } else {
        YearStyle::Auto
    }
}

fn part_kind(part: Part) -> Option<PartKind> {
    use icu_datetime::parts;
    if part.category != parts::ERA.category {
        return None;
    }
    Some(match part {
        p if p == parts::ERA => PartKind::Era,
        p if p == parts::YEAR => PartKind::Year,
        p if p == parts::RELATED_YEAR => PartKind::RelatedYear,
        p if p == parts::YEAR_NAME => PartKind::YearName,
        p if p == parts::MONTH => PartKind::Month,
        p if p == parts::DAY => PartKind::Day,
        p if p == parts::WEEKDAY => PartKind::Weekday,
        p if p == parts::DAY_PERIOD => PartKind::DayPeriod,
        p if p == parts::HOUR => PartKind::Hour,
        p if p == parts::MINUTE => PartKind::Minute,
        p if p == parts::SECOND => PartKind::Second,
        p if p == parts::TIME_ZONE_NAME => PartKind::TimeZoneName,
        _ => return None,
    })
}

/// Collects formatted text with the outermost date-field spans.
#[derive(Default)]
struct PartsSink {
    out: String,
    spans: Vec<(usize, usize, PartKind)>,
    depth: usize,
}

impl fmt::Write for PartsSink {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.out.push_str(s);
        Ok(())
    }
}

impl PartsWrite for PartsSink {
    type SubPartsWrite = PartsSink;

    fn with_part(
        &mut self,
        part: Part,
        mut f: impl FnMut(&mut Self::SubPartsWrite) -> fmt::Result,
    ) -> fmt::Result {
        let start = self.out.len();
        let kind = part_kind(part).filter(|_| self.depth == 0);
        if kind.is_some() {
            self.depth += 1;
        }
        let result = f(self);
        if let Some(kind) = kind {
            self.depth -= 1;
            self.spans.push((start, self.out.len(), kind));
        }
        result
    }
}

/// Formatted text split into parts, with literals between the fields.
pub(crate) fn parts_of(writeable: &impl Writeable) -> Vec<DatePart> {
    let mut sink = PartsSink::default();
    if writeable.write_to_parts(&mut sink).is_err() {
        return Vec::new();
    }
    let mut spans = sink.spans;
    spans.sort_by_key(|s| s.0);
    let mut parts = Vec::new();
    let mut at = 0;
    for (start, end, kind) in spans {
        if start < at {
            continue;
        }
        if start > at {
            parts.push(DatePart::new(PartKind::Literal, &sink.out[at..start]));
        }
        parts.push(DatePart::new(kind, &sink.out[start..end]));
        at = end;
    }
    if at < sink.out.len() {
        parts.push(DatePart::new(PartKind::Literal, &sink.out[at..]));
    }
    parts
}

/// The calendar a formatter writes in: `iso8601` has no names of its own, so
/// its labels use `gregory`, which has the same months and days.
pub(super) fn label_calendar(calendar: &str) -> &str {
    if calendar == "iso8601" {
        GREGORY
    } else {
        calendar
    }
}

/// A locale tag parsed once, with its `-u-ca-` keyword replaced.
pub(super) fn locale_with_calendar(tag: &str, calendar: &str) -> Locale {
    let mut locale = parse_locale(tag);
    if let Ok(value) = Value::try_from_str(label_calendar(calendar)) {
        locale.extensions.unicode.keywords.set(key!("ca"), value);
    }
    locale
}

/// ICU4X's formatter, and what it needs to mend its data (see
/// [`repair_year_literal`]).
struct Formatter {
    kind: FormatterKind,
    prefs: DateTimeFormatterPreferences,
    /// A Gregorian style with a year, whose era patterns can lack the year.
    mend_year: bool,
}

enum FormatterKind {
    Date(DateTimeFormatter<DateFieldSet>),
    Period(DateTimeFormatter<CalendarPeriodFieldSet>),
    /// A Gregorian style in `Intl`'s form for the locale (see [`intl_form`]): the
    /// names it needs, loaded, and its pattern.
    Intl(
        Box<FixedCalendarDateTimeNames<Gregorian, DateFieldSet>>,
        DateTimePattern,
    ),
}

/// A formatter that always carries its decimal formatter. ICU4X loads one
/// only when the era variant of the pattern has a number in it, taking that
/// variant to hold every field; Portuguese's Gregorian month-and-year era
/// pattern has its year as literal text ("MMMM 'de Y' GGG"), so the standard
/// pattern ("MMMM 'de' y") had no digits to write its year with, which
/// panics in a debug build and cuts the label short in a release build.
macro_rules! with_decimals {
    ($prefs:expr, $set:expr) => {{
        let set = $set;
        DateTimeFormatter::try_new($prefs, set)
            .ok()
            .and_then(|formatter| {
                let mut names = DateTimeNames::from_formatter($prefs, formatter);
                let loaded = names.as_mut().include_decimal_formatter().is_ok();
                loaded
                    .then(|| names.try_into_formatter(set).ok())
                    .flatten()
                    .or_else(|| DateTimeFormatter::try_new($prefs, set).ok())
            })
    }};
}

impl Formatter {
    fn new(locale: &Locale, style: DateStyle, calendar: &str) -> Option<Self> {
        let prefs = DateTimeFormatterPreferences::from(locale);
        let length = icu_length(&style);
        let year_style = icu_year_style(&style);
        let (y, m, d, e) = (
            style.year,
            style.month.is_some(),
            style.day,
            style.weekday.is_some(),
        );
        macro_rules! date {
            ($variant:ident, $set:expr) => {
                with_decimals!(prefs, DateFieldSet::$variant($set)).map(FormatterKind::Date)
            };
        }
        macro_rules! period {
            ($variant:ident, $set:expr) => {
                with_decimals!(prefs, CalendarPeriodFieldSet::$variant($set))
                    .map(FormatterKind::Period)
            };
        }
        let kind = match (y, m, d, e) {
            (true, true, true, true) => date!(
                YMDE,
                fieldsets::YMDE::for_length(length).with_year_style(year_style)
            ),
            (true, true, true, false) => date!(
                YMD,
                fieldsets::YMD::for_length(length).with_year_style(year_style)
            ),
            (false, true, true, true) => date!(MDE, fieldsets::MDE::for_length(length)),
            (false, true, true, false) => date!(MD, fieldsets::MD::for_length(length)),
            (false, false, true, true) => date!(DE, fieldsets::DE::for_length(length)),
            (false, false, true, false) => date!(D, fieldsets::D::for_length(length)),
            (false, false, false, true) => date!(E, fieldsets::E::for_length(length)),
            (true, true, false, _) => {
                period!(YM, YM::for_length(length).with_year_style(year_style))
            }
            (true, false, _, _) => period!(Y, Y::for_length(length).with_year_style(year_style)),
            (false, true, false, _) => period!(M, fieldsets::M::for_length(length)),
            (false, false, false, false) => None,
        }?;
        Some(Self {
            kind,
            prefs,
            mend_year: y && label_calendar(calendar) == GREGORY,
        })
    }

    fn parts(&self, date: &Date<icu_calendar::Iso>) -> Vec<DatePart> {
        match &self.kind {
            FormatterKind::Intl(names, pattern) => {
                let formatted = names
                    .with_pattern_unchecked(pattern)
                    .format(&date.to_calendar(Gregorian));
                parts_of(&Lossy(&formatted))
            }
            FormatterKind::Date(f) => {
                let formatted = f.format(date);
                self.mended(&formatted.pattern(), date)
                    .unwrap_or_else(|| parts_of(&formatted))
            }
            FormatterKind::Period(f) => {
                let formatted = f.format(date);
                self.mended(&formatted.pattern(), date)
                    .unwrap_or_else(|| parts_of(&formatted))
            }
        }
    }

    /// The pattern ICU4X's own formatter writes `date` with.
    fn pattern(&self, date: &Date<icu_calendar::Iso>) -> Option<String> {
        match &self.kind {
            FormatterKind::Date(f) => Some(f.format(date).pattern().to_string()),
            FormatterKind::Period(f) => Some(f.format(date).pattern().to_string()),
            FormatterKind::Intl(_, pattern) => Some(pattern.to_string()),
        }
    }

    /// The date written with [`repair_year_literal`]'s pattern, when the one
    /// ICU4X picked lost its year.
    fn mended(
        &self,
        pattern: &DateTimePattern,
        date: &Date<icu_calendar::Iso>,
    ) -> Option<Vec<DatePart>> {
        if !self.mend_year {
            return None;
        }
        let pattern = repair_year_literal(pattern)?;
        let mut names =
            FixedCalendarDateTimeNames::<Gregorian, DateFieldSet>::try_new(self.prefs).ok()?;
        let formatter = names.include_for_pattern(&pattern).ok()?;
        let formatted = formatter.format(&date.to_calendar(Gregorian));
        Some(parts_of(&Lossy(&formatted)))
    }
}

/// A [`TryWriteable`] written as far as it goes.
struct Lossy<'a, T>(&'a T);

impl<T: TryWriteable> Writeable for Lossy<'_, T> {
    fn write_to_parts<S: PartsWrite + ?Sized>(&self, sink: &mut S) -> fmt::Result {
        self.0.try_write_to_parts(sink).map(|_| ())
    }
}

/// A pattern whose year field ICU4X's data turned into the quoted literal
/// `Y`, with the year back: Portuguese's Gregorian month-and-year era pattern
/// is `MMMM 'de Y' GGG` (Portuguese for Portugal has `MMMM 'de' y GGG`) and
/// German's long weekday-date era pattern is `d MMMM 'Y' GGG, EEEE`; written
/// as they are, they put a "Y" where the year goes ("maio de Y d.C."). None
/// for a pattern with a year field or without a stray `Y`.
fn repair_year_literal(pattern: &DateTimePattern) -> Option<DateTimePattern> {
    let text = pattern.to_string();
    // The pattern as (quoted, text) runs; '' is an apostrophe in either.
    let mut runs: Vec<(bool, String)> = Vec::new();
    let mut chars = text.chars().peekable();
    let mut quoted = false;
    let mut run = String::new();
    while let Some(c) = chars.next() {
        if c == '\'' {
            if chars.peek() == Some(&'\'') {
                chars.next();
                run.push('\'');
                continue;
            }
            runs.push((quoted, std::mem::take(&mut run)));
            quoted = !quoted;
            continue;
        }
        run.push(c);
    }
    runs.push((quoted, run));
    let has_year = runs
        .iter()
        .any(|(quoted, text)| !quoted && text.contains(['y', 'Y', 'u', 'U', 'r']));
    if has_year {
        return None;
    }
    let mut out = String::new();
    let mut mended = false;
    let quote = |out: &mut String, text: &str| {
        if !text.is_empty() {
            out.push('\'');
            out.push_str(&text.replace('\'', "''"));
            out.push('\'');
        }
    };
    for (quoted, text) in runs {
        if !quoted {
            out.push_str(&text);
            continue;
        }
        let chars: Vec<char> = text.chars().collect();
        let mut literal = String::new();
        for (i, c) in chars.iter().enumerate() {
            let standalone = *c == 'Y'
                && !chars
                    .get(i.wrapping_sub(1))
                    .is_some_and(|p| p.is_alphabetic())
                && !chars.get(i + 1).is_some_and(|n| n.is_alphabetic());
            if standalone {
                quote(&mut out, &literal);
                literal.clear();
                out.push('y');
                mended = true;
            } else {
                literal.push(*c);
            }
        }
        quote(&mut out, &literal);
    }
    if !mended {
        return None;
    }
    out.parse().ok()
}

type FormatterKey = (String, String, DateStyle);

thread_local! {
    static FORMATTERS: RefCell<HashMap<FormatterKey, Option<Rc<Formatter>>>> =
        RefCell::new(HashMap::new());
}

/// One formatter per locale, calendar and style, built on first use: a
/// calendar formats a month's 42 day labels with the same style every render
/// (upstream `dateTimeFormatFor`).
fn formatter(tag: &str, calendar: &str, style: DateStyle) -> Option<Rc<Formatter>> {
    let key = (tag.to_string(), label_calendar(calendar).to_string(), style);
    FORMATTERS.with(|cache| {
        cache
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| {
                let locale = locale_with_calendar(tag, calendar);
                if label_calendar(calendar) == GREGORY
                    && let Some((names, pattern)) = intl_form(tag, style)
                {
                    return Some(Rc::new(Formatter {
                        kind: FormatterKind::Intl(Box::new(names), pattern),
                        prefs: DateTimeFormatterPreferences::from(&locale),
                        mend_year: false,
                    }));
                }
                Formatter::new(&locale, style, calendar).map(Rc::new)
            })
            .clone()
    })
}

/// The key [`generated::DATE_FORMS`] files a style's `Intl` form under: `y` the year,
/// `m` and a width the month, `d` the day, `w` and a width the weekday, `e` and a
/// width the era.
fn form_key(style: DateStyle) -> String {
    let width = |width: Width| match width {
        Width::Numeric => 'n',
        Width::Narrow => 'r',
        Width::Short => 's',
        Width::Long => 'l',
    };
    let mut key = String::new();
    if style.year {
        key.push('y');
    }
    if let Some(month) = style.month {
        key.push('m');
        key.push(width(month));
    }
    if style.day {
        key.push('d');
    }
    if let Some(weekday) = style.weekday {
        key.push('w');
        key.push(width(weekday));
    }
    if let Some(era) = style.era {
        key.push('e');
        key.push(width(era));
    }
    key
}

/// Text with every digit a Latin one, to compare what ICU4X writes in the locale's
/// digits with `Intl`'s exported samples.
fn latin_digits(text: &str) -> String {
    text.chars()
        .map(|c| {
            digit_value(c)
                .and_then(|d| char::from_digit(d, 10))
                .unwrap_or(c)
        })
        .collect()
}

/// The symbol a field of `style` is written with when none of the candidates writes
/// `Intl`'s sample.
fn preferred_symbol(kind: &str, style: DateStyle) -> &'static str {
    let named = |width: Option<Width>, short: &'static str, long: &'static str, narrow| match width
    {
        Some(Width::Long) => long,
        Some(Width::Narrow) => narrow,
        _ => short,
    };
    match kind {
        "day" => "d",
        "year" => "y",
        "month" if style.month == Some(Width::Numeric) => "M",
        "month" => named(style.month, "MMM", "MMMM", "MMMMM"),
        "weekday" => named(style.weekday, "EEE", "EEEE", "EEEEE"),
        _ => named(style.era, "G", "GGGG", "GGGGG"),
    }
}

/// `Intl`'s form of a Gregorian style in `tag` (exported to [`generated::DATE_FORMS`])
/// as a CLDR pattern, with the names it needs loaded. ICU4X's own patterns differ from
/// `Intl`'s for some option bags (its German medium date is "09.03.2024" where `Intl`
/// writes "9. März 2024"), so each field takes the symbol whose text in the locale is
/// the form's sample: a format or stand-alone name of a width, a padded or plain number.
/// ICU4X then writes any date in the form with the locale's names and digits. None when
/// the locale or style has no exported form, and for a regional locale whose language's
/// form ICU4X writes with another pattern in it (Irish English takes ICU4X's day-first
/// dates, not the form exported for `en`); names may differ (Austrian German's "Jän."
/// in German's form).
fn intl_form(
    tag: &str,
    style: DateStyle,
) -> Option<(
    FixedCalendarDateTimeNames<Gregorian, DateFieldSet>,
    DateTimePattern,
)> {
    let table = generated::DATE_FORMS;
    let chain = locale_chain(tag);
    let (matched, forms) = chain.iter().find_map(|t| {
        let i = table.binary_search_by(|(k, _)| k.cmp(&t.as_str())).ok()?;
        Some((t.as_str(), table[i].1))
    })?;
    if chain.first().is_some_and(|full| full != matched) {
        let icu = |tag: &str| {
            let locale = locale_with_calendar(tag, GREGORY);
            let formatter = Formatter::new(&locale, style, GREGORY)?;
            let date = Date::try_new_iso(2024, 3, 9).ok()?;
            formatter.pattern(&date)
        };
        if icu(tag) != icu(matched) {
            return None;
        }
    }
    let key = form_key(style);
    let (_, parts) = forms.iter().find(|(k, _)| *k == key)?;
    let prefs = DateTimeFormatterPreferences::from(&parse_locale(tag));
    let sample = Date::try_new_gregorian(2024, 3, 9).ok()?;
    let write = |symbol: &str| -> Option<String> {
        let pattern: DateTimePattern = symbol.parse().ok()?;
        let mut names =
            FixedCalendarDateTimeNames::<Gregorian, DateFieldSet>::try_new(prefs).ok()?;
        let formatter = names.include_for_pattern(&pattern).ok()?;
        let formatted = formatter.format(&sample);
        Some(latin_digits(&Lossy(&formatted).write_to_string()))
    };
    let numeric = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_digit());
    let mut text = String::new();
    for (kind, value) in parts.iter() {
        if *kind == "literal" {
            if !value.is_empty() {
                text.push('\'');
                text.push_str(&value.replace('\'', "''"));
                text.push('\'');
            }
            continue;
        }
        let candidates: &[&'static str] = match *kind {
            "day" => &["d", "dd"],
            "year" => &["y", "yy"],
            "month" if numeric(value) => &["M", "MM"],
            "month" => &["MMM", "MMMM", "MMMMM", "LLL", "LLLL", "LLLLL"],
            "weekday" => &[
                "EEE", "EEEE", "EEEEE", "EEEEEE", "ccc", "cccc", "ccccc", "cccccc",
            ],
            "era" => &["G", "GGGG", "GGGGG"],
            _ => return None,
        };
        let symbol = candidates
            .iter()
            .copied()
            .find(|symbol| write(symbol).as_deref() == Some(*value))
            .unwrap_or_else(|| preferred_symbol(kind, style));
        text.push_str(symbol);
    }
    let pattern: DateTimePattern = text.parse().ok()?;
    let mut names = FixedCalendarDateTimeNames::<Gregorian, DateFieldSet>::try_new(prefs).ok()?;
    names.include_for_pattern(&pattern).ok()?;
    Some((names, pattern))
}

fn iso(date: IsoDate) -> Option<Date<icu_calendar::Iso>> {
    Date::try_new_iso(date.year, date.month, date.day).ok()
}

/// [`crate::format_date_to_parts`]: the calendar's own month and day, as ICU4X's
/// arithmetic counts them (upstream's `withTemporalDay` mends `Intl` and `Temporal`
/// disagreeing, which cannot happen here).
pub(crate) fn date_to_parts(
    date: IsoDate,
    style: DateStyle,
    locale: &str,
    calendar: &str,
) -> Option<Vec<DatePart>> {
    let formatter = formatter(locale, calendar, style);
    let date = iso(date);
    Some(formatter?.parts(&date?))
}

/// [`crate::format_date_range`]: each run of fields from one end of the locale's
/// exported range form becomes a CLDR pattern ICU4X writes with the locale's names and
/// digits.
pub(crate) fn date_range(
    start: IsoDate,
    end: IsoDate,
    locale: &str,
    calendar: &str,
) -> Option<String> {
    let forms = chain_lookup(generated::DATE_RANGE_MEDIUM, locale)?;
    if calendar != GREGORY {
        return None;
    }
    let numeric = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_digit());
    let form = if start == end {
        forms[0]
    } else if start.year != end.year {
        forms[3]
    } else if start.month != end.month {
        forms[2]
    } else {
        forms[1]
    };
    // Each field's form, from the samples of the form being written: a name, or a number
    // padded where a sample under 10 shows two digits (the range and single forms can
    // differ, as Czech's do).
    let symbol = |kind: &str| -> Option<&'static str> {
        let texts: Vec<&str> = form
            .iter()
            .filter(|(k, _, _)| *k == kind)
            .map(|(_, _, text)| *text)
            .collect();
        let named = texts.iter().any(|t| !numeric(t));
        let padded = texts
            .iter()
            .filter(|t| numeric(t) && t.parse::<u32>().is_ok_and(|n| n < 10))
            .any(|t| t.len() >= 2);
        let short = texts.iter().all(|t| numeric(t) && t.len() == 2);
        Some(match kind {
            "day" if padded => "dd",
            "day" => "d",
            "month" if named => "MMM",
            "month" if padded => "MM",
            "month" => "M",
            "year" if short => "yy",
            "year" => "y",
            "era" => "G",
            "weekday" => "EEE",
            "relatedYear" => "r",
            "yearName" => "U",
            _ => return None,
        })
    };
    let mut out = String::new();
    let mut run = String::new();
    let mut run_date: Option<IsoDate> = None;
    let flush = |run: &mut String, date: Option<IsoDate>, out: &mut String| {
        if !run.is_empty() {
            let date = date.unwrap_or(start);
            out.push_str(&format_pattern(run, date, locale).unwrap_or_default());
            run.clear();
        }
    };
    for (kind, source, text) in form {
        if *kind == "literal" {
            run.push('\'');
            run.push_str(&text.replace('\'', "''"));
            run.push('\'');
            continue;
        }
        let Some(symbol) = symbol(kind) else {
            continue;
        };
        // A shared field takes the end the fields before it came from, as `Intl` writes
        // it (Persian's and Swahili's month after the end's day is the end's month).
        let date = match *source {
            "1" => start,
            "2" => end,
            _ => run_date.unwrap_or(start),
        };
        if run_date.is_some_and(|d| d != date) {
            flush(&mut run, run_date, &mut out);
        }
        run_date = Some(date);
        run.push_str(symbol);
    }
    flush(&mut run, run_date, &mut out);
    Some(out)
}

/// A Gregorian date written with a CLDR pattern, in the locale's names and digits.
fn format_pattern(pattern: &str, pd: IsoDate, locale: &str) -> Option<String> {
    let pattern: DateTimePattern = pattern.parse().ok()?;
    let prefs = DateTimeFormatterPreferences::from(&parse_locale(locale));
    let mut names = FixedCalendarDateTimeNames::<Gregorian, DateFieldSet>::try_new(prefs).ok()?;
    let formatter = names.include_for_pattern(&pattern).ok()?;
    let date = Date::try_new_gregorian(pd.year, pd.month, pd.day).ok()?;
    let formatted = formatter.format(&date);
    Some(Lossy(&formatted).write_to_string().into_owned())
}

fn weekday_names_for_pattern(locale: &str, pattern: &str) -> Option<[String; 7]> {
    let parsed = parse_locale(locale);
    let mut names =
        FixedCalendarDateTimeNames::<Gregorian, DateFieldSet>::try_new((&parsed).into()).ok()?;
    let pattern: DateTimePattern = pattern.parse().ok()?;
    let formatter = names.include_for_pattern(&pattern).ok()?;
    let mut out: [String; 7] = Default::default();
    for (day, slot) in out.iter_mut().enumerate() {
        // January 4, 1970 was a Sunday.
        let date = Date::try_new_gregorian(1970, 1, 4 + day as u8).ok()?;
        *slot = formatter
            .format(&date)
            .try_write_to_string()
            .ok()?
            .into_owned();
    }
    Some(out)
}

/// [`crate::weekday_names`]: the stand-alone names (`ccc`), which `{weekday}` alone
/// writes.
pub(crate) fn weekday_names(locale: &str, width: Width) -> Option<[String; 7]> {
    let pattern = match width {
        Width::Narrow => "ccccc",
        Width::Long => "cccc",
        _ => "ccc",
    };
    weekday_names_for_pattern(locale, pattern)
}

/// [`crate::week_field_name`]: Node's `Intl.DisplayNames` answer, exported.
pub(crate) fn week_field_name(locale: &str) -> Option<String> {
    chain_lookup(generated::WEEK_OF_YEAR, locale).map(str::to_string)
}

/// [`crate::calendar_display_name`]: Node's `Intl.DisplayNames` answers, exported;
/// English's for a locale without one.
pub(crate) fn calendar_name(calendar: &str, locale: &str) -> Option<String> {
    let find = |names: &[(&str, &'static str)]| {
        names
            .binary_search_by(|(c, _)| c.cmp(&calendar))
            .ok()
            .map(|i| names[i].1)
    };
    chain_lookup(generated::CALENDAR_NAMES, locale)
        .and_then(find)
        .or_else(|| chain_lookup(generated::CALENDAR_NAMES, "en").and_then(find))
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(locale: &str, style: DateStyle) -> String {
        let parts =
            date_to_parts(IsoDate::new(2024, 3, 9), style, locale, GREGORY).expect("a formatter");
        parts.iter().map(|p| p.value.as_str()).collect()
    }

    #[test]
    fn repairs_only_a_year_turned_into_literal_text() {
        let pattern = |text: &str| text.parse::<DateTimePattern>().unwrap();
        let mended = repair_year_literal(&pattern("MMMM 'de Y' GGG")).unwrap();
        assert_eq!(mended.to_string(), pattern("MMMM 'de' y GGG").to_string());
        let mended = repair_year_literal(&pattern("d MMMM 'Y' GGG, EEEE")).unwrap();
        assert_eq!(
            mended.to_string(),
            pattern("d MMMM y GGG, EEEE").to_string()
        );
        assert!(
            repair_year_literal(&pattern("MMMM 'de' y")).is_none(),
            "a year field"
        );
        assert!(
            repair_year_literal(&pattern("MMMM 'Yes'")).is_none(),
            "a word with Y"
        );
        assert!(repair_year_literal(&pattern("EEEE")).is_none());
    }

    // The narrow and short era forms.
    const SHORT_ERAS: &[&str] = &[
        "ymlder", "ymler", "yer", "ymnder", "ymldes", "ymles", "yes", "ymndes",
    ];
    // Every era form.
    const ERAS: &[&str] = &[
        "ymlder", "ymler", "yer", "ymnder", "ymldes", "ymles", "yes", "ymndes", "ymldel", "ymlel",
        "yel", "ymndel",
    ];

    // Names CLDR 49 (ICU4X 2.4's data) changed from CLDR 48 (Node 24's ICU 78, which
    // exported the forms): Azerbaijani's era and capitalized weekdays, Bengali's and
    // Burmese's era, Pashto's and Urdu's narrow names. The forms match; the names are
    // the newer data's, as a browser on a newer ICU writes them.
    const NEWER_NAMES: &[(&str, &[&str])] = &[
        ("az", ERAS),
        ("az", &["ymldwl", "wl"]),
        ("bn", SHORT_ERAS),
        ("my", SHORT_ERAS),
        ("ps", &["wr"]),
        ("ur", &["mr", "wr"]),
    ];

    fn newer_names(tag: &str, key: &str) -> bool {
        NEWER_NAMES
            .iter()
            .any(|(t, keys)| *t == tag && keys.contains(&key))
    }

    // Every exported form, in every locale, writes `Intl`'s sample (in the locale's own
    // digits, which the export wrote as Latin ones).
    #[test]
    fn every_locale_writes_every_form_as_intl_does() {
        let styles = [
            DateStyle::NUMERIC,
            DateStyle::MEDIUM,
            DateStyle::LONG,
            DateStyle::MEDIUM_WEEKDAY,
            DateStyle::LONG_WEEKDAY,
            DateStyle::MONTH_YEAR,
            DateStyle::SHORT_MONTH_YEAR,
            DateStyle::MONTH_DAY,
            DateStyle::YEAR,
            DateStyle::month(Width::Numeric),
            DateStyle::month(Width::Narrow),
            DateStyle::month(Width::Short),
            DateStyle::month(Width::Long),
            DateStyle::weekday(Width::Narrow),
            DateStyle::weekday(Width::Short),
            DateStyle::weekday(Width::Long),
        ];
        let eras = [Width::Narrow, Width::Short, Width::Long];
        let styles = styles.into_iter().chain(eras.into_iter().flat_map(|width| {
            [
                DateStyle::LONG.with_era(width),
                DateStyle::MONTH_YEAR.with_era(width),
                DateStyle::YEAR.with_era(width),
                DateStyle::NUMERIC.with_era(width),
            ]
        }));
        let styles: Vec<DateStyle> = styles.collect();
        let mut wrong = Vec::new();
        let mut checked = 0;
        for (tag, forms) in generated::DATE_FORMS {
            for style in &styles {
                let key = form_key(*style);
                let (_, parts) = forms
                    .iter()
                    .find(|(k, _)| *k == key)
                    .unwrap_or_else(|| panic!("{tag} has no {key} form"));
                let intl: String = parts.iter().map(|(_, text)| *text).collect();
                let ours = latin_digits(&read(tag, *style));
                checked += 1;
                if ours != intl && !newer_names(tag, &key) {
                    wrong.push(format!("{tag} {key}: {ours:?}, Intl {intl:?}"));
                }
            }
        }
        assert!(checked > 2000, "{checked}");
        assert!(
            wrong.is_empty(),
            "{} of {checked}:\n{}",
            wrong.len(),
            wrong.join("\n")
        );
    }

    fn d(y: i32, m: u8, day: u8) -> IsoDate {
        IsoDate::new(y, m, day)
    }

    fn range(locale: &str, a: IsoDate, b: IsoDate) -> String {
        date_range(a, b, locale, GREGORY)
            .unwrap_or_default()
            .replace(char::is_whitespace, " ")
    }

    // Every exported locale writes a range.
    #[test]
    fn every_locale_writes_a_range() {
        for (tag, _) in generated::DATE_RANGE_MEDIUM {
            let text = range(tag, d(2024, 3, 9), d(2024, 3, 10));
            assert!(!text.is_empty(), "{tag}");
        }
        // ICU4X has no interval patterns: other calendars have no forms here.
        assert_eq!(
            date_range(d(2024, 3, 9), d(2024, 3, 10), "en", "persian"),
            None
        );
    }

    #[test]
    #[ignore = "writes every locale's ranges for a comparison with Intl"]
    fn dump_ranges() {
        let mut out = String::new();
        for (tag, _) in generated::DATE_RANGE_MEDIUM {
            for (a, b) in [
                (d(2024, 3, 9), d(2024, 3, 10)),
                (d(2024, 3, 9), d(2024, 4, 10)),
                (d(2024, 12, 30), d(2025, 1, 2)),
                (d(2024, 3, 9), d(2024, 3, 9)),
            ] {
                out.push_str(&format!("{tag}\t{}\n", range(tag, a, b)));
            }
        }
        std::fs::write(std::env::var("RANGE_DUMP").unwrap(), out).unwrap();
    }
}

//! Dates written as `Intl.DateTimeFormat` writes them, from ICU4X's CLDR data:
//! upstream's `plainDateFormat`, `plainDateFormatToParts`, the shared date
//! formats, weekday names and the date-field and calendar display names.
//!
//! Upstream passes `Intl` option bags; [`DateStyle`] names the same fields,
//! and ICU4X's semantic field sets write them in the locale's pattern. A
//! locale's `-u-ca-` keyword never chooses the calendar (AST-111 FR2): every
//! formatter is built for the calendar it is given.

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
use icu_decimal::DecimalFormatter;
use icu_decimal::input::Decimal;
use icu_decimal::options::{DecimalFormatterOptions, GroupingStrategy};
use icu_locale::Locale;
use icu_locale::extensions::unicode::{Value, key};
use unicode_segmentation::UnicodeSegmentation as _;
use writeable::{Part, PartsWrite, TryWriteable, Writeable};

use super::PlainDate;
use crate::CalendarSystem;

#[rustfmt::skip]
#[allow(clippy::all)]
mod generated {
    include!("../generated/cldr.rs");
}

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

    fn length(&self) -> Length {
        let width = self.month.or(self.weekday).or(self.era);
        match width {
            Some(Width::Long) => Length::Long,
            Some(Width::Numeric | Width::Narrow)
                if self.month.is_some() || self.weekday.is_none() =>
            {
                Length::Short
            }
            _ => Length::Medium,
        }
    }

    /// A numeric date needs ICU4X's `Full` for the whole year ("11/2/2026");
    /// elsewhere `Auto` picks the patterns `Intl` picks, and a year it still
    /// shortens is written out in full (`with_decimal_fields`).
    fn year_style(&self) -> YearStyle {
        if self.era.is_some() {
            YearStyle::WithEra
        } else if self.month == Some(Width::Numeric) {
            YearStyle::Full
        } else {
            YearStyle::Auto
        }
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
    fn new(kind: PartKind, value: impl Into<String>) -> Self {
        Self {
            kind,
            value: value.into(),
        }
    }
}

/// The text of a list of parts.
pub fn join_parts(parts: &[DatePart]) -> String {
    parts.iter().map(|p| p.value.as_str()).collect()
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

/// ICU4X's numeric Hebrew month: digits and an optional `a` or `b`.
fn is_month_code_number(text: &str) -> bool {
    let digits = text
        .chars()
        .take_while(|c| crate::number::digit_value(*c).is_some())
        .count();
    let rest: String = text.chars().skip(digits).collect();
    digits > 0 && matches!(rest.as_str(), "" | "a" | "b")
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
pub(crate) fn label_calendar(calendar: CalendarSystem) -> CalendarSystem {
    if calendar == CalendarSystem::Iso8601 {
        CalendarSystem::Gregory
    } else {
        calendar
    }
}

/// A locale tag parsed once, with its `-u-ca-` keyword replaced.
pub(crate) fn locale_with_calendar(tag: &str, calendar: CalendarSystem) -> Locale {
    let mut locale = crate::locale::parse_locale(tag);
    if let Ok(value) = Value::try_from_str(label_calendar(calendar).identifier()) {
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
    fn new(locale: &Locale, style: DateStyle, calendar: CalendarSystem) -> Option<Self> {
        let prefs = DateTimeFormatterPreferences::from(locale);
        let length = style.length();
        let year_style = style.year_style();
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
            mend_year: y && label_calendar(calendar) == CalendarSystem::Gregory,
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

type FormatterKey = (String, CalendarSystem, DateStyle);

thread_local! {
    static FORMATTERS: RefCell<HashMap<FormatterKey, Option<Rc<Formatter>>>> =
        RefCell::new(HashMap::new());
    static DECIMALS: RefCell<HashMap<String, Option<Rc<DecimalFormatter>>>> =
        RefCell::new(HashMap::new());
}

/// One formatter per locale, calendar and style, built on first use: a
/// calendar formats a month's 42 day labels with the same style every render
/// (upstream `dateTimeFormatFor`).
fn formatter(tag: &str, calendar: CalendarSystem, style: DateStyle) -> Option<Rc<Formatter>> {
    let key = (tag.to_string(), label_calendar(calendar), style);
    FORMATTERS.with(|cache| {
        cache
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| {
                let locale = locale_with_calendar(tag, calendar);
                if label_calendar(calendar) == CalendarSystem::Gregory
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
            crate::number::digit_value(c)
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
    let chain = crate::locale_chain(tag);
    let (matched, forms) = chain.iter().find_map(|t| {
        let i = table.binary_search_by(|(k, _)| k.cmp(&t.as_str())).ok()?;
        Some((t.as_str(), table[i].1))
    })?;
    if chain.first().is_some_and(|full| full != matched) {
        let icu = |tag: &str| {
            let locale = locale_with_calendar(tag, CalendarSystem::Gregory);
            let formatter = Formatter::new(&locale, style, CalendarSystem::Gregory)?;
            let date = Date::try_new_iso(2024, 3, 9).ok()?;
            formatter.pattern(&date)
        };
        if icu(tag) != icu(matched) {
            return None;
        }
    }
    let key = form_key(style);
    let (_, parts) = forms.iter().find(|(k, _)| *k == key)?;
    let prefs = DateTimeFormatterPreferences::from(&crate::locale::parse_locale(tag));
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

fn iso(pd: PlainDate) -> Option<Date<icu_calendar::Iso>> {
    Date::try_new_iso(pd.year, pd.month, pd.day).ok()
}

/// The parts of a date written in a calendar, upstream
/// `plainDateFormatToParts` with `calendar`. The calendar's own month and day:
/// ICU4X does the arithmetic and the names, so they always agree (upstream's
/// `withTemporalDay` mends Intl and Temporal disagreeing).
pub fn format_date_to_parts(
    pd: PlainDate,
    style: DateStyle,
    locale: &str,
    calendar: CalendarSystem,
) -> Vec<DatePart> {
    match (formatter(locale, calendar, style), iso(pd)) {
        (Some(f), Some(date)) => with_decimal_fields(f.parts(&date), pd, locale, calendar),
        _ => vec![DatePart::new(PartKind::Literal, pd.to_iso())],
    }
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
/// fall on it. ICU4X has no interval patterns, so the forms come from Node's `Intl` at
/// export time (`spec/cldr.json`): each run of fields from one end becomes a CLDR
/// pattern ICU4X writes with the locale's names and digits. Another calendar writes the
/// two dates around a dash.
pub fn format_date_range(
    start: PlainDate,
    end: PlainDate,
    locale: &str,
    calendar: CalendarSystem,
) -> String {
    let forms = chain_lookup(generated::DATE_RANGE_MEDIUM, locale);
    let (Some(forms), CalendarSystem::Gregory) = (forms, calendar) else {
        let (a, b) = (
            format_date(start, DateStyle::MEDIUM, locale, calendar),
            format_date(end, DateStyle::MEDIUM, locale, calendar),
        );
        return if start == end {
            a
        } else {
            format!("{a} – {b}")
        };
    };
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
    let mut run_date: Option<PlainDate> = None;
    let flush = |run: &mut String, date: Option<PlainDate>, out: &mut String| {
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
    out
}

/// A Gregorian date written with a CLDR pattern, in the locale's names and digits.
fn format_pattern(pattern: &str, pd: PlainDate, locale: &str) -> Option<String> {
    let pattern: DateTimePattern = pattern.parse().ok()?;
    let prefs = DateTimeFormatterPreferences::from(&crate::locale::parse_locale(locale));
    let mut names = FixedCalendarDateTimeNames::<Gregorian, DateFieldSet>::try_new(prefs).ok()?;
    let formatter = names.include_for_pattern(&pattern).ok()?;
    let date = Date::try_new_gregorian(pd.year, pd.month, pd.day).ok()?;
    let formatted = formatter.format(&date);
    Some(Lossy(&formatted).write_to_string().into_owned())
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

fn weekday_names_for_pattern(locale: &str, pattern: &str) -> Option<[String; 7]> {
    let parsed = crate::locale::parse_locale(locale);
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

/// The platform's stand-alone weekday names, Sunday first, upstream
/// `plainDateWeekdayNames`: abbreviated (`Width::Short`) or narrow.
pub fn weekday_names(locale: &str, width: Width) -> [String; 7] {
    let pattern = match width {
        Width::Narrow => "ccccc",
        Width::Long => "cccc",
        _ => "ccc",
    };
    weekday_names_for_pattern(locale, pattern)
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
    chain_lookup(generated::WEEK_OF_YEAR, locale)
        .unwrap_or("week")
        .to_string()
}

/// The calendar's name in the locale, such as "Persian Calendar", upstream
/// `calendarDisplayName` (AST-111 DEC-8). English's for a locale without
/// one, then the identifier.
pub fn calendar_display_name(calendar: CalendarSystem, locale: &str) -> String {
    let id = calendar.identifier();
    let find = |names: &[(&str, &'static str)]| {
        names
            .binary_search_by(|(c, _)| c.cmp(&id))
            .ok()
            .map(|i| names[i].1)
    };
    chain_lookup(generated::CALENDAR_NAMES, locale)
        .and_then(find)
        .or_else(|| chain_lookup(generated::CALENDAR_NAMES, "en").and_then(find))
        .unwrap_or(id)
        .to_string()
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
}

#[cfg(test)]
mod intl_form_tests {
    use super::{DateStyle, PlainDate, Width, form_key, format_date, latin_digits};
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
        for (tag, forms) in super::generated::DATE_FORMS {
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

    // Every shipped locale writes a range: its own form where its date parts take that
    // form's shape, otherwise the two dates around the form's separator.
    #[test]
    fn every_locale_writes_a_range() {
        for (tag, _) in super::generated::DATE_RANGE_MEDIUM {
            let text = read(tag, d(2024, 3, 9), d(2024, 3, 10));
            assert!(!text.is_empty(), "{tag}");
        }
    }
    #[test]
    #[ignore = "writes every locale's ranges for a comparison with Intl"]
    fn dump_ranges() {
        let mut out = String::new();
        for (tag, _) in super::generated::DATE_RANGE_MEDIUM {
            for (a, b) in [
                (d(2024, 3, 9), d(2024, 3, 10)),
                (d(2024, 3, 9), d(2024, 4, 10)),
                (d(2024, 12, 30), d(2025, 1, 2)),
                (d(2024, 3, 9), d(2024, 3, 9)),
            ] {
                out.push_str(&format!("{tag}\t{}\n", read(tag, a, b)));
            }
        }
        std::fs::write(std::env::var("RANGE_DUMP").unwrap(), out).unwrap();
    }
}

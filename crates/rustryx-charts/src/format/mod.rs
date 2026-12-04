//! Locale-aware tick, value and list formats (upstream `formatters.ts`).
//!
//! Each value formatter is a [`ChartValueFormat`]. A null or missing value returns
//! `None` to ask for the chart's default text. Non-finite numbers (NaN, ±Infinity)
//! and unparseable values pass through as-is rather than producing garbage like
//! "InfinityB", and no input panics. Numbers, lists and dates are written by
//! `rustryx-intl` with upstream's option bags: ICU4X's CLDR data natively, the data
//! behind upstream's `Intl` formatters, and the page's own `Intl` in a browser, so
//! output is locale-aware and rounding is correct across the full magnitude range (K,
//! M, B, T and beyond).

pub mod date;

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use gpui::SharedString;
use rustryx_i18n::CalendarSystem;
use rustryx_i18n::date::{DateStyle, format_date};
use rustryx_intl::{
    FractionDigits, ListFormat, ListStyle, ListType, NumberFormat, NumberOptions, NumberStyle,
};

use crate::ChartValue;

type FormatFn = dyn Fn(Option<&ChartValue>, &str, CalendarSystem) -> Option<SharedString>;

/// Turns one value into its display text, upstream `ChartValueFormat`.
///
/// It receives the value (`None` for `undefined`, `Some(ChartValue::Null)` for
/// `null`), a locale and a calendar. It returns the text for the value, an empty
/// value included, or `None` to ask for the chart's default text. A format may
/// ignore the locale and calendar. The built-in formatters are formats:
///
/// ```
/// # use rustryx_charts::{ChartValue, js_string};
/// # use rustryx_charts::format::ChartValueFormat;
/// # use rustryx_i18n::CalendarSystem;
/// let format = ChartValueFormat::compact_number();
/// let custom = ChartValueFormat::new(|value, _, _| Some(format!("{} ms", js_string(value)).into()));
/// let value = ChartValue::from(250);
/// assert_eq!(custom.format(Some(&value), "en-US", CalendarSystem::Gregory).as_deref(), Some("250 ms"));
/// ```
#[derive(Clone)]
pub struct ChartValueFormat(Rc<FormatFn>);

impl ChartValueFormat {
    /// A format from a function of the value, the locale and the calendar.
    pub fn new(
        format: impl Fn(Option<&ChartValue>, &str, CalendarSystem) -> Option<SharedString> + 'static,
    ) -> Self {
        Self(Rc::new(format))
    }

    /// The text for `value` in `locale` and `calendar`, or `None` for the chart's
    /// default text.
    pub fn format(
        &self,
        value: Option<&ChartValue>,
        locale: &str,
        calendar: CalendarSystem,
    ) -> Option<SharedString> {
        (self.0)(value, locale, calendar)
    }

    /// [`compact_number`] as a format, upstream `compactNumber`.
    pub fn compact_number() -> Self {
        Self::new(|value, locale, _| compact_number(value, locale))
    }

    /// [`percent`] as a format, upstream `percent`.
    pub fn percent() -> Self {
        Self::new(|value, locale, _| percent(value, locale))
    }

    /// [`short_date`] as a format, upstream `shortDate`.
    pub fn short_date() -> Self {
        Self::new(short_date)
    }

    /// [`month_year`] as a format, upstream `monthYear`.
    pub fn month_year() -> Self {
        Self::new(month_year)
    }

    /// [`currency`] with a symbol and an optional fixed locale, upstream
    /// `currency(symbol, locale)`.
    pub fn currency(symbol: impl Into<SharedString>, locale: Option<&str>) -> Self {
        currency(symbol, locale)
    }
}

impl<F> From<F> for ChartValueFormat
where
    F: Fn(Option<&ChartValue>, &str, CalendarSystem) -> Option<SharedString> + 'static,
{
    fn from(format: F) -> Self {
        Self::new(format)
    }
}

impl fmt::Debug for ChartValueFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ChartValueFormat(..)")
    }
}

/// Labels as a conjunction list in the locale, upstream `formatList`
/// (`Intl.ListFormat`, long conjunction): "a, b, and c" in English.
pub fn format_list<I>(values: I, locale: &str) -> String
where
    I: IntoIterator,
    I::Item: AsRef<str>,
{
    let values: Vec<I::Item> = values.into_iter().collect();
    let formats = formats(locale);
    match formats.list() {
        Some(list) => list.format(values.iter().map(AsRef::as_ref)),
        None => values
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// A compact number, upstream `compactNumber` (1200 → "1.2K", 1500000 → "1.5M",
/// 1e12 → "1T").
///
/// Non-numeric values (e.g. category labels) and non-finite numbers pass through
/// unchanged, so it is safe to use as a general-purpose tick formatter. A null or
/// missing value returns `None`.
pub fn compact_number(value: Option<&ChartValue>, locale: &str) -> Option<SharedString> {
    let value = present(value)?;
    let n = number_of(value);
    if !n.is_finite() {
        return Some(string_of(value));
    }
    Some(compact_text(locale, n).into())
}

/// A currency format, upstream `currency(symbol, locale)`.
///
/// The symbol prefixes the magnitude and the sign leads the symbol, so negatives
/// read as "-$1.5K" rather than "$-1.5K". Values of 1000 and above use compact
/// notation. The format uses the chart's locale unless `locale` is given, which
/// wins over it. A null or missing value returns `None`.
///
/// ```
/// # use rustryx_charts::ChartValue;
/// # use rustryx_charts::format::currency;
/// # use rustryx_i18n::CalendarSystem;
/// let dollars = currency("$", None); // $1.5K
/// let euros = currency("€", None); // €1.5K
/// let yen = currency("¥", None); // ¥1.5K
/// let value = ChartValue::from(1500);
/// assert_eq!(dollars.format(Some(&value), "en-US", CalendarSystem::Gregory).as_deref(), Some("$1.5K"));
/// ```
pub fn currency(symbol: impl Into<SharedString>, locale: Option<&str>) -> ChartValueFormat {
    let symbol: SharedString = symbol.into();
    let locale: Option<SharedString> = locale.map(|l| SharedString::from(l.to_string()));
    ChartValueFormat::new(move |value, call_locale, _| {
        let value = present(value)?;
        let n = number_of(value);
        if !n.is_finite() {
            return Some(string_of(value));
        }
        let resolved = locale.as_deref().unwrap_or(call_locale);
        let sign = if n < 0. { "-" } else { "" };
        let abs = n.abs();
        let body = if abs >= 1000. {
            compact_text(resolved, abs)
        } else {
            locale_number_text(resolved, abs)
        };
        Some(format!("{sign}{symbol}{body}").into())
    })
}

/// A percentage, upstream `percent` (0.45 → "45%", 1.2 → "120%", 0.005 → "0.5%").
///
/// The input is a ratio; it is multiplied by 100 and localized. Whole percents
/// render without a decimal, and up to one fractional digit is shown otherwise.
/// A null or missing value returns `None`.
pub fn percent(value: Option<&ChartValue>, locale: &str) -> Option<SharedString> {
    let value = present(value)?;
    let n = number_of(value);
    if !n.is_finite() {
        return Some(string_of(value));
    }
    Some(percent_text(locale, n).into())
}

/// A short date, upstream `shortDate` ("Jan 5", "Mar 12"), in `calendar`: pass the
/// application's calendar to match the date components (upstream defaults to
/// Gregorian). A value that is not a date passes through; a null or missing
/// value returns `None`.
pub fn short_date(
    value: Option<&ChartValue>,
    locale: &str,
    calendar: CalendarSystem,
) -> Option<SharedString> {
    date_text(value, locale, calendar, DateStyle::MONTH_DAY)
}

/// A month and year, upstream `monthYear` ("Jan 2024", "Mar 2025"), in
/// `calendar`: pass the application's calendar to match the date components
/// (upstream defaults to Gregorian). A value that is not a date passes through; a
/// null or missing value returns `None`.
pub fn month_year(
    value: Option<&ChartValue>,
    locale: &str,
    calendar: CalendarSystem,
) -> Option<SharedString> {
    date_text(value, locale, calendar, DateStyle::SHORT_MONTH_YEAR)
}

fn date_text(
    value: Option<&ChartValue>,
    locale: &str,
    calendar: CalendarSystem,
    style: DateStyle,
) -> Option<SharedString> {
    let value = present(value)?;
    let time = date::to_date(value);
    if time.is_nan() {
        return Some(string_of(value));
    }
    let day = date::local_plain_date(time);
    Some(format_date(day, style, locale, calendar).into())
}

/// A value that is neither `null` nor `undefined`.
fn present(value: Option<&ChartValue>) -> Option<&ChartValue> {
    value.filter(|v| !matches!(v, ChartValue::Null))
}

/// `Number(value)`, a date being the time value a JavaScript `Date` holds.
fn number_of(value: &ChartValue) -> f64 {
    match value {
        ChartValue::Date(ms) => date::time_clip(*ms),
        other => other.to_number(),
    }
}

/// `String(value)`: what passes through when a value cannot be formatted.
fn string_of(value: &ChartValue) -> SharedString {
    match value {
        ChartValue::Date(ms) if date::time_clip(*ms).is_nan() => "Invalid Date".into(),
        other => other.to_js_string(),
    }
}

/// One locale's formatters, built on first use: upstream's `byLocale` cache.
struct LocaleFormats {
    locale: String,
    compact: OnceCell<Option<NumberFormat>>,
    percent: OnceCell<Option<NumberFormat>>,
    decimal: OnceCell<Option<NumberFormat>>,
    list: OnceCell<Option<ListFormat>>,
}

impl LocaleFormats {
    /// `Intl.NumberFormat(locale, {notation: 'compact', maximumFractionDigits: 1})`:
    /// CLDR's short compact patterns, grouped only from five digits. The number is scaled
    /// to the compact pattern its magnitude takes and rounded to one fraction digit; when
    /// rounding carries it into a magnitude with another pattern (999.95K), it is scaled and
    /// rounded again (1M), as ICU does.
    fn compact(&self) -> Option<&NumberFormat> {
        self.compact
            .get_or_init(|| {
                let options = NumberOptions::default()
                    .compact(true)
                    .fraction_digits(FractionDigits::UpTo(1));
                NumberFormat::new(&self.locale, options)
            })
            .as_ref()
    }

    /// `Intl.NumberFormat(locale, {style: 'percent', maximumFractionDigits: 1})`: the ratio
    /// times 100, rounded to one fraction digit.
    fn percent(&self) -> Option<&NumberFormat> {
        self.percent
            .get_or_init(|| {
                let options = NumberOptions::default()
                    .style(NumberStyle::Percent)
                    .fraction_digits(FractionDigits::UpTo(1));
                NumberFormat::new(&self.locale, options)
            })
            .as_ref()
    }

    /// `Intl.NumberFormat(locale)`, as `n.toLocaleString(locale)` writes: up to three
    /// fraction digits, grouped as the locale groups.
    fn decimal(&self) -> Option<&NumberFormat> {
        self.decimal
            .get_or_init(|| {
                let options = NumberOptions::default().fraction_digits(FractionDigits::UpTo(3));
                NumberFormat::new(&self.locale, options)
            })
            .as_ref()
    }

    /// `Intl.ListFormat(locale, {style: 'long', type: 'conjunction'})`.
    fn list(&self) -> Option<&ListFormat> {
        self.list
            .get_or_init(|| ListFormat::new(&self.locale, ListType::Conjunction, ListStyle::Long))
            .as_ref()
    }
}

thread_local! {
    static FORMATS: RefCell<HashMap<String, Rc<LocaleFormats>>> = RefCell::new(HashMap::new());
}

/// The formatters of a locale tag, one set per tag. A malformed tag reads as the
/// root locale natively and as English in a browser.
fn formats(locale: &str) -> Rc<LocaleFormats> {
    FORMATS.with(|cache| {
        cache
            .borrow_mut()
            .entry(locale.to_string())
            .or_insert_with(|| {
                Rc::new(LocaleFormats {
                    locale: locale.to_string(),
                    compact: OnceCell::new(),
                    percent: OnceCell::new(),
                    decimal: OnceCell::new(),
                    list: OnceCell::new(),
                })
            })
            .clone()
    })
}

/// `Intl.NumberFormat(locale, {notation: 'compact', maximumFractionDigits: 1})`.
fn compact_text(locale: &str, n: f64) -> String {
    match formats(locale).compact() {
        Some(formatter) => formatter.format(n),
        None => plain_text(n),
    }
}

/// `Intl.NumberFormat(locale, {style: 'percent', maximumFractionDigits: 1})`: the
/// ratio times 100, rounded to one fraction digit.
fn percent_text(locale: &str, n: f64) -> String {
    match formats(locale).percent() {
        Some(formatter) => formatter.format(n),
        None => format!("{}%", plain_text(n * 100.)),
    }
}

/// `n.toLocaleString(locale)`: up to three fraction digits, grouped as the locale
/// groups.
fn locale_number_text(locale: &str, n: f64) -> String {
    match formats(locale).decimal() {
        Some(formatter) => formatter.format(n),
        None => plain_text(n),
    }
}

/// `String(n)`, for a formatter that could not be built.
fn plain_text(n: f64) -> String {
    ChartValue::Number(n).to_js_string().to_string()
}

#[cfg(test)]
mod tests;

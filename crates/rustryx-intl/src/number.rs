//! Numbers, plurals, lists and units: what upstream asks `Intl.NumberFormat`,
//! `Intl.PluralRules` and `Intl.ListFormat` for.
//!
//! Each is a formatter made for a locale and options and kept by its caller, as upstream
//! keeps its `Intl` objects. Natively it holds ICU4X's formatter (CLDR data, the data behind
//! `Intl`), exactly as `rustryx-i18n`, charts and lab used it before it moved here; in a
//! browser it holds the page's own `Intl` object, made once per locale and options. A
//! locale with no data of its own is written as CLDR's root natively and as English in a
//! browser (a tag `Intl` refuses).
//!
//! Where the two can differ: the browser's CLDR version is its own, and a few of upstream's
//! defaults are not ICU4X's. The browser is given what keeps an answer the native one where
//! that is the API's promise: [`FractionDigits::Shortest`] is `maximumFractionDigits: 20`
//! (`Intl`'s default is three digits), and [`FractionDigits::Exactly`] rounds half to even
//! (`roundingMode: 'halfEven'`), as ICU4X's `round` does.

#[cfg(not(target_family = "wasm"))]
use crate::native::number as imp;
#[cfg(target_family = "wasm")]
use crate::web::number as imp;

/// A CLDR plural category, `Intl.PluralRules.prototype.select`'s answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PluralCategory {
    /// `zero`.
    Zero,
    /// `one`.
    One,
    /// `two`.
    Two,
    /// `few`.
    Few,
    /// `many`.
    Many,
    /// `other`.
    Other,
}

/// A locale's plural rules for counts or for ranks: `Intl.PluralRules(locale, {type})`.
pub struct PluralRules(imp::PluralRules);

impl PluralRules {
    /// The rules for counts ("1 item", "2 items"), `type: 'cardinal'`. `None` when nothing
    /// has rules for the locale or the root locale.
    pub fn cardinal(locale: &str) -> Option<Self> {
        imp::PluralRules::new(locale, false).map(Self)
    }

    /// The rules for ranks ("1st", "2nd"), `type: 'ordinal'`.
    pub fn ordinal(locale: &str) -> Option<Self> {
        imp::PluralRules::new(locale, true).map(Self)
    }

    /// The category of `value` written with its shortest digits (`1.50` is `1.5`):
    /// `Other` for NaN and infinities.
    pub fn select(&self, value: f64) -> PluralCategory {
        self.0.select(value)
    }
}

/// What a list means, `Intl.ListFormat`'s `type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ListType {
    /// "a, b, and c" (`conjunction`).
    Conjunction,
    /// "a, b, or c" (`disjunction`).
    Disjunction,
    /// Measurements: "5 h, 3 min" (`unit`).
    Unit,
}

/// How wide a list is written, `Intl.ListFormat`'s `style`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ListStyle {
    /// `long`.
    Long,
    /// `short`.
    Short,
    /// `narrow`.
    Narrow,
}

/// Items joined as a list in a locale: `Intl.ListFormat(locale, {type, style})`.
pub struct ListFormat(imp::ListFormat);

impl ListFormat {
    /// The locale's list of a type and style. `None` when nothing has the list for the
    /// locale or the root locale.
    pub fn new(locale: &str, kind: ListType, style: ListStyle) -> Option<Self> {
        imp::ListFormat::new(locale, kind, style).map(Self)
    }

    /// The items as one list: `format(items)`.
    pub fn format<'a>(&self, items: impl IntoIterator<Item = &'a str>) -> String {
        let items: Vec<&str> = items.into_iter().collect();
        self.0.format(&items)
    }
}

/// A unit of a duration, `Intl.NumberFormat`'s `unit` for durations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DurationUnit {
    /// `hour`.
    Hour,
    /// `minute`.
    Minute,
    /// `second`.
    Second,
}

/// How wide a unit is written, `Intl.NumberFormat`'s `unitDisplay`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnitDisplay {
    /// "5 seconds" (`long`).
    Long,
    /// "5 sec" (`short`).
    Short,
    /// "5s" (`narrow`).
    Narrow,
}

/// What a number is, `Intl.NumberFormat`'s `style`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NumberStyle {
    /// A plain number (`decimal`).
    #[default]
    Decimal,
    /// A ratio written as a percentage: 0.45 is "45%" (`percent`).
    Percent,
    /// An amount of a duration unit (`style: 'unit'`, `unit`, `unitDisplay`): "5s", "5
    /// seconds".
    Unit(DurationUnit, UnitDisplay),
}

/// How many fraction digits a number is written with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FractionDigits {
    /// Every digit of the shortest decimal that reads back as the number (`0.1`, not
    /// `0.1000000000000000055`): `maximumFractionDigits: 20` in a browser.
    #[default]
    Shortest,
    /// At most this many, rounded half away from zero, trailing zeros dropped:
    /// `maximumFractionDigits`, `Intl`'s default rounding (`halfExpand`).
    UpTo(u8),
    /// Exactly this many, rounded half to even and padded with zeros:
    /// `minimumFractionDigits` and `maximumFractionDigits`, `roundingMode: 'halfEven'`.
    Exactly(u8),
}

/// `Intl.NumberFormatOptions`, the ones Rustryx asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NumberOptions {
    /// `style` (and `unit`, `unitDisplay`).
    pub style: NumberStyle,
    /// `notation: 'compact'` (short): "1.2K".
    pub compact: bool,
    /// `useGrouping`: the locale's grouping, or none (`false`).
    pub grouping: bool,
    /// `minimumIntegerDigits`: "05" with 2.
    pub minimum_integer_digits: u8,
    /// The fraction digits.
    pub fraction_digits: FractionDigits,
}

impl Default for NumberOptions {
    /// `Intl.NumberFormat(locale)` with every fraction digit: a decimal, grouped.
    fn default() -> Self {
        Self {
            style: NumberStyle::Decimal,
            compact: false,
            grouping: true,
            minimum_integer_digits: 1,
            fraction_digits: FractionDigits::Shortest,
        }
    }
}

impl NumberOptions {
    /// These options in another style.
    #[must_use]
    pub const fn style(mut self, style: NumberStyle) -> Self {
        self.style = style;
        self
    }

    /// These options written compactly ("1.2K"), or not.
    #[must_use]
    pub const fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    /// These options with the locale's grouping, or none.
    #[must_use]
    pub const fn grouping(mut self, grouping: bool) -> Self {
        self.grouping = grouping;
        self
    }

    /// These options with at least `digits` integer digits.
    #[must_use]
    pub const fn minimum_integer_digits(mut self, digits: u8) -> Self {
        self.minimum_integer_digits = digits;
        self
    }

    /// These options with other fraction digits.
    #[must_use]
    pub const fn fraction_digits(mut self, digits: FractionDigits) -> Self {
        self.fraction_digits = digits;
        self
    }
}

/// Numbers written in a locale with options: `Intl.NumberFormat(locale, options)`.
pub struct NumberFormat(imp::NumberFormat);

impl NumberFormat {
    /// The locale's format with `options`. `None` when nothing has data for the locale or
    /// the root locale.
    pub fn new(locale: &str, options: NumberOptions) -> Option<Self> {
        imp::NumberFormat::new(locale, options).map(Self)
    }

    /// `value` written: `format(value)`. A finite number is written from its shortest
    /// decimal, as `Intl` takes a number; natively NaN and infinities are "NaN", "∞" and
    /// "-∞" (with the percent sign in [`NumberStyle::Percent`]), in a browser what
    /// `Intl` writes for them.
    pub fn format(&self, value: f64) -> String {
        self.0.format(value, 0)
    }

    /// `value` times ten to `power`, written: the decimal point of its shortest decimal
    /// moved, not a floating-point product, so 1.1 at `-2` is exactly 0.011
    /// (`format("1.1e-2")` in a browser). A percentage given in percent units is
    /// `format_scaled(value, -2)` of a [`NumberStyle::Percent`] format.
    pub fn format_scaled(&self, value: f64, power: i16) -> String {
        self.0.format(value, power)
    }
}

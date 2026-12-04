//! Numbers, plurals, lists and units natively: ICU4X's formatters, used as `rustryx-i18n`,
//! charts and lab used them before they moved here (M23 stage 5), so every answer is the
//! one those crates gave.

use icu_decimal::input::{Decimal, FloatPrecision};
use icu_decimal::options::{DecimalFormatterOptions, GroupingStrategy};
use icu_decimal::{CompactDecimalFormatter, DecimalFormatter};
use icu_experimental::dimension::percent::formatter::PercentFormatter;
use icu_experimental::dimension::units::categorized_formatter::CategorizedFormatter;
use icu_experimental::dimension::units::options::Width as UnitWidth;
use icu_experimental::measure::category::Duration as DurationCategory;
use icu_list::options::{ListFormatterOptions, ListLength};
use icu_list::{ListFormatter as IcuListFormatter, ListFormatterPreferences};
use icu_plurals::{
    PluralCategory as IcuCategory, PluralRules as IcuPluralRules, PluralRulesPreferences,
};
use writeable::Writeable as _;

use super::parse_locale;
use crate::{
    DurationUnit, FractionDigits, ListStyle, ListType, NumberOptions, NumberStyle, PluralCategory,
    UnitDisplay,
};

/// ICU4X's plural rules.
pub(crate) struct PluralRules(IcuPluralRules);

impl PluralRules {
    pub(crate) fn new(locale: &str, ordinal: bool) -> Option<Self> {
        let locale = parse_locale(locale);
        let make = |prefs: PluralRulesPreferences| {
            if ordinal {
                IcuPluralRules::try_new_ordinal(prefs)
            } else {
                IcuPluralRules::try_new_cardinal(prefs)
            }
        };
        make((&locale).into())
            .or_else(|_| make(Default::default()))
            .ok()
            .map(Self)
    }

    pub(crate) fn select(&self, value: f64) -> PluralCategory {
        let Ok(decimal) = Decimal::try_from_f64(value, FloatPrecision::RoundTrip) else {
            return PluralCategory::Other;
        };
        match self.0.category_for(&decimal) {
            IcuCategory::Zero => PluralCategory::Zero,
            IcuCategory::One => PluralCategory::One,
            IcuCategory::Two => PluralCategory::Two,
            IcuCategory::Few => PluralCategory::Few,
            IcuCategory::Many => PluralCategory::Many,
            IcuCategory::Other => PluralCategory::Other,
        }
    }
}

/// ICU4X's list formatter.
pub(crate) struct ListFormat(IcuListFormatter);

impl ListFormat {
    pub(crate) fn new(locale: &str, kind: ListType, style: ListStyle) -> Option<Self> {
        let locale = parse_locale(locale);
        let length = match style {
            ListStyle::Long => ListLength::Wide,
            ListStyle::Short => ListLength::Short,
            ListStyle::Narrow => ListLength::Narrow,
        };
        let make = |prefs: ListFormatterPreferences| {
            let options = ListFormatterOptions::default().with_length(length);
            match kind {
                ListType::Conjunction => IcuListFormatter::try_new_and(prefs, options),
                ListType::Disjunction => IcuListFormatter::try_new_or(prefs, options),
                ListType::Unit => IcuListFormatter::try_new_unit(prefs, options),
            }
        };
        make((&locale).into())
            .or_else(|_| make(Default::default()))
            .ok()
            .map(Self)
    }

    pub(crate) fn format(&self, items: &[&str]) -> String {
        self.0
            .format(items.iter().copied())
            .write_to_string()
            .into_owned()
    }
}

enum Formatter {
    Decimal(DecimalFormatter),
    Compact(CompactDecimalFormatter),
    Percent(PercentFormatter<DecimalFormatter>),
    Unit(CategorizedFormatter<DurationCategory>),
}

/// ICU4X's number formatter for the options' style and notation.
pub(crate) struct NumberFormat {
    formatter: Formatter,
    options: NumberOptions,
}

impl NumberFormat {
    pub(crate) fn new(tag: &str, options: NumberOptions) -> Option<Self> {
        let locale = parse_locale(tag);
        let formatter = match options.style {
            NumberStyle::Decimal if options.compact => {
                CompactDecimalFormatter::try_new_short((&locale).into(), Default::default())
                    .or_else(|_| {
                        CompactDecimalFormatter::try_new_short(
                            Default::default(),
                            Default::default(),
                        )
                    })
                    .ok()
                    .map(Formatter::Compact)
            }
            NumberStyle::Decimal => {
                let grouping = if options.grouping {
                    GroupingStrategy::Auto
                } else {
                    GroupingStrategy::Never
                };
                DecimalFormatter::try_new((&locale).into(), DecimalFormatterOptions::from(grouping))
                    .or_else(|_| {
                        DecimalFormatter::try_new(
                            Default::default(),
                            DecimalFormatterOptions::from(grouping),
                        )
                    })
                    .ok()
                    .map(Formatter::Decimal)
            }
            NumberStyle::Percent => PercentFormatter::try_new((&locale).into(), Default::default())
                .or_else(|_| PercentFormatter::try_new(Default::default(), Default::default()))
                .ok()
                .map(Formatter::Percent),
            NumberStyle::Unit(unit, display) => {
                let width = match display {
                    UnitDisplay::Long => UnitWidth::Long,
                    UnitDisplay::Short => UnitWidth::Short,
                    UnitDisplay::Narrow => UnitWidth::Narrow,
                };
                let category = || match unit {
                    DurationUnit::Hour => DurationCategory::hour(),
                    DurationUnit::Minute => DurationCategory::minute(),
                    DurationUnit::Second => DurationCategory::second(),
                };
                CategorizedFormatter::try_new_core((&locale).into(), category(), width.into())
                    .or_else(|_| {
                        CategorizedFormatter::try_new_core(
                            Default::default(),
                            category(),
                            width.into(),
                        )
                    })
                    .ok()
                    .map(Formatter::Unit)
            }
        }?;
        Some(Self { formatter, options })
    }

    pub(crate) fn format(&self, value: f64, power: i16) -> String {
        let Ok(mut decimal) = Decimal::try_from_f64(value, FloatPrecision::RoundTrip) else {
            // NaN and infinities: what `Intl.NumberFormat` prints in English.
            let text = if value.is_nan() {
                "NaN"
            } else if value > 0.0 {
                "∞"
            } else {
                "-∞"
            };
            return match self.formatter {
                Formatter::Percent(_) => format!("{text}%"),
                _ => text.to_string(),
            };
        };
        // A percentage is the ratio times a hundred.
        let power = power
            + if matches!(self.formatter, Formatter::Percent(_)) {
                2
            } else {
                0
            };
        if power != 0 {
            decimal.absolute.multiply_pow10(power);
        }
        if let Formatter::Compact(formatter) = &self.formatter {
            return compact(formatter, decimal, self.options.fraction_digits);
        }
        match self.options.fraction_digits {
            FractionDigits::Shortest => {}
            FractionDigits::UpTo(digits) => round_fraction(&mut decimal, i16::from(digits)),
            FractionDigits::Exactly(digits) => {
                let position = -i16::from(digits);
                decimal.round(position);
                decimal.absolute.pad_end(position);
            }
        }
        if self.options.minimum_integer_digits > 1 {
            decimal
                .absolute
                .pad_start(i16::from(self.options.minimum_integer_digits));
        }
        match &self.formatter {
            Formatter::Decimal(formatter) => formatter.format_to_string(&decimal),
            Formatter::Percent(formatter) => {
                formatter.format(&decimal).write_to_string().into_owned()
            }
            Formatter::Unit(formatter) => formatter
                .format_fixed_decimal(&decimal)
                .write_to_string()
                .into_owned(),
            Formatter::Compact(_) => unreachable!("written above"),
        }
    }
}

/// Rounds to at most `digits` fraction digits, halves away from zero (`Intl`'s default
/// `halfExpand`), and drops the trailing zeros (a minimum of none).
fn round_fraction(d: &mut Decimal, digits: i16) {
    let position = -digits;
    if d.absolute.digit_at(position - 1) >= 5 {
        d.absolute.expand(position);
    } else {
        d.absolute.trunc(position);
    }
    d.absolute.trim_start();
    d.absolute.trim_end();
}

/// `Intl.NumberFormat(locale, {notation: 'compact', maximumFractionDigits})`.
///
/// The number is scaled to the compact pattern its magnitude takes and rounded; when
/// rounding carries it into a magnitude with another pattern (999.95K), it is scaled and
/// rounded again (1M), as ICU does. [`FractionDigits::Exactly`] rounds as `UpTo` here.
fn compact(formatter: &CompactDecimalFormatter, mut d: Decimal, digits: FractionDigits) -> String {
    let digits = match digits {
        FractionDigits::Shortest => None,
        FractionDigits::UpTo(n) | FractionDigits::Exactly(n) => Some(i16::from(n)),
    };
    let round = |d: &mut Decimal| {
        if let Some(digits) = digits {
            round_fraction(d, digits);
        }
    };
    let mut exponent = 0;
    if d.absolute.is_zero() {
        round(&mut d);
    } else {
        let magnitude = d.absolute.nonzero_magnitude_start();
        exponent = formatter.compact_exponent_for_magnitude(magnitude);
        d.absolute.multiply_pow10(-i16::from(exponent));
        round(&mut d);
        if !d.absolute.is_zero()
            && d.absolute.nonzero_magnitude_start() != magnitude - i16::from(exponent)
        {
            let next = formatter.compact_exponent_for_magnitude(magnitude + 1);
            if next != exponent {
                d.absolute
                    .multiply_pow10(i16::from(exponent) - i16::from(next));
                round(&mut d);
                exponent = next;
            }
        }
    }
    match formatter.format_with_exponent(&d, exponent) {
        Ok(text) => text.write_to_string().into_owned(),
        Err(_) => formatter.format(&d).write_to_string().into_owned(),
    }
}

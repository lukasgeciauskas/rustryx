//! A locale's formatting services and text direction: upstream's `Intl.NumberFormat`,
//! `Intl.PluralRules`, `Intl.ListFormat` and `Intl.Locale.getTextInfo()`. Numbers, plurals
//! and lists come from `rustryx-intl` (ICU4X's CLDR data natively, the page's `Intl` in a
//! browser); the direction from ICU4X's locale data.

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;

use icu_locale::{Locale, LocaleDirectionality};
use rustryx_intl::{
    FractionDigits, ListFormat, ListStyle, ListType, NumberFormat, NumberOptions,
    NumberStyle as IntlStyle, PluralCategory as IntlCategory, PluralRules, UnitDisplay,
};

use crate::message::{LocaleFormat, NumberStyle, PluralCategory};

/// The direction text and layout flow in, upstream `'ltr' | 'rtl'`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Left to right.
    #[default]
    Ltr,
    /// Right to left: layout and directional icons mirror.
    Rtl,
}

impl Direction {
    /// Whether this is [`Direction::Rtl`].
    pub fn is_rtl(self) -> bool {
        self == Direction::Rtl
    }
}

/// Parses a BCP 47 tag, falling back to the root locale for malformed input,
/// as upstream falls back to the raw string.
pub fn parse_locale(tag: &str) -> Locale {
    tag.parse().unwrap_or(Locale::UNKNOWN)
}

/// The direction of a locale's script, upstream `getLocaleDirection`.
pub fn locale_direction(tag: &str) -> Direction {
    let locale = parse_locale(tag);
    if LocaleDirectionality::new_common().is_right_to_left(&locale.id) {
        Direction::Rtl
    } else {
        Direction::Ltr
    }
}

/// The tags a message lookup walks, most specific first: `pt-BR` gives
/// `pt-BR` then `pt`. Upstream `resolveLocaleChain`.
pub fn locale_chain(tag: &str) -> Vec<String> {
    let canonical = match tag.parse::<Locale>() {
        // The base name: language, script, region and variants, no extensions.
        Ok(locale) => locale.id.to_string(),
        Err(_) => tag.to_string(),
    };
    let parts: Vec<&str> = canonical.split('-').collect();
    (1..=parts.len())
        .rev()
        .map(|n| parts[..n].join("-"))
        .collect()
}

/// A unit of an elapsed duration, upstream `ElapsedDurationUnit`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DurationUnit {
    /// Hours.
    Hour,
    /// Minutes.
    Minute,
    /// Seconds.
    Second,
}

/// Number and plural formatting for one locale.
pub struct LocaleInfo {
    tag: String,
    /// Each unit's format, unpadded then padded to two digits.
    units: [OnceCell<Option<NumberFormat>>; 6],
    unit_list: OnceCell<Option<ListFormat>>,
    and_list: OnceCell<Option<ListFormat>>,
    decimal: NumberFormat,
    decimal_ungrouped: NumberFormat,
    /// The formats with a fixed number of fraction digits, by grouping and digits.
    fixed: RefCell<HashMap<(bool, u8), Option<NumberFormat>>>,
    cardinal: PluralRules,
    ordinal: PluralRules,
    percent: Option<NumberFormat>,
    symbols: OnceCell<crate::number::NumberSymbols>,
}

impl LocaleInfo {
    /// Loads the formatters for `tag`. Locales without data of their own use
    /// CLDR's fallback (`de-CH` → `de` → root).
    pub fn new(tag: &str) -> Self {
        let decimal = |grouping| {
            NumberFormat::new(tag, NumberOptions::default().grouping(grouping))
                .expect("compiled decimal data covers the root locale")
        };
        Self {
            units: Default::default(),
            unit_list: OnceCell::new(),
            and_list: OnceCell::new(),
            decimal_ungrouped: decimal(false),
            fixed: RefCell::default(),
            cardinal: PluralRules::cardinal(tag)
                .expect("compiled plural data covers the root locale"),
            ordinal: PluralRules::ordinal(tag)
                .expect("compiled plural data covers the root locale"),
            percent: NumberFormat::new(tag, NumberOptions::default().style(IntlStyle::Percent)),
            decimal: decimal(true),
            tag: tag.to_string(),
            symbols: OnceCell::new(),
        }
    }

    /// A narrow "and" list, upstream `createListFormatter`
    /// (`Intl.ListFormat` conjunction, narrow): "a, b, and c" in English.
    pub fn conjunction<'a>(&self, items: impl IntoIterator<Item = &'a str>) -> String {
        let items: Vec<&str> = items.into_iter().collect();
        let list = self
            .and_list
            .get_or_init(|| ListFormat::new(&self.tag, ListType::Conjunction, ListStyle::Narrow));
        match list {
            Some(list) => list.format(items.iter().copied()),
            None => items.join(", "),
        }
    }

    /// The locale's grouping and decimal separators and group sizes.
    pub fn number_symbols(&self) -> &crate::number::NumberSymbols {
        use crate::message::LocaleFormat as _;
        self.symbols.get_or_init(|| {
            crate::number::NumberSymbols::from_format(|value| {
                self.number(value, NumberStyle::default())
            })
        })
    }

    /// An elapsed duration in narrow units, upstream `formatElapsedDuration`:
    /// "5s", "1m 05s", "2h 03m". Parts after the first show two digits.
    pub fn elapsed_duration(&self, parts: &[(DurationUnit, u64)]) -> String {
        let texts: Vec<String> = parts
            .iter()
            .enumerate()
            .map(|(i, &(unit, value))| {
                let padded = i > 0;
                let (slot, intl_unit) = match unit {
                    DurationUnit::Hour => (0, rustryx_intl::DurationUnit::Hour),
                    DurationUnit::Minute => (1, rustryx_intl::DurationUnit::Minute),
                    DurationUnit::Second => (2, rustryx_intl::DurationUnit::Second),
                };
                let formatter = self.units[slot + if padded { 3 } else { 0 }].get_or_init(|| {
                    // Upstream's `unitFormat`: a count is never grouped ("1000h"; natively
                    // ICU4X's unit formatter groups it as before).
                    let options = NumberOptions::default()
                        .style(IntlStyle::Unit(intl_unit, UnitDisplay::Narrow))
                        .grouping(false)
                        .minimum_integer_digits(if padded { 2 } else { 1 });
                    NumberFormat::new(&self.tag, options)
                });
                match formatter {
                    Some(f) => f.format(value as f64),
                    None => {
                        let suffix = match unit {
                            DurationUnit::Hour => "h",
                            DurationUnit::Minute => "m",
                            DurationUnit::Second => "s",
                        };
                        let width = if padded { 2 } else { 1 };
                        format!("{value:0width$}{suffix}")
                    }
                }
            })
            .collect();
        let list = self
            .unit_list
            .get_or_init(|| ListFormat::new(&self.tag, ListType::Unit, ListStyle::Narrow));
        match list {
            Some(list) => list.format(texts.iter().map(String::as_str)),
            None => texts.join(" "),
        }
    }

    /// A percentage in the locale's pattern, `Intl.NumberFormat(locale,
    /// {style: 'percent'})` of `value / 100`: 45 gives "45%" in English,
    /// "45 %" in French, "%45" in Turkish.
    pub fn percent(&self, value: f64) -> String {
        match &self.percent {
            // The value is in percent units: the ratio is it moved two places, exactly.
            Some(formatter) if value.is_finite() => formatter.format_scaled(value, -2),
            _ => format!("{}%", self.number(value, NumberStyle::default())),
        }
    }
}

impl LocaleFormat for LocaleInfo {
    fn number(&self, value: f64, style: NumberStyle) -> String {
        if !value.is_finite() {
            // NaN and infinities: what `Intl.NumberFormat` prints.
            return if value.is_nan() {
                "NaN".into()
            } else if value > 0.0 {
                "∞".into()
            } else {
                "-∞".into()
            };
        }
        let grouping = !style.no_grouping;
        let Some(digits) = style.fraction_digits else {
            let formatter = if grouping {
                &self.decimal
            } else {
                &self.decimal_ungrouped
            };
            return formatter.format(value);
        };
        let mut fixed = self.fixed.borrow_mut();
        let formatter = fixed.entry((grouping, digits)).or_insert_with(|| {
            let options = NumberOptions::default()
                .grouping(grouping)
                .fraction_digits(FractionDigits::Exactly(digits));
            NumberFormat::new(&self.tag, options)
        });
        match formatter {
            Some(formatter) => formatter.format(value),
            None => self.decimal.format(value),
        }
    }

    fn plural(&self, value: f64, ordinal: bool) -> PluralCategory {
        let rules = if ordinal {
            &self.ordinal
        } else {
            &self.cardinal
        };
        match rules.select(value) {
            IntlCategory::Zero => PluralCategory::Zero,
            IntlCategory::One => PluralCategory::One,
            IntlCategory::Two => PluralCategory::Two,
            IntlCategory::Few => PluralCategory::Few,
            IntlCategory::Many => PluralCategory::Many,
            IntlCategory::Other => PluralCategory::Other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chains_walk_from_specific_to_general() {
        assert_eq!(locale_chain("pt-BR"), ["pt-BR", "pt"]);
        assert_eq!(locale_chain("zh-Hant-TW"), ["zh-Hant-TW", "zh-Hant", "zh"]);
        assert_eq!(locale_chain("en"), ["en"]);
    }

    #[test]
    fn direction_follows_the_script() {
        assert_eq!(locale_direction("ar-SA"), Direction::Rtl);
        assert_eq!(locale_direction("he-IL"), Direction::Rtl);
        assert_eq!(locale_direction("fa"), Direction::Rtl);
        assert_eq!(locale_direction("en"), Direction::Ltr);
        assert_eq!(locale_direction("ja-JP"), Direction::Ltr);
        // Azerbaijani in Arabic script, not Latin.
        assert_eq!(locale_direction("az-Arab"), Direction::Rtl);
    }

    #[test]
    fn numbers_use_locale_separators_and_digits() {
        let style = NumberStyle::default();
        assert_eq!(LocaleInfo::new("en").number(1234.5, style), "1,234.5");
        assert_eq!(LocaleInfo::new("de-DE").number(1234.5, style), "1.234,5");
        let ungrouped = NumberStyle {
            no_grouping: true,
            fraction_digits: Some(1),
        };
        assert_eq!(LocaleInfo::new("en").number(1536.04, ungrouped), "1536.0");
        assert_eq!(LocaleInfo::new("ar-SA").number(3.0, style), "٣");
    }

    #[test]
    fn percentages_follow_the_locale() {
        assert_eq!(LocaleInfo::new("en").percent(45.), "45%");
        let fr = LocaleInfo::new("fr-FR").percent(45.);
        assert!(
            fr.starts_with("45") && fr.ends_with('%') && fr.len() > 3,
            "{fr:?}"
        );
        assert!(LocaleInfo::new("tr-TR").percent(45.).starts_with('%'));
    }

    #[test]
    fn elapsed_durations_are_narrow_and_padded() {
        let en = LocaleInfo::new("en");
        assert_eq!(en.elapsed_duration(&[(DurationUnit::Second, 5)]), "5s");
        assert_eq!(
            en.elapsed_duration(&[(DurationUnit::Minute, 1), (DurationUnit::Second, 5)]),
            "1m 05s"
        );
        assert_eq!(
            en.elapsed_duration(&[(DurationUnit::Hour, 2), (DurationUnit::Minute, 3)]),
            "2h 03m"
        );
    }

    #[test]
    fn plural_categories_follow_cldr() {
        let ru = LocaleInfo::new("ru-RU");
        assert_eq!(ru.plural(1.0, false), PluralCategory::One);
        assert_eq!(ru.plural(3.0, false), PluralCategory::Few);
        assert_eq!(ru.plural(5.0, false), PluralCategory::Many);
        let ar = LocaleInfo::new("ar-SA");
        assert_eq!(ar.plural(0.0, false), PluralCategory::Zero);
        assert_eq!(ar.plural(2.0, false), PluralCategory::Two);
        let en = LocaleInfo::new("en");
        assert_eq!(en.plural(1.0, false), PluralCategory::One);
        assert_eq!(en.plural(1.5, false), PluralCategory::Other);
        assert_eq!(en.plural(2.0, true), PluralCategory::Two);
    }
}

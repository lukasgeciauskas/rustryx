//! The native half: ICU4X's CLDR data, the data behind `Intl`, with what Node's `Intl`
//! answered at export time where ICU4X has nothing of its own (`spec/cldr.json`, generated
//! into [`generated`]: Gregorian date forms, range forms, calendar and date-field
//! display names).

mod date;
mod instant;
pub(crate) mod number;

pub(crate) use date::{calendar_name, date_range, date_to_parts, week_field_name, weekday_names};
pub(crate) use instant::{hour, instant, relative, time_to_parts, zone_name};

use icu_locale::Locale;
use icu_properties::CodePointMapData;
use icu_properties::props::GeneralCategory;

#[rustfmt::skip]
#[allow(clippy::all)]
pub(crate) mod generated {
    include!("../generated/cldr.rs");
}

/// Parses a BCP 47 tag, falling back to the root locale for malformed input (as
/// rustryx-i18n's `parse_locale` does).
fn parse_locale(tag: &str) -> Locale {
    tag.parse().unwrap_or(Locale::UNKNOWN)
}

/// The tags a lookup walks, most specific first: `pt-BR` gives `pt-BR` then `pt`
/// (rustryx-i18n's `locale_chain`, upstream `resolveLocaleChain`).
fn locale_chain(tag: &str) -> Vec<String> {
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

/// The entry for the first tag of the locale's chain a table sorted by tag has.
fn chain_lookup<T: Copy>(table: &[(&str, T)], locale: &str) -> Option<T> {
    let find = |tag: &str| {
        table
            .binary_search_by(|(t, _)| t.cmp(&tag))
            .ok()
            .map(|i| table[i].1)
    };
    locale_chain(locale).iter().find_map(|tag| find(tag))
}

fn is_decimal_digit(ch: char) -> bool {
    CodePointMapData::<GeneralCategory>::new().get(ch) == GeneralCategory::DecimalNumber
}

/// A decimal digit's value in any script (rustryx-i18n's `digit_value`, upstream
/// `digitValue`).
fn digit_value(ch: char) -> Option<u32> {
    if !is_decimal_digit(ch) {
        return None;
    }
    let code = ch as u32;
    let mut zero = code;
    while code - zero < 10 {
        let before = zero.checked_sub(1).and_then(char::from_u32);
        if !before.is_some_and(is_decimal_digit) {
            return Some(code - zero);
        }
        zero -= 1;
    }
    None
}

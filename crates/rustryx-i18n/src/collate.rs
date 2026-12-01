//! The order text sorts in: upstream's `Intl.Collator` and `localeCompare`.
//!
//! With the `collation` feature a locale sorts by ICU's collation tables, as a browser
//! does. Without it (an app that leaves the tables out of its binary) text sorts by
//! [`plain_compare`]: its letters first, with accents and case set aside, then accents,
//! then case. That is the Unicode root order for the common alphabets, and no language's
//! own tailoring.

use std::cmp::Ordering;

use icu_normalizer::DecomposingNormalizerBorrowed;

/// A locale's collators, each made on first use.
#[derive(Default)]
pub(crate) struct Collators {
    #[cfg(feature = "collation")]
    numeric: std::cell::OnceCell<Option<icu_collator::CollatorBorrowed<'static>>>,
    #[cfg(feature = "collation")]
    plain: std::cell::OnceCell<Option<icu_collator::CollatorBorrowed<'static>>>,
}

impl Collators {
    /// `a` against `b` in `locale`'s order; `numeric` compares runs of digits by their
    /// value ("a2" before "a10").
    #[cfg(feature = "collation")]
    pub(crate) fn compare(&self, locale: &str, a: &str, b: &str, numeric: bool) -> Ordering {
        let cell = if numeric { &self.numeric } else { &self.plain };
        let collator = cell.get_or_init(|| {
            let locale = crate::locale::parse_locale(locale);
            let mut prefs = icu_collator::CollatorPreferences::from(&locale);
            if numeric {
                prefs.numeric_ordering =
                    Some(icu_collator::preferences::CollationNumericOrdering::True);
            }
            icu_collator::Collator::try_new(prefs, Default::default()).ok()
        });
        match collator {
            Some(collator) => collator.compare(a, b),
            None => a.cmp(b),
        }
    }

    /// `a` against `b` in the plain order ([`plain_compare`]): this build has no
    /// collation tables.
    #[cfg(not(feature = "collation"))]
    pub(crate) fn compare(&self, _locale: &str, a: &str, b: &str, numeric: bool) -> Ordering {
        plain_compare(a, b, numeric)
    }
}

/// What a character is, in the order kinds sort: spaces, then punctuation and symbols,
/// then digits, then letters, as the Unicode collation orders them.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Space,
    Symbol,
    Digit,
    Letter,
}

/// One unit of a sort key: its kind first, so a number sorts among the digits.
type Unit<'a> = (Kind, Value<'a>);

/// What a unit compares by within its kind.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Value<'a> {
    Char(char),
    /// A run of digits without its leading zeros, compared by value: by length, then text.
    Number(usize, &'a str),
}

/// Whether `c` is a combining mark an accented letter decomposes to: the combining
/// diacritical blocks, which hold the accents of the Latin, Greek and Cyrillic alphabets.
fn is_accent(c: char) -> bool {
    matches!(
        c,
        '\u{0300}'..='\u{036F}'
            | '\u{1AB0}'..='\u{1AFF}'
            | '\u{1DC0}'..='\u{1DFF}'
            | '\u{20D0}'..='\u{20FF}'
            | '\u{FE20}'..='\u{FE2F}'
    )
}

fn kind(c: char) -> Kind {
    if c.is_whitespace() {
        Kind::Space
    } else if c.is_ascii_digit() {
        Kind::Digit
    } else if c.is_alphanumeric() {
        Kind::Letter
    } else {
        Kind::Symbol
    }
}

/// The letters of `text` (already decomposed), accents dropped and case folded, with runs
/// of ASCII digits as one number each when `numeric`.
fn units(text: &str, numeric: bool) -> Vec<Unit<'_>> {
    let mut units = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if numeric && c.is_ascii_digit() {
            let end = rest
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len());
            let digits = rest[..end].trim_start_matches('0');
            units.push((Kind::Digit, Value::Number(digits.len(), digits)));
            rest = &rest[end..];
            continue;
        }
        rest = &rest[c.len_utf8()..];
        if is_accent(c) {
            continue;
        }
        for lower in c.to_lowercase() {
            units.push((kind(lower), Value::Char(lower)));
        }
    }
    units
}

/// `a` against `b` without collation tables: by their letters with accents and case set
/// aside ("Émile" beside "emile", before "zoe"), spaces before punctuation before digits
/// before letters; then unaccented before accented; then lowercase before uppercase, as
/// ICU orders them. `numeric` compares runs of digits by their value.
pub fn plain_compare(a: &str, b: &str, numeric: bool) -> Ordering {
    if a == b {
        return Ordering::Equal;
    }
    let (a_text, b_text);
    let (a, b) = if a.is_ascii() && b.is_ascii() {
        (a, b)
    } else {
        let nfd = DecomposingNormalizerBorrowed::new_nfd();
        a_text = nfd.normalize(a);
        b_text = nfd.normalize(b);
        (a_text.as_ref(), b_text.as_ref())
    };
    units(a, numeric)
        .cmp(&units(b, numeric))
        // The same letters: an accent sorts after none, then a capital after its small letter.
        .then_with(|| {
            let folded = |text: &str| {
                text.chars()
                    .flat_map(char::to_lowercase)
                    .collect::<String>()
            };
            folded(a).cmp(&folded(b))
        })
        .then_with(|| {
            // Lowercase first: code points have capitals first, so compare the cases swapped.
            let swapped = |text: &str| {
                text.chars()
                    .map(|c| if c.is_lowercase() { (0, c) } else { (1, c) })
                    .collect::<Vec<_>>()
            };
            swapped(a).cmp(&swapped(b))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(mut words: Vec<&str>, numeric: bool) -> Vec<&str> {
        words.sort_by(|a, b| plain_compare(a, b, numeric));
        words
    }

    #[test]
    fn letters_sort_with_case_and_accents_set_aside() {
        assert_eq!(
            sorted(vec!["zoe", "Émile", "alpha", "Beta", "emile", "Zoë"], false),
            ["alpha", "Beta", "emile", "Émile", "zoe", "Zoë"]
        );
        // The same letters: unaccented first, then lowercase first.
        assert_eq!(plain_compare("resume", "résumé", false), Ordering::Less);
        assert_eq!(plain_compare("a", "A", false), Ordering::Less);
        assert_eq!(plain_compare("same", "same", false), Ordering::Equal);
    }

    #[test]
    fn digit_runs_compare_by_value_only_when_numeric() {
        assert_eq!(
            sorted(vec!["a10", "a2", "a1", "a02"], true),
            ["a1", "a02", "a2", "a10"]
        );
        // `localeCompare` with no options compares digit by digit.
        assert_eq!(plain_compare("10 run", "9 run", false), Ordering::Less);
        assert_eq!(plain_compare("10 run", "9 run", true), Ordering::Greater);
    }

    #[test]
    fn kinds_sort_as_the_unicode_order_has_them() {
        // A space, then punctuation, then digits, then letters.
        assert_eq!(
            sorted(vec!["ab", "a_b", "a b", "a1"], false),
            ["a b", "a_b", "a1", "ab"]
        );
    }

    #[test]
    fn greek_and_cyrillic_sort_by_their_letters() {
        assert_eq!(
            sorted(vec!["Яна", "ёлка", "Елена", "Андрей"], false),
            ["Андрей", "Елена", "ёлка", "Яна"]
        );
        assert_eq!(
            sorted(vec!["ωμέγα", "Άλφα", "βήτα"], false),
            ["Άλφα", "βήτα", "ωμέγα"]
        );
    }

    #[cfg(feature = "collation")]
    #[test]
    fn the_plain_order_agrees_with_icu_on_english() {
        let collators = Collators::default();
        let words = [
            "alpha",
            "Beta",
            "beta",
            "a2",
            "a10",
            "FTMO-01",
            "FTMO-02",
            "Darwinex-01",
            "IC-Live",
            "Vantage-Live",
            "Pepper-Demo",
            "résumé",
            "resume",
            "zoe",
            "Zoë",
            "a b",
            "ab",
        ];
        for numeric in [false, true] {
            for a in words {
                for b in words {
                    assert_eq!(
                        plain_compare(a, b, numeric),
                        collators.compare("en", a, b, numeric),
                        "{a:?} against {b:?}, numeric {numeric}"
                    );
                }
            }
        }
    }
}

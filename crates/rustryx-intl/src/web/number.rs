//! Numbers, plurals, lists and units in a browser: the page's `Intl.NumberFormat`,
//! `Intl.PluralRules` and `Intl.ListFormat`, each made once per locale and options and kept
//! in a table of the thread that uses it, as the date formatters are.

use std::cell::RefCell;
use std::collections::HashMap;

use js_sys::{Array, Object, Reflect};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

use crate::{
    DurationUnit, FractionDigits, ListStyle, ListType, NumberOptions, NumberStyle, PluralCategory,
    UnitDisplay,
};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = Intl, js_name = NumberFormat)]
    #[derive(Clone)]
    type JsNumberFormat;

    #[wasm_bindgen(catch, constructor, js_namespace = Intl, js_class = "NumberFormat")]
    fn new(locales: &JsValue, options: &Object) -> Result<JsNumberFormat, JsValue>;

    #[wasm_bindgen(catch, method)]
    fn format(this: &JsNumberFormat, value: &JsValue) -> Result<String, JsValue>;
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = Intl, js_name = PluralRules)]
    #[derive(Clone)]
    type JsPluralRules;

    #[wasm_bindgen(catch, constructor, js_namespace = Intl, js_class = "PluralRules")]
    fn new(locales: &JsValue, options: &Object) -> Result<JsPluralRules, JsValue>;

    #[wasm_bindgen(catch, method)]
    fn select(this: &JsPluralRules, value: f64) -> Result<String, JsValue>;
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = Intl, js_name = ListFormat)]
    #[derive(Clone)]
    type JsListFormat;

    #[wasm_bindgen(catch, constructor, js_namespace = Intl, js_class = "ListFormat")]
    fn new(locales: &JsValue, options: &Object) -> Result<JsListFormat, JsValue>;

    #[wasm_bindgen(catch, method)]
    fn format(this: &JsListFormat, list: &Array) -> Result<String, JsValue>;
}

/// An option's value: `Intl` reads `useGrouping: "false"` as its default, so a flag is a
/// boolean and a count a number.
#[derive(Clone, Copy)]
enum Value {
    Text(&'static str),
    Count(u8),
    Flag(bool),
}

impl Value {
    fn js(self) -> JsValue {
        match self {
            Value::Text(text) => JsValue::from_str(text),
            Value::Count(count) => JsValue::from(count),
            Value::Flag(flag) => JsValue::from_bool(flag),
        }
    }

    fn key(self) -> String {
        match self {
            Value::Text(text) => text.to_string(),
            Value::Count(count) => count.to_string(),
            Value::Flag(flag) => flag.to_string(),
        }
    }
}

type Options = [(&'static str, Value)];

thread_local! {
    /// Every object made, by kind, locale and options (`None`: `Intl` refused).
    static OBJECTS: RefCell<HashMap<String, Option<JsValue>>> = RefCell::new(HashMap::new());
}

/// An `Intl` object of a kind for a locale and options, made on first use; a locale
/// `Intl` refuses is English.
fn cached<T: JsCast + Clone>(
    kind: &str,
    locale: &str,
    options: &Options,
    make: impl Fn(&JsValue, &Object) -> Result<T, JsValue>,
) -> Option<T> {
    let mut key = format!("{kind}\u{0}{locale}");
    for (name, value) in options {
        key.push('\u{0}');
        key.push_str(name);
        key.push('=');
        key.push_str(&value.key());
    }
    if let Some(found) = OBJECTS.with(|cache| cache.borrow().get(&key).cloned()) {
        return found.map(JsCast::unchecked_into);
    }
    let object = Object::new();
    for (name, value) in options {
        let _ = Reflect::set(&object, &JsValue::from_str(name), &value.js());
    }
    let made = make(&JsValue::from_str(locale), &object)
        .or_else(|_| make(&JsValue::from_str("en"), &object))
        .ok();
    OBJECTS.with(|cache| cache.borrow_mut().insert(key, made.clone().map(Into::into)));
    made
}

/// `Intl.PluralRules` with every fraction digit counted, as the native half counts them.
pub(crate) struct PluralRules(JsPluralRules);

impl PluralRules {
    pub(crate) fn new(locale: &str, ordinal: bool) -> Option<Self> {
        let options = [
            (
                "type",
                Value::Text(if ordinal { "ordinal" } else { "cardinal" }),
            ),
            ("maximumFractionDigits", Value::Count(20)),
        ];
        cached("PluralRules", locale, &options, JsPluralRules::new).map(Self)
    }

    pub(crate) fn select(&self, value: f64) -> PluralCategory {
        match self.0.select(value).as_deref() {
            Ok("zero") => PluralCategory::Zero,
            Ok("one") => PluralCategory::One,
            Ok("two") => PluralCategory::Two,
            Ok("few") => PluralCategory::Few,
            Ok("many") => PluralCategory::Many,
            _ => PluralCategory::Other,
        }
    }
}

/// `Intl.ListFormat`.
pub(crate) struct ListFormat(JsListFormat);

impl ListFormat {
    pub(crate) fn new(locale: &str, kind: ListType, style: ListStyle) -> Option<Self> {
        let kind = match kind {
            ListType::Conjunction => "conjunction",
            ListType::Disjunction => "disjunction",
            ListType::Unit => "unit",
        };
        let style = match style {
            ListStyle::Long => "long",
            ListStyle::Short => "short",
            ListStyle::Narrow => "narrow",
        };
        let options = [("type", Value::Text(kind)), ("style", Value::Text(style))];
        cached("ListFormat", locale, &options, JsListFormat::new).map(Self)
    }

    pub(crate) fn format(&self, items: &[&str]) -> String {
        let list: Array = items.iter().map(|item| JsValue::from_str(item)).collect();
        self.0.format(&list).unwrap_or_else(|_| items.join(", "))
    }
}

/// `Intl.NumberFormat`.
pub(crate) struct NumberFormat(JsNumberFormat);

impl NumberFormat {
    pub(crate) fn new(locale: &str, options: NumberOptions) -> Option<Self> {
        let mut bag: Vec<(&'static str, Value)> = Vec::new();
        match options.style {
            NumberStyle::Decimal => {}
            NumberStyle::Percent => bag.push(("style", Value::Text("percent"))),
            NumberStyle::Unit(unit, display) => {
                bag.push(("style", Value::Text("unit")));
                bag.push((
                    "unit",
                    Value::Text(match unit {
                        DurationUnit::Hour => "hour",
                        DurationUnit::Minute => "minute",
                        DurationUnit::Second => "second",
                    }),
                ));
                bag.push((
                    "unitDisplay",
                    Value::Text(match display {
                        UnitDisplay::Long => "long",
                        UnitDisplay::Short => "short",
                        UnitDisplay::Narrow => "narrow",
                    }),
                ));
            }
        }
        if options.compact {
            bag.push(("notation", Value::Text("compact")));
        }
        if !options.grouping {
            bag.push(("useGrouping", Value::Flag(false)));
        }
        if options.minimum_integer_digits > 1 {
            bag.push((
                "minimumIntegerDigits",
                Value::Count(options.minimum_integer_digits),
            ));
        }
        match options.fraction_digits {
            // `Intl` writes a number from its shortest decimal; twenty digits keep them all.
            FractionDigits::Shortest => bag.push(("maximumFractionDigits", Value::Count(20))),
            FractionDigits::UpTo(digits) => {
                bag.push(("maximumFractionDigits", Value::Count(digits.min(20))));
            }
            FractionDigits::Exactly(digits) => {
                let digits = digits.min(20);
                bag.push(("minimumFractionDigits", Value::Count(digits)));
                bag.push(("maximumFractionDigits", Value::Count(digits)));
                bag.push(("roundingMode", Value::Text("halfEven")));
            }
        }
        cached("NumberFormat", locale, &bag, JsNumberFormat::new).map(Self)
    }

    pub(crate) fn format(&self, value: f64, power: i16) -> String {
        // A scaled number goes as an exact decimal string ("1.1e-2"); `Intl` reads one as
        // written (a browser older than that reads it as a number, which is close).
        let value = if power == 0 || !value.is_finite() {
            JsValue::from_f64(value)
        } else {
            JsValue::from_str(&format!("{value}e{power}"))
        };
        self.0.format(&value).unwrap_or_default()
    }
}

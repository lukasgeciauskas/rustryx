//! Unicode normalization, as upstream's `String.prototype.normalize`: ICU4X's natively, the
//! page's own in a browser, so a browser build links no normalization tables (about 100 KB of
//! data).

use std::borrow::Cow;

/// Canonical decomposition (`normalize('NFD')`).
pub fn nfd(text: &str) -> Cow<'_, str> {
    #[cfg(not(target_family = "wasm"))]
    {
        icu_normalizer::DecomposingNormalizerBorrowed::new_nfd().normalize(text)
    }
    #[cfg(target_family = "wasm")]
    {
        web(text, "NFD")
    }
}

/// Canonical composition (`normalize('NFC')`).
pub fn nfc(text: &str) -> Cow<'_, str> {
    #[cfg(not(target_family = "wasm"))]
    {
        icu_normalizer::ComposingNormalizerBorrowed::new_nfc().normalize(text)
    }
    #[cfg(target_family = "wasm")]
    {
        web(text, "NFC")
    }
}

/// Compatibility composition (`normalize('NFKC')`): fullwidth digits become digits, ligatures
/// letters.
pub fn nfkc(text: &str) -> Cow<'_, str> {
    #[cfg(not(target_family = "wasm"))]
    {
        icu_normalizer::ComposingNormalizerBorrowed::new_nfkc().normalize(text)
    }
    #[cfg(target_family = "wasm")]
    {
        web(text, "NFKC")
    }
}

/// The page's `String.prototype.normalize`; the text itself when nothing changed (all ASCII
/// text is in every form).
#[cfg(target_family = "wasm")]
fn web<'a>(text: &'a str, form: &str) -> Cow<'a, str> {
    if text.is_ascii() {
        return Cow::Borrowed(text);
    }
    let normalized = String::from(js_sys::JsString::from(text).normalize(form));
    if normalized == text {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(normalized)
    }
}

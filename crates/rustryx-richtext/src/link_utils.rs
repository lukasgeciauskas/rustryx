//! Link rules, upstream `linkUtils.ts` (`URL_MATCHER`, `EMAIL_MATCHER`, `sanitizeUrl`,
//! `validateUrl`; they mirror the Lexical playground's `url.ts`) and `linkEditing.ts`
//! (`toLinkHref`).
//!
//! Sanitizing is the security-critical part: only `http:`, `https:`, `mailto:` and
//! `tel:` links are written, so a paste can never produce a `javascript:`,
//! `data:` or `vbscript:` link. A URL is parsed as WHATWG's URL parser parses it
//! (upstream's `new URL`), through the `url` crate, and written back as its
//! serialization (`href`).
//!
//! The matchers follow JavaScript's regular expressions exactly: `\s` is
//! JavaScript's white space, `\b` an ASCII word boundary, and a match is the
//! leftmost one a backtracking engine finds.

use std::ops::Range;
use std::sync::LazyLock;

/// Upstream `SAFE_PROTOCOLS`: the schemes a link may carry.
const SAFE_PROTOCOLS: [&str; 4] = ["http:", "https:", "mailto:", "tel:"];

/// JavaScript's white space and line terminators, as a regex class body.
const JS_SPACE: &str = r"\t\n\x0B\x0C\r \x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}";

/// An ASCII word boundary (JavaScript's `\b` without the `u` flag).
const WORD_BOUNDARY: &str =
    r"(?:(?<=[A-Za-z0-9_])(?![A-Za-z0-9_])|(?<![A-Za-z0-9_])(?=[A-Za-z0-9_]))";

/// Upstream `URL_MATCHER`: a bare URL for AutoLink, permissive on its path and
/// query so real-world URLs link.
pub static URL_MATCHER: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    let pattern = format!(
        r"((https?://(www\.)?)|(www\.))[-a-zA-Z0-9@:%._+~#=]{{1,256}}\.[a-zA-Z0-9()]{{1,6}}{WORD_BOUNDARY}([-a-zA-Z0-9()@:%_+.~#?&/=]*)"
    );
    fancy_regex::Regex::new(&pattern).expect("URL_MATCHER is valid")
});

/// Upstream `EMAIL_MATCHER`: a bare email address for AutoLink. An unquoted local
/// part starts only at the text's start, after white space, or after one of
/// `<>()[]\,;:@"`; a quoted one ends at the next quote or line break.
pub static EMAIL_MATCHER: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    let pattern = format!(
        r#"((?<![^<>()\[\]\\,;:{s}@"])[^<>()\[\]\\.,;:{s}@"]+(\.[^<>()\[\]\\.,;:{s}@"]+)*|("[^"\r\n]+"))@((\[[0-9]{{1,3}}\.[0-9]{{1,3}}\.[0-9]{{1,3}}\.[0-9]{{1,3}}\])|(([a-zA-Z\-0-9]+\.)+[a-zA-Z]{{2,}}))"#,
        s = JS_SPACE
    );
    fancy_regex::Regex::new(&pattern).expect("EMAIL_MATCHER is valid")
});

/// Upstream `HAS_SCHEME`: a scheme prefix like `https:` or `mailto:`.
static HAS_SCHEME: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"(?i)^[a-z][a-z0-9+.-]*:").expect("HAS_SCHEME is valid"));

/// Upstream `HOST_WITH_PORT`: a host with a port, which also looks like a scheme
/// (`example.com:`). The host needs a dot or is `localhost`, so `tel:911` keeps its
/// scheme.
static HOST_WITH_PORT: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?i)^(?:localhost|[a-z0-9-]+(?:\.[a-z0-9-]+)+):[0-9]{1,5}(?:[/?#]|$)")
        .expect("HOST_WITH_PORT is valid")
});

/// What a link matcher found (Lexical's `LinkMatcherResult`): where, the text
/// matched, and the URL the link gets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkMatch {
    /// The match's byte range in the text.
    pub range: Range<usize>,
    /// The text matched.
    pub text: String,
    /// The link's destination.
    pub url: String,
}

/// The first bare URL in `text` (upstream's AutoLink URL matcher, its URL passed
/// through [sanitize_url]).
pub fn match_url(text: &str) -> Option<LinkMatch> {
    let found = URL_MATCHER.find(text).ok().flatten()?;
    Some(LinkMatch {
        range: found.range(),
        text: found.as_str().to_string(),
        url: sanitize_url(found.as_str()),
    })
}

/// The first bare email address in `text` (upstream's AutoLink email matcher, a
/// `mailto:` link).
pub fn match_email(text: &str) -> Option<LinkMatch> {
    let found = EMAIL_MATCHER.find(text).ok().flatten()?;
    Some(LinkMatch {
        range: found.range(),
        text: found.as_str().to_string(),
        url: format!("mailto:{}", found.as_str()),
    })
}

/// JavaScript's `String.prototype.trim`.
fn trim_js(text: &str) -> &str {
    text.trim_matches(|c: char| {
        matches!(
            c,
            '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
                ..='\u{200a}'
                    | '\u{2028}'
                    | '\u{2029}'
                    | '\u{202f}'
                    | '\u{205f}'
                    | '\u{3000}'
                    | '\u{feff}'
        )
    })
}

/// Upstream `withDefaultScheme`: a bare host gets `https://` so it parses as absolute.
fn with_default_scheme(url: &str) -> std::borrow::Cow<'_, str> {
    if HAS_SCHEME.is_match(url) && !HOST_WITH_PORT.is_match(url) {
        url.into()
    } else {
        format!("https://{url}").into()
    }
}

/// The URL as WHATWG's parser reads it, when it parses and its scheme is safe.
fn parse_safe(url: &str) -> Option<url::Url> {
    let trimmed = trim_js(url);
    if trimmed.is_empty() {
        return None;
    }
    let parsed = url::Url::parse(&with_default_scheme(trimmed)).ok()?;
    let protocol = format!("{}:", parsed.scheme()).to_lowercase();
    SAFE_PROTOCOLS
        .contains(&protocol.as_str())
        .then_some(parsed)
}

/// Upstream `sanitizeUrl`: a safe href for `url`, or `about:blank` when it does not
/// parse or names a disallowed scheme. A scheme-less `example.com` is
/// `https://example.com/`. Use it before writing any entered address into a link.
pub fn sanitize_url(url: &str) -> String {
    match parse_safe(url) {
        Some(parsed) => parsed.as_str().to_string(),
        None => "about:blank".to_string(),
    }
}

/// Upstream `validateUrl`: whether `url` is a well-formed, safe (http, https,
/// mailto, tel) URL; it shares [sanitize_url]'s allowlist, so the two never
/// disagree.
pub fn validate_url(url: &str) -> bool {
    parse_safe(url).is_some()
}

/// Upstream `toLinkHref` (`linkEditing.ts`): the address an entry becomes under the
/// link rules, or `None` when they refuse it.
pub fn to_link_href(entered: &str) -> Option<String> {
    let href = sanitize_url(trim_js(entered));
    (href != "about:blank").then_some(href)
}

#[cfg(test)]
#[path = "surface/link_utils_tests.rs"]
mod tests;

//! Regular expressions in JavaScript's syntax and with its meaning, for the patterns
//! upstream Astryx writes as `RegExp`s: Markdown's parser and text transforms, the
//! Markdown plugins, CodeBlock's grammars.
//!
//! A [`Pattern`] is a JavaScript source and its flags, as `new RegExp(source, flags)`
//! takes them. Natively it is translated into [fancy-regex](https://docs.rs/fancy-regex)'s
//! dialect with JavaScript's meanings kept: `\w`, `\d`, `\b` and `\B` are ASCII, `\s` is
//! JavaScript's white space and line terminators, `.` stops at every line terminator. In
//! a browser the page's own `RegExp` runs it as written, so a web build links no regex
//! engine of its own (about 230 KB of the download).
//!
//! Positions are byte offsets into the `&str` searched, as Rust's own regex crates give.
//! A search from a position sees the text before it, as a global `RegExp`'s `exec` from
//! its `lastIndex` does (lookbehinds and `\b` look back). Iterators advance past an empty
//! match by one character, as `String.prototype.matchAll` does.
//!
//! ```
//! use rustryx_regex::Pattern;
//!
//! let issue = Pattern::new(r"#(\d+)").unwrap();
//! let found = issue.captures("see #42").unwrap();
//! assert_eq!(&found[1], "42");
//! assert_eq!(found.get(0).unwrap().start(), 4);
//!
//! let slug = Pattern::with_flags(r"[^\p{Letter}\p{Number}]+", "u").unwrap();
//! assert_eq!(slug.replace_all("Hello, world", "-"), "Hello-world");
//! ```
//!
//! A text searched many times (a tokenizer's rules over one source) is prepared once as a
//! [`Text`]: in a browser that is one copy into a JavaScript string instead of one a search.

#![deny(missing_docs)]

use std::borrow::Cow;
use std::fmt;
use std::ops::{Index, Range};
use std::sync::Arc;

mod syntax;

#[cfg(not(target_family = "wasm"))]
mod native;
#[cfg(not(target_family = "wasm"))]
use native as engine;

#[cfg(target_family = "wasm")]
mod web;
#[cfg(target_family = "wasm")]
use web as engine;

#[cfg(test)]
mod tests;

pub use syntax::escape;

/// Why a pattern did not compile: its flags, or a syntax the engine rejects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    message: String,
}

impl Error {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Error {
            message: message.into(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

struct Inner {
    source: Box<str>,
    flags: Box<str>,
    parsed: syntax::Flags,
    /// Each group's name, group 0 first (always `None`).
    names: Box<[Option<Box<str>>]>,
    engine: engine::Compiled,
}

/// A compiled regular expression in JavaScript's syntax (`new RegExp(source, flags)`).
///
/// Cloning is cheap: clones share the compiled engine. A pattern is `Send` and `Sync`, so
/// it can live in a `static` (`LazyLock<Pattern>`).
#[derive(Clone)]
pub struct Pattern {
    inner: Arc<Inner>,
}

impl Pattern {
    /// A pattern with no flags (`/source/`).
    pub fn new(source: &str) -> Result<Self, Error> {
        Self::with_flags(source, "")
    }

    /// A pattern with JavaScript's flags: `i` (ignore case), `m` (`^` and `$` at line
    /// ends), `s` (`.` matches line terminators), `u` (Unicode: `\p{…}`, `\u{…}`) and `y`
    /// (sticky: a match must start where the search does). `g` and `d` are accepted and
    /// change nothing: every search here is global, and group positions are always given.
    pub fn with_flags(source: &str, flags: &str) -> Result<Self, Error> {
        let parsed = syntax::Flags::parse(flags)?;
        let engine = engine::Compiled::new(source, &parsed)
            .map_err(|e| Error::new(format!("/{source}/{flags}: {e}")))?;
        Ok(Pattern {
            inner: Arc::new(Inner {
                source: source.into(),
                flags: flags.into(),
                parsed,
                names: syntax::group_names(source).into_boxed_slice(),
                engine,
            }),
        })
    }

    /// The pattern as written (`RegExp.prototype.source`).
    pub fn source(&self) -> &str {
        &self.inner.source
    }

    /// The flags as written.
    pub fn flags(&self) -> &str {
        &self.inner.flags
    }

    /// Whether the `i` flag is set (`RegExp.prototype.ignoreCase`).
    pub fn ignore_case(&self) -> bool {
        self.inner.parsed.ignore_case
    }

    /// The number of groups, the whole match (group 0) included.
    pub fn captures_len(&self) -> usize {
        self.inner.names.len()
    }

    /// Each group's name, group 0 first; `None` for a group without one.
    pub fn capture_names(&self) -> impl Iterator<Item = Option<&str>> {
        self.inner.names.iter().map(|n| n.as_deref())
    }

    /// Whether the pattern matches anywhere in `text` (`RegExp.prototype.test`).
    pub fn is_match<'t>(&self, text: impl Haystack<'t>) -> bool {
        self.find(text).is_some()
    }

    /// The first match.
    pub fn find<'t>(&self, text: impl Haystack<'t>) -> Option<Match<'t>> {
        self.find_at(text, 0)
    }

    /// The first match that starts at or after byte `start`, the text before it in view
    /// (a global `RegExp`'s `exec` from `lastIndex`). With the `y` flag, only a match that
    /// starts at `start`.
    pub fn find_at<'t>(&self, text: impl Haystack<'t>, start: usize) -> Option<Match<'t>> {
        self.find_in(&text.into_text(), start)
    }

    /// The groups of the first match.
    pub fn captures<'t>(&self, text: impl Haystack<'t>) -> Option<Captures<'t>> {
        self.captures_at(text, 0)
    }

    /// The groups of the first match that starts at or after byte `start` (see
    /// [`Pattern::find_at`]).
    pub fn captures_at<'t>(&self, text: impl Haystack<'t>, start: usize) -> Option<Captures<'t>> {
        self.captures_in(&text.into_text(), start)
    }

    /// Every match, from the start (`String.prototype.matchAll`).
    pub fn find_iter<'p, 't>(&'p self, text: impl Haystack<'t>) -> FindIter<'p, 't> {
        FindIter {
            pattern: self,
            text: text.into_text(),
            next: 0,
        }
    }

    /// Every match's groups, from the start (`String.prototype.matchAll`).
    pub fn captures_iter<'p, 't>(&'p self, text: impl Haystack<'t>) -> CapturesIter<'p, 't> {
        CapturesIter {
            pattern: self,
            text: text.into_text(),
            next: 0,
        }
    }

    /// `text` with every match replaced by `replacement`, read as
    /// `String.prototype.replaceAll` reads it: `$&` is the match, `$1` to `$99` and
    /// `$<name>` its groups, ``$` `` and `$'` the text before and after it, `$$` a `$`.
    pub fn replace_all<'t>(&self, text: &'t str, replacement: &str) -> Cow<'t, str> {
        self.replace_all_with(text, |captures| {
            let mut out = String::new();
            captures.expand(replacement, &mut out);
            out
        })
    }

    /// `text` with every match replaced by what `replace` returns for it.
    pub fn replace_all_with<'t>(
        &self,
        text: &'t str,
        mut replace: impl FnMut(&Captures<'t>) -> String,
    ) -> Cow<'t, str> {
        let mut out = String::new();
        let mut cursor = 0;
        let mut matched = false;
        for captures in self.captures_iter(text) {
            let whole = captures.get(0).expect("a match has group 0");
            out.push_str(&text[cursor..whole.start()]);
            out.push_str(&replace(&captures));
            cursor = whole.end();
            matched = true;
        }
        if !matched {
            return Cow::Borrowed(text);
        }
        out.push_str(&text[cursor..]);
        Cow::Owned(out)
    }

    fn find_in<'t>(&self, text: &Text<'t>, start: usize) -> Option<Match<'t>> {
        let start = text.boundary_at_or_after(start)?;
        let (s, e) = self.inner.engine.find(text, start)?;
        if self.inner.parsed.sticky && s != start {
            return None;
        }
        Some(Match {
            text: text.text,
            start: s,
            end: e,
        })
    }

    fn captures_in<'t>(&self, text: &Text<'t>, start: usize) -> Option<Captures<'t>> {
        let start = text.boundary_at_or_after(start)?;
        let mut spans = Vec::with_capacity(self.inner.names.len());
        if !self.inner.engine.captures(text, start, &mut spans) {
            return None;
        }
        if self.inner.parsed.sticky
            && spans.first().copied().flatten().map(|(s, _)| s) != Some(start)
        {
            return None;
        }
        Some(Captures {
            text: text.text,
            spans,
            pattern: self.clone(),
        })
    }
}

impl fmt::Debug for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "/{}/{}", self.inner.source, self.inner.flags)
    }
}

impl fmt::Display for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

impl PartialEq for Pattern {
    /// The same source and flags.
    fn eq(&self, other: &Self) -> bool {
        self.inner.source == other.inner.source && self.inner.flags == other.inner.flags
    }
}

impl Eq for Pattern {}

/// A text prepared for many searches. Natively it is the `&str` itself; in a browser it
/// also holds the text as a JavaScript string and the map between its UTF-16 positions
/// and the `&str`'s bytes, made once instead of on every search.
#[derive(Clone)]
pub struct Text<'t> {
    text: &'t str,
    #[cfg(target_family = "wasm")]
    web: std::rc::Rc<web::Prepared>,
}

impl<'t> Text<'t> {
    /// Prepares `text`.
    pub fn new(text: &'t str) -> Self {
        Text {
            text,
            #[cfg(target_family = "wasm")]
            web: std::rc::Rc::new(web::Prepared::new(text)),
        }
    }

    /// The text.
    pub fn as_str(&self) -> &'t str {
        self.text
    }

    /// `index`, or the next character boundary after it; `None` past the end.
    fn boundary_at_or_after(&self, mut index: usize) -> Option<usize> {
        if index > self.text.len() {
            return None;
        }
        while !self.text.is_char_boundary(index) {
            index += 1;
        }
        Some(index)
    }

    /// Where a global search goes on after a match ending at `end`: `end`, or one
    /// character on when the match was empty (`AdvanceStringIndex`).
    fn next_search(&self, start: usize, end: usize) -> usize {
        if end > start {
            end
        } else {
            end + self.text[end..].chars().next().map_or(1, char::len_utf8)
        }
    }
}

impl fmt::Debug for Text<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Text").field(&self.text).finish()
    }
}

/// What a search runs over: a `&str`, a `&String` or a prepared [`Text`].
pub trait Haystack<'t> {
    /// The text, prepared.
    fn into_text(self) -> Text<'t>;
}

impl<'t> Haystack<'t> for &'t str {
    fn into_text(self) -> Text<'t> {
        Text::new(self)
    }
}

impl<'t> Haystack<'t> for &&'t str {
    fn into_text(self) -> Text<'t> {
        Text::new(self)
    }
}

impl<'t> Haystack<'t> for &'t String {
    fn into_text(self) -> Text<'t> {
        Text::new(self)
    }
}

impl<'t> Haystack<'t> for Text<'t> {
    fn into_text(self) -> Text<'t> {
        self
    }
}

impl<'t> Haystack<'t> for &Text<'t> {
    fn into_text(self) -> Text<'t> {
        self.clone()
    }
}

/// One match: where it is in the text searched, and its text.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Match<'t> {
    text: &'t str,
    start: usize,
    end: usize,
}

impl<'t> Match<'t> {
    /// Its first byte.
    pub fn start(&self) -> usize {
        self.start
    }

    /// The byte after its last.
    pub fn end(&self) -> usize {
        self.end
    }

    /// Its bytes in the text searched.
    pub fn range(&self) -> Range<usize> {
        self.start..self.end
    }

    /// Whether it is empty.
    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }

    /// Its length in bytes.
    pub fn len(&self) -> usize {
        self.end - self.start
    }

    /// The matched text.
    pub fn as_str(&self) -> &'t str {
        &self.text[self.start..self.end]
    }
}

impl fmt::Debug for Match<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Match")
            .field("start", &self.start)
            .field("end", &self.end)
            .field("text", &self.as_str())
            .finish()
    }
}

/// A match's groups (JavaScript's match array): group 0 is the whole match, and a group
/// that took no part is `None`.
#[derive(Clone)]
pub struct Captures<'t> {
    text: &'t str,
    spans: Vec<Option<(usize, usize)>>,
    pattern: Pattern,
}

impl<'t> Captures<'t> {
    /// Group `i`, if it took part.
    pub fn get(&self, i: usize) -> Option<Match<'t>> {
        let (start, end) = self.spans.get(i).copied().flatten()?;
        Some(Match {
            text: self.text,
            start,
            end,
        })
    }

    /// The group named `name` (`(?<name>…)`), if it took part.
    pub fn name(&self, name: &str) -> Option<Match<'t>> {
        let i = self
            .pattern
            .inner
            .names
            .iter()
            .position(|n| n.as_deref() == Some(name))?;
        self.get(i)
    }

    /// The number of groups, the whole match included.
    pub fn len(&self) -> usize {
        self.spans.len()
    }

    /// Whether there are no groups (never, for a match).
    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    /// Each group in order, `None` for one that took no part.
    pub fn iter(&self) -> impl Iterator<Item = Option<Match<'t>>> + '_ {
        (0..self.spans.len()).map(|i| self.get(i))
    }

    /// The text that was searched.
    pub fn haystack(&self) -> &'t str {
        self.text
    }

    /// `replacement` with its `$` forms filled from this match (`GetSubstitution`),
    /// appended to `out`.
    pub fn expand(&self, replacement: &str, out: &mut String) {
        let whole = self.get(0).expect("a match has group 0");
        let has_names = self.pattern.inner.names.iter().any(Option::is_some);
        let bytes = replacement.as_bytes();
        let mut i = 0;
        let mut literal = 0;
        while i < bytes.len() {
            if bytes[i] != b'$' || i + 1 >= bytes.len() {
                i += 1;
                continue;
            }
            let (consumed, piece): (usize, Option<&str>) = match bytes[i + 1] {
                b'$' => (2, Some("$")),
                b'&' => (2, Some(whole.as_str())),
                b'\x60' => (2, Some(&self.text[..whole.start()])),
                b'\'' => (2, Some(&self.text[whole.end()..])),
                b'0'..=b'9' => {
                    let one = usize::from(bytes[i + 1] - b'0');
                    let two = bytes
                        .get(i + 2)
                        .filter(|b| b.is_ascii_digit())
                        .map(|b| one * 10 + usize::from(b - b'0'));
                    match two {
                        Some(n) if (1..self.spans.len()).contains(&n) => {
                            (3, Some(self.get(n).map_or("", |m| m.as_str())))
                        }
                        _ if (1..self.spans.len()).contains(&one) => {
                            (2, Some(self.get(one).map_or("", |m| m.as_str())))
                        }
                        _ => (0, None),
                    }
                }
                b'<' if has_names => match replacement[i + 2..].find('>') {
                    Some(close) => {
                        let name = &replacement[i + 2..i + 2 + close];
                        (close + 3, Some(self.name(name).map_or("", |m| m.as_str())))
                    }
                    None => (0, None),
                },
                _ => (0, None),
            };
            match piece {
                Some(piece) => {
                    out.push_str(&replacement[literal..i]);
                    out.push_str(piece);
                    i += consumed;
                    literal = i;
                }
                None => i += 1,
            }
        }
        out.push_str(&replacement[literal..]);
    }
}

impl<'t> Index<usize> for Captures<'t> {
    type Output = str;

    /// Group `i`'s text. Panics when it took no part; [`Captures::get`] does not.
    fn index(&self, i: usize) -> &str {
        self.get(i)
            .unwrap_or_else(|| panic!("group {i} took no part in the match"))
            .as_str()
    }
}

impl<'t> Index<&str> for Captures<'t> {
    type Output = str;

    /// The named group's text. Panics when it took no part; [`Captures::name`] does not.
    fn index(&self, name: &str) -> &str {
        self.name(name)
            .unwrap_or_else(|| panic!("group {name} took no part in the match"))
            .as_str()
    }
}

impl fmt::Debug for Captures<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.iter().map(|m| m.map(|m| m.as_str())))
            .finish()
    }
}

/// Every match of a pattern, from [`Pattern::find_iter`].
pub struct FindIter<'p, 't> {
    pattern: &'p Pattern,
    text: Text<'t>,
    next: usize,
}

impl<'t> Iterator for FindIter<'_, 't> {
    type Item = Match<'t>;

    fn next(&mut self) -> Option<Match<'t>> {
        let Some(found) = self.pattern.find_in(&self.text, self.next) else {
            self.next = usize::MAX;
            return None;
        };
        self.next = self.text.next_search(found.start, found.end);
        Some(found)
    }
}

impl std::iter::FusedIterator for FindIter<'_, '_> {}

/// Every match's groups, from [`Pattern::captures_iter`].
pub struct CapturesIter<'p, 't> {
    pattern: &'p Pattern,
    text: Text<'t>,
    next: usize,
}

impl<'t> Iterator for CapturesIter<'_, 't> {
    type Item = Captures<'t>;

    fn next(&mut self) -> Option<Captures<'t>> {
        let Some(found) = self.pattern.captures_in(&self.text, self.next) else {
            self.next = usize::MAX;
            return None;
        };
        let (start, end) = found.spans[0].expect("a match has group 0");
        self.next = self.text.next_search(start, end);
        Some(found)
    }
}

impl std::iter::FusedIterator for CapturesIter<'_, '_> {}

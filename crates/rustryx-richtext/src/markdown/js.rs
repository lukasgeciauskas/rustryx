//! The JavaScript semantics the Markdown layer relies on: regular expressions
//! written in JavaScript's syntax and run with its meaning of \s, \d, \w and
//! . (ECMAScript, without the u flag), match arrays shaped like
//! RegExpMatchArray, and the string helpers (trim, whitespace) whose
//! JavaScript definitions differ from Rust's.
//!
//! Offsets are UTF-8 byte offsets throughout; upstream's are UTF-16 units.
//! Every pattern here matches whole characters, so a match starts and ends at
//! the same characters it would in JavaScript.

use std::fmt;

/// The inside of a character class matching JavaScript's \s (ECMAScript
/// WhiteSpace and LineTerminator).
pub const WHITESPACE_CLASS: &str =
    r"\t\n\x0B\x0C\r \xA0\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}";

/// Whether c is whitespace to JavaScript: what \s matches and trim() removes.
/// Unlike char::is_whitespace, it takes U+FEFF and leaves U+0085.
pub fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{B}' | '\u{C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// s.trim().
pub fn trim(s: &str) -> &str {
    s.trim_matches(is_js_whitespace)
}

/// s.trimStart().
pub fn trim_start(s: &str) -> &str {
    s.trim_start_matches(is_js_whitespace)
}

/// s.trimEnd().
pub fn trim_end(s: &str) -> &str {
    s.trim_end_matches(is_js_whitespace)
}

/// /\s/.test(s): whether s holds any JavaScript whitespace.
pub fn has_whitespace(s: &str) -> bool {
    s.chars().any(is_js_whitespace)
}

/// /\S/.test(s): whether s holds any character that is not whitespace.
pub fn has_non_whitespace(s: &str) -> bool {
    s.chars().any(|c| !is_js_whitespace(c))
}

/// The character that ends just before byte index, if any.
pub fn char_before(text: &str, index: usize) -> Option<char> {
    text.get(..index)?.chars().next_back()
}

/// The character that starts at byte index, if any.
pub fn char_at(text: &str, index: usize) -> Option<char> {
    text.get(index..)?.chars().next()
}

/// String(n): a number as JavaScript writes it.
pub fn number_to_string(n: f64) -> String {
    rustryx_theme::authoring::js::js_number_to_string(n)
}

/// Number(digits) for a run of ASCII digits: the nearest double, as
/// JavaScript reads it.
pub fn digits_to_number(digits: &str) -> f64 {
    digits.parse::<f64>().unwrap_or(f64::NAN)
}

/// Translates a JavaScript pattern (no u flag) into the syntax fancy-regex
/// reads with the same meaning: \s, \S, \d, \D, \w, \W and . take their
/// JavaScript sets, \uXXXX becomes \x{XXXX}, and an escaped / is a /. The s
/// flag lets . match line terminators; the i flag is passed through as (?i).
pub fn translate_pattern(pattern: &str, flags: &str) -> String {
    let dot_all = flags.contains('s');
    let mut out = String::with_capacity(pattern.len() + 16);
    if flags.contains('i') {
        out.push_str("(?i)");
    }
    let chars: Vec<char> = pattern.chars().collect();
    let mut i = 0;
    let mut in_class = false;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && i + 1 < chars.len() {
            let n = chars[i + 1];
            i += 2;
            match n {
                's' => {
                    if in_class {
                        out.push_str(WHITESPACE_CLASS);
                    } else {
                        out.push('[');
                        out.push_str(WHITESPACE_CLASS);
                        out.push(']');
                    }
                }
                'S' => {
                    out.push_str("[^");
                    out.push_str(WHITESPACE_CLASS);
                    out.push(']');
                }
                'd' => out.push_str(if in_class { "0-9" } else { "[0-9]" }),
                'D' => out.push_str("[^0-9]"),
                'w' => out.push_str(if in_class {
                    "A-Za-z0-9_"
                } else {
                    "[A-Za-z0-9_]"
                }),
                'W' => out.push_str("[^A-Za-z0-9_]"),
                '/' => out.push('/'),
                'u' if i + 4 <= chars.len()
                    && chars[i..i + 4].iter().all(|c| c.is_ascii_hexdigit()) =>
                {
                    out.push_str("\\x{");
                    out.extend(&chars[i..i + 4]);
                    out.push('}');
                    i += 4;
                }
                _ => {
                    out.push('\\');
                    out.push(n);
                }
            }
            continue;
        }
        if in_class {
            if c == ']' {
                in_class = false;
            } else if c == '[' {
                // A literal [ inside a JavaScript class; Rust would read a
                // nested class.
                out.push_str("\\[");
                i += 1;
                continue;
            } else if c == '&' || c == '~' || c == '-' && chars.get(i + 1) == Some(&'-') {
                // Rust reads && and ~~ and -- as class set operations.
                out.push('\\');
                out.push(c);
                i += 1;
                continue;
            }
            out.push(c);
            i += 1;
            continue;
        }
        match c {
            '[' => {
                in_class = true;
                out.push('[');
                // A leading ] or ^] is literal in Rust but not in JavaScript,
                // where [] matches nothing; patterns here never use either.
                if chars.get(i + 1) == Some(&'^') {
                    out.push('^');
                    i += 1;
                }
            }
            '.' => {
                if dot_all {
                    out.push_str("(?s:.)");
                } else {
                    out.push_str(r"[^\n\r\x{2028}\x{2029}]");
                }
            }
            _ => out.push(c),
        }
        i += 1;
    }
    out
}

/// A regular expression written in JavaScript's syntax, matched with its
/// meaning (see [translate_pattern]).
#[derive(Clone)]
pub struct JsRegex {
    source: String,
    flags: String,
    regex: fancy_regex::Regex,
}

impl fmt::Debug for JsRegex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "/{}/{}", self.source, self.flags)
    }
}

/// One match, shaped like JavaScript's RegExpMatchArray: the whole match and
/// each group (None when it took no part), where the match starts, and the
/// text it was found in.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct MatchArray {
    /// match[0], match[1], ...: None for a group that did not participate.
    pub groups: Vec<Option<String>>,
    /// match.index, a byte offset into input.
    pub index: usize,
    /// match.input.
    pub input: String,
}

impl MatchArray {
    /// A match array from its parts (used where upstream builds one by hand).
    pub fn new(groups: Vec<Option<String>>, index: usize, input: &str) -> Self {
        Self {
            groups,
            index,
            input: input.to_string(),
        }
    }

    /// match[i] when the group took part.
    pub fn get(&self, i: usize) -> Option<&str> {
        self.groups.get(i).and_then(|g| g.as_deref())
    }

    /// match[i], or "" when it took no part (what upstream's match[i] || ''
    /// reads).
    pub fn at(&self, i: usize) -> &str {
        self.get(i).unwrap_or("")
    }

    /// match[0].
    pub fn full(&self) -> &str {
        self.at(0)
    }

    /// The byte offset just after the match.
    pub fn end(&self) -> usize {
        self.index + self.full().len()
    }

    /// match.length.
    pub fn len(&self) -> usize {
        self.groups.len()
    }

    /// Whether the array is empty (never, for a real match).
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }
}

impl JsRegex {
    /// Compiles a JavaScript pattern with no flags. Panics on a pattern the
    /// translation cannot compile (patterns are fixed in code).
    pub fn new(source: &str) -> Self {
        Self::with_flags(source, "")
    }

    /// Compiles a JavaScript pattern with flags ("s" and "i" change matching;
    /// "g" and "y" are recorded for [JsRegex::flags]).
    pub fn with_flags(source: &str, flags: &str) -> Self {
        Self::try_with_flags(source, flags)
            .unwrap_or_else(|e| panic!("bad pattern /{source}/: {e}"))
    }

    /// Compiles a JavaScript pattern, or says why it cannot.
    pub fn try_with_flags(source: &str, flags: &str) -> Result<Self, String> {
        let translated = translate_pattern(source, flags);
        let regex = fancy_regex::RegexBuilder::new(&translated)
            .backtrack_limit(100_000_000)
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            source: source.to_string(),
            flags: flags.to_string(),
            regex,
        })
    }

    /// The pattern as written (RegExp.source).
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The flags as written (RegExp.flags).
    pub fn flags(&self) -> &str {
        &self.flags
    }

    /// regex.test(text).
    pub fn test(&self, text: &str) -> bool {
        self.regex.is_match(text).unwrap_or(false)
    }

    /// text.match(regex) (no g flag): the first match.
    pub fn exec(&self, text: &str) -> Option<MatchArray> {
        self.exec_at(text, 0)
    }

    /// The first match starting at or after byte pos (a global regex's exec
    /// with lastIndex = pos).
    pub fn exec_at(&self, text: &str, pos: usize) -> Option<MatchArray> {
        let caps = self.regex.captures_from_pos(text, pos).ok()??;
        let whole = caps.get(0)?;
        let groups = (0..caps.len())
            .map(|i| caps.get(i).map(|m| m.as_str().to_string()))
            .collect();
        Some(MatchArray {
            groups,
            index: whole.start(),
            input: text.to_string(),
        })
    }

    /// A sticky match: only one that starts exactly at pos.
    pub fn exec_sticky(&self, text: &str, pos: usize) -> Option<MatchArray> {
        self.exec_at(text, pos).filter(|m| m.index == pos)
    }

    /// Every match, as text.match(globalRegex) or matchAll finds them: each
    /// search starts where the last match ended (one character on after an
    /// empty match).
    pub fn find_all(&self, text: &str) -> Vec<MatchArray> {
        let mut out = Vec::new();
        let mut pos = 0;
        while pos <= text.len() {
            let Some(m) = self.exec_at(text, pos) else {
                break;
            };
            let end = m.end();
            pos = if end == m.index {
                end + char_at(text, end).map_or(1, char::len_utf8)
            } else {
                end
            };
            out.push(m);
        }
        out
    }

    /// text.replace(globalRegex, fn): every match replaced by what f returns.
    pub fn replace_all_with(&self, text: &str, mut f: impl FnMut(&MatchArray) -> String) -> String {
        let mut out = String::with_capacity(text.len());
        let mut copied = 0;
        for m in self.find_all(text) {
            out.push_str(&text[copied..m.index]);
            out.push_str(&f(&m));
            copied = m.end();
        }
        out.push_str(&text[copied..]);
        out
    }

    /// text.replace(regex, fn) without the g flag: the first match only.
    pub fn replace_first_with(&self, text: &str, f: impl FnOnce(&MatchArray) -> String) -> String {
        match self.exec(text) {
            Some(m) => {
                let mut out = String::with_capacity(text.len());
                out.push_str(&text[..m.index]);
                out.push_str(&f(&m));
                out.push_str(&text[m.end()..]);
                out
            }
            None => text.to_string(),
        }
    }
}

thread_local! {
    static CACHE: std::cell::RefCell<std::collections::HashMap<String, JsRegex>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// new RegExp(pattern) for a pattern built at run time, compiled once per
/// thread and kept (upstream builds fence-closing patterns per line).
pub fn cached(pattern: &str) -> JsRegex {
    try_cached(pattern).unwrap_or_else(|| panic!("bad pattern /{pattern}/"))
}

/// [cached], or None for a pattern that does not compile.
pub fn try_cached(pattern: &str) -> Option<JsRegex> {
    CACHE.with(|cache| {
        if let Some(regex) = cache.borrow().get(pattern) {
            return Some(regex.clone());
        }
        let regex = JsRegex::try_with_flags(pattern, "").ok()?;
        let mut cache = cache.borrow_mut();
        if cache.len() > 4096 {
            cache.clear();
        }
        cache.insert(pattern.to_string(), regex.clone());
        Some(regex)
    })
}

/// Lazily compiled [JsRegex] statics.
macro_rules! js_regex {
    ($name:ident, $pattern:expr) => {
        static $name: std::sync::LazyLock<$crate::markdown::js::JsRegex> =
            std::sync::LazyLock::new(|| $crate::markdown::js::JsRegex::new($pattern));
    };
    ($name:ident, $pattern:expr, $flags:expr) => {
        static $name: std::sync::LazyLock<$crate::markdown::js::JsRegex> =
            std::sync::LazyLock::new(|| {
                $crate::markdown::js::JsRegex::with_flags($pattern, $flags)
            });
    };
}
pub(crate) use js_regex;

/// UTF-16 length of s (JavaScript's .length).
pub fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_classes_and_dot() {
        let r = JsRegex::new(r"^(\s*)(.*?)(\s*)$");
        let m = r.exec("  a b \u{FEFF}").unwrap();
        assert_eq!(m.at(1), "  ");
        assert_eq!(m.at(2), "a b");
        assert_eq!(m.at(3), " \u{FEFF}");
        assert!(!JsRegex::new(r"\s").test("\u{85}"));
        assert!(JsRegex::new(r"[^\s()\\]").test("a"));
        assert!(!JsRegex::new(r"^[^\s()\\]$").test("\u{3000}"));
        let never = JsRegex::new("(?!)");
        assert!(!never.test("abc"));
        let back = JsRegex::new(r"^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$");
        assert!(back.test("* * *"));
        assert!(!back.test("* - *"));
        let la = JsRegex::new(r"&(?=#\d+;)");
        assert_eq!(
            la.replace_all_with("&#38; &amp;", |_| "X".into()),
            "X#38; &amp;"
        );
        assert!(JsRegex::new(r"[\[\]]").test("["));
        assert!(JsRegex::new(r"[[\]]").test("["));
        assert!(JsRegex::new(r"^[!-/:-@[-\x60{-~]$").test("["));
    }
}

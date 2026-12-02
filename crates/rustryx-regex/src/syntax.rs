//! What both engines share: the flags, the groups' names, `escape`, and natively the
//! translation into fancy-regex's dialect.

use crate::Error;

/// A pattern's flags, as `RegExp` reads them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Flags {
    pub ignore_case: bool,
    pub multiline: bool,
    pub dot_all: bool,
    pub unicode: bool,
    pub sticky: bool,
}

impl Flags {
    /// The flags `d`, `g`, `i`, `m`, `s`, `u` and `y`, each at most once, as `RegExp`
    /// allows them. `v` (Unicode sets) has no native form.
    pub fn parse(flags: &str) -> Result<Self, Error> {
        let mut parsed = Flags::default();
        let mut seen = String::new();
        for flag in flags.chars() {
            if seen.contains(flag) {
                return Err(Error::new(format!("the flag {flag} is given twice")));
            }
            seen.push(flag);
            match flag {
                'i' => parsed.ignore_case = true,
                'm' => parsed.multiline = true,
                's' => parsed.dot_all = true,
                'u' => parsed.unicode = true,
                'y' => parsed.sticky = true,
                'd' | 'g' => {}
                other => return Err(Error::new(format!("the flag {other} is not supported"))),
            }
        }
        Ok(parsed)
    }

    /// The flags as `RegExp` takes them, `extra` appended.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub fn for_regexp(&self, extra: &str) -> String {
        let mut out = String::new();
        for (on, flag) in [
            (self.ignore_case, 'i'),
            (self.multiline, 'm'),
            (self.dot_all, 's'),
            (self.unicode, 'u'),
            (self.sticky, 'y'),
        ] {
            if on {
                out.push(flag);
            }
        }
        out.push_str(extra);
        out
    }
}

/// Each group's name in a JavaScript source, group 0 (the whole match) first: `(…)` has
/// none, `(?<name>…)` its name; `(?:…)` and lookarounds are not groups.
pub(crate) fn group_names(source: &str) -> Vec<Option<Box<str>>> {
    let mut names = vec![None];
    let mut chars = source.chars().peekable();
    let mut in_class = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '[' if !in_class => in_class = true,
            ']' if in_class => in_class = false,
            '(' if !in_class => {
                if chars.peek() != Some(&'?') {
                    names.push(None);
                    continue;
                }
                let mut look = chars.clone();
                look.next();
                if look.next() == Some('<') && !matches!(look.peek(), Some('=' | '!')) {
                    let name: String = look.take_while(|c| *c != '>').collect();
                    names.push(Some(name.into()));
                }
            }
            _ => {}
        }
    }
    names
}

/// `text` as a pattern that matches it literally (upstream's `escapeRegExp`: each of
/// `.*+?^${}()|[]\` behind a backslash).
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if ".*+?^$\u{7b}}()|[]\\".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// JavaScript's `\s`: white space and line terminators, as a class body.
#[cfg(not(target_family = "wasm"))]
const WHITESPACE: &str =
    r"\t\n\x0B\x0C\r \xA0\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}";

/// JavaScript's `\w`, ASCII only, as a class body.
#[cfg(not(target_family = "wasm"))]
const WORD: &str = "A-Za-z0-9_";

/// JavaScript's `\b`: a word character on one side only, word characters being ASCII.
#[cfg(not(target_family = "wasm"))]
const BOUNDARY: &str = r"(?:(?<=[A-Za-z0-9_])(?![A-Za-z0-9_])|(?<![A-Za-z0-9_])(?=[A-Za-z0-9_]))";

/// JavaScript's `\B`: word characters on both sides or neither.
#[cfg(not(target_family = "wasm"))]
const NOT_BOUNDARY: &str =
    r"(?:(?<=[A-Za-z0-9_])(?=[A-Za-z0-9_])|(?<![A-Za-z0-9_])(?![A-Za-z0-9_]))";

/// The characters regex-syntax reads as syntax, which keep their backslash; any other
/// escaped punctuation is the character itself, as in JavaScript.
#[cfg(not(target_family = "wasm"))]
const META: &str = r".+*?()|[]{}^$#&-~\";

/// Whether `chars[i..]` (just past a `{`) is the rest of a quantifier: `n}`, `n,}` or
/// `n,m}`. Anything else makes the `{` a literal, as JavaScript reads it without `u`.
#[cfg(not(target_family = "wasm"))]
fn quantifier_len(chars: &[char], i: usize) -> Option<usize> {
    let mut j = i;
    let digits = |j: &mut usize| {
        let from = *j;
        while chars.get(*j).is_some_and(char::is_ascii_digit) {
            *j += 1;
        }
        *j > from
    };
    if !digits(&mut j) {
        return None;
    }
    if chars.get(j) == Some(&',') {
        j += 1;
        digits(&mut j);
    }
    (chars.get(j) == Some(&'}')).then_some(j + 1 - i)
}

/// `count` hex digits at `chars[i..]` as a number.
#[cfg(not(target_family = "wasm"))]
fn hex(chars: &[char], i: usize, count: usize) -> Option<u32> {
    let digits: String = chars.get(i..i + count)?.iter().collect();
    if digits.len() != count || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(&digits, 16).ok()
}

/// A code point as a regex-syntax escape.
#[cfg(not(target_family = "wasm"))]
fn code_point(out: &mut String, value: u32) {
    out.push_str(&format!(r"\x{{{value:X}}}"));
}

/// Translates a JavaScript source into fancy-regex's dialect with the same meaning: the
/// flags become inline groups; `\w`, `\d`, `\s`, their negations, `\b`, `\B` and `.`
/// take JavaScript's sets; `\uXXXX` (a surrogate pair too), `\u{…}`, `\cX` and `\0`
/// become code points; JavaScript's literal readings (`{` that starts no quantifier, a
/// lone `]`, `[` and `&&` inside a class, an escaped letter that means nothing) stay
/// literal; `[]` matches nothing and `[^]` anything.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn translate(source: &str, flags: &Flags) -> Result<String, Error> {
    let mut out = String::with_capacity(source.len() + 16);
    if flags.ignore_case {
        out.push_str("(?i)");
    }
    if flags.multiline {
        out.push_str("(?m)");
    }
    let chars: Vec<char> = source.chars().collect();
    let mut i = 0;
    let mut in_class = false;
    while i < chars.len() {
        let c = chars[i];
        i += 1;
        if c == '\\' {
            let Some(&n) = chars.get(i) else {
                return Err(Error::new(r"\ at the end of the pattern"));
            };
            i += 1;
            match n {
                'd' if in_class => out.push_str("0-9"),
                'd' => out.push_str("[0-9]"),
                // A negated class nests in a class, which regex-syntax reads as a union.
                'D' => out.push_str("[^0-9]"),
                'w' if in_class => out.push_str(WORD),
                'w' => {
                    out.push('[');
                    out.push_str(WORD);
                    out.push(']');
                }
                'W' => {
                    out.push_str("[^");
                    out.push_str(WORD);
                    out.push(']');
                }
                's' if in_class => out.push_str(WHITESPACE),
                's' => {
                    out.push('[');
                    out.push_str(WHITESPACE);
                    out.push(']');
                }
                'S' => {
                    out.push_str("[^");
                    out.push_str(WHITESPACE);
                    out.push(']');
                }
                // In a class, \b is a backspace.
                'b' if in_class => out.push_str(r"\x{8}"),
                'b' => out.push_str(BOUNDARY),
                'B' if !in_class => out.push_str(NOT_BOUNDARY),
                'u' if chars.get(i) == Some(&'{') => {
                    let close = chars[i..]
                        .iter()
                        .position(|c| *c == '}')
                        .ok_or_else(|| Error::new(r"an unclosed \u{…}"))?;
                    let value = hex(&chars, i + 1, close - 1)
                        .ok_or_else(|| Error::new(r"a \u{…} that is not hexadecimal"))?;
                    code_point(&mut out, value);
                    i += close + 1;
                }
                'u' => match hex(&chars, i, 4) {
                    Some(high @ 0xD800..=0xDBFF) => {
                        let low = (chars.get(i + 4) == Some(&'\\')
                            && chars.get(i + 5) == Some(&'u'))
                        .then(|| hex(&chars, i + 6, 4))
                        .flatten()
                        .filter(|low| (0xDC00..=0xDFFF).contains(low))
                        .ok_or_else(|| Error::new("a lone surrogate has no native form"))?;
                        code_point(&mut out, 0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00));
                        i += 10;
                    }
                    Some(0xDC00..=0xDFFF) => {
                        return Err(Error::new("a lone surrogate has no native form"));
                    }
                    Some(value) => {
                        code_point(&mut out, value);
                        i += 4;
                    }
                    None => out.push('u'),
                },
                'x' => match hex(&chars, i, 2) {
                    Some(value) => {
                        code_point(&mut out, value);
                        i += 2;
                    }
                    None => out.push('x'),
                },
                'c' => match chars.get(i) {
                    Some(letter) if letter.is_ascii_alphabetic() => {
                        code_point(&mut out, u32::from(*letter) % 32);
                        i += 1;
                    }
                    _ => out.push_str(r"\\c"),
                },
                '0' if !chars.get(i).is_some_and(char::is_ascii_digit) => out.push_str(r"\x{0}"),
                '1'..='9' => {
                    out.push('\\');
                    out.push(n);
                    while let Some(d) = chars.get(i).filter(|d| d.is_ascii_digit()) {
                        out.push(*d);
                        i += 1;
                    }
                }
                'k' if chars.get(i) == Some(&'<') => out.push_str(r"\k"),
                'p' | 'P' if flags.unicode && chars.get(i) == Some(&'{') => {
                    let close = chars[i..]
                        .iter()
                        .position(|c| *c == '}')
                        .ok_or_else(|| Error::new(r"an unclosed \p{…}"))?;
                    out.push('\\');
                    out.push(n);
                    out.extend(&chars[i..=i + close]);
                    i += close + 1;
                }
                'f' | 'n' | 'r' | 't' | 'v' => {
                    out.push('\\');
                    out.push(n);
                }
                n if META.contains(n) => {
                    out.push('\\');
                    out.push(n);
                }
                // Any other escape is the character itself (\/, \a, \-…).
                n => out.push(n),
            }
            continue;
        }
        if in_class {
            match c {
                ']' => {
                    in_class = false;
                    out.push(']');
                }
                // JavaScript has no nested classes or set operations.
                '[' | '&' | '~' => {
                    out.push('\\');
                    out.push(c);
                }
                '-' if chars.get(i) == Some(&'-') => out.push_str(r"\-"),
                c => out.push(c),
            }
            continue;
        }
        match c {
            '[' if chars.get(i) == Some(&']') => {
                // [] matches nothing.
                out.push_str(r"[^\x{0}-\x{10FFFF}]");
                i += 1;
            }
            '[' if chars.get(i) == Some(&'^') && chars.get(i + 1) == Some(&']') => {
                // [^] matches anything.
                out.push_str("(?s:.)");
                i += 2;
            }
            '[' => {
                in_class = true;
                out.push('[');
                if chars.get(i) == Some(&'^') {
                    out.push('^');
                    i += 1;
                }
            }
            ']' => out.push_str(r"\]"),
            '.' if flags.dot_all => out.push_str("(?s:.)"),
            '.' => out.push_str(r"[^\n\r\x{2028}\x{2029}]"),
            '{' => match quantifier_len(&chars, i) {
                Some(len) => {
                    out.push('{');
                    out.extend(&chars[i..i + len]);
                    i += len;
                }
                None => out.push_str(r"\{"),
            },
            '}' => out.push_str(r"\}"),
            c => out.push(c),
        }
    }
    Ok(out)
}

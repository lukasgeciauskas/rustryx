//! Helpers the import and export share: isEmptyParagraph, unescapeText and
//! the punctuation and whitespace tests of emphasis.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): lexical-markdown/src/utils.ts.

use crate::lexical::{Cx, NodeKey};
use crate::markdown::js::is_js_whitespace;
use crate::markdown::util::NodeKinds;

/// PUNCTUATION (/[!"#$%&'()*+,\-./:;<=>?@[\]^_\x60{|}~]/): ASCII punctuation
/// except the backslash, which the class's \] escapes past.
pub fn is_punctuation(c: char) -> bool {
    c.is_ascii_punctuation() && c != '\\'
}

/// WHITESPACE (/\s/).
pub fn is_whitespace(c: char) -> bool {
    is_js_whitespace(c)
}

/// PUNCTUATION_OR_SPACE (/[!-/:-@[-\x60{-~\s]/).
pub fn is_punctuation_or_space(c: char) -> bool {
    c.is_ascii_punctuation() || is_js_whitespace(c)
}

/// isEmptyParagraph: a paragraph with no children, or one text child of at
/// most three whitespace characters.
pub fn is_empty_paragraph(cx: &Cx, node: NodeKey) -> bool {
    if !cx.is_paragraph_node(Some(node)) {
        return false;
    }
    match cx.get_first_child(node) {
        None => true,
        Some(first) => {
            cx.get_children_size(node) == 1 && cx.is_text_node(Some(first)) && {
                let text = cx.get_text_content(first);
                text.chars().count() <= 3 && text.chars().all(is_js_whitespace)
            }
        }
    }
}

/// unescapeText: drops the backslash of each escaped ASCII punctuation
/// character, then decodes &#digits; references. A reference to a surrogate
/// decodes to U+FFFD (JavaScript makes a lone surrogate), and one past
/// U+10FFFF stays as written (JavaScript throws a RangeError).
pub fn unescape_text(value: &str) -> String {
    let mut first = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\'
            && let Some(&n) = chars.peek()
            && n.is_ascii_punctuation()
        {
            first.push(n);
            chars.next();
            continue;
        }
        first.push(c);
    }
    if !first.contains("&#") {
        return first;
    }
    let mut out = String::with_capacity(first.len());
    let mut rest = first.as_str();
    while let Some(at) = rest.find("&#") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 2..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && after.as_bytes().get(digits) == Some(&b';') {
            let number: f64 = after[..digits].parse().unwrap_or(f64::INFINITY);
            if number <= 0x10FFFF as f64 {
                let code = number as u32;
                out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                rest = &after[digits + 1..];
                continue;
            }
        }
        out.push_str("&#");
        rest = after;
    }
    out.push_str(rest);
    out
}

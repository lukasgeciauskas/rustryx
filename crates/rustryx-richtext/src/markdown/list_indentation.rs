//! normalizeListIndentation: rewrites each list item line's indentation as
//! four spaces per CommonMark nesting level, so Lexical's list import (four
//! spaces or a tab per level) nests items as CommonMark does.
//!
//! Upstream: packages/richtext/src/markdownListIndentation.ts.

use super::js::js_regex;

js_regex!(LIST_ITEM, r"^([ \t]*)([-+*]|\d{1,9}[.)])( {1,4}|\t|$)");
js_regex!(FENCE_OPEN, r"^[ \t]*(\x60{3,}|~{3,})");
js_regex!(BLANK_LINE, r"^[ \t]*\r?$");
js_regex!(
    THEMATIC_BREAK_CONTENT,
    r"^([-*_])(?:[ \t]*\1){2,}[ \t]*\r?$"
);

fn columns_of(whitespace: &str) -> usize {
    let mut columns = 0;
    for c in whitespace.chars() {
        columns = if c == '\t' {
            columns + 4 - (columns % 4)
        } else {
            columns + 1
        };
    }
    columns
}

fn leading_whitespace(line: &str) -> &str {
    let n = line
        .bytes()
        .take_while(|&b| b == b' ' || b == b'\t')
        .count();
    &line[..n]
}

/// normalizeListIndentation(markdown): every list item line outside fenced
/// code re-indented to four spaces per nesting level; other lines, and each
/// line's content after its indentation, unchanged.
pub fn normalize_list_indentation(markdown: &str) -> String {
    let mut lines: Vec<String> = markdown.split('\n').map(str::to_string).collect();
    let mut open: Vec<usize> = Vec::new();
    let mut fence: Option<String> = None;
    let mut after_blank = false;
    for slot in lines.iter_mut() {
        let line = slot.clone();
        if let Some(f) = &fence {
            let close =
                super::js::cached(&format!(r"^[ \t]*{}{{{},}}[ \t]*\r?$", &f[..1], f.len()));
            if close.test(&line) {
                fence = None;
            }
            continue;
        }
        if BLANK_LINE.test(&line) {
            after_blank = true;
            continue;
        }
        let leading = leading_whitespace(&line);
        let indent = columns_of(leading);
        if THEMATIC_BREAK_CONTENT.test(&line[leading.len()..]) {
            while open.last().is_some_and(|&o| indent < o) {
                open.pop();
            }
            if !open.is_empty() {
                *slot = line[leading.len()..].to_string();
            }
            after_blank = false;
            continue;
        }
        let Some(item) = LIST_ITEM.exec(&line) else {
            if let Some(opening) = FENCE_OPEN.exec(&line) {
                fence = Some(opening.at(1).to_string());
            }
            if after_blank {
                while open.last().is_some_and(|&o| indent < o) {
                    open.pop();
                }
            }
            after_blank = false;
            continue;
        };
        after_blank = false;
        while open.last().is_some_and(|&o| indent < o) {
            open.pop();
        }
        let depth = open.len();
        let marker_end = columns_of(item.full()) + usize::from(item.at(3).is_empty());
        open.push(marker_end);
        *slot = format!("{}{}", " ".repeat(depth * 4), &line[item.at(1).len()..]);
    }
    lines.join("\n")
}

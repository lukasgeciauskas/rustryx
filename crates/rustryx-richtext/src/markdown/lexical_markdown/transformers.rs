//! The standard transformers (HEADING, QUOTE, the lists, CODE, the text
//! formats and LINK), the transformer lists (TRANSFORMERS and its parts), the
//! node states the Markdown import records (list markers, code fences and
//! their metadata, hard line breaks), normalizeMarkdown and
//! isTableRowDivider.
//!
//! The standard transformers are functions returning the same transformer
//! on each call (per thread), so identity comparisons hold.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms):
//! lexical-markdown/src/MarkdownTransformers.ts.

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::Value;

use super::export::{ExportCx, MdNode};
use super::types::{
    AfterStartMatch, ElementExportFn, ElementReplaceFn, ElementTransformer, ImportAfterStartMatch,
    MultilineElementTransformer, MultilineReplace, RegExpEnd, TextFormatTransformer,
    TextMatchTransformer, Transformer,
};
use super::utils::{is_empty_paragraph, unescape_text};
use crate::lexical::{
    Cx, HeadingTag, LinkAttributes, ListType, NodeKey, NodeType, StateConfig, TextFormatType,
};
use crate::markdown::js::{self, JsRegex, MatchArray, is_js_whitespace, js_regex};
use crate::markdown::util::NodeKinds;

// ---------------------------------------------------------------------------
// Node states
// ---------------------------------------------------------------------------

fn string_state(
    key: &str,
    parse: impl Fn(Option<&Value>) -> String + 'static,
) -> Rc<StateConfig<String>> {
    StateConfig::with_options(
        key,
        parse,
        |v: &String| Value::String(v.clone()),
        |a, b| a == b,
        true,
    )
}

struct States {
    list_marker: Rc<StateConfig<String>>,
    code_fence: Rc<StateConfig<String>>,
    code_meta: Rc<StateConfig<String>>,
    hard_line_break: Rc<StateConfig<String>>,
}

thread_local! {
    static STATES: States = States {
        list_marker: string_state("mdListMarker", |v| match v {
            Some(Value::String(s)) if matches!(s.as_str(), "-" | "*" | "+") => s.clone(),
            _ => "-".to_string(),
        }),
        code_fence: string_state("mdCodeFence", |v| match v {
            Some(Value::String(s)) if s.len() >= 3 && s.bytes().all(|b| b == b'`') => s.clone(),
            _ => "\u{60}\u{60}\u{60}".to_string(),
        }),
        code_meta: string_state("mdCodeMeta", |v| match v {
            Some(Value::String(s)) => s.clone(),
            _ => String::new(),
        }),
        hard_line_break: string_state("mdHardLineBreak", |v| match v {
            Some(Value::String(s)) if s == "\\" || (s.len() >= 2 && s.bytes().all(|b| b == b' ')) => s.clone(),
            _ => String::new(),
        }),
    };
}

/// listMarkerState ('mdListMarker'): the bullet a list was written with.
pub fn list_marker_state() -> Rc<StateConfig<String>> {
    STATES.with(|s| s.list_marker.clone())
}

/// codeFenceState ('mdCodeFence'): the backtick fence a code block was
/// written with.
pub fn code_fence_state() -> Rc<StateConfig<String>> {
    STATES.with(|s| s.code_fence.clone())
}

/// codeMetaState ('mdCodeMeta'): the info string after a code block's
/// language.
pub fn code_meta_state() -> Rc<StateConfig<String>> {
    STATES.with(|s| s.code_meta.clone())
}

/// hardLineBreakState ('mdHardLineBreak'): the marker a hard line break was
/// written with (a backslash or two or more spaces).
pub fn hard_line_break_state() -> Rc<StateConfig<String>> {
    STATES.with(|s| s.hard_line_break.clone())
}

// ---------------------------------------------------------------------------
// Patterns
// ---------------------------------------------------------------------------

js_regex!(ORDERED_LIST_REGEX, r"^(\s*)(\d{1,})\.\s");
js_regex!(UNORDERED_LIST_REGEX, r"^(\s*)[-*+]\s");
// /…/i: only the x needs both cases.
js_regex!(CHECK_LIST_REGEX, r"^(\s*)(?:[-*+]\s)?\s?(\[(\s|[xX])?\])\s");
js_regex!(HEADING_REGEX, r"^(#{1,6})\s");
js_regex!(QUOTE_REGEX, r"^>\s");
js_regex!(CODE_START_REGEX, r"^([ \t]*\x60{3,})([\w-]+)?[ \t]?");
js_regex!(CODE_END_REGEX, r"^[ \t]*\x60{3,}$");
js_regex!(
    CODE_SINGLE_LINE_REGEX,
    r"^[ \t]*\x60\x60\x60[^\x60]+(?:(?:\x60{1,2}|\x60{4,})[^\x60]+)*\x60\x60\x60(?:[^\x60]|$)"
);
js_regex!(TABLE_ROW_REG_EXP, r"^(?:\|)(.+)(?:\|)\s?$");
// /…/i on tag names.
js_regex!(TAG_START_REGEX, r"^<[a-zA-Z_][\w-]*(?:\s[^<>]*)?\/?>");
js_regex!(TAG_END_REGEX, r"^<\/[a-zA-Z_][\w-]*\s*>");
js_regex!(
    ENDS_WITH_TAG_START,
    r"(?:^<[a-zA-Z_][\w-]*(?:\s[^<>]*)?\/?>)$"
);
js_regex!(ENDS_WITH_TAG_END, r"(?:^<\/[a-zA-Z_][\w-]*\s*>)$");

/// HEADING_REGEX, for the modules that read Lexical's own heading marker.
pub fn heading_regex() -> &'static JsRegex {
    &HEADING_REGEX
}

/// Whether line is a Markdown table delimiter row such as | --- | :--: |
/// (a linear scan, as upstream's).
pub fn is_table_row_divider(line: &str) -> bool {
    let b = line.as_bytes();
    if b.first() != Some(&b'|') {
        return false;
    }
    let length = b.len();
    let mut i = 1;
    let mut cells = 0;
    while i < length {
        let mut j = i;
        if b.get(j) == Some(&b' ') {
            j += 1;
        }
        if b.get(j) == Some(&b':') {
            j += 1;
        }
        while b.get(j) == Some(&b'-') {
            j += 1;
        }
        if b.get(j) == Some(&b':') {
            j += 1;
        }
        if b.get(j) == Some(&b' ') {
            j += 1;
        }
        if b.get(j) != Some(&b'|') {
            break;
        }
        cells += 1;
        i = j + 1;
    }
    if cells == 0 {
        return false;
    }
    if i == length {
        return true;
    }
    let rest = &line[i..];
    let mut chars = rest.chars();
    matches!((chars.next(), chars.next()), (Some(c), None) if is_js_whitespace(c))
}

// ---------------------------------------------------------------------------
// Hard line breaks
// ---------------------------------------------------------------------------

/// A hard line break's marker (a backslash or two or more spaces).
pub type MarkdownHardLineBreak = String;

/// parseMarkdownHardLineBreak: the line without its hard-break marker, and
/// the marker; None when the line ends in no hard break.
pub fn parse_markdown_hard_line_break(line: &str) -> Option<(String, MarkdownHardLineBreak)> {
    if line.ends_with('\\') {
        let backslashes = line.bytes().rev().take_while(|&b| b == b'\\').count();
        return (backslashes % 2 == 1)
            .then(|| (line[..line.len() - 1].to_string(), "\\".to_string()));
    }
    // /^(.*?\S)( {2,})$/
    let content = line.trim_end_matches(' ');
    let run = line.len() - content.len();
    if run < 2 {
        return None;
    }
    let last = content.chars().next_back()?;
    if is_js_whitespace(last) || content.contains(['\n', '\r', '\u{2028}', '\u{2029}']) {
        return None;
    }
    Some((content.to_string(), line[content.len()..].to_string()))
}

fn has_non_whitespace_content_on_line(cx: &Cx, children: &[NodeKey], end_index: usize) -> bool {
    for i in (0..end_index).rev() {
        if cx.is_line_break_node(Some(children[i])) {
            return false;
        }
        if js::has_non_whitespace(&cx.get_text_content(children[i])) {
            return true;
        }
    }
    false
}

fn extract_markdown_hard_line_break_marker(
    cx: &mut Cx,
    previous: NodeKey,
) -> Option<MarkdownHardLineBreak> {
    let children = cx.get_children(previous);
    let last_index = children.len().checked_sub(1)?;
    let last = children[last_index];
    if !cx.is_text_node(Some(last)) {
        return None;
    }
    let last_text = cx.get_text_content(last);
    if let Some((text, marker)) = parse_markdown_hard_line_break(&last_text) {
        cx.set_text_content(last, &text);
        return Some(marker);
    }
    if last_text.len() >= 2
        && last_text.bytes().all(|b| b == b' ')
        && has_non_whitespace_content_on_line(cx, &children, last_index)
    {
        cx.set_text_content(last, "");
        return Some(last_text);
    }
    None
}

/// $createMarkdownLineBreakNode: a line break ending the last line of
/// previous, carrying the hard-break marker that line ended with (taken off
/// its text).
pub fn create_markdown_line_break_node(cx: &mut Cx, previous: NodeKey) -> NodeKey {
    let line_break = cx.create_line_break_node();
    if let Some(marker) = extract_markdown_hard_line_break_marker(cx, previous) {
        cx.set_state(line_break, &hard_line_break_state(), marker);
    }
    line_break
}

fn is_unreplaceable_block(cx: &Cx, parent: NodeKey) -> bool {
    cx.is_quote_node(Some(parent))
}

fn strip_fence_indent(line: &str, indent: usize) -> &str {
    let mut index = 0;
    let b = line.as_bytes();
    while index < indent && index < b.len() && (b[index] == b' ' || b[index] == b'\t') {
        index += 1;
    }
    &line[index..]
}

fn set_code_meta(cx: &mut Cx, parent: NodeKey, meta: &str) {
    let code = cx.get_last_child(parent);
    if !meta.is_empty()
        && let Some(code) = code
        && cx.is_code(Some(code))
    {
        cx.set_state(code, &code_meta_state(), meta.to_string());
    }
}

/// createBlockNode: replaces the paragraph with the node createNode makes,
/// holding the children.
fn replace_with_block(
    cx: &mut Cx,
    parent: NodeKey,
    children: &[NodeKey],
    node: NodeKey,
    is_import: bool,
) -> bool {
    cx.append(node, children);
    cx.replace(parent, node, false);
    if !is_import {
        cx.select(node, Some(0), Some(0));
    }
    true
}

// ---------------------------------------------------------------------------
// Lists
// ---------------------------------------------------------------------------

/// The spaces one list level stands for.
pub const LIST_INDENT_SIZE: usize = 4;

fn get_indent(whitespaces: &str) -> u32 {
    let tabs = whitespaces.matches('\t').count();
    let spaces = whitespaces.matches(' ').count();
    (tabs + spaces / LIST_INDENT_SIZE) as u32
}

fn get_column(whitespaces: &str) -> usize {
    let mut column = 0;
    for c in whitespaces.chars() {
        column += if c == '\t' {
            LIST_INDENT_SIZE - (column % LIST_INDENT_SIZE)
        } else {
            1
        };
    }
    column
}

struct ListColumns {
    columns: Option<Vec<usize>>,
    joins_loose_lists: bool,
}

thread_local! {
    static IMPORT_LIST_COLUMNS: RefCell<ListColumns> = const {
        RefCell::new(ListColumns {
            columns: None,
            joins_loose_lists: false,
        })
    };
}

/// withListIndentColumns: runs f with the list columns of one import
/// tracked across the lines it places, restoring what was tracked around it.
pub fn with_list_indent_columns<T>(join_loose_lists: bool, f: impl FnOnce() -> T) -> T {
    let previous = IMPORT_LIST_COLUMNS.with(|c| {
        let mut c = c.borrow_mut();
        let previous = (c.columns.take(), c.joins_loose_lists);
        c.columns = Some(Vec::new());
        c.joins_loose_lists = join_loose_lists;
        previous
    });
    struct Restore(Option<(Option<Vec<usize>>, bool)>);
    impl Drop for Restore {
        fn drop(&mut self) {
            if let Some((columns, joins)) = self.0.take() {
                IMPORT_LIST_COLUMNS.with(|c| {
                    let mut c = c.borrow_mut();
                    c.columns = columns;
                    c.joins_loose_lists = joins;
                });
            }
        }
    }
    let _restore = Restore(Some(previous));
    f()
}

fn get_column_indent(columns: &[usize], whitespaces: &str) -> u32 {
    let column = get_column(whitespaces);
    for i in (0..columns.len()).rev() {
        if column >= columns[i] {
            return (i + 1) as u32;
        }
    }
    0
}

js_regex!(BULLET_PREFIX, r"^[-*+]\s");

fn get_content_column(m: &MatchArray, list_type: ListType) -> usize {
    let mut prefix = m.full().to_string();
    if list_type == ListType::Check {
        let lead = m.at(1);
        if let Some(bullet) = prefix
            .get(lead.len()..)
            .and_then(|rest| BULLET_PREFIX.exec(rest))
        {
            prefix = format!("{lead}{}", bullet.full());
        }
    }
    get_column(&prefix).min(get_column(m.at(1)) + LIST_INDENT_SIZE)
}

fn set_open_column(columns: &mut Vec<usize>, indent: u32, m: &MatchArray, list_type: ListType) {
    let indent = indent as usize;
    for i in columns.len()..indent {
        columns.push((i + 1) * LIST_INDENT_SIZE);
    }
    columns.truncate(indent);
    columns.push(get_content_column(m, list_type));
}

fn list_start(m: &MatchArray) -> f64 {
    js::digits_to_number(m.at(2))
}

/// listReplace(listType): the replace of the list transformers.
pub fn list_replace(list_type: ListType) -> ElementReplaceFn {
    Rc::new(
        move |cx: &mut Cx,
              parent: NodeKey,
              children: &[NodeKey],
              m: &MatchArray,
              is_import: bool| {
            if cx.is_heading_node(Some(parent))
                || (!is_import && is_unreplaceable_block(cx, parent))
            {
                return false;
            }
            let previous = cx.get_previous_sibling(parent);
            let next = cx.get_next_sibling(parent);
            let checked = (list_type == ListType::Check).then(|| m.at(3).eq_ignore_ascii_case("x"));
            let list_item = cx.create_list_item_node(checked);
            let first_char = js::trim(m.full()).chars().next();
            let list_marker = match first_char {
                Some(c @ ('-' | '*' | '+'))
                    if matches!(list_type, ListType::Bullet | ListType::Check) =>
                {
                    Some(c)
                }
                _ => None,
            };
            let (mut columns, joins) = IMPORT_LIST_COLUMNS.with(|c| {
                let mut c = c.borrow_mut();
                (c.columns.take(), c.joins_loose_lists)
            });
            let mut preceding = previous;
            if let Some(columns) = columns.as_mut() {
                if joins {
                    while let Some(p) = preceding
                        && is_empty_paragraph(cx, p)
                    {
                        preceding = cx.get_previous_sibling(p);
                    }
                }
                if !cx.is_list(preceding) {
                    columns.clear();
                }
            }
            let indent = match &columns {
                Some(c) if !c.is_empty() => get_column_indent(c, m.at(1)),
                _ => get_indent(m.at(1)),
            };
            if let Some(next) = next
                && cx.is_list(Some(next))
                && cx.list_get_list_type(next) == list_type
            {
                match cx.get_first_child(next) {
                    Some(first) => {
                        cx.insert_before(first, list_item);
                    }
                    None => cx.append(next, &[list_item]),
                }
                if list_type == ListType::Number && indent == 0 {
                    cx.list_set_start(next, list_start(m));
                }
                cx.remove(parent);
            } else if let Some(p) = preceding
                && cx.is_list(Some(p))
                && (cx.list_get_list_type(p) == list_type || indent > 0)
            {
                cx.append(p, &[list_item]);
                cx.remove(parent);
            } else {
                let start = if list_type == ListType::Number {
                    list_start(m)
                } else {
                    1.0
                };
                let list = cx.create_list_node(list_type, start);
                cx.append(list, &[list_item]);
                cx.replace(parent, list, false);
            }
            cx.append(list_item, children);
            if !is_import {
                cx.select(list_item, Some(0), Some(0));
            }
            if indent > 0 {
                cx.set_indent(list_item, indent);
                retype_nested_list(cx, list_item, list_type, m);
            }
            let list_node = cx.get_parent(list_item);
            if let (Some(marker), Some(list_node)) = (list_marker, list_node)
                && cx.is_list(Some(list_node))
            {
                cx.set_state(list_node, &list_marker_state(), marker.to_string());
            }
            if let Some(columns) = columns.as_mut() {
                set_open_column(columns, indent, m, list_type);
            }
            IMPORT_LIST_COLUMNS.with(|c| {
                let mut c = c.borrow_mut();
                if columns.is_some() {
                    c.columns = columns;
                }
            });
            true
        },
    )
}

fn retype_nested_list(cx: &mut Cx, list_item: NodeKey, list_type: ListType, m: &MatchArray) {
    let Some(nested) = cx.get_parent(list_item) else {
        return;
    };
    if !cx.is_list(Some(nested)) || cx.list_get_list_type(nested) == list_type {
        return;
    }
    let Some(wrapper) = cx.get_parent(nested) else {
        return;
    };
    if !cx.is_list_item(Some(wrapper)) {
        return;
    }
    let start = if list_type == ListType::Number {
        list_start(m)
    } else {
        1.0
    };
    let retyped = cx.create_list_node(list_type, start);
    let is_first = cx.get_previous_sibling(list_item).is_none();
    cx.append(retyped, &[list_item]);
    let retyped_wrapper = cx.create_list_item_node(None);
    cx.append(retyped_wrapper, &[retyped]);
    if is_first {
        cx.insert_before(wrapper, retyped_wrapper);
    } else {
        cx.insert_after(wrapper, retyped_wrapper);
    }
    if cx.get_children_size(nested) == 0 {
        cx.remove(wrapper);
    }
}

js_regex!(BULLET_DIGIT_START, r"^(\s{0,3}\d+)(\.\s)");

/// Escapes "1. " at the start of a bullet item's text (Lexical's
/// replace(/^(\s{0,3}\d+)(\.\s)/, '$1\\$2')).
pub fn escape_bullet_digit_start(text: &str) -> String {
    BULLET_DIGIT_START.replace_first_with(text, |m| format!("{}\\{}", m.at(1), m.at(2)))
}

fn list_export(
    ecx: &ExportCx<'_>,
    list: MdNode,
    export_children: &dyn Fn(MdNode) -> String,
    depth: usize,
) -> String {
    let cx = ecx.cx();
    let mut output: Vec<String> = Vec::new();
    let mut index = 0.0;
    let list_key = ecx.key(list);
    for item in ecx.children(list) {
        if !ecx.is_type(item, NodeType::ListItem) {
            continue;
        }
        if ecx.children_size(item) == 1
            && let Some(first) = ecx.first_child(item)
            && cx.is_list(Some(first))
        {
            let nested = list_export(ecx, MdNode::Node(first), export_children, depth + 1);
            if !nested.is_empty() {
                output.push(nested);
            }
            continue;
        }
        if let Some(selection) = ecx.selection()
            && !ecx
                .children(item)
                .iter()
                .any(|c| ecx.is_selected(*c, selection))
        {
            continue;
        }
        let indent = " ".repeat(depth * LIST_INDENT_SIZE);
        let list_type = cx.list_get_list_type(list_key);
        let marker = cx.get_state(list_key, &list_marker_state());
        let prefix = match list_type {
            ListType::Number => format!(
                "{}. ",
                js::number_to_string(cx.list_get_start(list_key) + index)
            ),
            ListType::Check => format!(
                "{marker} [{}] ",
                if cx.list_item_get_checked(ecx.key(item)) == Some(true) {
                    "x"
                } else {
                    " "
                }
            ),
            ListType::Bullet => format!("{marker} "),
        };
        let mut text = export_children(item);
        if list_type != ListType::Number {
            text = escape_bullet_digit_start(&text);
        }
        output.push(format!("{indent}{prefix}{text}"));
        index += 1.0;
    }
    output.join("\n")
}

fn list_element_export() -> ElementExportFn {
    Rc::new(
        |ecx: &ExportCx<'_>, node: MdNode, export_children: &dyn Fn(MdNode) -> String| {
            ecx.is_type(node, NodeType::List)
                .then(|| list_export(ecx, node, export_children, 0))
        },
    )
}

// ---------------------------------------------------------------------------
// Code
// ---------------------------------------------------------------------------

js_regex!(BACKTICK_RUNS, r"\x60{3,}");

fn code_export(ecx: &ExportCx<'_>, node: MdNode) -> Option<String> {
    if !ecx.is_type(node, NodeType::Code) {
        return None;
    }
    let cx = ecx.cx();
    let key = ecx.key(node);
    let text = ecx.text_content(node);
    let mut fence = cx.get_state(key, &code_fence_state());
    if text.contains(fence.as_str()) {
        let longest = BACKTICK_RUNS
            .find_all(&text)
            .iter()
            .map(|m| m.full().len())
            .max();
        if let Some(longest) = longest {
            fence = "\u{60}".repeat(longest + 1);
        }
    }
    let language = cx.code_get_language(key).unwrap_or("").to_string();
    let meta = if language.is_empty() {
        String::new()
    } else {
        cx.get_state(key, &code_meta_state())
    };
    let mut out = fence.clone();
    out.push_str(&language);
    if !meta.is_empty() {
        out.push(' ');
        out.push_str(&meta);
    }
    if !text.is_empty() {
        out.push('\n');
        out.push_str(&text);
    }
    out.push('\n');
    out.push_str(&fence);
    Some(out)
}

/// CODE.replace.
pub fn code_replace(cx: &mut Cx, args: MultilineReplace<'_>) -> bool {
    let MultilineReplace {
        root_node,
        children,
        start_match,
        end_match,
        lines_in_between,
        is_import,
    } = args;
    let fence = start_match.get(1).map_or_else(
        || "\u{60}\u{60}\u{60}".to_string(),
        |f| js::trim(f).to_string(),
    );
    let language = start_match
        .get(2)
        .filter(|l| !l.is_empty())
        .map(str::to_string);
    let fence_indent = start_match
        .get(1)
        .map_or(0, |f| f.len() - js::trim_start(f).len());
    if children.is_none()
        && let Some(mut lines) = lines_in_between
    {
        let code_block = cx.create_code_node(language.as_deref());
        let code = if lines.len() == 1 {
            if end_match.is_some() {
                strip_fence_indent(&lines[0], fence_indent).to_string()
            } else {
                lines[0].strip_prefix(' ').unwrap_or(&lines[0]).to_string()
            }
        } else {
            if !lines.is_empty() {
                if js::trim(&lines[0]).is_empty() {
                    lines.remove(0);
                } else if let Some(rest) = lines[0].strip_prefix(' ') {
                    lines[0] = rest.to_string();
                }
            }
            while lines.last().is_some_and(|l| l.is_empty()) {
                lines.pop();
            }
            lines
                .iter()
                .map(|l| strip_fence_indent(l, fence_indent))
                .collect::<Vec<_>>()
                .join("\n")
        };
        cx.set_state(code_block, &code_fence_state(), fence);
        let text = cx.create_text_node(&code);
        cx.append(code_block, &[text]);
        cx.append(root_node, &[code_block]);
        true
    } else if let Some(children) = children {
        if !is_import && is_unreplaceable_block(cx, root_node) {
            return false;
        }
        let language = start_match.get(2).map(str::to_string);
        let node = cx.create_code_node(language.as_deref());
        replace_with_block(cx, root_node, children, node, is_import)
    } else {
        true
    }
}

fn code_handle_import(cx: &mut Cx, args: &ImportAfterStartMatch<'_>) -> AfterStartMatch {
    let lines = args.lines;
    let start = args.start_line_index;
    let start_match = args.start_match;
    let fence = start_match.at(1);
    let fence_length = js::trim(fence).chars().count();
    let current = &lines[start];
    let after_fence = current.get(start_match.index + fence.len()..).unwrap_or("");
    let single_end = js::cached(&format!("\u{60}{{{fence_length},}}$"));
    if let Some(end) = single_end.exec(after_fence) {
        let cut = after_fence.rfind(end.full()).unwrap_or(0);
        let content = after_fence[..cut].to_string();
        let mut fake = start_match.clone();
        if fake.groups.len() > 2 {
            fake.groups[2] = Some(String::new());
        }
        code_replace(
            cx,
            MultilineReplace {
                root_node: args.root_node,
                children: None,
                start_match: &fake,
                end_match: Some(&end),
                lines_in_between: Some(vec![content]),
                is_import: true,
            },
        );
        return AfterStartMatch::Handled(true, start);
    }
    let multiline_end = js::cached(&format!("^[ \\t]*\u{60}{{{fence_length},}}$"));
    let rest_of_line = current
        .get(start_match.full().len()..)
        .unwrap_or("")
        .to_string();
    for (i, line) in lines.iter().enumerate().skip(start + 1) {
        if let Some(end) = multiline_end.exec(line) {
            let mut between: Vec<String> = lines[start + 1..i].to_vec();
            let meta = if start_match.get(2).is_some_and(|l| !l.is_empty()) {
                js::trim(&rest_of_line).to_string()
            } else {
                String::new()
            };
            between.insert(
                0,
                if meta.is_empty() {
                    rest_of_line.clone()
                } else {
                    String::new()
                },
            );
            code_replace(
                cx,
                MultilineReplace {
                    root_node: args.root_node,
                    children: None,
                    start_match,
                    end_match: Some(&end),
                    lines_in_between: Some(between),
                    is_import: true,
                },
            );
            set_code_meta(cx, args.root_node, &meta);
            return AfterStartMatch::Handled(true, i);
        }
    }
    let mut between: Vec<String> = lines[start + 1..].to_vec();
    between.insert(0, rest_of_line);
    code_replace(
        cx,
        MultilineReplace {
            root_node: args.root_node,
            children: None,
            start_match,
            end_match: None,
            lines_in_between: Some(between),
            is_import: true,
        },
    );
    AfterStartMatch::Handled(true, lines.len() - 1)
}

// ---------------------------------------------------------------------------
// Links
// ---------------------------------------------------------------------------

js_regex!(
    CHARACTER_REFERENCE_AMPERSAND,
    r"&(?=#\d+;|#[Xx][\dA-Fa-f]+;|[A-Za-z][\dA-Za-z]*;)"
);

/// escapeCharacterReferences: every & that starts a character reference
/// written as &#38;.
pub fn escape_character_references(value: &str) -> String {
    CHARACTER_REFERENCE_AMPERSAND.replace_all_with(value, |_| "&#38;".to_string())
}

fn escape_chars(value: &str, chars: &[char]) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        if chars.contains(&c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// LINK.export.
pub fn link_export(
    ecx: &ExportCx<'_>,
    node: MdNode,
    export_children: &dyn Fn(MdNode) -> String,
) -> Option<String> {
    if !ecx.is_type(node, NodeType::Link) {
        return None;
    }
    let cx = ecx.cx();
    let key = ecx.key(node);
    let text = export_children(node);
    let fields = cx.node(key).link()?;
    let title = fields
        .title
        .as_ref()
        .map(|t| escape_chars(&escape_character_references(t), &['\\', '"']));
    let raw_url = fields.url.clone();
    let escaped = escape_character_references(&raw_url);
    let url = if raw_url.is_empty() || js::has_whitespace(&raw_url) {
        let inner = escape_chars(&escaped, &['\\', '<', '>'])
            .replace('\r', "&#13;")
            .replace('\n', "&#10;");
        format!("<{inner}>")
    } else {
        let mut url = escape_chars(&escaped, &['\\', '(', ')']);
        if url.starts_with('<') {
            url.insert(0, '\\');
        }
        url
    };
    Some(match title.filter(|t| !t.is_empty()) {
        Some(title) => format!("[{text}]({url} \"{title}\")"),
        None => format!("[{text}]({url})"),
    })
}

const LINK_IMPORT_REG_EXP: &str = r#"(?:\[(.+?)\])(?:\(\s*(?:(?:<((?:\\.|[^<>\n\\])*)>|((?!<)(?:\\[^\s]|\\(?=\s)|\((?:\\[^\s]|[^\s()\\]|\((?:\\[^\s]|[^\s()\\]|\((?:\\[^\s]|[^\s()\\])*\))*\))*\)|[^\s()\\])+))(?:\s+(?:"((?:[^"]*\\")*[^"]*)"|'((?:[^']*\\')*[^']*)'|\(((?:\\.|[^()\\])*)\)))?\s*)?\))"#;
const LINK_REG_EXP: &str = r#"(?:\[([^[\]]*(?:\[[^[\]]*\][^[\]]*)*)\])(?:\(\s*(?:(?:<((?:\\.|[^<>\n\\])*)>|((?!<)(?:\\[^\s]|\\(?=\s)|\((?:\\[^\s]|[^\s()\\]|\((?:\\[^\s]|[^\s()\\]|\((?:\\[^\s]|[^\s()\\])*\))*\))*\)|[^\s()\\])+))(?:\s+(?:"((?:[^"]*\\")*[^"]*)"|'((?:[^']*\\')*[^']*)'|\(((?:\\.|[^()\\])*)\)))?\s*)?\))$"#;

/// LINK.replace.
pub fn link_replace(cx: &mut Cx, text_node: NodeKey, m: &MatchArray) -> Option<NodeKey> {
    if cx
        .find_matching_parent(text_node, |cx, k| cx.is_link(Some(k)))
        .is_some()
    {
        return None;
    }
    let link_text = m.at(1).to_string();
    let url = unescape_text(m.get(2).or(m.get(3)).unwrap_or(""));
    let raw_title = m.get(4).or(m.get(5)).or(m.get(6));
    let title = raw_title.map(unescape_text);
    let open = link_text.matches('[').count();
    let close = link_text.matches(']').count();
    let mut parsed = link_text.clone();
    let mut outside = String::new();
    if open < close {
        return None;
    } else if open > close {
        let mut parts = link_text.split('[');
        let first = parts.next().unwrap_or("");
        outside = format!("[{first}");
        parsed = parts.collect::<Vec<_>>().join("[");
    }
    let link = cx.create_link_node(
        &url,
        LinkAttributes {
            title,
            ..LinkAttributes::default()
        },
    );
    let format = cx.text_get_format(text_node);
    let link_text_node = cx.create_text_node(&parsed);
    cx.text_set_format(link_text_node, format);
    cx.append(link, &[link_text_node]);
    cx.replace(text_node, link, false);
    if !outside.is_empty() {
        let before = cx.create_text_node(&outside);
        cx.text_set_format(before, format);
        cx.insert_before(link, before);
    }
    Some(link_text_node)
}

// ---------------------------------------------------------------------------
// The standard transformers
// ---------------------------------------------------------------------------

fn deps(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}

fn text_format(format: &[TextFormatType], tag: &str, intraword: Option<bool>) -> Transformer {
    Transformer::from(TextFormatTransformer {
        format: format.to_vec(),
        tag: tag.to_string(),
        intraword,
    })
}

struct Standard {
    heading: Transformer,
    quote: Transformer,
    code: Transformer,
    unordered_list: Transformer,
    check_list: Transformer,
    ordered_list: Transformer,
    inline_code: Transformer,
    highlight: Transformer,
    bold_italic_star: Transformer,
    bold_italic_underscore: Transformer,
    bold_star: Transformer,
    bold_underscore: Transformer,
    strikethrough: Transformer,
    italic_star: Transformer,
    italic_underscore: Transformer,
    link: Transformer,
}

impl Standard {
    fn new() -> Self {
        let heading = Transformer::from(ElementTransformer {
            dependencies: deps(&["heading"]),
            export: Some(Rc::new(
                |ecx: &ExportCx<'_>, node: MdNode, export_children: &dyn Fn(MdNode) -> String| {
                    let tag = ecx
                        .node(node)
                        .heading_tag()
                        .filter(|_| ecx.is_type(node, NodeType::Heading))?;
                    Some(format!(
                        "{} {}",
                        "#".repeat(tag.level() as usize),
                        export_children(node)
                    ))
                },
            )),
            reg_exp: HEADING_REGEX.clone(),
            replace: Rc::new(
                |cx: &mut Cx,
                 parent: NodeKey,
                 children: &[NodeKey],
                 m: &MatchArray,
                 is_import: bool| {
                    if !is_import && is_unreplaceable_block(cx, parent) {
                        return false;
                    }
                    let tag =
                        HeadingTag::from_name(&format!("h{}", m.at(1).len())).unwrap_or_default();
                    let node = cx.create_heading_node(tag);
                    replace_with_block(cx, parent, children, node, is_import)
                },
            ),
            trigger_on_enter: true,
        });
        let quote = Transformer::from(ElementTransformer {
            dependencies: deps(&["quote"]),
            export: Some(Rc::new(
                |ecx: &ExportCx<'_>, node: MdNode, export_children: &dyn Fn(MdNode) -> String| {
                    if !ecx.is_type(node, NodeType::Quote) {
                        return None;
                    }
                    let text = export_children(node);
                    Some(
                        text.split('\n')
                            .map(|l| format!("> {l}"))
                            .collect::<Vec<_>>()
                            .join("\n"),
                    )
                },
            )),
            reg_exp: QUOTE_REGEX.clone(),
            replace: Rc::new(
                |cx: &mut Cx,
                 parent: NodeKey,
                 children: &[NodeKey],
                 _m: &MatchArray,
                 is_import: bool| {
                    if is_import
                        && let Some(previous) = cx.get_previous_sibling(parent)
                        && cx.is_quote_node(Some(previous))
                    {
                        let size = cx.get_children_size(previous);
                        let line_break = create_markdown_line_break_node(cx, previous);
                        let mut nodes = vec![line_break];
                        nodes.extend_from_slice(children);
                        cx.splice(previous, size, 0, &nodes);
                        cx.remove(parent);
                        return true;
                    }
                    let node = cx.create_quote_node();
                    replace_with_block(cx, parent, children, node, is_import)
                },
            ),
            trigger_on_enter: true,
        });
        let code = Transformer::from(MultilineElementTransformer {
            dependencies: deps(&["code"]),
            export: Some(Rc::new(
                |ecx: &ExportCx<'_>, node: MdNode, _: &dyn Fn(MdNode) -> String| {
                    code_export(ecx, node)
                },
            )),
            handle_import_after_start_match: Some(Rc::new(code_handle_import)),
            reg_exp_end: Some(RegExpEnd {
                reg_exp: CODE_END_REGEX.clone(),
                optional: true,
            }),
            reg_exp_start: CODE_START_REGEX.clone(),
            replace: Rc::new(code_replace),
        });
        let list = |list_type: ListType, reg_exp: &JsRegex| {
            Transformer::from(ElementTransformer {
                dependencies: deps(&["list", "listitem"]),
                export: Some(list_element_export()),
                reg_exp: reg_exp.clone(),
                replace: list_replace(list_type),
                trigger_on_enter: true,
            })
        };
        let link = Transformer::from(TextMatchTransformer {
            dependencies: deps(&["link"]),
            export: Some(Rc::new(
                |ecx: &ExportCx<'_>,
                 node: MdNode,
                 export_children: &dyn Fn(MdNode) -> String,
                 _: &dyn Fn(MdNode, &str) -> String| {
                    link_export(ecx, node, export_children)
                },
            )),
            import_reg_exp: Some(JsRegex::new(LINK_IMPORT_REG_EXP)),
            reg_exp: JsRegex::new(LINK_REG_EXP),
            replace: Some(Rc::new(link_replace)),
            get_end_index: None,
            trigger: Some(")".to_string()),
        });
        use TextFormatType::*;
        Standard {
            heading,
            quote,
            code,
            unordered_list: list(ListType::Bullet, &UNORDERED_LIST_REGEX),
            check_list: list(ListType::Check, &CHECK_LIST_REGEX),
            ordered_list: list(ListType::Number, &ORDERED_LIST_REGEX),
            inline_code: text_format(&[Code], "\u{60}", None),
            highlight: text_format(&[Highlight], "==", None),
            bold_italic_star: text_format(&[Bold, Italic], "***", None),
            bold_italic_underscore: text_format(&[Bold, Italic], "___", Some(false)),
            bold_star: text_format(&[Bold], "**", None),
            bold_underscore: text_format(&[Bold], "__", Some(false)),
            strikethrough: text_format(&[Strikethrough], "~~", None),
            italic_star: text_format(&[Italic], "*", None),
            italic_underscore: text_format(&[Italic], "_", Some(false)),
            link,
        }
    }
}

thread_local! {
    static STANDARD: Standard = Standard::new();
}

macro_rules! standard {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {
        $(
            $(#[$doc])*
            pub fn $name() -> Transformer {
                STANDARD.with(|s| s.$name.clone())
            }
        )*
    };
}

standard!(
    /// HEADING: an ATX heading marker (# to ######) and a space.
    heading,
    /// QUOTE: > and a space.
    quote,
    /// CODE: a backtick fenced code block.
    code,
    /// UNORDERED_LIST: -, * or + and a space.
    unordered_list,
    /// CHECK_LIST: a check list item ([ ], [x]).
    check_list,
    /// ORDERED_LIST: digits, a dot and a space.
    ordered_list,
    /// INLINE_CODE: backtick code spans.
    inline_code,
    /// HIGHLIGHT: ==.
    highlight,
    /// BOLD_ITALIC_STAR: ***.
    bold_italic_star,
    /// BOLD_ITALIC_UNDERSCORE: ___.
    bold_italic_underscore,
    /// BOLD_STAR: **.
    bold_star,
    /// BOLD_UNDERSCORE: __.
    bold_underscore,
    /// STRIKETHROUGH: ~~.
    strikethrough,
    /// ITALIC_STAR: *.
    italic_star,
    /// ITALIC_UNDERSCORE: _.
    italic_underscore,
    /// LINK: [text](url "title").
    link,
);

/// ELEMENT_TRANSFORMERS: HEADING, QUOTE, UNORDERED_LIST, ORDERED_LIST.
pub fn element_transformers() -> Vec<Transformer> {
    vec![heading(), quote(), unordered_list(), ordered_list()]
}

/// MULTILINE_ELEMENT_TRANSFORMERS: CODE.
pub fn multiline_element_transformers() -> Vec<Transformer> {
    vec![code()]
}

/// TEXT_FORMAT_TRANSFORMERS, code first and longer tags before shorter.
pub fn text_format_transformers() -> Vec<Transformer> {
    vec![
        inline_code(),
        bold_italic_star(),
        bold_italic_underscore(),
        bold_star(),
        bold_underscore(),
        highlight(),
        italic_star(),
        italic_underscore(),
        strikethrough(),
    ]
}

/// TEXT_MATCH_TRANSFORMERS: LINK.
pub fn text_match_transformers() -> Vec<Transformer> {
    vec![link()]
}

/// TRANSFORMERS: every standard transformer but CHECK_LIST.
pub fn transformers() -> Vec<Transformer> {
    let mut all = element_transformers();
    all.extend(multiline_element_transformers());
    all.extend(text_format_transformers());
    all.extend(text_match_transformers());
    all
}

// ---------------------------------------------------------------------------
// normalizeMarkdown
// ---------------------------------------------------------------------------

/// normalizeMarkdown: whitespace-only lines emptied, code lines kept, and
/// with shouldMergeAdjacentLines adjacent paragraph lines merged (CommonMark
/// soft breaks).
pub fn normalize_markdown(input: &str, should_merge_adjacent_lines: bool) -> String {
    let lines: Vec<&str> = input.split('\n').collect();
    let mut fence_length = 0usize;
    let mut sanitized: Vec<String> = Vec::new();
    for (i, raw) in lines.iter().enumerate() {
        let raw = *raw;
        let line = js::trim_end(raw);
        let last = sanitized.last().cloned();
        let hard = if i < lines.len() - 1 {
            parse_markdown_hard_line_break(raw)
        } else {
            None
        };
        let last_has_hard = last
            .as_deref()
            .is_some_and(|l| parse_markdown_hard_line_break(l).is_some());
        if CODE_SINGLE_LINE_REGEX.test(line) {
            sanitized.push(line.to_string());
            continue;
        }
        if fence_length == 0 {
            if let Some(open) = CODE_START_REGEX.exec(line) {
                fence_length = js::trim(open.at(1)).chars().count();
                sanitized.push(line.to_string());
                continue;
            }
        } else {
            if CODE_END_REGEX.test(line) && js::trim(line).chars().count() >= fence_length {
                fence_length = 0;
                sanitized.push(line.to_string());
                continue;
            }
            sanitized.push(raw.to_string());
            continue;
        }
        let last_str = last.as_deref().unwrap_or("");
        let keep = line.is_empty()
            || last.as_deref() == Some("")
            || last.is_none()
            || HEADING_REGEX.test(last_str)
            || HEADING_REGEX.test(line)
            || QUOTE_REGEX.test(line)
            || ORDERED_LIST_REGEX.test(line)
            || UNORDERED_LIST_REGEX.test(line)
            || CHECK_LIST_REGEX.test(line)
            || TABLE_ROW_REG_EXP.test(line)
            || is_table_row_divider(line)
            || last_has_hard
            || !should_merge_adjacent_lines
            || TAG_START_REGEX.test(line)
            || TAG_END_REGEX.test(line)
            || ENDS_WITH_TAG_END.test(last_str)
            || ENDS_WITH_TAG_START.test(last_str)
            || CODE_END_REGEX.test(last_str);
        if keep {
            let raw_kept = (!should_merge_adjacent_lines && !line.is_empty()) || hard.is_some();
            sanitized.push(if raw_kept {
                raw.to_string()
            } else {
                line.to_string()
            });
        } else {
            let tail = if hard.is_none() { line } else { raw };
            let joined = format!("{last_str} {}", js::trim_start(tail));
            *sanitized.last_mut().expect("a last line") = joined;
        }
    }
    sanitized.join("\n")
}

//! Markdown import: $importMarkdownNodes (lines into blocks), the multiline
//! and block passes, and the inline pass (importTextTransformers with its
//! code span, emphasis and text match scans).
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms):
//! lexical-markdown/src/MarkdownImport.ts, importTextTransformers.ts,
//! importTextFormatTransformer.ts, importTextMatchTransformer.ts.

use std::rc::Rc;

use super::transformers::{create_markdown_line_break_node, with_list_indent_columns};
use super::types::{
    AfterStartMatch, ElementTransformer, ImportAfterStartMatch, MultilineElementTransformer,
    MultilineReplace, TextFormatTransformer, TextMatchTransformer, Transformer,
    transformers_by_type,
};
use super::utils::{is_empty_paragraph, is_punctuation, is_whitespace, unescape_text};
use crate::lexical::{Cx, NodeKey, TextFormatType};
use crate::markdown::js::{JsRegex, MatchArray, char_at, char_before};
use crate::markdown::util::NodeKinds;

/// TextFormatTransformersIndex: the text format transformers by tag (in the
/// order their tags first appear), and the patterns built from them.
#[derive(Clone)]
pub struct TextFormatTransformersIndex {
    /// transformersByTag, as an ordered list.
    pub transformers_by_tag: Vec<(String, Rc<TextFormatTransformer>)>,
    /// fullMatchRegExpByTag: open tag, content and close tag.
    pub full_match_reg_exp_by_tag: Vec<(String, JsRegex)>,
    /// openTagsRegExp: any opening tag, longest first in list order.
    pub open_tags_reg_exp: JsRegex,
}

impl TextFormatTransformersIndex {
    /// The transformer for a tag.
    pub fn by_tag(&self, tag: &str) -> Option<&Rc<TextFormatTransformer>> {
        self.transformers_by_tag
            .iter()
            .find(|(t, _)| t == tag)
            .map(|(_, tr)| tr)
    }

    /// The full-match pattern for a tag.
    pub fn full_match(&self, tag: &str) -> Option<&JsRegex> {
        self.full_match_reg_exp_by_tag
            .iter()
            .find(|(t, _)| t == tag)
            .map(|(_, r)| r)
    }
}

fn escape_tag(tag: &str) -> String {
    let mut out = String::new();
    for c in tag.chars() {
        if matches!(c, '*' | '^' | '+') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// createTextFormatTransformersIndex.
pub fn create_text_format_transformers_index(
    text_transformers: &[Rc<TextFormatTransformer>],
) -> TextFormatTransformersIndex {
    let mut by_tag: Vec<(String, Rc<TextFormatTransformer>)> = Vec::new();
    let mut full: Vec<(String, JsRegex)> = Vec::new();
    let mut open: Vec<String> = Vec::new();
    for transformer in text_transformers {
        let tag = transformer.tag.clone();
        match by_tag.iter_mut().find(|(t, _)| *t == tag) {
            Some(entry) => entry.1 = transformer.clone(),
            None => by_tag.push((tag.clone(), transformer.clone())),
        }
        let tag_re = escape_tag(&tag);
        open.push(tag_re.clone());
        let pattern = if tag.chars().count() == 1 {
            if tag == "\u{60}" {
                r"(^|[^\\\x60])(\x60)((?:\\\x60|[^\x60])+?)(\x60)(?!\x60)".to_string()
            } else {
                format!(
                    r"(^|[^\\{t}])({t})((\\{t})?.*?[^{t}\s](\\{t})?)({t})(?![\\{t}])",
                    t = tag_re
                )
            }
        } else {
            format!(
                r"(^|[^\\])({t})((\\{t})?.*?[^\s](\\{t})?)({t})(?!\\)",
                t = tag_re
            )
        };
        let regex =
            crate::markdown::js::try_cached(&pattern).unwrap_or_else(|| JsRegex::new("(?!)"));
        match full.iter_mut().find(|(t, _)| *t == tag) {
            Some(entry) => entry.1 = regex,
            None => full.push((tag, regex)),
        }
    }
    let open_tags = crate::markdown::js::try_cached(&format!("({})", open.join("|")))
        .unwrap_or_else(|| JsRegex::new("(?!)"));
    TextFormatTransformersIndex {
        transformers_by_tag: by_tag,
        full_match_reg_exp_by_tag: full,
        open_tags_reg_exp: open_tags,
    }
}

/// $importMarkdownNodes: parses markdown and appends the blocks to
/// container. Leaves the container's other children and the selection as
/// they are.
pub fn import_markdown_nodes(
    cx: &mut Cx,
    markdown: &str,
    container: NodeKey,
    transformers: &[Transformer],
    should_preserve_new_lines: bool,
) {
    let by = transformers_by_type(transformers);
    let index = create_text_format_transformers_index(&by.text_format);
    let lines: Vec<String> = markdown.split('\n').map(str::to_string).collect();
    with_list_indent_columns(!should_preserve_new_lines, || {
        let mut i = 0;
        while i < lines.len() {
            let (imported, shifted) =
                import_multiline(cx, &lines, i, &by.multiline_element, container);
            if imported {
                i = shifted + 1;
                continue;
            }
            import_blocks(
                cx,
                &lines[i],
                container,
                &by.element,
                &index,
                &by.text_match,
                should_preserve_new_lines,
            );
            i += 1;
        }
    });
    for child in cx.get_children(container) {
        if !should_preserve_new_lines
            && is_empty_paragraph(cx, child)
            && cx.get_children_size(container) > 1
        {
            cx.remove(child);
            continue;
        }
        if cx.is_element_node(Some(child)) {
            for text in cx.get_all_text_nodes(child) {
                normalize_markdown_text_node(cx, text);
            }
        }
    }
}

fn import_multiline(
    cx: &mut Cx,
    lines: &[String],
    start: usize,
    multiline: &[Rc<MultilineElementTransformer>],
    root: NodeKey,
) -> (bool, usize) {
    for transformer in multiline {
        let Some(start_match) = transformer.reg_exp_start.exec(&lines[start]) else {
            continue;
        };
        if let Some(handle) = &transformer.handle_import_after_start_match {
            let args = ImportAfterStartMatch {
                lines,
                root_node: root,
                start_line_index: start,
                start_match: &start_match,
                transformer,
            };
            match handle(cx, &args) {
                AfterStartMatch::Skip => continue,
                AfterStartMatch::Handled(imported, end) => return (imported, end),
                AfterStartMatch::Default => {}
            }
        }
        let end_regex = transformer.reg_exp_end.as_ref().map(|e| &e.reg_exp);
        let is_end_optional = match &transformer.reg_exp_end {
            Some(e) => e.optional,
            None => true,
        };
        let mut end = start;
        let len = lines.len();
        while end < len {
            let end_match = end_regex.and_then(|r| r.exec(&lines[end]));
            if end_match.is_none() && (!is_end_optional || end < len - 1) {
                end += 1;
                continue;
            }
            if let Some(m) = &end_match
                && start == end
                && m.index == start_match.index
            {
                end += 1;
                continue;
            }
            let mut between: Vec<String> = Vec::new();
            if let Some(m) = end_match.as_ref().filter(|_| start == end) {
                let line = &lines[start];
                let from = start_match.full().len().min(line.len());
                let to = line.len().saturating_sub(m.full().len()).max(from);
                between.push(line.get(from..to).unwrap_or("").to_string());
            } else {
                for (i, line) in lines.iter().enumerate().take(end + 1).skip(start) {
                    if i == start {
                        between.push(
                            line.get(start_match.full().len()..)
                                .unwrap_or("")
                                .to_string(),
                        );
                    } else if i == end
                        && let Some(m) = &end_match
                    {
                        between.push(
                            line.get(..line.len().saturating_sub(m.full().len()))
                                .unwrap_or("")
                                .to_string(),
                        );
                    } else {
                        between.push(line.clone());
                    }
                }
            }
            let handled = (transformer.replace)(
                cx,
                MultilineReplace {
                    root_node: root,
                    children: None,
                    start_match: &start_match,
                    end_match: end_match.as_ref(),
                    lines_in_between: Some(between),
                    is_import: true,
                },
            );
            if handled {
                return (true, end);
            }
            break;
        }
    }
    (false, start)
}

fn import_blocks(
    cx: &mut Cx,
    line: &str,
    root: NodeKey,
    element: &[Rc<ElementTransformer>],
    index: &TextFormatTransformersIndex,
    text_match: &[Rc<TextMatchTransformer>],
    should_preserve_new_lines: bool,
) {
    let text_node = cx.create_text_node(line);
    let paragraph = cx.create_paragraph_node();
    cx.append(paragraph, &[text_node]);
    cx.append(root, &[paragraph]);
    for transformer in element {
        if let Some(m) = transformer.reg_exp.exec(line) {
            let rest = line.get(m.full().len()..).unwrap_or("");
            cx.set_text_content(text_node, rest);
            if (transformer.replace)(cx, paragraph, &[text_node], &m, true) {
                break;
            }
        }
    }
    import_text_transformers(cx, text_node, index, text_match);
    if cx.has_node(paragraph) && cx.get_parent(paragraph).is_some() && !line.is_empty() {
        let previous = cx.get_previous_sibling(paragraph);
        if !should_preserve_new_lines
            && (cx.is_paragraph_node(previous)
                || cx.is_quote_node(previous)
                || cx.is_list(previous))
        {
            let previous = previous.expect("checked");
            let target = if cx.is_list(Some(previous)) {
                cx.get_last_descendant(previous).and_then(|last| {
                    cx.find_matching_parent(last, |cx, k| cx.is_list_item(Some(k)))
                })
            } else {
                Some(previous)
            };
            if let Some(target) = target
                && cx.get_text_content_size(target) > 0
            {
                let size = cx.get_children_size(target);
                let line_break = create_markdown_line_break_node(cx, target);
                let mut nodes = vec![line_break];
                nodes.extend(cx.get_children(paragraph));
                cx.splice(target, size, 0, &nodes);
                cx.remove(paragraph);
            }
        }
    }
}

fn normalize_markdown_text_node(cx: &mut Cx, text_node: NodeKey) {
    if !cx.has_node(text_node) || cx.is_tab(Some(text_node)) {
        return;
    }
    let text = cx.get_text_content(text_node);
    if !text.contains('\t') {
        return;
    }
    let format = cx.text_get_format(text_node);
    let style = cx.text_get_style(text_node).to_string();
    let mut nodes: Vec<NodeKey> = Vec::new();
    let mut start = 0;
    for (index, _) in text.match_indices('\t') {
        if index > start {
            let piece = cx.create_text_node(&text[start..index]);
            cx.text_set_format(piece, format);
            cx.text_set_style(piece, &style);
            nodes.push(piece);
        }
        nodes.push(cx.create_tab_node());
        start = index + 1;
    }
    if start < text.len() {
        let piece = cx.create_text_node(&text[start..]);
        cx.text_set_format(piece, format);
        cx.text_set_style(piece, &style);
        nodes.push(piece);
    }
    let parent = cx.get_parent_or_throw(text_node);
    let at = cx.get_index_within_parent(text_node).unwrap_or(0);
    cx.splice(parent, at, 1, &nodes);
}

// ---------------------------------------------------------------------------
// The inline pass
// ---------------------------------------------------------------------------

/// What an inline scan found: where, which transformer, and the match.
#[derive(Clone)]
pub struct FoundTextFormat {
    /// startIndex.
    pub start_index: usize,
    /// endIndex.
    pub end_index: usize,
    /// The transformer.
    pub transformer: Rc<TextFormatTransformer>,
    /// The match: [whole, tag, content].
    pub m: MatchArray,
    /// Whether the outermost format is a code span.
    pub is_code_span: bool,
}

/// What a text match scan found.
#[derive(Clone)]
pub struct FoundTextMatch {
    /// startIndex.
    pub start_index: usize,
    /// endIndex.
    pub end_index: usize,
    /// The transformer.
    pub transformer: Rc<TextMatchTransformer>,
    /// The match.
    pub m: MatchArray,
}

/// The nodes a transform split off and made.
#[derive(Default)]
pub struct ImportResult {
    /// The node the transform made (or formatted).
    pub transformed_node: Option<NodeKey>,
    /// The text before it, when split.
    pub node_before: Option<NodeKey>,
    /// The text after it, when split.
    pub node_after: Option<NodeKey>,
}

/// canContainTransformableMarkdown: text without the code format.
pub fn can_contain_transformable_markdown(cx: &Cx, node: Option<NodeKey>) -> bool {
    node.is_some_and(|n| {
        cx.has_node(n) && cx.is_text_node(Some(n)) && !cx.text_has_format(n, TextFormatType::Code)
    })
}

/// importTextTransformers: applies the outermost text format or text match,
/// then recurses into what it split off, and finally unescapes the text.
pub fn import_text_transformers(
    cx: &mut Cx,
    text_node: NodeKey,
    index: &TextFormatTransformersIndex,
    text_match: &[Rc<TextMatchTransformer>],
) {
    let mut found_format = find_outermost_text_format_transformer(cx, text_node, index);
    let mut found_match = find_outermost_text_match_transformer(cx, text_node, text_match);
    if let (Some(format), Some(m)) = (&found_format, &found_match) {
        if format.is_code_span {
            if m.start_index <= format.start_index && m.end_index >= format.end_index {
                found_format = None;
            } else {
                found_match = None;
            }
        } else if (format.start_index <= m.start_index && format.end_index >= m.end_index)
            || m.start_index > format.end_index
        {
            found_match = None;
        } else {
            found_format = None;
        }
    }
    let recurse = |cx: &mut Cx, result: &ImportResult| {
        for node in [
            result.node_after,
            result.node_before,
            result.transformed_node,
        ] {
            if can_contain_transformable_markdown(cx, node) {
                import_text_transformers(cx, node.expect("checked"), index, text_match);
            }
        }
    };
    if let Some(format) = found_format {
        let result = import_text_format_transformer(
            cx,
            text_node,
            format.start_index,
            format.end_index,
            &format.transformer,
            &format.m,
        );
        recurse(cx, &result);
    } else if let Some(m) = found_match {
        let Some(result) = import_found_text_match_transformer(
            cx,
            text_node,
            m.start_index,
            m.end_index,
            &m.transformer,
            &m.m,
        ) else {
            return;
        };
        recurse(cx, &result);
    }
    if cx.has_node(text_node) {
        let text = cx.get_text_content(text_node);
        let unescaped = unescape_text(&text);
        cx.set_text_content(text_node, &unescaped);
    }
}

// --- text match ---

/// findOutermostTextMatchTransformer.
pub fn find_outermost_text_match_transformer(
    cx: &Cx,
    text_node: NodeKey,
    text_match: &[Rc<TextMatchTransformer>],
) -> Option<FoundTextMatch> {
    let text = cx.get_text_content(text_node);
    let mut found: Option<FoundTextMatch> = None;
    for transformer in text_match {
        let (Some(_), Some(import)) = (&transformer.replace, &transformer.import_reg_exp) else {
            continue;
        };
        let Some(m) = import.exec(&text) else {
            continue;
        };
        let start = m.index;
        let end = match &transformer.get_end_index {
            Some(get) => get(cx, text_node, &m),
            None => Some(start + m.full().len()),
        };
        let Some(end) = end else {
            continue;
        };
        let better = match &found {
            None => true,
            Some(f) => start < f.start_index && (end > f.end_index || end <= f.start_index),
        };
        if better {
            found = Some(FoundTextMatch {
                start_index: start,
                end_index: end,
                transformer: transformer.clone(),
                m,
            });
        }
    }
    found
}

fn split_for_import(
    cx: &mut Cx,
    text_node: NodeKey,
    start: usize,
    end: usize,
) -> (Option<NodeKey>, Option<NodeKey>, Option<NodeKey>) {
    if start == 0 {
        let parts = cx.split_text(text_node, &[end]);
        (None, parts.first().copied(), parts.get(1).copied())
    } else {
        let parts = cx.split_text(text_node, &[start, end]);
        (
            parts.first().copied(),
            parts.get(1).copied(),
            parts.get(2).copied(),
        )
    }
}

/// importFoundTextMatchTransformer.
pub fn import_found_text_match_transformer(
    cx: &mut Cx,
    text_node: NodeKey,
    start: usize,
    end: usize,
    transformer: &TextMatchTransformer,
    m: &MatchArray,
) -> Option<ImportResult> {
    let (before, transformed, after) = split_for_import(cx, text_node, start, end);
    let replace = transformer.replace.as_ref()?;
    let transformed = transformed?;
    let made = replace(cx, transformed, m);
    Some(ImportResult {
        transformed_node: made,
        node_before: before,
        node_after: after,
    })
}

// --- text format ---

struct CodeSpan {
    start_index: usize,
    end_index: usize,
    content: String,
}

fn is_escaped(text: &str, index: usize) -> bool {
    let b = text.as_bytes();
    let mut count = 0;
    let mut i = index;
    while i > 0 && b[i - 1] == b'\\' {
        count += 1;
        i -= 1;
    }
    count % 2 == 1
}

fn scan_code_spans(text: &str) -> Vec<CodeSpan> {
    let b = text.as_bytes();
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\x60' {
            let mut len = 1;
            while i + len < b.len() && b[i + len] == b'\x60' {
                len += 1;
            }
            runs.push((i, len));
            i += len;
        } else {
            i += 1;
        }
    }
    let mut spans = Vec::new();
    let mut open = 0;
    while open < runs.len() {
        let (opener_index, opener_len) = runs[open];
        if is_escaped(text, opener_index) {
            open += 1;
            continue;
        }
        let close = (open + 1..runs.len()).find(|&c| runs[c].1 == opener_len);
        let Some(close) = close else {
            open += 1;
            continue;
        };
        let (closer_index, closer_len) = runs[close];
        let mut content = &text[opener_index + opener_len..closer_index];
        if content.len() >= 2
            && content.starts_with(' ')
            && content.ends_with(' ')
            && content.bytes().any(|c| c != b' ')
        {
            content = &content[1..content.len() - 1];
        }
        spans.push(CodeSpan {
            start_index: opener_index,
            end_index: closer_index + closer_len,
            content: content.to_string(),
        });
        open = close + 1;
    }
    spans
}

#[derive(Clone, Debug)]
struct Delimiter {
    index: usize,
    ch: char,
    /// The run's length in characters.
    length: usize,
    can_open: bool,
    can_close: bool,
    active: bool,
}

fn is_flanking(text: &str, index: usize, end: usize, is_left: bool) -> bool {
    let before = char_before(text, index);
    let after = char_at(text, end);
    let (primary, secondary) = if is_left {
        (after, before)
    } else {
        (before, after)
    };
    let Some(primary) = primary else {
        return false;
    };
    if is_whitespace(primary) {
        return false;
    }
    if !is_punctuation(primary) {
        return true;
    }
    secondary.is_none_or(|s| is_whitespace(s) || is_punctuation(s))
}

fn can_emphasis(ch: char, text: &str, index: usize, end: usize, is_open: bool) -> bool {
    if !is_flanking(text, index, end, is_open) {
        return false;
    }
    if ch == '*' {
        return true;
    }
    if ch == '_' {
        if !is_flanking(text, index, end, !is_open) {
            return true;
        }
        let adjacent = if is_open {
            char_before(text, index)
        } else {
            char_at(text, end)
        };
        return adjacent.is_some_and(is_punctuation);
    }
    true
}

fn scan_delimiters(
    text: &str,
    index: &TextFormatTransformersIndex,
    exclude: &[(usize, usize)],
) -> Vec<Delimiter> {
    let delimiter_chars: Vec<char> = index
        .transformers_by_tag
        .iter()
        .filter_map(|(tag, _)| tag.chars().next())
        .filter(|&c| c != '\u{60}')
        .collect();
    let mut delimiters = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let ch = char_at(text, i).expect("in bounds");
        let ch_len = ch.len_utf8();
        if !delimiter_chars.contains(&ch)
            || is_escaped(text, i)
            || exclude.iter().any(|&(s, e)| i >= s && i < e)
        {
            i += ch_len;
            continue;
        }
        let mut len = 1;
        while char_at(text, i + len * ch_len) == Some(ch) {
            len += 1;
        }
        let end = i + len * ch_len;
        let can_open = can_emphasis(ch, text, i, end, true);
        let can_close = can_emphasis(ch, text, i, end, false);
        if can_open || can_close {
            delimiters.push(Delimiter {
                index: i,
                ch,
                length: len,
                can_open,
                can_close,
                active: true,
            });
        }
        i = end;
    }
    delimiters
}

struct EmphasisMatch {
    start_index: usize,
    end_index: usize,
    tag: String,
    content: String,
}

fn process_emphasis(
    text: &str,
    delimiters: &mut [Delimiter],
    index: &TextFormatTransformersIndex,
) -> Option<EmphasisMatch> {
    let mut openers_bottom: Vec<(String, isize)> = Vec::new();
    let mut current = 0;
    let mut result: Option<EmphasisMatch> = None;
    while current < delimiters.len() {
        let closer = delimiters[current].clone();
        if !closer.active || !closer.can_close || closer.length == 0 {
            current += 1;
            continue;
        }
        let bottom_key = format!("{}{}{}", closer.ch, closer.can_open, closer.length % 3);
        let bottom = openers_bottom
            .iter()
            .find(|(k, _)| *k == bottom_key)
            .map_or(-1, |(_, v)| *v);
        let mut found = false;
        let mut open_idx = current as isize - 1;
        while open_idx > bottom {
            let oi = open_idx as usize;
            let opener = delimiters[oi].clone();
            open_idx -= 1;
            if !opener.active || !opener.can_open || opener.length == 0 || opener.ch != closer.ch {
                continue;
            }
            let closer_now = &delimiters[current];
            if opener.can_close || closer_now.can_open {
                let sum = opener.length + closer_now.length;
                if sum.is_multiple_of(3)
                    && !opener.length.is_multiple_of(3)
                    && !closer_now.length.is_multiple_of(3)
                {
                    continue;
                }
            }
            let max_len = opener.length.min(closer_now.length);
            let mut candidates: Vec<&String> = index
                .transformers_by_tag
                .iter()
                .map(|(t, _)| t)
                .filter(|t| t.starts_with(opener.ch) && t.chars().count() <= max_len)
                .collect();
            candidates.sort_by_key(|t| std::cmp::Reverse(t.chars().count()));
            let Some(tag) = candidates.first().map(|t| t.to_string()) else {
                continue;
            };
            found = true;
            let match_len = tag.chars().count();
            let ch_len = opener.ch.len_utf8();
            let closer_index = closer_now.index;
            let m = EmphasisMatch {
                content: text[opener.index + opener.length * ch_len..closer_index].to_string(),
                end_index: closer_index + match_len * ch_len,
                start_index: opener.index + (opener.length - match_len) * ch_len,
                tag,
            };
            let better = match &result {
                None => true,
                Some(r) => {
                    m.start_index < r.start_index
                        || (m.start_index == r.start_index && m.end_index > r.end_index)
                }
            };
            if better {
                result = Some(m);
            }
            for d in delimiters.iter_mut().take(current).skip(oi + 1) {
                d.active = false;
            }
            delimiters[oi].length -= match_len;
            delimiters[current].length -= match_len;
            delimiters[oi].active = delimiters[oi].length > 0;
            if delimiters[current].length > 0 {
                delimiters[current].index += match_len * ch_len;
            } else {
                delimiters[current].active = false;
                current += 1;
            }
            break;
        }
        if !found {
            let value = current as isize - 1;
            match openers_bottom.iter_mut().find(|(k, _)| *k == bottom_key) {
                Some(entry) => entry.1 = value,
                None => openers_bottom.push((bottom_key, value)),
            }
            if !delimiters[current].can_open {
                delimiters[current].active = false;
            }
            current += 1;
        }
    }
    result
}

/// findOutermostTextFormatTransformer: the outermost code span or emphasis
/// in the text node.
pub fn find_outermost_text_format_transformer(
    cx: &Cx,
    text_node: NodeKey,
    index: &TextFormatTransformersIndex,
) -> Option<FoundTextFormat> {
    let text = cx.get_text_content(text_node);
    let code_transformer = index.by_tag("\u{60}").cloned();
    let mut exclude: Vec<(usize, usize)> = Vec::new();
    let mut code_match: Option<CodeSpan> = None;
    if code_transformer.is_some() {
        for span in scan_code_spans(&text) {
            exclude.push((span.start_index, span.end_index));
            if code_match.is_none() {
                code_match = Some(span);
            }
        }
    }
    let mut delimiters = scan_delimiters(&text, index, &exclude);
    let emphasis = if delimiters.is_empty() {
        None
    } else {
        process_emphasis(&text, &mut delimiters, index)
    };
    let (start, end, tag, content, transformer, is_code) = match (code_match, emphasis) {
        (Some(code), Some(em)) => {
            if em.start_index <= code.start_index && em.end_index >= code.end_index {
                let t = index.by_tag(&em.tag)?.clone();
                (em.start_index, em.end_index, em.tag, em.content, t, false)
            } else {
                let t = code_transformer?;
                (
                    code.start_index,
                    code.end_index,
                    "\u{60}".to_string(),
                    code.content,
                    t,
                    true,
                )
            }
        }
        (Some(code), None) => {
            let t = code_transformer?;
            (
                code.start_index,
                code.end_index,
                "\u{60}".to_string(),
                code.content,
                t,
                true,
            )
        }
        (None, Some(em)) => {
            let t = index.by_tag(&em.tag)?.clone();
            (em.start_index, em.end_index, em.tag, em.content, t, false)
        }
        (None, None) => return None,
    };
    let m = MatchArray::new(
        vec![Some(text[start..end].to_string()), Some(tag), Some(content)],
        start,
        &text,
    );
    Some(FoundTextFormat {
        start_index: start,
        end_index: end,
        transformer,
        m,
        is_code_span: is_code,
    })
}

/// importTextFormatTransformer: cuts the match out of the text node, sets
/// its text to the content and applies the transformer's formats.
pub fn import_text_format_transformer(
    cx: &mut Cx,
    text_node: NodeKey,
    start: usize,
    end: usize,
    transformer: &TextFormatTransformer,
    m: &MatchArray,
) -> ImportResult {
    let text = cx.get_text_content(text_node);
    let (before, transformed, after) = if m.full() == text {
        (None, Some(text_node), None)
    } else {
        split_for_import(cx, text_node, start, end)
    };
    let Some(transformed) = transformed else {
        return ImportResult::default();
    };
    cx.set_text_content(transformed, m.at(2));
    for &format in &transformer.format {
        if !cx.text_has_format(transformed, format) {
            cx.text_toggle_format(transformed, format);
        }
    }
    ImportResult {
        transformed_node: Some(transformed),
        node_before: before,
        node_after: after,
    }
}

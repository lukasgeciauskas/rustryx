//! $convertToMarkdownKeepingTimeLinear: Lexical's Markdown export with every
//! long run of spaces inside a text exported as private-use stand-ins and put
//! back, as upstream does to keep its export linear in the text.
//!
//! Upstream: packages/richtext/src/markdownSpaceRuns.ts.

use std::collections::HashMap;

use super::character_references::absent_characters;
use super::js::is_js_whitespace;
use super::lexical_markdown::{ExportCx, MdNode, Transformer, export_markdown};
use crate::lexical::{NodeType, TextFormatType};

/// The runs of whitespace inside text (/(?<=\S)\s{64,}(?=\S)/g): byte
/// ranges of each maximal run of at least 64 whitespace characters with
/// other characters on both sides.
fn inner_space_runs(text: &str) -> Vec<(usize, usize)> {
    let mut runs = Vec::new();
    let mut chars = text.char_indices().peekable();
    let mut previous_is_content = false;
    while let Some((start, c)) = chars.next() {
        if !is_js_whitespace(c) {
            previous_is_content = true;
            continue;
        }
        let mut count = 1;
        let mut end = start + c.len_utf8();
        while let Some(&(i, n)) = chars.peek() {
            if !is_js_whitespace(n) {
                break;
            }
            count += 1;
            end = i + n.len_utf8();
            chars.next();
        }
        if previous_is_content && count >= 64 && chars.peek().is_some() {
            runs.push((start, end));
        }
        previous_is_content = false;
    }
    runs
}

fn is_literal_text(ecx: &ExportCx<'_>, node: MdNode) -> bool {
    ecx.is_text(node)
        && (ecx.has_format(node, TextFormatType::Code)
            || ecx
                .parent(node)
                .is_some_and(|p| ecx.cx().node(p).node_type() == NodeType::Code))
}

fn find_runs(ecx: &ExportCx<'_>, node: MdNode, spaces: &mut Vec<char>) {
    if ecx.is_text(node) {
        if !is_literal_text(ecx, node) {
            let text = ecx.text_content(node);
            for (s, e) in inner_space_runs(&text) {
                for c in text[s..e].chars() {
                    if !spaces.contains(&c) {
                        spaces.push(c);
                    }
                }
            }
        }
    } else if ecx.is_element(node) && ecx.node_type(node) != NodeType::Code {
        for child in ecx.children(node) {
            find_runs(ecx, child, spaces);
        }
    }
}

fn collect(ecx: &ExportCx<'_>, node: MdNode, written: &mut String) {
    if ecx.node_type(node) != NodeType::Root {
        written.push_str(
            &serde_json::Value::Object(ecx.cx().export_node_json(ecx.key(node))).to_string(),
        );
    }
    if ecx.is_text(node) {
        written.push_str(&ecx.text_content(node));
    } else if ecx.is_element(node) {
        for child in ecx.children(node) {
            collect(ecx, child, written);
        }
    }
}

fn views_of(
    ecx: &ExportCx<'_>,
    nodes: &[MdNode],
    stand_ins: &HashMap<char, char>,
    placed: &mut usize,
) -> Vec<MdNode> {
    let views: Vec<MdNode> = nodes
        .iter()
        .map(|n| view_of(ecx, *n, stand_ins, placed))
        .collect();
    for (index, view) in views.iter().enumerate() {
        if *view != nodes[index] {
            let prev = index.checked_sub(1).map(|i| views[i]);
            let next = views.get(index + 1).copied();
            ecx.set_siblings(*view, prev, next);
        }
    }
    views
}

fn view_of(
    ecx: &ExportCx<'_>,
    node: MdNode,
    stand_ins: &HashMap<char, char>,
    placed: &mut usize,
) -> MdNode {
    if ecx.is_text(node) {
        if is_literal_text(ecx, node) {
            return node;
        }
        let text = ecx.text_content(node);
        let runs = inner_space_runs(&text);
        if runs.is_empty() {
            return node;
        }
        let mut stood = String::with_capacity(text.len());
        let mut copied = 0;
        for (s, e) in runs {
            stood.push_str(&text[copied..s]);
            for c in text[s..e].chars() {
                *placed += 1;
                stood.push(stand_ins.get(&c).copied().unwrap_or(c));
            }
            copied = e;
        }
        stood.push_str(&text[copied..]);
        if stood == text {
            return node;
        }
        return ecx.text_view(node, stood);
    }
    if ecx.is_element(node) && ecx.node_type(node) != NodeType::Code {
        let original = ecx.children(node);
        let children = views_of(ecx, &original, stand_ins, placed);
        if children == original {
            return node;
        }
        return ecx.element_view(node, children);
    }
    node
}

/// $convertToMarkdownKeepingTimeLinear(transformers, root): the Markdown of
/// root's children, read through views that hold stand-ins for long inner
/// runs of spaces, put back afterwards.
pub fn convert_to_markdown_keeping_time_linear(
    ecx: &ExportCx<'_>,
    transformers: &[Transformer],
    root: MdNode,
) -> String {
    let mut spaces: Vec<char> = Vec::new();
    for child in ecx.children(root) {
        find_runs(ecx, child, &mut spaces);
    }
    if spaces.is_empty() {
        return export_markdown(ecx, transformers, Some(root), false);
    }
    let mut written = String::new();
    for child in ecx.children(root) {
        collect(ecx, child, &mut written);
    }
    let mut free = absent_characters(&written);
    let mut stand_ins: HashMap<char, char> = HashMap::new();
    let mut order: Vec<(char, char)> = Vec::new();
    for space in spaces {
        let Some(stand_in) = free.next() else {
            return export_markdown(ecx, transformers, Some(root), false);
        };
        stand_ins.insert(space, stand_in);
        order.push((space, stand_in));
    }
    let mut placed = 0;
    let children = views_of(ecx, &ecx.children(root), &stand_ins, &mut placed);
    let view = ecx.element_view(root, children);
    let mut markdown = export_markdown(ecx, transformers, Some(view), false);
    let found: usize = order
        .iter()
        .map(|(_, s)| markdown.matches(*s).count())
        .sum();
    if found != placed {
        return export_markdown(ecx, transformers, Some(root), false);
    }
    for (space, stand_in) in order {
        markdown = markdown.replace(stand_in, &space.to_string());
    }
    markdown
}

//! @lexical/markdown 0.52: Markdown import and export through transformers,
//! the standard transformers, and the typing shortcuts.
//!
//! [convert_from_markdown_string] and [convert_to_markdown_string] are
//! $convertFromMarkdownString and $convertToMarkdownString; they run inside
//! an editor update or read ([Cx]). A caller teaches them a construct with
//! its own [Transformer]s, built from the four transformer types.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): lexical-markdown/src/index.ts.

pub mod export;
pub mod import;
pub mod shortcuts;
pub mod transformers;
pub mod types;
pub mod utils;

pub use export::{
    ExportCx, MdNode, View, ViewKind, export_markdown, export_selection_markdown,
    get_code_span_delimiter,
};
pub use import::import_markdown_nodes;
pub use shortcuts::register_markdown_shortcuts;
pub use transformers::{
    bold_italic_star, bold_italic_underscore, bold_star, bold_underscore, check_list, code,
    code_fence_state, code_meta_state, create_markdown_line_break_node, element_transformers,
    hard_line_break_state, heading, highlight, inline_code, is_table_row_divider, italic_star,
    italic_underscore, link, list_marker_state, multiline_element_transformers, normalize_markdown,
    ordered_list, parse_markdown_hard_line_break, quote, strikethrough, text_format_transformers,
    text_match_transformers, transformers, unordered_list,
};
pub use types::*;

use crate::lexical::{Cx, NodeKey, Selection};

/// $convertFromMarkdownString(markdown, transformers, node,
/// shouldPreserveNewLines, shouldMergeAdjacentLines): replaces node's
/// children (the root's when node is None) with the imported Markdown. The
/// selection, when there is one, moves to the start.
pub fn convert_from_markdown_string(
    cx: &mut Cx,
    markdown: &str,
    transformers: &[Transformer],
    node: Option<NodeKey>,
    should_preserve_new_lines: bool,
    should_merge_adjacent_lines: bool,
) {
    let sanitized = if should_preserve_new_lines {
        markdown.to_string()
    } else {
        normalize_markdown(markdown, should_merge_adjacent_lines)
    };
    let root = node.unwrap_or(NodeKey::ROOT);
    cx.clear(root);
    import_markdown_nodes(
        cx,
        &sanitized,
        root,
        transformers,
        should_preserve_new_lines,
    );
    if cx.get_selection().is_some() {
        cx.select_start(root);
    }
}

/// $generateNodesFromMarkdownString: the imported nodes, not attached to the
/// document, for insertNodes.
pub fn generate_nodes_from_markdown_string(
    cx: &mut Cx,
    markdown: &str,
    transformers: &[Transformer],
    should_preserve_new_lines: bool,
    should_merge_adjacent_lines: bool,
) -> Vec<NodeKey> {
    let sanitized = if should_preserve_new_lines {
        markdown.to_string()
    } else {
        normalize_markdown(markdown, should_merge_adjacent_lines)
    };
    let container = cx.create_artificial_node();
    import_markdown_nodes(
        cx,
        &sanitized,
        container,
        transformers,
        should_preserve_new_lines,
    );
    let children = cx.get_children(container);
    for &child in &children {
        cx.remove(child);
    }
    children
}

/// $convertToMarkdownString(transformers, node, shouldPreserveNewLines):
/// the Markdown of node's children (the root's when node is None).
pub fn convert_to_markdown_string(
    cx: &Cx,
    transformers: &[Transformer],
    node: Option<NodeKey>,
    should_preserve_new_lines: bool,
) -> String {
    let ecx = ExportCx::new(cx);
    export_markdown(
        &ecx,
        transformers,
        node.map(MdNode::Node),
        should_preserve_new_lines,
    )
}

/// $convertSelectionToMarkdownString: the Markdown of the selected content
/// ("" for no selection or a collapsed range).
pub fn convert_selection_to_markdown_string(
    cx: &Cx,
    transformers: &[Transformer],
    selection: Option<&Selection>,
    should_preserve_new_lines: bool,
) -> String {
    let Some(selection) = selection else {
        return String::new();
    };
    if let Selection::Range(range) = selection
        && range.is_collapsed()
    {
        return String::new();
    }
    export_selection_markdown(cx, transformers, selection, should_preserve_new_lines)
}

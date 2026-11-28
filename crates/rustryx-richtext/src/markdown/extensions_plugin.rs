//! The parts of upstream's MarkdownExtensionsPlugin that are not drawing:
//! deriveExtensionNode (each stored node derived again from its source with
//! the adopted plugins, spec AST-064 FR11), the formats a node is drawn
//! inside, the text-format command that takes plugin nodes along, and the
//! redraw after the adopted plugins change. The editor surface draws the
//! nodes (MarkdownPluginNodeRenderer's place).
//!
//! Upstream: packages/richtext/src/internal/MarkdownExtensionsPlugin.tsx.

use rustryx_markdown::ast::{Block, ExtensionNode, Phrasing};
use rustryx_markdown::plugins::MarkdownPlugin;
use rustryx_markdown::{ParseOptions, parse_inline_ast, parse_markdown_ast};

use super::extension_node::{
    ExtensionDisplayKind, RichTextExtensionNodeFacts, extension_has_format, extension_is_inline,
    extension_set_format_flag, first_selected_text, is_rich_text_extension_node,
};
use crate::lexical::{
    COMMAND_PRIORITY_LOW, Cx, Editor, FORMAT_TEXT_COMMAND, HISTORY_MERGE_TAG, NodeKey,
    RangeSelection, Selection, TextFormatType, Unregister, UpdateOptions,
};

/// deriveExtensionNode(facts, plugins): the node core derives from a stored
/// node's source with plugins, or None when no adopted plugin of the same
/// protocol version reads that exact source as that node.
pub fn derive_extension_node(
    facts: &RichTextExtensionNodeFacts,
    plugins: &[MarkdownPlugin],
) -> Option<ExtensionNode> {
    let plugin = plugins.iter().find(|p| p.name() == facts.plugin)?;
    if plugin.api_version() as f64 != facts.api_version {
        return None;
    }
    let options = ParseOptions {
        plugins: vec![plugin.clone()],
        ..ParseOptions::default()
    };
    let extension = match facts.display {
        ExtensionDisplayKind::Inline => {
            match parse_inline_ast(&facts.source, &options).as_slice() {
                [Phrasing::Extension(node)] => node.clone(),
                _ => return None,
            }
        }
        ExtensionDisplayKind::Block => match parse_markdown_ast(&facts.source, &options)
            .children
            .as_slice()
        {
            [Block::Extension(node)] => node.clone(),
            _ => return None,
        },
    };
    let display_matches = matches!(
        (extension.display, facts.display),
        (
            rustryx_markdown::ast::ExtensionDisplay::Inline,
            ExtensionDisplayKind::Inline
        ) | (
            rustryx_markdown::ast::ExtensionDisplay::Block,
            ExtensionDisplayKind::Block
        )
    );
    (extension.plugin == facts.plugin
        && extension.name == facts.name
        && display_matches
        && extension.source.as_deref() == Some(facts.source.as_str()))
    .then_some(extension)
}

/// MARKS: the formats a plugin node can sit inside, outermost first, with the
/// element each draws as (a deletion, then emphasis, then strong).
pub const MARKS: [(TextFormatType, &str); 3] = [
    (TextFormatType::Strikethrough, "del"),
    (TextFormatType::Italic, "em"),
    (TextFormatType::Bold, "strong"),
];

/// The marks a node with format is drawn inside, outermost first.
pub fn marks_of(format: u32) -> Vec<(TextFormatType, &'static str)> {
    MARKS
        .iter()
        .copied()
        .filter(|(f, _)| format & f.bit() != 0)
        .collect()
}

/// $nextTextFormat: whether format will be on for the text a range selects
/// once it is toggled; None when it selects no text.
pub fn next_text_format(
    cx: &Cx,
    selection: &RangeSelection,
    format: TextFormatType,
) -> Option<bool> {
    let first = first_selected_text(cx, selection)?;
    Some(cx.text_get_format_flags(first, format, None) & format.bit() != 0)
}

/// The inline plugin nodes a selection touches.
fn selected_inline_extensions(cx: &Cx, selection: &Selection) -> Vec<NodeKey> {
    cx.selection_nodes_of(selection)
        .into_iter()
        .filter(|n| is_rich_text_extension_node(cx, Some(*n)) && extension_is_inline(cx, *n))
        .collect()
}

/// The FORMAT_TEXT_COMMAND handler: bold, italic or strikethrough toggled on
/// a selection takes the plugin nodes in it along, and a selection of nodes
/// alone toggles them by themselves.
pub fn format_extension_nodes(cx: &mut Cx, format: TextFormatType) -> bool {
    if !MARKS.iter().any(|(f, _)| *f == format) {
        return false;
    }
    let Some(selection) = cx.get_selection().cloned() else {
        return false;
    };
    let nodes = selected_inline_extensions(cx, &selection);
    if nodes.is_empty() {
        return false;
    }
    let text_state = match &selection {
        Selection::Range(range) => next_text_format(cx, range, format),
        _ => None,
    };
    if matches!(selection, Selection::Range(_)) {
        cx.selection_format_text(format, None);
    }
    let is_on =
        text_state.unwrap_or_else(|| !nodes.iter().all(|n| extension_has_format(cx, *n, format)));
    for node in nodes {
        extension_set_format_flag(cx, node, format, is_on);
    }
    true
}

/// Registers format_extension_nodes on FORMAT_TEXT_COMMAND (low priority),
/// as MarkdownExtensionsPlugin does.
pub fn register_extension_formatting(editor: &Editor) -> Unregister {
    editor.register_command(
        &FORMAT_TEXT_COMMAND,
        |cx: &mut Cx, format: &TextFormatType| format_extension_nodes(cx, *format),
        COMMAND_PRIORITY_LOW,
    )
}

/// redrawExtensionNodes: marks every plugin node dirty so the editor draws
/// it again (after its decorator changes); merged into history, not an edit.
pub fn redraw_extension_nodes(editor: &Editor) {
    editor.update_with(
        |cx: &mut Cx| {
            let root = cx.get_root();
            for d in cx.dfs(Some(root), None) {
                if is_rich_text_extension_node(cx, Some(d.node)) {
                    cx.mark_dirty(d.node);
                }
            }
        },
        UpdateOptions::tag(HISTORY_MERGE_TAG),
    );
}

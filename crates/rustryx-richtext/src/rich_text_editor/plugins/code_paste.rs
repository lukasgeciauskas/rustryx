//! CodePastePlugin (upstream internal/CodePastePlugin.tsx, spec AST-062 FR3):
//! rich content pasted or dropped into a code block goes in as plain lines of
//! code: the clipboard's plain text, or else one line per pasted block.

use crate::lexical::{
    COMMAND_PRIORITY_LOW, ClipboardEvent, Cx, Editor, NodeKey, NodeType, PASTE_COMMAND, PASTE_TAG,
    SELECTION_INSERT_CLIPBOARD_NODES_COMMAND, Selection, Unregister, merge_register,
};

/// Clipboard types that carry more than plain text.
const RICH_TYPES: [&str; 2] = ["text/html", "application/x-lexical-editor"];

/// $startsInCodeBlock: whether content inserted at the selection lands in a
/// code block (a link may sit between the text and its block).
pub fn starts_in_code_block(cx: &Cx, selection: Option<&Selection>) -> bool {
    let Some(Selection::Range(r)) = selection else {
        return false;
    };
    let start = if cx.point_is_before(&r.focus, &r.anchor) {
        r.focus
    } else {
        r.anchor
    };
    cx.find_matching_parent(start.key, |cx, k| cx.node(k).node_type() == NodeType::Code)
        .is_some()
}

/// $plainLinesOf: clipboard nodes as plain lines, each block's text on a
/// line of its own and inline content between blocks on one line.
pub fn plain_lines_of(cx: &Cx, nodes: &[NodeKey]) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut inline: Option<String> = None;
    fn visit(cx: &Cx, node: NodeKey, lines: &mut Vec<String>, inline: &mut Option<String>) {
        if cx.is_inline(node) || !cx.node(node).is_element() && !cx.node(node).is_decorator() {
            inline
                .get_or_insert_with(String::new)
                .push_str(&cx.get_text_content(node));
            return;
        }
        if let Some(text) = inline.take() {
            lines.push(text);
        }
        let children = cx.get_children(node);
        if cx.node(node).is_element()
            && children.iter().any(|c| {
                !cx.is_inline(*c) && (cx.node(*c).is_element() || cx.node(*c).is_decorator())
            })
        {
            for child in children {
                visit(cx, child, lines, inline);
            }
            if let Some(text) = inline.take() {
                lines.push(text);
            }
        } else {
            lines.push(cx.get_text_content(node));
        }
    }
    for &node in nodes {
        visit(cx, node, &mut lines, &mut inline);
    }
    if let Some(text) = inline {
        lines.push(text);
    }
    lines.join("\n")
}

/// Registers the paste rules, ahead of the rich text paste.
pub fn register_code_paste(editor: &Editor) -> Unregister {
    let ed = editor.clone();
    merge_register(vec![
        editor.register_command(
            &PASTE_COMMAND,
            move |cx: &mut Cx, event: &ClipboardEvent| {
                let data = event.clipboard_data.borrow().clone();
                let types = data.types();
                if !ed.is_editable() || !RICH_TYPES.iter().any(|t| types.iter().any(|x| x == t)) {
                    return false;
                }
                let text = data.get_data("text/plain");
                let selection = cx.get_selection().cloned();
                if text.is_empty() || !starts_in_code_block(cx, selection.as_ref()) {
                    return false;
                }
                event.prevent_default();
                cx.add_update_tag(PASTE_TAG);
                cx.selection_insert_raw_text(&text);
                true
            },
            COMMAND_PRIORITY_LOW,
        ),
        editor.register_command(
            &SELECTION_INSERT_CLIPBOARD_NODES_COMMAND,
            |cx: &mut Cx, nodes: &Vec<NodeKey>| {
                let selection = cx.get_selection().cloned();
                if !starts_in_code_block(cx, selection.as_ref()) {
                    return false;
                }
                let text = plain_lines_of(cx, nodes);
                cx.selection_insert_raw_text(&text);
                true
            },
            COMMAND_PRIORITY_LOW,
        ),
    ])
}

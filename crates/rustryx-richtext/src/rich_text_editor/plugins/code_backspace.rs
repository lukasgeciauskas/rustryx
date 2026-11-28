//! CodeBackspacePlugin (upstream internal/CodeBackspacePlugin.tsx): Backspace
//! at the very start of a code block turns the block into a paragraph holding
//! its lines, instead of Lexical's merge into the block above.

use crate::lexical::{
    COMMAND_PRIORITY_LOW, Cx, DELETE_CHARACTER_COMMAND, Editor, NodeKey, NodeType, Unregister,
};

/// $codeBlockAtCaretStart: the code block whose very start holds a collapsed
/// caret (offset 0 of the block or of its first child).
fn code_block_at_caret_start(cx: &Cx) -> Option<NodeKey> {
    let sel = cx.range_selection()?;
    if !sel.is_collapsed() || sel.anchor.offset != 0 {
        return None;
    }
    let node = sel.anchor.key;
    let code = if cx.node(node).node_type() == NodeType::Code {
        node
    } else {
        cx.get_parent(node)?
    };
    if cx.node(code).node_type() != NodeType::Code {
        return None;
    }
    (node == code || Some(node) == cx.get_first_child(code)).then_some(code)
}

/// $paragraphOfLines: a paragraph of the code's lines, each after a line
/// break, with the trailing empty lines dropped.
fn paragraph_of_lines(cx: &mut Cx, code: NodeKey) -> NodeKey {
    let paragraph = cx.create_paragraph_node();
    let text = cx.get_text_content(code);
    let text = text.trim_end_matches('\n');
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            let br = cx.create_line_break_node();
            cx.append(paragraph, &[br]);
        }
        if !line.is_empty() {
            let t = cx.create_text_node(line);
            cx.append(paragraph, &[t]);
        }
    }
    paragraph
}

/// Registers the Backspace rule, ahead of the rich text deletion.
pub fn register_code_backspace(editor: &Editor) -> Unregister {
    let ed = editor.clone();
    editor.register_command(
        &DELETE_CHARACTER_COMMAND,
        move |cx: &mut Cx, is_backward: &bool| {
            if !*is_backward || !ed.is_editable() {
                return false;
            }
            let Some(code) = code_block_at_caret_start(cx) else {
                return false;
            };
            let paragraph = paragraph_of_lines(cx, code);
            cx.replace(code, paragraph, false);
            cx.select_start(paragraph);
            true
        },
        COMMAND_PRIORITY_LOW,
    )
}

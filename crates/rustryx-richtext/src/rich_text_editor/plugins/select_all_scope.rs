//! SelectAllScopePlugin (upstream internal/SelectAllScopePlugin.tsx): Cmd+A
//! (Ctrl+A elsewhere) selects the code block or table cell holding the caret
//! first, and the whole document on the next press.

use crate::lexical::{
    COMMAND_PRIORITY_NORMAL, Cx, Editor, KeyEvent, NodeKey, NodeType, SELECT_ALL_COMMAND,
    Unregister,
};

fn is_scope(cx: &Cx, key: NodeKey) -> bool {
    matches!(
        cx.node(key).node_type(),
        NodeType::Code | NodeType::TableCell
    )
}

fn scopes_of(cx: &Cx, key: NodeKey) -> Vec<NodeKey> {
    let mut out = Vec::new();
    let mut at = Some(key);
    while let Some(k) = at {
        if is_scope(cx, k) {
            out.push(k);
        }
        at = cx.get_parent(k);
    }
    out
}

/// $selectScope: selects the innermost scope holding the whole selection that
/// is not yet fully selected.
pub fn select_scope(cx: &mut Cx) -> bool {
    let Some(sel) = cx.range_selection().cloned() else {
        return false;
    };
    let focus_scopes = scopes_of(cx, sel.focus.key);
    for scope in scopes_of(cx, sel.anchor.key) {
        if focus_scopes.contains(&scope) && !cx.is_block_fully_selected(scope, &sel) {
            let size = cx.get_children_size(scope);
            cx.select(scope, Some(0), Some(size));
            return true;
        }
    }
    false
}

/// Registers the scoped select all.
pub fn register_select_all_scope(editor: &Editor) -> Unregister {
    let ed = editor.clone();
    editor.register_command(
        &SELECT_ALL_COMMAND,
        move |cx: &mut Cx, _: &KeyEvent| ed.is_editable() && select_scope(cx),
        COMMAND_PRIORITY_NORMAL,
    )
}

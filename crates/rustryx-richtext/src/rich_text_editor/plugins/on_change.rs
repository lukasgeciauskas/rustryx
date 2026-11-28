//! OnChangePlugin as upstream mounts it (ignoreHistoryMergeTagChange,
//! ignoreSelectionChange): the caller hears every committed change of the
//! content, not selection moves, history merges or the initial state.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms):
//! @lexical/react/src/LexicalOnChangePlugin.ts.

use std::rc::Rc;

use crate::lexical::{Editor, EditorState, HISTORY_MERGE_TAG, Unregister};

/// Told the committed state, the editor and the update's tags.
pub type OnChangeFn = Rc<dyn Fn(&EditorState, &Editor, &[String])>;

/// Registers on_change.
pub fn register_on_change(editor: &Editor, on_change: OnChangeFn) -> Unregister {
    let ed = editor.clone();
    editor.register_update_listener(move |p| {
        if (p.dirty_elements.is_empty() && p.dirty_leaves.is_empty())
            || p.has_tag(HISTORY_MERGE_TAG)
            || p.prev_editor_state.is_empty()
        {
            return;
        }
        on_change(&p.editor_state, &ed, &p.tags);
    })
}

//! TaskCheckboxPlugin (upstream internal/TaskCheckboxPlugin.tsx, spec AST-061
//! FR5): every task item (an item of a check list, or a bulleted item with
//! task state) shows a real checkbox in its marker's place, drawn by the
//! surface as core Markdown draws task lists. Toggling it, or Mod+Enter in
//! the item, checks the item in the editor; it is read-only in a read-only or
//! disabled editor and in RichTextView. The checkboxes take no tab stop of
//! their own.

use crate::lexical::{Editor, Unregister};
use crate::markdown::task_list::register_task_list_editing;

/// Registers Enter and Mod+Enter in task items, unless read_only.
pub fn register_task_checkbox(editor: &Editor, read_only: bool) -> Unregister {
    if read_only {
        return Box::new(|| {});
    }
    register_task_list_editing(editor)
}

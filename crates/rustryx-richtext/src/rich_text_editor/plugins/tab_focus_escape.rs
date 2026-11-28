//! TabFocusEscapePlugin (upstream RichTextEditor.tsx; WCAG 2.1.2 No Keyboard
//! Trap): after Escape, the next Tab or Shift+Tab moves focus out of the
//! editor instead of indenting; any other key, or leaving the editor, re-arms
//! indentation. Registered at the low priority, ahead of TabIndentationPlugin
//! and CodeTabPlugin; an armed Tab is consumed without preventDefault, so the
//! surface leaves the key to the window's focus traversal.

use std::cell::Cell;
use std::rc::Rc;

use crate::lexical::{
    BLUR_COMMAND, COMMAND_PRIORITY_LOW, Cx, Editor, FocusEvent, KEY_DOWN_COMMAND,
    KEY_ESCAPE_COMMAND, KEY_TAB_COMMAND, KeyEvent, Unregister, merge_register,
};

/// Keys that never cancel an armed escape: Escape, Tab and bare modifiers.
const EXEMPT: [&str; 6] = ["Escape", "Tab", "Shift", "Control", "Alt", "Meta"];

/// Registers the escape.
pub fn register_tab_focus_escape(editor: &Editor) -> Unregister {
    let armed = Rc::new(Cell::new(false));
    let (a1, a2, a3, a4) = (armed.clone(), armed.clone(), armed.clone(), armed);
    merge_register(vec![
        editor.register_command(
            &KEY_ESCAPE_COMMAND,
            move |_: &mut Cx, _: &KeyEvent| {
                a1.set(true);
                true
            },
            COMMAND_PRIORITY_LOW,
        ),
        editor.register_command(
            &KEY_TAB_COMMAND,
            move |_: &mut Cx, _: &KeyEvent| {
                if !a2.get() {
                    return false;
                }
                a2.set(false);
                true
            },
            COMMAND_PRIORITY_LOW,
        ),
        editor.register_command(
            &KEY_DOWN_COMMAND,
            move |_: &mut Cx, event: &KeyEvent| {
                if a3.get() && !EXEMPT.contains(&event.key.as_str()) {
                    a3.set(false);
                }
                false
            },
            COMMAND_PRIORITY_LOW,
        ),
        editor.register_command(
            &BLUR_COMMAND,
            move |_: &mut Cx, _: &FocusEvent| {
                a4.set(false);
                false
            },
            COMMAND_PRIORITY_LOW,
        ),
    ])
}

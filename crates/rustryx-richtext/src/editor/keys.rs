//! Keys: a GPUI keystroke as the KeyboardEvent Lexical's keydown listener
//! reads, and the editing bindings of the editor's own key context (the
//! browser's default actions for the keys Lexical leaves alone: caret moves,
//! copy, cut and paste), with the platform's conventions: Ctrl for shortcuts
//! on Windows and Linux, Cmd on macOS.

use std::rc::Rc;

use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate, Keystroke, OperatingSystem};
use rustryx_primitives::editing::{
    Copy, Cut, DocumentEnd, DocumentStart, Down, End, Home, Left, Paste, Right, SelectAll,
    SelectDocumentEnd, SelectDocumentStart, SelectDown, SelectEnd, SelectHome, SelectLeft,
    SelectRight, SelectUp, SelectWordLeft, SelectWordRight, ShowCharacterPalette, Up, WordLeft,
    WordRight,
};

use crate::lexical::KeyEvent;

gpui::actions!(
    rustryx_rich_text,
    [
        /// PageUp: the caret up a page.
        PageUp,
        /// PageDown: the caret down a page.
        PageDown,
        /// Shift+PageUp: the selection up a page.
        SelectPageUp,
        /// Shift+PageDown: the selection down a page.
        SelectPageDown,
        /// macOS's PageUp: the view up a page, the caret where it is.
        ScrollPageUp,
        /// macOS's PageDown: the view down a page.
        ScrollPageDown
    ]
);

/// The key context of a focused rich text surface.
pub const KEY_CONTEXT: &str = "RustryxRichText";

/// Binds the editing keys in rich text surfaces (call once, from
/// [crate::init]).
pub fn init(cx: &mut App) {
    let mac = cx.platform_info().os == OperatingSystem::Mac;
    let word = if mac { "alt" } else { "ctrl" };
    let mut keys: Vec<(String, Box<dyn Action>)> = vec![
        ("left".into(), Box::new(Left)),
        ("right".into(), Box::new(Right)),
        ("up".into(), Box::new(Up)),
        ("down".into(), Box::new(Down)),
        (format!("{word}-left"), Box::new(WordLeft)),
        (format!("{word}-right"), Box::new(WordRight)),
        ("home".into(), Box::new(Home)),
        ("end".into(), Box::new(End)),
        ("shift-left".into(), Box::new(SelectLeft)),
        ("shift-right".into(), Box::new(SelectRight)),
        ("shift-up".into(), Box::new(SelectUp)),
        ("shift-down".into(), Box::new(SelectDown)),
        (format!("{word}-shift-left"), Box::new(SelectWordLeft)),
        (format!("{word}-shift-right"), Box::new(SelectWordRight)),
        ("shift-home".into(), Box::new(SelectHome)),
        ("shift-end".into(), Box::new(SelectEnd)),
        ("secondary-a".into(), Box::new(SelectAll)),
        ("secondary-c".into(), Box::new(Copy)),
        ("secondary-x".into(), Box::new(Cut)),
        ("secondary-v".into(), Box::new(Paste)),
        ("shift-delete".into(), Box::new(Cut)),
        ("ctrl-insert".into(), Box::new(Copy)),
        ("shift-insert".into(), Box::new(Paste)),
    ];
    // The page keys move the caret on Windows and Linux; on macOS they scroll
    // and Option with them moves it (macOS's pageUp: and pageDown:).
    let page = if mac { "alt-" } else { "" };
    keys.extend([
        (format!("{page}pageup"), Box::new(PageUp) as Box<dyn Action>),
        (format!("{page}pagedown"), Box::new(PageDown)),
        (format!("{page}shift-pageup"), Box::new(SelectPageUp)),
        (format!("{page}shift-pagedown"), Box::new(SelectPageDown)),
    ]);
    if mac {
        keys.extend([
            (
                "pageup".to_string(),
                Box::new(ScrollPageUp) as Box<dyn Action>,
            ),
            ("pagedown".into(), Box::new(ScrollPageDown)),
        ]);
    }
    if mac {
        keys.extend([
            ("cmd-left".to_string(), Box::new(Home) as Box<dyn Action>),
            ("cmd-right".into(), Box::new(End)),
            ("cmd-up".into(), Box::new(DocumentStart)),
            ("cmd-down".into(), Box::new(DocumentEnd)),
            ("cmd-shift-left".into(), Box::new(SelectHome)),
            ("cmd-shift-right".into(), Box::new(SelectEnd)),
            ("cmd-shift-up".into(), Box::new(SelectDocumentStart)),
            ("cmd-shift-down".into(), Box::new(SelectDocumentEnd)),
            ("ctrl-cmd-space".into(), Box::new(ShowCharacterPalette)),
        ]);
    } else {
        keys.extend([
            (
                "ctrl-home".to_string(),
                Box::new(DocumentStart) as Box<dyn Action>,
            ),
            ("ctrl-end".into(), Box::new(DocumentEnd)),
            ("ctrl-shift-home".into(), Box::new(SelectDocumentStart)),
            ("ctrl-shift-end".into(), Box::new(SelectDocumentEnd)),
        ]);
    }
    let context = KeyBindingContextPredicate::parse(KEY_CONTEXT)
        .ok()
        .map(Rc::new);
    let bindings: Vec<KeyBinding> = keys
        .into_iter()
        .filter_map(|(keys, action)| {
            KeyBinding::load(&keys, action, context.clone(), false, None, cx).ok()
        })
        .collect();
    cx.bind_keys(bindings);
}

/// KeyboardEvent.key for a GPUI key name.
fn dom_key(keystroke: &Keystroke) -> String {
    let named = match keystroke.key.as_str() {
        "enter" => "Enter",
        "left" => "ArrowLeft",
        "right" => "ArrowRight",
        "up" => "ArrowUp",
        "down" => "ArrowDown",
        "backspace" => "Backspace",
        "delete" => "Delete",
        "tab" => "Tab",
        "escape" => "Escape",
        "space" => " ",
        "home" => "Home",
        "end" => "End",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        "insert" => "Insert",
        "shift" => "Shift",
        "control" => "Control",
        "alt" => "Alt",
        "platform" => "Meta",
        _ => "",
    };
    if !named.is_empty() {
        return named.to_string();
    }
    if let Some(f) = keystroke.key.strip_prefix('f')
        && !f.is_empty()
        && f.chars().all(|c| c.is_ascii_digit())
    {
        return format!("F{f}");
    }
    // A printable key: the character it types (Shift's capital).
    match &keystroke.key_char {
        Some(ch)
            if !ch.is_empty() && !keystroke.modifiers.control && !keystroke.modifiers.platform =>
        {
            ch.clone()
        }
        _ if keystroke.modifiers.shift && keystroke.key.chars().count() == 1 => {
            keystroke.key.to_uppercase()
        }
        _ => keystroke.key.clone(),
    }
}

/// KeyboardEvent.code for a GPUI key name, as far as it can tell.
fn dom_code(key: &str) -> String {
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphabetic() => format!("Key{}", c.to_ascii_uppercase()),
        (Some(c), None) if c.is_ascii_digit() => format!("Digit{c}"),
        _ => String::new(),
    }
}

/// The KeyboardEvent Lexical's keydown listener would see for keystroke.
pub fn key_event(keystroke: &Keystroke, is_apple: bool, is_composing: bool) -> KeyEvent {
    let m = keystroke.modifiers;
    let mut event = KeyEvent::new(&dom_key(keystroke))
        .with_shift(m.shift)
        .with_ctrl(m.control)
        .with_alt(m.alt)
        .with_meta(m.platform);
    event.code = dom_code(&keystroke.key);
    event.is_apple = is_apple;
    event.is_composing = is_composing;
    event
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_named_and_printable_keys() {
        fn k(s: &'static str) -> Keystroke {
            Keystroke::parse(s).unwrap()
        }
        assert_eq!(key_event(&k("enter"), false, false).key, "Enter");
        assert_eq!(key_event(&k("left"), false, false).key, "ArrowLeft");
        assert_eq!(key_event(&k("space"), false, false).key, " ");
        let bold = key_event(&k("ctrl-b"), false, false);
        assert_eq!(
            (bold.key.as_str(), bold.ctrl_key, bold.code.as_str()),
            ("b", true, "KeyB")
        );
        let redo = key_event(&k("cmd-shift-z"), true, false);
        assert!(redo.meta_key && redo.shift_key && redo.is_apple);
        assert!(redo.key.eq_ignore_ascii_case("z"));
    }
}

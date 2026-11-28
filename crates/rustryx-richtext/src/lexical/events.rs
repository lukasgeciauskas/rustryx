//! Keyboard handling without a DOM: KEY_DOWN_COMMAND's default handler,
//! which maps a key event to the commands Lexical's keydown shortcuts
//! dispatch.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): lexical/src/LexicalEvents.ts
//! ($handleKeyDown, buildKeyDownShortcuts), lexical/src/LexicalKeyboardShortcuts.ts.

use super::commands::*;
use super::cx::Cx;
use super::editor::Editor;
use super::node::TextFormatType;
use super::selection::Selection;

/// A modifier requirement of a shortcut.
#[derive(Copy, Clone, PartialEq, Eq)]
enum M {
    No,
    Yes,
    Any,
}

struct Mask {
    alt: M,
    ctrl: M,
    meta: M,
    shift: M,
}

const fn mask(alt: M, ctrl: M, meta: M, shift: M) -> Mask {
    Mask {
        alt,
        ctrl,
        meta,
        shift,
    }
}

fn matches_mask(event: &KeyEvent, m: &Mask) -> bool {
    let ok = |v: bool, r: M| match r {
        M::Any => true,
        M::Yes => v,
        M::No => !v,
    };
    ok(event.alt_key, m.alt)
        && ok(event.ctrl_key, m.ctrl)
        && ok(event.meta_key, m.meta)
        && ok(event.shift_key, m.shift)
}

fn key_is(event: &KeyEvent, key: &str) -> bool {
    if event.key.eq_ignore_ascii_case(key) {
        return true;
    }
    // Non-ASCII layouts: the physical key (Lexical's byCode table).
    let k = &event.key;
    if !(k.chars().count() == 1 && (k.chars().next().is_some_and(|c| (c as u32) <= 127)))
        && key.len() == 1
    {
        let c = key.chars().next().unwrap_or(' ');
        if c.is_ascii_digit() {
            return event.code == format!("Digit{c}");
        }
        if c.is_ascii_alphabetic() {
            return event.code == format!("Key{}", c.to_ascii_uppercase());
        }
    }
    false
}

/// $handleKeyDown(event): dispatches the command a key event's shortcut
/// names (arrows, Enter, Backspace, Delete, Escape, Tab, Space, formats,
/// undo and redo, select all, deleting words and lines), as the browser
/// keydown listener does; returns true.
pub fn handle_key_down(cx: &mut Cx, event: &KeyEvent) -> bool {
    if event.key.is_empty() {
        return true;
    }
    let apple = event.is_apple;
    let control_or_meta = if apple {
        mask(M::No, M::No, M::Yes, M::No)
    } else {
        mask(M::No, M::Yes, M::No, M::No)
    };
    let control_or_alt = if apple {
        mask(M::Yes, M::No, M::No, M::No)
    } else {
        mask(M::No, M::Yes, M::No, M::No)
    };
    let shift_any = mask(M::No, M::No, M::No, M::Any);
    let alt_shift_any = mask(M::Any, M::No, M::No, M::Any);
    let any = mask(M::Any, M::Any, M::Any, M::Any);
    let ctrl = mask(M::No, M::Yes, M::No, M::No);
    let meta = mask(M::No, M::No, M::Yes, M::No);
    let with_shift = |m: &Mask| Mask {
        shift: M::Yes,
        ..*m
    };
    let is = |key: &str, m: &Mask| key_is(event, key) && matches_mask(event, m);
    if is("ArrowRight", &shift_any) {
        cx.dispatch_command(&KEY_ARROW_RIGHT_COMMAND, event);
    } else if is("ArrowLeft", &shift_any) {
        cx.dispatch_command(&KEY_ARROW_LEFT_COMMAND, event);
    } else if is("ArrowUp", &alt_shift_any) {
        cx.dispatch_command(&KEY_ARROW_UP_COMMAND, event);
    } else if is("ArrowDown", &alt_shift_any) {
        cx.dispatch_command(&KEY_ARROW_DOWN_COMMAND, event);
    } else if key_is(event, "Enter") {
        let e = Some(event.fresh_copy());
        cx.dispatch_command(&KEY_ENTER_COMMAND, &e);
        if e.as_ref().is_some_and(KeyEvent::default_prevented) {
            event.prevent_default();
        }
    } else if is(" ", &any) {
        cx.dispatch_command(&KEY_SPACE_COMMAND, event);
    } else if is("Backspace", &shift_any) {
        cx.dispatch_command(&KEY_BACKSPACE_COMMAND, event);
    } else if is("Escape", &any) {
        cx.dispatch_command(&KEY_ESCAPE_COMMAND, event);
    } else if is("Delete", &mask(M::No, M::No, M::No, M::No)) {
        cx.dispatch_command(&KEY_DELETE_COMMAND, event);
    } else if is("Backspace", &control_or_alt) {
        event.prevent_default();
        cx.dispatch_command(&DELETE_WORD_COMMAND, &true);
    } else if is("Delete", &control_or_alt) {
        event.prevent_default();
        cx.dispatch_command(&DELETE_WORD_COMMAND, &false);
    } else if is("b", &control_or_meta) {
        event.prevent_default();
        cx.dispatch_command(&FORMAT_TEXT_COMMAND, &TextFormatType::Bold);
    } else if is("u", &control_or_meta) {
        event.prevent_default();
        cx.dispatch_command(&FORMAT_TEXT_COMMAND, &TextFormatType::Underline);
    } else if is("i", &control_or_meta) {
        event.prevent_default();
        cx.dispatch_command(&FORMAT_TEXT_COMMAND, &TextFormatType::Italic);
    } else if is("Tab", &shift_any) {
        cx.dispatch_command(&KEY_TAB_COMMAND, event);
    } else if is("z", &control_or_meta) {
        event.prevent_default();
        cx.dispatch_command(&UNDO_COMMAND, &());
    } else if is("z", &with_shift(&control_or_meta)) {
        event.prevent_default();
        cx.dispatch_command(&REDO_COMMAND, &());
    } else if apple && is("o", &ctrl) {
        event.prevent_default();
        cx.dispatch_command(&INSERT_LINE_BREAK_COMMAND, &true);
    } else if apple
        && is(
            "ArrowLeft",
            &Mask {
                meta: M::Yes,
                ..shift_any
            },
        )
    {
        cx.dispatch_command(&MOVE_TO_START, event);
    } else if apple
        && is(
            "ArrowRight",
            &Mask {
                meta: M::Yes,
                ..shift_any
            },
        )
    {
        cx.dispatch_command(&MOVE_TO_END, event);
    } else if apple && is("h", &ctrl) {
        event.prevent_default();
        cx.dispatch_command(&DELETE_CHARACTER_COMMAND, &true);
    } else if apple && is("d", &ctrl) {
        event.prevent_default();
        cx.dispatch_command(&DELETE_CHARACTER_COMMAND, &false);
    } else if apple && is("Backspace", &meta) {
        event.prevent_default();
        cx.dispatch_command(&DELETE_LINE_COMMAND, &true);
    } else if apple && (is("Delete", &meta) || is("k", &ctrl)) {
        event.prevent_default();
        cx.dispatch_command(&DELETE_LINE_COMMAND, &false);
    } else if !apple && is("Home", &shift_any) {
        cx.dispatch_command(&MOVE_TO_START, event);
    } else if !apple && is("End", &shift_any) {
        cx.dispatch_command(&MOVE_TO_END, event);
    } else if !apple && is("y", &ctrl) {
        event.prevent_default();
        cx.dispatch_command(&REDO_COMMAND, &());
    } else if is("a", &control_or_meta) {
        event.prevent_default();
        cx.dispatch_command(&SELECT_ALL_COMMAND, event);
    } else if is("c", &control_or_meta) || is("x", &control_or_meta) {
        // Range selections copy through the platform's copy event; the
        // keydown copies only other selections.
        let prev = cx.get_previous_selection();
        if prev
            .as_ref()
            .is_some_and(|p| !matches!(p, Selection::Range(_)))
        {
            event.prevent_default();
            let ev = ClipboardEvent::default();
            if key_is(event, "c") {
                cx.dispatch_command(&COPY_COMMAND, &ev);
            } else {
                cx.dispatch_command(&CUT_COMMAND, &ev);
            }
        }
    }
    if matches!(event.key.as_str(), "Shift" | "Control" | "Alt" | "Meta") {
        cx.dispatch_command(&KEY_MODIFIER_COMMAND, event);
    }
    true
}

/// registerDefaultCommandHandlers: KEY_DOWN_COMMAND's handler.
pub(crate) fn register_default_command_handlers(editor: &Editor) {
    let _ = editor.register_command(&KEY_DOWN_COMMAND, handle_key_down, COMMAND_PRIORITY_EDITOR);
}

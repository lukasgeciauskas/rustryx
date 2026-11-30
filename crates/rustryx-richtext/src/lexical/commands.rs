//! Commands: typed command ids (createCommand), their priorities, the payload
//! types of the standard commands, and the standard command constants.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): lexical/src/LexicalCommands.ts,
//! lexical/src/LexicalEditor.ts (COMMAND_PRIORITY_*).

use std::cell::{Cell, RefCell};
use std::marker::PhantomData;

use super::node::{ElementFormat, NodeKey, TextFormatType};

/// A command (Lexical's LexicalCommand): an id and the payload type its
/// listeners receive. Commands compare by name.
pub struct Command<P: 'static> {
    /// The command's type name.
    pub name: &'static str,
    _payload: PhantomData<fn(&P)>,
}

impl<P: 'static> Command<P> {
    /// createCommand(name).
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            _payload: PhantomData,
        }
    }
}

impl<P: 'static> Clone for Command<P> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P: 'static> Copy for Command<P> {}

impl<P: 'static> std::fmt::Debug for Command<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Command({})", self.name)
    }
}

/// COMMAND_PRIORITY_EDITOR (0).
pub const COMMAND_PRIORITY_EDITOR: i32 = 0;
/// COMMAND_PRIORITY_LOW (1).
pub const COMMAND_PRIORITY_LOW: i32 = 1;
/// COMMAND_PRIORITY_NORMAL (2).
pub const COMMAND_PRIORITY_NORMAL: i32 = 2;
/// COMMAND_PRIORITY_HIGH (3).
pub const COMMAND_PRIORITY_HIGH: i32 = 3;
/// COMMAND_PRIORITY_CRITICAL (4).
pub const COMMAND_PRIORITY_CRITICAL: i32 = 4;
/// COMMAND_PRIORITY_BEFORE_EDITOR: the editor level, ahead of its listeners.
pub const COMMAND_PRIORITY_BEFORE_EDITOR: i32 = -8;
/// COMMAND_PRIORITY_BEFORE_LOW.
pub const COMMAND_PRIORITY_BEFORE_LOW: i32 = -7;
/// COMMAND_PRIORITY_BEFORE_NORMAL.
pub const COMMAND_PRIORITY_BEFORE_NORMAL: i32 = -6;
/// COMMAND_PRIORITY_BEFORE_HIGH.
pub const COMMAND_PRIORITY_BEFORE_HIGH: i32 = -5;
/// COMMAND_PRIORITY_BEFORE_CRITICAL.
pub const COMMAND_PRIORITY_BEFORE_CRITICAL: i32 = -4;

/// normalizePriority: the level 0 to 4 a priority runs at.
pub fn normalize_priority(priority: i32) -> usize {
    (priority & 7) as usize
}

/// A keyboard event, without a DOM (the payload of the KEY_* commands). The
/// GPUI layer builds one from its keystroke and reads default_prevented
/// after dispatching.
#[derive(Debug, Default)]
pub struct KeyEvent {
    /// KeyboardEvent.key ("a", "Enter", "ArrowLeft", "Backspace", ...).
    pub key: String,
    /// KeyboardEvent.code ("KeyA", ...); may be empty.
    pub code: String,
    /// shiftKey.
    pub shift_key: bool,
    /// ctrlKey.
    pub ctrl_key: bool,
    /// altKey.
    pub alt_key: bool,
    /// metaKey.
    pub meta_key: bool,
    /// repeat.
    pub repeat: bool,
    /// isComposing.
    pub is_composing: bool,
    /// Whether the platform is macOS (Lexical's IS_APPLE), for the shortcut
    /// rules that differ there.
    pub is_apple: bool,
    default_prevented: Cell<bool>,
    propagation_stopped: Cell<bool>,
}

impl KeyEvent {
    /// A key event for key with no modifiers.
    pub fn new(key: &str) -> Self {
        Self {
            key: key.to_string(),
            ..Self::default()
        }
    }

    /// The event with Shift held.
    #[must_use]
    pub fn with_shift(mut self, shift: bool) -> Self {
        self.shift_key = shift;
        self
    }

    /// The event with Ctrl held.
    #[must_use]
    pub fn with_ctrl(mut self, ctrl: bool) -> Self {
        self.ctrl_key = ctrl;
        self
    }

    /// The event with Alt held.
    #[must_use]
    pub fn with_alt(mut self, alt: bool) -> Self {
        self.alt_key = alt;
        self
    }

    /// The event with Meta held.
    #[must_use]
    pub fn with_meta(mut self, meta: bool) -> Self {
        self.meta_key = meta;
        self
    }

    /// preventDefault.
    pub fn prevent_default(&self) {
        self.default_prevented.set(true);
    }

    /// defaultPrevented.
    pub fn default_prevented(&self) -> bool {
        self.default_prevented.get()
    }

    /// A copy of the keys and modifiers, not yet prevented.
    #[must_use]
    pub fn fresh_copy(&self) -> KeyEvent {
        KeyEvent {
            key: self.key.clone(),
            code: self.code.clone(),
            shift_key: self.shift_key,
            ctrl_key: self.ctrl_key,
            alt_key: self.alt_key,
            meta_key: self.meta_key,
            repeat: self.repeat,
            is_composing: self.is_composing,
            is_apple: self.is_apple,
            default_prevented: Cell::new(false),
            propagation_stopped: Cell::new(false),
        }
    }

    /// stopPropagation.
    pub fn stop_propagation(&self) {
        self.propagation_stopped.set(true);
    }

    /// Whether stopPropagation was called.
    pub fn propagation_stopped(&self) -> bool {
        self.propagation_stopped.get()
    }
}

/// A clipboard's data by MIME type (DataTransfer).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DataTransfer {
    items: Vec<(String, String)>,
}

impl DataTransfer {
    /// An empty one.
    pub fn new() -> Self {
        Self::default()
    }

    /// getData(type): "" when absent.
    pub fn get_data(&self, mime: &str) -> String {
        self.items
            .iter()
            .find(|(m, _)| m == mime)
            .map(|(_, d)| d.clone())
            .unwrap_or_default()
    }

    /// setData(type, data).
    pub fn set_data(&mut self, mime: &str, data: &str) {
        if let Some(item) = self.items.iter_mut().find(|(m, _)| m == mime) {
            item.1 = data.to_string();
        } else {
            self.items.push((mime.to_string(), data.to_string()));
        }
    }

    /// The types present, in order.
    pub fn types(&self) -> Vec<String> {
        self.items.iter().map(|(m, _)| m.clone()).collect()
    }
}

/// A clipboard event (paste, copy, cut): the data and preventDefault.
#[derive(Debug, Default)]
pub struct ClipboardEvent {
    /// The data: read on paste, written on copy and cut.
    pub clipboard_data: RefCell<DataTransfer>,
    default_prevented: Cell<bool>,
}

impl ClipboardEvent {
    /// An event carrying data.
    pub fn new(data: DataTransfer) -> Self {
        Self {
            clipboard_data: RefCell::new(data),
            default_prevented: Cell::new(false),
        }
    }

    /// preventDefault.
    pub fn prevent_default(&self) {
        self.default_prevented.set(true);
    }

    /// defaultPrevented.
    pub fn default_prevented(&self) -> bool {
        self.default_prevented.get()
    }
}

/// A pointer click (CLICK_COMMAND's MouseEvent): the node under the pointer,
/// the click count and the modifiers.
#[derive(Debug, Default, Clone)]
pub struct ClickEvent {
    /// The node the click hit, if any.
    pub target: Option<NodeKey>,
    /// The click count (MouseEvent.detail).
    pub detail: u32,
    /// shiftKey.
    pub shift_key: bool,
    /// metaKey.
    pub meta_key: bool,
    /// ctrlKey.
    pub ctrl_key: bool,
}

/// A focus or blur (FOCUS_COMMAND, BLUR_COMMAND).
#[derive(Debug, Default, Clone)]
pub struct FocusEvent;

/// SELECTION_CHANGE_COMMAND.
pub const SELECTION_CHANGE_COMMAND: Command<()> = Command::new("SELECTION_CHANGE_COMMAND");
/// CLICK_COMMAND.
pub const CLICK_COMMAND: Command<ClickEvent> = Command::new("CLICK_COMMAND");
/// DELETE_CHARACTER_COMMAND (payload: isBackward).
pub const DELETE_CHARACTER_COMMAND: Command<bool> = Command::new("DELETE_CHARACTER_COMMAND");
/// INSERT_LINE_BREAK_COMMAND (payload: selectStart).
pub const INSERT_LINE_BREAK_COMMAND: Command<bool> = Command::new("INSERT_LINE_BREAK_COMMAND");
/// INSERT_PARAGRAPH_COMMAND.
pub const INSERT_PARAGRAPH_COMMAND: Command<()> = Command::new("INSERT_PARAGRAPH_COMMAND");
/// CONTROLLED_TEXT_INSERTION_COMMAND (payload: the text).
pub const CONTROLLED_TEXT_INSERTION_COMMAND: Command<String> =
    Command::new("CONTROLLED_TEXT_INSERTION_COMMAND");
/// PASTE_COMMAND.
pub const PASTE_COMMAND: Command<ClipboardEvent> = Command::new("PASTE_COMMAND");
/// REMOVE_TEXT_COMMAND.
pub const REMOVE_TEXT_COMMAND: Command<()> = Command::new("REMOVE_TEXT_COMMAND");
/// DELETE_WORD_COMMAND (payload: isBackward).
pub const DELETE_WORD_COMMAND: Command<bool> = Command::new("DELETE_WORD_COMMAND");
/// DELETE_LINE_COMMAND (payload: isBackward).
pub const DELETE_LINE_COMMAND: Command<bool> = Command::new("DELETE_LINE_COMMAND");
/// FORMAT_TEXT_COMMAND.
pub const FORMAT_TEXT_COMMAND: Command<TextFormatType> = Command::new("FORMAT_TEXT_COMMAND");
/// SET_TEXT_FORMAT_COMMAND: formats to set on (true) or off (false).
pub const SET_TEXT_FORMAT_COMMAND: Command<Vec<(TextFormatType, bool)>> =
    Command::new("SET_TEXT_FORMAT_COMMAND");
/// UNDO_COMMAND.
pub const UNDO_COMMAND: Command<()> = Command::new("UNDO_COMMAND");
/// REDO_COMMAND.
pub const REDO_COMMAND: Command<()> = Command::new("REDO_COMMAND");
/// KEY_DOWN_COMMAND (Lexical's type name is 'KEYDOWN_COMMAND').
pub const KEY_DOWN_COMMAND: Command<KeyEvent> = Command::new("KEYDOWN_COMMAND");
/// KEY_ARROW_RIGHT_COMMAND.
pub const KEY_ARROW_RIGHT_COMMAND: Command<KeyEvent> = Command::new("KEY_ARROW_RIGHT_COMMAND");
/// MOVE_TO_END.
pub const MOVE_TO_END: Command<KeyEvent> = Command::new("MOVE_TO_END");
/// KEY_ARROW_LEFT_COMMAND.
pub const KEY_ARROW_LEFT_COMMAND: Command<KeyEvent> = Command::new("KEY_ARROW_LEFT_COMMAND");
/// MOVE_TO_START.
pub const MOVE_TO_START: Command<KeyEvent> = Command::new("MOVE_TO_START");
/// KEY_ARROW_UP_COMMAND.
pub const KEY_ARROW_UP_COMMAND: Command<KeyEvent> = Command::new("KEY_ARROW_UP_COMMAND");
/// KEY_ARROW_DOWN_COMMAND.
pub const KEY_ARROW_DOWN_COMMAND: Command<KeyEvent> = Command::new("KEY_ARROW_DOWN_COMMAND");
/// KEY_ENTER_COMMAND (payload: the event, or None).
pub const KEY_ENTER_COMMAND: Command<Option<KeyEvent>> = Command::new("KEY_ENTER_COMMAND");
/// KEY_SPACE_COMMAND.
pub const KEY_SPACE_COMMAND: Command<KeyEvent> = Command::new("KEY_SPACE_COMMAND");
/// KEY_BACKSPACE_COMMAND.
pub const KEY_BACKSPACE_COMMAND: Command<KeyEvent> = Command::new("KEY_BACKSPACE_COMMAND");
/// KEY_ESCAPE_COMMAND.
pub const KEY_ESCAPE_COMMAND: Command<KeyEvent> = Command::new("KEY_ESCAPE_COMMAND");
/// KEY_DELETE_COMMAND.
pub const KEY_DELETE_COMMAND: Command<KeyEvent> = Command::new("KEY_DELETE_COMMAND");
/// KEY_TAB_COMMAND.
pub const KEY_TAB_COMMAND: Command<KeyEvent> = Command::new("KEY_TAB_COMMAND");
/// INSERT_TAB_COMMAND.
pub const INSERT_TAB_COMMAND: Command<()> = Command::new("INSERT_TAB_COMMAND");
/// INDENT_CONTENT_COMMAND.
pub const INDENT_CONTENT_COMMAND: Command<()> = Command::new("INDENT_CONTENT_COMMAND");
/// OUTDENT_CONTENT_COMMAND.
pub const OUTDENT_CONTENT_COMMAND: Command<()> = Command::new("OUTDENT_CONTENT_COMMAND");
/// DROP_COMMAND.
pub const DROP_COMMAND: Command<()> = Command::new("DROP_COMMAND");
/// FORMAT_ELEMENT_COMMAND.
pub const FORMAT_ELEMENT_COMMAND: Command<ElementFormat> = Command::new("FORMAT_ELEMENT_COMMAND");
/// DRAGSTART_COMMAND.
pub const DRAGSTART_COMMAND: Command<()> = Command::new("DRAGSTART_COMMAND");
/// DRAGOVER_COMMAND.
pub const DRAGOVER_COMMAND: Command<()> = Command::new("DRAGOVER_COMMAND");
/// DRAGEND_COMMAND.
pub const DRAGEND_COMMAND: Command<()> = Command::new("DRAGEND_COMMAND");
/// COPY_COMMAND (the event receives the copied data).
pub const COPY_COMMAND: Command<ClipboardEvent> = Command::new("COPY_COMMAND");
/// CUT_COMMAND (the event receives the cut data).
pub const CUT_COMMAND: Command<ClipboardEvent> = Command::new("CUT_COMMAND");
/// SELECT_ALL_COMMAND.
pub const SELECT_ALL_COMMAND: Command<KeyEvent> = Command::new("SELECT_ALL_COMMAND");
/// CLEAR_EDITOR_COMMAND.
pub const CLEAR_EDITOR_COMMAND: Command<()> = Command::new("CLEAR_EDITOR_COMMAND");
/// CLEAR_HISTORY_COMMAND.
pub const CLEAR_HISTORY_COMMAND: Command<()> = Command::new("CLEAR_HISTORY_COMMAND");
/// CAN_REDO_COMMAND.
pub const CAN_REDO_COMMAND: Command<bool> = Command::new("CAN_REDO_COMMAND");
/// CAN_UNDO_COMMAND.
pub const CAN_UNDO_COMMAND: Command<bool> = Command::new("CAN_UNDO_COMMAND");
/// FOCUS_COMMAND.
pub const FOCUS_COMMAND: Command<FocusEvent> = Command::new("FOCUS_COMMAND");
/// BLUR_COMMAND.
pub const BLUR_COMMAND: Command<FocusEvent> = Command::new("BLUR_COMMAND");
/// KEY_MODIFIER_COMMAND.
pub const KEY_MODIFIER_COMMAND: Command<KeyEvent> = Command::new("KEY_MODIFIER_COMMAND");
/// SELECTION_INSERT_CLIPBOARD_NODES_COMMAND: the nodes a paste inserts.
pub const SELECTION_INSERT_CLIPBOARD_NODES_COMMAND: Command<Vec<NodeKey>> =
    Command::new("SELECTION_INSERT_CLIPBOARD_NODES_COMMAND");
/// INSERT_HORIZONTAL_RULE_COMMAND (@lexical/extension).
pub const INSERT_HORIZONTAL_RULE_COMMAND: Command<()> =
    Command::new("INSERT_HORIZONTAL_RULE_COMMAND");

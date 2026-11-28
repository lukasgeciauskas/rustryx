//! The document engine: a Rust port of the parts of Lexical 0.52 that
//! upstream's rich text package uses (lexical, @lexical/rich-text,
//! @lexical/list, @lexical/link, @lexical/code, @lexical/table,
//! @lexical/history, @lexical/selection, @lexical/utils, @lexical/clipboard,
//! @lexical/html and the extensions for tab indentation and horizontal
//! rules), headless and without a DOM.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms).
//!
//! # The model
//!
//! An [Editor] holds a committed [EditorState]: a map of [Node]s by
//! [NodeKey] and a [Selection]. Nodes link to their parent and siblings
//! (and elements to their first and last child), exactly as Lexical's
//! __parent, __prev, __next, __first, __last and __size do. A node's base
//! class is [NodeData] (element, text, line break or decorator) and its own
//! fields are [NodeExt] (a heading's tag, a list's type, a link's URL, a
//! custom node's data). Text offsets are UTF-8 byte offsets (Lexical counts
//! UTF-16 units; [utf8_to_utf16_offset] converts when JavaScript's counts
//! are needed).
//!
//! Every Lexical $function and node method is a method of [Cx], the context
//! a read or an update runs in, taking node keys: $getRoot() is
//! [Cx::get_root], node.getParent() is cx.get_parent(key),
//! paragraph.append(text) is `cx.append(paragraph, &[text])`,
//! $createParagraphNode() is [Cx::create_paragraph_node],
//! selection.insertText(t) is [Cx::selection_insert_text] (selection_*
//! methods act on the active selection, as Lexical's act on
//! $getSelection()).
//!
//! # Creating an editor and updating it
//!
//! ```
//! use rustryx_richtext::lexical::*;
//!
//! let editor = Editor::new(EditorConfig {
//!     nodes: default_nodes(),
//!     ..EditorConfig::default()
//! });
//! editor.update(|cx| {
//!     let root = cx.get_root();
//!     let p = cx.create_paragraph_node();
//!     let t = cx.create_text_node("Hello");
//!     cx.append(p, &[t]);
//!     cx.append(root, &[p]);
//!     cx.select_end(t);
//! });
//! // Reads see the committed state.
//! let text = editor.read(|cx| cx.get_text_content(cx.get_root()));
//! assert_eq!(text, "Hello");
//! // JSON.stringify(editor.getEditorState().toJSON()), byte for byte.
//! let json = editor.get_editor_state().to_json_string();
//! let state = editor.parse_editor_state_str(&json).unwrap();
//! editor.set_editor_state(state, None);
//! ```
//!
//! An update commits at the end of the outermost editor call; wrap several
//! calls in [Editor::batch] to commit them once (Lexical commits updates in
//! a microtask). [UpdateOptions] carries tags (for example
//! [HISTORY_MERGE_TAG]), discrete and skipTransforms. During the commit the
//! update's transforms run to a fixpoint, adjacent compatible text merges
//! ($normalizeTextNode), detached nodes are dropped, and the listeners run:
//! [Editor::register_update_listener] (with dirty sets and tags),
//! [Editor::register_text_content_listener],
//! [Editor::register_mutation_listener] and
//! [Editor::register_editable_listener]. Calling editor.update inside an
//! update or a listener queues the update (Lexical's nested updates).
//!
//! # Commands
//!
//! [Command] is createCommand; the standard commands are in [commands].
//! [Editor::register_command] takes a priority ([COMMAND_PRIORITY_EDITOR]
//! to [COMMAND_PRIORITY_CRITICAL], highest first, the first listener that
//! returns true stops the dispatch). [Editor::dispatch_command] dispatches
//! from outside an update, [Cx::dispatch_command] inside one. Key payloads
//! are [KeyEvent]s (headless KeyboardEvents with preventDefault).
//! [rich_text::register_rich_text], [list::register_list] (and
//! [list::register_check_list]), [link::register_link],
//! [history::register_history], [rich_text::register_tab_indentation],
//! [rich_text::register_horizontal_rule] and
//! [table::register_table_plugin_with] (with
//! [table::set_scrollable_tables_active] for hasHorizontalScroll) register
//! the plugins upstream's editor uses. [events::handle_key_down] turns a key
//! press into the command Lexical's keydown listener dispatches
//! (KEY_ENTER_COMMAND, DELETE_WORD_COMMAND, FORMAT_TEXT_COMMAND and so on);
//! every editor runs it for KEY_DOWN_COMMAND at the editor priority, so a
//! view dispatches KEY_DOWN_COMMAND with the key press.
//!
//! # Layout hooks
//!
//! Lexical leaves some selection moves to the browser (Selection.modify).
//! The engine moves by characters, graphemes and words on the model, and
//! asks the view for the rest through [modify::SelectionLayout]
//! ([Editor::set_selection_layout]): the start and end of the visual line
//! (Home, End, Cmd+Backspace) and the point a line above or below
//! (arrow keys over decorators and blocks, Shift+Up and Down).
//!
//! # Clipboard and HTML
//!
//! [Cx::get_clipboard_data_from_selection] gives the copy's text/plain,
//! text/html and application/x-lexical-editor data;
//! [Cx::insert_data_transfer_for_rich_text] pastes a [DataTransfer]
//! (Lexical's JSON first, then HTML, then plain text). The HTML export
//! ([Cx::generate_html_from_nodes]) builds the elements the nodes' exportDOM
//! methods build and serializes them as innerHTML does; the HTML import
//! ([Cx::generate_nodes_from_html]) parses the markup as a browser's
//! DOMParser does ([dom::Document]) and runs the nodes' importDOM
//! conversions.
//!
//! # Transforms and custom nodes
//!
//! [Editor::register_node_transform] runs a closure on dirty nodes of a type.
//! A downstream crate adds a node type by implementing [NodeClass] (base
//! class, JSON import and export, behaviour hooks with Lexical's defaults,
//! a static transform, NodeState configs) and registering it in
//! [EditorConfig::nodes] as [NodeRegistration::Custom]; its nodes are made
//! with [Cx::create_custom_node] and carry any [CustomData].
//!
//! # NodeState
//!
//! [StateConfig] is createState; [Cx::get_state] and [Cx::set_state] are
//! $getState and $setState. Values serialize under the node's "$" key as
//! Lexical writes them, defaults left out.

pub mod auto_link;
pub mod behavior;
pub mod caret;
pub mod class;
pub mod clipboard;
pub mod code;
pub mod commands;
pub mod cx;
pub mod dom;
pub mod editor;
pub mod editor_state;
pub mod events;
pub mod history;
pub mod html;
pub mod json;
pub mod link;
pub mod list;
pub mod modify;
pub mod node;
pub mod range_ops;
pub mod rich_text;
pub mod selection;
pub mod serialize;
pub mod state;
pub mod table;
pub mod tree;
pub mod utils;

#[cfg(test)]
mod tests;

pub use caret::{CaretDirection, CaretRange, PointCaret, RootMode};
pub use class::{
    CustomData, DomConversion, DomConversionFn, ExtractDestination, JsonMap, NodeBase, NodeClass,
    NodeRegistration, RegisteredState, Transform, default_nodes,
};
pub use commands::*;
pub use cx::{Cx, DirtyElements, DirtyType, KeySet, LinkAttributes, NodeVersion};
pub use editor::{
    Editor, EditorConfig, EditorError, MutationPayload, NodeMutation, Unregister,
    UpdateListenerPayload, UpdateOptions, merge_register,
};
pub use editor_state::{EditorState, NodeMap};
pub use node::*;
pub use range_ops::{Alter, Granularity};
pub use selection::{
    NodeSelection, Point, PointRef, PointType, RangeSelection, Selection, TableSelection,
};
pub use state::{AnyStateConfig, NodeState, StateConfig};

/// HISTORIC_TAG: an update made by undo or redo.
pub const HISTORIC_TAG: &str = "historic";
/// HISTORY_PUSH_TAG: an update that starts a new history entry.
pub const HISTORY_PUSH_TAG: &str = "history-push";
/// HISTORY_MERGE_TAG: an update that merges into the current history entry.
pub const HISTORY_MERGE_TAG: &str = "history-merge";
/// PASTE_TAG.
pub const PASTE_TAG: &str = "paste";
/// CUT_TAG.
pub const CUT_TAG: &str = "cut";
/// COLLABORATION_TAG.
pub const COLLABORATION_TAG: &str = "collaboration";
/// SKIP_COLLAB_TAG.
pub const SKIP_COLLAB_TAG: &str = "skip-collab";
/// SKIP_SCROLL_INTO_VIEW_TAG.
pub const SKIP_SCROLL_INTO_VIEW_TAG: &str = "skip-scroll-into-view";
/// SKIP_DOM_SELECTION_TAG.
pub const SKIP_DOM_SELECTION_TAG: &str = "skip-dom-selection";
/// SKIP_SELECTION_FOCUS_TAG.
pub const SKIP_SELECTION_FOCUS_TAG: &str = "skip-selection-focus";
/// FOCUS_TAG.
pub const FOCUS_TAG: &str = "focus";
/// COMPOSITION_START_TAG.
pub const COMPOSITION_START_TAG: &str = "composition-start";
/// COMPOSITION_END_TAG.
pub const COMPOSITION_END_TAG: &str = "composition-end";

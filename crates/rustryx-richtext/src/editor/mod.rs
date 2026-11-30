//! The editable surface of RichTextEditor and the read surface of
//! RichTextView: the engine's state reconciled to the surface's display tree
//! after every commit ([document]), the editing state of one surface
//! ([state]: keys through Lexical's keydown, the browser's default caret
//! moves through [layout]'s geometry, the pointer, the clipboard, focus and
//! blur), the platform's text input ([input]) and the element that draws and
//! wires it all ([element]).
//!
//! ```
//! # use gpui::{App, AppContext, IntoElement, Window};
//! # use rustryx_richtext::editor::document::ReconcileOptions;
//! # use rustryx_richtext::editor::state::RichTextEditorState;
//! # use rustryx_richtext::editor::{SurfaceStyle, editing_surface};
//! # use rustryx_richtext::lexical::Editor;
//! # fn example(editor: Editor, options: ReconcileOptions, style: SurfaceStyle, window: &mut Window, cx: &mut App) -> impl IntoElement {
//! let state = cx.new(|cx| RichTextEditorState::new(editor, options, window, cx));
//! editing_surface("body", &state, style, window, cx)
//! # }
//! ```

pub mod document;
pub mod element;
pub mod input;
pub mod keys;
pub mod layout;
pub mod state;
pub mod table;

#[cfg(test)]
mod tests;

pub use document::{
    CodeTokens, DecorateFn, DocumentMap, EntryKind, Leaf, LeafKind, ReconcileOptions, Reconciled,
    TextEntry, TextPos, key_of, node_id, reconcile, text_id,
};
pub use element::{SurfaceStyle, editing_surface};
pub use keys::{KEY_CONTEXT, init, key_event};
pub use layout::ViewLayout;
pub use state::{
    LEXICAL_MIME, RichTextEditorState, SelectionFacts, SelectionLook, SelectionOverlay,
    SurfaceSettings, can_show_placeholder, read_clipboard, selection_facts, write_clipboard,
};

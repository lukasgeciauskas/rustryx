//! Rustryx's rich text for GPUI (upstream `@astryxdesign/richtext`): a document
//! engine ported from the parts of Lexical upstream uses, the lossless Markdown
//! round trip (spec AST-062, AST-064, AST-106), RichTextEditor with its toolbar
//! and auto-link plugin, and RichTextView.

#![deny(missing_docs)]

pub mod auto_link;
pub mod doc;
pub mod editor;
pub mod examples;
pub mod lexical;
pub mod link_utils;
pub mod markdown;
pub mod rich_text_editor;
pub mod rich_text_view;
pub mod surface;
pub mod toolbar;

pub use auto_link::RichTextEditorAutoLinkPlugin;
pub use rich_text_editor::{
    RichTextEditor, RichTextEditorContext, RichTextEditorHandle, RichTextEditorRef, RichTextPlugin,
    use_rich_text_editor,
};
pub use rich_text_view::RichTextView;
pub use toolbar::RichTextEditorToolbar;

/// Sets up rich text: the editing keys of rich text surfaces. Call once, after
/// `rustryx::init` binds the text fields' keys (the facade calls it).
pub fn init(cx: &mut gpui::App) {
    editor::init(cx);
}

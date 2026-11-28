//! Rustryx's rich text for GPUI (upstream `@astryxdesign/richtext`): a document
//! engine ported from the parts of Lexical upstream uses, the lossless Markdown
//! round trip (spec AST-062, AST-064, AST-106), RichTextEditor with its toolbar
//! and auto-link plugin, and RichTextView.

pub mod doc;
pub mod lexical;
pub mod link_utils;
pub mod markdown;
pub mod surface;

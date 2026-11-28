//! Markdown import and export: @lexical/markdown's transformers and upstream's
//! lossless source layer (spec AST-062), Markdown plugins (AST-064) and the
//! serializers.
//!
//! The headless entry (upstream's `@astryxdesign/richtext/markdown`) is the
//! re-exports at this module's root: [markdown_to_editor_state_json],
//! [editor_state_json_to_markdown] and [MarkdownSerializerOptions],
//! [create_rich_text_extension], [RichTextMarkdownExtension] and
//! [RichTextExtensionError]. None of this module uses GPUI, so it runs
//! without a window (spec AST-064 FR3, FR12).
//!
//! The Lexical layer is [lexical_markdown] (@lexical/markdown: transformer
//! types, the standard transformers, import, export and the typing
//! shortcuts); the modules beside it are upstream's own Markdown modules,
//! each named after its file.

pub mod character_references;
pub mod code_fence;
pub mod extension_node;
pub mod extensions;
pub mod extensions_plugin;
pub mod hard_line_break;
pub mod heading;
pub mod js;
pub mod lexical_markdown;
pub mod link;
pub mod list_export;
pub mod list_indentation;
pub mod ordered_list;
pub mod quote;
pub mod serializers;
pub mod source;
pub mod space_runs;
pub mod table;
pub mod task_list;
pub mod thematic_break;
pub mod util;

pub use extensions::{
    RichTextExtensionError, RichTextMarkdownExtension, create_rich_text_extension,
};
pub use serializers::{
    MarkdownSerializerError, MarkdownSerializerOptions, editor_state_json_to_markdown,
    markdown_to_editor_state_json, rich_text_default_nodes,
};
pub use table::default_transformers;

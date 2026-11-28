//! markdownToEditorStateJSON and editorStateJSONToMarkdown: Markdown to a
//! serialized editor state and back, headless (no view, no GPUI at run
//! time), with the source-preserving import and export.
//!
//! Upstream: packages/richtext/src/markdownSerializers.ts (and the DEFAULT_NODES
//! of editorNodes.ts).

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use super::extension_node::rich_text_extension_node_registration;
use super::extensions::{RichTextExtensionError, RichTextMarkdownExtension, plugins_of};
use super::lexical_markdown::Transformer;
use super::source::{export_markdown_keeping_source, import_markdown_keeping_source};
use super::table::default_transformers;
use crate::lexical::{Editor, EditorConfig, EditorError, NodeRegistration, default_nodes};

/// The node set RichText registers everywhere (editorNodes.ts' DEFAULT_NODES):
/// headings, quotes, lists, links, code, tables, rules and the Markdown
/// plugin node.
pub fn rich_text_default_nodes() -> Vec<NodeRegistration> {
    let mut nodes = default_nodes();
    nodes.push(rich_text_extension_node_registration());
    nodes
}

/// MarkdownSerializerOptions.
#[derive(Clone, Default)]
pub struct MarkdownSerializerOptions {
    /// The transformers (default DEFAULT_TRANSFORMERS). Pass the ones the
    /// editor uses so content round-trips consistently.
    pub transformers: Option<Vec<Transformer>>,
    /// Extra node types beyond the default set, for custom nodes.
    pub nodes: Vec<NodeRegistration>,
    /// The Markdown plugins to recognize, each adopted with
    /// createRichTextExtension.
    pub extensions: Vec<RichTextMarkdownExtension>,
}

/// Why a serializer failed: a refused configuration, or an editor error
/// (upstream throws both).
#[derive(Clone, Debug)]
pub enum MarkdownSerializerError {
    /// The extensions and transformers conflict (spec AST-064 FR6).
    Extension(RichTextExtensionError),
    /// The editor reported an error (an invalid state JSON, an update that
    /// failed).
    Editor(EditorError),
}

impl fmt::Display for MarkdownSerializerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MarkdownSerializerError::Extension(e) => fmt::Display::fmt(e, f),
            MarkdownSerializerError::Editor(e) => fmt::Display::fmt(e, f),
        }
    }
}

impl std::error::Error for MarkdownSerializerError {}

impl From<RichTextExtensionError> for MarkdownSerializerError {
    fn from(e: RichTextExtensionError) -> Self {
        MarkdownSerializerError::Extension(e)
    }
}

impl From<EditorError> for MarkdownSerializerError {
    fn from(e: EditorError) -> Self {
        MarkdownSerializerError::Editor(e)
    }
}

type ErrorSlot = Rc<RefCell<Option<EditorError>>>;

/// createSerializerEditor: a headless editor with the default nodes and
/// extra, whose errors land in the returned slot.
fn create_serializer_editor(nodes: &[NodeRegistration]) -> (Editor, ErrorSlot) {
    let slot: ErrorSlot = Rc::new(RefCell::new(None));
    let sink = slot.clone();
    let mut all = rich_text_default_nodes();
    all.extend(nodes.iter().cloned());
    let editor = Editor::new(EditorConfig {
        namespace: "astryx-editor-serializer".to_string(),
        nodes: all,
        headless: true,
        on_error: Some(Rc::new(move |e: &EditorError| {
            sink.borrow_mut().get_or_insert_with(|| e.clone());
        })),
        ..EditorConfig::default()
    });
    (editor, slot)
}

/// markdownToEditorStateJSON(markdown, options): a Markdown string as the
/// serialized editor state RichTextEditor's defaultValue takes, the
/// authored bytes recorded (spec AST-062).
pub fn markdown_to_editor_state_json(
    markdown: &str,
    options: &MarkdownSerializerOptions,
) -> Result<String, MarkdownSerializerError> {
    let transformers = options
        .transformers
        .clone()
        .unwrap_or_else(default_transformers);
    let plugins = plugins_of(&options.extensions, &transformers)?;
    let (editor, errors) = create_serializer_editor(&options.nodes);
    import_markdown_keeping_source(&editor, markdown, &transformers, &plugins);
    if let Some(e) = errors.borrow_mut().take() {
        return Err(e.into());
    }
    Ok(editor.get_editor_state().to_json_string())
}

/// editorStateJSONToMarkdown(editorStateJSON, options): a serialized editor
/// state as Markdown, untouched blocks as authored.
pub fn editor_state_json_to_markdown(
    editor_state_json: &str,
    options: &MarkdownSerializerOptions,
) -> Result<String, MarkdownSerializerError> {
    let transformers = options
        .transformers
        .clone()
        .unwrap_or_else(default_transformers);
    let (editor, _) = create_serializer_editor(&options.nodes);
    let state = editor.parse_editor_state_str(editor_state_json)?;
    Ok(editor.read_state(&state, |cx| {
        export_markdown_keeping_source(cx, &transformers)
    }))
}

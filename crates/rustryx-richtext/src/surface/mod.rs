//! What draws a document: rich paragraph layout, the editor theme, block
//! direction and code line tokens. RichTextView and RichTextEditor are built on
//! it; it knows nothing of the document engine.
//!
//! - [tree]: the neutral display tree, blocks and inline content, each carrying
//!   the caller's [NodeId] so geometry maps back to the caller's nodes.
//! - [render]: [DocumentSurface], which draws a document exactly as core
//!   Markdown draws it (spec AST-061 FR2-FR8), in either density.
//! - [paragraph]: [RichParagraph], a paragraph's (or a code block's) lines with
//!   their geometry, selection, caret and IME composition, and the
//!   [ParagraphRegistry] that collects each paragraph's geometry per frame.
//! - [theme]: upstream `editorTheme.ts`, what each node looks like from the tokens.
//! - [direction]: each block's direction (FR6), upstream
//!   `firstStrongDirection.ts` and BlockDirectionPlugin's rules.
//! - [code]: code line tokens and the language list (upstream
//!   `codeLineTokens.ts`, `codeLanguages.ts`).
//! - [semantics]: what each text format means to assistive technology
//!   (upstream `textSemantics.ts`).

pub mod code;
pub mod direction;
pub mod paragraph;
pub mod render;
pub mod semantics;
pub mod theme;
pub mod tree;

pub use code::{CodeLineTokens, header_label, listed_language, paint_language, same_languages};
pub use direction::{DirectionScope, first_strong_direction};
pub use paragraph::{
    Affinity, CARET_BLINK, CARET_WIDTH, Caret, CaretPosition, LineInfo, LinkBehavior, LinkSpan,
    OBJECT, ParagraphGeometry, ParagraphLayout, ParagraphRegistry, RichParagraph,
};
pub use render::{Decoration, DocumentSurface, render_document, table_column_floors};
pub use semantics::{RunSemantics, SemanticTag, wrappers_of};
pub use theme::{Density, PROSE_MEASURE};
pub use tree::{
    AtomicBlock, AtomicBox, Block, BlockAlign, BlockLayout, BoxRenderFn, CellAlign, CodeBlock,
    Document, Heading, INDENT_UNIT, Inline, Link, List, ListItem, ListKind, NodeId, Paragraph,
    Quote, Rule, Table, TableCell, TableRow, TextFormat, TextRun,
};

#[cfg(test)]
mod tests;

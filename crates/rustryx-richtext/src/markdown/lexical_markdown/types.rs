//! The transformer types (@lexical/markdown's ElementTransformer,
//! MultilineElementTransformer, TextFormatTransformer and
//! TextMatchTransformer): what a caller passes to import, export and the
//! typing shortcuts to teach them a construct.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms):
//! lexical-markdown/src/MarkdownTransformers.ts (the types).

use std::fmt;
use std::rc::Rc;

use super::export::{ExportCx, MdNode};
use crate::lexical::{Cx, NodeKey, TextFormatType};
use crate::markdown::js::{JsRegex, MatchArray};

/// traverseChildren / exportChildren: exports an element's children.
pub type ExportChildren<'a> = &'a dyn Fn(MdNode) -> String;

/// exportFormat: exports a text node's text with its formats.
pub type ExportFormat<'a> = &'a dyn Fn(MdNode, &str) -> String;

/// An element transformer's export: the node's Markdown, or None to let the
/// next transformer try. The context carries the selection when only the
/// selected content is exported.
pub type ElementExportFn = Rc<dyn Fn(&ExportCx<'_>, MdNode, ExportChildren<'_>) -> Option<String>>;

/// An element transformer's replace: called with the paragraph the line was
/// imported into, its children, the match and whether this is an import (not
/// a typed shortcut). Returning false cancels, and the next transformer
/// tries.
pub type ElementReplaceFn = Rc<dyn Fn(&mut Cx, NodeKey, &[NodeKey], &MatchArray, bool) -> bool>;

/// What a multiline element transformer's replace receives.
pub struct MultilineReplace<'a> {
    /// The element imported into.
    pub root_node: NodeKey,
    /// The children a typed shortcut hands over (None on import).
    pub children: Option<&'a [NodeKey]>,
    /// The start match.
    pub start_match: &'a MatchArray,
    /// The end match, when one matched.
    pub end_match: Option<&'a MatchArray>,
    /// The text between the matches, by line (None for a typed shortcut).
    pub lines_in_between: Option<Vec<String>>,
    /// Whether this is an import.
    pub is_import: bool,
}

/// A multiline element transformer's replace; false cancels.
pub type MultilineReplaceFn = Rc<dyn Fn(&mut Cx, MultilineReplace<'_>) -> bool>;

/// What handleImportAfterStartMatch receives.
pub struct ImportAfterStartMatch<'a> {
    /// Every line of the import.
    pub lines: &'a [String],
    /// The element imported into.
    pub root_node: NodeKey,
    /// The line the start pattern matched.
    pub start_line_index: usize,
    /// The start match.
    pub start_match: &'a MatchArray,
    /// The transformer itself.
    pub transformer: &'a MultilineElementTransformer,
}

/// What handleImportAfterStartMatch decides.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AfterStartMatch {
    /// [imported, lastLineIndex]: the transformer handled the lines.
    Handled(bool, usize),
    /// null: let the next multiline transformer try.
    Skip,
    /// undefined: run the default import up to the end pattern.
    Default,
}

/// handleImportAfterStartMatch.
pub type HandleImportFn = Rc<dyn Fn(&mut Cx, &ImportAfterStartMatch<'_>) -> AfterStartMatch>;

/// A text match transformer's export.
pub type TextMatchExportFn =
    Rc<dyn Fn(&ExportCx<'_>, MdNode, ExportChildren<'_>, ExportFormat<'_>) -> Option<String>>;

/// A text match transformer's replace: turns the matched text node into its
/// node; may return a text node to run text format matching on.
pub type TextMatchReplaceFn = Rc<dyn Fn(&mut Cx, NodeKey, &MatchArray) -> Option<NodeKey>>;

/// getEndIndex: where an import match ends, or None to try another
/// transformer.
pub type GetEndIndexFn = Rc<dyn Fn(&Cx, NodeKey, &MatchArray) -> Option<usize>>;

/// ElementTransformer: one block construct written on one line.
#[derive(Clone)]
pub struct ElementTransformer {
    /// The node types the transformer needs (Lexical's dependencies), by
    /// JSON type name.
    pub dependencies: Vec<String>,
    /// export.
    pub export: Option<ElementExportFn>,
    /// regExp: what starts the construct.
    pub reg_exp: JsRegex,
    /// replace.
    pub replace: ElementReplaceFn,
    /// triggerOnEnter: the shortcut may run from Enter at the end of a line.
    pub trigger_on_enter: bool,
}

/// regExpEnd: a pattern, or one that may be missing ({optional, regExp}).
#[derive(Clone, Debug)]
pub struct RegExpEnd {
    /// The pattern.
    pub reg_exp: JsRegex,
    /// Whether the end may be missing, the construct then running to the end.
    pub optional: bool,
}

/// MultilineElementTransformer: a block construct across lines.
#[derive(Clone)]
pub struct MultilineElementTransformer {
    /// handleImportAfterStartMatch.
    pub handle_import_after_start_match: Option<HandleImportFn>,
    /// dependencies, by JSON type name.
    pub dependencies: Vec<String>,
    /// export.
    pub export: Option<ElementExportFn>,
    /// regExpStart.
    pub reg_exp_start: JsRegex,
    /// regExpEnd.
    pub reg_exp_end: Option<RegExpEnd>,
    /// replace.
    pub replace: MultilineReplaceFn,
}

/// TextFormatTransformer: a tag that wraps formatted text.
#[derive(Clone, Debug)]
pub struct TextFormatTransformer {
    /// The formats the tag applies.
    pub format: Vec<TextFormatType>,
    /// The tag.
    pub tag: String,
    /// intraword (false for the underscore tags).
    pub intraword: Option<bool>,
}

/// TextMatchTransformer: inline syntax that becomes a node (a link).
#[derive(Clone)]
pub struct TextMatchTransformer {
    /// dependencies, by JSON type name.
    pub dependencies: Vec<String>,
    /// export.
    pub export: Option<TextMatchExportFn>,
    /// importRegExp.
    pub import_reg_exp: Option<JsRegex>,
    /// regExp: what a typed shortcut matches.
    pub reg_exp: JsRegex,
    /// replace.
    pub replace: Option<TextMatchReplaceFn>,
    /// getEndIndex.
    pub get_end_index: Option<GetEndIndexFn>,
    /// trigger: the character whose typing runs the shortcut.
    pub trigger: Option<String>,
}

/// Transformer: any of the four kinds. Clones share the transformer, and
/// [Transformer::ptr_eq] compares identity as upstream's === does.
#[derive(Clone)]
pub enum Transformer {
    /// type: 'element'.
    Element(Rc<ElementTransformer>),
    /// type: 'multiline-element'.
    MultilineElement(Rc<MultilineElementTransformer>),
    /// type: 'text-format'.
    TextFormat(Rc<TextFormatTransformer>),
    /// type: 'text-match'.
    TextMatch(Rc<TextMatchTransformer>),
}

impl Transformer {
    /// The transformer's type, as upstream spells it.
    pub fn type_name(&self) -> &'static str {
        match self {
            Transformer::Element(_) => "element",
            Transformer::MultilineElement(_) => "multiline-element",
            Transformer::TextFormat(_) => "text-format",
            Transformer::TextMatch(_) => "text-match",
        }
    }

    /// Whether two handles are the same transformer.
    pub fn ptr_eq(&self, other: &Transformer) -> bool {
        match (self, other) {
            (Transformer::Element(a), Transformer::Element(b)) => Rc::ptr_eq(a, b),
            (Transformer::MultilineElement(a), Transformer::MultilineElement(b)) => {
                Rc::ptr_eq(a, b)
            }
            (Transformer::TextFormat(a), Transformer::TextFormat(b)) => Rc::ptr_eq(a, b),
            (Transformer::TextMatch(a), Transformer::TextMatch(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }

    /// A copy of an element transformer's fields, to derive another from
    /// ({...HEADING, regExp}).
    pub fn element(&self) -> Option<ElementTransformer> {
        match self {
            Transformer::Element(t) => Some((**t).clone()),
            _ => None,
        }
    }

    /// A copy of a multiline element transformer's fields.
    pub fn multiline_element(&self) -> Option<MultilineElementTransformer> {
        match self {
            Transformer::MultilineElement(t) => Some((**t).clone()),
            _ => None,
        }
    }

    /// A copy of a text match transformer's fields.
    pub fn text_match(&self) -> Option<TextMatchTransformer> {
        match self {
            Transformer::TextMatch(t) => Some((**t).clone()),
            _ => None,
        }
    }

    /// The node types the transformer depends on ('dependencies' in
    /// transformer); a text format transformer has none.
    pub fn dependencies(&self) -> Option<&[String]> {
        match self {
            Transformer::Element(t) => Some(&t.dependencies),
            Transformer::MultilineElement(t) => Some(&t.dependencies),
            Transformer::TextFormat(_) => None,
            Transformer::TextMatch(t) => Some(&t.dependencies),
        }
    }
}

impl From<ElementTransformer> for Transformer {
    fn from(t: ElementTransformer) -> Self {
        Transformer::Element(Rc::new(t))
    }
}

impl From<MultilineElementTransformer> for Transformer {
    fn from(t: MultilineElementTransformer) -> Self {
        Transformer::MultilineElement(Rc::new(t))
    }
}

impl From<TextFormatTransformer> for Transformer {
    fn from(t: TextFormatTransformer) -> Self {
        Transformer::TextFormat(Rc::new(t))
    }
}

impl From<TextMatchTransformer> for Transformer {
    fn from(t: TextMatchTransformer) -> Self {
        Transformer::TextMatch(Rc::new(t))
    }
}

impl fmt::Debug for Transformer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Transformer::Element(t) => write!(f, "Element({:?})", t.reg_exp),
            Transformer::MultilineElement(t) => {
                write!(f, "MultilineElement({:?})", t.reg_exp_start)
            }
            Transformer::TextFormat(t) => write!(f, "TextFormat({:?})", t.tag),
            Transformer::TextMatch(t) => write!(f, "TextMatch({:?})", t.reg_exp),
        }
    }
}

/// transformersByType: the transformers split by kind, each in order.
#[derive(Clone, Default)]
pub struct TransformersByType {
    /// element.
    pub element: Vec<Rc<ElementTransformer>>,
    /// multiline-element.
    pub multiline_element: Vec<Rc<MultilineElementTransformer>>,
    /// text-format.
    pub text_format: Vec<Rc<TextFormatTransformer>>,
    /// text-match.
    pub text_match: Vec<Rc<TextMatchTransformer>>,
}

/// transformersByType.
pub fn transformers_by_type(transformers: &[Transformer]) -> TransformersByType {
    let mut by = TransformersByType::default();
    for t in transformers {
        match t {
            Transformer::Element(t) => by.element.push(t.clone()),
            Transformer::MultilineElement(t) => by.multiline_element.push(t.clone()),
            Transformer::TextFormat(t) => by.text_format.push(t.clone()),
            Transformer::TextMatch(t) => by.text_match.push(t.clone()),
        }
    }
    by
}

//! Markdown export (createMarkdownExport, createSelectionMarkdownExport) and
//! the tree the exporter reads.
//!
//! The exporter reads nodes through [ExportCx], which stands for the
//! LexicalNode methods Lexical's exporter and the transformers call. Besides
//! the tree's own nodes it holds views: nodes whose text, children or
//! siblings read differently while everything else reads from the node they
//! wrap, as upstream's views (objects inheriting from a node) do. A view is
//! how upstream exports a tree "as if" a text held escape marks or
//! stand-ins, without changing the tree.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms):
//! lexical-markdown/src/MarkdownExport.ts.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use super::transformers::hard_line_break_state;
use super::types::{
    ElementExportFn, TextFormatTransformer, TextMatchTransformer, Transformer, transformers_by_type,
};
use crate::lexical::{
    Cx, ExtractDestination, IS_CODE, Node, NodeKey, NodeType, Selection, TextFormatType,
};
use crate::markdown::js::{is_js_whitespace, js_regex};

/// A node as the exporter reads it: a node of the tree, or a view.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum MdNode {
    /// A node of the tree, by key.
    Node(NodeKey),
    /// A view, by its index in the [ExportCx].
    View(usize),
}

impl From<NodeKey> for MdNode {
    fn from(key: NodeKey) -> Self {
        MdNode::Node(key)
    }
}

/// What a view is.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum ViewKind {
    /// Object.create(node): the node, with the overrides set on the view.
    Delegate,
    /// A text node standing for an inline node (upstream's
    /// extensionTextView): a TextNode whose format is the node's.
    TextOf,
    /// An element that lists nodes as its children without adopting them
    /// (upstream's childrenOf); only its children are read.
    Children,
}

/// A view's overrides.
#[derive(Clone, Debug)]
pub struct View {
    /// The node (or view) everything not overridden reads from.
    pub base: MdNode,
    /// getTextContent.
    pub text: Option<String>,
    /// getChildren.
    pub children: Option<Vec<MdNode>>,
    /// getPreviousSibling and getNextSibling.
    pub siblings: Option<(Option<MdNode>, Option<MdNode>)>,
    /// What the view is.
    pub kind: ViewKind,
}

/// The exporter's reading context: the editor state read through [Cx], the
/// views made for this export, and the selection a selection export keeps
/// to.
pub struct ExportCx<'a> {
    cx: &'a Cx,
    views: RefCell<Vec<View>>,
    selection: Option<Selection>,
}

impl<'a> ExportCx<'a> {
    /// A context reading cx, with no views.
    pub fn new(cx: &'a Cx) -> Self {
        Self {
            cx,
            views: RefCell::new(Vec::new()),
            selection: None,
        }
    }

    /// A context whose element exports receive selection (the third
    /// argument of an element transformer's export).
    pub fn with_selection(cx: &'a Cx, selection: Option<Selection>) -> Self {
        Self {
            cx,
            views: RefCell::new(Vec::new()),
            selection,
        }
    }

    /// The editor context.
    pub fn cx(&self) -> &'a Cx {
        self.cx
    }

    /// The selection a selection export keeps to.
    pub fn selection(&self) -> Option<&Selection> {
        self.selection.as_ref()
    }

    /// Adds a view.
    pub fn add_view(&self, view: View) -> MdNode {
        let mut views = self.views.borrow_mut();
        views.push(view);
        MdNode::View(views.len() - 1)
    }

    /// Object.create(node): a view with no overrides yet.
    pub fn delegate(&self, base: MdNode) -> MdNode {
        self.add_view(View {
            base,
            text: None,
            children: None,
            siblings: None,
            kind: ViewKind::Delegate,
        })
    }

    /// A view of base whose text reads text.
    pub fn text_view(&self, base: MdNode, text: String) -> MdNode {
        self.add_view(View {
            base,
            text: Some(text),
            children: None,
            siblings: None,
            kind: ViewKind::Delegate,
        })
    }

    /// A view of base whose children read children.
    pub fn element_view(&self, base: MdNode, children: Vec<MdNode>) -> MdNode {
        self.add_view(View {
            base,
            text: None,
            children: Some(children),
            siblings: None,
            kind: ViewKind::Delegate,
        })
    }

    /// childrenOf(nodes): an element whose children are nodes.
    pub fn children_of(&self, nodes: Vec<MdNode>) -> MdNode {
        self.add_view(View {
            base: MdNode::Node(NodeKey::ROOT),
            text: None,
            children: Some(nodes),
            siblings: None,
            kind: ViewKind::Children,
        })
    }

    /// A text view of an inline node (upstream's extensionTextView): text
    /// reading text, with the node's format and parent.
    pub fn text_of(&self, key: NodeKey, text: String) -> MdNode {
        self.add_view(View {
            base: MdNode::Node(key),
            text: Some(text),
            children: None,
            siblings: None,
            kind: ViewKind::TextOf,
        })
    }

    /// Sets a view's siblings (each view's siblings are the views beside it).
    pub fn set_siblings(&self, view: MdNode, prev: Option<MdNode>, next: Option<MdNode>) {
        if let MdNode::View(i) = view {
            self.views.borrow_mut()[i].siblings = Some((prev, next));
        }
    }

    fn view(&self, i: usize) -> View {
        self.views.borrow()[i].clone()
    }

    /// The key of the node n reads from.
    pub fn key(&self, n: MdNode) -> NodeKey {
        match n {
            MdNode::Node(k) => k,
            MdNode::View(i) => {
                let base = self.views.borrow()[i].base;
                self.key(base)
            }
        }
    }

    /// The node n reads from.
    pub fn node(&self, n: MdNode) -> &'a Node {
        self.cx.node(self.key(n))
    }

    fn kind(&self, n: MdNode) -> ViewKind {
        match n {
            MdNode::Node(_) => ViewKind::Delegate,
            MdNode::View(i) => {
                let v = self.view(i);
                if v.kind == ViewKind::Delegate {
                    self.kind(v.base)
                } else {
                    v.kind
                }
            }
        }
    }

    /// The node's type (a text view of an inline node is a text node).
    pub fn node_type(&self, n: MdNode) -> NodeType {
        match self.kind(n) {
            ViewKind::TextOf => NodeType::Text,
            ViewKind::Children => NodeType::Root,
            ViewKind::Delegate => self.node(n).node_type(),
        }
    }

    /// $isTextNode.
    pub fn is_text(&self, n: MdNode) -> bool {
        match self.kind(n) {
            ViewKind::TextOf => true,
            ViewKind::Children => false,
            ViewKind::Delegate => self.node(n).is_text(),
        }
    }

    /// $isElementNode.
    pub fn is_element(&self, n: MdNode) -> bool {
        match self.kind(n) {
            ViewKind::TextOf => false,
            ViewKind::Children => true,
            ViewKind::Delegate => self.node(n).is_element(),
        }
    }

    /// $isLineBreakNode.
    pub fn is_line_break(&self, n: MdNode) -> bool {
        self.kind(n) == ViewKind::Delegate && self.node(n).is_line_break()
    }

    /// $isDecoratorNode.
    pub fn is_decorator(&self, n: MdNode) -> bool {
        self.kind(n) == ViewKind::Delegate && self.node(n).is_decorator()
    }

    /// Whether n's node is of type ty ($isHeadingNode and friends; a link
    /// check matches autolinks with [ExportCx::is_link]).
    pub fn is_type(&self, n: MdNode, ty: NodeType) -> bool {
        self.node_type(n) == ty
    }

    /// $isLinkNode (autolinks included).
    pub fn is_link(&self, n: MdNode) -> bool {
        matches!(self.node_type(n), NodeType::Link | NodeType::AutoLink)
    }

    /// getTextContent: a view's text, an element view's children's text, or
    /// the node's.
    pub fn text_content(&self, n: MdNode) -> String {
        match n {
            MdNode::Node(k) => self.cx.get_text_content(k),
            MdNode::View(i) => {
                let v = self.view(i);
                if let Some(text) = v.text {
                    return text;
                }
                if v.children.is_some() && self.is_element(n) {
                    let children = self.children(n);
                    let mut out = String::new();
                    let len = children.len();
                    for (index, child) in children.iter().enumerate() {
                        out.push_str(&self.text_content(*child));
                        if self.is_element(*child) && index != len - 1 && !self.is_inline(*child) {
                            out.push_str("\n\n");
                        }
                    }
                    return out;
                }
                self.text_content(v.base)
            }
        }
    }

    /// getChildren.
    pub fn children(&self, n: MdNode) -> Vec<MdNode> {
        match n {
            MdNode::Node(k) => self
                .cx
                .get_children(k)
                .into_iter()
                .map(MdNode::Node)
                .collect(),
            MdNode::View(i) => {
                let v = self.view(i);
                match v.children {
                    Some(children) => children,
                    None if v.kind == ViewKind::TextOf => Vec::new(),
                    None => self.children(v.base),
                }
            }
        }
    }

    /// getPreviousSibling.
    pub fn prev_sibling(&self, n: MdNode) -> Option<MdNode> {
        match n {
            MdNode::Node(k) => self.cx.get_previous_sibling(k).map(MdNode::Node),
            MdNode::View(i) => {
                let v = self.view(i);
                match v.siblings {
                    Some((prev, _)) => prev,
                    None => self.prev_sibling(v.base),
                }
            }
        }
    }

    /// getNextSibling.
    pub fn next_sibling(&self, n: MdNode) -> Option<MdNode> {
        match n {
            MdNode::Node(k) => self.cx.get_next_sibling(k).map(MdNode::Node),
            MdNode::View(i) => {
                let v = self.view(i);
                match v.siblings {
                    Some((_, next)) => next,
                    None => self.next_sibling(v.base),
                }
            }
        }
    }

    /// getParent (always the tree's).
    pub fn parent(&self, n: MdNode) -> Option<NodeKey> {
        self.cx.get_parent(self.key(n))
    }

    /// getFirstChild (always the tree's).
    pub fn first_child(&self, n: MdNode) -> Option<NodeKey> {
        self.cx.get_first_child(self.key(n))
    }

    /// getChildrenSize (always the tree's).
    pub fn children_size(&self, n: MdNode) -> usize {
        self.cx.get_children_size(self.key(n))
    }

    /// isInline.
    pub fn is_inline(&self, n: MdNode) -> bool {
        if self.kind(n) == ViewKind::TextOf {
            return true;
        }
        self.cx.is_inline(self.key(n))
    }

    /// getFormat of a text node, or of the inline node a text view stands
    /// for.
    pub fn format(&self, n: MdNode) -> u32 {
        let key = self.key(n);
        let node = self.cx.node(key);
        if let Some(class) = node.custom_class()
            && let Some(format) = class.inline_format(self.cx, key)
        {
            return format;
        }
        node.text().map_or(0, |t| t.format)
    }

    /// hasFormat (on a text node).
    pub fn has_format(&self, n: MdNode, f: TextFormatType) -> bool {
        self.format(n) & f.bit() != 0
    }

    /// isSelected(selection).
    pub fn is_selected(&self, n: MdNode, selection: &Selection) -> bool {
        self.cx.is_selected(self.key(n), Some(selection))
    }
}

/// A tag the exporter opened: its format and its text.
#[derive(Clone, Debug, PartialEq)]
struct Tag {
    format: TextFormatType,
    tag: String,
}

type Unclosed = Rc<RefCell<Vec<Tag>>>;
type Unclosable = Rc<Vec<Tag>>;

js_regex!(MARKDOWN_EMPTY_LINE_REG_EXP, r"^\s{0,3}$");

/// isEmptyParagraph, as the exporter reads it.
pub fn is_empty_paragraph_md(ecx: &ExportCx<'_>, n: MdNode) -> bool {
    if ecx.node_type(n) != NodeType::Paragraph {
        return false;
    }
    let cx = ecx.cx();
    match ecx.first_child(n) {
        None => true,
        Some(first) => {
            ecx.children_size(n) == 1
                && cx.node(first).is_text()
                && MARKDOWN_EMPTY_LINE_REG_EXP.test(&cx.get_text_content(first))
        }
    }
}

/// The text format transformers export writes: one format each, with code
/// last so formatted code exports its other marks.
fn export_text_formats(
    text_format: &[Rc<TextFormatTransformer>],
) -> Vec<Rc<TextFormatTransformer>> {
    let mut list: Vec<Rc<TextFormatTransformer>> = text_format
        .iter()
        .filter(|t| t.format.len() == 1)
        .cloned()
        .collect();
    list.sort_by_key(|t| t.format.contains(&TextFormatType::Code));
    list
}

struct Exporter<'e, 'a> {
    ecx: &'e ExportCx<'a>,
    element: Vec<ElementExportFn>,
    text_format: Vec<Rc<TextFormatTransformer>>,
    text_match: Vec<Rc<TextMatchTransformer>>,
    preserve_new_lines: bool,
}

impl<'e, 'a> Exporter<'e, 'a> {
    fn new(ecx: &'e ExportCx<'a>, transformers: &[Transformer], preserve_new_lines: bool) -> Self {
        let by = transformers_by_type(transformers);
        let mut element: Vec<ElementExportFn> = Vec::new();
        for t in &by.multiline_element {
            if let Some(e) = &t.export {
                element.push(e.clone());
            }
        }
        for t in &by.element {
            if let Some(e) = &t.export {
                element.push(e.clone());
            }
        }
        Self {
            ecx,
            element,
            text_format: export_text_formats(&by.text_format),
            text_match: by.text_match,
            preserve_new_lines,
        }
    }

    fn top_level(&self, node: MdNode) -> Option<String> {
        for export in &self.element {
            let traverse = |n: MdNode| self.children(n, None, None);
            if let Some(result) = export(self.ecx, node, &traverse) {
                return Some(result);
            }
        }
        if self.ecx.is_element(node) {
            Some(self.children(node, None, None))
        } else if self.ecx.is_decorator(node) {
            Some(self.ecx.text_content(node))
        } else {
            None
        }
    }

    fn children(
        &self,
        node: MdNode,
        unclosed: Option<Unclosed>,
        unclosable: Option<Unclosable>,
    ) -> String {
        let ecx = self.ecx;
        let unclosed = unclosed.unwrap_or_default();
        let unclosable = unclosable.unwrap_or_default();
        let mut output = String::new();
        'main: for child in ecx.children(node) {
            for transformer in &self.text_match {
                let Some(export) = &transformer.export else {
                    continue;
                };
                let export_children = |parent: MdNode| {
                    let mut snapshot: Vec<Tag> = (*unclosable).clone();
                    snapshot.extend(unclosed.borrow().iter().cloned());
                    self.children(parent, Some(unclosed.clone()), Some(Rc::new(snapshot)))
                };
                let export_format = |text: MdNode, content: &str| {
                    self.text_format(text, content, &unclosed, &unclosable)
                };
                if let Some(result) = export(ecx, child, &export_children, &export_format) {
                    output.push_str(&result);
                    continue 'main;
                }
            }
            if ecx.is_line_break(child) {
                output.push_str(&export_line_break(ecx, child));
            } else if ecx.is_text(child) {
                let content = ecx.text_content(child);
                output.push_str(&self.text_format(child, &content, &unclosed, &unclosable));
            } else if ecx.is_element(child) {
                output.push_str(&self.children(
                    child,
                    Some(unclosed.clone()),
                    Some(unclosable.clone()),
                ));
            } else if ecx.is_decorator(child) {
                output.push_str(&ecx.text_content(child));
            }
        }
        output
    }

    fn text_format(
        &self,
        node: MdNode,
        text_content: &str,
        unclosed: &Unclosed,
        unclosable: &Unclosable,
    ) -> String {
        export_text_format(
            self.ecx,
            node,
            text_content,
            &self.text_format,
            unclosed,
            unclosable,
            self.preserve_new_lines,
        )
    }
}

/// $exportLineBreak: a line break's hard-break marker and a line ending.
fn export_line_break(ecx: &ExportCx<'_>, node: MdNode) -> String {
    let marker = ecx.cx().get_state(ecx.key(node), &hard_line_break_state());
    marker + "\n"
}

/// getCodeSpanDelimiter: a CommonMark code span fence for content, and the
/// content padded when it must be.
pub fn get_code_span_delimiter(content: &str) -> (String, String) {
    let mut longest = 0;
    let mut run = 0;
    for c in content.chars() {
        if c == '\u{60}' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    let fence = "\u{60}".repeat(longest + 1);
    let starts_ws = content.chars().next().is_some_and(is_js_whitespace);
    let ends_ws = content.chars().next_back().is_some_and(is_js_whitespace);
    let needs_padding = content.is_empty() || content.contains('\u{60}') || (starts_ws && ends_ws);
    let padded = if needs_padding {
        format!(" {content} ")
    } else {
        content.to_string()
    };
    (fence, padded)
}

/// Splits text as /^(\s*)(.*?)(\s*)$/s does: leading whitespace, content,
/// trailing whitespace.
fn split_whitespace_edges(text: &str) -> (&str, &str, &str) {
    let start = text.len() - text.trim_start_matches(is_js_whitespace).len();
    let rest = &text[start..];
    let content_len = rest.trim_end_matches(is_js_whitespace).len();
    (&text[..start], &rest[..content_len], &rest[content_len..])
}

fn escape_markdown_text(text: &str, preserve_new_lines: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let escape = matches!(c, '*' | '_' | '\u{60}' | '~') || (!preserve_new_lines && c == '\\');
        if escape {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn text_sibling(ecx: &ExportCx<'_>, node: MdNode, backward: bool) -> Option<MdNode> {
    let sibling = if backward {
        ecx.prev_sibling(node)
    } else {
        ecx.next_sibling(node)
    };
    sibling.filter(|s| ecx.is_text(*s))
}

fn has_format(ecx: &ExportCx<'_>, node: Option<MdNode>, f: TextFormatType) -> bool {
    node.is_some_and(|n| ecx.is_text(n) && ecx.has_format(n, f))
}

fn check_has_format(ecx: &ExportCx<'_>, node: Option<MdNode>, f: TextFormatType) -> bool {
    if !has_format(ecx, node, f) {
        return false;
    }
    if f == TextFormatType::Code {
        return true;
    }
    let text = ecx.text_content(node.expect("checked"));
    !text.chars().all(is_js_whitespace)
}

fn export_text_format(
    ecx: &ExportCx<'_>,
    node: MdNode,
    text_content: &str,
    text_transformers: &[Rc<TextFormatTransformer>],
    unclosed: &Unclosed,
    unclosable: &Unclosable,
    preserve_new_lines: bool,
) -> String {
    let is_code = ecx.format(node) & IS_CODE != 0;
    let output = if is_code {
        text_content.to_string()
    } else {
        escape_markdown_text(text_content, preserve_new_lines)
    };
    let (leading_space, trimmed_output, trailing_space, is_whitespace_only) = if is_code {
        let (fence, padded) = get_code_span_delimiter(text_content);
        (
            String::new(),
            format!("{fence}{padded}{fence}"),
            String::new(),
            false,
        )
    } else {
        let (leading, content, trailing) = split_whitespace_edges(&output);
        (
            leading.to_string(),
            content.to_string(),
            trailing.to_string(),
            content.is_empty(),
        )
    };
    let mut opening_tags = String::new();
    let mut closing_before = String::new();
    let mut closing_after = String::new();
    let prev = text_sibling(ecx, node, true);
    let next = text_sibling(ecx, node, false);
    let mut applied: HashSet<TextFormatType> = HashSet::new();
    for transformer in text_transformers {
        let format = transformer.format[0];
        let tag = &transformer.tag;
        if format == TextFormatType::Code {
            continue;
        }
        if !is_whitespace_only
            && check_has_format(ecx, Some(node), format)
            && !applied.contains(&format)
        {
            applied.insert(format);
            let already = unclosed.borrow().iter().any(|t| &t.tag == tag);
            if !check_has_format(ecx, prev, format) || !already {
                unclosed.borrow_mut().push(Tag {
                    format,
                    tag: tag.clone(),
                });
                opening_tags.push_str(tag);
            }
        }
    }
    let len = unclosed.borrow().len();
    let mut i = 0;
    while i < len.min(unclosed.borrow().len()) {
        let format = unclosed.borrow()[i].format;
        let node_has = has_format(ecx, Some(node), format);
        let next_has = has_format(ecx, next, format);
        if node_has && next_has {
            i += 1;
            continue;
        }
        let mut unhandled: Vec<Tag> = unclosed.borrow().clone();
        while unhandled.len() > i {
            let tag = unhandled.pop().expect("non-empty");
            if unclosable.iter().any(|t| t.tag == tag.tag) {
                continue;
            }
            if !node_has {
                closing_before.push_str(&tag.tag);
            } else if !next_has {
                closing_after.push_str(&tag.tag);
            }
            unclosed.borrow_mut().pop();
        }
        break;
    }
    if is_whitespace_only && !is_code {
        return closing_before + &output;
    }
    closing_before
        + &leading_space
        + &opening_tags
        + &trimmed_output
        + &closing_after
        + &trailing_space
}

/// createMarkdownExport(transformers, shouldPreserveNewLines)(node): the
/// Markdown of node's children (the root's when node is None), read through
/// ecx.
pub fn export_markdown(
    ecx: &ExportCx<'_>,
    transformers: &[Transformer],
    node: Option<MdNode>,
    should_preserve_new_lines: bool,
) -> String {
    let exporter = Exporter::new(ecx, transformers, should_preserve_new_lines);
    let is_newline_delimited = !should_preserve_new_lines;
    let root = node.unwrap_or(MdNode::Node(NodeKey::ROOT));
    let children = ecx.children(root);
    let mut output: Vec<String> = Vec::new();
    for (i, child) in children.iter().enumerate() {
        if let Some(result) = exporter.top_level(*child) {
            let separate = is_newline_delimited
                && i > 0
                && !is_empty_paragraph_md(ecx, *child)
                && !is_empty_paragraph_md(ecx, children[i - 1]);
            output.push(if separate {
                format!("\n{result}")
            } else {
                result
            });
        }
    }
    output.join("\n")
}

struct SelectionExporter<'e, 'a> {
    inner: Exporter<'e, 'a>,
    selection: Selection,
}

impl SelectionExporter<'_, '_> {
    fn process(&self, node: MdNode) -> (bool, Option<String>) {
        let ecx = self.inner.ecx;
        let mut should_include = ecx.is_selected(node, &self.selection);
        for export in &self.inner.element {
            let traverse = |n: MdNode| self.children(n, None, None).1;
            if let Some(result) = export(ecx, node, &traverse) {
                if !should_include && ecx.is_element(node) && self.children(node, None, None).0 {
                    should_include = true;
                }
                return (should_include, Some(result));
            }
        }
        if ecx.is_element(node) {
            let (included, markdown) = self.children(node, None, None);
            (should_include || included, Some(markdown))
        } else if ecx.is_decorator(node) {
            (should_include, Some(ecx.text_content(node)))
        } else {
            (should_include, None)
        }
    }

    fn sliced(&self, node: MdNode) -> String {
        let ecx = self.inner.ecx;
        ecx.cx()
            .slice_selected_text_node_content(&self.selection, ecx.key(node))
    }

    fn children(
        &self,
        node: MdNode,
        unclosed: Option<Unclosed>,
        unclosable: Option<Unclosable>,
    ) -> (bool, String) {
        let ecx = self.inner.ecx;
        let cx = ecx.cx();
        let unclosed = unclosed.unwrap_or_default();
        let unclosable = unclosable.unwrap_or_default();
        let mut output = String::new();
        let mut any_included = false;
        'main: for child in ecx.children(node) {
            let mut child_included = ecx.is_selected(child, &self.selection);
            for transformer in &self.inner.text_match {
                let Some(export) = &transformer.export else {
                    continue;
                };
                let export_children = |parent: MdNode| {
                    let mut snapshot: Vec<Tag> = (*unclosable).clone();
                    snapshot.extend(unclosed.borrow().iter().cloned());
                    self.children(parent, Some(unclosed.clone()), Some(Rc::new(snapshot)))
                        .1
                };
                let export_format = |text: MdNode, _content: &str| {
                    let sliced = self.sliced(text);
                    self.inner
                        .text_format(text, &sliced, &unclosed, &unclosable)
                };
                if let Some(result) = export(ecx, child, &export_children, &export_format) {
                    if !child_included
                        && ecx.is_element(child)
                        && ecx
                            .children(child)
                            .iter()
                            .any(|c| ecx.is_selected(*c, &self.selection))
                        && cx.extract_with_child(
                            ecx.key(child),
                            ecx.key(child),
                            Some(&self.selection),
                            ExtractDestination::Html,
                        )
                    {
                        child_included = true;
                    }
                    if child_included {
                        output.push_str(&result);
                        any_included = true;
                    }
                    continue 'main;
                }
            }
            if ecx.is_line_break(child) {
                if child_included {
                    output.push_str(&export_line_break(ecx, child));
                    any_included = true;
                }
            } else if ecx.is_text(child) {
                if child_included {
                    let sliced = self.sliced(child);
                    output.push_str(&self.inner.text_format(
                        child,
                        &sliced,
                        &unclosed,
                        &unclosable,
                    ));
                    any_included = true;
                }
            } else if ecx.is_element(child) {
                let (included, markdown) =
                    self.children(child, Some(unclosed.clone()), Some(unclosable.clone()));
                if !child_included
                    && included
                    && cx.extract_with_child(
                        ecx.key(child),
                        ecx.key(child),
                        Some(&self.selection),
                        ExtractDestination::Html,
                    )
                {
                    child_included = true;
                }
                if child_included || included {
                    output.push_str(&markdown);
                    any_included = true;
                }
            } else if ecx.is_decorator(child) && child_included {
                output.push_str(&ecx.text_content(child));
                any_included = true;
            }
        }
        (any_included, output)
    }
}

/// createSelectionMarkdownExport(transformers, shouldPreserveNewLines)
/// (selection): the Markdown of the selected content.
pub fn export_selection_markdown(
    cx: &Cx,
    transformers: &[Transformer],
    selection: &Selection,
    should_preserve_new_lines: bool,
) -> String {
    let ecx = ExportCx::with_selection(cx, Some(selection.clone()));
    let exporter = SelectionExporter {
        inner: Exporter::new(&ecx, transformers, should_preserve_new_lines),
        selection: selection.clone(),
    };
    let is_newline_delimited = !should_preserve_new_lines;
    let mut output: Vec<String> = Vec::new();
    let mut previous: Option<MdNode> = None;
    for child in ecx.children(MdNode::Node(NodeKey::ROOT)) {
        let (include, markdown) = exporter.process(child);
        if let (true, Some(markdown)) = (include, markdown) {
            let separate = is_newline_delimited
                && previous.is_some_and(|p| !is_empty_paragraph_md(&ecx, p))
                && !is_empty_paragraph_md(&ecx, child);
            output.push(if separate {
                format!("\n{markdown}")
            } else {
                markdown
            });
            previous = Some(child);
        }
    }
    output.join("\n")
}

//! Reconciliation: the engine's committed state as the surface's display tree,
//! with the map from each drawn paragraph's offsets back to the engine's nodes.
//!
//! Lexical reconciles its state into the DOM after every commit; here the
//! state becomes a [Document] (blocks and inline content, each carrying a
//! [NodeId] made from its node's key) and a [DocumentMap]: for every paragraph
//! the surface draws (a paragraph, a heading, a quote's or a list item's text,
//! a code block's lines) its text and leaves, and for every element the place
//! each child starts, so a Lexical point becomes a paragraph offset and back.
//!
//! The surface draws a quote's and a list item's inline content as a paragraph
//! of its own; that paragraph's id is [text_id] of the element, so the
//! registry keys its geometry apart from the element's block.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::{IntoElement as _, SharedString, px};
use rustryx_i18n::Direction as UiDirection;
use rustryx_syntax::{CodeLanguage, TokenLine};

use crate::lexical::{
    Cx, Direction, Editor, ElementFormat, HeadingTag, ListType, NodeExt, NodeKey, NodeType, Point,
    PointType,
};
use crate::markdown::extension_node::{
    decorate_extension_node, extension_source, is_rich_text_extension_node,
};
use crate::markdown::task_list::{TaskState, get_task_state};
use crate::surface::code::{CodeLineTokens, paint_language};
use crate::surface::{
    AtomicBlock, AtomicBox, Block, BlockAlign, BlockLayout, BoxRenderFn, CellAlign, CodeBlock,
    Document, Heading, Inline, Link, List, ListItem, ListKind, NodeId, OBJECT, Paragraph, Quote,
    Rule, Table, TableCell, TableRow, TextFormat, TextRun,
};

/// The display id of a node: its key, in the surface's terms.
pub fn node_id(key: NodeKey) -> NodeId {
    NodeId(key.index() as u64 * 4)
}

/// The display id of the paragraph that draws an element's own inline
/// content (a quote's or a list item's text; a later run of inline content
/// among an element's blocks takes [text_id_of] with its run number).
pub fn text_id(key: NodeKey) -> NodeId {
    text_id_of(key, 0)
}

/// The display id of an element's inline run number run.
pub fn text_id_of(key: NodeKey, run: u32) -> NodeId {
    NodeId(key.index() as u64 * 4 + 1 + ((run as u64) << 40))
}

/// The node a display id names.
pub fn key_of(id: NodeId) -> NodeKey {
    NodeKey::from_index(((id.0 & ((1 << 40) - 1)) / 4) as u32)
}

/// What a leaf of a paragraph is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeafKind {
    /// A text node: its text.
    Text,
    /// A tab node: one tab.
    Tab,
    /// A line break: one newline.
    LineBreak,
    /// An inline decorator: one object replacement character.
    Box,
}

/// One leaf of a drawn paragraph, and its range in the paragraph's text.
#[derive(Clone, Debug)]
pub struct Leaf {
    /// The engine node the leaf draws.
    pub key: NodeKey,
    /// Its byte range in the paragraph's text.
    pub range: Range<usize>,
    /// What it is.
    pub kind: LeafKind,
}

/// What a drawn paragraph is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    /// Prose: a paragraph, a heading, a quote's or a list item's text.
    Prose,
    /// A code block's lines.
    Code,
}

/// One paragraph the surface draws, in document order.
#[derive(Clone, Debug)]
pub struct TextEntry {
    /// The paragraph's display id (the registry's key for its geometry).
    pub id: NodeId,
    /// The element whose inline children it draws.
    pub element: NodeKey,
    /// Prose or code.
    pub kind: EntryKind,
    /// Its text: text as written, a tab as \t, a line break as \n and an inline
    /// decorator as U+FFFC, as the surface lays it out.
    pub text: String,
    /// Its leaves, in order.
    pub leaves: Vec<Leaf>,
}

impl TextEntry {
    /// The text's length in bytes.
    pub fn len(&self) -> usize {
        self.text.len()
    }

    /// Whether it has no text.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

/// A place in the drawn text: a paragraph (by its index in document order)
/// and a byte offset in its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TextPos {
    /// The paragraph's index in document order.
    pub entry: usize,
    /// The byte offset in its text.
    pub offset: usize,
}

/// Where a block that draws no text sits: a rule, an atomic block.
#[derive(Clone, Copy, Debug)]
pub struct BlockSlot {
    /// The block's engine node.
    pub key: NodeKey,
    /// The first paragraph after it (which may be past the last one).
    pub next_entry: usize,
}

/// The map from drawn text back to the engine's nodes. See the module docs.
#[derive(Clone, Debug, Default)]
pub struct DocumentMap {
    /// Every drawn paragraph, in document order.
    pub entries: Vec<TextEntry>,
    by_id: HashMap<NodeId, usize>,
    leaf_of: HashMap<NodeKey, (usize, usize)>,
    /// For every element: where each child starts, then its end.
    positions: HashMap<NodeKey, Vec<TextPos>>,
    /// The blocks that draw no text, in document order.
    pub slots: Vec<BlockSlot>,
    /// Every table cell, by key: its paragraphs' range of entries.
    pub cells: HashMap<NodeKey, Range<usize>>,
}

impl DocumentMap {
    /// The entry drawn with display id id.
    pub fn entry_index(&self, id: NodeId) -> Option<usize> {
        self.by_id.get(&id).copied()
    }

    /// The entry and leaf of a leaf node.
    pub fn leaf(&self, key: NodeKey) -> Option<(usize, usize)> {
        self.leaf_of.get(&key).copied()
    }

    /// Clamps a position past the last entry to the end of the last one.
    fn clamp(&self, pos: TextPos) -> Option<TextPos> {
        if self.entries.is_empty() {
            return None;
        }
        if pos.entry >= self.entries.len() {
            let last = self.entries.len() - 1;
            return Some(TextPos {
                entry: last,
                offset: self.entries[last].len(),
            });
        }
        Some(TextPos {
            entry: pos.entry,
            offset: pos.offset.min(self.entries[pos.entry].len()),
        })
    }

    /// Where a Lexical point is drawn.
    pub fn pos_of_point(&self, point: &Point) -> Option<TextPos> {
        match point.ty {
            PointType::Text => {
                let (entry, leaf) = self.leaf(point.key)?;
                let leaf = &self.entries[entry].leaves[leaf];
                let offset = (leaf.range.start + point.offset).min(leaf.range.end);
                Some(TextPos { entry, offset })
            }
            PointType::Element => {
                let positions = self.positions.get(&point.key)?;
                let pos = positions[point.offset.min(positions.len() - 1)];
                self.clamp(pos)
            }
        }
    }

    /// Where a node starts, or ends when end is set (a leaf, an element).
    pub fn pos_of_node(&self, key: NodeKey, end: bool) -> Option<TextPos> {
        if let Some((entry, leaf)) = self.leaf(key) {
            let range = &self.entries[entry].leaves[leaf].range;
            return Some(TextPos {
                entry,
                offset: if end { range.end } else { range.start },
            });
        }
        let positions = self.positions.get(&key)?;
        let pos = if end {
            *positions.last()?
        } else {
            *positions.first()?
        };
        self.clamp(pos)
    }

    /// The Lexical point at a drawn position. At a boundary between leaves
    /// the text before wins (Lexical keeps a caret at the end of the text
    /// it follows); an offset inside an inline decorator's character goes
    /// before it.
    pub fn point_at(&self, cx: &Cx, pos: TextPos) -> Point {
        let entry = &self.entries[pos.entry.min(self.entries.len() - 1)];
        let offset = pos.offset.min(entry.len());
        if entry.leaves.is_empty() {
            return Point::element(entry.element, 0);
        }
        let mut before: Option<&Leaf> = None;
        let mut after: Option<&Leaf> = None;
        for leaf in &entry.leaves {
            if leaf.range.start < offset && offset < leaf.range.end {
                if matches!(leaf.kind, LeafKind::Text | LeafKind::Tab) {
                    return Point::text(leaf.key, offset - leaf.range.start);
                }
                after = Some(leaf);
                break;
            }
            if leaf.range.end == offset {
                before = Some(leaf);
            }
            if leaf.range.start == offset && after.is_none() {
                after = Some(leaf);
            }
        }
        if let Some(leaf) = before.filter(|l| l.kind == LeafKind::Text) {
            return Point::text(leaf.key, leaf.range.len());
        }
        if let Some(leaf) = after.filter(|l| l.kind == LeafKind::Text) {
            return Point::text(leaf.key, 0);
        }
        // Beside a break, a tab or a decorator: between its parent's children.
        let (leaf, index_shift) = match (after, before) {
            (Some(leaf), _) => (leaf, 0),
            (None, Some(leaf)) => (leaf, 1),
            (None, None) => return Point::element(entry.element, 0),
        };
        let parent = cx.get_parent(leaf.key).unwrap_or(entry.element);
        let index = cx.get_index_within_parent(leaf.key).unwrap_or(0) + index_shift;
        Point::element(parent, index)
    }
}

/// Each code block's tokens, kept across commits so an edit re-tokenizes
/// only the lines it can change (upstream CodeSyntaxPlugin).
#[derive(Default)]
pub struct CodeTokens {
    blocks: HashMap<NodeKey, (String, CodeLineTokens, Rc<Vec<TokenLine>>)>,
}

impl CodeTokens {
    /// The tokens of code block key's text in language.
    pub fn tokens(
        &mut self,
        key: NodeKey,
        text: &str,
        language: &str,
        languages: &[CodeLanguage],
    ) -> Rc<Vec<TokenLine>> {
        if let Some((lang, lines, tokens)) = self.blocks.get_mut(&key)
            && lang == language
        {
            let before = lines.text();
            if before == text {
                return tokens.clone();
            }
            let (offset, removed, inserted) = diff(&before, text);
            lines.replace(offset, removed, inserted);
            let next = Rc::new(lines.tokens().to_vec());
            *tokens = next.clone();
            return next;
        }
        let lines = CodeLineTokens::new(text, paint_language(languages, language));
        let tokens = Rc::new(lines.tokens().to_vec());
        self.blocks
            .insert(key, (language.to_string(), lines, tokens.clone()));
        tokens
    }

    /// Forgets the blocks that are gone.
    pub fn retain(&mut self, live: &dyn Fn(NodeKey) -> bool) {
        self.blocks.retain(|k, _| live(*k));
    }

    /// Forgets every block (the languages changed).
    pub fn clear(&mut self) {
        self.blocks.clear();
    }
}

/// The edit that turns before into after: its offset, the bytes it removes
/// and the text it inserts (the common prefix and suffix kept).
pub fn diff<'a>(before: &str, after: &'a str) -> (usize, usize, &'a str) {
    let mut first = 0;
    for ((i, a), b) in before.char_indices().zip(after.chars()) {
        if a != b {
            break;
        }
        first = i + a.len_utf8();
    }
    let mut end_before = before.len();
    let mut end_after = after.len();
    let mut bi = before[first..].chars().rev();
    let mut ai = after[first..].chars().rev();
    while let (Some(a), Some(b)) = (bi.next(), ai.next()) {
        if a != b {
            break;
        }
        end_before -= a.len_utf8();
        end_after -= b.len_utf8();
    }
    (first, end_before - first, &after[first..end_after])
}

/// Draws an inline or block decorator: its element each frame, or None to
/// show its text.
pub type DecorateFn = Rc<dyn Fn(&Editor, &Cx, NodeKey) -> Option<BoxRenderFn>>;

/// What reconciliation needs beside the state.
pub struct ReconcileOptions {
    /// A disabled editor's links (DisabledLinkGuardPlugin): drawn as links,
    /// never navigating, no tab stops.
    pub disabled_links: bool,
    /// The CodeBlock languages a fence may name (upstream codeLanguages).
    pub code_languages: Rc<[CodeLanguage]>,
    /// Draws decorators beyond the Markdown plugin node (custom nodes).
    pub decorate: Option<DecorateFn>,
}

/// The display tree and its map.
#[derive(Clone)]
pub struct Reconciled {
    /// The display tree the surface draws.
    pub document: Rc<Document>,
    /// The map from its text back to the engine's nodes.
    pub map: Rc<DocumentMap>,
}

/// Maps the committed state of editor onto the display tree.
pub fn reconcile(
    editor: &Editor,
    options: &ReconcileOptions,
    tokens: &RefCell<CodeTokens>,
) -> Reconciled {
    editor.read(|cx| {
        let mut r = Reconciler {
            editor,
            cx,
            options,
            tokens,
            map: DocumentMap::default(),
        };
        let blocks = r.blocks_of(cx.get_root(), false);
        let map = r.map;
        tokens.borrow_mut().retain(&|k| cx.has_node(k));
        Reconciled {
            document: Rc::new(Document::new(blocks)),
            map: Rc::new(map),
        }
    })
}

struct Reconciler<'a> {
    editor: &'a Editor,
    cx: &'a Cx,
    options: &'a ReconcileOptions,
    tokens: &'a RefCell<CodeTokens>,
    map: DocumentMap,
}

fn ui_direction(d: Option<Direction>) -> Option<UiDirection> {
    d.map(|d| match d {
        Direction::Ltr => UiDirection::Ltr,
        Direction::Rtl => UiDirection::Rtl,
    })
}

/// An element's indent and alignment, as Lexical's reconciler draws them.
fn layout_of(cx: &Cx, key: NodeKey) -> BlockLayout {
    if !cx.node(key).is_element() {
        return BlockLayout::default();
    }
    BlockLayout {
        // The stored __indent, as the reconciler reads it. A list item's
        // setIndent restructures the lists and never writes it (its getIndent
        // is its nesting, which the nested list draws), so it is 0 there.
        indent: if cx.node(key).node_type() == NodeType::ListItem {
            0
        } else {
            cx.node(key).element().map_or(0, |e| e.indent)
        },
        align: match cx.get_format_type(key) {
            ElementFormat::None => None,
            ElementFormat::Left => Some(BlockAlign::Left),
            ElementFormat::Center => Some(BlockAlign::Center),
            ElementFormat::Right => Some(BlockAlign::Right),
            ElementFormat::Justify => Some(BlockAlign::Justify),
            ElementFormat::Start => Some(BlockAlign::Start),
            ElementFormat::End => Some(BlockAlign::End),
        },
    }
}

/// The layout a container's own text takes: its alignment, which the text
/// inherits; the indent is drawn on the container.
fn inherited(cx: &Cx, parent: NodeKey) -> BlockLayout {
    BlockLayout {
        indent: 0,
        align: layout_of(cx, parent).align,
    }
}

impl Reconciler<'_> {
    fn here(&self) -> TextPos {
        TextPos {
            entry: self.map.entries.len(),
            offset: 0,
        }
    }

    fn is_inline(&self, key: NodeKey) -> bool {
        let node = self.cx.node(key);
        !node.is_element() && !node.is_decorator() || self.cx.is_inline(key)
    }

    /// An element's children as blocks; runs of inline children become
    /// paragraphs of their own. With own_text, an element with no children
    /// still draws an empty paragraph (a list item, a quote).
    fn blocks_of(&mut self, parent: NodeKey, own_text: bool) -> Vec<Block> {
        let children = self.cx.get_children(parent);
        let mut positions = Vec::with_capacity(children.len() + 1);
        let mut out = Vec::new();
        let mut run = 0u32;
        let mut i = 0;
        if children.is_empty() && own_text {
            let id = text_id(parent);
            let (_, inlines) = self.entry_of(parent, &[], id, &mut Vec::new());
            out.push(Block::Paragraph(Paragraph {
                id,
                inlines,
                direction: None,
                layout: inherited(self.cx, parent),
            }));
            let end = self.map.entries.len() - 1;
            positions.push(TextPos {
                entry: end,
                offset: 0,
            });
            self.map.positions.insert(parent, positions);
            return out;
        }
        while i < children.len() {
            let child = children[i];
            if self.is_inline(child) {
                let mut j = i;
                while j < children.len() && self.is_inline(children[j]) {
                    j += 1;
                }
                let id = text_id_of(parent, run);
                run += 1;
                let mut child_pos = Vec::new();
                let (_, inlines) = self.entry_of(parent, &children[i..j], id, &mut child_pos);
                child_pos.pop();
                positions.extend(child_pos);
                out.push(Block::Paragraph(Paragraph {
                    id,
                    inlines,
                    direction: ui_direction(self.cx.get_direction(parent)),
                    layout: inherited(self.cx, parent),
                }));
                i = j;
                continue;
            }
            positions.push(self.here());
            out.extend(self.block(child));
            i += 1;
        }
        let end = match self.map.entries.len() {
            0 => TextPos {
                entry: 0,
                offset: 0,
            },
            n => TextPos {
                entry: n - 1,
                offset: self.map.entries[n - 1].len(),
            },
        };
        positions.push(end);
        self.map.positions.insert(parent, positions);
        out
    }

    /// One entry of inline children (all of element's, or a run of them),
    /// with the start of each child pushed to child_pos.
    fn entry_of(
        &mut self,
        element: NodeKey,
        children: &[NodeKey],
        id: NodeId,
        child_pos: &mut Vec<TextPos>,
    ) -> (usize, Vec<Inline>) {
        let entry = self.map.entries.len();
        self.map.entries.push(TextEntry {
            id,
            element,
            kind: EntryKind::Prose,
            text: String::new(),
            leaves: Vec::new(),
        });
        self.map.by_id.insert(id, entry);
        let mut text = String::new();
        let mut leaves = Vec::new();
        let inlines = self.inlines(children, entry, &mut text, &mut leaves, child_pos);
        let e = &mut self.map.entries[entry];
        e.text = text;
        e.leaves = leaves;
        (entry, inlines)
    }

    fn inlines(
        &mut self,
        children: &[NodeKey],
        entry: usize,
        text: &mut String,
        leaves: &mut Vec<Leaf>,
        child_pos: &mut Vec<TextPos>,
    ) -> Vec<Inline> {
        let mut out = Vec::with_capacity(children.len());
        for &child in children {
            child_pos.push(TextPos {
                entry,
                offset: text.len(),
            });
            let node = self.cx.node(child);
            let start = text.len();
            let mut leaf = |kind: LeafKind, text: &mut String, piece: &str| {
                text.push_str(piece);
                let index = leaves.len();
                leaves.push(Leaf {
                    key: child,
                    range: start..text.len(),
                    kind,
                });
                index
            };
            if node.is_line_break() {
                let index = leaf(LeafKind::LineBreak, text, "\n");
                self.map.leaf_of.insert(child, (entry, index));
                out.push(Inline::LineBreak(node_id(child)));
            } else if node.node_type() == NodeType::Tab {
                let index = leaf(LeafKind::Tab, text, "\t");
                self.map.leaf_of.insert(child, (entry, index));
                out.push(Inline::Tab(node_id(child)));
            } else if let Some(t) = node.text() {
                let index = leaf(LeafKind::Text, text, &t.text);
                self.map.leaf_of.insert(child, (entry, index));
                out.push(Inline::Text(TextRun {
                    id: node_id(child),
                    text: SharedString::from(t.text.clone()),
                    format: TextFormat::from_bits(t.format),
                }));
            } else if node.is_decorator() {
                let index = leaf(LeafKind::Box, text, &OBJECT.to_string());
                self.map.leaf_of.insert(child, (entry, index));
                out.push(Inline::Box(self.atomic(child)));
            } else if node.is_element() {
                let grand = self.cx.get_children(child);
                let mut inner_pos = Vec::with_capacity(grand.len() + 1);
                let inner = self.inlines(&grand, entry, text, leaves, &mut inner_pos);
                self.map.positions.insert(child, inner_pos);
                match node.ext() {
                    NodeExt::Link(link) => out.push(Inline::Link(Link {
                        id: node_id(child),
                        href: SharedString::from(link.url.clone()),
                        title: link.title.clone().map(SharedString::from),
                        target: link.target.clone().map(SharedString::from),
                        disabled: self.options.disabled_links,
                        children: inner,
                    })),
                    _ => out.extend(inner),
                }
            }
        }
        // One place per child, then the end.
        child_pos.push(TextPos {
            entry,
            offset: text.len(),
        });
        out
    }

    /// An inline or block decorator's box.
    fn atomic(&self, key: NodeKey) -> AtomicBox {
        let cx = self.cx;
        let render: Option<BoxRenderFn> = if is_rich_text_extension_node(cx, Some(key)) {
            decorate_extension_node(self.editor, cx, key)
                .and_then(|any| any.downcast_ref::<BoxRenderFn>().cloned())
        } else {
            let class = match cx.node(key).ext() {
                NodeExt::Custom(c) => Some(c.class.clone()),
                _ => None,
            };
            class
                .and_then(|c| c.decorate(self.editor, cx, key))
                .and_then(|any| any.downcast_ref::<BoxRenderFn>().cloned())
                .or_else(|| {
                    self.options
                        .decorate
                        .as_ref()
                        .and_then(|f| f(self.editor, cx, key))
                })
        };
        let text: SharedString = if is_rich_text_extension_node(cx, Some(key)) {
            extension_source(cx, key).into()
        } else {
            cx.get_text_content(key).into()
        };
        let render = render.unwrap_or_else(|| {
            let shown = text.clone();
            Rc::new(move |_, _| shown.clone().into_any_element())
        });
        AtomicBox {
            id: node_id(key),
            render,
            text,
        }
    }

    fn block(&mut self, key: NodeKey) -> Vec<Block> {
        let cx = self.cx;
        let node = cx.node(key);
        let direction = if node.is_element() {
            ui_direction(cx.get_direction(key))
        } else {
            None
        };
        if node.is_decorator() {
            let next_entry = self.map.entries.len();
            self.map.slots.push(BlockSlot { key, next_entry });
            if node.node_type() == NodeType::HorizontalRule {
                return vec![Block::Rule(Rule { id: node_id(key) })];
            }
            return vec![Block::Atomic(AtomicBlock {
                id: node_id(key),
                content: self.atomic(key),
            })];
        }
        match node.node_type() {
            NodeType::Paragraph | NodeType::Heading => {
                let id = node_id(key);
                let children = cx.get_children(key);
                let mut child_pos = Vec::new();
                let (_, inlines) = self.entry_of(key, &children, id, &mut child_pos);
                self.map.positions.insert(key, child_pos);
                if let NodeExt::Heading(tag) = node.ext() {
                    let level = match tag {
                        HeadingTag::H1 => 1,
                        HeadingTag::H2 => 2,
                        HeadingTag::H3 => 3,
                        HeadingTag::H4 => 4,
                        HeadingTag::H5 => 5,
                        HeadingTag::H6 => 6,
                    };
                    return vec![Block::Heading(Heading {
                        id,
                        level,
                        inlines,
                        direction,
                        layout: layout_of(cx, key),
                    })];
                }
                vec![Block::Paragraph(Paragraph {
                    id,
                    inlines,
                    direction,
                    layout: layout_of(cx, key),
                })]
            }
            NodeType::Quote => {
                let blocks = self.blocks_of(key, true);
                vec![Block::Quote(Quote {
                    id: node_id(key),
                    blocks,
                    direction,
                    layout: layout_of(cx, key),
                })]
            }
            NodeType::List => vec![Block::List(self.list(key))],
            NodeType::Code => vec![self.code(key)],
            NodeType::Table => vec![self.table(key)],
            _ => {
                // A custom element: a paragraph when it holds inline content,
                // else its blocks.
                let children = cx.get_children(key);
                if children.is_empty() || children.iter().all(|c| self.is_inline(*c)) {
                    let id = node_id(key);
                    let mut child_pos = Vec::new();
                    let (_, inlines) = self.entry_of(key, &children, id, &mut child_pos);
                    self.map.positions.insert(key, child_pos);
                    return vec![Block::Paragraph(Paragraph {
                        id,
                        inlines,
                        direction,
                        layout: layout_of(cx, key),
                    })];
                }
                self.blocks_of(key, false)
            }
        }
    }

    fn list(&mut self, key: NodeKey) -> List {
        let cx = self.cx;
        let kind = match cx.list_get_list_type(key) {
            ListType::Bullet => ListKind::Bullet,
            ListType::Number => ListKind::Number,
            ListType::Check => ListKind::Check,
        };
        let children = cx.get_children(key);
        let mut positions = Vec::with_capacity(children.len() + 1);
        let mut items: Vec<ListItem> = Vec::new();
        for child in children {
            positions.push(self.here());
            let grand = cx.get_children(child);
            let holder = grand.len() == 1 && cx.node(grand[0]).node_type() == NodeType::List;
            if holder {
                // Lexical nests a list in an item of its own after the item it
                // hangs from; the surface draws it inside that item.
                let before = self.here();
                let nested = Block::List(self.list(grand[0]));
                let end = self.end_pos();
                self.map.positions.insert(child, vec![before, end]);
                match items.last_mut() {
                    Some(prev) => prev.blocks.push(nested),
                    None => items.push(ListItem {
                        id: node_id(child),
                        checked: None,
                        blocks: vec![nested],
                        direction: ui_direction(cx.get_direction(child)),
                        layout: layout_of(cx, child),
                    }),
                }
                continue;
            }
            let checked = match kind {
                ListKind::Check => Some(cx.list_item_get_checked(child).unwrap_or(false)),
                _ => get_task_state(cx, child).map(|s| s == TaskState::Checked),
            };
            let blocks = self.blocks_of(child, true);
            items.push(ListItem {
                id: node_id(child),
                checked,
                blocks,
                direction: ui_direction(cx.get_direction(child)),
                layout: layout_of(cx, child),
            });
        }
        positions.push(self.end_pos());
        self.map.positions.insert(key, positions);
        List {
            id: node_id(key),
            kind,
            start: cx.list_get_start(key) as i64,
            items,
        }
    }

    fn end_pos(&self) -> TextPos {
        match self.map.entries.len() {
            0 => TextPos {
                entry: 0,
                offset: 0,
            },
            n => TextPos {
                entry: n - 1,
                offset: self.map.entries[n - 1].len(),
            },
        }
    }

    fn code(&mut self, key: NodeKey) -> Block {
        let cx = self.cx;
        let id = node_id(key);
        let entry = self.map.entries.len();
        let mut text = String::new();
        let mut leaves = Vec::new();
        let children = cx.get_children(key);
        let mut positions = Vec::with_capacity(children.len() + 1);
        for child in children {
            positions.push(TextPos {
                entry,
                offset: text.len(),
            });
            let node = cx.node(child);
            let start = text.len();
            let kind = if node.is_line_break() {
                text.push('\n');
                LeafKind::LineBreak
            } else if node.node_type() == NodeType::Tab {
                text.push('\t');
                LeafKind::Tab
            } else if let Some(t) = node.text() {
                text.push_str(&t.text);
                LeafKind::Text
            } else {
                text.push_str(&cx.get_text_content(child));
                LeafKind::Box
            };
            self.map.leaf_of.insert(child, (entry, leaves.len()));
            leaves.push(Leaf {
                key: child,
                range: start..text.len(),
                kind,
            });
        }
        positions.push(TextPos {
            entry,
            offset: text.len(),
        });
        self.map.positions.insert(key, positions);
        let language = cx.code_get_language(key).map(str::to_string);
        let tokens = self.tokens.borrow_mut().tokens(
            key,
            &text,
            language.as_deref().unwrap_or(""),
            &self.options.code_languages,
        );
        self.map.entries.push(TextEntry {
            id,
            element: key,
            kind: EntryKind::Code,
            text: text.clone(),
            leaves,
        });
        self.map.by_id.insert(id, entry);
        Block::Code(CodeBlock {
            id,
            language: language.map(SharedString::from),
            text: text.into(),
            tokens: Some(tokens),
        })
    }

    fn table(&mut self, key: NodeKey) -> Block {
        let cx = self.cx;
        let rows_keys = cx.get_children(key);
        let mut table_pos = Vec::with_capacity(rows_keys.len() + 1);
        let mut rows = Vec::new();
        let mut align = Vec::new();
        for (r, row) in rows_keys.iter().copied().enumerate() {
            table_pos.push(self.here());
            let cell_keys = cx.get_children(row);
            let mut row_pos = Vec::with_capacity(cell_keys.len() + 1);
            let mut cells = Vec::new();
            for cell in cell_keys {
                row_pos.push(self.here());
                let first = self.map.entries.len();
                let (header, format) = match cx.node(cell).ext() {
                    NodeExt::TableCell(c) => (
                        c.header_state != 0,
                        cx.node(cell)
                            .element()
                            .map(|e| e.format)
                            .unwrap_or_default(),
                    ),
                    _ => (false, ElementFormat::None),
                };
                if r == 0 {
                    align.push(match format {
                        ElementFormat::Center => CellAlign::Center,
                        ElementFormat::Right | ElementFormat::End => CellAlign::End,
                        _ => CellAlign::Start,
                    });
                }
                let blocks = self.blocks_of(cell, true);
                self.map.cells.insert(cell, first..self.map.entries.len());
                cells.push(TableCell {
                    id: node_id(cell),
                    header,
                    blocks,
                });
            }
            row_pos.push(self.end_pos());
            self.map.positions.insert(row, row_pos);
            let min_height = match cx.node(row).ext() {
                NodeExt::TableRow(Some(h)) => Some(px(*h as f32)),
                _ => None,
            };
            rows.push(TableRow {
                id: node_id(row),
                cells,
                min_height,
            });
        }
        table_pos.push(self.end_pos());
        self.map.positions.insert(key, table_pos);
        let column_widths = match cx.node(key).ext() {
            NodeExt::Table(t) => t
                .col_widths
                .as_ref()
                .map(|w| w.iter().map(|w| Some(px(*w as f32))).collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        Block::Table(Table {
            id: node_id(key),
            rows,
            align,
            column_widths,
        })
    }
}

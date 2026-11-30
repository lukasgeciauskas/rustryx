//! The neutral display tree a surface draws: blocks (paragraphs, headings,
//! quotes, lists, code, tables, rules and atomic boxes) and their inline content
//! (formatted text, links, line breaks, tabs and atomic boxes). It knows nothing
//! of Lexical or Markdown: the editor maps its document onto it, and the
//! renderer draws it the way core Markdown draws a document (spec AST-061).
//!
//! Every block and inline carries a [NodeId] the caller chooses, so geometry
//! read back after a frame (a paragraph's lines, a caret position) maps back to
//! the caller's own nodes.

use std::rc::Rc;

use gpui::{AnyElement, App, Pixels, SharedString, Window};
use rustryx_i18n::Direction;
use rustryx_syntax::TokenLine;

/// An opaque identifier the caller gives each block and inline (a Lexical node
/// key, say). The surface only compares and hashes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u64);

impl From<u64> for NodeId {
    fn from(id: u64) -> Self {
        NodeId(id)
    }
}

/// The formats a text run carries, as Lexical's text format bits (upstream
/// `TEXT_TYPE_TO_FORMAT`), so a Lexical format number converts with
/// [TextFormat::from_bits].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TextFormat(pub u32);

impl TextFormat {
    /// Lexical `IS_BOLD`: semibold text (`<strong>`).
    pub const BOLD: TextFormat = TextFormat(1);
    /// Lexical `IS_ITALIC`: italic text (`<em>`).
    pub const ITALIC: TextFormat = TextFormat(1 << 1);
    /// Lexical `IS_STRIKETHROUGH`: struck text, a deletion.
    pub const STRIKETHROUGH: TextFormat = TextFormat(1 << 2);
    /// Lexical `IS_UNDERLINE`: underlined text.
    pub const UNDERLINE: TextFormat = TextFormat(1 << 3);
    /// Lexical `IS_CODE`: the inline code chip (`<code>`).
    pub const CODE: TextFormat = TextFormat(1 << 4);
    /// Lexical `IS_SUBSCRIPT`: smaller text below the baseline (`<sub>`).
    pub const SUBSCRIPT: TextFormat = TextFormat(1 << 5);
    /// Lexical `IS_SUPERSCRIPT`: smaller text above the baseline (`<sup>`).
    pub const SUPERSCRIPT: TextFormat = TextFormat(1 << 6);
    /// Lexical `IS_HIGHLIGHT`: marked text (`<mark>`).
    pub const HIGHLIGHT: TextFormat = TextFormat(1 << 7);
    /// Lexical `IS_LOWERCASE`. Upstream's theme gives it no class, so it draws
    /// nothing; it is kept so a document's formats survive the mapping.
    pub const LOWERCASE: TextFormat = TextFormat(1 << 8);
    /// Lexical `IS_UPPERCASE`; draws nothing, as `LOWERCASE`.
    pub const UPPERCASE: TextFormat = TextFormat(1 << 9);
    /// Lexical `IS_CAPITALIZE`; draws nothing, as `LOWERCASE`.
    pub const CAPITALIZE: TextFormat = TextFormat(1 << 10);

    /// No format.
    pub const fn empty() -> Self {
        TextFormat(0)
    }

    /// The formats a Lexical format number names.
    pub const fn from_bits(bits: u32) -> Self {
        TextFormat(bits)
    }

    /// Whether every format in `other` is set.
    pub const fn contains(self, other: TextFormat) -> bool {
        self.0 & other.0 == other.0
    }

    /// These formats and `other`'s.
    #[must_use]
    pub const fn with(self, other: TextFormat) -> Self {
        TextFormat(self.0 | other.0)
    }
}

impl std::ops::BitOr for TextFormat {
    type Output = TextFormat;

    fn bitor(self, rhs: TextFormat) -> TextFormat {
        self.with(rhs)
    }
}

/// Renders an atomic box (an inline decorator, a Markdown plugin node, an
/// image) each frame.
pub type BoxRenderFn = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// An atomic box: an element the surface lays out whole, at its max-content
/// size, and never looks inside.
#[derive(Clone)]
pub struct AtomicBox {
    /// The caller's node.
    pub id: NodeId,
    /// Draws the box's element.
    pub render: BoxRenderFn,
    /// Its text for assistive technology and for a block's direction (an
    /// image's alternative text never decides one; see [crate::surface::direction]).
    pub text: SharedString,
}

impl AtomicBox {
    /// A box drawn by `render`.
    pub fn new(
        id: impl Into<NodeId>,
        render: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        AtomicBox {
            id: id.into(),
            render: Rc::new(render),
            text: SharedString::default(),
        }
    }

    /// Its text for assistive technology.
    #[must_use]
    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = text.into();
        self
    }
}

impl std::fmt::Debug for AtomicBox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AtomicBox")
            .field("id", &self.id)
            .field("text", &self.text)
            .finish()
    }
}

/// A run of text in one set of formats (a Lexical text node).
#[derive(Clone, Debug, PartialEq)]
pub struct TextRun {
    /// The document node it maps back to.
    pub id: NodeId,
    /// Its text.
    pub text: SharedString,
    /// Its formats.
    pub format: TextFormat,
}

/// A link (a Lexical link or autolink node) around inline content.
#[derive(Clone, Debug)]
pub struct Link {
    /// The document node it maps back to.
    pub id: NodeId,
    /// The destination; a link's title never joins it (AST-061 FR7).
    pub href: SharedString,
    /// The link's title, exposed as its description.
    pub title: Option<SharedString>,
    /// Upstream's `target` attribute (`_blank` opens a new tab).
    pub target: Option<SharedString>,
    /// A disabled link (a disabled editor's, DisabledLinkGuardPlugin): it keeps
    /// its look but takes no tab stop, no pointer and never navigates.
    pub disabled: bool,
    /// Its content.
    pub children: Vec<Inline>,
}

/// Inline content of a paragraph, a heading, a list item's text or a cell.
#[derive(Clone, Debug)]
pub enum Inline {
    /// Text in one set of formats.
    Text(TextRun),
    /// A link around inline content.
    Link(Link),
    /// A hard line break (Lexical's line break node, Markdown's hard break).
    LineBreak(NodeId),
    /// A tab (Lexical's tab node): it advances to the next tab stop.
    Tab(NodeId),
    /// An atomic inline box.
    Box(AtomicBox),
}

impl Inline {
    /// A text run.
    pub fn text(id: impl Into<NodeId>, text: impl Into<SharedString>, format: TextFormat) -> Self {
        Inline::Text(TextRun {
            id: id.into(),
            text: text.into(),
            format,
        })
    }

    /// A link to `href` around `children`.
    pub fn link(
        id: impl Into<NodeId>,
        href: impl Into<SharedString>,
        children: impl IntoIterator<Item = Inline>,
    ) -> Self {
        Inline::Link(Link {
            id: id.into(),
            href: href.into(),
            title: None,
            target: None,
            disabled: false,
            children: children.into_iter().collect(),
        })
    }

    /// The node's id.
    pub fn id(&self) -> NodeId {
        match self {
            Inline::Text(t) => t.id,
            Inline::Link(l) => l.id,
            Inline::LineBreak(id) | Inline::Tab(id) => *id,
            Inline::Box(b) => b.id,
        }
    }
}

/// A block's alignment: Lexical's element format (FORMAT_ELEMENT_COMMAND),
/// which its reconciler draws as the block's text-align.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockAlign {
    /// Left aligned.
    Left,
    /// Centered.
    Center,
    /// Right aligned.
    Right,
    /// Drawn at the block's start: the paragraph layout has no justified
    /// lines.
    Justify,
    /// Aligned to the block's start.
    Start,
    /// Aligned to the block's end.
    End,
}

/// Lexical's `--lexical-indent-base-value` default: one indent level's
/// padding (upstream's editor theme sets no other).
pub const INDENT_UNIT: f32 = 40.;

/// What Lexical's reconciler draws from an element's own fields
/// (setElementIndent, setElementFormat): its indent, a padding-inline-start
/// of [INDENT_UNIT] per level, and its alignment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct BlockLayout {
    /// ElementNode.__indent.
    pub indent: u32,
    /// ElementNode.__format; `None` aligns to the block's direction.
    pub align: Option<BlockAlign>,
}

impl BlockLayout {
    /// The padding at the block's inline start.
    pub fn indent_width(&self) -> Pixels {
        gpui::px(self.indent as f32 * INDENT_UNIT)
    }

    /// The lines' alignment in a block reading in `direction`.
    pub fn text_align(&self, direction: Direction) -> gpui::TextAlign {
        let (start, end) = match direction {
            Direction::Ltr => (gpui::TextAlign::Left, gpui::TextAlign::Right),
            Direction::Rtl => (gpui::TextAlign::Right, gpui::TextAlign::Left),
        };
        match self.align {
            Some(BlockAlign::Left) => gpui::TextAlign::Left,
            Some(BlockAlign::Center) => gpui::TextAlign::Center,
            Some(BlockAlign::Right) => gpui::TextAlign::Right,
            Some(BlockAlign::End) => end,
            Some(BlockAlign::Start | BlockAlign::Justify) | None => start,
        }
    }
}

/// A paragraph.
#[derive(Clone, Debug)]
pub struct Paragraph {
    /// The document node it maps back to.
    pub id: NodeId,
    /// Its inline content.
    pub inlines: Vec<Inline>,
    /// The direction stored on the node (BlockDirectionPlugin writes one); when
    /// `None` the surface reads its first strong character (FR6).
    pub direction: Option<Direction>,
    /// Its indent and alignment.
    pub layout: BlockLayout,
}

/// A heading, levels 1 to 6.
#[derive(Clone, Debug)]
pub struct Heading {
    /// The document node it maps back to.
    pub id: NodeId,
    /// 1 to 6; other values are clamped.
    pub level: u8,
    /// Its inline content.
    pub inlines: Vec<Inline>,
    /// The direction stored on the node; `None` reads its first strong character (AST-061 FR6).
    pub direction: Option<Direction>,
    /// Its indent and alignment.
    pub layout: BlockLayout,
}

/// A block quote holding blocks.
#[derive(Clone, Debug)]
pub struct Quote {
    /// The document node it maps back to.
    pub id: NodeId,
    /// Its blocks.
    pub blocks: Vec<Block>,
    /// The direction stored on the node; `None` reads its first strong character (AST-061 FR6).
    pub direction: Option<Direction>,
    /// Its indent (its text carries its alignment).
    pub layout: BlockLayout,
}

/// What a list's markers are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListKind {
    /// Bullets: disc, circle or square by depth (AST-061 DEC-6).
    #[default]
    Bullet,
    /// Numbers: decimal, lower-alpha or lower-roman by depth.
    Number,
    /// A checklist (Lexical's `check` list): every item shows a checkbox.
    Check,
}

/// A list item: its blocks (its text is a paragraph; a nested list is a list
/// block inside it) and, for a task item, whether it is checked.
#[derive(Clone, Debug)]
pub struct ListItem {
    /// The document node it maps back to.
    pub id: NodeId,
    /// `Some` for a task item (or any item of a checklist): it shows a
    /// checkbox in its marker's place.
    pub checked: Option<bool>,
    /// Its blocks.
    pub blocks: Vec<Block>,
    /// The direction stored on the node; `None` reads its first strong character (AST-061 FR6).
    pub direction: Option<Direction>,
    /// Its indent (its text carries its alignment).
    pub layout: BlockLayout,
}

/// A bulleted, numbered or check list.
#[derive(Clone, Debug)]
pub struct List {
    /// The document node it maps back to.
    pub id: NodeId,
    /// Its markers.
    pub kind: ListKind,
    /// The first number of a numbered list.
    pub start: i64,
    /// Its items.
    pub items: Vec<ListItem>,
}

/// A fenced code block.
#[derive(Clone, Debug)]
pub struct CodeBlock {
    /// The document node it maps back to.
    pub id: NodeId,
    /// The fence's whole first word (RichText keeps it whole: `c++`, `rust,ignore`);
    /// `None`, empty or `plaintext` names none.
    pub language: Option<SharedString>,
    /// The code, lines separated by `\n`.
    pub text: SharedString,
    /// Each line's syntax tokens, offsets from the line's start
    /// ([crate::surface::code::CodeLineTokens] keeps them across edits); `None`
    /// tokenizes the whole block.
    pub tokens: Option<Rc<Vec<TokenLine>>>,
}

/// How a table column's cells align.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CellAlign {
    #[default]
    /// At the cell's start.
    Start,
    /// Centered.
    Center,
    /// At the cell's end.
    End,
}

/// A table cell: its blocks (usually one paragraph).
#[derive(Clone, Debug)]
pub struct TableCell {
    /// The document node it maps back to.
    pub id: NodeId,
    /// A header cell: semibold secondary text.
    pub header: bool,
    /// Its blocks.
    pub blocks: Vec<Block>,
}

/// A table row.
#[derive(Clone, Debug)]
pub struct TableRow {
    /// The document node it maps back to.
    pub id: NodeId,
    /// Its cells.
    pub cells: Vec<TableCell>,
    /// A row height the writer set (AST-106 DEC-3): the row is at least this tall.
    pub min_height: Option<Pixels>,
}

/// A GFM table. Its first row is the header row when its cells are header cells.
#[derive(Clone, Debug)]
pub struct Table {
    /// The document node it maps back to.
    pub id: NodeId,
    /// Its rows.
    pub rows: Vec<TableRow>,
    /// Each column's alignment.
    pub align: Vec<CellAlign>,
    /// Column widths the writer set (AST-106 DEC-3): a set width replaces the
    /// column's content-derived floor.
    pub column_widths: Vec<Option<Pixels>>,
}

/// A thematic break.
#[derive(Clone, Copy, Debug)]
pub struct Rule {
    /// The document node it maps back to.
    pub id: NodeId,
}

/// A block-level atomic box (a Markdown plugin block, a decorator block),
/// spaced and measured as a paragraph.
#[derive(Clone, Debug)]
pub struct AtomicBlock {
    /// The document node it maps back to.
    pub id: NodeId,
    /// What it draws.
    pub content: AtomicBox,
}

/// A block of a document.
#[derive(Clone, Debug)]
pub enum Block {
    /// A paragraph: prose.
    Paragraph(Paragraph),
    /// A heading: prose.
    Heading(Heading),
    /// A quote: prose holding blocks.
    Quote(Quote),
    /// A list: a container.
    List(List),
    /// A fenced code block.
    Code(CodeBlock),
    /// A table: a container.
    Table(Table),
    /// A thematic break.
    Rule(Rule),
    /// A block-level atomic box.
    Atomic(AtomicBlock),
}

impl Block {
    /// The block's id.
    pub fn id(&self) -> NodeId {
        match self {
            Block::Paragraph(b) => b.id,
            Block::Heading(b) => b.id,
            Block::Quote(b) => b.id,
            Block::List(b) => b.id,
            Block::Code(b) => b.id,
            Block::Table(b) => b.id,
            Block::Rule(b) => b.id,
            Block::Atomic(b) => b.id,
        }
    }

    /// A paragraph of `inlines`.
    pub fn paragraph(id: impl Into<NodeId>, inlines: impl IntoIterator<Item = Inline>) -> Self {
        Block::Paragraph(Paragraph {
            id: id.into(),
            inlines: inlines.into_iter().collect(),
            direction: None,
            layout: BlockLayout::default(),
        })
    }

    /// A heading of `level` (1 to 6).
    pub fn heading(
        id: impl Into<NodeId>,
        level: u8,
        inlines: impl IntoIterator<Item = Inline>,
    ) -> Self {
        Block::Heading(Heading {
            id: id.into(),
            level,
            inlines: inlines.into_iter().collect(),
            direction: None,
            layout: BlockLayout::default(),
        })
    }
}

/// A whole document: its top-level blocks.
#[derive(Clone, Debug, Default)]
pub struct Document {
    /// Its blocks.
    pub blocks: Vec<Block>,
}

impl Document {
    /// A document of `blocks`.
    pub fn new(blocks: impl IntoIterator<Item = Block>) -> Self {
        Document {
            blocks: blocks.into_iter().collect(),
        }
    }
}

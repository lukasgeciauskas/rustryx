//! The node model: keys, the node record and the fields of every built-in node
//! type, with Lexical's exact format bits and enumerations.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): lexical/src/LexicalNode.ts,
//! LexicalConstants.ts, nodes/LexicalElementNode.ts, nodes/LexicalTextNode.ts,
//! nodes/LexicalParagraphNode.ts, nodes/LexicalRootNode.ts,
//! nodes/LexicalLineBreakNode.ts, nodes/LexicalTabNode.ts,
//! nodes/LexicalDecoratorNode.ts; @lexical/rich-text, @lexical/list,
//! @lexical/link, @lexical/code-core, @lexical/table and @lexical/extension
//! node classes.

use std::fmt;
use std::rc::Rc;

use super::class::{CustomData, NodeClass};
use super::state::NodeState;

/// A node's key: unique within one editor, stable for the node's life. The
/// root's key is [NodeKey::ROOT] (Lexical's "root"); other keys count up from 1.
#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeKey(pub(crate) u32);

impl NodeKey {
    /// The root node's key.
    pub const ROOT: NodeKey = NodeKey(0);

    /// The key's number (0 for the root).
    pub fn index(self) -> u32 {
        self.0
    }

    /// The key from its number, as [NodeKey::index] gives it.
    pub fn from_index(index: u32) -> Self {
        NodeKey(index)
    }

    /// Whether this is the root's key.
    pub fn is_root(self) -> bool {
        self.0 == 0
    }
}

impl fmt::Display for NodeKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 == 0 {
            f.write_str("root")
        } else {
            write!(f, "{}", self.0)
        }
    }
}

impl fmt::Debug for NodeKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

// ---------------------------------------------------------------------------
// Constants (LexicalConstants.ts)
// ---------------------------------------------------------------------------

/// Text format bit: bold.
pub const IS_BOLD: u32 = 1;
/// Text format bit: italic.
pub const IS_ITALIC: u32 = 1 << 1;
/// Text format bit: strikethrough.
pub const IS_STRIKETHROUGH: u32 = 1 << 2;
/// Text format bit: underline.
pub const IS_UNDERLINE: u32 = 1 << 3;
/// Text format bit: inline code.
pub const IS_CODE: u32 = 1 << 4;
/// Text format bit: subscript.
pub const IS_SUBSCRIPT: u32 = 1 << 5;
/// Text format bit: superscript.
pub const IS_SUPERSCRIPT: u32 = 1 << 6;
/// Text format bit: highlight.
pub const IS_HIGHLIGHT: u32 = 1 << 7;
/// Text format bit: lowercase.
pub const IS_LOWERCASE: u32 = 1 << 8;
/// Text format bit: uppercase.
pub const IS_UPPERCASE: u32 = 1 << 9;
/// Text format bit: capitalize.
pub const IS_CAPITALIZE: u32 = 1 << 10;
/// Every text format bit.
pub const IS_ALL_FORMATTING: u32 = IS_BOLD
    | IS_ITALIC
    | IS_STRIKETHROUGH
    | IS_UNDERLINE
    | IS_CODE
    | IS_SUBSCRIPT
    | IS_SUPERSCRIPT
    | IS_HIGHLIGHT
    | IS_LOWERCASE
    | IS_UPPERCASE
    | IS_CAPITALIZE;

/// Text detail bit: the text takes no part in direction detection.
pub const IS_DIRECTIONLESS: u32 = 1;
/// Text detail bit: the text never merges with its neighbours.
pub const IS_UNMERGEABLE: u32 = 1 << 1;

/// The separator Lexical puts between blocks in text content.
pub const DOUBLE_LINE_BREAK: &str = "\n\n";
/// Lexical's non-breaking space.
pub const NON_BREAKING_SPACE: &str = "\u{a0}";
/// The JSON key that holds a node's [NodeState].
pub const NODE_STATE_KEY: &str = "$";

/// A text format (Lexical's TextFormatType).
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum TextFormatType {
    /// 'bold'
    Bold,
    /// 'underline'
    Underline,
    /// 'strikethrough'
    Strikethrough,
    /// 'italic'
    Italic,
    /// 'highlight'
    Highlight,
    /// 'code'
    Code,
    /// 'subscript'
    Subscript,
    /// 'superscript'
    Superscript,
    /// 'lowercase'
    Lowercase,
    /// 'uppercase'
    Uppercase,
    /// 'capitalize'
    Capitalize,
}

impl TextFormatType {
    /// Every format, in the order of TEXT_TYPE_TO_FORMAT's keys.
    pub const ALL: [TextFormatType; 11] = [
        TextFormatType::Bold,
        TextFormatType::Capitalize,
        TextFormatType::Code,
        TextFormatType::Highlight,
        TextFormatType::Italic,
        TextFormatType::Lowercase,
        TextFormatType::Strikethrough,
        TextFormatType::Subscript,
        TextFormatType::Superscript,
        TextFormatType::Underline,
        TextFormatType::Uppercase,
    ];

    /// The format's bit (TEXT_TYPE_TO_FORMAT).
    pub fn bit(self) -> u32 {
        match self {
            TextFormatType::Bold => IS_BOLD,
            TextFormatType::Underline => IS_UNDERLINE,
            TextFormatType::Strikethrough => IS_STRIKETHROUGH,
            TextFormatType::Italic => IS_ITALIC,
            TextFormatType::Highlight => IS_HIGHLIGHT,
            TextFormatType::Code => IS_CODE,
            TextFormatType::Subscript => IS_SUBSCRIPT,
            TextFormatType::Superscript => IS_SUPERSCRIPT,
            TextFormatType::Lowercase => IS_LOWERCASE,
            TextFormatType::Uppercase => IS_UPPERCASE,
            TextFormatType::Capitalize => IS_CAPITALIZE,
        }
    }

    /// The format's name, as Lexical spells it.
    pub fn name(self) -> &'static str {
        match self {
            TextFormatType::Bold => "bold",
            TextFormatType::Underline => "underline",
            TextFormatType::Strikethrough => "strikethrough",
            TextFormatType::Italic => "italic",
            TextFormatType::Highlight => "highlight",
            TextFormatType::Code => "code",
            TextFormatType::Subscript => "subscript",
            TextFormatType::Superscript => "superscript",
            TextFormatType::Lowercase => "lowercase",
            TextFormatType::Uppercase => "uppercase",
            TextFormatType::Capitalize => "capitalize",
        }
    }

    /// The format with this name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|f| f.name() == name)
    }
}

/// Lexical's toggleTextFormatType: flips one format in a bitmask, clearing
/// the formats it excludes (subscript and superscript; the three cases). With
/// alignWithFormat, a format already matching that mask stays as it is.
pub fn toggle_text_format_type(format: u32, ty: TextFormatType, align_with: Option<u32>) -> u32 {
    let active = ty.bit();
    if let Some(align) = align_with
        && (format & active) == (align & active)
    {
        return format;
    }
    let mut new_format = format ^ active;
    match ty {
        TextFormatType::Subscript => new_format &= !IS_SUPERSCRIPT,
        TextFormatType::Superscript => new_format &= !IS_SUBSCRIPT,
        TextFormatType::Lowercase => new_format &= !(IS_UPPERCASE | IS_CAPITALIZE),
        TextFormatType::Uppercase => new_format &= !(IS_LOWERCASE | IS_CAPITALIZE),
        TextFormatType::Capitalize => new_format &= !(IS_LOWERCASE | IS_UPPERCASE),
        _ => {}
    }
    new_format
}

/// A block's alignment (Lexical's ElementFormatType); stored as 0 to 6.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Default)]
pub enum ElementFormat {
    /// '' (0)
    #[default]
    None,
    /// 'left' (1)
    Left,
    /// 'center' (2)
    Center,
    /// 'right' (3)
    Right,
    /// 'justify' (4)
    Justify,
    /// 'start' (5)
    Start,
    /// 'end' (6)
    End,
}

impl ElementFormat {
    /// The stored number.
    pub fn bits(self) -> u32 {
        match self {
            ElementFormat::None => 0,
            ElementFormat::Left => 1,
            ElementFormat::Center => 2,
            ElementFormat::Right => 3,
            ElementFormat::Justify => 4,
            ElementFormat::Start => 5,
            ElementFormat::End => 6,
        }
    }

    /// The format from its stored number (other numbers give None).
    pub fn from_bits(bits: u32) -> Self {
        match bits {
            1 => ElementFormat::Left,
            2 => ElementFormat::Center,
            3 => ElementFormat::Right,
            4 => ElementFormat::Justify,
            5 => ElementFormat::Start,
            6 => ElementFormat::End,
            _ => ElementFormat::None,
        }
    }

    /// The name ('' for none).
    pub fn name(self) -> &'static str {
        match self {
            ElementFormat::None => "",
            ElementFormat::Left => "left",
            ElementFormat::Center => "center",
            ElementFormat::Right => "right",
            ElementFormat::Justify => "justify",
            ElementFormat::Start => "start",
            ElementFormat::End => "end",
        }
    }

    /// The format with this name.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "" => ElementFormat::None,
            "left" => ElementFormat::Left,
            "center" => ElementFormat::Center,
            "right" => ElementFormat::Right,
            "justify" => ElementFormat::Justify,
            "start" => ElementFormat::Start,
            "end" => ElementFormat::End,
            _ => return None,
        })
    }
}

/// A block's text direction.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum Direction {
    /// 'ltr'
    Ltr,
    /// 'rtl'
    Rtl,
}

impl Direction {
    /// 'ltr' or 'rtl'.
    pub fn name(self) -> &'static str {
        match self {
            Direction::Ltr => "ltr",
            Direction::Rtl => "rtl",
        }
    }
}

/// A text node's mode (Lexical's TextModeType).
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Default)]
pub enum TextMode {
    /// 'normal' (0): ordinary text.
    #[default]
    Normal,
    /// 'token' (1): edited as one unit.
    Token,
    /// 'segmented' (2): deleted a word at a time.
    Segmented,
}

impl TextMode {
    /// The name.
    pub fn name(self) -> &'static str {
        match self {
            TextMode::Normal => "normal",
            TextMode::Token => "token",
            TextMode::Segmented => "segmented",
        }
    }

    /// The mode with this name.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "normal" => TextMode::Normal,
            "token" => TextMode::Token,
            "segmented" => TextMode::Segmented,
            _ => return None,
        })
    }
}

/// A heading's tag.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Default)]
pub enum HeadingTag {
    /// h1
    #[default]
    H1,
    /// h2
    H2,
    /// h3
    H3,
    /// h4
    H4,
    /// h5
    H5,
    /// h6
    H6,
}

impl HeadingTag {
    /// 'h1' to 'h6'.
    pub fn name(self) -> &'static str {
        match self {
            HeadingTag::H1 => "h1",
            HeadingTag::H2 => "h2",
            HeadingTag::H3 => "h3",
            HeadingTag::H4 => "h4",
            HeadingTag::H5 => "h5",
            HeadingTag::H6 => "h6",
        }
    }

    /// The tag with this name.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "h1" => HeadingTag::H1,
            "h2" => HeadingTag::H2,
            "h3" => HeadingTag::H3,
            "h4" => HeadingTag::H4,
            "h5" => HeadingTag::H5,
            "h6" => HeadingTag::H6,
            _ => return None,
        })
    }

    /// The level, 1 to 6.
    pub fn level(self) -> u8 {
        match self {
            HeadingTag::H1 => 1,
            HeadingTag::H2 => 2,
            HeadingTag::H3 => 3,
            HeadingTag::H4 => 4,
            HeadingTag::H5 => 5,
            HeadingTag::H6 => 6,
        }
    }
}

/// A list's type.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Default)]
pub enum ListType {
    /// 'number' (an ol)
    #[default]
    Number,
    /// 'bullet' (a ul)
    Bullet,
    /// 'check' (a ul of checkboxes)
    Check,
}

impl ListType {
    /// The name.
    pub fn name(self) -> &'static str {
        match self {
            ListType::Number => "number",
            ListType::Bullet => "bullet",
            ListType::Check => "check",
        }
    }

    /// The type with this name; 'ol' and 'ul' alias number and bullet.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "number" | "ol" => ListType::Number,
            "bullet" | "ul" => ListType::Bullet,
            "check" => ListType::Check,
            _ => return None,
        })
    }

    /// The list's tag: "ol" for numbers, "ul" otherwise.
    pub fn tag(self) -> &'static str {
        if self == ListType::Number { "ol" } else { "ul" }
    }
}

/// Table cell header bits (TableCellHeaderStates).
pub mod table_cell_header_states {
    /// No header.
    pub const NO_STATUS: u32 = 0;
    /// A row header.
    pub const ROW: u32 = 1;
    /// A column header.
    pub const COLUMN: u32 = 2;
    /// Both.
    pub const BOTH: u32 = 3;
}

// ---------------------------------------------------------------------------
// Node types and fields
// ---------------------------------------------------------------------------

/// The registered type of a node. Built-in types carry Lexical's JSON type
/// names; [NodeType::Custom] is a type a downstream crate registers (its name
/// comes from its [NodeClass]).
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum NodeType {
    /// "root"
    Root,
    /// "paragraph"
    Paragraph,
    /// "text"
    Text,
    /// "linebreak"
    LineBreak,
    /// "tab"
    Tab,
    /// "heading" (@lexical/rich-text)
    Heading,
    /// "quote" (@lexical/rich-text)
    Quote,
    /// "list" (@lexical/list)
    List,
    /// "listitem" (@lexical/list)
    ListItem,
    /// "link" (@lexical/link)
    Link,
    /// "autolink" (@lexical/link)
    AutoLink,
    /// "code" (@lexical/code)
    Code,
    /// "code-highlight" (@lexical/code)
    CodeHighlight,
    /// "table" (@lexical/table)
    Table,
    /// "tablerow" (@lexical/table)
    TableRow,
    /// "tablecell" (@lexical/table)
    TableCell,
    /// "horizontalrule" (@lexical/extension)
    HorizontalRule,
    /// A registered custom type.
    Custom,
}

impl NodeType {
    /// Every built-in type.
    pub const BUILTIN: [NodeType; 17] = [
        NodeType::Root,
        NodeType::Paragraph,
        NodeType::Text,
        NodeType::LineBreak,
        NodeType::Tab,
        NodeType::Heading,
        NodeType::Quote,
        NodeType::List,
        NodeType::ListItem,
        NodeType::Link,
        NodeType::AutoLink,
        NodeType::Code,
        NodeType::CodeHighlight,
        NodeType::Table,
        NodeType::TableRow,
        NodeType::TableCell,
        NodeType::HorizontalRule,
    ];

    /// The JSON type of a built-in type ("" for custom types).
    pub fn builtin_name(self) -> &'static str {
        match self {
            NodeType::Root => "root",
            NodeType::Paragraph => "paragraph",
            NodeType::Text => "text",
            NodeType::LineBreak => "linebreak",
            NodeType::Tab => "tab",
            NodeType::Heading => "heading",
            NodeType::Quote => "quote",
            NodeType::List => "list",
            NodeType::ListItem => "listitem",
            NodeType::Link => "link",
            NodeType::AutoLink => "autolink",
            NodeType::Code => "code",
            NodeType::CodeHighlight => "code-highlight",
            NodeType::Table => "table",
            NodeType::TableRow => "tablerow",
            NodeType::TableCell => "tablecell",
            NodeType::HorizontalRule => "horizontalrule",
            NodeType::Custom => "",
        }
    }

    /// The built-in type with this JSON type name.
    pub fn from_builtin_name(name: &str) -> Option<Self> {
        Self::BUILTIN
            .iter()
            .copied()
            .find(|t| t.builtin_name() == name)
    }
}

/// The fields every element node has (ElementNode's __first, __last, __size,
/// __format, __style, __indent, __dir, __textFormat, __textStyle).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ElementFields {
    /// The first child.
    pub first: Option<NodeKey>,
    /// The last child.
    pub last: Option<NodeKey>,
    /// The number of children.
    pub size: usize,
    /// The alignment.
    pub format: ElementFormat,
    /// The block's own CSS style.
    pub style: String,
    /// The indent level.
    pub indent: u32,
    /// The text direction.
    pub dir: Option<Direction>,
    /// The text format a caret in the empty block types with.
    pub text_format: u32,
    /// The text style a caret in the empty block types with.
    pub text_style: String,
}

/// The fields of a text node (TextNode's __text, __format, __style, __mode,
/// __detail).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextFields {
    /// The text.
    pub text: String,
    /// The format bits (IS_BOLD and friends).
    pub format: u32,
    /// The CSS style.
    pub style: String,
    /// The mode.
    pub mode: TextMode,
    /// The detail bits (IS_DIRECTIONLESS, IS_UNMERGEABLE).
    pub detail: u32,
}

/// The base class a node derives from.
#[derive(Clone, Debug, PartialEq)]
pub enum NodeData {
    /// An ElementNode.
    Element(ElementFields),
    /// A TextNode.
    Text(TextFields),
    /// The LineBreakNode.
    LineBreak,
    /// A DecoratorNode.
    Decorator,
}

/// A list node's own fields.
#[derive(Clone, Debug, PartialEq)]
pub struct ListFields {
    /// The list type (its tag follows from it).
    pub list_type: ListType,
    /// The first number.
    pub start: f64,
}

/// A list item's own fields.
#[derive(Clone, Debug, PartialEq)]
pub struct ListItemFields {
    /// Its number in the list.
    pub value: f64,
    /// Whether it is checked (meaningful in a check list).
    pub checked: Option<bool>,
}

/// A link's (or autolink's) own fields.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct LinkFields {
    /// The URL.
    pub url: String,
    /// The target attribute.
    pub target: Option<String>,
    /// The rel attribute.
    pub rel: Option<String>,
    /// The title attribute.
    pub title: Option<String>,
    /// AutoLinkNode only: the user unlinked it.
    pub is_unlinked: bool,
}

/// A code block's own fields.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CodeFields {
    /// The language.
    pub language: Option<String>,
    /// The theme.
    pub theme: Option<String>,
    /// Whether the language has a highlighter (not serialized).
    pub is_syntax_highlight_supported: bool,
}

/// A table's own fields.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TableFields {
    /// Column widths.
    pub col_widths: Option<Vec<f64>>,
    /// Frozen columns.
    pub frozen_column_count: f64,
    /// Frozen rows.
    pub frozen_row_count: f64,
    /// Row striping.
    pub row_striping: bool,
}

/// A table cell's own fields.
#[derive(Clone, Debug, PartialEq)]
pub struct TableCellFields {
    /// Columns spanned.
    pub col_span: u32,
    /// Rows spanned.
    pub row_span: u32,
    /// Header bits ([table_cell_header_states]).
    pub header_state: u32,
    /// The width.
    pub width: Option<f64>,
    /// The background colour.
    pub background_color: Option<String>,
    /// The vertical alignment.
    pub vertical_align: Option<String>,
}

impl Default for TableCellFields {
    fn default() -> Self {
        Self {
            col_span: 1,
            row_span: 1,
            header_state: 0,
            width: None,
            background_color: None,
            vertical_align: None,
        }
    }
}

/// A custom node's class and data.
pub struct CustomExt {
    /// The class (behaviour and JSON).
    pub class: Rc<dyn NodeClass>,
    /// The node's own data.
    pub data: Box<dyn CustomData>,
}

impl Clone for CustomExt {
    fn clone(&self) -> Self {
        Self {
            class: self.class.clone(),
            data: self.data.clone_box(),
        }
    }
}

impl fmt::Debug for CustomExt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CustomExt")
            .field("type", &self.class.node_type())
            .field("data", &self.data)
            .finish()
    }
}

/// The fields a node type adds to its base class.
#[derive(Clone, Debug)]
pub enum NodeExt {
    /// No own fields.
    None,
    /// HeadingNode.
    Heading(HeadingTag),
    /// ListNode.
    List(ListFields),
    /// ListItemNode.
    ListItem(ListItemFields),
    /// LinkNode and AutoLinkNode.
    Link(LinkFields),
    /// CodeNode.
    Code(CodeFields),
    /// CodeHighlightNode: the highlight type.
    CodeHighlight(Option<String>),
    /// TableNode.
    Table(TableFields),
    /// TableRowNode: the height.
    TableRow(Option<f64>),
    /// TableCellNode.
    TableCell(TableCellFields),
    /// A custom node.
    Custom(CustomExt),
}

/// One node: its key, its place in the tree, its NodeState and its fields.
/// Nodes are read through [super::Cx] by key; writes go through the context
/// so dirty tracking and copy-on-write stay correct.
#[derive(Clone, Debug)]
pub struct Node {
    pub(crate) key: NodeKey,
    pub(crate) parent: Option<NodeKey>,
    pub(crate) prev: Option<NodeKey>,
    pub(crate) next: Option<NodeKey>,
    pub(crate) state: Option<NodeState>,
    pub(crate) ty: NodeType,
    pub(crate) data: NodeData,
    pub(crate) ext: NodeExt,
}

impl Node {
    pub(crate) fn new(key: NodeKey, ty: NodeType, data: NodeData, ext: NodeExt) -> Self {
        Self {
            key,
            parent: None,
            prev: None,
            next: None,
            state: None,
            ty,
            data,
            ext,
        }
    }

    /// The node's key.
    pub fn key(&self) -> NodeKey {
        self.key
    }

    /// The parent's key (getParent).
    pub fn parent(&self) -> Option<NodeKey> {
        self.parent
    }

    /// The previous sibling's key.
    pub fn prev(&self) -> Option<NodeKey> {
        self.prev
    }

    /// The next sibling's key.
    pub fn next(&self) -> Option<NodeKey> {
        self.next
    }

    /// The node's type.
    pub fn node_type(&self) -> NodeType {
        self.ty
    }

    /// The JSON type name (getType).
    pub fn type_name(&self) -> &str {
        match &self.ext {
            NodeExt::Custom(c) => c.class.node_type(),
            _ => self.ty.builtin_name(),
        }
    }

    /// The node's NodeState, if it has one.
    pub fn node_state(&self) -> Option<&NodeState> {
        self.state.as_ref()
    }

    /// The base-class data.
    pub fn data(&self) -> &NodeData {
        &self.data
    }

    /// The type's own fields.
    pub fn ext(&self) -> &NodeExt {
        &self.ext
    }

    /// The element fields, for element nodes.
    pub fn element(&self) -> Option<&ElementFields> {
        match &self.data {
            NodeData::Element(e) => Some(e),
            _ => None,
        }
    }

    pub(crate) fn element_mut(&mut self) -> Option<&mut ElementFields> {
        match &mut self.data {
            NodeData::Element(e) => Some(e),
            _ => None,
        }
    }

    /// The text fields, for text nodes (text, tab, code-highlight and custom
    /// text-based types).
    pub fn text(&self) -> Option<&TextFields> {
        match &self.data {
            NodeData::Text(t) => Some(t),
            _ => None,
        }
    }

    pub(crate) fn text_mut(&mut self) -> Option<&mut TextFields> {
        match &mut self.data {
            NodeData::Text(t) => Some(t),
            _ => None,
        }
    }

    /// $isElementNode.
    pub fn is_element(&self) -> bool {
        matches!(self.data, NodeData::Element(_))
    }

    /// $isTextNode (includes tabs and code highlights).
    pub fn is_text(&self) -> bool {
        matches!(self.data, NodeData::Text(_))
    }

    /// $isDecoratorNode.
    pub fn is_decorator(&self) -> bool {
        matches!(self.data, NodeData::Decorator)
    }

    /// $isLineBreakNode.
    pub fn is_line_break(&self) -> bool {
        matches!(self.data, NodeData::LineBreak)
    }

    /// $isLeafNode: text, line break or decorator.
    pub fn is_leaf(&self) -> bool {
        !self.is_element()
    }

    /// $isRootNode.
    pub fn is_root(&self) -> bool {
        self.ty == NodeType::Root
    }

    /// The text of a text node ("" otherwise).
    pub fn text_str(&self) -> &str {
        match &self.data {
            NodeData::Text(t) => &t.text,
            _ => "",
        }
    }

    /// The custom class, for custom nodes.
    pub fn custom_class(&self) -> Option<&Rc<dyn NodeClass>> {
        match &self.ext {
            NodeExt::Custom(c) => Some(&c.class),
            _ => None,
        }
    }

    /// The custom data, downcast to its type.
    pub fn custom_data<T: 'static>(&self) -> Option<&T> {
        match &self.ext {
            NodeExt::Custom(c) => c.data.as_any().downcast_ref::<T>(),
            _ => None,
        }
    }

    pub(crate) fn custom_data_mut<T: 'static>(&mut self) -> Option<&mut T> {
        match &mut self.ext {
            NodeExt::Custom(c) => c.data.as_any_mut().downcast_mut::<T>(),
            _ => None,
        }
    }

    /// The heading tag of a heading.
    pub fn heading_tag(&self) -> Option<HeadingTag> {
        match &self.ext {
            NodeExt::Heading(t) => Some(*t),
            _ => None,
        }
    }

    /// The list fields of a list.
    pub fn list(&self) -> Option<&ListFields> {
        match &self.ext {
            NodeExt::List(l) => Some(l),
            _ => None,
        }
    }

    /// The list item fields of a list item.
    pub fn list_item(&self) -> Option<&ListItemFields> {
        match &self.ext {
            NodeExt::ListItem(l) => Some(l),
            _ => None,
        }
    }

    /// The link fields of a link or autolink.
    pub fn link(&self) -> Option<&LinkFields> {
        match &self.ext {
            NodeExt::Link(l) => Some(l),
            _ => None,
        }
    }

    /// The code fields of a code block.
    pub fn code(&self) -> Option<&CodeFields> {
        match &self.ext {
            NodeExt::Code(c) => Some(c),
            _ => None,
        }
    }

    /// The highlight type of a code highlight.
    pub fn highlight_type(&self) -> Option<&str> {
        match &self.ext {
            NodeExt::CodeHighlight(h) => h.as_deref(),
            _ => None,
        }
    }

    /// The table fields of a table.
    pub fn table(&self) -> Option<&TableFields> {
        match &self.ext {
            NodeExt::Table(t) => Some(t),
            _ => None,
        }
    }

    /// The height of a table row.
    pub fn table_row_height(&self) -> Option<f64> {
        match &self.ext {
            NodeExt::TableRow(h) => *h,
            _ => None,
        }
    }

    /// The cell fields of a table cell.
    pub fn table_cell(&self) -> Option<&TableCellFields> {
        match &self.ext {
            NodeExt::TableCell(c) => Some(c),
            _ => None,
        }
    }
}

/// The length of a string in UTF-16 code units (JavaScript's length). Offsets
/// in this engine are UTF-8 byte offsets; this converts for callers that
/// need JavaScript's counts.
pub fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// The UTF-16 offset of a UTF-8 byte offset in s.
pub fn utf8_to_utf16_offset(s: &str, byte: usize) -> usize {
    utf16_len(&s[..floor_char_boundary(s, byte)])
}

/// The UTF-8 byte offset of a UTF-16 offset in s (clamped to s).
pub fn utf16_to_utf8_offset(s: &str, units: usize) -> usize {
    let mut count = 0;
    for (i, c) in s.char_indices() {
        if count >= units {
            return i;
        }
        count += c.len_utf16();
    }
    s.len()
}

/// The largest char boundary at or below index (clamped to s's length).
pub fn floor_char_boundary(s: &str, index: usize) -> usize {
    if index >= s.len() {
        return s.len();
    }
    let mut i = index;
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

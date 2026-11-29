//! Markdown's canonical AST, upstream `Markdown/ast.ts`: mdast-aligned nodes, with
//! `visitMarkdownNodes` and `markdownAstText`. Serialized
//! with serde, a tree reads as upstream's JSON: the same `type` tags and field names, absent
//! optional fields left out. Offsets are UTF-8 bytes (upstream's are UTF-16 units).

use serde::Serialize;

/// Upstream `MarkdownAstDataValue`: finite JSON-like data an extension node carries.
pub type DataValue = serde_json::Value;

/// Upstream `MarkdownAstPoint`: a place in the source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Point {
    #[serde(skip_serializing_if = "Option::is_none")]
    /// The 1-based line.
    pub line: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// The 1-based column.
    pub column: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// The 0-based offset in the source.
    pub offset: Option<usize>,
}

/// Upstream `MarkdownAstPosition`: where a node starts and ends in the source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Position {
    /// Where the node starts.
    pub start: Point,
    /// Where it ends.
    pub end: Point,
}

impl Position {
    /// A position with offsets only, as the parser stamps top-level blocks.
    pub fn offsets(start: usize, end: usize) -> Self {
        Position {
            start: Point {
                offset: Some(start),
                ..Point::default()
            },
            end: Point {
                offset: Some(end),
                ..Point::default()
            },
        }
    }
}

/// Upstream `MarkdownAstExtensionNode`: a plugin's node.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ExtensionNode {
    /// The name of the plugin that recognized it.
    pub plugin: String,
    /// The node's name within the plugin.
    pub name: String,
    /// The data its renderer reads.
    pub data: DataValue,
    /// Whether it is inline or a block.
    pub display: ExtensionDisplay,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Its exact source text, when it came from source.
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Where the node sits in the source, when parsing recorded it.
    pub position: Option<Position>,
}

impl ExtensionNode {
    /// Upstream `isMarkdownExtensionNode`: whether this is `plugin`'s node named `name`.
    pub fn is(&self, plugin: &str, name: &str) -> bool {
        self.plugin == plugin && self.name == name
    }
}

/// Whether an extension node is phrasing or flow content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ExtensionDisplay {
    /// Inside a line of text.
    Inline,
    /// A block of its own.
    Block,
}

/// A node with a string value: `text`, `inlineCode`, `inlineMath` and block `math`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Literal {
    /// The text.
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Where the node sits in the source, when parsing recorded it.
    pub position: Option<Position>,
    /// Upstream `MarkdownAstNodeBase.data`: finite JSON-like data a transform attached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<DataValue>,
}

/// A phrasing parent: `strong`, `emphasis` and `delete`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Parent {
    /// Its inline content.
    pub children: Vec<Phrasing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Where the node sits in the source, when parsing recorded it.
    pub position: Option<Position>,
    /// Upstream `MarkdownAstNodeBase.data`: finite JSON-like data a transform attached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<DataValue>,
}

/// Upstream `MarkdownAstLink`. An unsafe destination is the empty string.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Link {
    /// The destination.
    pub url: String,
    /// Its inline content.
    pub children: Vec<Phrasing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Where the node sits in the source, when parsing recorded it.
    pub position: Option<Position>,
    /// Upstream `MarkdownAstNodeBase.data`: finite JSON-like data a transform attached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<DataValue>,
}

/// Upstream `MarkdownAstImage`, inline or as a block of its own.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Image {
    /// The image's URL.
    pub url: String,
    /// Its alternative text.
    pub alt: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Where the node sits in the source, when parsing recorded it.
    pub position: Option<Position>,
    /// Upstream `MarkdownAstNodeBase.data`: finite JSON-like data a transform attached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<DataValue>,
}

/// Upstream `MarkdownAstCitation`: `[id]` or `【id】` naming a known source.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Citation {
    /// The cited source's id.
    pub source_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Where the node sits in the source, when parsing recorded it.
    pub position: Option<Position>,
    /// Upstream `MarkdownAstNodeBase.data`: finite JSON-like data a transform attached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<DataValue>,
}

/// A node with no content: `break` and `thematicBreak`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Void {
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Where the node sits in the source, when parsing recorded it.
    pub position: Option<Position>,
    /// Upstream `MarkdownAstNodeBase.data`: finite JSON-like data a transform attached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<DataValue>,
}

/// Upstream `MarkdownAstPhrasingContent`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Phrasing {
    /// An mdast `text` node.
    Text(Literal),
    /// An mdast `strong` node.
    Strong(Parent),
    /// An mdast `emphasis` node.
    Emphasis(Parent),
    /// An mdast `delete` node.
    Delete(Parent),
    /// An mdast `inlineCode` node.
    InlineCode(Literal),
    /// An mdast `inlineMath` node.
    InlineMath(Literal),
    /// An mdast `link` node.
    Link(Link),
    /// An mdast `image` node.
    Image(Image),
    /// An mdast `citation` node.
    Citation(Citation),
    /// An mdast `break` node.
    Break(Void),
    /// An extension node whose `display` is `inline`.
    Extension(ExtensionNode),
}

/// Upstream `MarkdownAstHeading`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Heading {
    /// 1 to 6.
    pub depth: u8,
    /// Its inline content.
    pub children: Vec<Phrasing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Where the node sits in the source, when parsing recorded it.
    pub position: Option<Position>,
    /// Upstream `MarkdownAstNodeBase.data`: finite JSON-like data a transform attached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<DataValue>,
    /// Upstream's hidden source-heading marker: which parsed heading this is, so a
    /// plugin-authored transform cannot re-level, forge or duplicate it. A new heading has
    /// none; a clone keeps its original's, as a JavaScript spread copy does.
    #[serde(skip)]
    pub identity: HeadingIdentity,
}

/// The identity a parsed heading carries through the transform pipeline (upstream's
/// `sourceHeadingMarker`). Only the pipeline can give one; it never serializes, and it
/// takes no part in equality, since it is provenance rather than content.
#[derive(Clone, Copy, Default)]
pub struct HeadingIdentity(pub(crate) Option<SourceHeading>);

/// One run's mark on one parsed heading: the run, the heading's index in it, and the
/// depth it was parsed with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SourceHeading {
    pub(crate) run: u64,
    pub(crate) index: usize,
    pub(crate) depth: u8,
}

impl HeadingIdentity {
    /// Whether the transform pipeline marked this heading as parsed from source.
    pub fn is_source(&self) -> bool {
        self.0.is_some()
    }
}

impl PartialEq for HeadingIdentity {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for HeadingIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() {
            "HeadingIdentity(source)"
        } else {
            "HeadingIdentity(none)"
        })
    }
}

/// Upstream `MarkdownAstParagraph` (and the content of a table cell).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Paragraph {
    /// Its inline content.
    pub children: Vec<Phrasing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Where the node sits in the source, when parsing recorded it.
    pub position: Option<Position>,
    /// Upstream `MarkdownAstNodeBase.data`: finite JSON-like data a transform attached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<DataValue>,
}

/// Upstream `MarkdownAstCode`: a fenced code block.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Code {
    /// The info string's first word; `null` in JSON when the fence names none.
    pub lang: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// The rest of the fence's info string after the language.
    pub meta: Option<String>,
    /// The code.
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Where the node sits in the source, when parsing recorded it.
    pub position: Option<Position>,
    /// Upstream `MarkdownAstNodeBase.data`: finite JSON-like data a transform attached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<DataValue>,
    /// Upstream's hidden `markdownFenceProposal`: the block extension node a semantic-fence
    /// transform (`create_markdown_fence_transform`) proposes to render in this fence's
    /// place. It never serializes.
    #[serde(skip)]
    pub proposal: FenceProposal,
}

/// A semantic-fence transform's proposal for a code node (upstream
/// `MarkdownFenceProposal`). Only that helper can make one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FenceProposal(pub(crate) Option<Box<ExtensionNode>>);

impl FenceProposal {
    /// The proposed block extension node, if a fence transform claimed this fence.
    pub fn node(&self) -> Option<&ExtensionNode> {
        self.0.as_deref()
    }
}

impl Code {
    /// Upstream `getMarkdownFenceProposal`: the extension node a semantic-fence transform
    /// proposed for this fence.
    pub fn fence_proposal(&self) -> Option<&ExtensionNode> {
        self.proposal.node()
    }

    /// Upstream `getMarkdownAstLegacyCodeLanguage`: the info string's leading ASCII
    /// word characters (`info.match(/^(\w*)/)?.[1] || null`), the language the
    /// released `code` renderer receives.
    pub fn legacy_language(&self) -> Option<&str> {
        let lang = self.lang.as_deref()?;
        let end = lang
            .bytes()
            .position(|b| !(b.is_ascii_alphanumeric() || b == b'_'))
            .unwrap_or(lang.len());
        (end > 0).then(|| &lang[..end])
    }
}

/// Upstream `MarkdownAstBlockquote`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Blockquote {
    /// Its blocks.
    pub children: Vec<Block>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Where the node sits in the source, when parsing recorded it.
    pub position: Option<Position>,
    /// Upstream `MarkdownAstNodeBase.data`: finite JSON-like data a transform attached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<DataValue>,
}

/// Upstream `MarkdownAstListItem`. `checked` is set on a task item.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(tag = "type", rename = "listItem")]
pub struct ListItem {
    #[serde(skip_serializing_if = "Option::is_none")]
    /// For a task item, whether it is checked.
    pub checked: Option<bool>,
    /// Its blocks.
    pub children: Vec<Block>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Where the node sits in the source, when parsing recorded it.
    pub position: Option<Position>,
    /// Upstream `MarkdownAstNodeBase.data`: finite JSON-like data a transform attached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<DataValue>,
}

/// Upstream `MarkdownAstList`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct List {
    /// Whether it is numbered.
    pub ordered: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// The first number of a numbered list.
    pub start: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Whether it is loose (blank lines between items).
    pub spread: Option<bool>,
    /// `.` or `)`, on ordered lists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delimiter: Option<char>,
    /// Its items.
    pub children: Vec<ListItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Where the node sits in the source, when parsing recorded it.
    pub position: Option<Position>,
    /// Upstream `MarkdownAstNodeBase.data`: finite JSON-like data a transform attached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<DataValue>,
    /// Upstream's hidden `listMarkerShapes` entry: the markers a list the block parser
    /// built opened its items with. The incremental parser joins a streamed list with the
    /// one before it only when their shapes agree, as the full parse does. It never
    /// serializes and takes no part in equality.
    #[serde(skip)]
    pub marker_shape: ListMarkerShape,
}

/// The indentation and the bullet (or ordered delimiter) of a parsed list's markers
/// (upstream `${baseIndent}:${ordered ? delim : bullet}`). A list a transform or the
/// Remark adapter made has none.
#[derive(Clone, Copy, Default)]
pub struct ListMarkerShape(pub(crate) Option<(usize, char)>);

impl ListMarkerShape {
    /// Whether the block parser recorded this list's markers.
    pub fn is_known(&self) -> bool {
        self.0.is_some()
    }
}

impl PartialEq for ListMarkerShape {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for ListMarkerShape {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            Some((indent, marker)) => write!(f, "ListMarkerShape({indent}:{marker})"),
            None => f.write_str("ListMarkerShape(none)"),
        }
    }
}

/// Upstream `MarkdownAstTableAlignment`; `None` (JSON `null`) when a column sets none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TableAlign {
    /// Left aligned.
    Left,
    /// Centered.
    Center,
    /// Right aligned.
    Right,
}

/// Upstream `MarkdownAstTableCell`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(tag = "type", rename = "tableCell")]
pub struct TableCell {
    /// Its inline content.
    pub children: Vec<Phrasing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Where the node sits in the source, when parsing recorded it.
    pub position: Option<Position>,
    /// Upstream `MarkdownAstNodeBase.data`: finite JSON-like data a transform attached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<DataValue>,
}

/// Upstream `MarkdownAstTableRow`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(tag = "type", rename = "tableRow")]
pub struct TableRow {
    /// Its cells.
    pub children: Vec<TableCell>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Where the node sits in the source, when parsing recorded it.
    pub position: Option<Position>,
    /// Upstream `MarkdownAstNodeBase.data`: finite JSON-like data a transform attached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<DataValue>,
}

/// Upstream `MarkdownAstTable`: the first row is the header.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Table {
    /// Each column's alignment, or none.
    pub align: Vec<Option<TableAlign>>,
    /// Its rows; the first is the header row.
    pub children: Vec<TableRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Where the node sits in the source, when parsing recorded it.
    pub position: Option<Position>,
    /// Upstream `MarkdownAstNodeBase.data`: finite JSON-like data a transform attached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<DataValue>,
}

/// Upstream `MarkdownAstBlockContent`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Block {
    /// An mdast `heading` node.
    Heading(Heading),
    /// An mdast `paragraph` node.
    Paragraph(Paragraph),
    /// An mdast `code` node.
    Code(Code),
    /// An mdast `math` node.
    Math(Literal),
    /// An mdast `blockquote` node.
    Blockquote(Blockquote),
    /// An mdast `list` node.
    List(List),
    /// An mdast `table` node.
    Table(Table),
    /// An mdast `thematicBreak` node.
    ThematicBreak(Void),
    /// An mdast `image` node.
    Image(Image),
    /// An extension node whose `display` is `block`.
    Extension(ExtensionNode),
}

/// Upstream `MarkdownAstRoot`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(tag = "type", rename = "root")]
pub struct Root {
    /// Its blocks.
    pub children: Vec<Block>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Where the node sits in the source, when parsing recorded it.
    pub position: Option<Position>,
    /// Upstream `MarkdownAstNodeBase.data`: finite JSON-like data a transform attached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<DataValue>,
}

/// Upstream `markdownAstText`: the plain text of phrasing content. Images give their alt
/// text, citations and breaks nothing, extension nodes their `source`.
pub fn markdown_ast_text(nodes: &[Phrasing]) -> String {
    markdown_ast_text_with(nodes, &|node| node.source.clone().unwrap_or_default())
}

/// Upstream `markdownAstText` with its `extensionText` argument: the plain text of phrasing
/// content, each extension node given by `extension_text` (Markdown passes
/// `PreparedMarkdownPlugins::extension_text`, the owning renderer's `toText`).
pub fn markdown_ast_text_with(
    nodes: &[Phrasing],
    extension_text: &dyn Fn(&ExtensionNode) -> String,
) -> String {
    let mut text = String::new();
    push_text(nodes, &mut text, extension_text);
    text
}

fn push_text(
    nodes: &[Phrasing],
    text: &mut String,
    extension_text: &dyn Fn(&ExtensionNode) -> String,
) {
    for node in nodes {
        match node {
            Phrasing::Text(n) | Phrasing::InlineCode(n) | Phrasing::InlineMath(n) => {
                text.push_str(&n.value)
            }
            Phrasing::Strong(n) | Phrasing::Emphasis(n) | Phrasing::Delete(n) => {
                push_text(&n.children, text, extension_text)
            }
            Phrasing::Link(n) => push_text(&n.children, text, extension_text),
            Phrasing::Image(n) => text.push_str(&n.alt),
            Phrasing::Citation(_) | Phrasing::Break(_) => {}
            Phrasing::Extension(n) => text.push_str(&extension_text(n)),
        }
    }
}

/// Upstream `MarkdownAstNodeMap`'s keys: every node `type` of the canonical tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NodeType {
    /// mdast `root`.
    Root,
    /// mdast `text`.
    Text,
    /// mdast `strong`.
    Strong,
    /// mdast `emphasis`.
    Emphasis,
    /// mdast `delete`.
    Delete,
    /// mdast `inlineCode`.
    InlineCode,
    /// mdast `inlineMath`.
    InlineMath,
    /// mdast `break`.
    Break,
    /// mdast `link`.
    Link,
    /// mdast `image`.
    Image,
    /// mdast `citation`.
    Citation,
    /// mdast `heading`.
    Heading,
    /// mdast `paragraph`.
    Paragraph,
    /// mdast `code`.
    Code,
    /// mdast `math`.
    Math,
    /// mdast `blockquote`.
    Blockquote,
    /// mdast `list`.
    List,
    /// mdast `listItem`.
    ListItem,
    /// mdast `table`.
    Table,
    /// mdast `tableRow`.
    TableRow,
    /// mdast `tableCell`.
    TableCell,
    /// mdast `thematicBreak`.
    ThematicBreak,
    /// mdast `extension`.
    Extension,
}

impl NodeType {
    /// The node's `type` string, as upstream's JSON spells it.
    pub fn as_str(self) -> &'static str {
        match self {
            NodeType::Root => "root",
            NodeType::Text => "text",
            NodeType::Strong => "strong",
            NodeType::Emphasis => "emphasis",
            NodeType::Delete => "delete",
            NodeType::InlineCode => "inlineCode",
            NodeType::InlineMath => "inlineMath",
            NodeType::Break => "break",
            NodeType::Link => "link",
            NodeType::Image => "image",
            NodeType::Citation => "citation",
            NodeType::Heading => "heading",
            NodeType::Paragraph => "paragraph",
            NodeType::Code => "code",
            NodeType::Math => "math",
            NodeType::Blockquote => "blockquote",
            NodeType::List => "list",
            NodeType::ListItem => "listItem",
            NodeType::Table => "table",
            NodeType::TableRow => "tableRow",
            NodeType::TableCell => "tableCell",
            NodeType::ThematicBreak => "thematicBreak",
            NodeType::Extension => "extension",
        }
    }
}

/// A borrowed node of any type: what [`visit_markdown_nodes`] hands its visitor, the
/// variant narrowing it by kind as upstream's `MarkdownAstNodeMap` does.
#[derive(Clone, Copy, Debug)]
pub enum NodeRef<'a> {
    /// An mdast `root` node.
    Root(&'a Root),
    /// An mdast `text` node.
    Text(&'a Literal),
    /// An mdast `strong` node.
    Strong(&'a Parent),
    /// An mdast `emphasis` node.
    Emphasis(&'a Parent),
    /// An mdast `delete` node.
    Delete(&'a Parent),
    /// An mdast `inlineCode` node.
    InlineCode(&'a Literal),
    /// An mdast `inlineMath` node.
    InlineMath(&'a Literal),
    /// An mdast `break` node.
    Break(&'a Void),
    /// An mdast `link` node.
    Link(&'a Link),
    /// An mdast `image` node.
    Image(&'a Image),
    /// An mdast `citation` node.
    Citation(&'a Citation),
    /// An mdast `heading` node.
    Heading(&'a Heading),
    /// An mdast `paragraph` node.
    Paragraph(&'a Paragraph),
    /// An mdast `code` node.
    Code(&'a Code),
    /// An mdast `math` node.
    Math(&'a Literal),
    /// An mdast `blockquote` node.
    Blockquote(&'a Blockquote),
    /// An mdast `list` node.
    List(&'a List),
    /// An mdast `listItem` node.
    ListItem(&'a ListItem),
    /// An mdast `table` node.
    Table(&'a Table),
    /// An mdast `tableRow` node.
    TableRow(&'a TableRow),
    /// An mdast `tableCell` node.
    TableCell(&'a TableCell),
    /// An mdast `thematicBreak` node.
    ThematicBreak(&'a Void),
    /// An mdast `extension` node.
    Extension(&'a ExtensionNode),
}

impl<'a> NodeRef<'a> {
    /// The node's type.
    pub fn node_type(self) -> NodeType {
        match self {
            NodeRef::Root(_) => NodeType::Root,
            NodeRef::Text(_) => NodeType::Text,
            NodeRef::Strong(_) => NodeType::Strong,
            NodeRef::Emphasis(_) => NodeType::Emphasis,
            NodeRef::Delete(_) => NodeType::Delete,
            NodeRef::InlineCode(_) => NodeType::InlineCode,
            NodeRef::InlineMath(_) => NodeType::InlineMath,
            NodeRef::Break(_) => NodeType::Break,
            NodeRef::Link(_) => NodeType::Link,
            NodeRef::Image(_) => NodeType::Image,
            NodeRef::Citation(_) => NodeType::Citation,
            NodeRef::Heading(_) => NodeType::Heading,
            NodeRef::Paragraph(_) => NodeType::Paragraph,
            NodeRef::Code(_) => NodeType::Code,
            NodeRef::Math(_) => NodeType::Math,
            NodeRef::Blockquote(_) => NodeType::Blockquote,
            NodeRef::List(_) => NodeType::List,
            NodeRef::ListItem(_) => NodeType::ListItem,
            NodeRef::Table(_) => NodeType::Table,
            NodeRef::TableRow(_) => NodeType::TableRow,
            NodeRef::TableCell(_) => NodeType::TableCell,
            NodeRef::ThematicBreak(_) => NodeType::ThematicBreak,
            NodeRef::Extension(_) => NodeType::Extension,
        }
    }

    /// The node's `data`: an extension node's own, or what a transform attached to any
    /// other node.
    pub fn data(self) -> Option<&'a DataValue> {
        match self {
            NodeRef::Root(n) => n.data.as_ref(),
            NodeRef::Text(n)
            | NodeRef::InlineCode(n)
            | NodeRef::InlineMath(n)
            | NodeRef::Math(n) => n.data.as_ref(),
            NodeRef::Strong(n) | NodeRef::Emphasis(n) | NodeRef::Delete(n) => n.data.as_ref(),
            NodeRef::Break(n) | NodeRef::ThematicBreak(n) => n.data.as_ref(),
            NodeRef::Link(n) => n.data.as_ref(),
            NodeRef::Image(n) => n.data.as_ref(),
            NodeRef::Citation(n) => n.data.as_ref(),
            NodeRef::Heading(n) => n.data.as_ref(),
            NodeRef::Paragraph(n) => n.data.as_ref(),
            NodeRef::Code(n) => n.data.as_ref(),
            NodeRef::Blockquote(n) => n.data.as_ref(),
            NodeRef::List(n) => n.data.as_ref(),
            NodeRef::ListItem(n) => n.data.as_ref(),
            NodeRef::Table(n) => n.data.as_ref(),
            NodeRef::TableRow(n) => n.data.as_ref(),
            NodeRef::TableCell(n) => n.data.as_ref(),
            NodeRef::Extension(n) => Some(&n.data),
        }
    }

    /// The node's children, in order (none for a leaf).
    pub fn children(self) -> Vec<NodeRef<'a>> {
        fn phrasing(nodes: &[Phrasing]) -> Vec<NodeRef<'_>> {
            nodes.iter().map(NodeRef::from).collect()
        }
        fn blocks(nodes: &[Block]) -> Vec<NodeRef<'_>> {
            nodes.iter().map(NodeRef::from).collect()
        }
        match self {
            NodeRef::Root(n) => blocks(&n.children),
            NodeRef::Strong(n) | NodeRef::Emphasis(n) | NodeRef::Delete(n) => phrasing(&n.children),
            NodeRef::Link(n) => phrasing(&n.children),
            NodeRef::Heading(n) => phrasing(&n.children),
            NodeRef::Paragraph(n) => phrasing(&n.children),
            NodeRef::Blockquote(n) => blocks(&n.children),
            NodeRef::List(n) => n.children.iter().map(NodeRef::ListItem).collect(),
            NodeRef::ListItem(n) => blocks(&n.children),
            NodeRef::Table(n) => n.children.iter().map(NodeRef::TableRow).collect(),
            NodeRef::TableRow(n) => n.children.iter().map(NodeRef::TableCell).collect(),
            NodeRef::TableCell(n) => phrasing(&n.children),
            _ => Vec::new(),
        }
    }
}

impl<'a> From<&'a Phrasing> for NodeRef<'a> {
    fn from(node: &'a Phrasing) -> Self {
        match node {
            Phrasing::Text(n) => NodeRef::Text(n),
            Phrasing::Strong(n) => NodeRef::Strong(n),
            Phrasing::Emphasis(n) => NodeRef::Emphasis(n),
            Phrasing::Delete(n) => NodeRef::Delete(n),
            Phrasing::InlineCode(n) => NodeRef::InlineCode(n),
            Phrasing::InlineMath(n) => NodeRef::InlineMath(n),
            Phrasing::Link(n) => NodeRef::Link(n),
            Phrasing::Image(n) => NodeRef::Image(n),
            Phrasing::Citation(n) => NodeRef::Citation(n),
            Phrasing::Break(n) => NodeRef::Break(n),
            Phrasing::Extension(n) => NodeRef::Extension(n),
        }
    }
}

impl<'a> From<&'a Block> for NodeRef<'a> {
    fn from(node: &'a Block) -> Self {
        match node {
            Block::Heading(n) => NodeRef::Heading(n),
            Block::Paragraph(n) => NodeRef::Paragraph(n),
            Block::Code(n) => NodeRef::Code(n),
            Block::Math(n) => NodeRef::Math(n),
            Block::Blockquote(n) => NodeRef::Blockquote(n),
            Block::List(n) => NodeRef::List(n),
            Block::Table(n) => NodeRef::Table(n),
            Block::ThematicBreak(n) => NodeRef::ThematicBreak(n),
            Block::Image(n) => NodeRef::Image(n),
            Block::Extension(n) => NodeRef::Extension(n),
        }
    }
}

/// Upstream `visitMarkdownNodes`: calls `visitor` with every node of `node_type` in
/// `root`, depth first in document order.
pub fn visit_markdown_nodes<'a>(
    root: &'a Root,
    node_type: NodeType,
    visitor: &mut dyn FnMut(NodeRef<'a>),
) {
    fn visit<'a>(node: NodeRef<'a>, node_type: NodeType, visitor: &mut dyn FnMut(NodeRef<'a>)) {
        if node.node_type() == node_type {
            visitor(node);
        }
        for child in node.children() {
            visit(child, node_type, visitor);
        }
    }
    visit(NodeRef::Root(root), node_type, visitor);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_as_upstream_json() {
        let root = Root {
            children: vec![
                Block::Code(Code {
                    lang: None,
                    value: "x".into(),
                    ..Code::default()
                }),
                Block::Table(Table {
                    align: vec![None, Some(TableAlign::Center)],
                    children: vec![TableRow {
                        children: vec![TableCell {
                            children: vec![Phrasing::InlineCode(Literal {
                                value: "a".into(),
                                ..Literal::default()
                            })],
                            ..TableCell::default()
                        }],
                        ..TableRow::default()
                    }],
                    position: Some(Position::offsets(0, 3)),
                    ..Table::default()
                }),
                Block::ThematicBreak(Void::default()),
            ],
            ..Root::default()
        };
        assert_eq!(
            serde_json::to_string(&root).unwrap(),
            r#"{"type":"root","children":[{"type":"code","lang":null,"value":"x"},{"type":"table","align":[null,"center"],"children":[{"type":"tableRow","children":[{"type":"tableCell","children":[{"type":"inlineCode","value":"a"}]}]}],"position":{"start":{"offset":0},"end":{"offset":3}}},{"type":"thematicBreak"}]}"#
        );
    }

    #[test]
    fn legacy_language_is_the_leading_word() {
        let code = |lang: Option<&str>| Code {
            lang: lang.map(String::from),
            ..Code::default()
        };
        assert_eq!(code(Some("diff-tsx")).legacy_language(), Some("diff"));
        assert_eq!(code(Some("c++")).legacy_language(), Some("c"));
        assert_eq!(code(Some("+x")).legacy_language(), None);
        assert_eq!(code(None).legacy_language(), None);
    }
}

//! RichTextExtensionNode: the editor node for one Markdown plugin node, an
//! atomic decorator that keeps the exact source it was read from (what it
//! exports), its plugin's name and protocol version, the data the plugin
//! derived, and the text formats it sits inside (spec AST-064 FR7, FR10,
//! FR11). Registered with every surface and serializer so stored state that
//! holds plugin nodes always loads; it draws nothing itself (the surfaces
//! register how an editor draws it).
//!
//! Upstream: packages/richtext/src/markdownExtensionNode.ts.

use std::any::Any;
use std::collections::HashMap;
use std::rc::Rc;

use serde_json::Value;

use crate::lexical::html::{HtmlElement, HtmlNode};
use crate::lexical::{
    CustomData, Cx, Editor, JsonMap, NodeBase, NodeClass, NodeKey, NodeRegistration, PointType,
    RangeSelection, Selection, TextFormatType, json,
};

/// The JSON type of the node.
pub const RICH_TEXT_EXTENSION_NODE_TYPE: &str = "astryx-markdown-extension";

/// Whether a plugin node is phrasing or a block.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum ExtensionDisplayKind {
    /// 'inline'
    #[default]
    Inline,
    /// 'block'
    Block,
}

impl ExtensionDisplayKind {
    /// 'inline' or 'block'.
    pub fn name(self) -> &'static str {
        match self {
            ExtensionDisplayKind::Inline => "inline",
            ExtensionDisplayKind::Block => "block",
        }
    }
}

/// What one plugin node is: the parsed node's identity, data and source
/// (RichTextExtensionNodeFacts).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct RichTextExtensionNodeFacts {
    /// The plugin's name.
    pub plugin: String,
    /// The plugin's protocol version (apiVersion).
    pub api_version: f64,
    /// The node's name.
    pub name: String,
    /// inline or block.
    pub display: ExtensionDisplayKind,
    /// The data the plugin derived for rendering.
    pub data: Value,
    /// The exact Markdown the node was read from.
    pub source: String,
}

/// factsFrom: stored facts read defensively (a missing field becomes an
/// empty value).
pub fn facts_from(value: &JsonMap) -> RichTextExtensionNodeFacts {
    RichTextExtensionNodeFacts {
        plugin: value
            .get("plugin")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        api_version: value
            .get("apiVersion")
            .and_then(Value::as_f64)
            .unwrap_or(0.0),
        name: value
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        display: if value.get("display").and_then(Value::as_str) == Some("block") {
            ExtensionDisplayKind::Block
        } else {
            ExtensionDisplayKind::Inline
        },
        data: value.get("data").cloned().unwrap_or(Value::Null),
        source: value
            .get("source")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    }
}

/// The node's data: its facts and the text formats it sits inside.
#[derive(Clone, Debug, PartialEq)]
pub struct ExtensionNodeData {
    /// The facts.
    pub facts: RichTextExtensionNodeFacts,
    /// The text formats the node sits inside, as a text node's format bits
    /// (only inline nodes carry any).
    pub format: u32,
}

/// The facts and format as one JSON object, the data-markdown-extension
/// attribute's value.
fn facts_json(data: &ExtensionNodeData, into: &mut JsonMap) {
    let f = &data.facts;
    into.insert("plugin".into(), Value::String(f.plugin.clone()));
    into.insert("apiVersion".into(), json::number(f.api_version));
    into.insert("name".into(), Value::String(f.name.clone()));
    into.insert("display".into(), Value::String(f.display.name().into()));
    into.insert("data".into(), f.data.clone());
    into.insert("source".into(), Value::String(f.source.clone()));
    into.insert("format".into(), json::number(data.format as f64));
}

/// The attribute that carries a node's facts and formats in HTML.
pub const FACTS_ATTRIBUTE: &str = "data-markdown-extension";

/// The node class of RichTextExtensionNode.
pub struct RichTextExtensionNodeClass;

fn data_of(cx: &Cx, key: NodeKey) -> Option<&ExtensionNodeData> {
    cx.node(key).custom_data::<ExtensionNodeData>()
}

impl NodeClass for RichTextExtensionNodeClass {
    fn node_type(&self) -> &str {
        RICH_TEXT_EXTENSION_NODE_TYPE
    }

    fn base(&self) -> NodeBase {
        NodeBase::Decorator
    }

    fn import_json(&self, json: &JsonMap) -> Box<dyn CustomData> {
        let facts = facts_from(json);
        let format = json.get("format").and_then(Value::as_f64).unwrap_or(0.0);
        let format = if facts.display == ExtensionDisplayKind::Inline {
            format as u32
        } else {
            0
        };
        Box::new(ExtensionNodeData { facts, format })
    }

    fn export_json(&self, cx: &Cx, key: NodeKey, json: &mut JsonMap) {
        if let Some(data) = data_of(cx, key) {
            facts_json(data, json);
        }
    }

    fn is_inline(&self, cx: &Cx, key: NodeKey) -> bool {
        data_of(cx, key).is_none_or(|d| d.facts.display == ExtensionDisplayKind::Inline)
    }

    /// importDOM: a span or div carrying the node's facts in
    /// data-markdown-extension, at priority 4; its content is the node's
    /// drawing, so its children are dropped (convertExtensionElement).
    fn import_dom(
        &self,
        doc: &crate::lexical::dom::Document,
        node: crate::lexical::dom::DomId,
    ) -> Option<crate::lexical::DomConversion> {
        if !matches!(doc.node_name(node), "span" | "div") || !doc.has_attr(node, FACTS_ATTRIBUTE) {
            return None;
        }
        Some(crate::lexical::DomConversion {
            priority: 4,
            conversion: Rc::new(|cx, doc, node| {
                let Some((facts, format)) = doc
                    .attr(node, FACTS_ATTRIBUTE)
                    .and_then(facts_from_attribute)
                else {
                    return Vec::new();
                };
                vec![create_rich_text_extension_node(cx, facts, format)]
            }),
            drops_children: true,
        })
    }

    fn text_content(&self, cx: &Cx, key: NodeKey) -> Option<String> {
        Some(
            data_of(cx, key)
                .map(|d| d.facts.source.clone())
                .unwrap_or_default(),
        )
    }

    fn export_html(&self, cx: &Cx, key: NodeKey) -> Option<HtmlElement> {
        let data = data_of(cx, key)?;
        let tag = if data.facts.display == ExtensionDisplayKind::Inline {
            "span"
        } else {
            "div"
        };
        let mut attr = JsonMap::new();
        facts_json(data, &mut attr);
        let mut element =
            HtmlElement::new(tag).attr(FACTS_ATTRIBUTE, &json::stringify(&Value::Object(attr)));
        element
            .children
            .push(HtmlNode::Text(data.facts.source.clone()));
        Some(element)
    }

    fn inline_format(&self, cx: &Cx, key: NodeKey) -> Option<u32> {
        data_of(cx, key).map(|d| d.format)
    }

    fn set_inline_format(&self, cx: &mut Cx, key: NodeKey, format: u32) {
        if let Some(data) = cx.custom_data_mut::<ExtensionNodeData>(key) {
            data.format = if data.facts.display == ExtensionDisplayKind::Inline {
                format
            } else {
                0
            };
        }
    }
}

thread_local! {
    static CLASS: Rc<RichTextExtensionNodeClass> = Rc::new(RichTextExtensionNodeClass);
}

/// The class, shared.
pub fn rich_text_extension_node_class() -> Rc<dyn NodeClass> {
    CLASS.with(|c| c.clone() as Rc<dyn NodeClass>)
}

/// The registration to list in EditorConfig::nodes.
pub fn rich_text_extension_node_registration() -> NodeRegistration {
    NodeRegistration::Custom(rich_text_extension_node_class())
}

/// $createRichTextExtensionNode(facts, format).
pub fn create_rich_text_extension_node(
    cx: &mut Cx,
    facts: RichTextExtensionNodeFacts,
    format: u32,
) -> NodeKey {
    let format = if facts.display == ExtensionDisplayKind::Inline {
        format
    } else {
        0
    };
    let source = facts.source.clone();
    cx.create_custom_node(
        rich_text_extension_node_class(),
        Box::new(ExtensionNodeData { facts, format }),
        &source,
    )
}

/// $isRichTextExtensionNode.
pub fn is_rich_text_extension_node(cx: &Cx, key: Option<NodeKey>) -> bool {
    key.and_then(|k| cx.get_node_by_key(k))
        .is_some_and(|n| n.custom_data::<ExtensionNodeData>().is_some())
}

/// getFacts.
pub fn extension_facts(cx: &Cx, key: NodeKey) -> Option<RichTextExtensionNodeFacts> {
    data_of(cx, key).map(|d| d.facts.clone())
}

/// getSource: the exact Markdown the node was read from.
pub fn extension_source(cx: &Cx, key: NodeKey) -> String {
    data_of(cx, key)
        .map(|d| d.facts.source.clone())
        .unwrap_or_default()
}

/// getFormat.
pub fn extension_format(cx: &Cx, key: NodeKey) -> u32 {
    data_of(cx, key).map_or(0, |d| d.format)
}

/// hasFormat.
pub fn extension_has_format(cx: &Cx, key: NodeKey, format: TextFormatType) -> bool {
    extension_format(cx, key) & format.bit() != 0
}

/// isInline.
pub fn extension_is_inline(cx: &Cx, key: NodeKey) -> bool {
    data_of(cx, key).is_none_or(|d| d.facts.display == ExtensionDisplayKind::Inline)
}

/// setFormatFlag: puts the node inside, or takes it out of, one format.
pub fn extension_set_format_flag(cx: &mut Cx, key: NodeKey, format: TextFormatType, is_on: bool) {
    let current = extension_format(cx, key);
    let next = if is_on {
        current | format.bit()
    } else {
        current & !format.bit()
    };
    RichTextExtensionNodeClass.set_inline_format(cx, key, next);
}

/// The facts and format carried by an exported element's
/// data-markdown-extension attribute, as importDOM reads them.
pub fn facts_from_attribute(value: &str) -> Option<(RichTextExtensionNodeFacts, u32)> {
    let parsed: Value = serde_json::from_str(value).ok()?;
    let object = parsed.as_object()?;
    let format = object.get("format").and_then(Value::as_f64).unwrap_or(0.0) as u32;
    Some((facts_from(object), format))
}

/// How an editor draws a plugin node: called with the node's facts, the
/// formats it sits inside and its key; returns the surface's own drawing.
pub type RichTextExtensionNodeDecorator =
    Rc<dyn Fn(&RichTextExtensionNodeFacts, u32, NodeKey) -> Rc<dyn Any>>;

#[derive(Default)]
struct Decorators(std::cell::RefCell<HashMap<usize, RichTextExtensionNodeDecorator>>);

thread_local! {
    static DECORATORS: Decorators = Decorators::default();
}

fn editor_id(editor: &Editor) -> usize {
    match editor.data::<EditorIdentity>() {
        Some(id) => Rc::as_ptr(&id) as usize,
        None => {
            let id = Rc::new(EditorIdentity);
            editor.set_data(id.clone());
            Rc::as_ptr(&id) as usize
        }
    }
}

struct EditorIdentity;

/// setRichTextExtensionNodeDecorator: sets how editor draws plugin nodes;
/// the returned function unsets it.
pub fn set_rich_text_extension_node_decorator(
    editor: &Editor,
    decorator: RichTextExtensionNodeDecorator,
) -> Box<dyn FnOnce()> {
    let id = editor_id(editor);
    DECORATORS.with(|d| d.0.borrow_mut().insert(id, decorator.clone()));
    Box::new(move || {
        DECORATORS.with(|d| {
            let mut map = d.0.borrow_mut();
            if map
                .get(&id)
                .is_some_and(|current| Rc::ptr_eq(current, &decorator))
            {
                map.remove(&id);
            }
        });
    })
}

/// decorate: the editor's drawing of the node, or None when the editor has
/// no decorator (the node then shows its source).
pub fn decorate_extension_node(editor: &Editor, cx: &Cx, key: NodeKey) -> Option<Rc<dyn Any>> {
    let data = data_of(cx, key)?;
    let id = editor_id(editor);
    let decorator = DECORATORS.with(|d| d.0.borrow().get(&id).cloned())?;
    Some(decorator(&data.facts, data.format, key))
}

/// $firstSelectedText: the first text node a range selects characters of,
/// as Lexical's formatText reads it; None when it selects no text.
pub fn first_selected_text(cx: &Cx, selection: &RangeSelection) -> Option<NodeKey> {
    let nodes = cx.selection_nodes_of(&Selection::Range(selection.clone()));
    let texts: Vec<NodeKey> = nodes
        .into_iter()
        .filter(|n| cx.node(*n).is_text())
        .collect();
    let backward = cx.is_backward_of(selection);
    let (start, end) = if backward {
        (&selection.focus, &selection.anchor)
    } else {
        (&selection.anchor, &selection.focus)
    };
    let mut first = texts.first().copied();
    let mut start_offset = if start.ty == PointType::Element {
        0
    } else {
        start.offset
    };
    if let Some(f) = first
        && start.ty == PointType::Text
        && start_offset == cx.get_text_content_size(f)
    {
        first = texts.get(1).copied();
        start_offset = 0;
    }
    let last = texts.last().copied();
    let (first, last) = (first?, last?);
    let end_offset = if end.ty == PointType::Text {
        end.offset
    } else {
        cx.get_text_content_size(last)
    };
    if first == last && start_offset == end_offset {
        None
    } else {
        Some(first)
    }
}

/// $selectedExtensionNodesOnly: the inline plugin nodes a selection holds
/// when it holds nothing else; None otherwise.
pub fn selected_extension_nodes_only(cx: &Cx, selection: &Selection) -> Option<Vec<NodeKey>> {
    match selection {
        Selection::Node(node_selection) => {
            let selected: Vec<NodeKey> = node_selection.keys().to_vec();
            (!selected.is_empty()
                && selected.iter().all(|n| {
                    is_rich_text_extension_node(cx, Some(*n)) && extension_is_inline(cx, *n)
                }))
            .then_some(selected)
        }
        Selection::Range(range) => {
            let nodes: Vec<NodeKey> = cx
                .selection_nodes_of(selection)
                .into_iter()
                .filter(|n| {
                    is_rich_text_extension_node(cx, Some(*n)) && extension_is_inline(cx, *n)
                })
                .collect();
            (!nodes.is_empty() && first_selected_text(cx, range).is_none()).then_some(nodes)
        }
        _ => None,
    }
}

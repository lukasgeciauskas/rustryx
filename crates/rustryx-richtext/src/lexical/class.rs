//! Custom node types: the trait a downstream crate implements to add a node
//! type (Lexical's node classes: a type name, JSON import and export, the
//! behaviour hooks ElementNode, TextNode and DecoratorNode let subclasses
//! override, transforms and NodeState configs).
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): lexical/src/LexicalNode.ts,
//! nodes/LexicalElementNode.ts, nodes/LexicalDecoratorNode.ts (the overridable
//! methods).

use std::any::Any;
use std::fmt;
use std::rc::Rc;

use serde_json::{Map, Value};

use super::cx::Cx;
use super::html::HtmlElement;
use super::node::{NodeKey, NodeType};
use super::selection::Selection;
use super::state::AnyStateConfig;

/// A JSON object, in key order.
pub type JsonMap = Map<String, Value>;

/// What an importDOM conversion makes of one DOM element: its nodes (Lexical's
/// DOMConversionOutput.node). The element's children are converted after and
/// appended to the last node when that is an element (a decorator drops them).
pub type DomConversionFn =
    Rc<dyn Fn(&mut Cx, &super::dom::Document, super::dom::DomId) -> Vec<NodeKey>>;

/// A conversion a node class offers for one DOM element (Lexical's
/// DOMConversion): the conversion of the highest priority among the
/// registered classes claims the element.
#[derive(Clone)]
pub struct DomConversion {
    /// 0 to 4. The built-in conversions are 0, but for a link's anchor and
    /// a code block's div (1) and a Google Docs title span (3); a custom
    /// conversion wins over them only with a higher priority.
    pub priority: u8,
    /// Makes the element's node.
    pub conversion: DomConversionFn,
    /// The element's content is the node's rendering, not more document (a
    /// forChild that returns null): its children's nodes are dropped.
    pub drops_children: bool,
}

/// A node transform: runs on a dirty node of its type during the update's
/// transform phase (Lexical's registerNodeTransform and $transform).
pub type Transform = Rc<dyn Fn(&mut Cx, NodeKey)>;

/// The base class a custom node type extends.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum NodeBase {
    /// ElementNode: has children.
    Element,
    /// TextNode: holds text, format, style, mode and detail.
    Text,
    /// DecoratorNode: an atomic node the view layer draws.
    Decorator,
}

/// Where an extraction is headed (Lexical's 'clone' | 'html').
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum ExtractDestination {
    /// Copying to the clipboard as Lexical JSON.
    Clone,
    /// Exporting HTML.
    Html,
}

/// A node type's NodeState config, as a node class lists it (stateConfigs).
#[derive(Clone)]
pub struct RegisteredState {
    /// The config.
    pub config: Rc<dyn AnyStateConfig>,
    /// A flat state serializes at the top level of the node's JSON instead of
    /// under "$".
    pub flat: bool,
}

/// The data a custom node carries beside its base fields. Any `Clone + Debug`
/// type implements it.
pub trait CustomData: Any + fmt::Debug {
    /// A boxed copy (nodes are copied on write).
    fn clone_box(&self) -> Box<dyn CustomData>;
    /// The data as Any, to downcast.
    fn as_any(&self) -> &dyn Any;
    /// The data as mutable Any, to downcast.
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

impl<T: Any + Clone + fmt::Debug> CustomData for T {
    fn clone_box(&self) -> Box<dyn CustomData> {
        Box::new(self.clone())
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// A custom node type. Implement it, register it with
/// [super::EditorConfig::nodes] as [NodeRegistration::Custom], and create
/// nodes with [Cx::create_custom_node]. Every hook has Lexical's base-class
/// default; override the ones the type changes.
pub trait NodeClass: 'static {
    /// The JSON type name (getType).
    fn node_type(&self) -> &str;

    /// The base class.
    fn base(&self) -> NodeBase;

    /// importJSON: the node's own data from its serialized form. The engine
    /// then applies the base class's fields (for element and text bases),
    /// the NodeState under "$" and flat states, as updateFromJSON does.
    fn import_json(&self, json: &JsonMap) -> Box<dyn CustomData>;

    /// exportJSON: adds the type's own fields to json, which already holds
    /// the base class's export (type, version, the base fields and "$").
    /// Element children are filled in afterwards.
    fn export_json(&self, _cx: &Cx, _key: NodeKey, _json: &mut JsonMap) {}

    /// The type's static transform ($transform in Lexical's node config).
    fn transform(&self) -> Option<Transform> {
        None
    }

    /// The NodeState configs the type declares (stateConfigs).
    fn state_configs(&self) -> Vec<RegisteredState> {
        Vec::new()
    }

    /// isInline. Defaults: element false, text true, decorator true.
    fn is_inline(&self, _cx: &Cx, _key: NodeKey) -> bool {
        self.base() != NodeBase::Element
    }

    /// getTextContent. None keeps the base behaviour (the children's text
    /// for elements, the text for text nodes, "" for decorators).
    fn text_content(&self, _cx: &Cx, _key: NodeKey) -> Option<String> {
        None
    }

    /// canBeEmpty (elements).
    fn can_be_empty(&self, _cx: &Cx, _key: NodeKey) -> bool {
        true
    }

    /// canInsertTextBefore.
    fn can_insert_text_before(&self, _cx: &Cx, _key: NodeKey) -> bool {
        true
    }

    /// canInsertTextAfter.
    fn can_insert_text_after(&self, _cx: &Cx, _key: NodeKey) -> bool {
        true
    }

    /// isShadowRoot (elements).
    fn is_shadow_root(&self, _cx: &Cx, _key: NodeKey) -> bool {
        false
    }

    /// canIndent (elements).
    fn can_indent(&self, _cx: &Cx, _key: NodeKey) -> bool {
        true
    }

    /// canMergeWith (elements).
    fn can_merge_with(&self, _cx: &Cx, _key: NodeKey, _other: NodeKey) -> bool {
        false
    }

    /// canMergeWhenEmpty (elements).
    fn can_merge_when_empty(&self, _cx: &Cx, _key: NodeKey) -> bool {
        false
    }

    /// canReplaceWith (elements).
    fn can_replace_with(&self, _cx: &Cx, _key: NodeKey, _replacement: NodeKey) -> bool {
        true
    }

    /// canInsertAfter (elements).
    fn can_insert_after(&self, _cx: &Cx, _key: NodeKey, _node: NodeKey) -> bool {
        true
    }

    /// isParentRequired.
    fn is_parent_required(&self, _cx: &Cx, _key: NodeKey) -> bool {
        false
    }

    /// createParentElementNode: the parent a node that requires one gets
    /// (a paragraph by default).
    fn create_parent_element_node(&self, cx: &mut Cx, _key: NodeKey) -> NodeKey {
        cx.create_paragraph_node()
    }

    /// extractWithChild (elements).
    fn extract_with_child(
        &self,
        _cx: &Cx,
        _key: NodeKey,
        _child: NodeKey,
        _selection: Option<&Selection>,
        _destination: ExtractDestination,
    ) -> bool {
        false
    }

    /// excludeFromCopy (elements).
    fn exclude_from_copy(
        &self,
        _cx: &Cx,
        _key: NodeKey,
        _destination: Option<ExtractDestination>,
    ) -> bool {
        false
    }

    /// isIsolated (decorators).
    fn is_isolated(&self, _cx: &Cx, _key: NodeKey) -> bool {
        false
    }

    /// isKeyboardSelectable (decorators).
    fn is_keyboard_selectable(&self, _cx: &Cx, _key: NodeKey) -> bool {
        true
    }

    /// canHaveFormat (text).
    fn can_have_format(&self, _cx: &Cx, _key: NodeKey) -> bool {
        true
    }

    /// insertNewAfter (elements): the block Enter creates after this one.
    fn insert_new_after(
        &self,
        _cx: &mut Cx,
        _key: NodeKey,
        _selection: &super::selection::RangeSelection,
        _restore_selection: bool,
    ) -> Option<NodeKey> {
        None
    }

    /// collapseAtStart (elements): Backspace at the start; true when handled.
    fn collapse_at_start(&self, _cx: &mut Cx, _key: NodeKey) -> bool {
        false
    }

    /// exportDOM for $generateHtmlFromNodes: the element to write, or None
    /// for the default (a span for inline nodes, a div for blocks).
    fn export_html(&self, _cx: &Cx, _key: NodeKey) -> Option<HtmlElement> {
        None
    }

    /// The inline format of a decorator that is InlineFormattable (as
    /// upstream's RichTextExtensionNode); None when it has none.
    fn inline_format(&self, _cx: &Cx, _key: NodeKey) -> Option<u32> {
        None
    }

    /// Sets the inline format of an InlineFormattable decorator.
    fn set_inline_format(&self, _cx: &mut Cx, _key: NodeKey, _format: u32) {}

    /// static importDOM(): the conversion this class offers for a DOM element
    /// (the DOMConversionMap entry for its tag, already applied to the
    /// element), or None.
    fn import_dom(
        &self,
        _doc: &super::dom::Document,
        _node: super::dom::DomId,
    ) -> Option<DomConversion> {
        None
    }

    /// DecoratorNode.decorate(editor, config): what a view draws for a
    /// decorator of this class. A view downcasts it to its own element type
    /// (RichTextEditor and RichTextView take a [crate::surface::BoxRenderFn]);
    /// None draws the node's text content.
    fn decorate(&self, _editor: &super::Editor, _cx: &Cx, _key: NodeKey) -> Option<Rc<dyn Any>> {
        None
    }
}

/// One entry of [super::EditorConfig::nodes].
#[derive(Clone)]
pub enum NodeRegistration {
    /// A built-in type (root, text, line break, tab and paragraph are always
    /// registered).
    Builtin(NodeType),
    /// A custom type.
    Custom(Rc<dyn NodeClass>),
}

impl fmt::Debug for NodeRegistration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NodeRegistration::Builtin(t) => write!(f, "Builtin({t:?})"),
            NodeRegistration::Custom(c) => write!(f, "Custom({})", c.node_type()),
        }
    }
}

/// The node set upstream's editor registers (editorNodes.ts' DEFAULT_NODES,
/// without its RichTextExtensionNode, which the markdown layer adds as a
/// custom type).
pub fn default_nodes() -> Vec<NodeRegistration> {
    [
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
    ]
    .into_iter()
    .map(NodeRegistration::Builtin)
    .collect()
}

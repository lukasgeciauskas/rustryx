//! The context of a read or an update: the active editor state, the editor
//! and the update's bookkeeping (dirty nodes, tags, deferred callbacks). Every
//! Lexical $function is a method here.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): lexical/src/LexicalUtils.ts
//! (node keys, dirty marking, $getRoot, $getNodeByKey, $setSelection,
//! update tags), lexical/src/LexicalUpdates.ts (the active state).

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;

use super::class::{CustomData, NodeBase, NodeClass};
use super::editor::Editor;
use super::editor_state::EditorState;
use super::node::*;
use super::selection::Selection;
use super::state::NodeState;

thread_local! {
    static KEY_COUNTER: Cell<u32> = const { Cell::new(1) };
}

/// generateRandomKey: the next key (one counter for every editor, as in
/// Lexical, so states can move between editors).
pub(crate) fn generate_key() -> NodeKey {
    KEY_COUNTER.with(|c| {
        let k = c.get();
        c.set(k + 1);
        NodeKey(k)
    })
}

pub(crate) fn new_root_node() -> Node {
    Node::new(
        NodeKey::ROOT,
        NodeType::Root,
        NodeData::Element(ElementFields::default()),
        NodeExt::None,
    )
}

/// How much changed in an update (Lexical's dirty type).
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum DirtyType {
    /// Nothing.
    #[default]
    NoDirtyNodes,
    /// Some nodes.
    HasDirtyNodes,
    /// Everything (setEditorState).
    FullReconcile,
}

/// An insertion-ordered set of keys (JavaScript's Set).
#[derive(Clone, Default, Debug)]
pub struct KeySet {
    order: Vec<NodeKey>,
    members: HashSet<NodeKey>,
}

impl KeySet {
    /// add.
    pub fn insert(&mut self, key: NodeKey) -> bool {
        if self.members.insert(key) {
            self.order.push(key);
            true
        } else {
            false
        }
    }
    /// has.
    pub fn contains(&self, key: NodeKey) -> bool {
        self.members.contains(&key)
    }
    /// delete.
    pub fn remove(&mut self, key: NodeKey) -> bool {
        if self.members.remove(&key) {
            self.order.retain(|k| *k != key);
            true
        } else {
            false
        }
    }
    /// size.
    pub fn len(&self) -> usize {
        self.order.len()
    }
    /// Whether empty.
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }
    /// The keys in insertion order.
    pub fn iter(&self) -> impl Iterator<Item = NodeKey> + '_ {
        self.order.iter().copied()
    }
    /// A copy of the keys in insertion order.
    pub fn to_vec(&self) -> Vec<NodeKey> {
        self.order.clone()
    }
}

/// An insertion-ordered map from key to whether the element was marked dirty
/// on purpose (Lexical's dirtyElements).
#[derive(Clone, Default, Debug)]
pub struct DirtyElements {
    order: Vec<(NodeKey, bool)>,
    index: std::collections::HashMap<NodeKey, usize>,
}

impl DirtyElements {
    /// set.
    pub fn set(&mut self, key: NodeKey, intentional: bool) {
        if let Some(&i) = self.index.get(&key) {
            self.order[i].1 = intentional;
        } else {
            self.index.insert(key, self.order.len());
            self.order.push((key, intentional));
        }
    }
    /// has.
    pub fn contains(&self, key: NodeKey) -> bool {
        self.index.contains_key(&key)
    }
    /// get.
    pub fn get(&self, key: NodeKey) -> Option<bool> {
        self.index.get(&key).map(|&i| self.order[i].1)
    }
    /// delete.
    pub fn remove(&mut self, key: NodeKey) -> bool {
        if let Some(i) = self.index.remove(&key) {
            self.order.remove(i);
            for (k, _) in &self.order[i..] {
                if let Some(j) = self.index.get_mut(k) {
                    *j -= 1;
                }
            }
            true
        } else {
            false
        }
    }
    /// size.
    pub fn len(&self) -> usize {
        self.order.len()
    }
    /// Whether empty.
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }
    /// The entries in insertion order.
    pub fn iter(&self) -> impl Iterator<Item = (NodeKey, bool)> + '_ {
        self.order.iter().copied()
    }
    /// A copy of the entries.
    pub fn to_vec(&self) -> Vec<(NodeKey, bool)> {
        self.order.clone()
    }
}

/// The bookkeeping of an update in progress.
#[derive(Default)]
pub(crate) struct Work {
    pub(crate) dirty_type: DirtyType,
    pub(crate) dirty_leaves: KeySet,
    pub(crate) dirty_elements: DirtyElements,
    pub(crate) normalized_nodes: KeySet,
    pub(crate) tags: Vec<String>,
    pub(crate) deferred: Vec<Box<dyn FnOnce()>>,
    pub(crate) infinite_transform_count: u32,
}

impl Work {
    pub(crate) fn add_tag(&mut self, tag: &str) {
        if !self.tags.iter().any(|t| t == tag) {
            self.tags.push(tag.to_string());
        }
    }
}

/// The context every read and update runs in. Inside editor.update(|cx| ..)
/// it is writable; inside editor.read(|cx| ..) and editorState.read(..) it is
/// read-only and write methods panic ("Cannot use method in read-only
/// mode"), as Lexical's errorOnReadOnly does.
pub struct Cx {
    pub(crate) editor: Editor,
    pub(crate) state: EditorState,
    pub(crate) read_only: bool,
    pub(crate) w: Work,
    /// The range selection replace() took out of the active slot (Lexical
    /// code that still holds it reads its points).
    pub(crate) detached_selection: Option<super::selection::RangeSelection>,
}

impl Cx {
    pub(crate) fn new_read(editor: Editor, state: EditorState) -> Self {
        Self {
            editor,
            state,
            read_only: true,
            w: Work::default(),
            detached_selection: None,
        }
    }

    /// The editor ($getEditor).
    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    /// The active editor state.
    pub fn editor_state(&self) -> &EditorState {
        &self.state
    }

    /// Whether this is a read (isCurrentlyReadOnlyMode).
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    pub(crate) fn error_on_read_only(&self) {
        if self.read_only {
            panic!("Cannot use method in read-only mode.");
        }
    }

    /// $getRoot: the root's key.
    pub fn get_root(&self) -> NodeKey {
        NodeKey::ROOT
    }

    /// $getNodeByKey.
    pub fn get_node_by_key(&self, key: NodeKey) -> Option<&Node> {
        self.state.nodes.get(key)
    }

    /// The identity of the stored version of a node (a JavaScript node
    /// object's, as a WeakMap key): it changes whenever the node is cloned for
    /// writing, and a version a state still holds is never mistaken for
    /// another.
    pub fn node_version(&self, key: NodeKey) -> Option<NodeVersion> {
        self.state
            .nodes
            .get_rc(key)
            .map(|rc| NodeVersion(std::rc::Rc::downgrade(rc)))
    }

    /// The node with this key (getLatest); panics when it does not exist.
    pub fn node(&self, key: NodeKey) -> &Node {
        match self.state.nodes.get(key) {
            Some(n) => n,
            None => panic!(
                "Lexical node {key} does not exist in active editor state. Avoid using the same node references between nested closures from editorState.read/editor.update."
            ),
        }
    }

    /// Whether a node with this key exists in the active state.
    pub fn has_node(&self, key: NodeKey) -> bool {
        self.state.nodes.contains(key)
    }

    /// getWritable: the node, copied into this update and marked dirty.
    pub fn get_writable(&mut self, key: NodeKey) -> &mut Node {
        self.error_on_read_only();
        self.mark_node_as_dirty(key);
        match self.state.nodes.get_mut(key) {
            Some(n) => n,
            None => panic!("Lexical node {key} does not exist in active editor state."),
        }
    }

    /// markDirty.
    pub fn mark_dirty(&mut self, key: NodeKey) {
        self.get_writable(key);
    }

    pub(crate) fn mark_node_as_dirty(&mut self, key: NodeKey) {
        self.error_on_infinite_transforms();
        let (parent, is_element) = {
            let n = self.node(key);
            (n.parent, n.is_element())
        };
        if let Some(parent) = parent {
            self.mark_parent_elements_as_dirty(parent);
        }
        if self.w.dirty_type == DirtyType::NoDirtyNodes {
            self.w.dirty_type = DirtyType::HasDirtyNodes;
        }
        if is_element {
            self.w.dirty_elements.set(key, true);
        } else {
            self.w.dirty_leaves.insert(key);
        }
    }

    fn mark_parent_elements_as_dirty(&mut self, parent: NodeKey) {
        let mut next = Some(parent);
        while let Some(k) = next {
            if self.w.dirty_elements.contains(k) {
                return;
            }
            let Some(node) = self.state.nodes.get(k) else {
                break;
            };
            let p = node.parent;
            self.w.dirty_elements.set(k, false);
            next = p;
        }
    }

    /// internalMarkSiblingsAsDirty.
    pub(crate) fn mark_siblings_as_dirty(&mut self, key: NodeKey) {
        let (prev, next) = (self.node(key).prev, self.node(key).next);
        if let Some(p) = prev {
            self.mark_node_as_dirty(p);
        }
        if let Some(n) = next {
            self.mark_node_as_dirty(n);
        }
    }

    pub(crate) fn error_on_infinite_transforms(&self) {
        if self.w.infinite_transform_count > 99 {
            panic!(
                "One or more transforms are endlessly triggering additional transforms. May have encountered infinite recursion caused by transforms that have their preconditions too lose and/or conflict with each other."
            );
        }
    }

    /// $setNodeKey for a new node: a fresh key, the node in the map, dirty.
    pub(crate) fn insert_new_node(
        &mut self,
        ty: NodeType,
        data: NodeData,
        ext: NodeExt,
    ) -> NodeKey {
        self.error_on_read_only();
        self.error_on_infinite_transforms();
        let key = generate_key();
        let is_element = matches!(data, NodeData::Element(_));
        self.state
            .nodes
            .insert(key, Rc::new(Node::new(key, ty, data, ext)));
        if is_element {
            self.w.dirty_elements.set(key, true);
        } else {
            self.w.dirty_leaves.insert(key);
        }
        if self.w.dirty_type == DirtyType::NoDirtyNodes {
            self.w.dirty_type = DirtyType::HasDirtyNodes;
        }
        key
    }

    pub(crate) fn element_node(&mut self, ty: NodeType, ext: NodeExt) -> NodeKey {
        self.insert_new_node(ty, NodeData::Element(ElementFields::default()), ext)
    }

    fn text_fields(text: &str) -> TextFields {
        TextFields {
            text: text.to_string(),
            ..TextFields::default()
        }
    }

    /// $createParagraphNode.
    pub fn create_paragraph_node(&mut self) -> NodeKey {
        self.element_node(NodeType::Paragraph, NodeExt::None)
    }

    /// $createTextNode.
    pub fn create_text_node(&mut self, text: &str) -> NodeKey {
        self.insert_new_node(
            NodeType::Text,
            NodeData::Text(Self::text_fields(text)),
            NodeExt::None,
        )
    }

    /// $createLineBreakNode.
    pub fn create_line_break_node(&mut self) -> NodeKey {
        self.insert_new_node(NodeType::LineBreak, NodeData::LineBreak, NodeExt::None)
    }

    /// $createTabNode.
    pub fn create_tab_node(&mut self) -> NodeKey {
        let mut t = Self::text_fields("\t");
        t.detail = IS_UNMERGEABLE;
        self.insert_new_node(NodeType::Tab, NodeData::Text(t), NodeExt::None)
    }

    /// $createHeadingNode.
    pub fn create_heading_node(&mut self, tag: HeadingTag) -> NodeKey {
        self.element_node(NodeType::Heading, NodeExt::Heading(tag))
    }

    /// $createQuoteNode.
    pub fn create_quote_node(&mut self) -> NodeKey {
        self.element_node(NodeType::Quote, NodeExt::None)
    }

    /// $createListNode(listType, start).
    pub fn create_list_node(&mut self, list_type: ListType, start: f64) -> NodeKey {
        self.element_node(
            NodeType::List,
            NodeExt::List(ListFields { list_type, start }),
        )
    }

    /// $createListItemNode(checked).
    pub fn create_list_item_node(&mut self, checked: Option<bool>) -> NodeKey {
        self.element_node(
            NodeType::ListItem,
            NodeExt::ListItem(ListItemFields {
                value: 1.0,
                checked,
            }),
        )
    }

    /// $createLinkNode(url, attributes).
    pub fn create_link_node(&mut self, url: &str, attrs: LinkAttributes) -> NodeKey {
        self.element_node(
            NodeType::Link,
            NodeExt::Link(LinkFields {
                url: url.to_string(),
                target: attrs.target,
                rel: attrs.rel,
                title: attrs.title,
                is_unlinked: false,
            }),
        )
    }

    /// $createAutoLinkNode(url, attributes).
    pub fn create_auto_link_node(
        &mut self,
        url: &str,
        attrs: LinkAttributes,
        is_unlinked: bool,
    ) -> NodeKey {
        self.element_node(
            NodeType::AutoLink,
            NodeExt::Link(LinkFields {
                url: url.to_string(),
                target: attrs.target,
                rel: attrs.rel,
                title: attrs.title,
                is_unlinked,
            }),
        )
    }

    /// $createCodeNode(language, theme): empty strings count as none.
    pub fn create_code_node(&mut self, language: Option<&str>) -> NodeKey {
        let language = language.filter(|l| !l.is_empty()).map(str::to_string);
        self.element_node(
            NodeType::Code,
            NodeExt::Code(CodeFields {
                language,
                theme: None,
                is_syntax_highlight_supported: false,
            }),
        )
    }

    /// $createCodeHighlightNode(text, highlightType).
    pub fn create_code_highlight_node(
        &mut self,
        text: &str,
        highlight_type: Option<&str>,
    ) -> NodeKey {
        self.insert_new_node(
            NodeType::CodeHighlight,
            NodeData::Text(Self::text_fields(text)),
            NodeExt::CodeHighlight(highlight_type.map(str::to_string)),
        )
    }

    /// $createTableNode.
    pub fn create_table_node(&mut self) -> NodeKey {
        self.element_node(NodeType::Table, NodeExt::Table(TableFields::default()))
    }

    /// $createTableRowNode(height).
    pub fn create_table_row_node(&mut self, height: Option<f64>) -> NodeKey {
        self.element_node(NodeType::TableRow, NodeExt::TableRow(height))
    }

    /// $createTableCellNode(headerState, colSpan, width).
    pub fn create_table_cell_node(
        &mut self,
        header_state: u32,
        col_span: u32,
        width: Option<f64>,
    ) -> NodeKey {
        self.element_node(
            NodeType::TableCell,
            NodeExt::TableCell(TableCellFields {
                col_span,
                row_span: 1,
                header_state,
                width,
                background_color: None,
                vertical_align: None,
            }),
        )
    }

    /// $createHorizontalRuleNode.
    pub fn create_horizontal_rule_node(&mut self) -> NodeKey {
        self.insert_new_node(NodeType::HorizontalRule, NodeData::Decorator, NodeExt::None)
    }

    /// A node of a registered custom type: its class, its data, and (for
    /// text-based classes) its text.
    pub fn create_custom_node(
        &mut self,
        class: Rc<dyn NodeClass>,
        data: Box<dyn CustomData>,
        text: &str,
    ) -> NodeKey {
        let base = match class.base() {
            NodeBase::Element => NodeData::Element(ElementFields::default()),
            NodeBase::Text => NodeData::Text(Self::text_fields(text)),
            NodeBase::Decorator => NodeData::Decorator,
        };
        self.insert_new_node(
            NodeType::Custom,
            base,
            NodeExt::Custom(super::node::CustomExt { class, data }),
        )
    }

    /// A node of a registered custom type, by type name.
    pub fn create_custom_node_of_type(
        &mut self,
        type_name: &str,
        data: Box<dyn CustomData>,
        text: &str,
    ) -> NodeKey {
        let class = self.editor.custom_class(type_name).unwrap_or_else(|| {
            panic!("Create node: type {type_name} is not registered on the editor")
        });
        self.create_custom_node(class, data, text)
    }

    /// The custom data of a custom node, writable.
    pub fn custom_data_mut<T: 'static>(&mut self, key: NodeKey) -> Option<&mut T> {
        self.get_writable(key).custom_data_mut::<T>()
    }

    // -----------------------------------------------------------------------
    // Selection access
    // -----------------------------------------------------------------------

    /// $getSelection.
    pub fn get_selection(&self) -> Option<&Selection> {
        self.state.selection.as_ref()
    }

    /// The active selection, writable. Changing points through it does not
    /// mark the selection dirty; prefer the cx point setters.
    pub fn get_selection_mut(&mut self) -> Option<&mut Selection> {
        self.state.selection.as_mut()
    }

    /// $setSelection: makes selection the active one and marks it dirty.
    pub fn set_selection(&mut self, selection: Option<Selection>) {
        self.error_on_read_only();
        let mut selection = selection;
        if let Some(s) = selection.as_mut() {
            s.set_dirty(true);
        }
        self.state.selection = selection;
    }

    /// $getPreviousSelection: the committed state's selection.
    pub fn get_previous_selection(&self) -> Option<Selection> {
        self.editor.get_editor_state().selection.clone()
    }

    // -----------------------------------------------------------------------
    // Tags, deferred work, composition
    // -----------------------------------------------------------------------

    /// $addUpdateTag.
    pub fn add_update_tag(&mut self, tag: &str) {
        self.error_on_read_only();
        self.w.add_tag(tag);
    }

    /// $hasUpdateTag.
    pub fn has_update_tag(&self, tag: &str) -> bool {
        self.w.tags.iter().any(|t| t == tag)
    }

    /// The update's tags so far.
    pub fn update_tags(&self) -> &[String] {
        &self.w.tags
    }

    /// $onUpdate: runs f after the update commits.
    pub fn on_update(&mut self, f: impl FnOnce() + 'static) {
        self.error_on_read_only();
        self.w.deferred.push(Box::new(f));
    }

    /// $getCompositionKey.
    pub fn get_composition_key(&self) -> Option<NodeKey> {
        self.editor.inner.composition_key.get()
    }

    /// $setCompositionKey.
    pub fn set_composition_key(&mut self, key: Option<NodeKey>) {
        self.error_on_read_only();
        let previous = self.editor.inner.composition_key.get();
        if key != previous {
            self.editor.inner.composition_key.set(key);
            if let Some(p) = previous
                && self.has_node(p)
            {
                self.get_writable(p);
            }
            if let Some(k) = key
                && self.has_node(k)
            {
                self.get_writable(k);
            }
        }
    }

    /// Whether the node is the composing one (TextNode.isComposing).
    pub fn is_composing(&self, key: NodeKey) -> bool {
        self.get_composition_key() == Some(key)
    }

    /// The node's NodeState, if any.
    pub fn node_state(&self, key: NodeKey) -> Option<&NodeState> {
        self.node(key).state.as_ref()
    }

    /// Every node of the state (in key order), attached or not.
    pub fn all_nodes(&self) -> impl Iterator<Item = &Node> + '_ {
        self.state.nodes.iter()
    }
}

/// The optional attributes of a link (LinkAttributes).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinkAttributes {
    /// rel.
    pub rel: Option<String>,
    /// target.
    pub target: Option<String>,
    /// title.
    pub title: Option<String>,
}

/// The text content of a state's root (getEditorStateTextContent).
pub fn state_text_content(state: &EditorState) -> String {
    let editor = super::editor::null_editor();
    let cx = Cx::new_read(editor, state.clone());
    cx.get_text_content(NodeKey::ROOT)
}

/// A stored node version's identity ([Cx::node_version]): equal for the same
/// version, unequal once the node was cloned for writing. It keeps no node
/// alive, and compares by the version's allocation, which it holds on to, so
/// two versions never share one.
#[derive(Clone, Debug)]
pub struct NodeVersion(std::rc::Weak<super::node::Node>);

impl NodeVersion {
    /// Whether a state still holds this version.
    pub fn is_alive(&self) -> bool {
        self.0.strong_count() > 0
    }
}

impl PartialEq for NodeVersion {
    fn eq(&self, other: &Self) -> bool {
        std::rc::Weak::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for NodeVersion {}

impl std::hash::Hash for NodeVersion {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        (self.0.as_ptr() as usize).hash(state);
    }
}

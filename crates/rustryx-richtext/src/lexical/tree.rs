//! Tree operations: LexicalNode, ElementNode and TextNode methods, as
//! methods on the context that take node keys.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): lexical/src/LexicalNode.ts,
//! nodes/LexicalElementNode.ts, nodes/LexicalTextNode.ts, nodes/LexicalTabNode.ts,
//! nodes/LexicalRootNode.ts, lexical/src/LexicalUtils.ts ($removeFromParent,
//! $hasAncestor, $copyNode, $splitNode, $isRootOrShadowRoot and friends),
//! lexical/src/caret/LexicalCaret.ts ($getCommonAncestor).

use std::collections::HashSet;

use super::cx::Cx;
use super::node::*;
use super::selection::{Point, PointRef, PointType, Selection};

/// How two nodes relate ($getCommonAncestor's result).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum CommonAncestor {
    /// The same node.
    Same(NodeKey),
    /// a is an ancestor of b.
    Ancestor(NodeKey),
    /// b is an ancestor of a.
    Descendant(NodeKey),
    /// Siblings under a common ancestor: the ancestor and the children on the
    /// paths to a and b.
    Branch {
        /// The common ancestor.
        common: NodeKey,
        /// The child on a's path.
        a: NodeKey,
        /// The child on b's path.
        b: NodeKey,
    },
}

impl Cx {
    // -----------------------------------------------------------------------
    // LexicalNode: reading the tree
    // -----------------------------------------------------------------------

    /// getParent.
    pub fn get_parent(&self, key: NodeKey) -> Option<NodeKey> {
        self.node(key).parent
    }

    /// getParentOrThrow.
    pub fn get_parent_or_throw(&self, key: NodeKey) -> NodeKey {
        match self.node(key).parent {
            Some(p) => p,
            None => panic!("Expected node {key} to have a parent."),
        }
    }

    /// getPreviousSibling.
    pub fn get_previous_sibling(&self, key: NodeKey) -> Option<NodeKey> {
        self.node(key).prev
    }

    /// getNextSibling.
    pub fn get_next_sibling(&self, key: NodeKey) -> Option<NodeKey> {
        self.node(key).next
    }

    /// getPreviousSiblings: earlier siblings, first to last.
    pub fn get_previous_siblings(&self, key: NodeKey) -> Vec<NodeKey> {
        let Some(parent) = self.node(key).parent else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut node = self.get_first_child(parent);
        while let Some(n) = node {
            if n == key {
                break;
            }
            out.push(n);
            node = self.node(n).next;
        }
        out
    }

    /// getNextSiblings.
    pub fn get_next_siblings(&self, key: NodeKey) -> Vec<NodeKey> {
        let mut out = Vec::new();
        let mut node = self.node(key).next;
        while let Some(n) = node {
            out.push(n);
            node = self.node(n).next;
        }
        out
    }

    /// isAttached: whether the node hangs from the root.
    pub fn is_attached(&self, key: NodeKey) -> bool {
        let mut k = Some(key);
        while let Some(cur) = k {
            if cur.is_root() {
                return true;
            }
            match self.state.nodes.get(cur) {
                Some(n) => k = n.parent,
                None => break,
            }
        }
        false
    }

    /// getIndexWithinParent (None for Lexical's -1).
    pub fn get_index_within_parent(&self, key: NodeKey) -> Option<usize> {
        let parent = self.node(key).parent?;
        let mut node = self.get_first_child(parent);
        let mut index = 0;
        while let Some(n) = node {
            if n == key {
                return Some(index);
            }
            index += 1;
            node = self.node(n).next;
        }
        None
    }

    /// getTopLevelElement: the ancestor (or self) whose parent is the root or
    /// a shadow root.
    pub fn get_top_level_element(&self, key: NodeKey) -> Option<NodeKey> {
        let mut node = Some(key);
        while let Some(n) = node {
            let parent = self.node(n).parent;
            if self.is_root_or_shadow_root(parent) {
                if !(self.node(n).is_element() || (n == key && self.node(n).is_decorator())) {
                    panic!("Children of root nodes must be elements or decorators");
                }
                return Some(n);
            }
            node = parent;
        }
        None
    }

    /// getTopLevelElementOrThrow.
    pub fn get_top_level_element_or_throw(&self, key: NodeKey) -> NodeKey {
        if key.is_root() {
            panic!("getTopLevelElementOrThrow: root nodes are not top level elements");
        }
        match self.get_top_level_element(key) {
            Some(k) => k,
            None => panic!("Expected node {key} to have a top parent element."),
        }
    }

    /// getParents: parent, grandparent, ..., root.
    pub fn get_parents(&self, key: NodeKey) -> Vec<NodeKey> {
        let mut out = Vec::new();
        let mut node = self.node(key).parent;
        while let Some(n) = node {
            out.push(n);
            node = self.node(n).parent;
        }
        out
    }

    /// $hasAncestor(child, target).
    pub fn has_ancestor(&self, child: NodeKey, target: NodeKey) -> bool {
        let mut parent = self.node(child).parent;
        while let Some(p) = parent {
            if p == target {
                return true;
            }
            parent = self.node(p).parent;
        }
        false
    }

    /// isParentOf(target): whether key is an ancestor of target.
    pub fn is_parent_of(&self, key: NodeKey, target: NodeKey) -> bool {
        self.has_ancestor(target, key)
    }

    fn initial_element_tuple(&self, node: NodeKey) -> (Option<NodeKey>, Option<NodeKey>) {
        if self.node(node).is_element() {
            (Some(node), None)
        } else {
            (self.node(node).parent, Some(node))
        }
    }

    /// $getCommonAncestor(a, b).
    pub fn get_common_ancestor(&self, a: NodeKey, b: NodeKey) -> Option<CommonAncestor> {
        if a == b {
            return Some(CommonAncestor::Same(a));
        }
        let mut a_map: std::collections::HashMap<NodeKey, Option<NodeKey>> =
            std::collections::HashMap::new();
        let (mut parent, mut child) = self.initial_element_tuple(a);
        while let Some(p) = parent {
            a_map.insert(p, child);
            child = Some(p);
            parent = self.node(p).parent;
        }
        let (mut parent, mut child) = self.initial_element_tuple(b);
        while let Some(p) = parent {
            match a_map.get(&p) {
                None => {}
                Some(None) => return Some(CommonAncestor::Ancestor(p)),
                Some(Some(a_child)) => {
                    return Some(match child {
                        None => CommonAncestor::Descendant(p),
                        Some(c) => CommonAncestor::Branch {
                            common: p,
                            a: *a_child,
                            b: c,
                        },
                    });
                }
            }
            child = Some(p);
            parent = self.node(p).parent;
        }
        None
    }

    /// $getCommonAncestorResultBranchOrder: -1 when a's branch comes first.
    pub fn common_ancestor_branch_order(&self, a: NodeKey, b: NodeKey) -> i32 {
        let mut na = Some(a);
        let mut nb = Some(b);
        while let (Some(x), Some(y)) = (na, nb) {
            if x == b {
                return -1;
            } else if y == a {
                return 1;
            }
            na = self.node(x).next;
            nb = self.node(y).next;
        }
        if na.is_none() { 1 } else { -1 }
    }

    /// isBefore(target).
    pub fn is_before(&self, key: NodeKey, target: NodeKey) -> bool {
        match self.get_common_ancestor(key, target) {
            None => false,
            Some(CommonAncestor::Descendant(_)) => true,
            Some(CommonAncestor::Branch { a, b, .. }) => {
                self.common_ancestor_branch_order(a, b) == -1
            }
            Some(_) => false,
        }
    }

    /// getNodesBetween(target): the nodes from key to target in document
    /// order (parents included as the walk passes them).
    pub fn get_nodes_between(&self, key: NodeKey, target: NodeKey) -> Vec<NodeKey> {
        let is_before = self.is_before(key, target);
        let mut nodes = Vec::new();
        let mut visited = HashSet::new();
        let mut node = Some(key);
        while let Some(n) = node {
            if visited.insert(n) {
                nodes.push(n);
            }
            if n == target {
                break;
            }
            let child = if self.node(n).is_element() {
                if is_before {
                    self.get_first_child(n)
                } else {
                    self.get_last_child(n)
                }
            } else {
                None
            };
            if child.is_some() {
                node = child;
                continue;
            }
            let next = if is_before {
                self.node(n).next
            } else {
                self.node(n).prev
            };
            if next.is_some() {
                node = next;
                continue;
            }
            let parent = self.get_parent_or_throw(n);
            if !visited.contains(&parent) {
                nodes.push(parent);
            }
            if parent == target {
                break;
            }
            let mut parent_sibling;
            let mut ancestor = Some(parent);
            loop {
                let Some(a) = ancestor else {
                    panic!("getNodesBetween: ancestor is null");
                };
                parent_sibling = if is_before {
                    self.node(a).next
                } else {
                    self.node(a).prev
                };
                ancestor = self.node(a).parent;
                match ancestor {
                    Some(anc) => {
                        if parent_sibling.is_none() && !visited.contains(&anc) {
                            nodes.push(anc);
                        }
                    }
                    None => break,
                }
                if parent_sibling.is_some() {
                    break;
                }
            }
            node = parent_sibling;
        }
        if !is_before {
            nodes.reverse();
        }
        nodes
    }

    /// isDirty: whether the node was marked dirty in this update.
    pub fn is_dirty(&self, key: NodeKey) -> bool {
        if self.node(key).is_element() {
            self.w.dirty_elements.contains(key)
        } else {
            self.w.dirty_leaves.contains(key)
        }
    }

    /// isSelected(selection): whether the node is among the selection's
    /// nodes, with Lexical's exceptions for element-point ranges.
    pub fn is_selected(&self, key: NodeKey, selection: Option<&Selection>) -> bool {
        let Some(sel) = selection.or(self.state.selection.as_ref()) else {
            return false;
        };
        let is_selected = self.selection_nodes_of(sel).contains(&key);
        if self.node(key).is_text() {
            return is_selected;
        }
        if let Selection::Range(r) = sel
            && r.anchor.ty == PointType::Element
            && r.focus.ty == PointType::Element
        {
            if r.is_collapsed() {
                return false;
            }
            if let Some(parent) = self.node(key).parent
                && self.node(key).is_decorator()
                && self.is_inline(key)
            {
                let first = if self.is_backward_of(r) {
                    r.focus
                } else {
                    r.anchor
                };
                if first.key == parent
                    && first.offset == self.get_children_size(parent)
                    && self.get_last_child(parent) == Some(key)
                {
                    return false;
                }
            }
        }
        is_selected
    }

    /// getTextContent (every node type).
    pub fn get_text_content(&self, key: NodeKey) -> String {
        let mut out = String::new();
        self.write_text_content(key, &mut out);
        out
    }

    fn write_text_content(&self, key: NodeKey, out: &mut String) {
        let n = self.node(key);
        if let Some(class) = n.custom_class()
            && let Some(t) = class.text_content(self, key)
        {
            out.push_str(&t);
            return;
        }
        match &n.data {
            NodeData::Text(t) => out.push_str(&t.text),
            NodeData::LineBreak => out.push('\n'),
            NodeData::Decorator => {
                if n.ty == NodeType::HorizontalRule {
                    out.push('\n');
                }
            }
            NodeData::Element(e) => {
                let mut child = e.first;
                while let Some(c) = child {
                    self.write_text_content(c, out);
                    let cn = self.node(c);
                    let next = cn.next;
                    if cn.is_element() && next.is_some() && !self.is_inline(c) {
                        out.push_str(DOUBLE_LINE_BREAK);
                    }
                    child = next;
                }
            }
        }
    }

    /// getTextContentSize (UTF-8 bytes).
    pub fn get_text_content_size(&self, key: NodeKey) -> usize {
        let n = self.node(key);
        match &n.data {
            NodeData::Text(t) if n.custom_class().is_none() => t.text.len(),
            _ => self.get_text_content(key).len(),
        }
    }

    // -----------------------------------------------------------------------
    // ElementNode: reading
    // -----------------------------------------------------------------------

    fn el(&self, key: NodeKey) -> &ElementFields {
        match self.node(key).element() {
            Some(e) => e,
            None => panic!("Expected node {key} to be an element"),
        }
    }

    /// getFirstChild.
    pub fn get_first_child(&self, key: NodeKey) -> Option<NodeKey> {
        self.node(key).element().and_then(|e| e.first)
    }

    /// getFirstChildOrThrow.
    pub fn get_first_child_or_throw(&self, key: NodeKey) -> NodeKey {
        self.get_first_child(key)
            .unwrap_or_else(|| panic!("Expected node {key} to have a first child."))
    }

    /// getLastChild.
    pub fn get_last_child(&self, key: NodeKey) -> Option<NodeKey> {
        self.node(key).element().and_then(|e| e.last)
    }

    /// getLastChildOrThrow.
    pub fn get_last_child_or_throw(&self, key: NodeKey) -> NodeKey {
        self.get_last_child(key)
            .unwrap_or_else(|| panic!("Expected node {key} to have a last child."))
    }

    /// getChildrenSize.
    pub fn get_children_size(&self, key: NodeKey) -> usize {
        self.node(key).element().map_or(0, |e| e.size)
    }

    /// getChildren.
    pub fn get_children(&self, key: NodeKey) -> Vec<NodeKey> {
        let mut out = Vec::with_capacity(self.get_children_size(key));
        let mut child = self.get_first_child(key);
        while let Some(c) = child {
            out.push(c);
            child = self.node(c).next;
        }
        out
    }

    /// isEmpty: no children.
    pub fn is_empty(&self, key: NodeKey) -> bool {
        self.get_children_size(key) == 0
    }

    /// isLastChild.
    pub fn is_last_child(&self, key: NodeKey) -> bool {
        let parent = self.get_parent_or_throw(key);
        self.get_last_child(parent) == Some(key)
    }

    /// getChildAtIndex.
    pub fn get_child_at_index(&self, key: NodeKey, index: usize) -> Option<NodeKey> {
        let size = self.get_children_size(key);
        if index >= size {
            return None;
        }
        if (index as f64) < size as f64 / 2.0 {
            let mut node = self.get_first_child(key);
            let mut i = 0;
            while let Some(n) = node {
                if i == index {
                    return Some(n);
                }
                node = self.node(n).next;
                i += 1;
            }
            None
        } else {
            let mut node = self.get_last_child(key);
            let mut i = size - 1;
            while let Some(n) = node {
                if i == index {
                    return Some(n);
                }
                node = self.node(n).prev;
                if i == 0 {
                    break;
                }
                i -= 1;
            }
            None
        }
    }

    /// getAllTextNodes: every text node below, in order.
    pub fn get_all_text_nodes(&self, key: NodeKey) -> Vec<NodeKey> {
        let mut out = Vec::new();
        let mut child = self.get_first_child(key);
        while let Some(c) = child {
            let n = self.node(c);
            if n.is_text() {
                out.push(c);
            }
            if n.is_element() {
                out.extend(self.get_all_text_nodes(c));
            }
            child = self.node(c).next;
        }
        out
    }

    /// getFirstDescendant.
    pub fn get_first_descendant(&self, key: NodeKey) -> Option<NodeKey> {
        let mut node = self.get_first_child(key);
        while let Some(n) = node {
            if !self.node(n).is_element() {
                break;
            }
            match self.get_first_child(n) {
                Some(c) => node = Some(c),
                None => break,
            }
        }
        node
    }

    /// getLastDescendant.
    pub fn get_last_descendant(&self, key: NodeKey) -> Option<NodeKey> {
        let mut node = self.get_last_child(key);
        while let Some(n) = node {
            if !self.node(n).is_element() {
                break;
            }
            match self.get_last_child(n) {
                Some(c) => node = Some(c),
                None => break,
            }
        }
        node
    }

    /// getDescendantByIndex.
    pub fn get_descendant_by_index(&self, key: NodeKey, index: usize) -> Option<NodeKey> {
        let children = self.get_children(key);
        if children.is_empty() {
            return None;
        }
        if index >= children.len() {
            let r = children[children.len() - 1];
            if self.node(r).is_element() {
                return self.get_last_descendant(r).or(Some(r));
            }
            return Some(r);
        }
        let r = children[index];
        if self.node(r).is_element() {
            return self.get_first_descendant(r).or(Some(r));
        }
        Some(r)
    }

    /// getFormatType of an element.
    pub fn get_format_type(&self, key: NodeKey) -> ElementFormat {
        self.el(key).format
    }

    /// getIndent (ListItemNode computes it from its nesting).
    pub fn get_indent(&self, key: NodeKey) -> u32 {
        if self.node(key).ty == NodeType::ListItem {
            return self.list_item_get_indent(key);
        }
        self.el(key).indent
    }

    /// getDirection.
    pub fn get_direction(&self, key: NodeKey) -> Option<Direction> {
        self.el(key).dir
    }

    /// getStyle of an element.
    pub fn get_element_style(&self, key: NodeKey) -> &str {
        &self.el(key).style
    }

    /// getTextFormat of an element.
    pub fn get_element_text_format(&self, key: NodeKey) -> u32 {
        self.el(key).text_format
    }

    /// getTextStyle of an element.
    pub fn get_element_text_style(&self, key: NodeKey) -> &str {
        &self.el(key).text_style
    }

    /// hasFormat(type) of an element.
    pub fn element_has_format(&self, key: NodeKey, format: ElementFormat) -> bool {
        format != ElementFormat::None && self.el(key).format == format
    }

    /// hasTextFormat(type) of an element.
    pub fn element_has_text_format(&self, key: NodeKey, ty: TextFormatType) -> bool {
        self.el(key).text_format & ty.bit() != 0
    }

    // -----------------------------------------------------------------------
    // ElementNode: writing
    // -----------------------------------------------------------------------

    fn el_mut(&mut self, key: NodeKey) -> &mut ElementFields {
        match self.get_writable(key).element_mut() {
            Some(e) => e,
            None => panic!("Expected node {key} to be an element"),
        }
    }

    /// setFormat(type) of an element.
    pub fn element_set_format(&mut self, key: NodeKey, format: ElementFormat) {
        self.el_mut(key).format = format;
    }

    /// setStyle of an element.
    pub fn element_set_style(&mut self, key: NodeKey, style: &str) {
        self.el_mut(key).style = style.to_string();
    }

    /// setTextFormat of an element.
    pub fn element_set_text_format(&mut self, key: NodeKey, format: u32) {
        self.el_mut(key).text_format = format;
    }

    /// setTextStyle of an element.
    pub fn element_set_text_style(&mut self, key: NodeKey, style: &str) {
        self.el_mut(key).text_style = style.to_string();
    }

    /// setDirection.
    pub fn element_set_direction(&mut self, key: NodeKey, dir: Option<Direction>) {
        self.el_mut(key).dir = dir;
    }

    /// setIndent (ListItemNode moves itself between nesting levels).
    pub fn set_indent(&mut self, key: NodeKey, indent: u32) {
        if self.node(key).ty == NodeType::ListItem {
            self.list_item_set_indent(key, indent);
            return;
        }
        self.el_mut(key).indent = indent;
    }

    /// clear: removes every child.
    pub fn clear(&mut self, key: NodeKey) {
        self.get_writable(key);
        for child in self.get_children(key) {
            self.remove(child);
        }
    }

    /// append(...nodes).
    pub fn append(&mut self, key: NodeKey, nodes: &[NodeKey]) {
        if self.node(key).ty == NodeType::ListItem {
            for &n in nodes {
                if self.node(n).is_element() && self.can_merge_with(key, n) {
                    let children = self.get_children(n);
                    self.append(key, &children);
                    self.remove(n);
                } else {
                    let size = self.get_children_size(key);
                    self.splice(key, size, 0, &[n]);
                }
            }
            return;
        }
        let size = self.get_children_size(key);
        self.splice(key, size, 0, nodes);
    }

    /// splice(start, deleteCount, nodesToInsert).
    pub fn splice(&mut self, key: NodeKey, start: usize, delete_count: usize, nodes: &[NodeKey]) {
        match self.node(key).ty {
            NodeType::Root => {
                for &n in nodes {
                    let node = self.node(n);
                    if !(node.is_element() || node.is_decorator()) {
                        panic!(
                            "rootNode.splice: Only element or decorator nodes can be inserted to the root node"
                        );
                    }
                }
            }
            NodeType::List => {
                let mut items: Vec<NodeKey> = nodes.to_vec();
                for item in items.iter_mut() {
                    let n = *item;
                    if self.node(n).ty != NodeType::ListItem {
                        let list_item = self.create_list_item_node(None);
                        if self.node(n).is_element()
                            && !(self.node(n).ty == NodeType::List || self.is_inline(n))
                        {
                            let children = self.get_children(n);
                            self.append(list_item, &children);
                        } else {
                            self.append(list_item, &[n]);
                        }
                        *item = list_item;
                    }
                }
                self.element_splice(key, start, delete_count, &items);
                return;
            }
            _ => {}
        }
        self.element_splice(key, start, delete_count, nodes);
    }

    /// ElementNode.splice itself (no subclass behaviour).
    pub(crate) fn element_splice(
        &mut self,
        key: NodeKey,
        start: usize,
        delete_count: usize,
        nodes: &[NodeKey],
    ) {
        let old_size = self.get_children_size(key);
        self.get_writable(key);
        if start + delete_count > old_size {
            panic!(
                "ElementNode.splice: start + deleteCount > oldSize ({start} + {delete_count} > {old_size})"
            );
        }
        let mut to_insert_keys = Vec::new();
        let mut to_remove_keys = Vec::new();
        let mut node_after = self.get_child_at_index(key, start + delete_count);
        let mut node_before = None;
        let mut new_size = old_size as i64 - delete_count as i64 + nodes.len() as i64;
        if start != 0 {
            if start == old_size {
                node_before = self.get_last_child(key);
            } else if let Some(n) = self.get_child_at_index(key, start) {
                node_before = self.node(n).prev;
            }
        }
        if delete_count > 0 {
            let mut to_delete = match node_before {
                None => self.get_first_child(key),
                Some(b) => self.node(b).next,
            };
            for _ in 0..delete_count {
                let Some(d) = to_delete else {
                    panic!("splice: sibling not found");
                };
                let next = self.node(d).next;
                self.get_writable(d);
                self.remove_from_parent(d);
                to_remove_keys.push(d);
                to_delete = next;
            }
        }
        let mut prev_node = node_before;
        for &n in nodes {
            if prev_node == Some(n) {
                node_before = self.node(n).prev;
                prev_node = node_before;
            }
            if node_after == Some(n) {
                node_after = self.node(n).next;
            }
            self.get_writable(n);
            if self.node(n).parent == Some(key) {
                new_size -= 1;
            }
            self.remove_from_parent(n);
            match prev_node {
                None => {
                    self.el_mut(key).first = Some(n);
                    self.get_writable(n).prev = None;
                }
                Some(p) => {
                    self.get_writable(p).next = Some(n);
                    self.get_writable(n).prev = Some(p);
                }
            }
            if n == key {
                panic!("append: attempting to append self");
            }
            self.get_writable(n).parent = Some(key);
            to_insert_keys.push(n);
            prev_node = Some(n);
        }
        match node_after {
            None => {
                if let Some(p) = prev_node {
                    self.get_writable(p).next = None;
                    self.el_mut(key).last = Some(p);
                }
            }
            Some(after) => {
                self.get_writable(after);
                match prev_node {
                    Some(p) => {
                        self.get_writable(after).prev = Some(p);
                        self.get_writable(p).next = Some(after);
                    }
                    None => {
                        self.get_writable(after).prev = None;
                    }
                }
            }
        }
        self.el_mut(key).size = new_size.max(0) as usize;
        if !to_remove_keys.is_empty() && self.range_selection().is_some() {
            let remove: HashSet<NodeKey> = to_remove_keys.iter().copied().collect();
            let insert: HashSet<NodeKey> = to_insert_keys.iter().copied().collect();
            let sel = self.range_selection().cloned().expect("range");
            if self.is_point_removed(&sel.anchor, &remove, &insert) {
                let n = sel.anchor.key;
                self.move_selection_point_to_sibling(
                    PointRef::Anchor,
                    n,
                    key,
                    node_before,
                    node_after,
                );
            }
            let sel = self.range_selection().cloned().expect("range");
            if self.is_point_removed(&sel.focus, &remove, &insert) {
                let n = sel.focus.key;
                self.move_selection_point_to_sibling(
                    PointRef::Focus,
                    n,
                    key,
                    node_before,
                    node_after,
                );
            }
            if new_size == 0 && !self.can_be_empty(key) && !self.is_root_or_shadow_root(Some(key)) {
                self.remove(key);
            }
        }
    }

    fn is_point_removed(
        &self,
        point: &Point,
        remove: &HashSet<NodeKey>,
        insert: &HashSet<NodeKey>,
    ) -> bool {
        let mut node = Some(point.key);
        while let Some(n) = node {
            if remove.contains(&n) && !insert.contains(&n) {
                return true;
            }
            node = self.state.nodes.get(n).and_then(|x| x.parent);
        }
        false
    }

    // -----------------------------------------------------------------------
    // Removing, replacing, inserting
    // -----------------------------------------------------------------------

    /// $removeFromParent: unlinks the node from its parent and siblings.
    pub fn remove_from_parent(&mut self, key: NodeKey) {
        let Some(parent) = self.node(key).parent else {
            return;
        };
        self.get_writable(key);
        self.get_writable(parent);
        let prev = self.node(key).prev;
        let next = self.node(key).next;
        if let Some(p) = prev {
            self.get_writable(p);
        }
        if let Some(n) = next {
            self.get_writable(n);
        }
        if prev.is_none() {
            self.el_mut(parent).first = next;
        }
        if next.is_none() {
            self.el_mut(parent).last = prev;
        }
        if let Some(p) = prev {
            self.get_writable(p).next = next;
        }
        if let Some(n) = next {
            self.get_writable(n).prev = prev;
        }
        let w = self.get_writable(key);
        w.prev = None;
        w.next = None;
        w.parent = None;
        let e = self.el_mut(parent);
        e.size = e.size.saturating_sub(1);
    }

    /// remove(preserveEmptyParent = false).
    pub fn remove(&mut self, key: NodeKey) {
        self.remove_with(key, false);
    }

    /// remove(preserveEmptyParent): ListItemNode merges the nested lists it
    /// separated.
    pub fn remove_with(&mut self, key: NodeKey, preserve_empty_parent: bool) {
        match self.node(key).ty {
            NodeType::Root => panic!("remove: cannot be called on root nodes"),
            NodeType::ListItem => self.list_item_remove(key, preserve_empty_parent),
            _ => self.remove_node(key, true, preserve_empty_parent),
        }
    }

    /// $removeNode(node, restoreSelection, preserveEmptyParent).
    pub fn remove_node(
        &mut self,
        key: NodeKey,
        restore_selection: bool,
        preserve_empty_parent: bool,
    ) {
        self.error_on_read_only();
        let Some(parent) = self.node(key).parent else {
            return;
        };
        self.maybe_move_children_selection_to_parent(key);
        let mut selection_moved = false;
        let is_range = self.range_selection().is_some();
        if is_range && restore_selection {
            let sel = self.range_selection().cloned().expect("range");
            let prev = self.node(key).prev;
            let next = self.node(key).next;
            if sel.anchor.key == key {
                self.move_selection_point_to_sibling(PointRef::Anchor, key, parent, prev, next);
                selection_moved = true;
            }
            if sel.focus.key == key {
                self.move_selection_point_to_sibling(PointRef::Focus, key, parent, prev, next);
                selection_moved = true;
            }
        } else if matches!(self.state.selection, Some(Selection::Node(_)))
            && restore_selection
            && self.is_selected(key, None)
        {
            self.select_previous(key, None, None);
        }
        if self.range_selection().is_some()
            && restore_selection
            && !selection_moved
            && self.selection_touches_element(parent)
        {
            let index = self.get_index_within_parent(key).unwrap_or(0);
            self.remove_from_parent(key);
            self.update_element_selection_on_create_delete_node(parent, index, -1);
        } else {
            self.remove_from_parent(key);
        }
        if !preserve_empty_parent
            && !self.is_root_or_shadow_root(Some(parent))
            && !self.can_be_empty(parent)
            && self.is_empty(parent)
        {
            self.remove_node(parent, restore_selection, false);
        }
        if restore_selection
            && self.state.selection.is_some()
            && parent.is_root()
            && self.is_empty(parent)
        {
            self.select_end(parent);
        }
    }

    /// replace(replaceWith, includeChildren): ListItemNode splits its list.
    pub fn replace(&mut self, key: NodeKey, with: NodeKey, include_children: bool) -> NodeKey {
        match self.node(key).ty {
            NodeType::Root => panic!("replace: cannot be called on root nodes"),
            NodeType::ListItem => self.list_item_replace(key, with, include_children),
            _ => self.node_replace(key, with, include_children),
        }
    }

    /// LexicalNode.replace itself.
    pub(crate) fn node_replace(
        &mut self,
        key: NodeKey,
        with: NodeKey,
        include_children: bool,
    ) -> NodeKey {
        self.error_on_read_only();
        let selection = self.state.selection.as_ref().map(Selection::clone_clean);
        self.error_on_insert_text_node_on_root(key, with);
        let to_replace = key;
        self.get_writable(with);
        let parent = self.get_parent_or_throw(key);
        self.get_writable(parent);
        let size = self.get_children_size(parent);
        let with_old_parent = self.node(with).parent;
        let restore_in_old = with_old_parent.is_some()
            && matches!(selection, Some(Selection::Range(_)))
            && self.selection_touches_element(with_old_parent.expect("some"));
        let with_old_index = if restore_in_old {
            self.get_index_within_parent(with).unwrap_or(0)
        } else {
            0
        };
        self.remove_from_parent(with);
        if restore_in_old && let Some(op) = with_old_parent {
            self.update_element_selection_on_create_delete_node(op, with_old_index, -1);
        }
        let prev = self.node(key).prev;
        let next = self.node(key).next;
        let parent_key = self.node(key).parent;
        self.remove_node(key, false, true);
        match prev {
            None => self.el_mut(parent).first = Some(with),
            Some(p) => self.get_writable(p).next = Some(with),
        }
        self.get_writable(with).prev = prev;
        match next {
            None => self.el_mut(parent).last = Some(with),
            Some(n) => self.get_writable(n).prev = Some(with),
        }
        {
            let w = self.get_writable(with);
            w.next = next;
            w.parent = parent_key;
        }
        let new_size = if with_old_parent == Some(parent) {
            size - 1
        } else {
            size
        };
        self.el_mut(parent).size = new_size;
        let mut prev_size = 0;
        if include_children {
            if !(self.node(key).is_element() && self.node(with).is_element()) {
                panic!("includeChildren should only be true for ElementNodes");
            }
            prev_size = self.get_children_size(with);
            let children = self.get_children(key);
            self.splice(with, prev_size, 0, &children);
        }
        if let Some(Selection::Range(mut sel)) = selection {
            sel.dirty = true;
            if let Some(Selection::Range(old)) = self.state.selection.take() {
                self.detached_selection = Some(old);
            }
            self.state.selection = Some(Selection::Range(sel.clone()));
            if sel.anchor.key == to_replace {
                if include_children && sel.anchor.ty == PointType::Element {
                    self.set_selection_point(
                        PointRef::Anchor,
                        with,
                        prev_size + sel.anchor.offset,
                        PointType::Element,
                    );
                } else {
                    self.move_selection_point_to_end(PointRef::Anchor, with);
                }
            }
            if sel.focus.key == to_replace {
                if include_children && sel.focus.ty == PointType::Element {
                    self.set_selection_point(
                        PointRef::Focus,
                        with,
                        prev_size + sel.focus.offset,
                        PointType::Element,
                    );
                } else {
                    self.move_selection_point_to_end(PointRef::Focus, with);
                }
            }
        }
        if self.get_composition_key() == Some(to_replace) {
            self.set_composition_key(Some(with));
        }
        with
    }

    fn error_on_insert_text_node_on_root(&self, node: NodeKey, insert: NodeKey) {
        if let Some(p) = self.node(node).parent
            && p.is_root()
        {
            let i = self.node(insert);
            if !i.is_element() && !i.is_decorator() {
                panic!("Only element or decorator nodes can be inserted in to the root node");
            }
        }
    }

    /// insertAfter(nodeToInsert, restoreSelection = true).
    pub fn insert_after(&mut self, key: NodeKey, node: NodeKey) -> NodeKey {
        self.insert_after_with(key, node, true)
    }

    /// insertAfter(nodeToInsert, restoreSelection): ListItemNode moves a
    /// non-item after its list, splitting it.
    pub fn insert_after_with(
        &mut self,
        key: NodeKey,
        node: NodeKey,
        restore_selection: bool,
    ) -> NodeKey {
        match self.node(key).ty {
            NodeType::Root => panic!("insertAfter: cannot be called on root nodes"),
            NodeType::ListItem => self.list_item_insert_after(key, node, restore_selection),
            _ => self.node_insert_after(key, node, restore_selection),
        }
    }

    /// LexicalNode.insertAfter itself.
    pub(crate) fn node_insert_after(
        &mut self,
        key: NodeKey,
        node: NodeKey,
        restore_selection: bool,
    ) -> NodeKey {
        self.error_on_read_only();
        self.error_on_insert_text_node_on_root(key, node);
        self.get_writable(key);
        self.get_writable(node);
        let old_parent = self.node(node).parent;
        let mut anchor_on_node = false;
        let mut focus_on_node = false;
        let mut old_index: Option<usize> = None;
        if let Some(op) = old_parent
            && restore_selection
            && self.range_selection().is_some()
            && self.selection_touches_element(op)
        {
            let sel = self.range_selection().cloned().expect("range");
            let idx = self.get_index_within_parent(node).unwrap_or(0);
            old_index = Some(idx);
            anchor_on_node = sel.anchor.ty == PointType::Element
                && sel.anchor.key == op
                && sel.anchor.offset == idx + 1;
            focus_on_node = sel.focus.ty == PointType::Element
                && sel.focus.key == op
                && sel.focus.offset == idx + 1;
        }
        self.remove_from_parent(node);
        if let (Some(idx), Some(op)) = (old_index, old_parent)
            && self.range_selection().is_some()
        {
            self.update_element_selection_on_create_delete_node(op, idx, -1);
        }
        let next = self.node(key).next;
        let parent = self.get_parent_or_throw(key);
        self.get_writable(parent);
        match next {
            None => self.el_mut(parent).last = Some(node),
            Some(n) => self.get_writable(n).prev = Some(node),
        }
        self.el_mut(parent).size += 1;
        let self_parent = self.node(key).parent;
        self.get_writable(key).next = Some(node);
        {
            let w = self.get_writable(node);
            w.next = next;
            w.prev = Some(key);
            w.parent = self_parent;
        }
        if restore_selection
            && self.range_selection().is_some()
            && (anchor_on_node || focus_on_node || self.selection_touches_element(parent))
        {
            {
                let index = self.get_index_within_parent(key).unwrap_or(0);
                self.update_element_selection_on_create_delete_node(parent, index + 1, 1);
                if anchor_on_node {
                    self.set_selection_point(
                        PointRef::Anchor,
                        parent,
                        index + 2,
                        PointType::Element,
                    );
                }
                if focus_on_node {
                    self.set_selection_point(
                        PointRef::Focus,
                        parent,
                        index + 2,
                        PointType::Element,
                    );
                }
            }
        }
        node
    }

    /// insertBefore(nodeToInsert, restoreSelection = true).
    pub fn insert_before(&mut self, key: NodeKey, node: NodeKey) -> NodeKey {
        self.insert_before_with(key, node, true)
    }

    /// insertBefore(nodeToInsert, restoreSelection).
    pub fn insert_before_with(
        &mut self,
        key: NodeKey,
        node: NodeKey,
        restore_selection: bool,
    ) -> NodeKey {
        if key.is_root() {
            panic!("insertBefore: cannot be called on root nodes");
        }
        self.error_on_read_only();
        self.error_on_insert_text_node_on_root(key, node);
        self.get_writable(key);
        self.get_writable(node);
        let old_parent = self.node(node).parent;
        let restore_in_old = old_parent.is_some()
            && restore_selection
            && self.range_selection().is_some()
            && self.selection_touches_element(old_parent.expect("some"));
        let old_index = if restore_in_old {
            self.get_index_within_parent(node).unwrap_or(0)
        } else {
            0
        };
        self.remove_from_parent(node);
        if restore_in_old && let Some(op) = old_parent {
            self.update_element_selection_on_create_delete_node(op, old_index, -1);
        }
        let prev = self.node(key).prev;
        let parent = self.get_parent_or_throw(key);
        self.get_writable(parent);
        let restore_in_new = restore_selection
            && self.range_selection().is_some()
            && self.selection_touches_element(parent);
        let index = if restore_in_new {
            self.get_index_within_parent(key).unwrap_or(0)
        } else {
            0
        };
        match prev {
            None => self.el_mut(parent).first = Some(node),
            Some(p) => self.get_writable(p).next = Some(node),
        }
        self.el_mut(parent).size += 1;
        let self_parent = self.node(key).parent;
        self.get_writable(key).prev = Some(node);
        {
            let w = self.get_writable(node);
            w.prev = prev;
            w.next = Some(key);
            w.parent = self_parent;
        }
        if restore_in_new {
            self.update_element_selection_on_create_delete_node(parent, index, 1);
        }
        node
    }

    /// insertRangeAfter(node, firstToInsert, lastToInsert).
    pub fn insert_range_after(&mut self, node: NodeKey, first: NodeKey, last: Option<NodeKey>) {
        let last = match last {
            Some(l) => l,
            None => {
                let p = self.get_parent_or_throw(first);
                self.get_last_child(p).expect("child")
            }
        };
        let mut current = first;
        let mut to_insert = vec![first];
        while current != last {
            match self.node(current).next {
                Some(n) => {
                    current = n;
                    to_insert.push(n);
                }
                None => panic!(
                    "insertRangeAfter: lastToInsert must be a later sibling of firstToInsert"
                ),
            }
        }
        let mut cur = node;
        for n in to_insert {
            cur = self.insert_after(cur, n);
        }
    }

    // -----------------------------------------------------------------------
    // Selecting nodes
    // -----------------------------------------------------------------------

    /// select(anchorOffset, focusOffset) of a text or element node: makes a
    /// range selection inside it (offsets default to the end).
    pub fn select(
        &mut self,
        key: NodeKey,
        anchor_offset: Option<usize>,
        focus_offset: Option<usize>,
    ) {
        if self.node(key).is_text() {
            self.text_select(key, anchor_offset, focus_offset);
        } else if self.node(key).is_element() {
            self.element_select(key, anchor_offset, focus_offset);
        } else {
            panic!("select: node {key} is neither text nor an element");
        }
    }

    fn text_select(
        &mut self,
        key: NodeKey,
        anchor_offset: Option<usize>,
        focus_offset: Option<usize>,
    ) {
        self.error_on_read_only();
        let len = self.node(key).text_str().len();
        let a = anchor_offset.unwrap_or(len);
        let f = focus_offset.unwrap_or(len);
        if self.range_selection().is_none() {
            self.make_range_selection(Point::text(key, a), Point::text(key, f));
        } else {
            let sel = self.range_selection().cloned().expect("range");
            let ck = self.get_composition_key();
            if ck.is_some() && (ck == Some(sel.anchor.key) || ck == Some(sel.focus.key)) {
                self.set_composition_key(Some(key));
            }
            self.set_text_node_range(key, a, key, f);
        }
    }

    fn element_select(
        &mut self,
        key: NodeKey,
        anchor_offset: Option<usize>,
        focus_offset: Option<usize>,
    ) {
        self.error_on_read_only();
        let count = self.get_children_size(key);
        if !self.can_be_empty(key) {
            if anchor_offset == Some(0) && focus_offset == Some(0) {
                if let Some(first) = self.get_first_child(key)
                    && (self.node(first).is_text() || self.node(first).is_element())
                {
                    self.select(first, Some(0), Some(0));
                    return;
                }
            } else if (anchor_offset.is_none() || anchor_offset == Some(count))
                && (focus_offset.is_none() || focus_offset == Some(count))
                && let Some(last) = self.get_last_child(key)
                && (self.node(last).is_text() || self.node(last).is_element())
            {
                self.select(last, None, None);
                return;
            }
        }
        let a = anchor_offset.unwrap_or(count);
        let f = focus_offset.unwrap_or(count);
        if self.range_selection().is_none() {
            self.make_range_selection(Point::element(key, a), Point::element(key, f));
        } else {
            self.set_selection_point(PointRef::Anchor, key, a, PointType::Element);
            self.set_selection_point(PointRef::Focus, key, f, PointType::Element);
            if let Some(r) = self.range_selection_mut() {
                r.dirty = true;
            }
        }
    }

    /// selectStart.
    pub fn select_start(&mut self, key: NodeKey) {
        let n = self.node(key);
        if n.is_text() {
            self.text_select(key, Some(0), Some(0));
        } else if n.is_element() {
            match self.get_first_descendant(key) {
                Some(first) => self.select_start(first),
                None => self.element_select(key, None, None),
            }
        } else {
            self.select_previous(key, None, None);
        }
    }

    /// selectEnd.
    pub fn select_end(&mut self, key: NodeKey) {
        let n = self.node(key);
        if n.is_text() {
            let len = n.text_str().len();
            self.text_select(key, Some(len), Some(len));
        } else if n.is_element() {
            match self.get_last_descendant(key) {
                Some(last) => self.select_end(last),
                None => self.element_select(key, None, None),
            }
        } else {
            self.select_next(key, Some(0), Some(0));
        }
    }

    /// selectPrevious(anchorOffset, focusOffset).
    pub fn select_previous(
        &mut self,
        key: NodeKey,
        anchor_offset: Option<usize>,
        focus_offset: Option<usize>,
    ) {
        self.error_on_read_only();
        let prev = self.node(key).prev;
        let parent = self.get_parent_or_throw(key);
        match prev {
            None => self.element_select(parent, Some(0), Some(0)),
            Some(p) if self.node(p).is_element() => self.element_select(p, None, None),
            Some(p) if !self.node(p).is_text() => {
                let index = self.get_index_within_parent(p).unwrap_or(0) + 1;
                self.element_select(parent, Some(index), Some(index));
            }
            Some(p) => self.text_select(p, anchor_offset, focus_offset),
        }
    }

    /// selectNext(anchorOffset, focusOffset).
    pub fn select_next(
        &mut self,
        key: NodeKey,
        anchor_offset: Option<usize>,
        focus_offset: Option<usize>,
    ) {
        self.error_on_read_only();
        let next = self.node(key).next;
        let parent = self.get_parent_or_throw(key);
        match next {
            None => self.element_select(parent, None, None),
            Some(n) if self.node(n).is_element() => self.element_select(n, Some(0), Some(0)),
            Some(n) if !self.node(n).is_text() => {
                let index = self.get_index_within_parent(n).unwrap_or(0);
                self.element_select(parent, Some(index), Some(index));
            }
            Some(n) => self.text_select(n, anchor_offset, focus_offset),
        }
    }

    // -----------------------------------------------------------------------
    // TextNode
    // -----------------------------------------------------------------------

    fn tx(&self, key: NodeKey) -> &TextFields {
        match self.node(key).text() {
            Some(t) => t,
            None => panic!("Expected node {key} to be a text node"),
        }
    }

    fn tx_mut(&mut self, key: NodeKey) -> &mut TextFields {
        match self.get_writable(key).text_mut() {
            Some(t) => t,
            None => panic!("Expected node {key} to be a text node"),
        }
    }

    /// getFormat of a text node.
    pub fn text_get_format(&self, key: NodeKey) -> u32 {
        self.tx(key).format
    }

    /// getStyle of a text node.
    pub fn text_get_style(&self, key: NodeKey) -> &str {
        &self.tx(key).style
    }

    /// getMode.
    pub fn text_get_mode(&self, key: NodeKey) -> TextMode {
        self.tx(key).mode
    }

    /// getDetail.
    pub fn text_get_detail(&self, key: NodeKey) -> u32 {
        self.tx(key).detail
    }

    /// isToken.
    pub fn is_token(&self, key: NodeKey) -> bool {
        self.tx(key).mode == TextMode::Token
    }

    /// isSegmented.
    pub fn is_segmented(&self, key: NodeKey) -> bool {
        self.tx(key).mode == TextMode::Segmented
    }

    /// isDirectionless.
    pub fn is_directionless(&self, key: NodeKey) -> bool {
        self.tx(key).detail & IS_DIRECTIONLESS != 0
    }

    /// isUnmergeable.
    pub fn is_unmergeable(&self, key: NodeKey) -> bool {
        self.tx(key).detail & IS_UNMERGEABLE != 0
    }

    /// hasFormat of a text node.
    pub fn text_has_format(&self, key: NodeKey, ty: TextFormatType) -> bool {
        self.tx(key).format & ty.bit() != 0
    }

    /// isSimpleText: a plain "text" node in normal mode.
    pub fn is_simple_text(&self, key: NodeKey) -> bool {
        let n = self.node(key);
        n.ty == NodeType::Text && n.text().is_some_and(|t| t.mode == TextMode::Normal)
    }

    /// getFormatFlags(type, alignWithFormat) of a text node.
    pub fn text_get_format_flags(
        &self,
        key: NodeKey,
        ty: TextFormatType,
        align_with: Option<u32>,
    ) -> u32 {
        toggle_text_format_type(self.tx(key).format, ty, align_with)
    }

    /// setFormat of a text node (a no-op for code highlights).
    pub fn text_set_format(&mut self, key: NodeKey, format: u32) {
        if self.node(key).ty == NodeType::CodeHighlight {
            return;
        }
        self.tx_mut(key).format = format;
    }

    /// setDetail (TabNode allows only unmergeable).
    pub fn text_set_detail(&mut self, key: NodeKey, detail: u32) {
        if self.node(key).ty == NodeType::Tab {
            if detail != IS_UNMERGEABLE {
                panic!("TabNode does not support setDetail");
            }
            return;
        }
        self.tx_mut(key).detail = detail;
    }

    /// setStyle of a text node.
    pub fn text_set_style(&mut self, key: NodeKey, style: &str) {
        self.tx_mut(key).style = style.to_string();
    }

    /// toggleFormat of a text node.
    pub fn text_toggle_format(&mut self, key: NodeKey, ty: TextFormatType) {
        let f = toggle_text_format_type(self.tx(key).format, ty, None);
        self.text_set_format(key, f);
    }

    /// toggleDirectionless.
    pub fn text_toggle_directionless(&mut self, key: NodeKey) {
        self.tx_mut(key).detail ^= IS_DIRECTIONLESS;
    }

    /// toggleUnmergeable.
    pub fn text_toggle_unmergeable(&mut self, key: NodeKey) {
        self.tx_mut(key).detail ^= IS_UNMERGEABLE;
    }

    /// setMode (TabNode allows only normal).
    pub fn text_set_mode(&mut self, key: NodeKey, mode: TextMode) {
        if self.node(key).ty == NodeType::Tab {
            if mode != TextMode::Normal {
                panic!("TabNode does not support setMode");
            }
            return;
        }
        if self.tx(key).mode == mode {
            return;
        }
        self.tx_mut(key).mode = mode;
    }

    /// setTextContent (TabNode always holds a tab).
    pub fn set_text_content(&mut self, key: NodeKey, text: &str) {
        let text = if self.node(key).ty == NodeType::Tab {
            "\t"
        } else {
            text
        };
        if self.tx(key).text == text {
            return;
        }
        self.tx_mut(key).text = text.to_string();
    }

    /// spliceText(offset, delCount, newText, moveSelection).
    pub fn splice_text(
        &mut self,
        key: NodeKey,
        offset: usize,
        del_count: usize,
        new_text: &str,
        move_selection: bool,
    ) -> NodeKey {
        if self.node(key).ty == NodeType::Tab {
            if !((new_text.is_empty() && del_count == 0) || (new_text == "\t" && del_count == 1)) {
                panic!("TabNode does not support spliceText");
            }
            return key;
        }
        self.get_writable(key);
        let text = self.tx(key).text.clone();
        let index = floor_char_boundary(&text, offset);
        if move_selection && self.range_selection().is_some() {
            let new_offset = offset + new_text.len();
            self.set_text_node_range(key, new_offset, key, new_offset);
        }
        let end = floor_char_boundary(&text, index + del_count);
        let updated = format!("{}{}{}", &text[..index], new_text, &text[end..]);
        self.tx_mut(key).text = updated;
        key
    }

    /// canInsertTextBefore (false for tabs and links' children rules live on
    /// the parent).
    pub fn text_can_insert_text_before(&self, key: NodeKey) -> bool {
        self.can_insert_text_before(key)
    }

    /// splitText(...offsets): splits at the offsets; returns the parts.
    pub fn split_text(&mut self, key: NodeKey, offsets: &[usize]) -> Vec<NodeKey> {
        self.error_on_read_only();
        let text = self.tx(key).text.clone();
        if text.is_empty() {
            return Vec::new();
        }
        let composition_key = self.get_composition_key();
        let len = text.len();
        let mut offsets: Vec<usize> = offsets
            .iter()
            .map(|&o| floor_char_boundary(&text, o))
            .collect();
        offsets.sort_unstable();
        offsets.push(len);
        let mut parts: Vec<&str> = Vec::new();
        let mut start = 0;
        for &end in &offsets {
            if start >= len {
                break;
            }
            if end > start {
                parts.push(&text[start..end]);
                start = end;
            }
        }
        if parts.len() == 1 {
            return vec![key];
        }
        let parts: Vec<String> = parts.into_iter().map(str::to_string).collect();
        let first_part = parts[0].clone();
        let parent = self.node(key).parent;
        let (format, style, detail) = {
            let t = self.tx(key);
            (t.format, t.style.clone(), t.detail)
        };
        let mut has_replaced_self = false;
        let mut start_point: Option<PointRef> = None;
        let mut end_point: Option<PointRef> = None;
        if let Some(sel) = self.range_selection().cloned() {
            let backward = self.is_backward_of(&sel);
            let (sp, ep, sref, eref) = if backward {
                (sel.focus, sel.anchor, PointRef::Focus, PointRef::Anchor)
            } else {
                (sel.anchor, sel.focus, PointRef::Anchor, PointRef::Focus)
            };
            if sp.ty == PointType::Text && sp.key == key {
                start_point = Some(sref);
            }
            if ep.ty == PointType::Text && ep.key == key {
                end_point = Some(eref);
            }
        }
        let first_node = if self.is_segmented(key) {
            let n = self.create_text_node(&first_part);
            let state = self.node(key).state.as_ref().map(|s| s.writable_copy());
            {
                let w = self.get_writable(n);
                if let Some(t) = w.text_mut() {
                    t.format = format;
                    t.style = style.clone();
                    t.detail = detail;
                }
                w.state = state;
            }
            has_replaced_self = true;
            n
        } else {
            self.set_text_content(key, &first_part);
            key
        };
        let mut split_nodes = vec![first_node];
        for part in &parts[1..] {
            let sibling = self.create_text_node(part);
            let state = self.node(key).state.as_ref().map(|s| s.writable_copy());
            {
                let w = self.get_writable(sibling);
                if let Some(t) = w.text_mut() {
                    t.format = format;
                    t.style = style.clone();
                    t.detail = detail;
                }
                w.state = state;
            }
            if composition_key == Some(key) {
                self.set_composition_key(Some(sibling));
            }
            split_nodes.push(sibling);
        }
        let original_start = start_point
            .and_then(|p| self.selection_point(p))
            .map(|p| p.offset);
        let original_end = end_point
            .and_then(|p| self.selection_point(p))
            .map(|p| p.offset);
        let mut start_offset = 0;
        for &node in &split_nodes {
            if start_point.is_none() && end_point.is_none() {
                break;
            }
            let end_offset = start_offset + self.tx(node).text.len();
            if let (Some(sp), Some(os)) = (start_point, original_start)
                && os <= end_offset
                && os >= start_offset
            {
                self.set_selection_point(sp, node, os - start_offset, PointType::Text);
                if os < end_offset {
                    start_point = None;
                }
            }
            if let (Some(ep), Some(oe)) = (end_point, original_end)
                && oe <= end_offset
                && oe >= start_offset
            {
                self.set_selection_point(ep, node, oe - start_offset, PointType::Text);
                break;
            }
            start_offset = end_offset;
        }
        if let Some(parent) = parent {
            self.mark_siblings_as_dirty(key);
            self.get_writable(parent);
            let insertion_index = self.get_index_within_parent(key).unwrap_or(0);
            if has_replaced_self {
                self.splice(parent, insertion_index, 0, &split_nodes);
                self.remove(key);
            } else {
                self.splice(parent, insertion_index, 1, &split_nodes);
            }
            if self.range_selection().is_some() {
                self.update_element_selection_on_create_delete_node(
                    parent,
                    insertion_index,
                    split_nodes.len() as i64 - 1,
                );
            }
        }
        split_nodes
    }

    /// mergeWithSibling(target): appends or prepends an adjacent text node's
    /// text and removes it.
    pub fn merge_with_sibling(&mut self, key: NodeKey, target: NodeKey) -> NodeKey {
        let is_before = self.node(key).prev == Some(target);
        if !is_before && self.node(key).next != Some(target) {
            panic!("mergeWithSibling: sibling must be a previous or next sibling");
        }
        let text = self.tx(key).text.clone();
        let text_length = text.len();
        if self.get_composition_key() == Some(target) {
            self.set_composition_key(Some(key));
        }
        if let Some(sel) = self.range_selection().cloned() {
            if sel.anchor.key == target {
                self.adjust_point_offset_for_merged_sibling(
                    PointRef::Anchor,
                    is_before,
                    key,
                    target,
                    text_length,
                );
            }
            if sel.focus.key == target {
                self.adjust_point_offset_for_merged_sibling(
                    PointRef::Focus,
                    is_before,
                    key,
                    target,
                    text_length,
                );
            }
        }
        let target_text = self.tx(target).text.clone();
        let new_text = if is_before {
            format!("{target_text}{text}")
        } else {
            format!("{text}{target_text}")
        };
        self.set_text_content(key, &new_text);
        self.get_writable(key);
        self.remove(target);
        key
    }

    // -----------------------------------------------------------------------
    // Utilities from LexicalUtils
    // -----------------------------------------------------------------------

    /// $isRootOrShadowRoot.
    pub fn is_root_or_shadow_root(&self, key: Option<NodeKey>) -> bool {
        match key {
            Some(k) => k.is_root() || (self.node(k).is_element() && self.is_shadow_root(k)),
            None => false,
        }
    }

    /// $isShadowRootNode.
    pub fn is_shadow_root_node(&self, key: Option<NodeKey>) -> bool {
        key.is_some_and(|k| self.node(k).is_element() && self.is_shadow_root(k))
    }

    /// $getNearestRootOrShadowRoot.
    pub fn get_nearest_root_or_shadow_root(&self, key: NodeKey) -> NodeKey {
        let mut current = key;
        loop {
            let parent = self.get_parent_or_throw(current);
            if self.is_root_or_shadow_root(Some(parent)) {
                return parent;
            }
            current = parent;
        }
    }

    /// $isInlineElementOrDecoratorNode.
    pub fn is_inline_element_or_decorator(&self, key: NodeKey) -> bool {
        let n = self.node(key);
        (n.is_element() || n.is_decorator()) && self.is_inline(key)
    }

    /// INTERNAL_$isBlock: an element or decorator that is not inline and not
    /// a root or shadow root's container rules (Lexical's block test).
    pub fn is_block(&self, key: NodeKey) -> bool {
        let n = self.node(key);
        if n.is_decorator() && !self.is_inline(key) {
            return true;
        }
        if !n.is_element() || self.is_root_or_shadow_root(Some(key)) {
            return false;
        }
        let first = self.get_first_child(key);
        let is_leaf_element = match first {
            None => true,
            Some(f) => {
                let fnode = self.node(f);
                fnode.is_line_break() || fnode.is_text() || self.is_inline(f)
            }
        };
        !self.is_inline(key) && self.can_be_empty(key) && is_leaf_element
    }

    /// $copyNode: a copy of node with a new key, no parent and no children.
    pub fn copy_node(&mut self, key: NodeKey) -> NodeKey {
        self.copy_node_with(key, false)
    }

    /// $copyNode(node, skipReset).
    pub fn copy_node_with(&mut self, key: NodeKey, skip_reset: bool) -> NodeKey {
        let src = self.node(key).clone();
        let mut data = src.data.clone();
        if let NodeData::Element(e) = &mut data {
            e.first = None;
            e.last = None;
            e.size = 0;
        }
        let new = self.insert_new_node(src.ty, data, src.ext.clone());
        let state = src.state.as_ref().map(|s| s.writable_copy());
        self.get_writable(new).state = state;
        if !skip_reset {
            if let Some(s) = &self.node(new).state {
                s.reset_on_copy_node();
            }
            if src.ty == NodeType::ListItem
                && src.list_item().and_then(|l| l.checked) == Some(true)
                && self.list_item_get_checked(key) == Some(true)
            {
                self.list_item_set_checked(new, Some(false));
            }
        }
        if src.ty == NodeType::Code
            && let NodeExt::Code(c) = &mut self.get_writable(new).ext
        {
            c.is_syntax_highlight_supported =
                src.code().is_some_and(|x| x.is_syntax_highlight_supported);
        }
        new
    }

    /// $splitNode(node, offset): splits an element at a child offset up to the
    /// nearest root; returns the left tree (None when nothing is left) and
    /// the right tree.
    pub fn split_node(&mut self, node: NodeKey, offset: usize) -> (Option<NodeKey>, NodeKey) {
        let start = self.get_child_at_index(node, offset).unwrap_or(node);
        if self.is_root_or_shadow_root(Some(node)) {
            panic!("Can not call $splitNode() on root element");
        }
        let (left, right, _) = self.split_node_recurse(start, start);
        (Some(left), right)
    }

    fn split_node_recurse(
        &mut self,
        current: NodeKey,
        start: NodeKey,
    ) -> (NodeKey, NodeKey, NodeKey) {
        let parent = self.get_parent_or_throw(current);
        let is_parent_root = self.is_root_or_shadow_root(Some(parent));
        let to_move = if current == start && !is_parent_root {
            current
        } else {
            self.copy_node(current)
        };
        if is_parent_root {
            if !(self.node(current).is_element() && self.node(to_move).is_element()) {
                panic!("Children of a root must be ElementNode");
            }
            self.insert_after(current, to_move);
            (current, to_move, to_move)
        } else {
            let (left, right, new_parent) = self.split_node_recurse(parent, start);
            let next_siblings = self.get_next_siblings(current);
            let mut all = vec![to_move];
            all.extend(next_siblings);
            self.append(new_parent, &all);
            (left, right, to_move)
        }
    }
}

//! @lexical/utils and @lexical/selection: tree walks, parent searches,
//! block conversion ($setBlocksType), wrapping, style patching and the
//! selection style queries.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): @lexical/utils/src/index.ts,
//! @lexical/selection/src/range-selection.ts, lexical-node.ts, utils.ts,
//! lexical/src/utils/setDOMStyle.ts (getStyleObjectFromCSS),
//! lexical/src/LexicalUtils.ts ($findMatchingParent).

use std::collections::HashSet;

use super::caret::{CaretDirection, PointCaret, RootMode, SplitEdge, SplitOptions};
use super::cx::Cx;
use super::node::*;
use super::selection::{Point, PointRef, PointType, Selection};

/// One node of a depth-first walk ($dfs's DFSNode).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct DfsNode {
    /// Its depth (the root is 0).
    pub depth: i32,
    /// The node.
    pub node: NodeKey,
}

/// A CSS declaration list as an ordered map (getStyleObjectFromCSS).
pub type StyleObject = Vec<(String, String)>;

/// getStyleObjectFromCSS: the declarations of a CSS text, by property.
pub fn get_style_object_from_css(css: &str) -> StyleObject {
    let mut styles: StyleObject = Vec::new();
    if css.is_empty() {
        return styles;
    }
    let set = |styles: &mut StyleObject, p: &str, v: &str| {
        let p = rustryx_theme::authoring::js::js_trim(p).to_string();
        let v = rustryx_theme::authoring::js::js_trim(v).to_string();
        if !p.is_empty() && !v.is_empty() {
            if let Some(e) = styles.iter_mut().find(|(k, _)| *k == p) {
                e.1 = v;
            } else {
                styles.push((p, v));
            }
        }
    };
    let b: Vec<char> = css.chars().collect();
    let mut prop = String::new();
    let mut val = String::new();
    let mut quote: Option<char> = None;
    let mut in_comment = false;
    let mut escaped = false;
    let mut parsing_value = false;
    let mut depth = 0i32;
    let mut chunk: Option<usize> = None;
    let slice = |a: usize, z: usize| -> String { b[a..z].iter().collect() };
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if in_comment {
            if c == '*' && b.get(i + 1) == Some(&'/') {
                in_comment = false;
                i += 1;
            }
            i += 1;
            continue;
        }
        if escaped {
            if chunk.is_none() {
                chunk = Some(i);
            }
            escaped = false;
            i += 1;
            continue;
        }
        if let Some(q) = quote {
            if chunk.is_none() {
                chunk = Some(i);
            }
            if c == '\\' {
                escaped = true;
            } else if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if c == '/' && b.get(i + 1) == Some(&'*') {
            if let Some(s) = chunk.take() {
                if parsing_value {
                    val += &slice(s, i);
                } else {
                    prop += &slice(s, i);
                }
            }
            in_comment = true;
            i += 2;
            continue;
        }
        if c == '"' || c == '\'' {
            if chunk.is_none() {
                chunk = Some(i);
            }
            quote = Some(c);
            i += 1;
            continue;
        }
        if c == '(' {
            if chunk.is_none() {
                chunk = Some(i);
            }
            depth += 1;
            i += 1;
            continue;
        }
        if c == ')' {
            if chunk.is_none() {
                chunk = Some(i);
            }
            depth = (depth - 1).max(0);
            i += 1;
            continue;
        }
        if !parsing_value && c == ':' && depth == 0 {
            if let Some(s) = chunk.take() {
                prop += &slice(s, i);
            }
            parsing_value = true;
            i += 1;
            continue;
        }
        if c == ';' && depth == 0 {
            if let Some(s) = chunk.take() {
                if parsing_value {
                    val += &slice(s, i);
                } else {
                    prop += &slice(s, i);
                }
            }
            set(&mut styles, &prop, &val);
            prop.clear();
            val.clear();
            parsing_value = false;
            i += 1;
            continue;
        }
        if chunk.is_none() {
            chunk = Some(i);
        }
        i += 1;
    }
    if let Some(s) = chunk {
        if parsing_value {
            val += &slice(s, b.len());
        } else {
            prop += &slice(s, b.len());
        }
    }
    set(&mut styles, &prop, &val);
    styles
}

/// getCSSFromStyleObject.
pub fn get_css_from_style_object(styles: &StyleObject) -> String {
    let mut css = String::new();
    for (k, v) in styles {
        if !k.is_empty() {
            css.push_str(&format!("{k}: {v};"));
        }
    }
    css
}

/// A value $patchStyleText sets: a value, a removal, or a function of the
/// current value.
pub enum StylePatch {
    /// Set to this value.
    Value(String),
    /// Remove the property.
    Remove,
    /// Compute from the current value.
    With(StyleFn),
}

/// A function of a style property's current value.
pub type StyleFn = Box<dyn Fn(Option<&str>) -> String>;

impl Cx {
    /// $findMatchingParent(node, predicate): the node or its nearest
    /// ancestor (short of the root) the predicate accepts.
    pub fn find_matching_parent(
        &self,
        start: NodeKey,
        pred: impl Fn(&Cx, NodeKey) -> bool,
    ) -> Option<NodeKey> {
        let mut cur = Some(start);
        while let Some(c) = cur {
            if c.is_root() {
                return None;
            }
            if pred(self, c) {
                return Some(c);
            }
            cur = self.node(c).parent;
        }
        None
    }

    /// $getNearestNodeOfType(node, type).
    pub fn get_nearest_node_of_type(&self, start: NodeKey, ty: NodeType) -> Option<NodeKey> {
        let mut cur = Some(start);
        while let Some(c) = cur {
            if self.node(c).ty == ty {
                return Some(c);
            }
            cur = self.node(c).parent;
        }
        None
    }

    /// $getNearestBlockElementAncestorOrThrow.
    pub fn get_nearest_block_element_ancestor_or_throw(&self, start: NodeKey) -> NodeKey {
        match self.find_matching_parent(start, |cx, n| cx.node(n).is_element() && !cx.is_inline(n))
        {
            Some(b) if self.node(b).is_element() => b,
            _ => panic!("Expected node {start} to have closest block element node."),
        }
    }

    /// $getDepth.
    pub fn get_depth(&self, node: Option<NodeKey>) -> i32 {
        let mut depth = -1;
        let mut n = node;
        while let Some(k) = n {
            depth += 1;
            n = self.node(k).parent;
        }
        depth
    }

    /// $dfs(start, end): every node from start (the root by default) to end
    /// in document order, with depths.
    pub fn dfs(&self, start: Option<NodeKey>, end: Option<NodeKey>) -> Vec<DfsNode> {
        self.dfs_dir(CaretDirection::Next, start, end)
    }

    /// $reverseDfs.
    pub fn reverse_dfs(&self, start: Option<NodeKey>, end: Option<NodeKey>) -> Vec<DfsNode> {
        self.dfs_dir(CaretDirection::Previous, start, end)
    }

    fn end_caret(&self, start: NodeKey, dir: CaretDirection) -> Option<PointCaret> {
        self.get_adjacent_sibling_or_parent_sibling_caret(
            &PointCaret::Sibling { origin: start, dir },
            RootMode::Root,
        )
        .map(|(c, _)| c)
    }

    fn dfs_dir(
        &self,
        dir: CaretDirection,
        start: Option<NodeKey>,
        end: Option<NodeKey>,
    ) -> Vec<DfsNode> {
        let start = start.unwrap_or(NodeKey::ROOT);
        let start_caret = if self.node(start).is_element() {
            PointCaret::Child { origin: start, dir }
        } else {
            PointCaret::Sibling { origin: start, dir }
        };
        let mut depth = self.get_depth(Some(start));
        let end_caret = match end {
            Some(e) => self
                .get_adjacent_child_caret(
                    self.get_child_caret_or_self(Some(PointCaret::Sibling { origin: e, dir })),
                )
                .or_else(|| self.end_caret(e, dir)),
            None => self.end_caret(start, dir),
        };
        let mut out = Vec::new();
        let mut state = Some(start_caret);
        while let Some(s) = state {
            out.push(DfsNode {
                depth,
                node: s.origin(),
            });
            if end_caret.is_some_and(|e| s.is_same_node_caret(&e)) {
                break;
            }
            if s.is_child() {
                depth += 1;
            }
            match self.get_adjacent_sibling_or_parent_sibling_caret(&s, RootMode::Root) {
                Some((n, d)) if !end_caret.is_some_and(|e| n.is_same_node_caret(&e)) => {
                    depth += d;
                    state = Some(n);
                }
                _ => break,
            }
        }
        out
    }

    /// $getNextSiblingOrParentSibling.
    pub fn get_next_sibling_or_parent_sibling(&self, node: NodeKey) -> Option<(NodeKey, i32)> {
        self.get_adjacent_sibling_or_parent_sibling_caret(
            &PointCaret::Sibling {
                origin: node,
                dir: CaretDirection::Next,
            },
            RootMode::Root,
        )
        .map(|(c, d)| (c.origin(), d))
    }

    /// $getNextRightPreorderNode.
    pub fn get_next_right_preorder_node(&self, start: NodeKey) -> Option<NodeKey> {
        let c = self
            .get_child_caret_or_self(Some(PointCaret::Sibling {
                origin: start,
                dir: CaretDirection::Previous,
            }))
            .expect("caret");
        self.get_adjacent_sibling_or_parent_sibling_caret(&c, RootMode::Root)
            .map(|(c, _)| c.origin())
    }

    /// $wrapNodeInElement(node, createElement).
    pub fn wrap_node_in_element(&mut self, node: NodeKey, element: NodeKey) -> NodeKey {
        self.replace(node, element, false);
        self.append(element, &[node]);
        element
    }

    /// $insertFirst(parent, node).
    pub fn insert_first(&mut self, parent: NodeKey, node: NodeKey) {
        self.caret_insert(
            &PointCaret::Child {
                origin: parent,
                dir: CaretDirection::Next,
            },
            node,
        );
    }

    /// $unwrapNode: replaces an element with its children.
    pub fn unwrap_node(&mut self, node: NodeKey) {
        let c = self.rewind_sibling_caret(&PointCaret::Sibling {
            origin: node,
            dir: CaretDirection::Next,
        });
        let children = self.get_children(node);
        self.caret_splice(&c, 1, &children, CaretDirection::Next);
    }

    /// $hasContentAfter(caret).
    pub fn has_content_after(&self, caret: &PointCaret) -> bool {
        self.is_extendable_text_point_caret(caret)
            || self
                .get_adjacent_sibling_or_parent_sibling_caret(
                    &if caret.is_text() {
                        caret.sibling_caret()
                    } else {
                        *caret
                    },
                    RootMode::ShadowRoot,
                )
                .is_some()
    }

    /// $insertNodeToNearestRoot(node): inserts a block at the selection,
    /// splitting blocks up to the nearest root, and puts the caret after it.
    pub fn insert_node_to_nearest_root(&mut self, node: NodeKey) -> NodeKey {
        let selection = self
            .get_selection()
            .cloned()
            .or_else(|| self.get_previous_selection());
        let initial = match &selection {
            Some(Selection::Range(r)) => self.caret_from_point(&r.focus, CaretDirection::Next),
            other => {
                let mut c = None;
                if let Some(s) = other {
                    let nodes = self.selection_nodes_of(s);
                    if let Some(&last) = nodes.last() {
                        c = Some(PointCaret::Sibling {
                            origin: last,
                            dir: CaretDirection::Next,
                        });
                    }
                }
                match c {
                    Some(c) => c,
                    None => {
                        let p = self.create_paragraph_node();
                        let flipped = self.get_flipped(&PointCaret::Child {
                            origin: NodeKey::ROOT,
                            dir: CaretDirection::Previous,
                        });
                        self.caret_insert(&flipped, p);
                        flipped
                    }
                }
            }
        };
        let opts = if self.has_content_after(&initial) {
            fn not_last(_: &Cx, _: NodeKey, e: SplitEdge) -> bool {
                e != SplitEdge::Last
            }
            SplitOptions {
                should_split: not_last,
                ..SplitOptions::default()
            }
        } else {
            SplitOptions::default()
        };
        let insert_caret = self.insert_node_to_nearest_root_at_caret(node, &initial, &opts);
        let adjacent = self.get_adjacent_child_caret(Some(insert_caret));
        let selection_caret = match adjacent {
            Some(a) if a.is_child() => self.normalize_caret(a),
            _ => insert_caret,
        };
        let r = self.get_collapsed_caret_range(selection_caret);
        self.set_selection_from_caret_range(&r);
        node
    }

    /// $insertNodeIntoLeaf(node).
    pub fn insert_node_into_leaf(&mut self, node: NodeKey) {
        let Some(sel) = self.range_selection().cloned() else {
            if self.get_selection().is_some() {
                self.selection_insert_nodes(&[node]);
            }
            return;
        };
        let range = self.caret_range_from_selection(&sel);
        let removed = self.remove_text_from_caret_range(&range, false);
        let mut insert = self
            .get_caret_range_in_direction(&removed, CaretDirection::Next)
            .anchor;
        if insert.is_text() {
            match self.split_at_point_caret_next(&insert, &SplitOptions::default()) {
                Some(n) => insert = n,
                None => return,
            }
        }
        let focus = self.get_flipped(&insert);
        self.caret_insert(&focus, node);
        let r = self.get_caret_range(focus, focus);
        self.set_selection_from_caret_range(&r);
    }

    /// $handleIndentAndOutdent(indentOrOutdent): applies f to each block of
    /// the selection that can indent; true when any did.
    pub fn handle_indent_and_outdent(&mut self, f: &dyn Fn(&mut Cx, NodeKey)) -> bool {
        let Some(sel) = self.range_selection().cloned() else {
            return false;
        };
        let mut handled: Vec<NodeKey> = Vec::new();
        for node in self.selection_nodes_of(&Selection::Range(sel)) {
            if handled.contains(&node) || !self.has_node(node) {
                continue;
            }
            let Some(block) = self
                .find_matching_parent(node, |cx, n| cx.node(n).is_element() && !cx.is_inline(n))
            else {
                continue;
            };
            if self.can_indent(block) && !handled.contains(&block) {
                handled.push(block);
                f(self, block);
            }
        }
        !handled.is_empty()
    }

    /// $isAtEdgeOfElement(point, element, direction).
    pub fn is_at_edge_of_element(
        &self,
        point: &Point,
        element: NodeKey,
        dir: CaretDirection,
    ) -> bool {
        let mut caret = Some(self.caret_from_point(point, dir));
        if caret.is_some_and(|c| self.is_extendable_text_point_caret(&c)) {
            return false;
        }
        while let Some(c) = caret {
            let parent = self.get_parent_at_caret(&c);
            match parent {
                None => return false,
                Some(_) if self.get_node_at_caret(&c).is_some() => return false,
                Some(p) if p == element => return true,
                _ => {}
            }
            caret = self.get_parent_caret(&c, RootMode::Root);
        }
        false
    }

    /// $isAtStartOfNode.
    pub fn is_at_start_of_node(&self, point: &Point, node: NodeKey) -> bool {
        self.is_at_edge_of_element(point, node, CaretDirection::Previous)
    }

    /// $isAtEndOfNode.
    pub fn is_at_end_of_node(&self, point: &Point, node: NodeKey) -> bool {
        self.is_at_edge_of_element(point, node, CaretDirection::Next)
    }

    /// $isAtNodeEnd(point).
    pub fn is_at_node_end(&self, point: &Point) -> bool {
        if point.ty == PointType::Text {
            return point.offset == self.get_text_content_size(point.key);
        }
        point.offset == self.get_children_size(point.key)
    }

    /// $onEscapeUp(isContainer, event): a paragraph before a container the
    /// caret sits at the start of (when it is its parent's first child).
    pub fn on_escape_up(&mut self, is_container: &dyn Fn(&Cx, NodeKey) -> bool) -> bool {
        let Some(sel) = self.range_selection().cloned() else {
            return false;
        };
        if !sel.is_collapsed() {
            return false;
        }
        if let Some(c) = self.find_matching_parent(sel.anchor.key, |cx, n| is_container(cx, n))
            && let Some(parent) = self.node(c).parent
            && self.get_first_child(parent) == Some(c)
            && self.is_at_start_of_node(&sel.anchor, c)
        {
            let p = self.create_paragraph_node();
            self.insert_before(c, p);
            self.select_end(p);
            return true;
        }
        false
    }

    /// $onEscapeDown(isContainer, event): a paragraph after a container the
    /// caret sits at the end of (when it is its parent's last child).
    pub fn on_escape_down(&mut self, is_container: &dyn Fn(&Cx, NodeKey) -> bool) -> bool {
        let Some(sel) = self.range_selection().cloned() else {
            return false;
        };
        if !sel.is_collapsed() {
            return false;
        }
        if let Some(c) = self.find_matching_parent(sel.anchor.key, |cx, n| is_container(cx, n))
            && let Some(parent) = self.node(c).parent
            && self.get_last_child(parent) == Some(c)
            && self.is_at_end_of_node(&sel.anchor, c)
        {
            let p = self.create_paragraph_node();
            self.insert_after(c, p);
            self.select_end(p);
            return true;
        }
        false
    }

    /// $restoreEditorState(editor, state): the update's state becomes a copy
    /// of state.
    pub fn restore_editor_state(&mut self, state: &super::editor_state::EditorState) {
        self.state.nodes = state.nodes.clone();
        for n in state.nodes.iter() {
            if n.is_element() {
                self.w.dirty_elements.set(n.key, true);
            } else {
                self.w.dirty_leaves.insert(n.key);
            }
        }
        self.w.dirty_type = super::cx::DirtyType::FullReconcile;
        let sel = state.selection.as_ref().map(Selection::clone_clean);
        self.set_selection(sel);
    }

    // -----------------------------------------------------------------------
    // @lexical/selection
    // -----------------------------------------------------------------------

    /// $copyBlockFormatIndent(src, dest).
    pub fn copy_block_format_indent(&mut self, src: NodeKey, dest: NodeKey) {
        let f = self.get_format_type(src);
        let i = self.get_indent(src);
        if f != self.get_format_type(dest) {
            self.element_set_format(dest, f);
        }
        if i != self.get_indent(dest) {
            self.set_indent(dest, i);
        }
    }

    fn is_point_at_block_edge(&self, point: &Point, block: NodeKey, dir: CaretDirection) -> bool {
        if self.node(point.key).is_element() && self.is_empty(point.key) {
            return false;
        }
        self.is_at_edge_of_element(point, block, dir)
    }

    /// $setBlocksType(selection, createElement): each block the selection
    /// touches is replaced by a new element (keeping its children, format
    /// and indent).
    pub fn set_blocks_type(&mut self, create: &dyn Fn(&mut Cx) -> NodeKey) {
        self.set_blocks_type_with(create, &|cx, src, dest| {
            cx.copy_block_format_indent(src, dest)
        });
    }

    /// $setBlocksType with an $afterCreateElement callback.
    pub fn set_blocks_type_with(
        &mut self,
        create: &dyn Fn(&mut Cx) -> NodeKey,
        after: &dyn Fn(&mut Cx, NodeKey, NodeKey),
    ) {
        let Some(sel) = self.get_selection().cloned() else {
            return;
        };
        let points = sel.start_end_points();
        let mut skip_focus = false;
        let mut focus_block = None;
        let mut blocks: Vec<NodeKey> = Vec::new();
        let add = |blocks: &mut Vec<NodeKey>, k: NodeKey| {
            if !blocks.contains(&k) {
                blocks.push(k);
            }
        };
        if let Some((anchor, focus)) = points {
            let ab = self.find_matching_parent(anchor.key, |cx, n| cx.is_block(n));
            focus_block = self.find_matching_parent(focus.key, |cx, n| cx.is_block(n));
            let dir = if self.selection_is_backward() {
                CaretDirection::Previous
            } else {
                CaretDirection::Next
            };
            skip_focus = focus_block.is_some_and(|fb| {
                self.node(fb).is_element()
                    && Some(fb) != ab
                    && self.is_point_at_block_edge(&focus, fb, dir.flip())
            });
            if let Some(a) = ab.filter(|a| self.node(*a).is_element()) {
                add(&mut blocks, a);
            }
            if let Some(f) = focus_block.filter(|f| self.node(*f).is_element())
                && !skip_focus
            {
                add(&mut blocks, f);
            }
        }
        for node in self.selection_nodes_of(&sel) {
            if self.node(node).is_element() && self.is_block(node) {
                if skip_focus && Some(node) == focus_block {
                    continue;
                }
                add(&mut blocks, node);
            } else if points.is_none()
                && let Some(b) = self
                    .find_matching_parent(node, |cx, n| cx.is_block(n))
                    .filter(|b| self.node(*b).is_element())
            {
                add(&mut blocks, b);
            }
        }
        for prev in blocks {
            let element = create(self);
            after(self, prev, element);
            self.replace(prev, element, true);
        }
    }

    /// $removeParentEmptyElements.
    pub fn remove_parent_empty_elements(&mut self, start: NodeKey) {
        let mut node = Some(start);
        while let Some(n) = node {
            if self.is_root_or_shadow_root(Some(n)) {
                break;
            }
            let parent = self.node(n).parent;
            if self.get_children_size(n) == 0 {
                self.remove_with(n, true);
            }
            node = parent;
        }
    }

    /// $wrapNodes(selection, createElement, wrappingElement).
    pub fn wrap_nodes(&mut self, create: &dyn Fn(&mut Cx) -> NodeKey, wrapping: Option<NodeKey>) {
        let Some(sel) = self.get_selection().cloned() else {
            return;
        };
        let anchor = sel.start_end_points().map(|(a, _)| a);
        let nodes = self.selection_nodes_of(&sel);
        if let Some(a) = anchor
            && (nodes.is_empty()
                || (nodes.len() == 1
                    && a.ty == PointType::Element
                    && self.get_children_size(a.key) == 0))
        {
            let target = if a.ty == PointType::Text {
                self.get_parent_or_throw(a.key)
            } else {
                a.key
            };
            let children = self.get_children(target);
            let mut element = create(self);
            let f = self.get_format_type(target);
            self.element_set_format(element, f);
            let i = self.get_indent(target);
            self.set_indent(element, i);
            for c in children {
                self.append(element, &[c]);
            }
            if let Some(w) = wrapping {
                self.append(w, &[element]);
                element = w;
            }
            self.replace(target, element, false);
            return;
        }
        let mut top: Option<NodeKey> = None;
        let mut descendants: Vec<NodeKey> = Vec::new();
        for node in nodes {
            if self.is_root_or_shadow_root(Some(node)) {
                let d = std::mem::take(&mut descendants);
                self.wrap_nodes_impl(&d, create, wrapping);
                top = Some(node);
            } else if top.is_none_or(|t| self.has_ancestor(node, t)) {
                descendants.push(node);
            } else {
                let d = std::mem::take(&mut descendants);
                self.wrap_nodes_impl(&d, create, wrapping);
                descendants = vec![node];
            }
        }
        let d = std::mem::take(&mut descendants);
        self.wrap_nodes_impl(&d, create, wrapping);
    }

    fn wrap_nodes_impl(
        &mut self,
        nodes: &[NodeKey],
        create: &dyn Fn(&mut Cx) -> NodeKey,
        wrapping: Option<NodeKey>,
    ) {
        if nodes.is_empty() {
            return;
        }
        let first = nodes[0];
        let first_block = if self.node(first).is_element() {
            first
        } else {
            self.get_parent_or_throw(first)
        };
        let mut target = if self.is_inline(first_block) {
            self.get_parent_or_throw(first_block)
        } else {
            first_block
        };
        let mut target_is_prev = false;
        loop {
            if let Some(prev) = self.node(target).prev {
                target = prev;
                target_is_prev = true;
                break;
            }
            target = self.get_parent_or_throw(target);
            if self.is_root_or_shadow_root(Some(target)) {
                break;
            }
        }
        let empty: HashSet<NodeKey> = nodes
            .iter()
            .copied()
            .filter(|n| self.node(*n).is_element() && self.get_children_size(*n) == 0)
            .collect();
        let mut mapping: std::collections::HashMap<NodeKey, NodeKey> =
            std::collections::HashMap::new();
        let mut elements: Vec<NodeKey> = Vec::new();
        let mut moved: HashSet<NodeKey> = HashSet::new();
        for &node in nodes {
            if !self.has_node(node) {
                continue;
            }
            let mut parent = self.node(node).parent;
            if let Some(p) = parent
                && self.is_inline(p)
            {
                parent = self.node(p).parent;
            }
            if let Some(p) = parent
                && self.node(node).is_leaf()
                && !moved.contains(&node)
            {
                if let std::collections::hash_map::Entry::Vacant(e) = mapping.entry(p) {
                    let target_element = create(self);
                    let f = self.get_format_type(p);
                    self.element_set_format(target_element, f);
                    let i = self.get_indent(p);
                    self.set_indent(target_element, i);
                    elements.push(target_element);
                    e.insert(target_element);
                    let children = self.get_children(p);
                    let size = self.get_children_size(target_element);
                    self.splice(target_element, size, 0, &children);
                    for c in &children {
                        moved.insert(*c);
                        if self.node(*c).is_element() {
                            for k in self.get_children(*c) {
                                moved.insert(k);
                            }
                        }
                    }
                    self.remove_parent_empty_elements(p);
                }
            } else if empty.contains(&node) {
                let target_element = create(self);
                let f = self.get_format_type(node);
                self.element_set_format(target_element, f);
                let i = self.get_indent(node);
                self.set_indent(target_element, i);
                elements.push(target_element);
                self.remove_with(node, true);
            }
        }
        if let Some(w) = wrapping {
            for &e in &elements {
                self.append(w, &[e]);
            }
        }
        let mut last_element = None;
        if self.is_root_or_shadow_root(Some(target)) {
            if target_is_prev {
                match wrapping {
                    Some(w) => {
                        self.insert_after(target, w);
                    }
                    None => {
                        for &e in elements.iter().rev() {
                            self.insert_after(target, e);
                        }
                    }
                }
            } else {
                let root_target = target;
                let first_child = self.get_first_child(root_target);
                match first_child {
                    None => match wrapping {
                        Some(w) => self.append(root_target, &[w]),
                        None => {
                            for &e in &elements {
                                self.append(root_target, &[e]);
                                last_element = Some(e);
                            }
                        }
                    },
                    Some(fc) => match wrapping {
                        Some(w) => {
                            self.insert_before(fc, w);
                        }
                        None => {
                            for &e in &elements {
                                self.insert_before(fc, e);
                                last_element = Some(e);
                            }
                        }
                    },
                }
            }
        } else {
            match wrapping {
                Some(w) => {
                    self.insert_after(target, w);
                }
                None => {
                    for &e in elements.iter().rev() {
                        self.insert_after(target, e);
                        last_element = Some(e);
                    }
                }
            }
        }
        let prev = self.get_previous_selection();
        if let Some(Selection::Range(p)) = &prev
            && self.has_node(p.anchor.key)
            && self.is_attached(p.anchor.key)
            && self.has_node(p.focus.key)
            && self.is_attached(p.focus.key)
        {
            self.set_selection(Some(Selection::Range(p.clone_clean())));
        } else if let Some(l) = last_element {
            self.select_end(l);
        } else if let Some(s) = self.get_selection_mut() {
            s.set_dirty(true);
        }
    }

    /// The text direction the selection's block has (the view's computed
    /// direction in Lexical; here the nearest block's dir).
    pub fn is_parent_element_rtl(&self) -> bool {
        let Some(sel) = self.range_selection() else {
            return false;
        };
        self.is_parent_rtl(sel.anchor.key)
    }

    /// $isParentRTL(node): the nearest element's direction is rtl.
    pub fn is_parent_rtl(&self, node: NodeKey) -> bool {
        let mut n = if self.node(node).is_element() {
            Some(node)
        } else {
            self.node(node).parent
        };
        while let Some(k) = n {
            if let Some(d) = self.node(k).element().and_then(|e| e.dir) {
                return d == Direction::Rtl;
            }
            n = self.node(k).parent;
        }
        false
    }

    /// $shouldOverrideDefaultCharacterSelection(selection, isBackward).
    pub fn should_override_default_character_selection(&self, is_backward: bool) -> bool {
        let Some(sel) = self.range_selection() else {
            return false;
        };
        let mut backward = is_backward;
        if self.is_parent_element_rtl() {
            backward = !backward;
        }
        let dir = if backward {
            CaretDirection::Previous
        } else {
            CaretDirection::Next
        };
        let focus_caret = self.caret_from_point(&sel.focus, dir);
        if self.is_extendable_text_point_caret(&focus_caret) {
            return false;
        }
        if let PointCaret::Text { origin, .. } = focus_caret
            && self.node(origin).ty != NodeType::Tab
            && self.is_unmergeable(origin)
            && let Some(s) = self.get_node_at_caret(&focus_caret)
            && self.node(s).is_text()
            && self.node(s).ty != NodeType::Tab
        {
            return true;
        }
        let range = self.extend_caret_to_range(focus_caret);
        let mut it = self.iter_node_carets(&range, RootMode::Root);
        while let Some(c) = it.next(self) {
            if c.is_child() {
                return !self.is_inline(c.origin());
            } else if self.node(c.origin()).is_element() {
                continue;
            } else if self.node(c.origin()).is_decorator() {
                return true;
            }
            break;
        }
        false
    }

    /// $moveCharacter(selection, isHoldingShift, isBackward).
    pub fn move_character(&mut self, is_holding_shift: bool, is_backward: bool) {
        let backward = if self.is_parent_element_rtl() {
            !is_backward
        } else {
            is_backward
        };
        let alter = if is_holding_shift {
            super::range_ops::Alter::Extend
        } else {
            super::range_ops::Alter::Move
        };
        self.selection_modify(alter, backward, super::range_ops::Granularity::Character);
    }

    /// $getSelectionStyleValueForProperty(selection, property, default).
    pub fn get_selection_style_value_for_property(&self, property: &str, default: &str) -> String {
        let Some(sel) = self.get_selection() else {
            return default.to_string();
        };
        let mut value: Option<String> = None;
        let nodes = self.selection_nodes_of(sel);
        let mut start_node = None;
        let mut end_node = None;
        if let Selection::Range(r) = sel {
            if r.is_collapsed() && !r.style.is_empty() {
                let obj = get_style_object_from_css(&r.style);
                if let Some((_, v)) = obj.iter().find(|(k, _)| k == property) {
                    return v.clone();
                }
            }
            let backward = self.is_backward_of(r);
            let first = if backward { r.focus.key } else { r.anchor.key };
            let last = if backward { r.anchor.key } else { r.focus.key };
            let so = if backward {
                r.focus.offset
            } else {
                r.anchor.offset
            };
            let eo = if backward {
                r.anchor.offset
            } else {
                r.focus.offset
            };
            if self.node(first).is_text() && so == self.get_text_content_size(first) {
                start_node = Some(first);
            }
            if eo == 0 {
                end_node = Some(last);
            }
        }
        for (i, &n) in nodes.iter().enumerate() {
            let skip = if i == 0 { start_node } else { end_node };
            if self.node(n).is_text() && Some(n) != skip {
                let obj = get_style_object_from_css(self.text_get_style(n));
                let v = obj
                    .iter()
                    .find(|(k, _)| k == property)
                    .map_or(default.to_string(), |(_, v)| v.clone());
                match &value {
                    None => value = Some(v),
                    Some(cur) if *cur != v => {
                        value = Some(String::new());
                        break;
                    }
                    _ => {}
                }
            }
        }
        value.unwrap_or_else(|| default.to_string())
    }

    fn patch_style_of(&mut self, target: StyleTarget, patch: &[(String, StylePatch)]) {
        let prev = match target {
            StyleTarget::Selection => self
                .range_selection()
                .map(|r| r.style.clone())
                .unwrap_or_default(),
            StyleTarget::Text(k) => self.text_get_style(k).to_string(),
            StyleTarget::Element(k) => self.get_element_text_style(k).to_string(),
        };
        let prev_obj = get_style_object_from_css(&prev);
        let mut styles = prev_obj.clone();
        for (k, v) in patch {
            match v {
                StylePatch::Value(s) => {
                    if let Some(e) = styles.iter_mut().find(|(x, _)| x == k) {
                        e.1 = s.clone();
                    } else {
                        styles.push((k.clone(), s.clone()));
                    }
                }
                StylePatch::Remove => styles.retain(|(x, _)| x != k),
                StylePatch::With(f) => {
                    let cur = prev_obj
                        .iter()
                        .find(|(x, _)| x == k)
                        .map(|(_, v)| v.as_str());
                    let s = f(cur);
                    if let Some(e) = styles.iter_mut().find(|(x, _)| x == k) {
                        e.1 = s;
                    } else {
                        styles.push((k.clone(), s));
                    }
                }
            }
        }
        let css = get_css_from_style_object(&styles);
        match target {
            StyleTarget::Selection => {
                if let Some(r) = self.range_selection_mut() {
                    r.set_style(&css);
                }
            }
            StyleTarget::Text(k) => self.text_set_style(k, &css),
            StyleTarget::Element(k) => self.element_set_text_style(k, &css),
        }
    }

    /// $patchStyleText(selection, patch): sets, removes or computes CSS
    /// properties on the selected text (and the caret's style).
    pub fn patch_style_text(&mut self, patch: &[(String, StylePatch)]) {
        let mut patched: HashSet<NodeKey> = HashSet::new();
        if let Some(r) = self.range_selection().cloned()
            && r.is_collapsed()
        {
            self.patch_style_of(StyleTarget::Selection, patch);
            let empty = r.anchor.key;
            if self.node(empty).is_element() && self.is_empty(empty) {
                patched.insert(empty);
                self.patch_style_of(StyleTarget::Element(empty), patch);
            }
        }
        for t in self.selected_text_nodes_split() {
            self.patch_style_of(StyleTarget::Text(t), patch);
        }
        let nodes = self.selection_get_nodes();
        for n in nodes {
            if !self.has_node(n)
                || !self.node(n).is_element()
                || !self.can_be_empty(n)
                || self.get_children_size(n) != 0
            {
                continue;
            }
            if !patched.insert(n) {
                continue;
            }
            self.patch_style_of(StyleTarget::Element(n), patch);
        }
    }

    /// $forEachSelectedTextNode's node list: the selected text nodes, split
    /// to the selection.
    pub fn selected_text_nodes_split(&mut self) -> Vec<NodeKey> {
        let Some(sel) = self.get_selection().cloned() else {
            return Vec::new();
        };
        let mut sliced: Vec<(NodeKey, (usize, usize))> = Vec::new();
        if let Selection::Range(r) = &sel {
            let range = self.caret_range_from_selection(r);
            for s in self.get_text_slices(&range).into_iter().flatten() {
                sliced.push((s.caret.origin(), s.indices()));
            }
        }
        let mut out = Vec::new();
        for node in self.selection_nodes_of(&sel) {
            if !(self.node(node).is_text() && self.can_have_format(node)) {
                continue;
            }
            let (s, e) = sliced
                .iter()
                .find(|(k, _)| *k == node)
                .map(|(_, i)| *i)
                .unwrap_or((0, self.get_text_content_size(node)));
            if s == e {
                continue;
            }
            if self.is_token_or_segmented(node) || (s == 0 && e == self.get_text_content_size(node))
            {
                out.push(node);
            } else {
                let split = self.split_text(node, &[s, e]);
                out.push(split[if s == 0 { 0 } else { 1 }]);
            }
        }
        if let Some(r) = self.range_selection().cloned()
            && r.anchor.ty == PointType::Text
            && r.focus.ty == PointType::Text
            && r.anchor.key == r.focus.key
        {
            self.ensure_forward_range_selection();
        }
        out
    }

    /// $ensureForwardRangeSelection.
    pub fn ensure_forward_range_selection(&mut self) {
        if self.selection_is_backward()
            && let Some(r) = self.range_selection().cloned()
        {
            self.set_selection_point(PointRef::Anchor, r.focus.key, r.focus.offset, r.focus.ty);
            self.set_selection_point(PointRef::Focus, r.anchor.key, r.anchor.offset, r.anchor.ty);
        }
    }
}

#[derive(Copy, Clone)]
enum StyleTarget {
    Selection,
    Text(NodeKey),
    Element(NodeKey),
}

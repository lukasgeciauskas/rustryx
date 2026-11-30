//! Selections: RangeSelection (anchor and focus points), NodeSelection,
//! TableSelection, and the helpers that keep them valid as the tree changes.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): lexical/src/LexicalSelection.ts
//! (Point, RangeSelection, NodeSelection, $getSelection, $setSelection,
//! moveSelectionPointToSibling, $updateElementSelectionOnCreateDeleteNode,
//! adjustPointOffsetForMergedSibling, $internalMakeRangeSelection, ...),
//! @lexical/table/src/LexicalTableSelection.ts (TableSelection's data).

use super::cx::Cx;
use super::node::*;

/// Whether a point is in a text node (an offset into its text) or in an
/// element (an index among its children).
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum PointType {
    /// 'text'
    Text,
    /// 'element'
    Element,
}

impl PointType {
    /// 'text' or 'element'.
    pub fn name(self) -> &'static str {
        match self {
            PointType::Text => "text",
            PointType::Element => "element",
        }
    }
}

/// A selection point: a node key, an offset (UTF-8 bytes in a text node,
/// child index in an element) and its type.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub struct Point {
    /// The node.
    pub key: NodeKey,
    /// The offset.
    pub offset: usize,
    /// The type.
    pub ty: PointType,
}

impl Point {
    /// $createPoint.
    pub fn new(key: NodeKey, offset: usize, ty: PointType) -> Self {
        Self { key, offset, ty }
    }

    /// A text point.
    pub fn text(key: NodeKey, offset: usize) -> Self {
        Self::new(key, offset, PointType::Text)
    }

    /// An element point.
    pub fn element(key: NodeKey, offset: usize) -> Self {
        Self::new(key, offset, PointType::Element)
    }

    /// Point.is.
    pub fn is(&self, other: &Point) -> bool {
        self == other
    }
}

thread_local! {
    static SELECTION_IDS: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
}

fn next_selection_id() -> u64 {
    SELECTION_IDS.with(|c| {
        let v = c.get();
        c.set(v + 1);
        v
    })
}

/// A range selection: anchor, focus, and the format and style typed text
/// takes at a collapsed caret.
#[derive(Clone, Debug)]
pub struct RangeSelection {
    /// The anchor.
    pub anchor: Point,
    /// The focus.
    pub focus: Point,
    /// The caret's text format.
    pub format: u32,
    /// The caret's text style.
    pub style: String,
    /// Whether it changed in this update.
    pub dirty: bool,
    /// The selection object's identity (a JavaScript object's), kept by
    /// Rust clones and renewed by clone_clean (Lexical's clone()).
    pub(crate) id: u64,
}

impl PartialEq for RangeSelection {
    fn eq(&self, other: &Self) -> bool {
        self.anchor == other.anchor
            && self.focus == other.focus
            && self.format == other.format
            && self.style == other.style
            && self.dirty == other.dirty
    }
}

impl RangeSelection {
    /// A selection from its points (format 0, style '').
    pub fn new(anchor: Point, focus: Point) -> Self {
        Self {
            anchor,
            focus,
            format: 0,
            style: String::new(),
            dirty: false,
            id: next_selection_id(),
        }
    }

    /// isCollapsed.
    pub fn is_collapsed(&self) -> bool {
        self.anchor == self.focus
    }

    /// is: same points, format and style.
    pub fn is(&self, other: &RangeSelection) -> bool {
        self.anchor == other.anchor
            && self.focus == other.focus
            && self.format == other.format
            && self.style == other.style
    }

    /// toggleFormat.
    pub fn toggle_format(&mut self, format: TextFormatType) {
        self.format = toggle_text_format_type(self.format, format, None);
        self.dirty = true;
    }

    /// setFormat.
    pub fn set_format(&mut self, format: u32) {
        self.format = format;
        self.dirty = true;
    }

    /// setStyle.
    pub fn set_style(&mut self, style: &str) {
        self.style = style.to_string();
        self.dirty = true;
    }

    /// hasFormat.
    pub fn has_format(&self, ty: TextFormatType) -> bool {
        self.format & ty.bit() != 0
    }

    /// Sets the anchor (Point.set on the anchor; marks the selection dirty).
    pub fn set_anchor(&mut self, key: NodeKey, offset: usize, ty: PointType) {
        self.anchor = Point::new(key, offset, ty);
        self.dirty = true;
    }

    /// Sets the focus (Point.set on the focus; marks the selection dirty).
    pub fn set_focus(&mut self, key: NodeKey, offset: usize, ty: PointType) {
        self.focus = Point::new(key, offset, ty);
        self.dirty = true;
    }

    /// getStartEndPoints.
    pub fn start_end_points(&self) -> (Point, Point) {
        (self.anchor, self.focus)
    }

    /// clone(): a new selection object with the same points, not dirty.
    #[must_use]
    pub fn clone_clean(&self) -> Self {
        Self {
            anchor: self.anchor,
            focus: self.focus,
            format: self.format,
            style: self.style.clone(),
            dirty: false,
            id: next_selection_id(),
        }
    }
}

/// A node selection: a set of selected nodes (decorators, typically).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct NodeSelection {
    pub(crate) nodes: Vec<NodeKey>,
    /// Whether it changed in this update.
    pub dirty: bool,
}

impl NodeSelection {
    /// $createNodeSelection.
    pub fn new() -> Self {
        Self::default()
    }

    /// add.
    pub fn add(&mut self, key: NodeKey) {
        self.dirty = true;
        if !self.nodes.contains(&key) {
            self.nodes.push(key);
        }
    }

    /// delete.
    pub fn delete(&mut self, key: NodeKey) {
        self.dirty = true;
        self.nodes.retain(|k| *k != key);
    }

    /// clear.
    pub fn clear(&mut self) {
        self.dirty = true;
        self.nodes.clear();
    }

    /// has.
    pub fn has(&self, key: NodeKey) -> bool {
        self.nodes.contains(&key)
    }

    /// The selected keys, in the order they were added.
    pub fn keys(&self) -> &[NodeKey] {
        &self.nodes
    }

    /// is: the same set of keys.
    pub fn is(&self, other: &NodeSelection) -> bool {
        self.nodes.len() == other.nodes.len() && self.nodes.iter().all(|k| other.nodes.contains(k))
    }
}

/// A table selection: a rectangle of cells, from the anchor cell to the focus
/// cell, in one table.
#[derive(Clone, Debug, PartialEq)]
pub struct TableSelection {
    /// The table.
    pub table_key: NodeKey,
    /// The anchor cell (an element point).
    pub anchor: Point,
    /// The focus cell (an element point).
    pub focus: Point,
    /// Whether it changed in this update.
    pub dirty: bool,
}

impl TableSelection {
    /// $createTableSelection: an empty one at the root.
    pub fn new() -> Self {
        Self {
            table_key: NodeKey::ROOT,
            anchor: Point::element(NodeKey::ROOT, 0),
            focus: Point::element(NodeKey::ROOT, 0),
            dirty: false,
        }
    }

    /// set(tableKey, anchorCellKey, focusCellKey).
    pub fn set(&mut self, table_key: NodeKey, anchor_cell: NodeKey, focus_cell: NodeKey) {
        self.dirty = self.dirty
            || table_key != self.table_key
            || anchor_cell != self.anchor.key
            || focus_cell != self.focus.key;
        self.table_key = table_key;
        self.anchor.key = anchor_cell;
        self.focus.key = focus_cell;
    }

    /// is.
    pub fn is(&self, other: &TableSelection) -> bool {
        self.table_key == other.table_key
            && self.anchor == other.anchor
            && self.focus == other.focus
    }
}

impl Default for TableSelection {
    fn default() -> Self {
        Self::new()
    }
}

/// Any selection (Lexical's BaseSelection).
#[derive(Clone, Debug, PartialEq)]
pub enum Selection {
    /// $isRangeSelection.
    Range(RangeSelection),
    /// $isNodeSelection.
    Node(NodeSelection),
    /// $isTableSelection.
    Table(TableSelection),
}

impl Selection {
    /// The range selection, if it is one.
    pub fn as_range(&self) -> Option<&RangeSelection> {
        match self {
            Selection::Range(r) => Some(r),
            _ => None,
        }
    }

    /// The range selection, writable.
    pub fn as_range_mut(&mut self) -> Option<&mut RangeSelection> {
        match self {
            Selection::Range(r) => Some(r),
            _ => None,
        }
    }

    /// The node selection, if it is one.
    pub fn as_node(&self) -> Option<&NodeSelection> {
        match self {
            Selection::Node(n) => Some(n),
            _ => None,
        }
    }

    /// The node selection, writable.
    pub fn as_node_mut(&mut self) -> Option<&mut NodeSelection> {
        match self {
            Selection::Node(n) => Some(n),
            _ => None,
        }
    }

    /// The table selection, if it is one.
    pub fn as_table(&self) -> Option<&TableSelection> {
        match self {
            Selection::Table(t) => Some(t),
            _ => None,
        }
    }

    /// The table selection, writable.
    pub fn as_table_mut(&mut self) -> Option<&mut TableSelection> {
        match self {
            Selection::Table(t) => Some(t),
            _ => None,
        }
    }

    /// dirty.
    pub fn is_dirty(&self) -> bool {
        match self {
            Selection::Range(r) => r.dirty,
            Selection::Node(n) => n.dirty,
            Selection::Table(t) => t.dirty,
        }
    }

    /// Sets dirty.
    pub fn set_dirty(&mut self, dirty: bool) {
        match self {
            Selection::Range(r) => r.dirty = dirty,
            Selection::Node(n) => n.dirty = dirty,
            Selection::Table(t) => t.dirty = dirty,
        }
    }

    /// is: equal selections of the same kind.
    pub fn is(&self, other: Option<&Selection>) -> bool {
        match (self, other) {
            (Selection::Range(a), Some(Selection::Range(b))) => a.is(b),
            (Selection::Node(a), Some(Selection::Node(b))) => a.is(b),
            (Selection::Table(a), Some(Selection::Table(b))) => a.is(b),
            _ => false,
        }
    }

    /// isCollapsed (only range selections can be).
    pub fn is_collapsed(&self) -> bool {
        match self {
            Selection::Range(r) => r.is_collapsed(),
            _ => false,
        }
    }

    /// getStartEndPoints: the anchor and focus (none for node selections).
    pub fn start_end_points(&self) -> Option<(Point, Point)> {
        match self {
            Selection::Range(r) => Some((r.anchor, r.focus)),
            Selection::Table(t) => Some((t.anchor, t.focus)),
            Selection::Node(_) => None,
        }
    }

    /// clone(): a copy that is not dirty.
    #[must_use]
    pub fn clone_clean(&self) -> Selection {
        match self {
            Selection::Range(r) => Selection::Range(r.clone_clean()),
            other => {
                let mut s = other.clone();
                s.set_dirty(false);
                s
            }
        }
    }
}

/// Which point of the active selection a helper changes.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum PointRef {
    /// The anchor.
    Anchor,
    /// The focus.
    Focus,
}

impl Cx {
    /// $isRangeSelection($getSelection()): the active range selection.
    pub fn range_selection(&self) -> Option<&RangeSelection> {
        self.state.selection.as_ref().and_then(Selection::as_range)
    }

    /// The active range selection, writable.
    pub fn range_selection_mut(&mut self) -> Option<&mut RangeSelection> {
        self.state
            .selection
            .as_mut()
            .and_then(Selection::as_range_mut)
    }

    /// A point of the active range or table selection.
    pub fn selection_point(&self, which: PointRef) -> Option<Point> {
        match self.state.selection.as_ref()? {
            Selection::Range(r) => Some(match which {
                PointRef::Anchor => r.anchor,
                PointRef::Focus => r.focus,
            }),
            Selection::Table(t) => Some(match which {
                PointRef::Anchor => t.anchor,
                PointRef::Focus => t.focus,
            }),
            Selection::Node(_) => None,
        }
    }

    /// Point.set on a point of the active selection: moves it, marks the
    /// selection dirty, and moves the composition key with it.
    pub fn set_selection_point(
        &mut self,
        which: PointRef,
        key: NodeKey,
        offset: usize,
        ty: PointType,
    ) {
        let old_key = match self.selection_point(which) {
            Some(p) => p.key,
            None => return,
        };
        let read_only = self.read_only;
        if let Some(sel) = self.state.selection.as_mut() {
            let (p, dirty) = match sel {
                Selection::Range(r) => (
                    match which {
                        PointRef::Anchor => &mut r.anchor,
                        PointRef::Focus => &mut r.focus,
                    },
                    &mut r.dirty,
                ),
                Selection::Table(t) => (
                    match which {
                        PointRef::Anchor => &mut t.anchor,
                        PointRef::Focus => &mut t.focus,
                    },
                    &mut t.dirty,
                ),
                Selection::Node(_) => return,
            };
            *p = Point::new(key, offset, ty);
            if !read_only {
                *dirty = true;
            }
        }
        if !read_only && self.get_composition_key() == Some(old_key) {
            self.set_composition_key(Some(key));
        }
    }

    /// Point.set with onlyIfChanged.
    pub fn set_selection_point_if_changed(
        &mut self,
        which: PointRef,
        key: NodeKey,
        offset: usize,
        ty: PointType,
    ) {
        if let Some(p) = self.selection_point(which)
            && p.key == key
            && p.offset == offset
            && p.ty == ty
        {
            return;
        }
        self.set_selection_point(which, key, offset, ty);
    }

    /// $internalMakeRangeSelection: a new dirty range selection made active.
    pub fn make_range_selection(&mut self, anchor: Point, focus: Point) -> &mut RangeSelection {
        let mut sel = RangeSelection::new(anchor, focus);
        sel.dirty = true;
        self.state.selection = Some(Selection::Range(sel));
        self.range_selection_mut().expect("just set")
    }

    /// $createRangeSelection: a selection at the root's start (not made active).
    pub fn create_range_selection(&self) -> RangeSelection {
        RangeSelection::new(
            Point::element(NodeKey::ROOT, 0),
            Point::element(NodeKey::ROOT, 0),
        )
    }

    /// $createNodeSelection (not made active).
    pub fn create_node_selection(&self) -> NodeSelection {
        NodeSelection::new()
    }

    /// setTextNodeRange on the active range selection.
    pub fn set_text_node_range(
        &mut self,
        anchor: NodeKey,
        anchor_offset: usize,
        focus: NodeKey,
        focus_offset: usize,
    ) {
        self.set_selection_point(PointRef::Anchor, anchor, anchor_offset, PointType::Text);
        self.set_selection_point(PointRef::Focus, focus, focus_offset, PointType::Text);
    }

    /// Point.getNode.
    pub fn point_node(&self, point: &Point) -> NodeKey {
        if !self.has_node(point.key) {
            panic!("Point.getNode: node not found");
        }
        point.key
    }

    /// Point.isBefore.
    pub fn point_is_before(&self, a: &Point, b: &Point) -> bool {
        if a.key == b.key {
            return a.offset < b.offset;
        }
        let a_caret =
            self.normalize_caret(self.caret_from_point(a, super::caret::CaretDirection::Next));
        let b_caret =
            self.normalize_caret(self.caret_from_point(b, super::caret::CaretDirection::Next));
        self.compare_point_caret_next(&a_caret, &b_caret) < 0
    }

    /// RangeSelection.isBackward for any range selection.
    pub fn is_backward_of(&self, sel: &RangeSelection) -> bool {
        self.point_is_before(&sel.focus, &sel.anchor)
    }

    /// isBackward of the active selection (false for node selections).
    pub fn selection_is_backward(&self) -> bool {
        match self.state.selection.as_ref() {
            Some(Selection::Range(r)) => self.is_backward_of(r),
            Some(Selection::Table(t)) => self.point_is_before(&t.focus, &t.anchor),
            _ => false,
        }
    }

    /// isCollapsed of the active selection.
    pub fn selection_is_collapsed(&self) -> bool {
        self.state
            .selection
            .as_ref()
            .is_some_and(Selection::is_collapsed)
    }

    /// $selectionTouchesElement.
    pub fn selection_touches_element(&self, parent: NodeKey) -> bool {
        match self.range_selection() {
            Some(s) => s.anchor.key == parent || s.focus.key == parent,
            None => false,
        }
    }

    /// moveSelectionPointToSibling.
    pub(crate) fn move_selection_point_to_sibling(
        &mut self,
        which: PointRef,
        node: NodeKey,
        parent: NodeKey,
        prev_sibling: Option<NodeKey>,
        next_sibling: Option<NodeKey>,
    ) {
        let mut sibling_key = None;
        let mut offset = 0;
        let mut ty = None;
        if let Some(prev) = prev_sibling {
            sibling_key = Some(prev);
            let n = self.node(prev);
            if n.is_text() {
                offset = n.text_str().len();
                ty = Some(PointType::Text);
            } else if n.is_element() {
                offset = self.get_children_size(prev);
                ty = Some(PointType::Element);
            }
        } else if let Some(next) = next_sibling {
            sibling_key = Some(next);
            let n = self.node(next);
            if n.is_text() {
                ty = Some(PointType::Text);
            } else if n.is_element() {
                ty = Some(PointType::Element);
            }
        }
        if let (Some(k), Some(t)) = (sibling_key, ty) {
            self.set_selection_point(which, k, offset, t);
        } else {
            let offset = match self.get_index_within_parent(node) {
                Some(i) => i,
                None => self.get_children_size(parent),
            };
            self.set_selection_point(which, parent, offset, PointType::Element);
        }
    }

    /// $updateElementSelectionOnCreateDeleteNode.
    pub(crate) fn update_element_selection_on_create_delete_node(
        &mut self,
        parent: NodeKey,
        node_offset: usize,
        times: i64,
    ) {
        if !self.selection_touches_element(parent) {
            return;
        }
        let sel = self.range_selection().expect("range").clone();
        let n_off = node_offset as i64;
        if sel.is_collapsed() {
            let so = sel.anchor.offset as i64;
            if (n_off <= so && times > 0) || (n_off < so && times < 0) {
                let new = (so + times).max(0) as usize;
                self.set_selection_point(PointRef::Anchor, parent, new, PointType::Element);
                self.set_selection_point(PointRef::Focus, parent, new, PointType::Element);
                self.update_selection_resolve_text_nodes();
            }
        } else {
            let is_backward = self.is_backward_of(&sel);
            let (first, last) = if is_backward {
                (PointRef::Focus, PointRef::Anchor)
            } else {
                (PointRef::Anchor, PointRef::Focus)
            };
            let first_point = if is_backward { sel.focus } else { sel.anchor };
            let last_point = if is_backward { sel.anchor } else { sel.focus };
            if parent == first_point.key {
                let o = first_point.offset as i64;
                if (n_off <= o && times > 0) || (n_off < o && times < 0) {
                    self.set_selection_point(
                        first,
                        parent,
                        (o + times).max(0) as usize,
                        PointType::Element,
                    );
                }
            }
            if parent == last_point.key {
                let o = last_point.offset as i64;
                if (n_off <= o && times > 0) || (n_off < o && times < 0) {
                    self.set_selection_point(
                        last,
                        parent,
                        (o + times).max(0) as usize,
                        PointType::Element,
                    );
                }
            }
        }
        self.update_selection_resolve_text_nodes();
    }

    fn update_selection_resolve_text_nodes(&mut self) {
        let Some(sel) = self.range_selection().cloned() else {
            return;
        };
        let resolve = |cx: &Cx, p: &Point| -> Option<(NodeKey, usize)> {
            let n = cx.node(p.key);
            if !n.is_element() {
                return None;
            }
            let size = cx.get_children_size(p.key);
            let at_end = p.offset >= size;
            let child = if at_end {
                if size == 0 {
                    None
                } else {
                    cx.get_child_at_index(p.key, size - 1)
                }
            } else {
                cx.get_child_at_index(p.key, p.offset)
            };
            let child = child?;
            if cx.node(child).is_text() {
                let off = if at_end {
                    cx.node(child).text_str().len()
                } else {
                    0
                };
                Some((child, off))
            } else {
                None
            }
        };
        if sel.is_collapsed() {
            if !self.node(sel.anchor.key).is_element() {
                return;
            }
            if let Some((k, o)) = resolve(self, &sel.anchor) {
                self.set_selection_point(PointRef::Anchor, k, o, PointType::Text);
                self.set_selection_point(PointRef::Focus, k, o, PointType::Text);
            }
            return;
        }
        if let Some((k, o)) = resolve(self, &sel.anchor) {
            self.set_selection_point(PointRef::Anchor, k, o, PointType::Text);
        }
        if let Some((k, o)) = resolve(self, &sel.focus) {
            self.set_selection_point(PointRef::Focus, k, o, PointType::Text);
        }
    }

    /// adjustPointOffsetForMergedSibling.
    pub(crate) fn adjust_point_offset_for_merged_sibling(
        &mut self,
        which: PointRef,
        is_before: bool,
        key: NodeKey,
        target: NodeKey,
        text_length: usize,
    ) {
        let p = self.selection_point(which).expect("point");
        if p.ty == PointType::Text {
            self.set_selection_point(
                which,
                key,
                p.offset + if is_before { 0 } else { text_length },
                PointType::Text,
            );
        } else if let Some(idx) = self.get_index_within_parent(target)
            && p.offset > idx
        {
            self.set_selection_point(which, p.key, p.offset - 1, PointType::Element);
        }
    }

    /// $maybeMoveChildrenSelectionToParent.
    pub(crate) fn maybe_move_children_selection_to_parent(&mut self, parent: NodeKey) {
        let Some(sel) = self.range_selection().cloned() else {
            return;
        };
        if !self.node(parent).is_element() {
            return;
        }
        if self.has_ancestor(sel.anchor.key, parent) {
            self.set_selection_point(PointRef::Anchor, parent, 0, PointType::Element);
        }
        if self.has_ancestor(sel.focus.key, parent) {
            self.set_selection_point(PointRef::Focus, parent, 0, PointType::Element);
        }
    }

    /// selectPointOnNode.
    pub(crate) fn select_point_on_node(&mut self, which: PointRef, node: NodeKey) {
        let point = self.selection_point(which).expect("point");
        let mut key = node;
        let mut offset = point.offset;
        let mut ty = PointType::Element;
        let n = self.node(node);
        if n.is_text() {
            ty = PointType::Text;
            let text = n.text_str();
            // An element offset reused as a text offset counts UTF-16 units,
            // as JavaScript's does.
            if point.ty == PointType::Element {
                offset = utf16_to_utf8_offset(text, offset);
            }
            let len = text.len();
            if offset > len {
                offset = len;
            }
        } else if !n.is_element() {
            let next = n.next;
            if let Some(next) = next.filter(|k| self.node(*k).is_text()) {
                key = next;
                offset = 0;
                ty = PointType::Text;
            } else if let Some(parent) = n.parent {
                key = parent;
                offset = self.get_index_within_parent(node).map_or(0, |i| i + 1);
            }
        }
        self.set_selection_point(which, key, offset, ty);
    }

    /// $moveSelectionPointToEnd.
    pub(crate) fn move_selection_point_to_end(&mut self, which: PointRef, node: NodeKey) {
        if self.node(node).is_element() {
            let last = self.get_last_descendant(node);
            match last {
                Some(l) if self.node(l).is_element() || self.node(l).is_text() => {
                    self.select_point_on_node(which, l)
                }
                _ => self.select_point_on_node(which, node),
            }
        } else {
            self.select_point_on_node(which, node);
        }
    }
}

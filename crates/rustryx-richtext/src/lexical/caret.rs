//! The caret API: positions between nodes (sibling carets), at the edges of
//! an element's children (child carets) and inside text (text point carets),
//! with ranges of them, and the operations built on them ($normalizeCaret,
//! $removeTextFromCaretRange, $insertNodeToNearestRootAtCaret, ...).
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): lexical/src/caret/LexicalCaret.ts,
//! lexical/src/caret/LexicalCaretUtils.ts.

use super::cx::Cx;
use super::node::*;
use super::selection::{Point, PointRef, PointType, RangeSelection};

/// A caret's direction.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum CaretDirection {
    /// 'next': towards the document's end.
    Next,
    /// 'previous': towards its start.
    Previous,
}

impl CaretDirection {
    /// flipDirection.
    #[must_use]
    pub fn flip(self) -> Self {
        match self {
            CaretDirection::Next => CaretDirection::Previous,
            CaretDirection::Previous => CaretDirection::Next,
        }
    }
}

/// Where parent carets stop: at the root, or at any shadow root.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum RootMode {
    /// 'root'
    Root,
    /// 'shadowRoot'
    ShadowRoot,
}

/// A caret (Lexical's PointCaret).
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum PointCaret {
    /// Beside origin, looking in dir at its sibling.
    Sibling {
        /// The node.
        origin: NodeKey,
        /// The direction.
        dir: CaretDirection,
    },
    /// Inside the element origin, at its first (next) or last (previous) edge.
    Child {
        /// The element.
        origin: NodeKey,
        /// The direction.
        dir: CaretDirection,
    },
    /// Inside the text node origin at offset.
    Text {
        /// The text node.
        origin: NodeKey,
        /// The direction.
        dir: CaretDirection,
        /// The offset (UTF-8 bytes).
        offset: usize,
    },
}

/// A text offset for $getTextPointCaret: a number or an edge.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum TextOffset {
    /// A byte offset.
    At(usize),
    /// The end in this direction ('next' = the end, 'previous' = 0).
    Edge(CaretDirection),
}

/// A range of carets in one direction.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct CaretRange {
    /// The anchor.
    pub anchor: PointCaret,
    /// The focus.
    pub focus: PointCaret,
    /// The direction.
    pub direction: CaretDirection,
}

/// A slice of a text node beside a text point caret.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct TextSlice {
    /// The caret.
    pub caret: PointCaret,
    /// The signed distance.
    pub distance: i64,
}

impl PointCaret {
    /// The origin node.
    pub fn origin(&self) -> NodeKey {
        match *self {
            PointCaret::Sibling { origin, .. }
            | PointCaret::Child { origin, .. }
            | PointCaret::Text { origin, .. } => origin,
        }
    }

    /// The direction.
    pub fn dir(&self) -> CaretDirection {
        match *self {
            PointCaret::Sibling { dir, .. }
            | PointCaret::Child { dir, .. }
            | PointCaret::Text { dir, .. } => dir,
        }
    }

    /// $isTextPointCaret.
    pub fn is_text(&self) -> bool {
        matches!(self, PointCaret::Text { .. })
    }

    /// $isChildCaret.
    pub fn is_child(&self) -> bool {
        matches!(self, PointCaret::Child { .. })
    }

    /// $isSiblingCaret.
    pub fn is_sibling(&self) -> bool {
        matches!(self, PointCaret::Sibling { .. })
    }

    /// The offset of a text caret.
    pub fn text_offset(&self) -> Option<usize> {
        match *self {
            PointCaret::Text { offset, .. } => Some(offset),
            _ => None,
        }
    }

    /// getSiblingCaret.
    #[must_use]
    pub fn sibling_caret(&self) -> PointCaret {
        PointCaret::Sibling {
            origin: self.origin(),
            dir: self.dir(),
        }
    }

    /// isSameNodeCaret.
    pub fn is_same_node_caret(&self, other: &PointCaret) -> bool {
        match (self, other) {
            (PointCaret::Child { origin: a, dir: d }, PointCaret::Child { origin: b, dir: e }) => {
                a == b && d == e
            }
            (PointCaret::Child { .. }, _) | (_, PointCaret::Child { .. }) => false,
            _ => self.origin() == other.origin() && self.dir() == other.dir(),
        }
    }

    /// isSamePointCaret.
    pub fn is_same_point_caret(&self, other: &PointCaret) -> bool {
        match (self, other) {
            (
                PointCaret::Text {
                    origin: a,
                    dir: d,
                    offset: o,
                },
                PointCaret::Text {
                    origin: b,
                    dir: e,
                    offset: p,
                },
            ) => a == b && d == e && o == p,
            (
                PointCaret::Sibling { origin: a, dir: d },
                PointCaret::Sibling { origin: b, dir: e },
            ) => a == b && d == e,
            (PointCaret::Child { origin: a, dir: d }, PointCaret::Child { origin: b, dir: e }) => {
                a == b && d == e
            }
            _ => false,
        }
    }
}

impl TextSlice {
    /// getSliceIndices.
    pub fn indices(&self) -> (usize, usize) {
        let offset = self.caret.text_offset().unwrap_or(0) as i64;
        let b = offset + self.distance;
        if b < offset {
            (b.max(0) as usize, offset as usize)
        } else {
            (offset as usize, b as usize)
        }
    }
}

/// A lazily stepped iterator over a range's node carets (iterNodeCarets);
/// call next with the context each step so the loop body may write.
pub struct NodeCaretIter {
    state: Option<PointCaret>,
    focus: PointCaret,
    is_text_focus: bool,
    mode: RootMode,
}

impl NodeCaretIter {
    /// The next caret, or None at the end.
    pub fn next(&mut self, cx: &Cx) -> Option<PointCaret> {
        let s = self.state?;
        if self.is_text_focus && self.focus.is_same_node_caret(&s) {
            return None;
        }
        self.state = cx.caret_iter_step(&s, &self.focus, self.mode);
        Some(s)
    }
}

/// An iterator over the sibling carets beyond a caret (a caret's
/// Symbol.iterator).
pub struct SiblingCaretIter {
    next: Option<PointCaret>,
}

impl SiblingCaretIter {
    /// The next sibling caret.
    pub fn next(&mut self, cx: &Cx) -> Option<PointCaret> {
        let c = self.next?;
        self.next = cx.get_adjacent_caret(&c);
        Some(c)
    }
}

impl Cx {
    /// $getSiblingCaret.
    pub fn get_sibling_caret(
        &self,
        origin: Option<NodeKey>,
        dir: CaretDirection,
    ) -> Option<PointCaret> {
        origin.map(|origin| PointCaret::Sibling { origin, dir })
    }

    /// $getChildCaret (None unless origin is an element).
    pub fn get_child_caret(
        &self,
        origin: Option<NodeKey>,
        dir: CaretDirection,
    ) -> Option<PointCaret> {
        let o = origin?;
        if self.node(o).is_element() {
            Some(PointCaret::Child { origin: o, dir })
        } else {
            None
        }
    }

    /// $getTextNodeOffset (clamped).
    pub fn text_node_offset(&self, origin: NodeKey, offset: TextOffset) -> usize {
        let size = self.get_text_content_size(origin);
        match offset {
            TextOffset::Edge(CaretDirection::Next) => size,
            TextOffset::Edge(CaretDirection::Previous) => 0,
            TextOffset::At(o) => o.min(size),
        }
    }

    /// $getTextPointCaret.
    pub fn get_text_point_caret(
        &self,
        origin: NodeKey,
        dir: CaretDirection,
        offset: TextOffset,
    ) -> PointCaret {
        PointCaret::Text {
            origin,
            dir,
            offset: self.text_node_offset(origin, offset),
        }
    }

    /// getNodeAtCaret.
    pub fn get_node_at_caret(&self, caret: &PointCaret) -> Option<NodeKey> {
        match *caret {
            PointCaret::Child { origin, dir } => match dir {
                CaretDirection::Next => self.get_first_child(origin),
                CaretDirection::Previous => self.get_last_child(origin),
            },
            PointCaret::Sibling { origin, dir } | PointCaret::Text { origin, dir, .. } => match dir
            {
                CaretDirection::Next => self.node(origin).next,
                CaretDirection::Previous => self.node(origin).prev,
            },
        }
    }

    /// getAdjacentCaret: the sibling caret of the node at this caret.
    pub fn get_adjacent_caret(&self, caret: &PointCaret) -> Option<PointCaret> {
        self.get_sibling_caret(self.get_node_at_caret(caret), caret.dir())
    }

    /// The sibling carets after this one (iterating the caret).
    pub fn sibling_carets(&self, caret: &PointCaret) -> SiblingCaretIter {
        SiblingCaretIter {
            next: self.get_adjacent_caret(caret),
        }
    }

    /// getParentAtCaret.
    pub fn get_parent_at_caret(&self, caret: &PointCaret) -> Option<NodeKey> {
        match *caret {
            PointCaret::Child { origin, .. } => Some(origin),
            PointCaret::Sibling { origin, .. } | PointCaret::Text { origin, .. } => {
                self.node(origin).parent
            }
        }
    }

    /// getChildCaret.
    pub fn caret_child_caret(&self, caret: &PointCaret) -> Option<PointCaret> {
        match *caret {
            PointCaret::Child { .. } => Some(*caret),
            PointCaret::Sibling { origin, dir } => self.get_child_caret(Some(origin), dir),
            PointCaret::Text { .. } => None,
        }
    }

    fn filter_by_mode(&self, node: Option<NodeKey>, mode: RootMode) -> Option<NodeKey> {
        let n = node?;
        let excluded = match mode {
            RootMode::Root => n.is_root(),
            RootMode::ShadowRoot => self.is_root_or_shadow_root(Some(n)),
        };
        if excluded { None } else { Some(n) }
    }

    /// getParentCaret(mode).
    pub fn get_parent_caret(&self, caret: &PointCaret, mode: RootMode) -> Option<PointCaret> {
        self.get_sibling_caret(
            self.filter_by_mode(self.get_parent_at_caret(caret), mode),
            caret.dir(),
        )
    }

    /// getFlipped.
    pub fn get_flipped(&self, caret: &PointCaret) -> PointCaret {
        let dir = caret.dir().flip();
        match *caret {
            PointCaret::Text { origin, offset, .. } => PointCaret::Text {
                origin,
                dir,
                offset,
            },
            PointCaret::Child { origin, .. } => self
                .get_sibling_caret(self.get_node_at_caret(caret), dir)
                .unwrap_or(PointCaret::Child { origin, dir }),
            PointCaret::Sibling { origin, .. } => self
                .get_sibling_caret(self.get_node_at_caret(caret), dir)
                .unwrap_or(PointCaret::Child {
                    origin: self.get_parent_or_throw(origin),
                    dir,
                }),
        }
    }

    /// $getCaretInDirection.
    pub fn get_caret_in_direction(&self, caret: &PointCaret, dir: CaretDirection) -> PointCaret {
        if caret.dir() == dir {
            *caret
        } else {
            self.get_flipped(caret)
        }
    }

    /// $getChildCaretOrSelf.
    pub fn get_child_caret_or_self(&self, caret: Option<PointCaret>) -> Option<PointCaret> {
        let c = caret?;
        self.caret_child_caret(&c).or(Some(c))
    }

    /// $getAdjacentChildCaret.
    pub fn get_adjacent_child_caret(&self, caret: Option<PointCaret>) -> Option<PointCaret> {
        let c = caret?;
        self.get_child_caret_or_self(self.get_adjacent_caret(&c))
    }

    /// insert(node) at the caret.
    pub fn caret_insert(&mut self, caret: &PointCaret, node: NodeKey) {
        match *caret {
            PointCaret::Child { origin, dir } => match dir {
                CaretDirection::Next => self.splice(origin, 0, 0, &[node]),
                CaretDirection::Previous => {
                    let size = self.get_children_size(origin);
                    self.splice(origin, size, 0, &[node]);
                }
            },
            PointCaret::Sibling { origin, dir } | PointCaret::Text { origin, dir, .. } => match dir
            {
                CaretDirection::Next => {
                    self.insert_after(origin, node);
                }
                CaretDirection::Previous => {
                    self.insert_before(origin, node);
                }
            },
        }
    }

    /// remove(): removes the node at the caret.
    pub fn caret_remove(&mut self, caret: &PointCaret) {
        if let Some(n) = self.get_node_at_caret(caret) {
            self.remove(n);
        }
    }

    /// replaceOrInsert(node, includeChildren).
    pub fn caret_replace_or_insert(
        &mut self,
        caret: &PointCaret,
        node: NodeKey,
        include_children: bool,
    ) {
        let target = self.get_node_at_caret(caret);
        if node == caret.origin() || Some(node) == target {
        } else if target.is_none() {
            self.caret_insert(caret, node);
        } else if let Some(t) = target {
            self.replace(t, node, include_children);
        }
    }

    /// splice(deleteCount, nodes, nodesDirection = 'next') at the caret.
    pub fn caret_splice(
        &mut self,
        caret: &PointCaret,
        delete_count: usize,
        nodes: &[NodeKey],
        nodes_dir: CaretDirection,
    ) {
        let nodes: Vec<NodeKey> = if nodes_dir == caret.dir() {
            nodes.to_vec()
        } else {
            nodes.iter().rev().copied().collect()
        };
        let mut cur = *caret;
        let parent = self.get_parent_at_caret(caret);
        let mut to_remove: Vec<NodeKey> = Vec::new();
        let mut remove_caret = self.get_adjacent_caret(&cur);
        while let Some(rc) = remove_caret {
            if to_remove.len() >= delete_count {
                break;
            }
            let k = rc.origin();
            self.get_writable(k);
            if !to_remove.contains(&k) {
                to_remove.push(k);
            }
            remove_caret = self.get_adjacent_caret(&rc);
        }
        for node in nodes {
            if !to_remove.is_empty() {
                let target = self.get_node_at_caret(&cur);
                match target {
                    Some(t) => {
                        to_remove.retain(|k| *k != t && *k != node);
                        if t == node || cur.origin() == node {
                        } else {
                            if let Some(np) = self.node(node).parent
                                && Some(np) == parent
                            {
                                self.remove(node);
                            }
                            self.replace(t, node, false);
                        }
                    }
                    None => panic!(
                        "NodeCaret.splice: Underflow of expected nodesToRemove during splice"
                    ),
                }
            } else {
                self.caret_insert(&cur, node);
            }
            cur = PointCaret::Sibling {
                origin: node,
                dir: caret.dir(),
            };
        }
        for k in to_remove {
            self.remove(k);
        }
    }

    // -----------------------------------------------------------------------
    // Ranges
    // -----------------------------------------------------------------------

    /// $getCaretRange.
    pub fn get_caret_range(&self, anchor: PointCaret, focus: PointCaret) -> CaretRange {
        if anchor.dir() != focus.dir() {
            panic!("$getCaretRange: anchor and focus must be in the same direction");
        }
        CaretRange {
            anchor,
            focus,
            direction: anchor.dir(),
        }
    }

    /// $getCollapsedCaretRange.
    pub fn get_collapsed_caret_range(&self, anchor: PointCaret) -> CaretRange {
        self.get_caret_range(anchor, anchor)
    }

    /// $extendCaretToRange: from the caret to the document's edge.
    pub fn extend_caret_to_range(&self, anchor: PointCaret) -> CaretRange {
        let root_child = PointCaret::Child {
            origin: NodeKey::ROOT,
            dir: anchor.dir().flip(),
        };
        let focus = self.get_caret_in_direction(&root_child, anchor.dir());
        self.get_caret_range(anchor, focus)
    }

    /// $getCaretRangeInDirection.
    pub fn get_caret_range_in_direction(
        &self,
        range: &CaretRange,
        dir: CaretDirection,
    ) -> CaretRange {
        if range.direction == dir {
            return *range;
        }
        self.get_caret_range(
            self.get_caret_in_direction(&range.focus, dir),
            self.get_caret_in_direction(&range.anchor, dir),
        )
    }

    /// CaretRange.isCollapsed.
    pub fn caret_range_is_collapsed(&self, range: &CaretRange) -> bool {
        range.anchor.is_same_point_caret(&range.focus)
    }

    fn slice_from_text_point_caret(&self, caret: &PointCaret, is_focus: bool) -> TextSlice {
        let dir = caret.dir();
        let edge = if is_focus { dir.flip() } else { dir };
        let b = self.text_node_offset(caret.origin(), TextOffset::Edge(edge)) as i64;
        TextSlice {
            caret: *caret,
            distance: b - caret.text_offset().unwrap_or(0) as i64,
        }
    }

    /// getTextSlices: the anchor's and focus's text slices.
    pub fn get_text_slices(&self, range: &CaretRange) -> [Option<TextSlice>; 2] {
        let anchor = if range.anchor.is_text() {
            Some(self.slice_from_text_point_caret(&range.anchor, false))
        } else {
            None
        };
        let focus = if range.focus.is_text() {
            Some(self.slice_from_text_point_caret(&range.focus, true))
        } else {
            None
        };
        if let (Some(a), Some(f)) = (anchor, focus)
            && a.caret.is_same_node_caret(&f.caret)
        {
            let d = f.caret.text_offset().unwrap_or(0) as i64
                - a.caret.text_offset().unwrap_or(0) as i64;
            return [
                Some(TextSlice {
                    caret: a.caret,
                    distance: d,
                }),
                None,
            ];
        }
        [anchor, focus]
    }

    fn caret_iter_step(
        &self,
        state: &PointCaret,
        focus: &PointCaret,
        mode: RootMode,
    ) -> Option<PointCaret> {
        if state.is_same_node_caret(focus) {
            return None;
        }
        self.get_adjacent_child_caret(Some(*state))
            .or_else(|| self.get_parent_caret(state, mode))
    }

    /// iterNodeCarets(rootMode).
    pub fn iter_node_carets(&self, range: &CaretRange, mode: RootMode) -> NodeCaretIter {
        let anchor = if range.anchor.is_text() {
            range.anchor.sibling_caret()
        } else {
            range.anchor
        };
        let focus = range.focus;
        let initial = if anchor.is_same_node_caret(&focus) {
            None
        } else {
            self.caret_iter_step(&anchor, &focus, mode)
        };
        NodeCaretIter {
            state: initial,
            focus,
            is_text_focus: focus.is_text(),
            mode,
        }
    }

    /// removeTextSlice: deletes the slice's text; returns the caret at the cut.
    pub fn remove_text_slice(&mut self, slice: &TextSlice) -> PointCaret {
        let origin = slice.caret.origin();
        let dir = slice.caret.dir();
        let (start, end) = slice.indices();
        let text = self.get_text_content(origin);
        let start = floor_char_boundary(&text, start);
        let end = floor_char_boundary(&text, end);
        let new_text = format!("{}{}", &text[..start], &text[end..]);
        self.set_text_content(origin, &new_text);
        self.get_text_point_caret(origin, dir, TextOffset::At(start))
    }

    /// $comparePointCaretNext: -1, 0 or 1.
    pub fn compare_point_caret_next(&self, a: &PointCaret, b: &PointCaret) -> i32 {
        use super::tree::CommonAncestor;
        let compare = match self.get_common_ancestor(a.origin(), b.origin()) {
            Some(c) => c,
            None => panic!("$comparePointCaretNext: a and b do not have a common ancestor"),
        };
        match compare {
            CommonAncestor::Same(_) => {
                let at = a.is_text();
                let bt = b.is_text();
                if at && bt {
                    let (x, y) = (a.text_offset().unwrap_or(0), b.text_offset().unwrap_or(0));
                    x.cmp(&y) as i32
                } else if std::mem::discriminant(a) == std::mem::discriminant(b) {
                    0
                } else if at {
                    -1
                } else if bt {
                    1
                } else if a.is_child() {
                    -1
                } else {
                    1
                }
            }
            CommonAncestor::Ancestor(_) => {
                if a.is_child() {
                    -1
                } else {
                    1
                }
            }
            CommonAncestor::Descendant(_) => {
                if b.is_child() {
                    1
                } else {
                    -1
                }
            }
            CommonAncestor::Branch { a: x, b: y, .. } => self.common_ancestor_branch_order(x, y),
        }
    }

    // -----------------------------------------------------------------------
    // Caret utilities
    // -----------------------------------------------------------------------

    /// $caretFromPoint.
    pub fn caret_from_point(&self, point: &Point, dir: CaretDirection) -> PointCaret {
        let node = self.node(point.key);
        if point.ty == PointType::Text {
            if !node.is_text() {
                panic!(
                    "$caretFromPoint: Node with key {} that does not inherit from TextNode encountered for text point",
                    point.key
                );
            }
            return self.get_text_point_caret(point.key, dir, TextOffset::At(point.offset));
        }
        if !node.is_element() {
            panic!(
                "$caretFromPoint: Node with key {} that does not inherit from ElementNode encountered for element point",
                point.key
            );
        }
        self.get_child_caret_at_index(point.key, point.offset, dir)
    }

    /// $getChildCaretAtIndex.
    pub fn get_child_caret_at_index(
        &self,
        parent: NodeKey,
        index: usize,
        dir: CaretDirection,
    ) -> PointCaret {
        let mut caret = PointCaret::Child {
            origin: parent,
            dir: CaretDirection::Next,
        };
        for _ in 0..index {
            match self.get_adjacent_caret(&caret) {
                Some(n) => caret = n,
                None => break,
            }
        }
        self.get_caret_in_direction(&caret, dir)
    }

    /// The point a caret stands for ($setPointFromCaret's computation).
    pub fn point_from_caret(&self, caret: &PointCaret) -> Point {
        let is_next = caret.dir() == CaretDirection::Next;
        match *caret {
            PointCaret::Text { origin, offset, .. } => Point::text(origin, offset),
            PointCaret::Sibling { origin, dir } => {
                if self.node(origin).is_text() {
                    Point::text(origin, self.text_node_offset(origin, TextOffset::Edge(dir)))
                } else {
                    let parent = self.get_parent_or_throw(origin);
                    let idx = self.get_index_within_parent(origin).unwrap_or(0);
                    Point::element(parent, idx + if is_next { 1 } else { 0 })
                }
            }
            PointCaret::Child { origin, .. } => {
                if !self.node(origin).is_element() {
                    panic!("$setPointFromCaret: exhaustiveness check");
                }
                Point::element(
                    origin,
                    if is_next {
                        0
                    } else {
                        self.get_children_size(origin)
                    },
                )
            }
        }
    }

    /// $setPointFromCaret on a point of the active selection.
    pub fn set_point_from_caret(&mut self, which: PointRef, caret: &PointCaret) {
        let p = self.point_from_caret(caret);
        self.set_selection_point(which, p.key, p.offset, p.ty);
    }

    /// $updateRangeSelectionFromCaretRange on the active range selection.
    pub fn update_range_selection_from_caret_range(&mut self, range: &CaretRange) {
        self.set_point_from_caret(PointRef::Anchor, &range.anchor);
        self.set_point_from_caret(PointRef::Focus, &range.focus);
    }

    /// $setSelectionFromCaretRange: the active range selection (or a new
    /// one) set to the range and made active.
    pub fn set_selection_from_caret_range(&mut self, range: &CaretRange) {
        if self.range_selection().is_none() {
            let sel = self.create_range_selection();
            self.state.selection = Some(super::selection::Selection::Range(sel));
        }
        self.update_range_selection_from_caret_range(range);
        let sel = self.state.selection.take();
        self.set_selection(sel);
    }

    /// $caretRangeFromSelection.
    pub fn caret_range_from_selection(&self, sel: &RangeSelection) -> CaretRange {
        let a = self.caret_from_point(&sel.anchor, CaretDirection::Next);
        let f = self.caret_from_point(&sel.focus, CaretDirection::Next);
        let dir = if self.compare_point_caret_next(&a, &f) <= 0 {
            CaretDirection::Next
        } else {
            CaretDirection::Previous
        };
        self.get_caret_range(
            self.get_caret_in_direction(&a, dir),
            self.get_caret_in_direction(&f, dir),
        )
    }

    /// $rewindSiblingCaret.
    pub fn rewind_sibling_caret(&self, caret: &PointCaret) -> PointCaret {
        let dir = caret.dir();
        let origin = caret.origin();
        let back = PointCaret::Sibling {
            origin,
            dir: dir.flip(),
        };
        match self.get_node_at_caret(&back) {
            Some(r) => PointCaret::Sibling { origin: r, dir },
            None => PointCaret::Child {
                origin: self.get_parent_or_throw(origin),
                dir,
            },
        }
    }

    fn get_anchor_candidates(&self, anchor: &PointCaret, mode: RootMode) -> Vec<PointCaret> {
        let mut carets = vec![*anchor];
        let mut parent = if anchor.is_child() {
            self.get_parent_caret(anchor, mode)
        } else {
            Some(anchor.sibling_caret())
        };
        while let Some(p) = parent {
            carets.push(self.rewind_sibling_caret(&p));
            parent = self.get_parent_caret(&p, mode);
        }
        carets
    }

    fn is_caret_attached(&self, caret: &PointCaret) -> bool {
        self.has_node(caret.origin()) && self.is_attached(caret.origin())
    }

    fn get_deepest_child_or_self(&self, initial: PointCaret) -> PointCaret {
        let mut caret = initial;
        while caret.is_child() {
            match self.get_adjacent_child_caret(Some(caret)) {
                Some(adj) if adj.is_child() => caret = adj,
                _ => break,
            }
        }
        caret
    }

    /// $normalizeCaret: the deepest equivalent caret, inside text when text
    /// is adjacent.
    pub fn normalize_caret(&self, initial: PointCaret) -> PointCaret {
        let caret = self.get_deepest_child_or_self(initial);
        let dir = caret.dir();
        if self.node(caret.origin()).is_text() {
            if caret.is_text() {
                return caret;
            }
            return self.get_text_point_caret(caret.origin(), dir, TextOffset::Edge(dir));
        }
        match self.get_adjacent_caret(&caret) {
            Some(adj) if adj.is_sibling() && self.node(adj.origin()).is_text() => {
                self.get_text_point_caret(adj.origin(), dir, TextOffset::Edge(dir.flip()))
            }
            _ => caret,
        }
    }

    /// $isExtendableTextPointCaret: a text caret not at its node's edge in
    /// its direction.
    pub fn is_extendable_text_point_caret(&self, caret: &PointCaret) -> bool {
        match *caret {
            PointCaret::Text {
                origin,
                dir,
                offset,
            } => offset != self.text_node_offset(origin, TextOffset::Edge(dir)),
            _ => false,
        }
    }

    /// $getAdjacentSiblingOrParentSiblingCaret.
    pub fn get_adjacent_sibling_or_parent_sibling_caret(
        &self,
        start: &PointCaret,
        mode: RootMode,
    ) -> Option<(PointCaret, i32)> {
        let mut depth = 0;
        let mut caret = *start;
        let mut next = self.get_adjacent_child_caret(Some(caret));
        while next.is_none() {
            depth -= 1;
            next = self.get_parent_caret(&caret, mode);
            let n = next?;
            caret = n;
            next = self.get_adjacent_child_caret(Some(caret));
        }
        next.map(|n| (n, depth))
    }

    /// $getAdjacentNodes: the nodes beyond a caret.
    pub fn get_adjacent_nodes(&self, caret: &PointCaret) -> Vec<NodeKey> {
        let mut out = Vec::new();
        let mut c = self.get_adjacent_caret(caret);
        while let Some(x) = c {
            out.push(x.origin());
            c = self.get_adjacent_caret(&x);
        }
        out
    }

    /// $splitTextPointCaret.
    pub fn split_text_point_caret(&mut self, caret: &PointCaret) -> PointCaret {
        let PointCaret::Text {
            origin,
            dir,
            offset,
        } = *caret
        else {
            return *caret;
        };
        if offset == self.text_node_offset(origin, TextOffset::Edge(dir)) {
            return caret.sibling_caret();
        } else if offset == self.text_node_offset(origin, TextOffset::Edge(dir.flip())) {
            return self.rewind_sibling_caret(&caret.sibling_caret());
        }
        let parts = self.split_text(origin, &[offset]);
        let first = parts[0];
        self.get_caret_in_direction(
            &PointCaret::Sibling {
                origin: first,
                dir: CaretDirection::Next,
            },
            dir,
        )
    }

    /// $splitAtPointCaretNext with its options.
    pub fn split_at_point_caret_next(
        &mut self,
        caret: &PointCaret,
        opts: &SplitOptions,
    ) -> Option<PointCaret> {
        if caret.is_text() {
            return Some(self.split_text_point_caret(caret));
        }
        let parent_caret = self.get_parent_caret(caret, opts.root_mode)?;
        let origin = parent_caret.origin();
        if caret.is_child() {
            let before = self.rewind_sibling_caret(&parent_caret);
            if opts.remove_empty_destination && self.is_empty(origin) {
                self.remove(origin);
                return Some(before);
            }
            if !(self.can_be_empty(origin) && (opts.should_split)(self, origin, SplitEdge::First)) {
                return Some(before);
            }
        }
        let siblings = self.get_adjacent_nodes(caret);
        if !siblings.is_empty()
            || (!opts.remove_empty_destination
                && self.can_be_empty(origin)
                && (opts.should_split)(self, origin, SplitEdge::Last))
        {
            let copy = self.copy_node(origin);
            self.splice(copy, 0, 0, &siblings);
            self.caret_insert(&parent_caret, copy);
        }
        Some(parent_caret)
    }

    /// $insertNodeToNearestRootAtCaret(node, caret, options).
    pub fn insert_node_to_nearest_root_at_caret(
        &mut self,
        node: NodeKey,
        caret: &PointCaret,
        opts: &SplitOptions,
    ) -> PointCaret {
        let mut insert = self.get_caret_in_direction(caret, CaretDirection::Next);
        if let PointCaret::Text { origin, offset, .. } = insert {
            if offset == 0 {
                insert = self.get_flipped(&PointCaret::Sibling {
                    origin,
                    dir: CaretDirection::Previous,
                });
            } else if offset == self.get_text_content_size(origin) {
                insert = PointCaret::Sibling {
                    origin,
                    dir: CaretDirection::Next,
                };
            }
        }
        if insert.origin() == node {
            if !insert.is_sibling() {
                panic!(
                    "$insertNodeToNearestRootAtCaret node {node} can not be inserted into itself"
                );
            }
            insert = self.rewind_sibling_caret(&insert);
        }
        let flipped = self.get_flipped(&insert);
        if Some(node) == self.get_node_at_caret(&insert)
            || Some(node) == self.get_node_at_caret(&flipped)
        {
            self.remove_with(node, true);
        }
        let mut next = Some(insert);
        while let Some(n) = next {
            insert = n;
            next = self.split_at_point_caret_next(&n, opts);
        }
        if insert.is_text() {
            panic!("$insertNodeToNearestRootAtCaret: An unattached TextNode can not be split");
        }
        let to_insert = if self.is_inline(node) {
            let p = self.create_paragraph_node();
            self.append(p, &[node]);
            p
        } else {
            node
        };
        self.caret_insert(&insert, to_insert);
        self.get_caret_in_direction(
            &PointCaret::Sibling {
                origin: node,
                dir: CaretDirection::Next,
            },
            caret.dir(),
        )
    }

    /// $isBlockFullySelected(block, selection).
    pub fn is_block_fully_selected(&self, block: NodeKey, sel: &RangeSelection) -> bool {
        let range = self.get_caret_range_in_direction(
            &self.caret_range_from_selection(sel),
            CaretDirection::Next,
        );
        let start = self.normalize_caret(PointCaret::Child {
            origin: block,
            dir: CaretDirection::Next,
        });
        let end = self.get_caret_in_direction(
            &self.normalize_caret(PointCaret::Child {
                origin: block,
                dir: CaretDirection::Previous,
            }),
            CaretDirection::Next,
        );
        self.compare_point_caret_next(&range.anchor, &start) <= 0
            && self.compare_point_caret_next(&range.focus, &end) >= 0
    }

    fn get_block_from_caret(&self, caret: &PointCaret) -> Option<NodeKey> {
        if caret.is_child() {
            let o = caret.origin();
            if self.is_block(o) {
                return Some(o);
            }
        } else if let Some(p) = self.get_parent_at_caret(caret)
            && self.is_block(p)
        {
            return Some(p);
        }
        None
    }

    fn get_block_merge_targets(
        &self,
        anchor: Option<PointCaret>,
        focus: Option<PointCaret>,
        seen_start: &std::collections::HashSet<NodeKey>,
    ) -> Option<(NodeKey, NodeKey)> {
        let (anchor, focus) = (anchor?, focus?);
        let ap = self.get_parent_at_caret(&anchor)?;
        let fp = self.get_parent_at_caret(&focus)?;
        let mut a_els: Vec<NodeKey> = self.get_parents(ap).into_iter().rev().collect();
        a_els.push(ap);
        let mut f_els: Vec<NodeKey> = self.get_parents(fp).into_iter().rev().collect();
        f_els.push(fp);
        let max_len = a_els.len().min(f_els.len());
        let mut common = 0;
        while common < max_len && a_els[common] == f_els[common] {
            common += 1;
        }
        let get_block = |arr: &[NodeKey], pred: &dyn Fn(NodeKey) -> bool| -> Option<NodeKey> {
            let mut block = None;
            for &anc in &arr[common..] {
                if self.is_root_or_shadow_root(Some(anc)) {
                    return None;
                } else if block.is_none() && pred(anc) {
                    block = Some(anc);
                }
            }
            block
        };
        let anchor_block = get_block(&a_els, &|n| self.is_block(n))?;
        let focus_block = get_block(&f_els, &|n| seen_start.contains(&n) && self.is_block(n))?;
        Some((anchor_block, focus_block))
    }

    /// $removeTextFromCaretRange(range): deletes what the range covers and
    /// merges the blocks at its ends; returns the collapsed range left.
    pub fn remove_text_from_caret_range(
        &mut self,
        initial: &CaretRange,
        preserve_empty_text_slice: bool,
    ) -> CaretRange {
        if self.caret_range_is_collapsed(initial) {
            return *initial;
        }
        let mode = RootMode::Root;
        let mut remove_empty_slices = !preserve_empty_text_slice;
        let range = self.get_caret_range_in_direction(initial, CaretDirection::Next);
        let mut range_container = Some(range.anchor.origin());
        while let Some(rc) = range_container {
            if self.is_root_or_shadow_root(Some(rc)) {
                break;
            }
            range_container = self.node(rc).parent;
        }
        let range_container_child = range_container
            .filter(|rc| self.node(*rc).is_element())
            .and_then(|rc| self.get_first_child(rc));
        let mut anchor_candidates = self.get_anchor_candidates(&range.anchor, mode);
        let flipped_focus = self.get_flipped(&range.focus);
        let mut focus_candidates = self.get_anchor_candidates(&flipped_focus, mode);
        let mut seen_start = std::collections::HashSet::new();
        let mut removed_nodes = Vec::new();
        let mut it = self.iter_node_carets(&range, mode);
        while let Some(caret) = it.next(self) {
            match caret {
                PointCaret::Child { origin, .. } => {
                    seen_start.insert(origin);
                }
                PointCaret::Sibling { origin, .. }
                    if !self.node(origin).is_element() || seen_start.contains(&origin) =>
                {
                    removed_nodes.push(origin);
                }
                _ => {}
            }
        }
        let mut removed_parents: Vec<NodeKey> = Vec::new();
        for &node in &removed_nodes {
            if let Some(parent) = self.node(node).parent
                && !seen_start.contains(&parent)
                && !removed_parents.contains(&parent)
            {
                removed_parents.push(parent);
            }
            self.remove_from_parent(node);
        }
        for parent in removed_parents {
            if !self.can_be_empty(parent)
                && !self.is_root_or_shadow_root(Some(parent))
                && self.is_empty(parent)
                && self.is_attached(parent)
            {
                self.remove(parent);
            }
        }
        for slice in self.get_text_slices(&range).into_iter().flatten() {
            let origin = slice.caret.origin();
            if !self.has_node(origin) {
                continue;
            }
            let content_size = self.get_text_content_size(origin) as i64;
            let caret_before = self.rewind_sibling_caret(&PointCaret::Sibling {
                origin,
                dir: CaretDirection::Next,
            });
            let mode_t = self.text_get_mode(origin);
            if (slice.distance.abs() == content_size && remove_empty_slices)
                || (mode_t == TextMode::Token && slice.distance != 0)
            {
                self.caret_remove(&caret_before);
            } else if slice.distance != 0 {
                remove_empty_slices = true;
                let mut next_caret = self.remove_text_slice(&slice);
                if mode_t == TextMode::Segmented {
                    let src = next_caret.origin();
                    let text = self.get_text_content(src);
                    let plain = self.create_text_node(&text);
                    let style = self.text_get_style(src).to_string();
                    let format = self.text_get_format(src);
                    self.text_set_style(plain, &style);
                    self.text_set_format(plain, format);
                    self.caret_replace_or_insert(&caret_before, plain, false);
                    next_caret = self.get_text_point_caret(
                        plain,
                        CaretDirection::Next,
                        TextOffset::At(next_caret.text_offset().unwrap_or(0)),
                    );
                }
                if origin == anchor_candidates[0].origin() {
                    anchor_candidates[0] = next_caret;
                }
                if origin == focus_candidates[0].origin() {
                    focus_candidates[0] = self.get_flipped(&next_caret);
                }
            }
        }
        let anchor_candidate = anchor_candidates
            .iter()
            .find(|c| self.is_caret_attached(c))
            .map(|c| self.normalize_caret(*c));
        let focus_candidate = focus_candidates
            .iter()
            .find(|c| self.is_caret_attached(c))
            .map(|c| self.normalize_caret(*c));
        if let Some((anchor_block, focus_block)) =
            self.get_block_merge_targets(anchor_candidate, focus_candidate, &seen_start)
        {
            let children = self.get_children(focus_block);
            self.caret_splice(
                &PointCaret::Child {
                    origin: anchor_block,
                    dir: CaretDirection::Previous,
                },
                0,
                &children,
                CaretDirection::Next,
            );
            let mut parent = self.node(focus_block).parent;
            self.remove_with(focus_block, true);
            while let Some(p) = parent {
                if !self.is_empty(p) {
                    break;
                }
                let next = self.node(p).parent;
                self.remove_with(p, true);
                parent = next;
            }
        } else if let Some(fc) = focus_candidate {
            let focus_block = self.get_block_from_caret(&fc);
            if let Some(fb) = focus_block {
                let fb_parent = self.node(fb).parent;
                let topmost_shadow = self
                    .get_parents(fb)
                    .into_iter()
                    .rev()
                    .find(|p| self.is_shadow_root_node(Some(*p)));
                if let Some(fbp) = fb_parent
                    && !fbp.is_root()
                    && self.is_empty(fb)
                    && seen_start.contains(&fb)
                    && topmost_shadow.is_none_or(|t| seen_start.contains(&t))
                {
                    self.remove_with(fb, true);
                    let mut parent = Some(fbp);
                    while let Some(p) = parent {
                        if p.is_root() || !self.is_empty(p) {
                            break;
                        }
                        let grand = self.node(p).parent;
                        if let Some(g) = grand
                            && g.is_root()
                            && self.get_children_size(g) <= 1
                            && self.can_be_empty(p)
                        {
                            break;
                        }
                        self.remove_with(p, true);
                        parent = grand;
                    }
                }
            }
        }
        if self
            .restore_empty_container_paragraph(range_container, range_container_child)
            .is_none()
            && let Some(rc) = range_container
            && !self.is_attached(rc)
        {
            self.restore_empty_container_paragraph(Some(NodeKey::ROOT), None);
        }
        let best = anchor_candidate
            .into_iter()
            .chain(focus_candidate)
            .chain(anchor_candidates.iter().copied())
            .chain(focus_candidates.iter().copied())
            .find(|c| self.is_caret_attached(c));
        match best {
            Some(b) => {
                let n = self.normalize_caret(b);
                let anchor = self.get_caret_in_direction(&n, initial.direction);
                self.get_collapsed_caret_range(anchor)
            }
            None => {
                panic!("$removeTextFromCaretRange: selection was lost, could not find a new anchor")
            }
        }
    }

    /// $restoreEmptyContainerParagraph(container, removedChild): an empty
    /// root (or a shadow root that lost its block) gets a paragraph.
    pub fn restore_empty_container_paragraph(
        &mut self,
        container: Option<NodeKey>,
        removed_child: Option<NodeKey>,
    ) -> Option<NodeKey> {
        let c = container?;
        if !self.is_root_or_shadow_root(Some(c)) || !self.has_node(c) || !self.is_attached(c) {
            return None;
        }
        let empty = if c.is_root() {
            self.get_children_size(c) == 0
        } else {
            self.is_empty(c)
        };
        if !empty {
            return None;
        }
        if !(c.is_root() || removed_child.is_some_and(|r| self.has_node(r) && self.is_block(r))) {
            return None;
        }
        let p = self.create_paragraph_node();
        self.append(c, &[p]);
        Some(p)
    }
}

/// Which edge $splitAtPointCaretNext asks $shouldSplit about.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum SplitEdge {
    /// 'first'
    First,
    /// 'last'
    Last,
}

/// A $shouldSplit predicate.
pub type ShouldSplit = fn(&Cx, NodeKey, SplitEdge) -> bool;

/// SplitAtPointCaretNextOptions.
#[derive(Copy, Clone)]
pub struct SplitOptions {
    /// rootMode (default 'shadowRoot').
    pub root_mode: RootMode,
    /// $shouldSplit (default: always).
    pub should_split: ShouldSplit,
    /// removeEmptyDestination (default false).
    pub remove_empty_destination: bool,
}

fn always_split(_: &Cx, _: NodeKey, _: SplitEdge) -> bool {
    true
}

fn never_split(_: &Cx, _: NodeKey, _: SplitEdge) -> bool {
    false
}

impl Default for SplitOptions {
    fn default() -> Self {
        Self {
            root_mode: RootMode::ShadowRoot,
            should_split: always_split,
            remove_empty_destination: false,
        }
    }
}

impl SplitOptions {
    /// {$shouldSplit: () => false}.
    pub fn no_split() -> Self {
        Self {
            should_split: never_split,
            ..Self::default()
        }
    }
}

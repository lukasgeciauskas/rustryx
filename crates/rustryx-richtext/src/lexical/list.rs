//! Lists: ListNode and ListItemNode behaviour, their transforms, and
//! @lexical/list's operations and registration ($insertList, $removeList,
//! indent and outdent, Enter in an empty item, registerList, the check list's
//! model parts).
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): @lexical/list/src/LexicalListNode.ts,
//! LexicalListItemNode.ts, formatList.ts, utils.ts, registerList.ts,
//! checkList.ts (the parts without a DOM).

use super::caret::{CaretDirection, PointCaret, RootMode, SplitOptions};
use super::commands::*;
use super::cx::Cx;
use super::editor::{Editor, Unregister, merge_register};
use super::node::*;
use super::selection::{PointRef, PointType, Selection};

/// INSERT_UNORDERED_LIST_COMMAND.
pub const INSERT_UNORDERED_LIST_COMMAND: Command<()> =
    Command::new("INSERT_UNORDERED_LIST_COMMAND");
/// INSERT_ORDERED_LIST_COMMAND.
pub const INSERT_ORDERED_LIST_COMMAND: Command<()> = Command::new("INSERT_ORDERED_LIST_COMMAND");
/// INSERT_CHECK_LIST_COMMAND.
pub const INSERT_CHECK_LIST_COMMAND: Command<()> = Command::new("INSERT_CHECK_LIST_COMMAND");
/// REMOVE_LIST_COMMAND.
pub const REMOVE_LIST_COMMAND: Command<()> = Command::new("REMOVE_LIST_COMMAND");
/// UPDATE_LIST_START_COMMAND's payload.
#[derive(Clone, Debug)]
pub struct UpdateListStart {
    /// The list.
    pub list_node_key: NodeKey,
    /// Its new start.
    pub new_start: f64,
}
/// UPDATE_LIST_START_COMMAND.
pub const UPDATE_LIST_START_COMMAND: Command<UpdateListStart> =
    Command::new("UPDATE_LIST_START_COMMAND");

impl Cx {
    // -----------------------------------------------------------------------
    // ListNode
    // -----------------------------------------------------------------------

    /// $isListNode.
    pub fn is_list_node(&self, key: impl Into<Option<NodeKey>>) -> bool {
        key.into()
            .is_some_and(|k| self.node(k).ty == NodeType::List)
    }

    /// $isListItemNode.
    pub fn is_list_item_node(&self, key: impl Into<Option<NodeKey>>) -> bool {
        key.into()
            .is_some_and(|k| self.node(k).ty == NodeType::ListItem)
    }

    /// ListNode.getListType.
    pub fn list_get_list_type(&self, key: NodeKey) -> ListType {
        self.node(key)
            .list()
            .map(|l| l.list_type)
            .unwrap_or_default()
    }

    /// ListNode.setListType (the tag follows).
    pub fn list_set_list_type(&mut self, key: NodeKey, list_type: ListType) {
        if let NodeExt::List(l) = &mut self.get_writable(key).ext {
            l.list_type = list_type;
        }
    }

    /// ListNode.getStart.
    pub fn list_get_start(&self, key: NodeKey) -> f64 {
        self.node(key).list().map_or(1.0, |l| l.start)
    }

    /// ListNode.setStart.
    pub fn list_set_start(&mut self, key: NodeKey, start: f64) {
        if let NodeExt::List(l) = &mut self.get_writable(key).ext {
            l.start = start;
        }
    }

    /// ListNode.getTag: "ol" or "ul".
    pub fn list_get_tag(&self, key: NodeKey) -> &'static str {
        self.list_get_list_type(key).tag()
    }

    // -----------------------------------------------------------------------
    // ListItemNode
    // -----------------------------------------------------------------------

    /// ListItemNode.getValue.
    pub fn list_item_get_value(&self, key: NodeKey) -> f64 {
        self.node(key).list_item().map_or(1.0, |l| l.value)
    }

    /// ListItemNode.setValue.
    pub fn list_item_set_value(&mut self, key: NodeKey, value: f64) {
        if let NodeExt::ListItem(l) = &mut self.get_writable(key).ext {
            l.value = value;
        }
    }

    /// ListItemNode.getChecked: a boolean in a check list, None elsewhere.
    pub fn list_item_get_checked(&self, key: NodeKey) -> Option<bool> {
        let parent = self.node(key).parent;
        let is_check = parent.is_some_and(|p| {
            self.node(p).ty == NodeType::List && self.list_get_list_type(p) == ListType::Check
        });
        if is_check {
            Some(
                self.node(key)
                    .list_item()
                    .and_then(|l| l.checked)
                    .unwrap_or(false),
            )
        } else {
            None
        }
    }

    /// ListItemNode.setChecked.
    pub fn list_item_set_checked(&mut self, key: NodeKey, checked: Option<bool>) {
        if let NodeExt::ListItem(l) = &mut self.get_writable(key).ext {
            l.checked = checked;
        }
    }

    /// ListItemNode.toggleChecked.
    pub fn list_item_toggle_checked(&mut self, key: NodeKey) {
        let c = self
            .node(key)
            .list_item()
            .and_then(|l| l.checked)
            .unwrap_or(false);
        self.list_item_set_checked(key, Some(!c));
    }

    pub(crate) fn list_item_get_indent(&self, key: NodeKey) -> u32 {
        let parent = self.node(key).parent;
        if parent.is_none() || !self.is_attached(key) {
            return self.node(key).element().map_or(0, |e| e.indent);
        }
        let parent = parent.expect("parent");
        let mut list_parent = self.get_parent_or_throw(parent);
        let mut level = 0;
        while self.node(list_parent).ty == NodeType::ListItem {
            let p = self.get_parent_or_throw(list_parent);
            list_parent = self.get_parent_or_throw(p);
            level += 1;
        }
        level
    }

    pub(crate) fn list_item_set_indent(&mut self, key: NodeKey, indent: u32) {
        let mut current = self.list_item_get_indent(key);
        while current != indent {
            if current < indent {
                self.handle_indent(key);
                current += 1;
            } else {
                self.handle_outdent(key);
                current -= 1;
            }
        }
    }

    pub(crate) fn list_item_remove(&mut self, key: NodeKey, preserve_empty_parent: bool) {
        let prev = self.node(key).prev;
        let next = self.node(key).next;
        self.remove_node(key, true, preserve_empty_parent);
        if let (Some(p), Some(n)) = (prev, next)
            && self.is_nested_list_node(p)
            && self.is_nested_list_node(n)
        {
            let pl = self.get_first_child(p).expect("list");
            let nl = self.get_first_child(n).expect("list");
            if self.list_get_list_type(pl) == self.list_get_list_type(nl) {
                self.merge_lists(pl, nl);
                self.remove(n);
            }
        }
    }

    pub(crate) fn list_item_replace(
        &mut self,
        key: NodeKey,
        with: NodeKey,
        include_children: bool,
    ) -> NodeKey {
        if self.node(with).ty == NodeType::ListItem {
            return self.node_replace(key, with, false);
        }
        self.set_indent(key, 0);
        let list = self.get_parent_or_throw(key);
        if self.node(list).ty != NodeType::List {
            return with;
        }
        let e = self.node(list).element().expect("element").clone();
        if e.first == Some(key) {
            self.insert_before(list, with);
        } else if e.last == Some(key) {
            self.insert_after(list, with);
        } else {
            let new_list = self.copy_node(list);
            let mut next = self.node(key).next;
            while let Some(n) = next {
                next = self.node(n).next;
                self.append(new_list, &[n]);
            }
            self.insert_after(list, with);
            self.insert_after(with, new_list);
        }
        let mut prev_size = 0;
        if include_children {
            if !self.node(with).is_element() {
                panic!("includeChildren should only be true for ElementNodes");
            }
            prev_size = self.get_children_size(with);
            let children = self.get_children(key);
            self.splice(with, prev_size, 0, &children);
        }
        if include_children
            && self.node(with).is_element()
            && let Some(sel) = self.range_selection().cloned()
        {
            for (which, p) in [(PointRef::Anchor, sel.anchor), (PointRef::Focus, sel.focus)] {
                if p.key == key && p.ty == PointType::Element {
                    self.set_selection_point(which, with, prev_size + p.offset, PointType::Element);
                }
            }
        }
        self.remove(key);
        if self.get_children_size(list) == 0 {
            self.remove(list);
        }
        with
    }

    pub(crate) fn list_item_insert_after(
        &mut self,
        key: NodeKey,
        node: NodeKey,
        restore_selection: bool,
    ) -> NodeKey {
        let list = self.get_parent_or_throw(key);
        if self.node(list).ty != NodeType::List {
            panic!("insertAfter: list node is not parent of list item node");
        }
        if self.node(node).ty == NodeType::ListItem {
            return self.node_insert_after(key, node, restore_selection);
        }
        let siblings = self.get_next_siblings(key);
        self.insert_after_with(list, node, restore_selection);
        if !siblings.is_empty() {
            let new_list = self.copy_node(list);
            let first = siblings[0];
            if self.list_get_list_type(new_list) == ListType::Number
                && self.node(first).ty == NodeType::ListItem
            {
                let start = self.list_item_get_value(first);
                self.list_set_start(new_list, start);
            }
            for s in siblings {
                self.append(new_list, &[s]);
            }
            self.insert_after_with(node, new_list, restore_selection);
        }
        node
    }

    pub(crate) fn list_item_collapse_at_start(&mut self, key: NodeKey) -> bool {
        if self.is_nested_list_node(key) {
            return false;
        }
        let list = self.get_parent_or_throw(key);
        let list_parent = self.get_parent_or_throw(list);
        if self.node(list_parent).ty == NodeType::ListItem {
            self.handle_outdent(key);
            return true;
        }
        let paragraph = self.create_paragraph_node();
        let children = self.get_children(key);
        self.append(paragraph, &children);
        let next_siblings = self.get_next_siblings(key);
        if !next_siblings.is_empty() {
            let new_list = self.copy_node(list);
            self.append(new_list, &next_siblings);
            self.insert_after(list, new_list);
        }
        self.insert_after(list, paragraph);
        self.remove(key);
        if self.get_children_size(list) == 0 {
            self.remove(list);
        }
        self.select_start(paragraph);
        true
    }

    /// ListNode's $transform: merge the next list of the same type, then
    /// renumber the items.
    pub(crate) fn list_node_transform(&mut self, key: NodeKey) {
        self.merge_next_sibling_list_if_same_type(key);
        if self.has_node(key) && self.is_attached(key) {
            self.update_children_list_item_value(key);
        }
    }

    /// ListItemNode's $transform: a list item outside a list gets wrapped in
    /// one (with its adjacent list item siblings).
    pub(crate) fn list_item_node_transform(&mut self, key: NodeKey) {
        let Some(parent) = self.node(key).parent else {
            return;
        };
        if self.node(parent).ty == NodeType::List {
            if self.list_get_list_type(parent) != ListType::Check
                && self.list_item_get_checked(key).is_some()
            {
                self.list_item_set_checked(key, None);
            }
            return;
        }
        let new_parent = self.create_parent_element_node(key);
        if self.node(new_parent).ty != NodeType::List {
            panic!("ListItemNode.createParentElementNode() must return a ListNode");
        }
        let mut children = vec![key];
        for dir in [CaretDirection::Previous, CaretDirection::Next] {
            children.reverse();
            let start = PointCaret::Sibling { origin: key, dir };
            let mut it = self.sibling_carets(&start);
            while let Some(c) = it.next(self) {
                if self.node(c.origin()).ty != NodeType::ListItem {
                    break;
                }
                children.push(c.origin());
            }
        }
        self.insert_before(key, new_parent);
        self.splice(new_parent, 0, 0, &children);
        if !self.is_root_or_shadow_root(Some(parent)) {
            let caret = self.rewind_sibling_caret(&PointCaret::Sibling {
                origin: new_parent,
                dir: CaretDirection::Next,
            });
            let opts = SplitOptions {
                remove_empty_destination: true,
                ..SplitOptions::no_split()
            };
            self.insert_node_to_nearest_root_at_caret(new_parent, &caret, &opts);
            if self.has_node(parent) && self.is_empty(parent) && self.is_attached(parent) {
                self.remove(parent);
            }
        }
    }

    // -----------------------------------------------------------------------
    // utils.ts
    // -----------------------------------------------------------------------

    /// $isNestedListNode: a list item whose first child is a list.
    pub fn is_nested_list_node(&self, key: impl Into<Option<NodeKey>>) -> bool {
        key.into().is_some_and(|k| {
            self.node(k).ty == NodeType::ListItem
                && self
                    .get_first_child(k)
                    .is_some_and(|c| self.node(c).ty == NodeType::List)
        })
    }

    /// $getListDepth.
    pub fn get_list_depth(&self, list: NodeKey) -> u32 {
        let mut depth = 1;
        let mut parent = self.node(list).parent;
        while let Some(p) = parent {
            if self.node(p).ty == NodeType::ListItem {
                let pl = self.node(p).parent;
                if let Some(pl) = pl.filter(|k| self.node(*k).ty == NodeType::List) {
                    depth += 1;
                    parent = self.node(pl).parent;
                    continue;
                }
                panic!("A ListItemNode must have a ListNode for a parent.");
            }
            return depth;
        }
        depth
    }

    /// $getTopListNode.
    pub fn get_top_list_node(&self, item: NodeKey) -> NodeKey {
        let Some(parent) = self
            .node(item)
            .parent
            .filter(|p| self.node(*p).ty == NodeType::List)
        else {
            panic!("A ListItemNode must have a ListNode for a parent.");
        };
        let mut list = parent;
        let mut p = Some(parent);
        while let Some(x) = p {
            p = self.node(x).parent;
            if let Some(y) = p
                && self.node(y).ty == NodeType::List
            {
                list = y;
            }
        }
        list
    }

    /// $isLastItemInList.
    pub fn is_last_item_in_list(&self, item: NodeKey) -> bool {
        if self
            .get_first_child(item)
            .is_some_and(|c| self.node(c).ty == NodeType::List)
        {
            return false;
        }
        let mut is_last = true;
        let mut parent = Some(item);
        while let Some(p) = parent {
            if self.node(p).ty == NodeType::ListItem && self.node(p).next.is_some() {
                is_last = false;
            }
            parent = self.node(p).parent;
        }
        is_last
    }

    /// $getAllListItems: the leaf items of a list, nested ones flattened.
    pub fn get_all_list_items(&self, list: NodeKey) -> Vec<NodeKey> {
        let mut out = Vec::new();
        for item in self.get_children(list) {
            if self.node(item).ty != NodeType::ListItem {
                continue;
            }
            match self.get_first_child(item) {
                Some(f) if self.node(f).ty == NodeType::List => {
                    out.extend(self.get_all_list_items(f))
                }
                _ => out.push(item),
            }
        }
        out
    }

    /// $findNearestListItemNode.
    pub fn find_nearest_list_item_node(&self, key: NodeKey) -> Option<NodeKey> {
        let mut n = Some(key);
        while let Some(k) = n {
            if self.node(k).ty == NodeType::ListItem {
                return Some(k);
            }
            n = self.node(k).parent;
        }
        None
    }

    /// $removeHighestEmptyListParent.
    pub fn remove_highest_empty_list_parent(&mut self, sublist: NodeKey) {
        let mut ptr = sublist;
        while self.node(ptr).next.is_none() && self.node(ptr).prev.is_none() {
            let Some(parent) = self.node(ptr).parent else {
                break;
            };
            if !matches!(self.node(parent).ty, NodeType::ListItem | NodeType::List) {
                break;
            }
            ptr = parent;
        }
        self.remove(ptr);
    }

    // -----------------------------------------------------------------------
    // formatList.ts
    // -----------------------------------------------------------------------

    fn is_selecting_empty_list_item(&self, anchor_node: NodeKey, nodes: &[NodeKey]) -> bool {
        self.node(anchor_node).ty == NodeType::ListItem
            && (nodes.is_empty()
                || (nodes.len() == 1
                    && nodes[0] == anchor_node
                    && self.get_children_size(anchor_node) == 0))
    }

    fn new_list_from(&mut self, list: NodeKey, list_type: ListType) -> NodeKey {
        if self.node(list).ty == NodeType::List {
            let c = self.copy_node(list);
            self.list_set_list_type(c, list_type);
            c
        } else {
            self.create_list_node(list_type, 1.0)
        }
    }

    fn element_append_raw(&mut self, node: NodeKey, nodes: &[NodeKey]) {
        let size = self.get_children_size(node);
        self.splice(node, size, 0, nodes);
    }

    /// $insertList(listType): turns the selected blocks into a list.
    pub fn insert_list(&mut self, list_type: ListType) {
        let Some(sel) = self.get_selection().cloned() else {
            return;
        };
        let mut nodes = self.selection_nodes_of(&sel);
        if let Selection::Range(r) = &sel {
            let anchor_node = r.anchor.key;
            let anchor_parent = self.node(anchor_node).parent;
            if self.is_root_or_shadow_root(Some(anchor_node)) {
                match self.get_first_child(anchor_node) {
                    Some(f) => {
                        self.select_start(f);
                        nodes = self.selection_get_nodes();
                    }
                    None => {
                        let p = self.create_paragraph_node();
                        self.append(anchor_node, &[p]);
                        self.select(p, None, None);
                        nodes = self.selection_get_nodes();
                    }
                }
            } else if self.is_selecting_empty_list_item(anchor_node, &nodes) {
                if self.is_root_or_shadow_root(anchor_parent) {
                    let list = self.create_list_node(list_type, 1.0);
                    self.replace(anchor_node, list, false);
                    let item = self.create_list_item_node(None);
                    if self.node(anchor_node).is_element() {
                        let f = self.get_format_type(anchor_node);
                        self.element_set_format(item, f);
                        let i = self.get_indent(anchor_node);
                        self.set_indent(item, i);
                    }
                    self.append(list, &[item]);
                } else if self.node(anchor_node).ty == NodeType::ListItem {
                    let parent = self.get_parent_or_throw(anchor_node);
                    let list = self.new_list_from(parent, list_type);
                    let children = self.get_children(parent);
                    self.element_append_raw(list, &children);
                    self.replace(parent, list, false);
                }
                return;
            }
        }
        let mut handled: Vec<NodeKey> = Vec::new();
        for node in nodes {
            if !self.has_node(node) {
                continue;
            }
            if self.node(node).is_element()
                && self.is_empty(node)
                && self.node(node).ty != NodeType::ListItem
                && !handled.contains(&node)
            {
                self.create_list_or_merge(node, list_type);
                continue;
            }
            let mut parent = if self.node(node).is_leaf() {
                self.node(node).parent
            } else if self.node(node).ty == NodeType::ListItem && self.is_empty(node) {
                Some(node)
            } else {
                None
            };
            while let Some(p) = parent {
                if self.node(p).ty == NodeType::List {
                    if !handled.contains(&p) {
                        let new_list = self.new_list_from(p, list_type);
                        let children = self.get_children(p);
                        self.element_append_raw(new_list, &children);
                        self.replace(p, new_list, false);
                        handled.push(p);
                    }
                    break;
                } else {
                    let next_parent = self.node(p).parent;
                    if self.is_root_or_shadow_root(next_parent) && !handled.contains(&p) {
                        handled.push(p);
                        self.create_list_or_merge(p, list_type);
                        break;
                    }
                    parent = next_parent;
                }
            }
        }
    }

    fn create_list_or_merge(&mut self, node: NodeKey, list_type: ListType) -> NodeKey {
        if self.node(node).ty == NodeType::List {
            return node;
        }
        let prev = self.node(node).prev;
        let next = self.node(node).next;
        let item = self.create_list_item_node(None);
        let children = self.get_children(node);
        self.element_append_raw(item, &children);
        let target;
        if let Some(p) = prev.filter(|p| {
            self.node(*p).ty == NodeType::List && self.list_get_list_type(*p) == list_type
        }) {
            self.append(p, &[item]);
            if let Some(n) = next.filter(|n| {
                self.node(*n).ty == NodeType::List && self.list_get_list_type(*n) == list_type
            }) {
                let nc = self.get_children(n);
                self.element_append_raw(p, &nc);
                self.remove(n);
            }
            target = p;
        } else if let Some(n) = next.filter(|n| {
            self.node(*n).ty == NodeType::List && self.list_get_list_type(*n) == list_type
        }) {
            let first = self.get_first_child_or_throw(n);
            self.insert_before(first, item);
            target = n;
        } else {
            let list = self.create_list_node(list_type, 1.0);
            self.append(list, &[item]);
            self.replace(node, list, false);
            target = list;
        }
        let f = self.get_format_type(node);
        self.element_set_format(item, f);
        let i = self.get_indent(node);
        self.set_indent(item, i);
        if let Some(sel) = self.range_selection().cloned() {
            if sel.anchor.key == target {
                self.set_selection_point(
                    PointRef::Anchor,
                    item,
                    sel.anchor.offset,
                    PointType::Element,
                );
            }
            if sel.focus.key == target {
                self.set_selection_point(
                    PointRef::Focus,
                    item,
                    sel.focus.offset,
                    PointType::Element,
                );
            }
        }
        self.remove(node);
        target
    }

    /// mergeLists(list1, list2): list2's items move to list1's end.
    pub fn merge_lists(&mut self, list1: NodeKey, list2: NodeKey) {
        let item1 = self.get_last_child(list1);
        let item2 = self.get_first_child(list2);
        if let (Some(a), Some(b)) = (item1, item2)
            && self.is_nested_list_node(a)
            && self.is_nested_list_node(b)
        {
            let la = self.get_first_child(a).expect("list");
            let lb = self.get_first_child(b).expect("list");
            if self.list_get_list_type(la) == self.list_get_list_type(lb) {
                self.merge_lists(la, lb);
                self.remove(b);
            }
        }
        let to_merge = self.get_children(list2);
        if !to_merge.is_empty() {
            self.append(list1, &to_merge);
        }
        self.remove(list2);
    }

    /// $removeList: the selected lists become paragraphs.
    pub fn remove_list(&mut self) {
        let Some(sel) = self.range_selection().cloned() else {
            return;
        };
        let mut lists: Vec<NodeKey> = Vec::new();
        let nodes = self.selection_nodes_of(&Selection::Range(sel.clone()));
        let anchor_node = sel.anchor.key;
        if self.is_selecting_empty_list_item(anchor_node, &nodes) {
            lists.push(self.get_top_list_node(anchor_node));
        } else {
            for n in nodes {
                if self.node(n).is_leaf()
                    && let Some(item) = self.find_nearest_list_item_node(n)
                {
                    let top = self.get_top_list_node(item);
                    if !lists.contains(&top) {
                        lists.push(top);
                    }
                }
            }
        }
        for list in lists {
            let mut insertion_point = list;
            for item in self.get_all_list_items(list) {
                let sel = self.rs_opt();
                let paragraph = self.create_paragraph_node();
                if let Some(s) = &sel {
                    self.element_set_text_style(paragraph, &s.style);
                    self.element_set_text_format(paragraph, s.format);
                }
                let f = self.get_format_type(item);
                self.element_set_format(paragraph, f);
                let i = self.get_indent(item);
                self.set_indent(paragraph, i);
                let d = self.get_direction(item);
                self.element_set_direction(paragraph, d);
                let st = self.get_element_style(item).to_string();
                self.element_set_style(paragraph, &st);
                let children = self.get_children(item);
                self.element_append_raw(paragraph, &children);
                self.insert_after(insertion_point, paragraph);
                insertion_point = paragraph;
                let s = self.rs_opt();
                if let Some(s) = s {
                    let target = self.normalize_caret(PointCaret::Child {
                        origin: paragraph,
                        dir: CaretDirection::Next,
                    });
                    if item == s.anchor.key {
                        self.set_point_from_caret(PointRef::Anchor, &target);
                    }
                    if item == s.focus.key {
                        self.set_point_from_caret(PointRef::Focus, &target);
                    }
                }
                self.remove(item);
            }
            self.remove(list);
        }
    }

    fn rs_opt(&self) -> Option<super::selection::RangeSelection> {
        self.range_selection().cloned()
    }

    /// updateChildrenListItemValue: numbers the items from the list's start.
    pub fn update_children_list_item_value(&mut self, list: NodeKey) {
        let not_check = self.list_get_list_type(list) != ListType::Check;
        let mut value = self.list_get_start(list);
        for child in self.get_children(list) {
            if self.node(child).ty == NodeType::ListItem {
                if self.list_item_get_value(child) != value {
                    self.list_item_set_value(child, value);
                }
                if not_check
                    && self
                        .node(child)
                        .list_item()
                        .and_then(|l| l.checked)
                        .is_some()
                {
                    self.list_item_set_checked(child, None);
                }
                if !self
                    .get_first_child(child)
                    .is_some_and(|c| self.node(c).ty == NodeType::List)
                {
                    value += 1.0;
                }
            }
        }
    }

    /// mergeNextSiblingListIfSameType.
    pub fn merge_next_sibling_list_if_same_type(&mut self, list: NodeKey) {
        if let Some(next) = self.node(list).next
            && self.node(next).ty == NodeType::List
            && self.list_get_list_type(list) == self.list_get_list_type(next)
        {
            self.merge_lists(list, next);
        }
    }

    /// $handleIndent(listItem): nests the item one level deeper.
    pub fn handle_indent(&mut self, item: NodeKey) {
        if self.is_nested_list_node(item) {
            return;
        }
        let parent = self.node(item).parent;
        let next = self.node(item).next;
        let prev = self.node(item).prev;
        if self.is_nested_list_node(next) && self.is_nested_list_node(prev) {
            let p = prev.expect("prev");
            let n = next.expect("next");
            let inner = self.get_first_child(p).expect("list");
            if self.node(inner).ty == NodeType::List {
                self.append(inner, &[item]);
                let next_inner = self.get_first_child(n);
                if let Some(ni) = next_inner.filter(|ni| {
                    self.node(*ni).ty == NodeType::List
                        && self.list_get_list_type(inner) == self.list_get_list_type(*ni)
                }) {
                    let children = self.get_children(ni);
                    self.element_append_raw(inner, &children);
                    self.remove(n);
                }
            }
        } else if self.is_nested_list_node(next) {
            let inner = self.get_first_child(next.expect("next")).expect("list");
            if self.node(inner).ty == NodeType::List
                && let Some(f) = self.get_first_child(inner)
            {
                self.insert_before(f, item);
            }
        } else if self.is_nested_list_node(prev) {
            let inner = self.get_first_child(prev.expect("prev")).expect("list");
            if self.node(inner).ty == NodeType::List {
                self.append(inner, &[item]);
            }
        } else if let Some(p) = parent.filter(|p| self.node(*p).ty == NodeType::List) {
            let new_item = self.copy_node(item);
            let new_list = self.copy_node(p);
            self.append(new_item, &[new_list]);
            self.append(new_list, &[item]);
            if let Some(pr) = prev {
                self.insert_after(pr, new_item);
            } else if let Some(nx) = next {
                self.insert_before(nx, new_item);
            } else {
                self.append(p, &[new_item]);
            }
        }
    }

    /// $handleOutdent(listItem): moves the item one level up.
    pub fn handle_outdent(&mut self, item: NodeKey) {
        if self.is_nested_list_node(item) {
            return;
        }
        let parent_list = self.node(item).parent;
        let grand = parent_list.and_then(|p| self.node(p).parent);
        let great = grand.and_then(|g| self.node(g).parent);
        let (Some(pl), Some(g), Some(gg)) = (parent_list, grand, great) else {
            return;
        };
        if !(self.node(gg).ty == NodeType::List
            && self.node(g).ty == NodeType::ListItem
            && self.node(pl).ty == NodeType::List)
        {
            return;
        }
        let first = self.get_first_child(pl);
        let last = self.get_last_child(pl);
        if first == Some(item) {
            self.insert_before(g, item);
            if self.is_empty(pl) {
                self.remove(g);
            }
        } else if last == Some(item) {
            self.insert_after(g, item);
            if self.is_empty(pl) {
                self.remove(g);
            }
        } else {
            let prev_item = self.copy_node(item);
            let prev_list = self.copy_node(pl);
            self.append(prev_item, &[prev_list]);
            for s in self.get_previous_siblings(item) {
                self.append(prev_list, &[s]);
            }
            let next_item = self.copy_node(item);
            let next_list = self.copy_node(pl);
            self.append(next_item, &[next_list]);
            let ns = self.get_next_siblings(item);
            self.element_append_raw(next_list, &ns);
            self.insert_before(g, prev_item);
            self.insert_after(g, next_item);
            self.replace(g, item, false);
        }
    }

    /// $handleListInsertParagraph(restoreNumbering): Enter in an empty list
    /// item leaves the list (or the nesting level); true when it acted.
    pub fn handle_list_insert_paragraph(&mut self, restore_numbering: bool) -> bool {
        let Some(sel) = self.range_selection().cloned() else {
            return false;
        };
        if !sel.is_collapsed() {
            return false;
        }
        let anchor = sel.anchor.key;
        let mut list_item = None;
        if self.node(anchor).ty == NodeType::ListItem && self.get_children_size(anchor) == 0 {
            list_item = Some(anchor);
        } else if self.node(anchor).is_text() {
            let parent = self.node(anchor).parent;
            if let Some(p) = parent.filter(|p| self.node(*p).ty == NodeType::ListItem)
                && self.get_children(p).iter().all(|&c| {
                    self.node(c).is_text()
                        && rustryx_theme::authoring::js::js_trim(self.node(c).text_str()).is_empty()
                })
            {
                list_item = Some(p);
            }
        }
        let Some(item) = list_item else {
            return false;
        };
        let top = self.get_top_list_node(item);
        let parent = self
            .node(item)
            .parent
            .filter(|p| self.node(*p).ty == NodeType::List);
        let Some(parent) = parent else {
            panic!("A ListItemNode must have a ListNode for a parent.");
        };
        let grand = self.node(parent).parent;
        let replacement;
        if self.is_root_or_shadow_root(grand) {
            replacement = self.create_paragraph_node();
            self.insert_after(top, replacement);
        } else if let Some(g) = grand.filter(|g| self.node(*g).ty == NodeType::ListItem) {
            replacement = self.copy_node(g);
            self.insert_after(g, replacement);
        } else {
            return false;
        }
        self.element_set_text_style(replacement, &sel.style);
        self.element_set_text_format(replacement, sel.format);
        self.select(replacement, None, None);
        let next_siblings = self.get_next_siblings(item);
        if !next_siblings.is_empty() {
            let new_start = if restore_numbering {
                self.list_item_get_value(item)
            } else {
                1.0
            };
            let new_list = self.copy_node(parent);
            self.list_set_start(new_list, new_start);
            if self.node(replacement).ty == NodeType::ListItem {
                let new_item = self.copy_node(replacement);
                self.append(new_item, &[new_list]);
                self.insert_after(replacement, new_item);
            } else {
                self.insert_after(replacement, new_list);
            }
            self.append(new_list, &next_siblings);
        }
        self.remove_highest_empty_list_parent(item);
        true
    }

    /// findCheckListItemSibling (checkList.ts): the next or previous check
    /// list item, across nesting.
    pub fn find_check_list_item_sibling(&self, item: NodeKey, backward: bool) -> Option<NodeKey> {
        let mut sibling = if backward {
            self.node(item).prev
        } else {
            self.node(item).next
        };
        let mut parent = Some(item);
        while sibling.is_none() && parent.is_some_and(|p| self.node(p).ty == NodeType::ListItem) {
            parent = self
                .node(self.get_parent_or_throw(parent.expect("p")))
                .parent;
            if let Some(p) = parent {
                sibling = if backward {
                    self.node(p).prev
                } else {
                    self.node(p).next
                };
            }
        }
        while let Some(s) = sibling.filter(|s| self.node(*s).ty == NodeType::ListItem) {
            let first = if backward {
                self.get_last_child(s)
            } else {
                self.get_first_child(s)
            };
            match first {
                Some(f) if self.node(f).ty == NodeType::List => {
                    sibling = if backward {
                        self.get_last_child(f)
                    } else {
                        self.get_first_child(f)
                    };
                }
                _ => return Some(s),
            }
        }
        None
    }
}

/// registerList(editor, {restoreNumbering}): the list commands, Enter in an
/// empty item, Backspace at an item's start, and the transforms that keep an
/// item's text format and style in step with its first text.
pub fn register_list(editor: &Editor, restore_numbering: bool) -> Unregister {
    merge_register(vec![
        editor.register_command(
            &INSERT_ORDERED_LIST_COMMAND,
            |cx, _| {
                cx.insert_list(ListType::Number);
                true
            },
            COMMAND_PRIORITY_LOW,
        ),
        editor.register_command(
            &UPDATE_LIST_START_COMMAND,
            |cx, payload| {
                let k = payload.list_node_key;
                if !cx.has_node(k) || cx.node(k).ty != NodeType::List {
                    return false;
                }
                if cx.list_get_list_type(k) == ListType::Number {
                    cx.list_set_start(k, payload.new_start);
                    cx.update_children_list_item_value(k);
                }
                true
            },
            COMMAND_PRIORITY_LOW,
        ),
        editor.register_command(
            &INSERT_UNORDERED_LIST_COMMAND,
            |cx, _| {
                cx.insert_list(ListType::Bullet);
                true
            },
            COMMAND_PRIORITY_LOW,
        ),
        editor.register_command(
            &REMOVE_LIST_COMMAND,
            |cx, _| {
                cx.remove_list();
                true
            },
            COMMAND_PRIORITY_LOW,
        ),
        editor.register_command(
            &INSERT_PARAGRAPH_COMMAND,
            move |cx, _| cx.handle_list_insert_paragraph(restore_numbering),
            COMMAND_PRIORITY_LOW,
        ),
        editor.register_command(
            &KEY_BACKSPACE_COMMAND,
            |cx, event| {
                let Some(sel) = cx.range_selection().cloned() else {
                    return false;
                };
                if !sel.is_collapsed() || sel.anchor.offset != 0 {
                    return false;
                }
                let mut current = sel.anchor.key;
                while cx.node(current).ty != NodeType::ListItem {
                    if cx.node(current).prev.is_some() {
                        return false;
                    }
                    match cx.node(current).parent {
                        Some(p) => current = p,
                        None => return false,
                    }
                }
                if cx.collapse_at_start(current) {
                    event.prevent_default();
                    return true;
                }
                false
            },
            COMMAND_PRIORITY_BEFORE_EDITOR,
        ),
        editor.register_node_transform("listitem", |cx, node| match cx.get_first_child(node) {
            Some(first) => {
                if cx.node(first).is_text() {
                    let style = cx.text_get_style(first).to_string();
                    let format = cx.text_get_format(first);
                    if cx.get_element_text_style(node) != style {
                        cx.element_set_text_style(node, &style);
                    }
                    if cx.get_element_text_format(node) != format {
                        cx.element_set_text_format(node, format);
                    }
                }
            }
            None => {
                if let Some(sel) = cx.range_selection().cloned()
                    && (sel.style != cx.get_element_text_style(node)
                        || sel.format != cx.get_element_text_format(node))
                    && sel.is_collapsed()
                    && sel.anchor.key == node
                {
                    cx.element_set_text_style(node, &sel.style);
                    cx.element_set_text_format(node, sel.format);
                }
            }
        }),
        editor.register_node_transform("text", |cx, node| {
            let parent = cx.node(node).parent;
            if let Some(p) = parent.filter(|p| cx.node(*p).ty == NodeType::ListItem)
                && cx.get_first_child(p) == Some(node)
            {
                let style = cx.text_get_style(node).to_string();
                let format = cx.text_get_format(node);
                if style != cx.get_element_text_style(p) || format != cx.get_element_text_format(p)
                {
                    cx.element_set_text_style(p, &style);
                    cx.element_set_text_format(p, format);
                }
            }
        }),
    ])
}

/// registerListStrictIndentTransform(editor): items may nest at most one
/// level deeper than the item before them.
pub fn register_list_strict_indent_transform(editor: &Editor) -> Unregister {
    editor.register_node_transform("list", |cx, list| {
        let mut queue = vec![list];
        while !queue.is_empty() {
            let node = queue.remove(0);
            if !cx.has_node(node) || cx.node(node).ty != NodeType::List {
                continue;
            }
            for child in cx.get_children(node) {
                if cx.node(child).ty == NodeType::ListItem {
                    format_list_indent_strict(cx, child);
                    if let Some(f) = cx
                        .get_first_child(child)
                        .filter(|f| cx.node(*f).ty == NodeType::List)
                    {
                        queue.push(f);
                    }
                }
            }
        }
    })
}

fn format_list_indent_strict(cx: &mut Cx, item: NodeKey) {
    let list = cx.node(item).parent;
    if cx
        .get_first_child(item)
        .is_some_and(|f| cx.node(f).ty == NodeType::List)
        || !list.is_some_and(|l| cx.node(l).ty == NodeType::List)
    {
        return;
    }
    let list = list.expect("list");
    let mut starting = None;
    let mut n = Some(item);
    while let Some(k) = n {
        if cx.node(k).ty == NodeType::ListItem
            && cx
                .node(k)
                .parent
                .is_some_and(|p| cx.node(p).ty == NodeType::List)
            && cx
                .node(k)
                .prev
                .is_some_and(|p| cx.node(p).ty == NodeType::ListItem)
        {
            starting = Some(k);
            break;
        }
        n = cx.node(k).parent;
    }
    match starting {
        None if cx.get_indent(item) > 0 => cx.set_indent(item, 0),
        Some(s) => {
            if let Some(prev) = cx
                .node(s)
                .prev
                .filter(|p| cx.node(*p).ty == NodeType::ListItem)
            {
                let mut end = prev;
                let mut first = cx.get_first_child(end);
                while let Some(f) = first.filter(|f| cx.node(*f).ty == NodeType::List) {
                    match cx
                        .get_last_child(f)
                        .filter(|l| cx.node(*l).ty == NodeType::ListItem)
                    {
                        Some(l) => {
                            end = l;
                            first = cx.get_first_child(end);
                        }
                        None => break,
                    }
                }
                if let Some(end_list) = cx
                    .node(end)
                    .parent
                    .filter(|p| cx.node(*p).ty == NodeType::List)
                {
                    let prev_depth = cx.get_list_depth(end_list);
                    let depth = cx.get_list_depth(list);
                    if prev_depth + 1 < depth {
                        cx.set_indent(item, prev_depth);
                    }
                }
            }
        }
        None => {}
    }
}

/// registerCheckList's model parts: INSERT_CHECK_LIST_COMMAND. The focus,
/// click and arrow handling of a checkbox is the view's (the GPUI layer
/// toggles with [Cx::list_item_toggle_checked] and walks items with
/// [Cx::find_check_list_item_sibling]).
pub fn register_check_list(editor: &Editor) -> Unregister {
    editor.register_command(
        &INSERT_CHECK_LIST_COMMAND,
        |cx, _| {
            cx.insert_list(ListType::Check);
            true
        },
        COMMAND_PRIORITY_LOW,
    )
}

#[allow(dead_code)]
fn unused(_: RootMode) {}

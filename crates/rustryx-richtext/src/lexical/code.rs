//! Code blocks: CodeNode's Enter behaviour, the flat line helpers, and the
//! code indentation commands (Tab, Shift+Tab, Alt+arrows to move lines,
//! arrows at the block's edges, Home and End within a line).
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): @lexical/code-core/src/CodeNode.ts
//! (insertNewAfter, $exitCodeNodeOnEnter), FlatStructureUtils.ts,
//! CodeIndentation.ts (registerCodeIndentation).

use super::caret::{CaretDirection, PointCaret, TextOffset};
use super::commands::*;
use super::cx::Cx;
use super::editor::{Editor, Unregister, merge_register};
use super::node::*;
use super::selection::{Point, PointRef, PointType, RangeSelection, Selection};

/// DEFAULT_CODE_LANGUAGE.
pub const DEFAULT_CODE_LANGUAGE: &str = "javascript";

impl Cx {
    /// $isCodeNode.
    pub fn is_code_node(&self, key: impl Into<Option<NodeKey>>) -> bool {
        key.into()
            .is_some_and(|k| self.node(k).ty == NodeType::Code)
    }

    /// $isCodeHighlightNode.
    pub fn is_code_highlight_node(&self, key: impl Into<Option<NodeKey>>) -> bool {
        key.into()
            .is_some_and(|k| self.node(k).ty == NodeType::CodeHighlight)
    }

    /// $isTabNode.
    pub fn is_tab_node(&self, key: impl Into<Option<NodeKey>>) -> bool {
        key.into().is_some_and(|k| self.node(k).ty == NodeType::Tab)
    }

    /// CodeNode.getLanguage.
    pub fn code_get_language(&self, key: NodeKey) -> Option<&str> {
        self.node(key).code().and_then(|c| c.language.as_deref())
    }

    /// CodeNode.setLanguage (an empty language is none).
    pub fn code_set_language(&mut self, key: NodeKey, language: Option<&str>) {
        let l = language.filter(|l| !l.is_empty()).map(str::to_string);
        if let NodeExt::Code(c) = &mut self.get_writable(key).ext {
            c.language = l;
        }
    }

    /// CodeNode.setTheme.
    pub fn code_set_theme(&mut self, key: NodeKey, theme: Option<&str>) {
        let t = theme.filter(|l| !l.is_empty()).map(str::to_string);
        if let NodeExt::Code(c) = &mut self.get_writable(key).ext {
            c.theme = t;
        }
    }

    /// CodeNode.setIsSyntaxHighlightSupported.
    pub fn code_set_is_syntax_highlight_supported(&mut self, key: NodeKey, supported: bool) {
        if let NodeExt::Code(c) = &mut self.get_writable(key).ext {
            c.is_syntax_highlight_supported = supported;
        }
    }

    /// CodeHighlightNode.setHighlightType.
    pub fn code_highlight_set_highlight_type(
        &mut self,
        key: NodeKey,
        highlight_type: Option<&str>,
    ) {
        let h = highlight_type.filter(|l| !l.is_empty()).map(str::to_string);
        if let NodeExt::CodeHighlight(x) = &mut self.get_writable(key).ext {
            *x = h;
        }
    }

    /// $exitCodeNodeOnEnter(selection): Enter after two trailing line breaks
    /// leaves the code block for a new paragraph.
    pub fn exit_code_node_on_enter(&mut self, sel: &RangeSelection) -> Option<NodeKey> {
        let anchor = sel.anchor;
        if sel.is_collapsed() && anchor.ty == PointType::Element {
            let code = anchor.key;
            if self.node(code).ty == NodeType::Code {
                let size = self.get_children_size(code);
                if size >= 2 && anchor.offset == size {
                    let last = self.get_last_child(code);
                    if let Some(l) = last
                        && self.node(l).is_line_break()
                        && self
                            .node(l)
                            .prev
                            .is_some_and(|p| self.node(p).is_line_break())
                    {
                        let new = self.create_paragraph_node();
                        self.splice(code, size - 2, 2, &[]);
                        self.insert_after_with(code, new, false);
                        self.select(new, None, None);
                        return Some(new);
                    }
                }
            }
        }
        None
    }

    /// CodeNode.insertNewAfter: a line break that keeps the line's leading
    /// tabs and spaces (without the code extension Lexical first tries
    /// $exitCodeNodeOnEnter, as upstream's editor runs it).
    pub(crate) fn code_insert_new_after(
        &mut self,
        _key: NodeKey,
        sel: &RangeSelection,
    ) -> Option<NodeKey> {
        if let Some(el) = self.exit_code_node_on_enter(sel) {
            return Some(el);
        }
        let anchor = sel.anchor;
        let focus = sel.focus;
        let first_point = if self.point_is_before(&anchor, &focus) {
            anchor
        } else {
            focus
        };
        let first_node = first_point.key;
        if self.node(first_node).is_text() {
            let mut node = Some(self.get_first_code_node_of_line(first_node));
            let mut insert_nodes = Vec::new();
            loop {
                match node {
                    Some(n) if self.node(n).ty == NodeType::Tab => {
                        insert_nodes.push(self.create_tab_node());
                        node = self.node(n).next;
                    }
                    Some(n) if self.node(n).ty == NodeType::CodeHighlight => {
                        let text = self.node(n).text_str().to_string();
                        let spaces = text.bytes().take_while(|b| *b == b' ').count();
                        if spaces != 0 {
                            let s = " ".repeat(spaces);
                            insert_nodes.push(self.create_code_highlight_node(&s, None));
                        }
                        if spaces != text.len() {
                            break;
                        }
                        node = self.node(n).next;
                    }
                    _ => break,
                }
            }
            let split = self.split_text(first_node, &[anchor.offset]);
            let split0 = split.first().copied().unwrap_or(first_node);
            let x = if anchor.offset == 0 { 0 } else { 1 };
            let index = self.get_index_within_parent(split0).unwrap_or(0) + x;
            let code = self.get_parent_or_throw(first_node);
            let lb = self.create_line_break_node();
            let mut to_insert = vec![lb];
            to_insert.extend(insert_nodes.iter().copied());
            self.splice(code, index, 0, &to_insert);
            if let Some(&last) = insert_nodes.last() {
                self.select(last, None, None);
            } else if anchor.offset == 0 {
                self.select_previous(split0, None, None);
            } else {
                let next = self.node(split0).next.expect("line break");
                self.select_next(next, Some(0), Some(0));
            }
        }
        if self.has_node(first_node) && self.node(first_node).ty == NodeType::Code {
            let offset = sel.anchor.offset;
            let lb = self.create_line_break_node();
            self.splice(first_node, offset, 0, &[lb]);
            self.select(first_node, Some(offset + 1), Some(offset + 1));
        }
        None
    }

    fn last_matching_code_node(&self, anchor: NodeKey, dir: CaretDirection) -> NodeKey {
        let mut matching = anchor;
        let mut caret = Some(PointCaret::Sibling {
            origin: anchor,
            dir,
        });
        while let Some(c) = caret {
            let o = c.origin();
            if !matches!(self.node(o).ty, NodeType::CodeHighlight | NodeType::Tab) {
                break;
            }
            matching = o;
            caret = self.get_adjacent_caret(&c);
        }
        matching
    }

    /// $getFirstCodeNodeOfLine.
    pub fn get_first_code_node_of_line(&self, anchor: NodeKey) -> NodeKey {
        self.last_matching_code_node(anchor, CaretDirection::Previous)
    }

    /// $getLastCodeNodeOfLine.
    pub fn get_last_code_node_of_line(&self, anchor: NodeKey) -> NodeKey {
        self.last_matching_code_node(anchor, CaretDirection::Next)
    }

    /// $getCodeLineDirection.
    pub fn get_code_line_direction(&self, anchor: NodeKey) -> Option<Direction> {
        let start = self.get_first_code_node_of_line(anchor);
        let end = self.get_last_code_node_of_line(anchor);
        let mut node = Some(start);
        while let Some(n) = node {
            if self.node(n).ty == NodeType::CodeHighlight
                && let Some(d) = text_direction(self.node(n).text_str())
            {
                return Some(d);
            }
            if n == end {
                break;
            }
            node = self.node(n).next;
        }
        if let Some(p) = self.node(start).parent
            && self.node(p).is_element()
        {
            return self.get_direction(p);
        }
        None
    }

    /// $getStartOfCodeInLine: the first non-blank code in the line, for Home.
    pub fn get_start_of_code_in_line(
        &self,
        anchor: NodeKey,
        offset: usize,
    ) -> Option<(NodeKey, usize)> {
        let mut last: Option<(NodeKey, usize)> = None;
        let mut last_non_blank: Option<(NodeKey, usize)> = None;
        let mut node = anchor;
        let mut node_offset = offset;
        let mut text = self.node(anchor).text_str().as_bytes().to_vec();
        loop {
            if node_offset == 0 {
                let Some(prev) = self.node(node).prev else {
                    break;
                };
                if !matches!(
                    self.node(prev).ty,
                    NodeType::CodeHighlight | NodeType::Tab | NodeType::LineBreak
                ) {
                    panic!("Expected a valid Code Node: CodeHighlightNode, TabNode, LineBreakNode");
                }
                node = prev;
                if self.node(node).is_line_break() {
                    last = Some((node, 1));
                    break;
                }
                node_offset = self.get_text_content_size(node).saturating_sub(1);
                text = self.node(node).text_str().as_bytes().to_vec();
            } else {
                node_offset -= 1;
            }
            let ch = text.get(node_offset).copied();
            if self.node(node).ty == NodeType::CodeHighlight && ch != Some(b' ') {
                last_non_blank = Some((node, node_offset));
            }
        }
        if last_non_blank.is_some() {
            return last_non_blank;
        }
        let mut at_anchor: Option<u8> = None;
        if offset < self.get_text_content_size(anchor) {
            if self.node(anchor).ty == NodeType::CodeHighlight {
                at_anchor = self.node(anchor).text_str().as_bytes().get(offset).copied();
            }
        } else if let Some(n) = self
            .node(anchor)
            .next
            .filter(|n| self.node(*n).ty == NodeType::CodeHighlight)
        {
            at_anchor = self.node(n).text_str().as_bytes().first().copied();
        }
        if at_anchor.is_some_and(|c| c != b' ') {
            last
        } else {
            self.find_next_non_blank_in_line(anchor, offset).or(last)
        }
    }

    fn find_next_non_blank_in_line(
        &self,
        anchor: NodeKey,
        offset: usize,
    ) -> Option<(NodeKey, usize)> {
        let mut node = anchor;
        let mut node_offset = offset;
        let mut text = self.node(anchor).text_str().as_bytes().to_vec();
        let mut size = text.len();
        loop {
            if self.node(node).ty != NodeType::CodeHighlight || node_offset == size {
                let next = self.node(node).next?;
                if self.node(next).is_line_break() {
                    return None;
                }
                node = next;
                if self.node(node).ty == NodeType::CodeHighlight {
                    node_offset = 0;
                    text = self.node(node).text_str().as_bytes().to_vec();
                    size = text.len();
                }
            }
            if self.node(node).ty == NodeType::CodeHighlight {
                if text.get(node_offset) != Some(&b' ') {
                    return Some((node, node_offset));
                }
                node_offset += 1;
            }
        }
    }

    /// $getEndOfCodeInLine.
    pub fn get_end_of_code_in_line(&self, anchor: NodeKey) -> NodeKey {
        let last = self.get_last_code_node_of_line(anchor);
        if self.node(last).is_line_break() {
            panic!("Unexpected lineBreakNode in getEndOfCodeInLine");
        }
        last
    }

    /// $plainifyCodeContent: code highlight, tab and line break nodes for text.
    pub fn plainify_code_content(&mut self, text: &str) -> Vec<NodeKey> {
        let mut out = Vec::new();
        for part in super::range_ops::tokenize_raw_text(text) {
            match part {
                super::range_ops::RawPart::LineBreak => out.push(self.create_line_break_node()),
                super::range_ops::RawPart::Tab => out.push(self.create_tab_node()),
                super::range_ops::RawPart::Text(t) => {
                    out.push(self.create_code_highlight_node(t, None))
                }
            }
        }
        out
    }

    /// $outdentLeadingSpaces(node, tabSize, selection): strips up to tabSize
    /// leading spaces, keeping the selection's offsets in the line.
    pub fn outdent_leading_spaces(&mut self, node: NodeKey, tab_size: usize) -> bool {
        if tab_size == 0 {
            return false;
        }
        let text = self.node(node).text_str().to_string();
        let leading = text.bytes().take_while(|b| *b == b' ').count();
        if leading == 0 {
            return false;
        }
        let strip = tab_size.min(leading);
        let sel = self.range_selection().cloned();
        let old_a = sel
            .as_ref()
            .filter(|s| s.anchor.key == node && s.anchor.ty == PointType::Text)
            .map(|s| s.anchor.offset);
        let old_f = sel
            .as_ref()
            .filter(|s| s.focus.key == node && s.focus.ty == PointType::Text)
            .map(|s| s.focus.offset);
        self.splice_text(node, 0, strip, "", false);
        if let Some(a) = old_a {
            self.set_selection_point(
                PointRef::Anchor,
                node,
                a.saturating_sub(strip),
                PointType::Text,
            );
        }
        if let Some(f) = old_f {
            self.set_selection_point(
                PointRef::Focus,
                node,
                f.saturating_sub(strip),
                PointType::Text,
            );
        }
        true
    }

    fn is_selection_in_code(&self) -> bool {
        let Some(sel) = self.range_selection() else {
            return false;
        };
        let a = sel.anchor.key;
        let ac = if self.node(a).ty == NodeType::Code {
            Some(a)
        } else {
            self.node(a).parent
        };
        let f = sel.focus.key;
        let fc = if self.node(f).ty == NodeType::Code {
            Some(f)
        } else {
            self.node(f).parent
        };
        ac.is_some_and(|x| self.node(x).ty == NodeType::Code) && ac == fc
    }

    fn get_code_lines(&self) -> Vec<Vec<NodeKey>> {
        let sel = self.range_selection().cloned().expect("range");
        let nodes = self.selection_nodes_of(&Selection::Range(sel.clone()));
        let mut lines = Vec::new();
        if nodes.len() == 1 && self.node(nodes[0]).ty == NodeType::Code {
            return lines;
        }
        let mut last_line = Vec::new();
        for n in nodes {
            match self.node(n).ty {
                NodeType::LineBreak => {
                    if !last_line.is_empty() {
                        lines.push(std::mem::take(&mut last_line));
                    }
                }
                NodeType::CodeHighlight | NodeType::Tab => last_line.push(n),
                _ => panic!(
                    "Expected selection to be inside CodeBlock and consisting of CodeHighlightNode, TabNode and LineBreakNode"
                ),
            }
        }
        if !last_line.is_empty() {
            let end = if self.is_backward_of(&sel) {
                sel.anchor
            } else {
                sel.focus
            };
            if end != Point::text(last_line[0], 0) {
                lines.push(last_line);
            }
        }
        lines
    }

    /// $handleTab(shiftKey): the command Tab means in a code block (insert a
    /// tab, or indent or outdent the lines), or None outside code.
    pub fn code_handle_tab(&self, shift_key: bool) -> Option<CodeTabCommand> {
        if !self.is_selection_in_code() {
            return None;
        }
        let sel = self.range_selection().cloned().expect("range");
        let indent_or_outdent = if shift_key {
            CodeTabCommand::Outdent
        } else {
            CodeTabCommand::Indent
        };
        let tab_or_outdent = if shift_key {
            CodeTabCommand::Outdent
        } else {
            CodeTabCommand::InsertTab
        };
        if sel.anchor == sel.focus {
            return Some(tab_or_outdent);
        }
        let lines = self.get_code_lines();
        if lines.len() != 1 {
            return Some(indent_or_outdent);
        }
        let line = &lines[0];
        let (first, last) = if self.is_backward_of(&sel) {
            (sel.focus, sel.anchor)
        } else {
            (sel.anchor, sel.focus)
        };
        let first_of_line = self.get_first_code_node_of_line(line[0]);
        let last_of_line = self.get_last_code_node_of_line(line[0]);
        let anchor_of_line = Point::text(first_of_line, 0);
        let focus_of_line = Point::text(last_of_line, self.get_text_content_size(last_of_line));
        if self.point_is_before(&first, &anchor_of_line)
            || self.point_is_before(&focus_of_line, &last)
        {
            return Some(indent_or_outdent);
        }
        if self.point_is_before(&anchor_of_line, &first)
            || self.point_is_before(&last, &focus_of_line)
        {
            return Some(tab_or_outdent);
        }
        Some(indent_or_outdent)
    }

    fn outdent_line_at_caret(&mut self, tab_size: Option<usize>) {
        let anchor = self.range_selection().expect("range").anchor.key;
        if !matches!(
            self.node(anchor).ty,
            NodeType::CodeHighlight | NodeType::Tab
        ) {
            return;
        }
        let first = self.get_first_code_node_of_line(anchor);
        if self.node(first).ty == NodeType::Tab {
            self.remove(first);
        } else if let Some(t) = tab_size
            && self.node(first).ty == NodeType::CodeHighlight
        {
            self.outdent_leading_spaces(first, t);
        }
    }

    /// $handleMultilineIndent(indent, tabSize): indents or outdents the code
    /// lines the selection touches; false outside code.
    pub fn code_handle_multiline_indent(&mut self, indent: bool, tab_size: Option<usize>) -> bool {
        if !self.is_selection_in_code() {
            return false;
        }
        let lines = self.get_code_lines();
        let sel = self.range_selection().cloned().expect("range");
        if lines.is_empty() && sel.is_collapsed() {
            if indent {
                let tab = self.create_tab_node();
                self.selection_insert_nodes(&[tab]);
            } else {
                self.outdent_line_at_caret(tab_size);
            }
            return true;
        }
        if lines.is_empty() && indent && self.range_text_content(&sel) == "\n" {
            let tab = self.create_tab_node();
            let lb = self.create_line_break_node();
            let backward = self.is_backward_of(&sel);
            self.selection_insert_nodes(&[tab, lb]);
            let a = self.get_text_point_caret(tab, CaretDirection::Next, TextOffset::At(0));
            let f = self.normalize_caret(PointCaret::Sibling {
                origin: lb,
                dir: CaretDirection::Next,
            });
            let r = self.get_caret_range(a, f);
            let dir = if backward {
                CaretDirection::Previous
            } else {
                CaretDirection::Next
            };
            let r = self.get_caret_range_in_direction(&r, dir);
            self.set_selection_from_caret_range(&r);
            return true;
        }
        for (i, line) in lines.iter().enumerate() {
            if line.is_empty() {
                continue;
            }
            let mut first = line[0];
            if i == 0 {
                first = self.get_first_code_node_of_line(first);
            }
            if indent {
                let tab = self.create_tab_node();
                self.insert_before(first, tab);
                if i == 0 {
                    let sel = self.range_selection().cloned().expect("range");
                    let which = if self.is_backward_of(&sel) {
                        PointRef::Focus
                    } else {
                        PointRef::Anchor
                    };
                    let p = if which == PointRef::Focus {
                        sel.focus
                    } else {
                        sel.anchor
                    };
                    if p == Point::text(first, 0) {
                        self.set_selection_point(which, tab, 0, PointType::Text);
                    }
                }
            } else if self.node(first).ty == NodeType::Tab {
                self.remove(first);
            } else if let Some(t) = tab_size
                && self.node(first).ty == NodeType::CodeHighlight
            {
                self.outdent_leading_spaces(first, t);
            }
        }
        true
    }

    /// $handleShiftLines(up, event): Alt+arrow moves the selected code lines;
    /// a plain arrow at the block's first or last line leaves it.
    pub fn code_handle_shift_lines(&mut self, arrow_is_up: bool, event: &KeyEvent) -> bool {
        let Some(sel) = self.range_selection().cloned() else {
            return false;
        };
        let (anchor, focus) = (sel.anchor, sel.focus);
        let (an, fnode) = (anchor.key, focus.key);
        if !self.is_selection_in_code()
            || !matches!(self.node(an).ty, NodeType::CodeHighlight | NodeType::Tab)
            || !matches!(self.node(fnode).ty, NodeType::CodeHighlight | NodeType::Tab)
        {
            return false;
        }
        if !event.alt_key {
            if sel.is_collapsed() {
                let code = self.get_parent_or_throw(an);
                if arrow_is_up && anchor.offset == 0 && self.node(an).prev.is_none() {
                    if self.node(code).prev.is_none() {
                        self.select_previous(code, None, None);
                        event.prevent_default();
                        return false;
                    }
                } else if !arrow_is_up
                    && anchor.offset == self.get_text_content_size(an)
                    && self.node(an).next.is_none()
                    && self.node(code).next.is_none()
                {
                    self.select_next(code, None, None);
                    event.prevent_default();
                    return false;
                }
            }
            return false;
        }
        let (start, end) = if self.is_before(an, fnode) {
            (
                self.get_first_code_node_of_line(an),
                self.get_last_code_node_of_line(fnode),
            )
        } else {
            (
                self.get_first_code_node_of_line(fnode),
                self.get_last_code_node_of_line(an),
            )
        };
        let range = self.get_nodes_between(start, end);
        for &n in &range {
            if !matches!(
                self.node(n).ty,
                NodeType::CodeHighlight | NodeType::Tab | NodeType::LineBreak
            ) {
                return false;
            }
        }
        event.prevent_default();
        event.stop_propagation();
        let linebreak = if arrow_is_up {
            self.node(start).prev
        } else {
            self.node(end).next
        };
        let Some(lb) = linebreak.filter(|l| self.node(*l).is_line_break()) else {
            return true;
        };
        let sibling = if arrow_is_up {
            self.node(lb).prev
        } else {
            self.node(lb).next
        };
        let Some(sib) = sibling else {
            return true;
        };
        let adjacent_blank = self.node(sib).is_line_break();
        let maybe_insertion = if !adjacent_blank
            && matches!(self.node(sib).ty, NodeType::CodeHighlight | NodeType::Tab)
        {
            Some(if arrow_is_up {
                self.get_first_code_node_of_line(sib)
            } else {
                self.get_last_code_node_of_line(sib)
            })
        } else {
            None
        };
        let mut insertion = maybe_insertion.unwrap_or(sib);
        self.remove(lb);
        for &n in &range {
            self.remove(n);
        }
        if adjacent_blank {
            for &n in &range {
                self.insert_after(insertion, n);
                insertion = n;
            }
            self.insert_after(insertion, lb);
        } else if arrow_is_up {
            for &n in &range {
                self.insert_before(insertion, n);
            }
            self.insert_before(insertion, lb);
        } else {
            self.insert_after(insertion, lb);
            insertion = lb;
            for &n in &range {
                self.insert_after(insertion, n);
                insertion = n;
            }
        }
        self.set_text_node_range(an, anchor.offset, fnode, focus.offset);
        true
    }

    /// $handleMoveTo(toStart, event): Home and End inside a code line.
    pub fn code_handle_move_to(&mut self, is_move_to_start: bool, event: &KeyEvent) -> bool {
        let Some(sel) = self.range_selection().cloned() else {
            return false;
        };
        let (anchor, focus) = (sel.anchor, sel.focus);
        if !self.is_selection_in_code()
            || !matches!(
                self.node(anchor.key).ty,
                NodeType::CodeHighlight | NodeType::Tab
            )
            || !matches!(
                self.node(focus.key).ty,
                NodeType::CodeHighlight | NodeType::Tab
            )
        {
            return false;
        }
        let focus_line = focus.key;
        let dir = self.get_code_line_direction(focus_line);
        let move_to_start = if dir == Some(Direction::Rtl) {
            !is_move_to_start
        } else {
            is_move_to_start
        };
        if move_to_start {
            match self.get_start_of_code_in_line(focus_line, focus.offset) {
                Some((node, offset)) => {
                    if self.node(node).is_line_break() {
                        self.select_next(node, Some(0), Some(0));
                    } else {
                        self.set_text_node_range(node, offset, node, offset);
                    }
                }
                None => {
                    let p = self.get_parent_or_throw(focus_line);
                    self.select_start(p);
                }
            }
        } else {
            let node = self.get_end_of_code_in_line(focus_line);
            self.select(node, None, None);
        }
        if event.shift_key {
            self.set_selection_point(PointRef::Anchor, anchor.key, anchor.offset, anchor.ty);
        }
        event.prevent_default();
        event.stop_propagation();
        true
    }
}

/// What Tab means in a code block ($handleTab's command).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum CodeTabCommand {
    /// INSERT_TAB_COMMAND.
    InsertTab,
    /// INDENT_CONTENT_COMMAND.
    Indent,
    /// OUTDENT_CONTENT_COMMAND.
    Outdent,
}

/// getTextDirection: the first strong character's direction.
pub fn text_direction(text: &str) -> Option<Direction> {
    let is_rtl = |c: char| matches!(c as u32, 0x0591..=0x07FF | 0xFB1D..=0xFDFD | 0xFE70..=0xFEFC);
    let is_ltr = |c: char| {
        matches!(c as u32, 0x41..=0x5A | 0x61..=0x7A | 0xC0..=0xD6 | 0xD8..=0xF6 | 0xF8..=0x2B8 | 0x300..=0x590 | 0x800..=0x1FFF | 0x200E | 0x2C00..=0xFB1C | 0xFE00..=0xFE6F | 0xFEFD..=0xFFFF)
            || (c as u32) > 0xFFFF
    };
    for c in text.chars() {
        if is_rtl(c) {
            return Some(Direction::Rtl);
        }
        if is_ltr(c) {
            break;
        }
    }
    for c in text.chars() {
        if is_ltr(c) {
            return Some(Direction::Ltr);
        }
        if is_rtl(c) {
            break;
        }
    }
    None
}

/// registerCodeIndentation(editor, tabSize): the code block's Tab, indent,
/// arrow and Home/End commands (CodeIndentExtension). Upstream's editor
/// does not register it (its own code plugins handle Tab).
pub fn register_code_indentation(editor: &Editor, tab_size: Option<usize>) -> Unregister {
    let ed = editor.clone();
    merge_register(vec![
        editor.register_command(
            &KEY_TAB_COMMAND,
            move |cx, event| {
                let Some(cmd) = cx.code_handle_tab(event.shift_key) else {
                    return false;
                };
                event.prevent_default();
                let _ = &ed;
                match cmd {
                    CodeTabCommand::InsertTab => cx.dispatch_command(&INSERT_TAB_COMMAND, &()),
                    CodeTabCommand::Indent => cx.dispatch_command(&INDENT_CONTENT_COMMAND, &()),
                    CodeTabCommand::Outdent => cx.dispatch_command(&OUTDENT_CONTENT_COMMAND, &()),
                };
                true
            },
            COMMAND_PRIORITY_LOW,
        ),
        editor.register_command(
            &INSERT_TAB_COMMAND,
            |cx, _| {
                if !cx.is_selection_in_code() {
                    return false;
                }
                let tab = cx.create_tab_node();
                cx.insert_nodes(&[tab]);
                true
            },
            COMMAND_PRIORITY_LOW,
        ),
        editor.register_command(
            &INDENT_CONTENT_COMMAND,
            |cx, _| cx.code_handle_multiline_indent(true, None),
            COMMAND_PRIORITY_LOW,
        ),
        editor.register_command(
            &OUTDENT_CONTENT_COMMAND,
            move |cx, _| cx.code_handle_multiline_indent(false, tab_size),
            COMMAND_PRIORITY_LOW,
        ),
        editor.register_command(
            &KEY_ARROW_UP_COMMAND,
            |cx, event| {
                let Some(sel) = cx.range_selection().cloned() else {
                    return false;
                };
                let an = sel.anchor.key;
                if !cx.is_selection_in_code() {
                    return false;
                }
                let parent = cx.node(an).parent;
                if sel.is_collapsed()
                    && sel.anchor.offset == 0
                    && cx.node(an).prev.is_none()
                    && parent.is_some_and(|p| {
                        cx.node(p).ty == NodeType::Code && cx.node(p).prev.is_none()
                    })
                {
                    event.prevent_default();
                    return true;
                }
                cx.code_handle_shift_lines(true, event)
            },
            COMMAND_PRIORITY_LOW,
        ),
        editor.register_command(
            &KEY_ARROW_DOWN_COMMAND,
            |cx, event| {
                let Some(sel) = cx.range_selection().cloned() else {
                    return false;
                };
                let an = sel.anchor.key;
                if !cx.is_selection_in_code() {
                    return false;
                }
                let parent = cx.get_parent_or_throw(an);
                if sel.is_collapsed()
                    && sel.anchor.offset == cx.get_text_content_size(an)
                    && cx.node(an).next.is_none()
                    && cx.node(parent).ty == NodeType::Code
                    && cx.node(parent).next.is_none()
                {
                    event.prevent_default();
                    return true;
                }
                cx.code_handle_shift_lines(false, event)
            },
            COMMAND_PRIORITY_LOW,
        ),
        editor.register_command(
            &MOVE_TO_START,
            |cx, event| cx.code_handle_move_to(true, event),
            COMMAND_PRIORITY_LOW,
        ),
        editor.register_command(
            &MOVE_TO_END,
            |cx, event| cx.code_handle_move_to(false, event),
            COMMAND_PRIORITY_LOW,
        ),
    ])
}

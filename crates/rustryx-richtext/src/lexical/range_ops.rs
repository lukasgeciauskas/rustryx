//! Editing through the selection: the RangeSelection methods (insertText,
//! removeText, deleteCharacter, insertNodes, insertParagraph, formatText,
//! extract, getNodes, getTextContent, ...), NodeSelection's, and the
//! selection helpers ($insertNodes, $generateNodesFromRawText,
//! $normalizeSelection, $selectAll, $setTextFormat).
//!
//! Each selection_* method acts on the active selection, as Lexical's
//! methods act on the selection $getSelection() returns.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): lexical/src/LexicalSelection.ts,
//! lexical/src/LexicalNormalization.ts ($normalizeSelection),
//! lexical/src/LexicalUtils.ts ($selectAll, $shouldInsertTextAfterOrBeforeTextNode).

use std::collections::HashSet;

use unicode_segmentation::UnicodeSegmentation;

use super::caret::{CaretDirection, PointCaret, RootMode, SplitOptions};
use super::cx::Cx;
use super::node::*;
use super::selection::{NodeSelection, Point, PointRef, PointType, RangeSelection, Selection};

/// How a selection moves or extends (modify's alter).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Alter {
    /// 'move'
    Move,
    /// 'extend'
    Extend,
}

/// modify's granularity.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Granularity {
    /// 'character'
    Character,
    /// 'word'
    Word,
    /// 'lineboundary'
    LineBoundary,
}

impl Cx {
    fn rs(&self) -> RangeSelection {
        match self.range_selection() {
            Some(r) => r.clone(),
            None => panic!("expected a range selection"),
        }
    }

    // -----------------------------------------------------------------------
    // Reading
    // -----------------------------------------------------------------------

    /// getNodes of any selection.
    pub fn selection_nodes_of(&self, sel: &Selection) -> Vec<NodeKey> {
        match sel {
            Selection::Range(r) => {
                let range = self.get_caret_range_in_direction(
                    &self.caret_range_from_selection(r),
                    CaretDirection::Next,
                );
                self.get_nodes_from_caret_range_compat(&range)
            }
            Selection::Node(n) => n
                .nodes
                .iter()
                .copied()
                .filter(|k| self.has_node(*k))
                .collect(),
            Selection::Table(t) => self.table_selection_get_nodes(t),
        }
    }

    /// getNodes of the active selection ([] without one).
    pub fn selection_get_nodes(&self) -> Vec<NodeKey> {
        match self.get_selection() {
            Some(s) => self.selection_nodes_of(s),
            None => Vec::new(),
        }
    }

    fn get_nodes_from_caret_range_compat(&self, range: &super::caret::CaretRange) -> Vec<NodeKey> {
        let mut nodes: Vec<NodeKey> = Vec::new();
        let [before, after] = self.get_text_slices(range);
        if let Some(b) = before {
            nodes.push(b.caret.origin());
        }
        let mut seen_ancestors: Vec<NodeKey> = Vec::new();
        let mut seen_elements: HashSet<NodeKey> = HashSet::new();
        let mut it = self.iter_node_carets(range, RootMode::Root);
        while let Some(caret) = it.next(self) {
            match caret {
                PointCaret::Child { origin, .. } => {
                    if nodes.is_empty() {
                        if !seen_ancestors.contains(&origin) {
                            seen_ancestors.push(origin);
                        }
                    } else {
                        seen_elements.insert(origin);
                        nodes.push(origin);
                    }
                }
                _ => {
                    let origin = caret.origin();
                    if !self.node(origin).is_element() || !seen_elements.contains(&origin) {
                        nodes.push(origin);
                    }
                }
            }
        }
        if let Some(a) = after {
            nodes.push(a.caret.origin());
        }
        if let PointCaret::Sibling { origin, .. } = range.focus
            && self.node(origin).is_element()
            && self.get_node_at_caret(&range.focus).is_none()
        {
            let mut reverse = Some(PointCaret::Child {
                origin,
                dir: CaretDirection::Previous,
            });
            while let Some(rc) = reverse {
                if !(rc.is_child()
                    && seen_ancestors.contains(&rc.origin())
                    && !self.is_empty(rc.origin())
                    && nodes.last() == Some(&rc.origin()))
                {
                    break;
                }
                seen_ancestors.retain(|k| *k != rc.origin());
                nodes.pop();
                reverse = self.get_adjacent_child_caret(Some(rc));
            }
        }
        while nodes.len() > 1 {
            let last = *nodes.last().expect("non-empty");
            if self.node(last).is_element()
                && !(seen_elements.contains(&last)
                    || self.is_empty(last)
                    || seen_ancestors.contains(&last))
            {
                nodes.pop();
                continue;
            }
            break;
        }
        if nodes.is_empty() && self.caret_range_is_collapsed(range) {
            let norm = self.normalize_caret(range.anchor);
            let flipped = self.normalize_caret(self.get_flipped(&range.anchor));
            let candidate = |c: &PointCaret| -> Option<NodeKey> {
                if c.is_text() {
                    Some(c.origin())
                } else {
                    self.get_node_at_caret(c)
                }
            };
            let node = candidate(&norm)
                .or_else(|| candidate(&flipped))
                .unwrap_or_else(|| {
                    if self.get_node_at_caret(&range.anchor).is_some() {
                        norm.origin()
                    } else {
                        flipped.origin()
                    }
                });
            nodes.push(node);
        }
        nodes
    }

    fn character_offset(&self, p: &Point) -> usize {
        if p.ty == PointType::Text {
            return p.offset;
        }
        if p.offset == self.get_children_size(p.key) {
            self.get_text_content(p.key).len()
        } else {
            0
        }
    }

    /// $getCharacterOffsets.
    pub fn get_character_offsets(&self, anchor: &Point, focus: &Point) -> (usize, usize) {
        if anchor.ty == PointType::Element
            && focus.ty == PointType::Element
            && anchor.key == focus.key
            && anchor.offset == focus.offset
        {
            return (0, 0);
        }
        (self.character_offset(anchor), self.character_offset(focus))
    }

    /// RangeSelection.getTextContent.
    pub fn range_text_content(&self, sel: &RangeSelection) -> String {
        let nodes = self.selection_nodes_of(&Selection::Range(sel.clone()));
        if nodes.is_empty() {
            return String::new();
        }
        let first = nodes[0];
        let last = *nodes.last().expect("non-empty");
        let anchor = sel.anchor;
        let focus = sel.focus;
        let is_before = self.point_is_before(&anchor, &focus);
        let (ao, fo) = self.get_character_offsets(&anchor, &focus);
        let mut out = String::new();
        let mut prev_was_element = true;
        for &n in &nodes {
            let node = self.node(n);
            if node.is_element() && !self.is_inline(n) {
                if !prev_was_element {
                    out.push('\n');
                }
                prev_was_element = !self.is_empty(n);
            } else {
                prev_was_element = false;
                if node.is_text() {
                    let text = node.text_str();
                    let slice = |a: usize, b: usize| -> &str {
                        let a = floor_char_boundary(text, a);
                        let b = floor_char_boundary(text, b);
                        if a <= b { &text[a..b] } else { "" }
                    };
                    let t: &str = if n == first {
                        if n == last {
                            if anchor.ty != PointType::Element
                                || focus.ty != PointType::Element
                                || focus.offset == anchor.offset
                            {
                                if ao < fo {
                                    slice(ao, fo)
                                } else {
                                    slice(fo, ao)
                                }
                            } else {
                                text
                            }
                        } else if is_before {
                            slice(ao, text.len())
                        } else {
                            slice(fo, text.len())
                        }
                    } else if n == last {
                        if is_before {
                            slice(0, fo)
                        } else {
                            slice(0, ao)
                        }
                    } else {
                        text
                    };
                    out.push_str(t);
                } else if (node.is_decorator() || node.is_line_break())
                    && (n != last || !sel.is_collapsed())
                {
                    out.push_str(&self.get_text_content(n));
                }
            }
        }
        out
    }

    /// getTextContent of the active selection ($getTextContent).
    pub fn selection_get_text_content(&self) -> String {
        match self.get_selection() {
            None => String::new(),
            Some(Selection::Range(r)) => self.range_text_content(r),
            Some(Selection::Node(n)) => {
                let mut out = String::new();
                for k in n.nodes.iter().filter(|k| self.has_node(**k)) {
                    out.push_str(&self.get_text_content(*k));
                }
                out
            }
            Some(Selection::Table(t)) => self.table_selection_get_text_content(t),
        }
    }

    // -----------------------------------------------------------------------
    // Inserting text
    // -----------------------------------------------------------------------

    fn transfer_starting_element_point_to_text_point(
        &mut self,
        start: PointRef,
        end_is_same: bool,
        format: u32,
        style: &str,
    ) {
        let sp = self.selection_point(start).expect("point");
        let element = sp.key;
        let placement = self.get_child_at_index(element, sp.offset);
        let text = self.create_text_node("");
        self.text_set_format(text, format);
        self.text_set_style(text, style);
        if let Some(p) = placement.filter(|p| self.node(*p).ty == NodeType::Paragraph) {
            self.splice(p, 0, 0, &[text]);
        } else if let Some(p) = placement {
            let target = if self.is_root_or_shadow_root(Some(element)) {
                let para = self.create_paragraph_node();
                self.append(para, &[text]);
                para
            } else {
                text
            };
            self.insert_before(p, target);
        } else if self.is_root_or_shadow_root(Some(element)) {
            let last = self.get_last_child(element);
            if let Some(l) = last
                .filter(|l| self.node(*l).is_element() && !self.is_inline(*l) && self.is_empty(*l))
            {
                self.append(l, &[text]);
            } else {
                let para = self.create_paragraph_node();
                self.append(para, &[text]);
                self.append(element, &[para]);
            }
        } else {
            self.append(element, &[text]);
        }
        let other = if start == PointRef::Anchor {
            PointRef::Focus
        } else {
            PointRef::Anchor
        };
        if end_is_same {
            self.set_selection_point(other, text, 0, PointType::Text);
        }
        self.set_selection_point(start, text, 0, PointType::Text);
    }

    fn insert_text_at_point(&mut self, text: &str, format: u32, style: &str) {
        let sel = self.rs();
        let anchor_node = sel.anchor.key;
        if !self.node(anchor_node).is_text() {
            panic!("insertText: anchor is not a text node");
        }
        let offset = sel.anchor.offset;
        let new = self.create_text_node(text);
        self.text_set_format(new, format);
        self.text_set_style(new, style);
        let parent = self.get_parent_or_throw(anchor_node);
        if offset == 0 {
            if self.is_inline(parent) && self.node(anchor_node).prev.is_none() {
                self.insert_before(parent, new);
            } else {
                self.insert_before_with(anchor_node, new, false);
            }
        } else if offset == self.get_text_content_size(anchor_node) {
            if self.is_inline(parent) && self.node(anchor_node).next.is_none() {
                self.insert_after(parent, new);
            } else {
                self.insert_after_with(anchor_node, new, false);
            }
        } else {
            let parts = self.split_text(anchor_node, &[offset]);
            self.insert_after_with(parts[0], new, false);
        }
        if self.has_node(anchor_node)
            && self.node(anchor_node).text_str().is_empty()
            && self.is_attached(anchor_node)
        {
            self.remove(anchor_node);
        }
        self.select_end(new);
        if self.is_composing(new)
            && let Some(a) = self.selection_point(PointRef::Anchor)
            && a.ty == PointType::Text
        {
            self.set_selection_point(
                PointRef::Anchor,
                a.key,
                a.offset.saturating_sub(text.len()),
                a.ty,
            );
        }
    }

    /// RangeSelection.insertText(text).
    pub fn selection_insert_text(&mut self, text: &str) {
        let Some(sel) = self.range_selection().cloned() else {
            if let Some(Selection::Table(_)) = self.get_selection() {
                return;
            }
            return;
        };
        let mut format = sel.format;
        let mut style = sel.style.clone();
        if !sel.is_collapsed() {
            let first = if self.point_is_before(&sel.focus, &sel.anchor) {
                sel.focus
            } else {
                sel.anchor
            };
            if self.node(first.key).is_text() {
                format = self.text_get_format(first.key);
                style = self.text_get_style(first.key).to_string();
            }
            self.selection_remove_text();
            if let Some(r) = self.range_selection_mut() {
                r.format = format;
                r.style = style.clone();
            }
            if text.is_empty() {
                return;
            }
            if self.get_composition_key().is_none() {
                let s = self.rs();
                if s.anchor.ty == PointType::Element {
                    let same = s.anchor == s.focus;
                    self.transfer_starting_element_point_to_text_point(
                        PointRef::Anchor,
                        same,
                        format,
                        &style,
                    );
                }
                self.insert_text_at_point(text, format, &style);
                return;
            }
        }
        let s = self.rs();
        if s.anchor.ty == PointType::Element {
            let same = s.anchor == s.focus;
            self.transfer_starting_element_point_to_text_point(
                PointRef::Anchor,
                same,
                format,
                &style,
            );
        }
        let s = self.rs();
        let anchor_node = s.anchor.key;
        if !self.node(anchor_node).is_text() {
            panic!("insertText: anchor is not a text node");
        }
        let offset = s.anchor.offset;
        let anchor_parent = self.get_parent_or_throw(anchor_node);
        let anchor_size = self.get_text_content_size(anchor_node);
        let prev = self.node(anchor_node).prev;
        let next = self.node(anchor_node).next;
        let needs_redirect = self.is_token_or_segmented(anchor_node)
            || (offset == 0
                && (!self.can_insert_text_before(anchor_node)
                    || (!self.can_insert_text_before(anchor_parent) && prev.is_none())))
            || (offset == anchor_size
                && (!self.can_insert_text_after(anchor_node)
                    || (!self.can_insert_text_after(anchor_parent) && next.is_none())));
        if needs_redirect {
            if self.is_segmented(anchor_node) && offset != 0 && offset != anchor_size {
                if self.get_composition_key().is_some() {
                    self.text_set_mode(anchor_node, TextMode::Normal);
                    self.text_set_format(anchor_node, format);
                    self.text_set_style(anchor_node, &style);
                } else {
                    let content = self.node(anchor_node).text_str().to_string();
                    let replacement = self.create_text_node(&content);
                    self.text_set_format(replacement, format);
                    self.text_set_style(replacement, &style);
                    self.replace(anchor_node, replacement, false);
                    self.set_text_node_range(replacement, offset, replacement, offset);
                }
                if !text.is_empty() {
                    self.selection_insert_text(text);
                }
                return;
            }
            if text.is_empty() {
                return;
            }
            if offset == 0 {
                match prev {
                    Some(p)
                        if self.node(p).is_text()
                            && self.can_insert_text_after(p)
                            && !self.is_token_or_segmented(p) =>
                    {
                        self.select(p, None, None);
                    }
                    _ => {
                        let new = self.create_text_node("");
                        self.text_set_format(new, format);
                        self.text_set_style(new, &style);
                        if !self.can_insert_text_before(anchor_parent) {
                            self.insert_before(anchor_parent, new);
                        } else {
                            self.insert_before(anchor_node, new);
                        }
                        self.select(new, None, None);
                    }
                }
                self.selection_insert_text(text);
                return;
            } else if offset == anchor_size {
                match next {
                    Some(n)
                        if self.node(n).is_text()
                            && self.can_insert_text_before(n)
                            && !self.is_token_or_segmented(n) =>
                    {
                        self.select(n, Some(0), Some(0));
                    }
                    _ => {
                        let new = self.create_text_node("");
                        self.text_set_format(new, format);
                        self.text_set_style(new, &style);
                        if !self.can_insert_text_after(anchor_parent) {
                            self.insert_after(anchor_parent, new);
                        } else {
                            self.insert_after(anchor_node, new);
                        }
                        self.select(new, Some(0), Some(0));
                    }
                }
                self.selection_insert_text(text);
                return;
            }
            let new = self.create_text_node(text);
            self.text_set_format(new, format);
            self.text_set_style(new, &style);
            self.replace(anchor_node, new, false);
            self.select(new, None, None);
            return;
        }
        if text.is_empty() {
            return;
        }
        let parent_inline = self.is_inline(anchor_parent);
        let at_start_of_inline = parent_inline && offset == 0 && prev.is_none();
        let at_end_of_inline = parent_inline && offset == anchor_size && next.is_none();
        let format_differs = self.text_get_format(anchor_node) != format
            || self.text_get_style(anchor_node) != style;
        if at_start_of_inline || at_end_of_inline || format_differs {
            if self.node(anchor_node).text_str().is_empty()
                && !at_start_of_inline
                && !at_end_of_inline
            {
                self.text_set_format(anchor_node, format);
                self.text_set_style(anchor_node, &style);
            } else {
                self.insert_text_at_point(text, format, &style);
                return;
            }
        }
        self.splice_text(anchor_node, offset, 0, text, true);
        if self.is_composing(anchor_node)
            && let Some(a) = self.selection_point(PointRef::Anchor)
            && a.ty == PointType::Text
        {
            self.set_selection_point(
                PointRef::Anchor,
                a.key,
                a.offset.saturating_sub(text.len()),
                a.ty,
            );
        }
    }

    /// $isTokenOrSegmented.
    pub fn is_token_or_segmented(&self, key: NodeKey) -> bool {
        self.node(key).ty == NodeType::Tab || self.is_token(key) || self.is_segmented(key)
    }

    /// $isTokenOrTab.
    pub fn is_token_or_tab(&self, key: NodeKey) -> bool {
        self.node(key).ty == NodeType::Tab || self.is_token(key)
    }

    /// $shouldInsertTextAfterOrBeforeTextNode.
    pub fn should_insert_text_after_or_before_text_node(
        &self,
        sel: &RangeSelection,
        node: NodeKey,
    ) -> bool {
        if self.is_segmented(node) {
            return true;
        }
        if !sel.is_collapsed() {
            return false;
        }
        let offset = sel.anchor.offset;
        let parent = self.get_parent_or_throw(node);
        let is_token = self.is_token_or_tab(node);
        if offset == 0 {
            let prev = self.node(node).prev;
            let prev_rejects = prev.is_some_and(|p| {
                (self.node(p).is_text() || (self.node(p).is_element() && self.is_inline(p)))
                    && !self.can_insert_text_after(p)
            });
            !self.can_insert_text_before(node)
                || (!self.can_insert_text_before(parent) && !self.is_composing(node))
                || is_token
                || prev_rejects
        } else if offset == self.get_text_content_size(node) {
            !self.can_insert_text_after(node)
                || (!self.can_insert_text_after(parent) && !self.is_composing(node))
                || is_token
        } else {
            false
        }
    }

    /// RangeSelection.insertRawText: text with tabs and line breaks as nodes.
    pub fn selection_insert_raw_text(&mut self, text: &str) {
        if let Some(Selection::Table(_)) = self.get_selection() {
            self.table_selection_insert_raw_text(text);
            return;
        }
        let nodes = self.generate_nodes_from_raw_text(text);
        self.selection_insert_nodes(&nodes);
    }

    /// $generateNodesFromRawText: text, tab and line break nodes for text.
    pub fn generate_nodes_from_raw_text(&mut self, text: &str) -> Vec<NodeKey> {
        let mut nodes = Vec::new();
        for part in tokenize_raw_text(text) {
            match part {
                RawPart::LineBreak => nodes.push(self.create_line_break_node()),
                RawPart::Tab => nodes.push(self.create_tab_node()),
                RawPart::Text(t) => nodes.push(self.create_text_node(t)),
            }
        }
        nodes
    }

    // -----------------------------------------------------------------------
    // Removing text
    // -----------------------------------------------------------------------

    /// RangeSelection.removeText.
    pub fn selection_remove_text(&mut self) {
        let sel = self.rs();
        let previous_anchor_key = sel.anchor.key;
        let range = self.caret_range_from_selection(&sel);
        let new_range = self.remove_text_from_caret_range(&range, false);
        if self.range_selection().is_none() {
            let s = sel.clone_clean();
            self.state.selection = Some(Selection::Range(s));
        }
        self.update_range_selection_from_caret_range(&new_range);
        if self.selection_is_collapsed() {
            self.refresh_selection_format_and_style(previous_anchor_key);
        }
        if let Some(r) = self.range_selection_mut() {
            r.dirty = true;
        }
    }

    fn refresh_selection_format_and_style(&mut self, previous_anchor_key: NodeKey) {
        let sel = self.rs();
        if sel.anchor.key == previous_anchor_key {
            return;
        }
        let n = self.node(sel.anchor.key);
        let (format, style) = if n.is_text() {
            (
                self.text_get_format(sel.anchor.key),
                self.text_get_style(sel.anchor.key).to_string(),
            )
        } else if n.is_element() {
            (
                self.get_element_text_format(sel.anchor.key),
                self.get_element_text_style(sel.anchor.key).to_string(),
            )
        } else {
            (0, String::new())
        };
        if let Some(r) = self.range_selection_mut()
            && (r.format != format || r.style != style)
        {
            r.format = format;
            r.style = style;
            r.dirty = true;
        }
    }

    // -----------------------------------------------------------------------
    // Formatting
    // -----------------------------------------------------------------------

    /// RangeSelection.formatText(formatType, alignWithFormat) ($formatText).
    pub fn selection_format_text(&mut self, ty: TextFormatType, align_with: Option<u32>) {
        let effective = match (align_with, self.range_selection()) {
            (None, Some(r)) => Some(toggle_text_format_type(r.format, ty, None)),
            (a, _) => a,
        };
        self.update_text_format(&|f| toggle_text_format_type(f, ty, effective));
    }

    /// $setTextFormat(selection, formats): sets each listed format on or off.
    pub fn selection_set_text_format(&mut self, formats: &[(TextFormatType, bool)]) {
        if formats.is_empty() {
            return;
        }
        let entries = formats.to_vec();
        self.update_text_format(&move |mut f| {
            for (ty, on) in &entries {
                f = toggle_text_format_type(f, *ty, Some(if *on { ty.bit() } else { 0 }));
            }
            f
        });
    }

    fn inline_formattable_format(&self, key: NodeKey) -> Option<u32> {
        let n = self.node(key);
        if n.is_text() {
            return Some(n.text().expect("text").format);
        }
        n.custom_class().and_then(|c| c.inline_format(self, key))
    }

    fn set_inline_formattable_format(&mut self, key: NodeKey, format: u32) {
        if self.node(key).is_text() {
            self.text_set_format(key, format);
        } else if let Some(c) = self.node(key).custom_class().cloned() {
            c.set_inline_format(self, key, format);
        }
    }

    /// $updateTextFormat(selection, applyFormat).
    pub fn update_text_format(&mut self, apply: &dyn Fn(u32) -> u32) {
        match self.get_selection().cloned() {
            Some(Selection::Node(n)) => {
                let keys: Vec<NodeKey> = n
                    .nodes
                    .iter()
                    .copied()
                    .filter(|k| self.has_node(*k))
                    .collect();
                for k in keys {
                    if let Some(f) = self.inline_formattable_format(k) {
                        self.set_inline_formattable_format(k, apply(f));
                    }
                }
            }
            Some(Selection::Range(sel)) => {
                if sel.is_collapsed() {
                    if let Some(r) = self.range_selection_mut() {
                        r.set_format(apply(sel.format));
                    }
                    self.set_composition_key(None);
                    return;
                }
                let mut text_nodes = Vec::new();
                for n in self.selection_nodes_of(&Selection::Range(sel.clone())) {
                    if self.node(n).is_text() {
                        text_nodes.push(n);
                    } else if self.node(n).is_element() {
                        let f = self.get_element_text_format(n);
                        self.element_set_text_format(n, apply(f));
                    } else if let Some(f) = self.inline_formattable_format(n) {
                        self.set_inline_formattable_format(n, apply(f));
                    }
                }
                if text_nodes.is_empty() {
                    if let Some(r) = self.range_selection_mut() {
                        let f = r.format;
                        r.set_format(apply(f));
                    }
                    self.set_composition_key(None);
                    return;
                }
                let sel = self.rs();
                let is_backward = self.is_backward_of(&sel);
                let (start_ref, end_ref) = if is_backward {
                    (PointRef::Focus, PointRef::Anchor)
                } else {
                    (PointRef::Anchor, PointRef::Focus)
                };
                let start_point = if is_backward { sel.focus } else { sel.anchor };
                let end_point = if is_backward { sel.anchor } else { sel.focus };
                let mut first_index = 0;
                let mut first = text_nodes[0];
                let mut start_offset = if start_point.ty == PointType::Element {
                    0
                } else {
                    start_point.offset
                };
                if start_point.ty == PointType::Text
                    && start_offset == self.get_text_content_size(first)
                {
                    first_index = 1;
                    match text_nodes.get(1) {
                        Some(&f) => first = f,
                        None => return,
                    }
                    start_offset = 0;
                }
                let last_index = text_nodes.len() - 1;
                let mut last = text_nodes[last_index];
                let end_offset = if end_point.ty == PointType::Text {
                    end_point.offset
                } else {
                    self.get_text_content_size(last)
                };
                if first == last {
                    if start_offset == end_offset {
                        return;
                    }
                    let new_format = apply(self.text_get_format(first));
                    if self.is_token_or_segmented(first)
                        || (start_offset == 0 && end_offset == self.get_text_content_size(first))
                    {
                        self.text_set_format(first, new_format);
                    } else {
                        let split = self.split_text(first, &[start_offset, end_offset]);
                        let replacement = if start_offset == 0 {
                            split[0]
                        } else {
                            split[1]
                        };
                        self.text_set_format(replacement, new_format);
                        // Lexical holds the point objects, so the types the
                        // split left them with count.
                        if self
                            .selection_point(start_ref)
                            .is_some_and(|p| p.ty == PointType::Text)
                        {
                            self.set_selection_point(start_ref, replacement, 0, PointType::Text);
                        }
                        if self
                            .selection_point(end_ref)
                            .is_some_and(|p| p.ty == PointType::Text)
                        {
                            self.set_selection_point(
                                end_ref,
                                replacement,
                                end_offset - start_offset,
                                PointType::Text,
                            );
                        }
                    }
                    if let Some(r) = self.range_selection_mut() {
                        r.format = new_format;
                    }
                    return;
                }
                if start_offset != 0 && !self.is_token_or_segmented(first) {
                    let split = self.split_text(first, &[start_offset]);
                    first = split[1];
                    start_offset = 0;
                }
                let first_next = apply(self.text_get_format(first));
                self.text_set_format(first, first_next);
                let last_next = apply(self.text_get_format(last));
                if end_offset > 0 {
                    if end_offset != self.get_text_content_size(last)
                        && !self.is_token_or_segmented(last)
                    {
                        let split = self.split_text(last, &[end_offset]);
                        last = split[0];
                    }
                    self.text_set_format(last, last_next);
                }
                for &t in &text_nodes[(first_index + 1)..last_index.max(first_index + 1)] {
                    let f = self.text_get_format(t);
                    self.text_set_format(t, apply(f));
                }
                if self
                    .selection_point(start_ref)
                    .is_some_and(|p| p.ty == PointType::Text)
                {
                    self.set_selection_point(start_ref, first, start_offset, PointType::Text);
                }
                if self
                    .selection_point(end_ref)
                    .is_some_and(|p| p.ty == PointType::Text)
                {
                    self.set_selection_point(end_ref, last, end_offset, PointType::Text);
                }
                if let Some(r) = self.range_selection_mut() {
                    r.format = first_next | last_next;
                }
            }
            _ => {}
        }
    }

    // -----------------------------------------------------------------------
    // Inserting nodes
    // -----------------------------------------------------------------------

    /// $insertNodes(nodes): into the selection (or the previous one, or the
    /// root's end).
    pub fn insert_nodes(&mut self, nodes: &[NodeKey]) {
        if self.state.selection.is_none() {
            let prev = self.get_previous_selection();
            match prev {
                Some(p) => self.state.selection = Some(p),
                None => self.select_end(NodeKey::ROOT),
            }
        }
        self.selection_insert_nodes(nodes);
    }

    /// insertNodes(nodes) on the active selection.
    pub fn selection_insert_nodes(&mut self, nodes: &[NodeKey]) {
        match self.get_selection().cloned() {
            Some(Selection::Range(_)) => self.range_insert_nodes(nodes),
            Some(Selection::Node(n)) => self.node_selection_insert_nodes(&n, nodes),
            Some(Selection::Table(t)) => {
                let focus = t.focus.key;
                if !self.node(focus).is_element() {
                    panic!("Expected TableSelection focus to be an ElementNode");
                }
                let size = self.get_children_size(focus);
                self.select(focus, Some(0), Some(size));
                self.normalize_selection_experimental();
                self.range_insert_nodes(nodes);
            }
            None => {}
        }
    }

    fn node_selection_insert_nodes(&mut self, sel: &NodeSelection, nodes: &[NodeKey]) {
        let selected: Vec<NodeKey> = sel
            .nodes
            .iter()
            .copied()
            .filter(|k| self.has_node(*k))
            .collect();
        if selected.is_empty() {
            return;
        }
        let last = *selected.last().expect("non-empty");
        if self.node(last).is_text() {
            self.select(last, None, None);
        } else {
            let index = self.get_index_within_parent(last).map_or(0, |i| i + 1);
            let parent = self.get_parent_or_throw(last);
            self.select(parent, Some(index), Some(index));
        }
        self.range_insert_nodes(nodes);
        for k in selected {
            self.remove(k);
        }
    }

    fn is_inline_run_node(&self, key: NodeKey) -> bool {
        let n = self.node(key);
        n.is_line_break()
            || self.is_inline_element_or_decorator(key)
            || n.is_text()
            || self.is_parent_required(key)
    }

    fn wrap_inline_nodes(&mut self, nodes: &[NodeKey]) -> NodeKey {
        let virtual_root = self.create_paragraph_node();
        let mut current_block: Option<NodeKey> = None;
        for (i, &node) in nodes.iter().enumerate() {
            if self.is_inline_run_node(node) {
                let block = match current_block {
                    Some(b) => b,
                    None => {
                        let b = self.create_parent_element_node(node);
                        self.append(virtual_root, &[b]);
                        current_block = Some(b);
                        let next = nodes.get(i + 1).copied();
                        if self.node(node).is_line_break()
                            && next.is_none_or(|n| !self.is_inline_run_node(n))
                        {
                            continue;
                        }
                        b
                    }
                };
                self.append(block, &[node]);
            } else {
                self.append(virtual_root, &[node]);
                current_block = None;
            }
        }
        virtual_root
    }

    fn extract_inline_from_blocks(&self, nodes: &[NodeKey]) -> Vec<NodeKey> {
        let mut out = Vec::new();
        for &n in nodes {
            let node = self.node(n);
            if node.is_line_break() {
                continue;
            }
            if (node.is_element() || node.is_decorator()) && !self.is_inline(n) {
                if node.is_element() {
                    out.extend(self.extract_inline_from_blocks(&self.get_children(n)));
                }
                continue;
            }
            out.push(n);
        }
        out
    }

    fn find_block_parent(&self, key: NodeKey) -> Option<NodeKey> {
        let mut n = Some(key);
        while let Some(k) = n {
            if self.is_block(k) {
                return Some(k);
            }
            n = self.node(k).parent;
        }
        None
    }

    fn is_point_after_empty_line(&self, p: &Point) -> bool {
        let before = self.node_before_point(p);
        match before {
            Some(b) if self.node(b).is_line_break() => self
                .node(b)
                .prev
                .is_some_and(|x| self.node(x).is_line_break()),
            _ => false,
        }
    }

    fn node_before_point(&self, p: &Point) -> Option<NodeKey> {
        let node = p.key;
        if p.offset > 0 {
            return if p.ty == PointType::Element && self.node(node).is_element() {
                self.get_child_at_index(node, p.offset - 1)
            } else {
                None
            };
        }
        let mut child = Some(node);
        while let Some(c) = child {
            if self.is_block(c) || self.is_root_or_shadow_root(Some(c)) {
                break;
            }
            if let Some(prev) = self.node(c).prev {
                return Some(prev);
            }
            child = self.node(c).parent;
        }
        None
    }

    fn range_insert_nodes(&mut self, nodes: &[NodeKey]) {
        if nodes.is_empty() {
            return;
        }
        if !self.rs().is_collapsed() {
            self.selection_remove_text();
        }
        let sel = self.rs();
        let anchor_node = sel.anchor.key;
        if sel.anchor.ty == PointType::Element && self.is_root_or_shadow_root(Some(anchor_node)) {
            let blocks_parent = self.wrap_inline_nodes(nodes);
            let to_select = self.get_last_descendant(blocks_parent);
            let children = self.get_children(blocks_parent);
            self.splice(anchor_node, sel.anchor.offset, 0, &children);
            if let Some(t) = to_select {
                self.select_end(t);
            }
            return;
        }
        let first_point = if self.is_backward_of(&sel) {
            sel.focus
        } else {
            sel.anchor
        };
        let mut first_node = first_point.key;
        let mut first_block = self.find_block_parent(first_node);
        let last = *nodes.last().expect("non-empty");
        if let Some(fb) = first_block
            && self.node(fb).ty == NodeType::Code
        {
            if self.node(nodes[0]).ty == NodeType::Code {
                let t = self.get_text_content(nodes[0]);
                self.selection_insert_text(&t);
            } else {
                let (_, index) = self.remove_text_and_split_block(false);
                self.splice(fb, index, 0, nodes);
                self.select_end(last);
            }
            return;
        }
        let not_inline = |cx: &Cx, n: NodeKey| {
            (cx.node(n).is_element() || cx.node(n).is_decorator()) && !cx.is_inline(n)
        };
        if !nodes.iter().any(|&n| not_inline(self, n)) {
            let Some(fb) = first_block.filter(|b| self.node(*b).is_element()) else {
                panic!("Expected node {first_node} to have a block ElementNode ancestor");
            };
            let (container, index) = self.remove_text_and_split_block(true);
            let insertion_parent = if self.node(container).is_element() {
                container
            } else {
                fb
            };
            self.splice(insertion_parent, index, 0, nodes);
            self.select_end(last);
            return;
        }
        if first_block.is_none() {
            let blocks_parent = self.wrap_inline_nodes(nodes);
            let to_select = self.get_last_descendant(blocks_parent);
            let anchor = self.rs().anchor;
            let mut caret = self.caret_from_point(&anchor, CaretDirection::Next);
            for block in self.get_children(blocks_parent) {
                caret = self.insert_node_to_nearest_root_at_caret(
                    block,
                    &caret,
                    &SplitOptions::default(),
                );
            }
            if let Some(t) = to_select {
                self.select_end(t);
            }
            return;
        }
        let fb = first_block.expect("block");
        if self.node(fb).is_element()
            && !self.is_parent_required(fb)
            && !self.is_root_or_shadow_root(Some(self.get_parent_or_throw(fb)))
        {
            let (_, index) = self.remove_text_and_split_block(false);
            let inline = self.extract_inline_from_blocks(nodes);
            self.splice(fb, index, 0, &inline);
            match inline.last() {
                Some(&l) => self.select_end(l),
                None => self.select(fb, Some(index), Some(index)),
            }
            return;
        }
        let blocks_parent = self.wrap_inline_nodes(nodes);
        let to_select = self.get_last_descendant(blocks_parent).expect("descendant");
        let blocks = self.get_children(blocks_parent);
        let is_after_empty_line = self.is_point_after_empty_line(&first_point);
        let should_insert = !self.node(fb).is_element() || !self.is_empty(fb);
        let this_id = self.rs().id;
        let inserted_paragraph = if should_insert {
            self.selection_insert_paragraph()
        } else {
            None
        };
        if inserted_paragraph.is_some() && !self.is_attached(fb) {
            // this.anchor: the selection insertNodes runs on, which a
            // replace() may have moved out of the active slot.
            let this_anchor = match &self.detached_selection {
                Some(d) if d.id == this_id && self.rs().id != this_id => d.anchor,
                _ => self.rs().anchor,
            };
            first_node = this_anchor.key;
            first_block = self.find_block_parent(first_node);
        }
        let first_block_k = first_block.expect("block");
        let is_mergeable = |cx: &Cx, n: NodeKey| -> bool {
            !is_after_empty_line
                && cx.node(n).is_element()
                && cx.is_block(n)
                && !cx.is_empty(n)
                && cx.node(first_block_k).is_element()
                && (!cx.is_empty(first_block_k) || cx.can_merge_when_empty(first_block_k))
        };
        let last_to_insert = blocks.last().copied();
        let mut first_to_insert = blocks.first().copied();
        if let Some(f) = first_to_insert
            && is_mergeable(self, f)
        {
            let children = self.get_children(f);
            self.append(first_block_k, &children);
            first_to_insert = blocks.get(1).copied();
        }
        if let Some(f) = first_to_insert {
            self.insert_range_after(first_block_k, f, None);
        }
        let last_inserted_block = self.find_block_parent(to_select);
        self.select_end(to_select);
        if let Some(ip) = inserted_paragraph {
            if let Some(lib) = last_inserted_block.filter(|b| self.node(*b).is_element())
                && (self.can_merge_when_empty(ip)
                    || last_to_insert.is_some_and(|l| self.has_node(l) && self.is_block(l)))
            {
                let children = self.get_children(ip);
                self.append(lib, &children);
                self.remove(ip);
            } else if self.has_node(ip) && self.is_attached(ip) && self.is_empty(ip) {
                self.remove(ip);
            }
        }
        if self.has_node(first_block_k)
            && self.node(first_block_k).is_element()
            && self.is_empty(first_block_k)
        {
            self.remove(first_block_k);
        }
        let last_child = if self.has_node(first_block_k) && self.node(first_block_k).is_element() {
            self.get_last_child(first_block_k)
        } else {
            None
        };
        if let Some(lc) = last_child
            && self.node(lc).is_line_break()
            && last_inserted_block != Some(first_block_k)
        {
            self.remove(lc);
        }
        let sel = self.rs();
        let normalized =
            self.normalize_caret(self.caret_from_point(&sel.anchor, CaretDirection::Next));
        self.set_point_from_caret(PointRef::Anchor, &normalized);
        self.set_point_from_caret(PointRef::Focus, &normalized);
    }

    fn remove_text_and_split_block(&mut self, stop_at_unsplittable: bool) -> (NodeKey, usize) {
        if !self.rs().is_collapsed() {
            self.selection_remove_text();
        }
        let sel = self.rs();
        let mut node = sel.anchor.key;
        let mut offset = sel.anchor.offset;
        while !self.is_block(node) {
            let prev = node;
            let (n, o) = self.split_node_at_point(node, offset, stop_at_unsplittable);
            node = n;
            offset = o;
            if prev == node {
                break;
            }
        }
        (node, offset)
    }

    fn split_node_at_point(
        &mut self,
        node: NodeKey,
        offset: usize,
        stop_at_unsplittable: bool,
    ) -> (NodeKey, usize) {
        let Some(parent) = self.node(node).parent else {
            let p = self.create_paragraph_node();
            self.append(NodeKey::ROOT, &[p]);
            self.select(p, None, None);
            return (NodeKey::ROOT, 0);
        };
        if self.node(node).is_text() {
            let split = self.split_text(node, &[offset]);
            if split.is_empty() {
                return (parent, self.get_index_within_parent(node).unwrap_or(0));
            }
            let x = if offset == 0 { 0 } else { 1 };
            return (
                parent,
                self.get_index_within_parent(split[0]).unwrap_or(0) + x,
            );
        }
        if !self.node(node).is_element() || offset == 0 {
            return (parent, self.get_index_within_parent(node).unwrap_or(0));
        }
        if let Some(first_to_append) = self.get_child_at_index(node, offset) {
            // insertNewAfter receives a fresh selection at the split point.
            let point_sel =
                RangeSelection::new(Point::element(node, offset), Point::element(node, offset));
            let new_element = self.insert_new_after(node, &point_sel, true);
            match new_element {
                Some(ne) => {
                    let mut all = vec![first_to_append];
                    all.extend(self.get_next_siblings(first_to_append));
                    self.append(ne, &all);
                }
                None if stop_at_unsplittable => return (node, offset),
                None => {}
            }
        }
        (parent, self.get_index_within_parent(node).unwrap_or(0) + 1)
    }

    /// RangeSelection.insertParagraph: splits the block at the selection;
    /// returns the new block.
    pub fn selection_insert_paragraph(&mut self) -> Option<NodeKey> {
        if !self.rs().is_collapsed() {
            self.selection_remove_text();
        }
        let sel = self.rs();
        let anchor_node = sel.anchor.key;
        if sel.anchor.ty == PointType::Element && self.is_root_or_shadow_root(Some(anchor_node)) {
            let p = self.create_paragraph_node();
            self.splice(anchor_node, sel.anchor.offset, 0, &[p]);
            self.select(p, None, None);
            return Some(p);
        }
        let (_, index) = self.remove_text_and_split_block(false);
        let anchor = self.rs().anchor.key;
        let block = self.find_block_parent(anchor);
        let Some(block) = block.filter(|b| self.node(*b).is_element()) else {
            panic!("Expected ancestor to be a block ElementNode");
        };
        let first_to_append = self.get_child_at_index(block, index);
        let mut to_insert = Vec::new();
        if let Some(f) = first_to_append {
            to_insert.push(f);
            to_insert.extend(self.get_next_siblings(f));
        }
        let current = self.rs();
        let new_block = self.insert_new_after(block, &current, false);
        match new_block {
            Some(nb) => {
                self.append(nb, &to_insert);
                self.select_start(nb);
                Some(nb)
            }
            None => None,
        }
    }

    /// RangeSelection.insertLineBreak(selectStart).
    pub fn selection_insert_line_break(&mut self, select_start: bool) {
        let lb = self.create_line_break_node();
        self.selection_insert_nodes(&[lb]);
        if select_start {
            let parent = self.get_parent_or_throw(lb);
            let index = self.get_index_within_parent(lb).unwrap_or(0);
            self.select(parent, Some(index), Some(index));
        }
    }

    /// extract(): the selected nodes, with the edge text nodes split to the
    /// selection.
    pub fn selection_extract(&mut self) -> Vec<NodeKey> {
        let sel = match self.get_selection().cloned() {
            Some(Selection::Range(r)) => r,
            Some(other) => return self.selection_nodes_of(&other),
            None => return Vec::new(),
        };
        let mut selected = self.selection_nodes_of(&Selection::Range(sel.clone()));
        let len = selected.len();
        if len == 0 {
            return Vec::new();
        }
        let mut first = selected[0];
        let mut last = selected[len - 1];
        let (ao, fo) = self.get_character_offsets(&sel.anchor, &sel.focus);
        let is_backward = self.is_backward_of(&sel);
        let (start_ref, end_ref) = if is_backward {
            (PointRef::Focus, PointRef::Anchor)
        } else {
            (PointRef::Anchor, PointRef::Focus)
        };
        let (start_offset, end_offset) = if is_backward { (fo, ao) } else { (ao, fo) };
        if len == 1 {
            if self.node(first).is_text() && !sel.is_collapsed() {
                let split = self.split_text(first, &[start_offset, end_offset]);
                let node = if start_offset == 0 {
                    split.first().copied()
                } else {
                    split.get(1).copied()
                };
                if let Some(n) = node {
                    let size = self.get_text_content_size(n);
                    self.set_selection_point(start_ref, n, 0, PointType::Text);
                    self.set_selection_point(end_ref, n, size, PointType::Text);
                    return vec![n];
                }
                return Vec::new();
            }
            return vec![first];
        }
        if self.node(first).is_text() {
            if start_offset == self.get_text_content_size(first) {
                selected.remove(0);
            } else if start_offset != 0 {
                let split = self.split_text(first, &[start_offset]);
                first = split[1];
                selected[0] = first;
                self.set_selection_point(start_ref, first, 0, PointType::Text);
            }
        }
        if self.node(last).is_text() {
            let len = self.get_text_content_size(last);
            if end_offset == 0 {
                selected.pop();
            } else if end_offset != len {
                let split = self.split_text(last, &[end_offset]);
                last = split[0];
                let n = selected.len();
                selected[n - 1] = last;
                let size = self.get_text_content_size(last);
                self.set_selection_point(end_ref, last, size, PointType::Text);
            }
        }
        selected
    }

    // -----------------------------------------------------------------------
    // Deleting
    // -----------------------------------------------------------------------

    fn forward_deletion(&self, anchor: &Point, is_backward: bool) -> bool {
        let node = anchor.key;
        if !is_backward
            && ((anchor.ty == PointType::Element
                && self.node(node).is_element()
                && anchor.offset == self.get_children_size(node))
                || (anchor.ty == PointType::Text
                    && anchor.offset == self.get_text_content_size(node)))
        {
            let parent = self.node(node).parent;
            let next = self
                .node(node)
                .next
                .or_else(|| parent.and_then(|p| self.node(p).next));
            if let Some(n) = next
                && self.node(n).is_element()
                && self.is_shadow_root(n)
            {
                return true;
            }
        }
        false
    }

    /// RangeSelection.deleteCharacter(isBackward).
    pub fn selection_delete_character(&mut self, is_backward: bool) {
        let was_collapsed = self.rs().is_collapsed();
        if was_collapsed {
            let anchor = self.rs().anchor;
            let anchor_node = anchor.key;
            if self.forward_deletion(&anchor, is_backward) {
                let next = if self.node(anchor_node).is_element() {
                    self.node(anchor_node).next
                } else {
                    None
                };
                if !(self.node(anchor_node).is_element()
                    && self.is_empty(anchor_node)
                    && next.is_some_and(|n| self.node(n).is_element() && self.is_shadow_root(n)))
                {
                    return;
                }
            }
            let dir = if is_backward {
                CaretDirection::Previous
            } else {
                CaretDirection::Next
            };
            let initial_caret = self.caret_from_point(&anchor, dir);
            let initial_range = self.extend_caret_to_range(initial_caret);
            if self
                .get_text_slices(&initial_range)
                .iter()
                .all(|s| s.is_none_or(|s| s.distance == 0))
            {
                if anchor.ty == PointType::Element {
                    let adjacent = self.get_node_at_caret(&initial_caret);
                    if let Some(adj) = adjacent
                        && self.node(adj).is_element()
                        && self.needs_block_cursor_beside(Some(adj))
                    {
                        let container = self.node(adj).parent;
                        self.remove(adj);
                        if let Some(restored) =
                            self.restore_empty_container_paragraph(container, Some(adj))
                        {
                            self.select_start(restored);
                        }
                        return;
                    }
                }
                #[derive(Clone, Copy)]
                enum St {
                    Initial,
                    MergeNextBlock(NodeKey),
                    MergeBlock(PointCaret, NodeKey),
                }
                let mut state = St::Initial;
                let mut it = self.iter_node_carets(&initial_range, RootMode::ShadowRoot);
                while let Some(caret) = it.next(self) {
                    if caret.is_child() {
                        let origin = caret.origin();
                        if self.is_inline(origin) {
                        } else if self.is_shadow_root(origin) {
                            if matches!(state, St::MergeBlock(..)) {
                                break;
                            }
                            let ao = initial_range.anchor.origin();
                            if self.node(ao).is_element() && self.is_empty(ao) {
                                let norm = self.normalize_caret(caret);
                                let r = self.get_caret_range(norm, norm);
                                self.update_range_selection_from_caret_range(&r);
                                self.remove(ao);
                            }
                            return;
                        } else {
                            match state {
                                St::MergeNextBlock(b) | St::MergeBlock(_, b) => {
                                    state = St::MergeBlock(caret, b)
                                }
                                St::Initial => {}
                            }
                        }
                    } else if matches!(state, St::MergeBlock(..)) {
                        break;
                    } else if caret.is_sibling() {
                        let origin = caret.origin();
                        if self.node(origin).is_element() {
                            if !self.is_inline(origin) {
                                state = St::MergeNextBlock(origin);
                            } else if !self.is_parent_of(origin, initial_range.anchor.origin()) {
                                break;
                            }
                            continue;
                        } else if self.node(origin).is_decorator() {
                            let ao = initial_range.anchor.origin();
                            if self.is_isolated(origin) {
                            } else if matches!(state, St::MergeNextBlock(_))
                                && (self.is_keyboard_selectable(origin) || !self.is_inline(origin))
                                && self.node(ao).is_element()
                                && self.is_empty(ao)
                            {
                                self.remove(ao);
                                let mut ns = NodeSelection::new();
                                ns.add(origin);
                                self.set_selection(Some(Selection::Node(ns)));
                            } else {
                                let container = self.node(origin).parent;
                                self.remove(origin);
                                if let Some(restored) =
                                    self.restore_empty_container_paragraph(container, Some(origin))
                                {
                                    self.select_start(restored);
                                }
                            }
                            return;
                        } else if self.node(origin).is_line_break() {
                            self.remove(origin);
                            return;
                        }
                        break;
                    }
                }
                if let St::MergeBlock(caret, block) = state {
                    let co = caret.origin();
                    if self.is_empty(co)
                        && !self.is_empty(block)
                        && self.node(co).parent == self.node(block).parent
                    {
                        self.remove_with(co, true);
                        return;
                    }
                    let anchor_caret = if !self.is_empty(co) && self.is_empty(block) {
                        self.rewind_sibling_caret(&PointCaret::Sibling {
                            origin: block,
                            dir: caret.dir(),
                        })
                    } else {
                        initial_range.anchor
                    };
                    let r = self.get_caret_range(anchor_caret, caret);
                    self.update_range_selection_from_caret_range(&r);
                    self.selection_remove_text();
                    return;
                }
            }
            self.extend_selection_for_deletion(is_backward, Granularity::Character);
            let sel = self.rs();
            if !sel.is_collapsed() {
                let focus = sel.focus;
                let anchor = sel.anchor;
                let focus_node = if focus.ty == PointType::Text {
                    Some(focus.key)
                } else {
                    None
                };
                let anchor_node = if anchor.ty == PointType::Text {
                    Some(anchor.key)
                } else {
                    None
                };
                if let Some(fnode) = focus_node.filter(|f| self.is_segmented(*f)) {
                    let offset = focus.offset;
                    let size = self.get_text_content_size(fnode);
                    if Some(fnode) == anchor_node
                        || (is_backward && offset != size)
                        || (!is_backward && offset != 0)
                    {
                        self.remove_segment(fnode, is_backward, offset);
                        return;
                    }
                } else if let Some(anode) = anchor_node.filter(|a| self.is_segmented(*a)) {
                    let offset = anchor.offset;
                    let size = self.get_text_content_size(anode);
                    if Some(anode) == focus_node
                        || (is_backward && offset != 0)
                        || (!is_backward && offset != size)
                    {
                        self.remove_segment(anode, is_backward, offset);
                        return;
                    }
                }
                self.update_caret_selection_for_unicode_character(is_backward);
            } else if is_backward
                && anchor.offset == 0
                && self.collapse_selection_at_start(anchor.key)
            {
                return;
            }
        }
        if !was_collapsed {
            self.expand_selection_to_whole_document();
        }
        self.selection_remove_text();
        let sel = self.rs();
        if is_backward
            && !was_collapsed
            && sel.is_collapsed()
            && sel.anchor.ty == PointType::Element
            && sel.anchor.offset == 0
        {
            self.ensure_root_has_paragraph();
        }
    }

    fn collapse_selection_at_start(&mut self, start: NodeKey) -> bool {
        let mut node = Some(start);
        while let Some(n) = node {
            if self.node(n).is_element() {
                if self.collapse_at_start(n) {
                    return true;
                }
                if self.is_root_or_shadow_root(Some(n)) {
                    break;
                }
            }
            if !self.has_node(n) || self.node(n).prev.is_some() {
                break;
            }
            node = self.node(n).parent;
        }
        false
    }

    /// INTERNAL_$expandSelectionToWholeDocument.
    fn expand_selection_to_whole_document(&mut self) {
        let sel = self.rs();
        if self.is_empty(NodeKey::ROOT) || !self.is_block_fully_selected(NodeKey::ROOT, &sel) {
            return;
        }
        let size = self.get_children_size(NodeKey::ROOT);
        self.set_selection_point(PointRef::Anchor, NodeKey::ROOT, 0, PointType::Element);
        self.set_selection_point(PointRef::Focus, NodeKey::ROOT, size, PointType::Element);
    }

    /// $ensureRootHasParagraph.
    pub(crate) fn ensure_root_has_paragraph(&mut self) {
        if self.get_children_size(NodeKey::ROOT) == 0 {
            let p = self.create_paragraph_node();
            self.append(NodeKey::ROOT, &[p]);
            self.select(p, None, None);
        }
    }

    fn update_caret_selection_for_unicode_character(&mut self, is_backward: bool) {
        let sel = self.rs();
        let (anchor, focus) = (sel.anchor, sel.focus);
        if anchor.key == focus.key && anchor.ty == PointType::Text && focus.ty == PointType::Text {
            let is_before = anchor.offset < focus.offset;
            let start = if is_before {
                anchor.offset
            } else {
                focus.offset
            };
            let end = if is_before {
                focus.offset
            } else {
                anchor.offset
            };
            let text = self.node(anchor.key).text_str().to_string();
            let slice = &text[floor_char_boundary(&text, start)..floor_char_boundary(&text, end)];
            // One code unit in Lexical: one char here (code points beyond the
            // BMP are surrogate pairs there and never split).
            let mut chars = slice.char_indices();
            let first_len = chars.next().map_or(0, |(_, c)| c.len_utf8());
            if slice.len() > first_len {
                let last_char_start = slice.char_indices().last().map_or(0, |(i, _)| i);
                let character_offset = start + last_char_start;
                if start != character_offset && should_delete_exactly_one_code_unit(slice) {
                    if is_backward {
                        self.set_selection_point(
                            PointRef::Focus,
                            focus.key,
                            character_offset,
                            focus.ty,
                        );
                    } else {
                        self.set_selection_point(
                            PointRef::Anchor,
                            anchor.key,
                            character_offset,
                            anchor.ty,
                        );
                    }
                }
            }
        }
    }

    fn remove_segment(&mut self, node: NodeKey, is_backward: bool, offset: usize) {
        let text = self.node(node).text_str().to_string();
        let mut split: Vec<&str> = split_before_whitespace(&text);
        let mut segment_offset = 0;
        let mut restore_offset: Option<usize> = Some(0);
        let n = split.len();
        for i in 0..n {
            let part = split[i];
            let is_last = i == n - 1;
            restore_offset = Some(segment_offset);
            segment_offset += part.len();
            if (is_backward && segment_offset == offset) || segment_offset > offset || is_last {
                split.remove(i);
                if is_last {
                    restore_offset = None;
                }
                break;
            }
        }
        let next = split.concat();
        let next = rustryx_theme::authoring::js::js_trim(&next).to_string();
        if next.is_empty() {
            self.remove(node);
        } else {
            self.set_text_content(node, &next);
            self.select(node, restore_offset, restore_offset);
        }
    }

    /// RangeSelection.deleteLine(isBackward).
    pub fn selection_delete_line(&mut self, is_backward: bool) {
        let was_collapsed = self.rs().is_collapsed();
        if was_collapsed {
            self.extend_selection_for_deletion(is_backward, Granularity::LineBoundary);
        }
        let sel = self.rs();
        if sel.is_collapsed() {
            self.selection_delete_character(is_backward);
        } else {
            let ab = self.find_block_parent(sel.anchor.key);
            let fb = self.find_block_parent(sel.focus.key);
            if ab != fb {
                let a = sel.anchor;
                self.set_selection_point(PointRef::Focus, a.key, a.offset, a.ty);
                self.selection_delete_character(is_backward);
            } else {
                if !was_collapsed {
                    self.expand_selection_to_whole_document();
                }
                self.selection_remove_text();
            }
        }
    }

    /// RangeSelection.deleteWord(isBackward).
    pub fn selection_delete_word(&mut self, is_backward: bool) {
        let was_collapsed = self.rs().is_collapsed();
        if was_collapsed {
            let anchor = self.rs().anchor;
            if self.forward_deletion(&anchor, is_backward) {
                return;
            }
            self.extend_selection_for_deletion(is_backward, Granularity::Word);
        }
        if self.rs().is_collapsed() {
            self.selection_delete_character(is_backward);
        } else {
            if !was_collapsed {
                self.expand_selection_to_whole_document();
            }
            self.selection_remove_text();
        }
    }

    /// NodeSelection.deleteNodes: removes the selected nodes, the selection
    /// going to where the first was.
    pub fn node_selection_delete_nodes(&mut self) {
        let Some(Selection::Node(sel)) = self.get_selection().cloned() else {
            return;
        };
        let nodes: Vec<NodeKey> = sel
            .nodes
            .iter()
            .copied()
            .filter(|k| self.has_node(*k))
            .collect();
        if let Some(&first) = nodes.first() {
            let c = PointCaret::Sibling {
                origin: first,
                dir: CaretDirection::Next,
            };
            let r = self.get_caret_range(c, c);
            self.set_selection_from_caret_range(&r);
        }
        for n in nodes {
            self.remove(n);
        }
        self.ensure_root_has_paragraph();
    }

    // -----------------------------------------------------------------------
    // Normalizing and selecting all
    // -----------------------------------------------------------------------

    fn normalize_point(&mut self, which: PointRef) {
        loop {
            let p = self.selection_point(which).expect("point");
            if p.ty != PointType::Element {
                break;
            }
            let node = p.key;
            let size = self.get_children_size(node);
            let (next, at_end) = if p.offset == size {
                (
                    if size == 0 {
                        None
                    } else {
                        self.get_child_at_index(node, p.offset - 1)
                    },
                    true,
                )
            } else {
                (self.get_child_at_index(node, p.offset), false)
            };
            match next {
                Some(n) if self.node(n).is_text() => {
                    let off = if at_end {
                        self.get_text_content_size(n)
                    } else {
                        0
                    };
                    self.set_selection_point_if_changed(which, n, off, PointType::Text);
                    break;
                }
                Some(n) if self.node(n).is_element() => {
                    let off = if at_end { self.get_children_size(n) } else { 0 };
                    self.set_selection_point_if_changed(which, n, off, PointType::Element);
                }
                _ => break,
            }
        }
    }

    /// $normalizeSelection: element points that sit beside text move into it.
    pub fn normalize_selection(&mut self) {
        if self.range_selection().is_none() {
            return;
        }
        self.normalize_point(PointRef::Anchor);
        self.normalize_point(PointRef::Focus);
    }

    /// $normalizeSelection__EXPERIMENTAL (the same normalization).
    pub fn normalize_selection_experimental(&mut self) {
        self.normalize_selection();
    }

    fn root_child_ancestor(&self, key: NodeKey) -> Option<NodeKey> {
        let mut current = key;
        loop {
            let parent = self.node(current).parent?;
            if parent.is_root() {
                return Some(current);
            }
            current = parent;
        }
    }

    fn normalize_selection_for_select_all(&mut self, container: NodeKey) {
        let sel = self.rs();
        self.normalize_selection();
        if !container.is_root() {
            return;
        }
        let s2 = self.rs();
        let anchor_top = self.root_child_ancestor(s2.anchor.key);
        if let Some(at) = anchor_top
            && self.node(at).is_element()
            && self.is_shadow_root(at)
            && Some(at) == self.root_child_ancestor(s2.focus.key)
        {
            self.set_selection_point(
                PointRef::Anchor,
                sel.anchor.key,
                sel.anchor.offset,
                sel.anchor.ty,
            );
            self.set_selection_point(
                PointRef::Focus,
                sel.focus.key,
                sel.focus.offset,
                sel.focus.ty,
            );
        }
    }

    /// $selectAll(null): the whole root, selected through the active range
    /// selection when there is one (SELECT_ALL_COMMAND's call).
    pub fn select_all_root(&mut self) {
        let size = self.get_children_size(NodeKey::ROOT);
        self.select(NodeKey::ROOT, Some(0), Some(size));
        self.normalize_selection_for_select_all(NodeKey::ROOT);
        let sel = self.state.selection.take();
        self.set_selection(sel);
    }

    /// $selectAll(selection).
    pub fn select_all(&mut self) {
        if let Some(sel) = self.range_selection().cloned() {
            let anchor_node = sel.anchor.key;
            if anchor_node.is_root() {
                let size = self.get_children_size(anchor_node);
                self.set_selection_point(PointRef::Anchor, anchor_node, 0, PointType::Element);
                self.set_selection_point(PointRef::Focus, anchor_node, size, PointType::Element);
                self.normalize_selection_for_select_all(anchor_node);
                return;
            }
            let top = self.get_top_level_element_or_throw(anchor_node);
            let parent = self.node(top).parent;
            match parent {
                None => {
                    if self.node(top).is_element() {
                        let size = self.get_children_size(top);
                        self.set_selection_point(PointRef::Anchor, top, 0, PointType::Element);
                        self.set_selection_point(PointRef::Focus, top, size, PointType::Element);
                        self.normalize_selection_for_select_all(top);
                    }
                }
                Some(p) => {
                    let size = self.get_children_size(p);
                    self.set_selection_point(PointRef::Anchor, p, 0, PointType::Element);
                    self.set_selection_point(PointRef::Focus, p, size, PointType::Element);
                    self.normalize_selection_for_select_all(p);
                }
            }
        } else {
            let size = self.get_children_size(NodeKey::ROOT);
            self.select(NodeKey::ROOT, Some(0), Some(size));
            self.normalize_selection_for_select_all(NodeKey::ROOT);
            let sel = self.state.selection.take();
            self.set_selection(sel);
        }
    }

    /// $getAdjacentNode(focus, isBackward).
    pub fn get_adjacent_node(&self, focus: &Point, is_backward: bool) -> Option<NodeKey> {
        if focus.ty == PointType::Element {
            return self.resolve_element(focus.key, is_backward, focus.offset);
        }
        let node = focus.key;
        if (is_backward && focus.offset == 0)
            || (!is_backward && focus.offset == self.get_text_content_size(node))
        {
            let possible = if is_backward {
                self.node(node).prev
            } else {
                self.node(node).next
            };
            if possible.is_none() {
                let parent = self.get_parent_or_throw(node);
                let idx = self.get_index_within_parent(node).unwrap_or(0)
                    + if is_backward { 0 } else { 1 };
                return self.resolve_element(parent, is_backward, idx);
            }
            return possible;
        }
        None
    }

    /// resolveElement(element, isBackward, focusOffset).
    pub fn resolve_element(
        &self,
        element: NodeKey,
        is_backward: bool,
        focus_offset: usize,
    ) -> Option<NodeKey> {
        let parent = self.node(element).parent;
        let mut offset = focus_offset as i64;
        let mut block = element;
        if let Some(p) = parent {
            if is_backward && focus_offset == 0 {
                offset = self.get_index_within_parent(block).map_or(-1, |i| i as i64);
                block = p;
            } else if !is_backward && focus_offset == self.get_children_size(block) {
                offset = self.get_index_within_parent(block).map_or(-1, |i| i as i64) + 1;
                block = p;
            }
        }
        let idx = if is_backward { offset - 1 } else { offset };
        if idx < 0 {
            return None;
        }
        self.get_child_at_index(block, idx as usize)
    }

    /// $modifySelectionAroundDecoratorsAndBlocks: the model part of modify
    /// that crosses decorators and blocks; true when it handled the move.
    pub(crate) fn modify_selection_around_decorators_and_blocks(
        &mut self,
        alter: Alter,
        is_backward: bool,
        granularity: Granularity,
        decorators_only: bool,
    ) -> bool {
        let sel = self.rs();
        if alter == Alter::Move && granularity == Granularity::Character && !sel.is_collapsed() {
            let (src, dst) = if is_backward == self.is_backward_of(&sel) {
                (sel.focus, PointRef::Anchor)
            } else {
                (sel.anchor, PointRef::Focus)
            };
            self.set_selection_point(dst, src.key, src.offset, src.ty);
            return true;
        }
        let initial_focus = self.caret_from_point(
            &sel.focus,
            if is_backward {
                CaretDirection::Previous
            } else {
                CaretDirection::Next
            },
        );
        let is_line_boundary = granularity == Granularity::LineBoundary;
        let collapse = alter == Alter::Move;
        let mut focus = initial_focus;
        let mut check_for_block = !decorators_only;
        let mut isolated = false;
        if !self.is_extendable_text_point_caret(&focus) {
            let mut it = self.sibling_carets(&focus);
            while let Some(sc) = it.next(self) {
                check_for_block = false;
                let origin = sc.origin();
                if self.node(origin).is_decorator() {
                    if self.is_isolated(origin) {
                        isolated = true;
                        break;
                    }
                    focus = sc;
                    if is_line_boundary && self.is_inline(origin) {
                        continue;
                    }
                }
                break;
            }
            if isolated {
                return true;
            }
            if check_for_block {
                let range = self.extend_caret_to_range(initial_focus);
                let mode = if alter == Alter::Extend {
                    RootMode::ShadowRoot
                } else {
                    RootMode::Root
                };
                let mut it = self.iter_node_carets(&range, mode);
                while let Some(next) = it.next(self) {
                    let origin = next.origin();
                    if next.is_child() {
                        if !self.is_inline(origin) {
                            focus = next;
                        }
                    } else if self.node(origin).is_element() {
                        continue;
                    } else if self.node(origin).is_decorator() && !self.is_inline(origin) {
                        focus = next;
                    }
                    break;
                }
            }
        }
        if focus == initial_focus {
            return false;
        }
        if collapse
            && !is_line_boundary
            && self.node(focus.origin()).is_decorator()
            && self.is_keyboard_selectable(focus.origin())
        {
            let mut ns = NodeSelection::new();
            ns.add(focus.origin());
            self.set_selection(Some(Selection::Node(ns)));
            return true;
        }
        let focus = self.normalize_caret(focus);
        if collapse {
            self.set_point_from_caret(PointRef::Anchor, &focus);
        }
        self.set_point_from_caret(PointRef::Focus, &focus);
        check_for_block || !is_line_boundary
    }

    /// The grapheme boundary before (or after) offset in a text node.
    pub(crate) fn grapheme_step(&self, key: NodeKey, offset: usize, is_backward: bool) -> usize {
        let text = self.node(key).text_str();
        step_grapheme(text, offset, is_backward)
    }
}

/// The grapheme cluster boundary next to offset in text.
pub fn step_grapheme(text: &str, offset: usize, is_backward: bool) -> usize {
    let offset = floor_char_boundary(text, offset);
    if is_backward {
        let mut last = 0;
        for (i, _) in text.grapheme_indices(true) {
            if i >= offset {
                break;
            }
            last = i;
        }
        if offset == 0 { 0 } else { last }
    } else {
        for (i, g) in text.grapheme_indices(true) {
            if i + g.len() > offset {
                return i + g.len();
            }
        }
        text.len()
    }
}

/// shouldDeleteExactlyOneCodeUnit: no astral characters and no emoji.
pub(crate) fn should_delete_exactly_one_code_unit(text: &str) -> bool {
    !(text.chars().any(|c| c as u32 > 0xffff) || text.chars().any(is_emoji))
}

/// \p{Emoji} (the Unicode Emoji property, as JavaScript's regex has it).
pub(crate) fn is_emoji(c: char) -> bool {
    let u = c as u32;
    matches!(u,
        0x23 | 0x2a | 0x30..=0x39 | 0xa9 | 0xae | 0x203c | 0x2049 | 0x2122 | 0x2139 | 0x2194..=0x2199
        | 0x21a9..=0x21aa | 0x231a..=0x231b | 0x2328 | 0x23cf | 0x23e9..=0x23f3 | 0x23f8..=0x23fa | 0x24c2
        | 0x25aa..=0x25ab | 0x25b6 | 0x25c0 | 0x25fb..=0x25fe | 0x2600..=0x2604 | 0x260e | 0x2611
        | 0x2614..=0x2615 | 0x2618 | 0x261d | 0x2620 | 0x2622..=0x2623 | 0x2626 | 0x262a | 0x262e..=0x262f
        | 0x2638..=0x263a | 0x2640 | 0x2642 | 0x2648..=0x2653 | 0x265f..=0x2660 | 0x2663 | 0x2665..=0x2666
        | 0x2668 | 0x267b | 0x267e..=0x267f | 0x2692..=0x2697 | 0x2699 | 0x269b..=0x269c | 0x26a0..=0x26a1
        | 0x26a7 | 0x26aa..=0x26ab | 0x26b0..=0x26b1 | 0x26bd..=0x26be | 0x26c4..=0x26c5 | 0x26c8
        | 0x26ce..=0x26cf | 0x26d1 | 0x26d3..=0x26d4 | 0x26e9..=0x26ea | 0x26f0..=0x26f5 | 0x26f7..=0x26fa
        | 0x26fd | 0x2702 | 0x2705 | 0x2708..=0x270d | 0x270f | 0x2712 | 0x2714 | 0x2716 | 0x271d | 0x2721
        | 0x2728 | 0x2733..=0x2734 | 0x2744 | 0x2747 | 0x274c | 0x274e | 0x2753..=0x2755 | 0x2757
        | 0x2763..=0x2764 | 0x2795..=0x2797 | 0x27a1 | 0x27b0 | 0x27bf | 0x2934..=0x2935 | 0x2b05..=0x2b07
        | 0x2b1b..=0x2b1c | 0x2b50 | 0x2b55 | 0x3030 | 0x303d | 0x3297 | 0x3299 | 0x1f000..=0x1faff)
}

/// text.split(/(?=\s)/g): pieces that each start with whitespace (but the first).
fn split_before_whitespace(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, c) in text.char_indices() {
        if i > 0 && rustryx_theme::authoring::js::is_js_whitespace(c) {
            out.push(&text[start..i]);
            start = i;
        }
    }
    out.push(&text[start..]);
    out
}

/// A piece of raw text (tokenizeRawText).
#[derive(Debug, PartialEq, Eq)]
pub enum RawPart<'a> {
    /// A line break (\n or \r\n).
    LineBreak,
    /// A tab.
    Tab,
    /// Text.
    Text(&'a str),
}

/// tokenizeRawText: text split into text, tabs and line breaks.
pub fn tokenize_raw_text(text: &str) -> Vec<RawPart<'_>> {
    let mut out = Vec::new();
    let b = text.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i < b.len() {
        let (sep, len) = if b[i] == b'\n' {
            (Some(RawPart::LineBreak), 1)
        } else if b[i] == b'\r' && i + 1 < b.len() && b[i + 1] == b'\n' {
            (Some(RawPart::LineBreak), 2)
        } else if b[i] == b'\t' {
            (Some(RawPart::Tab), 1)
        } else {
            (None, 1)
        };
        if let Some(s) = sep {
            if i > start {
                out.push(RawPart::Text(&text[start..i]));
            }
            out.push(s);
            i += len;
            start = i;
        } else {
            i += 1;
        }
    }
    if start < b.len() {
        out.push(RawPart::Text(&text[start..]));
    }
    out
}

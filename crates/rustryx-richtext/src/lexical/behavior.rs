//! The overridable node methods, dispatched on the node's type: the built-in
//! node classes' overrides and a custom class's hooks.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): the isInline, canBeEmpty,
//! canInsertTextBefore/After, isShadowRoot, canIndent, canMergeWith,
//! canMergeWhenEmpty, canReplaceWith, canInsertAfter, isParentRequired,
//! createParentElementNode, extractWithChild, excludeFromCopy, isIsolated,
//! isKeyboardSelectable, insertNewAfter and collapseAtStart overrides of
//! lexical/src/nodes/*.ts, @lexical/rich-text (HeadingNode, QuoteNode),
//! @lexical/list, @lexical/link, @lexical/code-core, @lexical/table and
//! @lexical/extension (HorizontalRuleNode).

use std::rc::Rc;

use super::class::ExtractDestination;
use super::cx::Cx;
use super::node::*;
use super::selection::{RangeSelection, Selection};
use super::state::StateConfig;

thread_local! {
    static QUOTE_SHADOW_ROOT: Rc<StateConfig<bool>> = StateConfig::boolean("shadowRoot");
}

/// The QuoteNode's flat "shadowRoot" state (quoteShadowRootState).
pub fn quote_shadow_root_state() -> Rc<StateConfig<bool>> {
    QUOTE_SHADOW_ROOT.with(|c| c.clone())
}

impl Cx {
    /// isInline.
    pub fn is_inline(&self, key: NodeKey) -> bool {
        let n = self.node(key);
        if let Some(class) = n.custom_class() {
            return class.is_inline(self, key);
        }
        match n.ty {
            NodeType::Text | NodeType::Tab | NodeType::CodeHighlight | NodeType::LineBreak => true,
            NodeType::Link | NodeType::AutoLink => true,
            NodeType::HorizontalRule => false,
            _ => n.is_decorator(),
        }
    }

    /// canBeEmpty.
    pub fn can_be_empty(&self, key: NodeKey) -> bool {
        let n = self.node(key);
        if let Some(class) = n.custom_class() {
            return class.can_be_empty(self, key);
        }
        !matches!(
            n.ty,
            NodeType::List
                | NodeType::Link
                | NodeType::AutoLink
                | NodeType::Table
                | NodeType::TableRow
                | NodeType::TableCell
        )
    }

    /// canInsertTextBefore.
    pub fn can_insert_text_before(&self, key: NodeKey) -> bool {
        let n = self.node(key);
        if let Some(class) = n.custom_class() {
            return class.can_insert_text_before(self, key);
        }
        !matches!(n.ty, NodeType::Tab | NodeType::Link | NodeType::AutoLink)
    }

    /// canInsertTextAfter.
    pub fn can_insert_text_after(&self, key: NodeKey) -> bool {
        let n = self.node(key);
        if let Some(class) = n.custom_class() {
            return class.can_insert_text_after(self, key);
        }
        !matches!(n.ty, NodeType::Tab | NodeType::Link | NodeType::AutoLink)
    }

    /// isShadowRoot.
    pub fn is_shadow_root(&self, key: NodeKey) -> bool {
        let n = self.node(key);
        if let Some(class) = n.custom_class() {
            return class.is_shadow_root(self, key);
        }
        match n.ty {
            NodeType::Table | NodeType::TableRow | NodeType::TableCell => true,
            NodeType::Quote => self.get_state(key, &quote_shadow_root_state()),
            _ => false,
        }
    }

    /// QuoteNode.setIsShadowRoot.
    pub fn quote_set_is_shadow_root(&mut self, key: NodeKey, is_shadow_root: bool) {
        self.set_state(key, &quote_shadow_root_state(), is_shadow_root);
    }

    /// canIndent.
    pub fn can_indent(&self, key: NodeKey) -> bool {
        let n = self.node(key);
        if let Some(class) = n.custom_class() {
            return class.can_indent(self, key);
        }
        !matches!(
            n.ty,
            NodeType::List
                | NodeType::Code
                | NodeType::Table
                | NodeType::TableRow
                | NodeType::TableCell
        )
    }

    /// canMergeWith(other).
    pub fn can_merge_with(&self, key: NodeKey, other: NodeKey) -> bool {
        let n = self.node(key);
        if let Some(class) = n.custom_class() {
            return class.can_merge_with(self, key, other);
        }
        match n.ty {
            NodeType::ListItem => {
                matches!(
                    self.node(other).ty,
                    NodeType::ListItem | NodeType::Paragraph
                )
            }
            _ => false,
        }
    }

    /// canMergeWhenEmpty.
    pub fn can_merge_when_empty(&self, key: NodeKey) -> bool {
        let n = self.node(key);
        if let Some(class) = n.custom_class() {
            return class.can_merge_when_empty(self, key);
        }
        matches!(n.ty, NodeType::Quote | NodeType::ListItem)
    }

    /// canReplaceWith(replacement).
    pub fn can_replace_with(&self, key: NodeKey, replacement: NodeKey) -> bool {
        let n = self.node(key);
        if let Some(class) = n.custom_class() {
            return class.can_replace_with(self, key, replacement);
        }
        match n.ty {
            NodeType::ListItem => self.node(replacement).ty == NodeType::ListItem,
            _ => true,
        }
    }

    /// canInsertAfter(node).
    pub fn can_insert_after(&self, key: NodeKey, node: NodeKey) -> bool {
        let n = self.node(key);
        if let Some(class) = n.custom_class() {
            return class.can_insert_after(self, key, node);
        }
        match n.ty {
            NodeType::ListItem => self.node(node).ty == NodeType::ListItem,
            _ => true,
        }
    }

    /// isParentRequired.
    pub fn is_parent_required(&self, key: NodeKey) -> bool {
        let n = self.node(key);
        if let Some(class) = n.custom_class() {
            return class.is_parent_required(self, key);
        }
        matches!(n.ty, NodeType::ListItem | NodeType::CodeHighlight)
    }

    /// createParentElementNode.
    pub fn create_parent_element_node(&mut self, key: NodeKey) -> NodeKey {
        if let Some(class) = self.node(key).custom_class().cloned() {
            return class.create_parent_element_node(self, key);
        }
        match self.node(key).ty {
            NodeType::ListItem => self.create_list_node(ListType::Bullet, 1.0),
            NodeType::CodeHighlight => self.create_code_node(None),
            _ => self.create_paragraph_node(),
        }
    }

    /// excludeFromCopy(destination).
    pub fn exclude_from_copy(&self, key: NodeKey, destination: Option<ExtractDestination>) -> bool {
        let n = self.node(key);
        if let Some(class) = n.custom_class() {
            return class.exclude_from_copy(self, key, destination);
        }
        false
    }

    /// isIsolated (decorators).
    pub fn is_isolated(&self, key: NodeKey) -> bool {
        let n = self.node(key);
        if let Some(class) = n.custom_class() {
            return class.is_isolated(self, key);
        }
        false
    }

    /// isKeyboardSelectable (decorators).
    pub fn is_keyboard_selectable(&self, key: NodeKey) -> bool {
        let n = self.node(key);
        if let Some(class) = n.custom_class() {
            return class.is_keyboard_selectable(self, key);
        }
        true
    }

    /// canHaveFormat (text).
    pub fn can_have_format(&self, key: NodeKey) -> bool {
        let n = self.node(key);
        if let Some(class) = n.custom_class() {
            return class.can_have_format(self, key);
        }
        n.ty != NodeType::CodeHighlight
    }

    /// extractWithChild(child, selection, destination).
    pub fn extract_with_child(
        &self,
        key: NodeKey,
        child: NodeKey,
        selection: Option<&Selection>,
        destination: ExtractDestination,
    ) -> bool {
        let n = self.node(key);
        if let Some(class) = n.custom_class() {
            return class.extract_with_child(self, key, child, selection, destination);
        }
        match n.ty {
            NodeType::Paragraph => {
                let Some(Selection::Range(sel)) = selection else {
                    return false;
                };
                let e = self.node(key).element().expect("element");
                if e.format == ElementFormat::None && e.indent == 0 && e.style.is_empty() {
                    return false;
                }
                if self.is_block_fully_selected(key, sel) {
                    let text = self.get_text_content(key);
                    return !text.is_empty() && self.range_text_content(sel) == text;
                }
                false
            }
            NodeType::Heading => true,
            NodeType::List => self.node(child).ty == NodeType::ListItem,
            NodeType::ListItem => {
                let Some(Selection::Range(sel)) = selection else {
                    return false;
                };
                self.is_parent_of(key, sel.anchor.key)
                    && self.is_parent_of(key, sel.focus.key)
                    && super::node::utf16_len(&self.get_text_content(key))
                        == super::node::utf16_len(&self.range_text_content(sel))
            }
            NodeType::Link | NodeType::AutoLink => {
                let Some(Selection::Range(sel)) = selection else {
                    return false;
                };
                (sel.anchor.key == key || self.is_parent_of(key, sel.anchor.key))
                    && (sel.focus.key == key || self.is_parent_of(key, sel.focus.key))
                    && !self.range_text_content(sel).is_empty()
            }
            NodeType::Table | NodeType::TableRow => destination == ExtractDestination::Html,
            _ => false,
        }
    }

    /// insertNewAfter(selection, restoreSelection): the block Enter makes
    /// after this one, given the selection the split happens at.
    pub fn insert_new_after(
        &mut self,
        key: NodeKey,
        selection: &RangeSelection,
        restore_selection: bool,
    ) -> Option<NodeKey> {
        if let Some(class) = self.node(key).custom_class().cloned() {
            return class.insert_new_after(self, key, selection, restore_selection);
        }
        let (format, style) = (selection.format, selection.style.clone());
        match self.node(key).ty {
            NodeType::Paragraph | NodeType::Quote => {
                let new = self.create_paragraph_node();
                self.element_set_text_format(new, format);
                self.element_set_text_style(new, &style);
                let dir = self.get_direction(key);
                self.element_set_direction(new, dir);
                let f = self.get_format_type(key);
                self.element_set_format(new, f);
                let s = self.get_element_style(key).to_string();
                self.element_set_style(new, &s);
                self.insert_after_with(key, new, restore_selection);
                Some(new)
            }
            NodeType::Heading => {
                Some(self.heading_insert_new_after(key, Some(selection), restore_selection))
            }
            // AutoLinkNode inherits LinkNode.insertNewAfter ($copyNode).
            NodeType::ListItem | NodeType::Link | NodeType::AutoLink => {
                let new = self.copy_node(key);
                self.insert_after_with(key, new, restore_selection);
                Some(new)
            }
            NodeType::Code => self.code_insert_new_after(key, selection),
            _ => None,
        }
    }

    fn heading_insert_new_after(
        &mut self,
        key: NodeKey,
        sel: Option<&RangeSelection>,
        restore_selection: bool,
    ) -> NodeKey {
        let anchor_offset = sel.as_ref().map_or(0, |s| s.anchor.offset);
        let last_desc = self.get_last_descendant(key);
        let is_at_end = match last_desc {
            None => true,
            Some(ld) => sel.is_some_and(|s| {
                s.anchor.key == ld && anchor_offset == self.get_text_content_size(ld)
            }),
        };
        let new = if is_at_end || sel.is_none() {
            self.create_paragraph_node()
        } else {
            let tag = self.node(key).heading_tag().unwrap_or_default();
            let h = self.create_heading_node(tag);
            let f = self.get_format_type(key);
            self.element_set_format(h, f);
            let s = self.get_element_style(key).to_string();
            self.element_set_style(h, &s);
            h
        };
        let dir = self.get_direction(key);
        self.element_set_direction(new, dir);
        self.insert_after_with(key, new, restore_selection);
        if anchor_offset == 0 && !self.is_empty(key) && sel.is_some() {
            let paragraph = self.create_paragraph_node();
            self.select(paragraph, None, None);
            self.replace(key, paragraph, true);
        }
        new
    }

    /// collapseAtStart(selection): Backspace at the very start of the
    /// block; true when the block handled it.
    pub fn collapse_at_start(&mut self, key: NodeKey) -> bool {
        if let Some(class) = self.node(key).custom_class().cloned() {
            return class.collapse_at_start(self, key);
        }
        match self.node(key).ty {
            NodeType::Root | NodeType::TableCell => true,
            NodeType::Paragraph => {
                let all_blank = self.get_children(key).iter().all(|&c| {
                    self.node(c).is_text()
                        && self
                            .get_text_content(c)
                            .chars()
                            .all(rustryx_theme::authoring::js::is_js_whitespace)
                });
                if all_blank {
                    if self.node(key).next.is_some() {
                        self.select_next(key, None, None);
                        self.remove(key);
                        return true;
                    }
                    if self.node(key).prev.is_some() {
                        self.select_previous(key, None, None);
                        self.remove(key);
                        return true;
                    }
                }
                false
            }
            NodeType::Quote => {
                if self.is_shadow_root(key) {
                    for child in self.get_children(key) {
                        self.insert_before(key, child);
                    }
                    self.remove(key);
                    return true;
                }
                let paragraph = self.create_paragraph_node();
                for child in self.get_children(key) {
                    self.append(paragraph, &[child]);
                }
                self.replace(key, paragraph, false);
                true
            }
            NodeType::Heading => {
                if self.is_empty(key) {
                    let paragraph = self.create_paragraph_node();
                    for child in self.get_children(key) {
                        self.append(paragraph, &[child]);
                    }
                    self.replace(key, paragraph, false);
                }
                true
            }
            NodeType::ListItem => self.list_item_collapse_at_start(key),
            NodeType::Code => {
                let paragraph = self.create_paragraph_node();
                for child in self.get_children(key) {
                    self.append(paragraph, &[child]);
                }
                self.replace(key, paragraph, false);
                true
            }
            _ => false,
        }
    }
}

//! @lexical/rich-text's registerRichText: the command handlers of a rich
//! text editor (typing, deleting, Enter, formats, alignment, indent,
//! arrows around decorators and shadow roots, select all, copy, cut, paste).
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): @lexical/rich-text/src/index.ts.

use std::rc::Rc;

use super::caret::{CaretDirection, PointCaret, RootMode};
use super::commands::*;
use super::cx::Cx;
use super::editor::{Editor, Unregister, UpdateOptions, merge_register};
use super::node::*;
use super::selection::{NodeSelection, PointRef, PointType, Selection};

/// When a format escapes (EscapeFormatTriggerConfig's entry for one format).
#[derive(Clone, Debug, Default)]
pub struct TriggerConfig {
    /// On Enter.
    pub enter: bool,
    /// On a click.
    pub click: bool,
    /// On an arrow key.
    pub arrow: bool,
    /// On Space.
    pub space: bool,
    /// On Tab.
    pub tab: bool,
    /// Only when the caret is at the formatted text's edge.
    pub only_at_boundary: bool,
}

/// The formats that turn off on each trigger.
pub type EscapeFormatTriggers = Vec<(TextFormatType, TriggerConfig)>;

/// DEFAULT_ESCAPE_FORMAT_TRIGGERS: capitalize, lowercase and uppercase end
/// at Enter, Space and Tab.
pub fn default_escape_format_triggers() -> EscapeFormatTriggers {
    let t = TriggerConfig {
        enter: true,
        space: true,
        tab: true,
        ..TriggerConfig::default()
    };
    vec![
        (TextFormatType::Capitalize, t.clone()),
        (TextFormatType::Lowercase, t.clone()),
        (TextFormatType::Uppercase, t),
    ]
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum Trigger {
    Enter,
    Click,
    Arrow,
    Space,
    Tab,
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum Edge {
    Start,
    End,
    Both,
}

impl Cx {
    fn escape_formats_for_trigger(
        &mut self,
        trigger: Trigger,
        edge: Edge,
        config: &EscapeFormatTriggers,
    ) {
        let Some(sel) = self.range_selection().cloned() else {
            return;
        };
        let mut is_boundary = false;
        let mut anchor_node = None;
        if sel.is_collapsed() && sel.anchor.ty == PointType::Text {
            let n = sel.anchor.key;
            anchor_node = Some(n);
            let offset = sel.anchor.offset;
            let at_end = offset == self.get_text_content_size(n) && self.node(n).next.is_none();
            let at_start = offset == 0 && self.node(n).prev.is_none();
            is_boundary = match edge {
                Edge::End => at_end,
                Edge::Start => at_start,
                Edge::Both => at_end || at_start,
            };
        }
        let mut escaped_boundary = false;
        for (format, t) in config {
            let on = match trigger {
                Trigger::Enter => t.enter,
                Trigger::Click => t.click,
                Trigger::Arrow => t.arrow,
                Trigger::Space => t.space,
                Trigger::Tab => t.tab,
            };
            if !on {
                continue;
            }
            if t.only_at_boundary {
                if !is_boundary
                    || !anchor_node
                        .is_some_and(|a| self.node(a).is_text() && self.text_has_format(a, *format))
                {
                    continue;
                }
                escaped_boundary = true;
            }
            if let Some(r) = self.range_selection_mut()
                && r.has_format(*format)
            {
                r.toggle_format(*format);
            }
        }
        if escaped_boundary && let Some(r) = self.range_selection_mut() {
            r.set_style("");
        }
    }

    /// $isSelectionCollapsedAtFrontOfIndentedBlock.
    pub fn is_selection_collapsed_at_front_of_indented_block(&self) -> bool {
        let Some(sel) = self.range_selection() else {
            return false;
        };
        if !sel.is_collapsed() || sel.anchor.offset != 0 {
            return false;
        }
        let a = sel.anchor.key;
        if a.is_root() {
            return false;
        }
        let element = self.get_nearest_block_element_ancestor_or_throw(a);
        self.get_indent(element) > 0
            && (element == a || Some(a) == self.get_first_descendant(element))
    }

    /// $needsBlockCursorBeside.
    pub fn needs_block_cursor_beside(&self, node: Option<NodeKey>) -> bool {
        let Some(n) = node else {
            return false;
        };
        if self.is_inline(n) {
            return false;
        }
        if self.node(n).is_decorator() {
            return true;
        }
        if self.node(n).is_element() {
            if self.is_shadow_root(n) {
                let parent = self.node(n).parent;
                return !parent
                    .is_some_and(|p| self.node(p).is_element() && self.is_shadow_root(p));
            }
            return !self.can_be_empty(n);
        }
        false
    }

    fn is_selection_at_end_of_root(&self) -> bool {
        self.range_selection().is_some_and(|s| {
            s.focus.key.is_root() && s.focus.offset == self.get_children_size(NodeKey::ROOT)
        })
    }

    fn is_selection_at_start_of_root(&self) -> bool {
        self.range_selection()
            .is_some_and(|s| s.focus.key.is_root() && s.focus.offset == 0)
    }

    fn is_block_cursor_at_root_edge(&self, dir: CaretDirection) -> bool {
        let Some(sel) = self.range_selection() else {
            return false;
        };
        if !sel.is_collapsed() {
            return false;
        }
        let is_next = dir == CaretDirection::Next;
        if !(if is_next {
            self.is_selection_at_end_of_root()
        } else {
            self.is_selection_at_start_of_root()
        }) {
            return false;
        }
        let offset = sel.focus.offset;
        let idx = if is_next {
            offset.checked_sub(1)
        } else {
            Some(offset)
        };
        self.needs_block_cursor_beside(idx.and_then(|i| self.get_child_at_index(NodeKey::ROOT, i)))
    }

    fn try_enter_from_block_cursor(&mut self, dir: CaretDirection) -> bool {
        let Some(sel) = self.range_selection().cloned() else {
            return false;
        };
        if !sel.is_collapsed() || sel.anchor.ty != PointType::Element {
            return false;
        }
        let caret = self.caret_from_point(&sel.anchor, dir);
        let child = self.get_node_at_caret(&caret);
        if let Some(c) = child
            && self.is_shadow_root_node(Some(c))
            && !self.is_inline(c)
        {
            let n = self.normalize_caret(PointCaret::Child { origin: c, dir });
            let r = self.get_collapsed_caret_range(n);
            self.set_selection_from_caret_range(&r);
            return true;
        }
        false
    }

    fn try_exit_shadow_root_to_block_cursor(&mut self, dir: CaretDirection) -> bool {
        let Some(sel) = self.range_selection().cloned() else {
            return false;
        };
        if !sel.is_collapsed() {
            return false;
        }
        let focus_caret = self.caret_from_point(&sel.focus, dir);
        let Some(shadow) = self.find_matching_parent(focus_caret.origin(), |cx, n| {
            cx.is_shadow_root_node(Some(n))
        }) else {
            return false;
        };
        let focus_node = sel.focus.key;
        if shadow != focus_node && !self.has_ancestor(focus_node, shadow) {
            return false;
        }
        let text_range = self.get_caret_range(
            focus_caret,
            PointCaret::Sibling {
                origin: shadow,
                dir,
            },
        );
        if self
            .get_text_slices(&text_range)
            .iter()
            .flatten()
            .any(|s| s.distance != 0)
        {
            return false;
        }
        let range = self.get_caret_range(text_range.anchor.sibling_caret(), text_range.focus);
        let mut prev_origin = range.anchor.origin();
        let mut it = self.iter_node_carets(&range, RootMode::Root);
        while let Some(c) = it.next(self) {
            if !(c.is_sibling() && Some(c.origin()) == self.node(prev_origin).parent) {
                return false;
            }
            prev_origin = c.origin();
        }
        let mut prev_shadow = shadow;
        let ext = self.extend_caret_to_range(PointCaret::Sibling {
            origin: shadow,
            dir,
        });
        let mut it = self.iter_node_carets(&ext, RootMode::Root);
        while let Some(c) = it.next(self) {
            if Some(c.origin()) == self.node(prev_shadow).parent {
                if !self.is_shadow_root_node(Some(c.origin())) {
                    break;
                }
                prev_shadow = c.origin();
                continue;
            }
            if self.needs_block_cursor_beside(Some(c.origin())) {
                let sr = PointCaret::Sibling {
                    origin: prev_shadow,
                    dir,
                };
                let r = self.get_caret_range(sr, sr);
                self.set_selection_from_caret_range(&r);
                return true;
            }
            break;
        }
        false
    }

    fn try_block_cursor_shadow_root_navigation(&mut self, dir: CaretDirection) -> bool {
        self.try_exit_shadow_root_to_block_cursor(dir) || self.try_enter_from_block_cursor(dir)
    }

    fn is_selectable_block_decorator(&self, n: Option<NodeKey>) -> bool {
        n.is_some_and(|n| {
            self.node(n).is_decorator()
                && !self.is_inline(n)
                && !self.is_isolated(n)
                && self.is_keyboard_selectable(n)
        })
    }

    fn select_node_only(&mut self, key: NodeKey) {
        let mut ns = NodeSelection::new();
        ns.add(key);
        self.set_selection(Some(Selection::Node(ns)));
    }

    /// $tryDecoratorLineNavigation without a DOM: the line test uses the
    /// view's layout hook (a block with text moves to the decorator only
    /// from its first or last line).
    fn try_decorator_line_navigation(&mut self, is_backward: bool) -> bool {
        let Some(sel) = self.range_selection().cloned() else {
            return false;
        };
        if !sel.is_collapsed() {
            return false;
        }
        let focus = sel.focus;
        let focus_node = focus.key;
        let dir = if is_backward {
            CaretDirection::Previous
        } else {
            CaretDirection::Next
        };
        let focus_caret = self.caret_from_point(&focus, dir);
        if focus.ty == PointType::Element
            && self.node(focus_node).is_element()
            && self.is_root_or_shadow_root(Some(focus_node))
        {
            let adj = self.get_node_at_caret(&focus_caret);
            if self.is_selectable_block_decorator(adj) {
                self.select_node_only(adj.expect("adj"));
                return true;
            }
            return false;
        }
        let start = if self.node(focus_node).is_element() {
            focus_node
        } else {
            self.get_parent_or_throw(focus_node)
        };
        let top = self.find_matching_parent(start, |cx, n| {
            cx.node(n).is_element()
                && !cx.is_inline(n)
                && cx.is_root_or_shadow_root(cx.node(n).parent)
        });
        let Some(top) = top else {
            return false;
        };
        let adj = self.get_node_at_caret(&PointCaret::Sibling { origin: top, dir });
        if !self.is_selectable_block_decorator(adj) {
            return false;
        }
        let adj = adj.expect("adj");
        if self.get_text_content_size(top) == 0 {
            self.select_node_only(adj);
            return true;
        }
        let layout = self.editor.selection_layout();
        let Some(layout) = layout else {
            return false;
        };
        match layout.vertical(self, &focus, is_backward) {
            None => {
                self.select_node_only(adj);
                true
            }
            Some(p) if p.key == top || self.has_ancestor(p.key, top) => false,
            Some(_) => {
                self.select_node_only(adj);
                true
            }
        }
    }

    fn exit_node_selection_toward(&mut self, node: NodeKey, dir: CaretDirection) {
        let caret = PointCaret::Sibling { origin: node, dir };
        let sibling = self.get_adjacent_caret(&caret);
        if let Some(s) = sibling
            && self.node(s.origin()).is_element()
            && !self.is_inline(s.origin())
            && self.is_shadow_root(s.origin())
        {
            let r = self.get_collapsed_caret_range(caret);
            self.set_selection_from_caret_range(&r);
        } else if dir == CaretDirection::Next {
            self.select_next(node, Some(0), Some(0));
        } else {
            self.select_previous(node, None, None);
        }
    }

    fn convert_contiguous_node_selection(&mut self, dir: CaretDirection) -> bool {
        let Some(Selection::Node(ns)) = self.get_selection().cloned() else {
            return false;
        };
        let mut carets: Vec<PointCaret> = ns
            .nodes
            .iter()
            .filter(|k| self.has_node(**k))
            .map(|&k| PointCaret::Sibling {
                origin: k,
                dir: CaretDirection::Next,
            })
            .collect();
        carets.sort_by(|a, b| self.compare_point_caret_next(a, b).cmp(&0));
        let (Some(&first), Some(&last)) = (carets.first(), carets.last()) else {
            return false;
        };
        for i in 0..carets.len() - 1 {
            if Some(carets[i + 1].origin()) != self.get_node_at_caret(&carets[i]) {
                return false;
            }
        }
        let r = self.get_caret_range(self.rewind_sibling_caret(&first), last);
        let r = self.get_caret_range_in_direction(&r, dir);
        self.set_selection_from_caret_range(&r);
        self.state.flush_sync = true;
        true
    }

    fn promote_node_selection_to_block_edge(
        &mut self,
        is_backward: bool,
        event: &KeyEvent,
    ) -> bool {
        event.prevent_default();
        event.stop_propagation();
        let Some(Selection::Node(ns)) = self.get_selection().cloned() else {
            return true;
        };
        let mut carets: Vec<PointCaret> = ns
            .nodes
            .iter()
            .filter(|k| self.has_node(**k))
            .map(|&k| PointCaret::Sibling {
                origin: k,
                dir: CaretDirection::Next,
            })
            .collect();
        if carets.is_empty() {
            return true;
        }
        carets.sort_by(|a, b| self.compare_point_caret_next(a, b).cmp(&0));
        let target = if is_backward {
            carets[0]
        } else {
            *carets.last().expect("non-empty")
        }
        .origin();
        let block = self
            .find_matching_parent(target, |cx, n| {
                n != target && cx.node(n).is_element() && !cx.is_inline(n)
            })
            .unwrap_or(NodeKey::ROOT);
        let offset = if is_backward {
            0
        } else {
            self.get_children_size(block)
        };
        self.select(block, Some(offset), Some(offset));
        true
    }

    /// FORMAT_ELEMENT_COMMAND's work: each selected block gets the format.
    pub fn format_selected_elements(&mut self, format: ElementFormat) -> bool {
        let Some(sel) = self.get_selection().cloned() else {
            return false;
        };
        if matches!(sel, Selection::Table(_)) {
            return false;
        }
        for node in self.selection_nodes_of(&sel) {
            if let Some(e) =
                self.find_matching_parent(node, |cx, n| cx.node(n).is_element() && !cx.is_inline(n))
            {
                self.element_set_format(e, format);
            }
        }
        true
    }
}

/// registerRichText(editor): the rich text command handlers, with the
/// default escape-format triggers.
pub fn register_rich_text(editor: &Editor) -> Unregister {
    register_rich_text_with(editor, default_escape_format_triggers())
}

/// registerRichText(editor, escapeFormatTriggers).
pub fn register_rich_text_with(editor: &Editor, triggers: EscapeFormatTriggers) -> Unregister {
    let triggers = Rc::new(triggers);
    let t = |t: &Rc<EscapeFormatTriggers>| t.clone();
    let tc = t(&triggers);
    let tl = t(&triggers);
    let tr = t(&triggers);
    let te = t(&triggers);
    let ts = t(&triggers);
    let tt = t(&triggers);
    let ed_paste = editor.clone();
    let ed_cut = editor.clone();
    merge_register(vec![
        editor.register_command(
            &CLICK_COMMAND,
            move |cx, event| {
                if let Some(Selection::Node(ns)) = cx.get_selection().cloned() {
                    if let Some(target) = event.target
                        && ns.nodes.iter().any(|k| {
                            *k == target || (cx.has_node(target) && cx.has_ancestor(target, *k))
                        })
                    {
                        return false;
                    }
                    if let Some(Selection::Node(n)) = cx.get_selection_mut() {
                        n.clear();
                    }
                    return true;
                }
                if cx.range_selection().is_some() {
                    cx.escape_formats_for_trigger(Trigger::Click, Edge::Both, &tc);
                }
                false
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &DELETE_CHARACTER_COMMAND,
            |cx, &is_backward| match cx.get_selection() {
                Some(Selection::Range(_)) => {
                    cx.selection_delete_character(is_backward);
                    true
                }
                Some(Selection::Node(_)) => {
                    cx.node_selection_delete_nodes();
                    true
                }
                _ => false,
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &DELETE_WORD_COMMAND,
            |cx, &is_backward| {
                if cx.range_selection().is_none() {
                    return false;
                }
                cx.selection_delete_word(is_backward);
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &DELETE_LINE_COMMAND,
            |cx, &is_backward| {
                if cx.range_selection().is_none() {
                    return false;
                }
                cx.selection_delete_line(is_backward);
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &CONTROLLED_TEXT_INSERTION_COMMAND,
            |cx, text| {
                if cx.get_selection().is_some() {
                    cx.selection_insert_text(text);
                }
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &REMOVE_TEXT_COMMAND,
            |cx, _| {
                if cx.range_selection().is_none() {
                    return false;
                }
                cx.selection_remove_text();
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &FORMAT_TEXT_COMMAND,
            |cx, &format| {
                if !matches!(
                    cx.get_selection(),
                    Some(Selection::Range(_)) | Some(Selection::Node(_))
                ) {
                    return false;
                }
                cx.selection_format_text(format, None);
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &SET_TEXT_FORMAT_COMMAND,
            |cx, formats| {
                if !matches!(
                    cx.get_selection(),
                    Some(Selection::Range(_)) | Some(Selection::Node(_))
                ) {
                    return false;
                }
                cx.selection_set_text_format(formats);
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &FORMAT_ELEMENT_COMMAND,
            |cx, &format| cx.format_selected_elements(format),
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &INSERT_LINE_BREAK_COMMAND,
            |cx, &select_start| {
                if cx.range_selection().is_none() {
                    return false;
                }
                cx.selection_insert_line_break(select_start);
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &INSERT_PARAGRAPH_COMMAND,
            |cx, _| {
                if cx.range_selection().is_none() {
                    return false;
                }
                cx.selection_insert_paragraph();
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &INSERT_TAB_COMMAND,
            |cx, _| {
                let tab = cx.create_tab_node();
                if let Some(r) = cx.range_selection().cloned() {
                    cx.text_set_format(tab, r.format);
                    cx.text_set_style(tab, &r.style);
                }
                cx.insert_nodes(&[tab]);
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &INDENT_CONTENT_COMMAND,
            |cx, _| {
                cx.handle_indent_and_outdent(&|cx, block| {
                    let i = cx.get_indent(block);
                    cx.set_indent(block, i + 1);
                })
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &OUTDENT_CONTENT_COMMAND,
            |cx, _| {
                cx.handle_indent_and_outdent(&|cx, block| {
                    let i = cx.get_indent(block);
                    if i > 0 {
                        cx.set_indent(block, i - 1);
                    }
                })
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &KEY_ARROW_UP_COMMAND,
            |cx, event| arrow_vertical(cx, event, true),
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &KEY_ARROW_DOWN_COMMAND,
            |cx, event| arrow_vertical(cx, event, false),
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &KEY_ARROW_LEFT_COMMAND,
            move |cx, event| arrow_horizontal(cx, event, true, &tl),
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &KEY_ARROW_RIGHT_COMMAND,
            move |cx, event| arrow_horizontal(cx, event, false, &tr),
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &KEY_BACKSPACE_COMMAND,
            |cx, event| {
                match cx.get_selection() {
                    Some(Selection::Range(_)) => {
                        if cx.is_selection_collapsed_at_front_of_indented_block() {
                            event.prevent_default();
                            return cx.dispatch_command(&OUTDENT_CONTENT_COMMAND, &());
                        }
                    }
                    Some(Selection::Node(_)) => {}
                    _ => return false,
                }
                event.prevent_default();
                cx.dispatch_command(&DELETE_CHARACTER_COMMAND, &true)
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &KEY_DELETE_COMMAND,
            |cx, event| {
                if !matches!(
                    cx.get_selection(),
                    Some(Selection::Range(_)) | Some(Selection::Node(_))
                ) {
                    return false;
                }
                event.prevent_default();
                cx.dispatch_command(&DELETE_CHARACTER_COMMAND, &false)
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &KEY_ENTER_COMMAND,
            move |cx, event| {
                if let Some(Selection::Node(ns)) = cx.get_selection().cloned() {
                    let nodes: Vec<NodeKey> = ns
                        .nodes
                        .iter()
                        .copied()
                        .filter(|k| cx.has_node(*k))
                        .collect();
                    if nodes.len() == 1
                        && cx.node(nodes[0]).is_decorator()
                        && !cx.is_inline(nodes[0])
                    {
                        cx.select_next(nodes[0], None, None);
                    }
                }
                if cx.range_selection().is_none() {
                    return false;
                }
                cx.escape_formats_for_trigger(Trigger::Enter, Edge::Both, &te);
                if let Some(e) = event {
                    e.prevent_default();
                    if e.shift_key {
                        return cx.dispatch_command(&INSERT_LINE_BREAK_COMMAND, &false);
                    }
                }
                cx.dispatch_command(&INSERT_PARAGRAPH_COMMAND, &())
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &KEY_ESCAPE_COMMAND,
            |cx, _| {
                if cx.range_selection().is_none() {
                    return false;
                }
                cx.editor().request_blur();
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &SELECT_ALL_COMMAND,
            |cx, _| {
                cx.select_all_root();
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &COPY_COMMAND,
            |cx, event| {
                cx.copy_to_clipboard_event(event);
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &CUT_COMMAND,
            move |cx, event| {
                if let Some(r) = cx.range_selection().cloned()
                    && !r.is_collapsed()
                {
                    cx.expand_selection_to_whole_document_public();
                }
                cx.add_update_tag(super::CUT_TAG);
                cx.copy_to_clipboard_event(event);
                let _ = &ed_cut;
                match cx.get_selection().cloned() {
                    Some(Selection::Range(_)) => cx.selection_remove_text(),
                    Some(Selection::Node(ns)) => {
                        for k in ns.nodes {
                            if cx.has_node(k) {
                                cx.remove(k);
                            }
                        }
                    }
                    _ => {}
                }
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &PASTE_COMMAND,
            move |cx, event| {
                if cx.get_selection().is_none() {
                    return false;
                }
                event.prevent_default();
                let data = event.clipboard_data.borrow().clone();
                ed_paste.update_with(
                    move |cx: &mut Cx| {
                        if cx.get_selection().is_some() {
                            cx.insert_data_transfer_for_rich_text(&data);
                        }
                    },
                    UpdateOptions::tag(super::PASTE_TAG),
                );
                let _ = cx;
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &KEY_SPACE_COMMAND,
            move |cx, _| {
                cx.escape_formats_for_trigger(Trigger::Space, Edge::Both, &ts);
                false
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &KEY_TAB_COMMAND,
            move |cx, _| {
                cx.escape_formats_for_trigger(Trigger::Tab, Edge::Both, &tt);
                false
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &MOVE_TO_END,
            |cx, event| move_to_edge(cx, event, false),
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &MOVE_TO_START,
            |cx, event| move_to_edge(cx, event, true),
            COMMAND_PRIORITY_EDITOR,
        ),
    ])
}

fn arrow_vertical(cx: &mut Cx, event: &KeyEvent, up: bool) -> bool {
    let dir = if up {
        CaretDirection::Previous
    } else {
        CaretDirection::Next
    };
    if let Some(Selection::Node(ns)) = cx.get_selection().cloned() {
        let nodes: Vec<NodeKey> = ns
            .nodes
            .iter()
            .copied()
            .filter(|k| cx.has_node(*k))
            .collect();
        if !nodes.is_empty() {
            if event.shift_key && cx.convert_contiguous_node_selection(dir) {
            } else {
                event.prevent_default();
                cx.exit_node_selection_toward(nodes[0], dir);
                return true;
            }
        }
    }
    if cx.range_selection().is_some() {
        let at_edge = if up {
            cx.is_selection_at_start_of_root()
        } else {
            cx.is_selection_at_end_of_root()
        };
        if at_edge {
            event.prevent_default();
            return true;
        }
        if !event.shift_key && cx.try_block_cursor_shadow_root_navigation(dir) {
            event.prevent_default();
            return true;
        }
        if !event.shift_key && cx.try_decorator_line_navigation(up) {
            event.prevent_default();
            return true;
        }
    }
    false
}

fn arrow_horizontal(
    cx: &mut Cx,
    event: &KeyEvent,
    left: bool,
    triggers: &EscapeFormatTriggers,
) -> bool {
    if let Some(Selection::Node(ns)) = cx.get_selection().cloned() {
        let nodes: Vec<NodeKey> = ns
            .nodes
            .iter()
            .copied()
            .filter(|k| cx.has_node(*k))
            .collect();
        if !nodes.is_empty() {
            let rtl = cx.is_parent_rtl(nodes[0]);
            let dir = if left == rtl {
                CaretDirection::Next
            } else {
                CaretDirection::Previous
            };
            if event.shift_key && cx.convert_contiguous_node_selection(dir) {
            } else {
                event.prevent_default();
                cx.exit_node_selection_toward(nodes[0], dir);
                return true;
            }
        }
    }
    let Some(sel) = cx.range_selection().cloned() else {
        return false;
    };
    let rtl = cx.is_parent_rtl(sel.anchor.key);
    let dir = if left == rtl {
        CaretDirection::Next
    } else {
        CaretDirection::Previous
    };
    if cx.is_block_cursor_at_root_edge(dir) {
        event.prevent_default();
        return true;
    }
    if !event.shift_key && cx.try_block_cursor_shadow_root_navigation(dir) {
        event.prevent_default();
        return true;
    }
    if !event.shift_key {
        cx.escape_formats_for_trigger(
            Trigger::Arrow,
            if left { Edge::Start } else { Edge::End },
            triggers,
        );
    }
    if cx.should_override_default_character_selection(left) {
        event.prevent_default();
        cx.move_character(event.shift_key, left);
        return true;
    }
    false
}

fn move_to_edge(cx: &mut Cx, event: &KeyEvent, to_start: bool) -> bool {
    if let Some(Selection::Node(_)) = cx.get_selection() {
        return cx.promote_node_selection_to_block_edge(to_start, event);
    }
    let Some(sel) = cx.range_selection().cloned() else {
        return false;
    };
    if !to_start {
        let anchor = sel.anchor;
        if anchor.ty != PointType::Element || anchor.offset != 0 {
            return false;
        }
        let element = anchor.key;
        if !cx.node(element).is_element() {
            return false;
        }
        let first = cx.get_first_child(element);
        if !first.is_some_and(|f| cx.node(f).is_decorator() && cx.is_inline(f)) {
            return false;
        }
        cx.select_end(element);
        if event.shift_key {
            cx.set_selection_point(PointRef::Anchor, element, 0, PointType::Element);
        }
        event.prevent_default();
        event.stop_propagation();
        return true;
    }
    let focus_block = cx.find_matching_parent(sel.focus.key, |cx, n| {
        cx.node(n).is_element() && !cx.is_inline(n)
    });
    let Some(fb) = focus_block else {
        return false;
    };
    let first = cx.get_first_child(fb);
    if !first.is_some_and(|f| cx.node(f).is_decorator() && cx.is_inline(f)) {
        return false;
    }
    let ab = cx.find_matching_parent(sel.anchor.key, |cx, n| {
        cx.node(n).is_element() && !cx.is_inline(n)
    });
    if ab != Some(fb) {
        return false;
    }
    if sel.focus.ty == PointType::Element && sel.focus.key == fb && sel.focus.offset == 0 {
        return false;
    }
    cx.set_selection_point(PointRef::Focus, fb, 0, PointType::Element);
    if !event.shift_key {
        cx.set_selection_point(PointRef::Anchor, fb, 0, PointType::Element);
    }
    event.prevent_default();
    event.stop_propagation();
    true
}

impl Cx {
    /// INTERNAL_$expandSelectionToWholeDocument for cut.
    pub(crate) fn expand_selection_to_whole_document_public(&mut self) {
        let sel = self.range_selection().cloned().expect("range");
        if self.is_empty(NodeKey::ROOT) || !self.is_block_fully_selected(NodeKey::ROOT, &sel) {
            return;
        }
        let size = self.get_children_size(NodeKey::ROOT);
        self.set_selection_point(PointRef::Anchor, NodeKey::ROOT, 0, PointType::Element);
        self.set_selection_point(PointRef::Focus, NodeKey::ROOT, size, PointType::Element);
    }
}

/// HorizontalRuleExtension's registration: INSERT_HORIZONTAL_RULE_COMMAND
/// inserts a rule at the nearest root, and a click on a rule selects it
/// (shift-click adds it to a node selection).
pub fn register_horizontal_rule(editor: &Editor) -> Unregister {
    merge_register(vec![
        editor.register_command(
            &INSERT_HORIZONTAL_RULE_COMMAND,
            |cx, _| {
                if cx.range_selection().is_none() {
                    return false;
                }
                let hr = cx.create_horizontal_rule_node();
                cx.insert_node_to_nearest_root(hr);
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &CLICK_COMMAND,
            |cx, event| {
                let Some(t) = event.target.filter(|t| cx.has_node(*t)) else {
                    return false;
                };
                if cx.node(t).ty != NodeType::HorizontalRule {
                    return false;
                }
                let was_selected = cx.is_selected(t, None);
                let mut ns = match (event.shift_key, cx.get_selection()) {
                    (true, Some(Selection::Node(n))) => n.clone(),
                    _ => NodeSelection::new(),
                };
                if was_selected {
                    ns.delete(t);
                } else {
                    ns.add(t);
                }
                cx.set_selection(Some(Selection::Node(ns)));
                true
            },
            COMMAND_PRIORITY_LOW,
        ),
    ])
}

impl Cx {
    /// $indentOverTab(selection): whether Tab indents (blocks that can
    /// indent are selected, or the caret is at a block's start) rather than
    /// inserting a tab.
    pub fn indent_over_tab(&mut self) -> bool {
        let Some(sel) = self.range_selection().cloned() else {
            return false;
        };
        let nodes = self.selection_nodes_of(&Selection::Range(sel.clone()));
        if nodes
            .iter()
            .any(|&n| self.node(n).is_element() && !self.is_inline(n) && self.can_indent(n))
        {
            return true;
        }
        let first = if self.point_is_before(&sel.focus, &sel.anchor) {
            sel.focus
        } else {
            sel.anchor
        };
        let block = self.get_nearest_block_element_ancestor_or_throw(first.key);
        if self.can_indent(block) {
            // A selection at the block's start, normalized (without changing
            // the active one).
            let saved = self.state.selection.clone();
            self.state.selection = Some(Selection::Range(super::selection::RangeSelection::new(
                super::selection::Point::element(block, 0),
                super::selection::Point::element(block, 0),
            )));
            self.normalize_selection_experimental();
            let at_start = self.range_selection().map(|r| r.anchor);
            self.state.selection = saved;
            if at_start == Some(first) {
                return true;
            }
        }
        false
    }
}

/// registerTabIndentation(editor, maxIndent): Tab indents or outdents the
/// selected blocks, or inserts a tab (TabIndentationPlugin).
pub fn register_tab_indentation(editor: &Editor, max_indent: Option<u32>) -> Unregister {
    merge_register(vec![
        editor.register_command(
            &KEY_TAB_COMMAND,
            |cx, event| {
                if cx.range_selection().is_none() {
                    return false;
                }
                event.prevent_default();
                if cx.indent_over_tab() {
                    if event.shift_key {
                        cx.dispatch_command(&OUTDENT_CONTENT_COMMAND, &())
                    } else {
                        cx.dispatch_command(&INDENT_CONTENT_COMMAND, &())
                    }
                } else {
                    cx.dispatch_command(&INSERT_TAB_COMMAND, &())
                }
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &INDENT_CONTENT_COMMAND,
            move |cx, _| {
                if cx.range_selection().is_none() {
                    return false;
                }
                cx.handle_indent_and_outdent(&move |cx, block| {
                    if cx.can_indent(block) {
                        let n = cx.get_indent(block) + 1;
                        if max_indent.is_none_or(|m| m == 0 || n < m) {
                            cx.set_indent(block, n);
                        }
                    }
                })
            },
            COMMAND_PRIORITY_CRITICAL,
        ),
    ])
}

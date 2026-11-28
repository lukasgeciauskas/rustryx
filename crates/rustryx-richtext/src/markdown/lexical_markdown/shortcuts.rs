//! registerMarkdownShortcuts: the transforms applied while typing. After an
//! update that typed one character, the block (element and multiline
//! element), text match and text format transformers check the text before
//! the caret; Enter at the end of a line runs the transformers that trigger
//! on Enter.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms):
//! lexical-markdown/src/MarkdownShortcuts.ts.

use std::collections::HashSet;
use std::rc::Rc;

use super::import::can_contain_transformable_markdown;
use super::types::{
    ElementTransformer, MultilineElementTransformer, MultilineReplace, TextFormatTransformer,
    TextMatchTransformer, Transformer, transformers_by_type,
};
use super::utils::is_punctuation_or_space;
use crate::lexical::{
    COLLABORATION_TAG, COMMAND_PRIORITY_LOW, COMPOSITION_END_TAG, Cx, Editor, HISTORIC_TAG,
    HISTORY_PUSH_TAG, KEY_ENTER_COMMAND, KeyEvent, NodeKey, Point, PointRef, PointType, Selection,
    Unregister, merge_register,
};
use crate::markdown::js::{char_at, char_before};
use crate::markdown::util::NodeKinds;

fn starts_block(cx: &Cx, parent: NodeKey, anchor: NodeKey) -> bool {
    let grand = cx.get_parent(parent);
    cx.is_root_or_shadow_root(grand) && cx.get_first_child(parent) == Some(anchor)
}

fn split_for_shortcut(
    cx: &mut Cx,
    anchor: NodeKey,
    offset: usize,
) -> (Option<NodeKey>, Vec<NodeKey>) {
    let next = cx.get_next_siblings(anchor);
    let parts = cx.split_text(anchor, &[offset]);
    let leading = parts.first().copied();
    let mut siblings = Vec::new();
    if let Some(&remainder) = parts.get(1) {
        siblings.push(remainder);
    }
    siblings.extend(next);
    (leading, siblings)
}

fn run_element_transformers(
    cx: &mut Cx,
    parent: NodeKey,
    anchor: NodeKey,
    offset: usize,
    transformers: &[Rc<ElementTransformer>],
    trigger_on_enter: bool,
) -> bool {
    if !starts_block(cx, parent, anchor) {
        return false;
    }
    let text = cx.get_text_content(anchor);
    if !trigger_on_enter && char_before(&text, offset) != Some(' ') {
        return false;
    }
    for transformer in transformers {
        let Some(m) = transformer.reg_exp.exec(&text) else {
            continue;
        };
        let expected = if trigger_on_enter || m.full().ends_with(' ') {
            offset
        } else {
            offset.saturating_sub(1)
        };
        if m.full().len() != expected {
            continue;
        }
        let (leading, siblings) = split_for_shortcut(cx, anchor, offset);
        if (transformer.replace)(cx, parent, &siblings, &m, false) {
            if let Some(leading) = leading {
                cx.remove(leading);
            }
            return true;
        }
    }
    false
}

fn run_multiline_element_transformers(
    cx: &mut Cx,
    parent: NodeKey,
    anchor: NodeKey,
    offset: usize,
    transformers: &[Rc<MultilineElementTransformer>],
    trigger_on_enter: bool,
) -> bool {
    if !starts_block(cx, parent, anchor) {
        return false;
    }
    let text = cx.get_text_content(anchor);
    if !trigger_on_enter && char_before(&text, offset) != Some(' ') {
        return false;
    }
    for transformer in transformers {
        if transformer
            .reg_exp_end
            .as_ref()
            .is_some_and(|e| !e.optional)
        {
            continue;
        }
        let Some(m) = transformer.reg_exp_start.exec(&text) else {
            continue;
        };
        let expected = if trigger_on_enter || m.full().ends_with(' ') {
            offset
        } else {
            offset.saturating_sub(1)
        };
        if m.full().len() != expected {
            continue;
        }
        let (leading, siblings) = split_for_shortcut(cx, anchor, offset);
        let handled = (transformer.replace)(
            cx,
            MultilineReplace {
                root_node: parent,
                children: Some(&siblings),
                start_match: &m,
                end_match: None,
                lines_in_between: None,
                is_import: false,
            },
        );
        if handled {
            if let Some(leading) = leading {
                cx.remove(leading);
            }
            return true;
        }
    }
    false
}

fn run_text_match_transformers(
    cx: &mut Cx,
    anchor: NodeKey,
    offset: usize,
    by_trigger: &[(String, Vec<Rc<TextMatchTransformer>>)],
) -> bool {
    let mut text = cx.get_text_content(anchor);
    let Some(last) = char_before(&text, offset) else {
        return false;
    };
    let Some((_, transformers)) = by_trigger
        .iter()
        .find(|(t, _)| t.chars().eq(std::iter::once(last)))
    else {
        return false;
    };
    if offset < text.len() {
        text.truncate(offset);
    }
    for transformer in transformers {
        let Some(replace) = &transformer.replace else {
            continue;
        };
        let Some(m) = transformer.reg_exp.exec(&text) else {
            continue;
        };
        let start = m.index;
        let end = start + m.full().len();
        let parts = if start == 0 {
            cx.split_text(anchor, &[end])
        } else {
            cx.split_text(anchor, &[start, end])
        };
        let Some(&node) = parts.get(if start == 0 { 0 } else { 1 }) else {
            return true;
        };
        cx.select_next(node, Some(0), Some(0));
        replace(cx, node, &m);
        return true;
    }
    false
}

fn is_inside_unclosed_code_span(text: &str, offset: usize) -> bool {
    text.as_bytes()[..offset.min(text.len())]
        .iter()
        .filter(|&&b| b == b'\x60')
        .count()
        % 2
        != 0
}

fn open_tag_start_index(text: &str, max_index: usize, tag: &str) -> Option<usize> {
    let b = text.as_bytes();
    let t = tag.as_bytes();
    let len = t.len();
    let mut i = max_index;
    while i >= len {
        let start = i - len;
        if b.get(start..start + len) == Some(t) && b.get(start + len) != Some(&b' ') {
            return Some(start);
        }
        i -= 1;
    }
    None
}

fn run_text_format_transformers(
    cx: &mut Cx,
    anchor: NodeKey,
    offset: usize,
    by_trigger: &[(String, Vec<Rc<TextFormatTransformer>>)],
) -> bool {
    let text = cx.get_text_content(anchor);
    let b = text.as_bytes();
    let Some(close_end) = offset.checked_sub(1) else {
        return false;
    };
    let Some(&close_byte) = b.get(close_end) else {
        return false;
    };
    if !close_byte.is_ascii() {
        return false;
    }
    let close_char = close_byte as char;
    let Some((_, matchers)) = by_trigger
        .iter()
        .find(|(t, _)| t.chars().eq(std::iter::once(close_char)))
    else {
        return false;
    };
    for matcher in matchers {
        let tag = matcher.tag.as_str();
        let tag_len = tag.len();
        let Some(close_start) = (close_end + 1).checked_sub(tag_len) else {
            continue;
        };
        if tag_len > 1 && b.get(close_start..close_start + tag_len) != Some(tag.as_bytes()) {
            continue;
        }
        if close_start > 0 && b[close_start - 1] == b' ' {
            continue;
        }
        let after = char_at(&text, close_end + 1);
        if matcher.intraword == Some(false)
            && let Some(after) = after
            && !is_punctuation_or_space(after)
        {
            continue;
        }
        let close_node = anchor;
        let mut open_node = close_node;
        let mut open_start = open_tag_start_index(&text, close_start, tag);
        let mut sibling = Some(open_node);
        while open_start.is_none() {
            sibling = sibling.and_then(|s| cx.get_previous_sibling(s));
            let Some(s) = sibling else {
                break;
            };
            if cx.is_line_break_node(Some(s)) {
                break;
            }
            if cx.is_text_node(Some(s)) {
                if cx.text_has_format(s, crate::lexical::TextFormatType::Code) {
                    continue;
                }
                let sibling_text = cx.get_text_content(s);
                open_node = s;
                open_start = open_tag_start_index(&sibling_text, sibling_text.len(), tag);
            }
        }
        let Some(open_start) = open_start else {
            continue;
        };
        if open_node == close_node && open_start + tag_len == close_start {
            continue;
        }
        let prev_open_text = cx.get_text_content(open_node);
        if open_start > 0 && prev_open_text.as_bytes()[open_start - 1] == close_byte {
            continue;
        }
        let before = char_before(&prev_open_text, open_start);
        if matcher.intraword == Some(false)
            && let Some(before) = before
            && !is_punctuation_or_space(before)
        {
            continue;
        }
        if !matcher
            .format
            .contains(&crate::lexical::TextFormatType::Code)
            && is_inside_unclosed_code_span(&prev_open_text, open_start)
        {
            continue;
        }
        let prev_close_text = cx.get_text_content(close_node);
        let close_text = format!(
            "{}{}",
            &prev_close_text[..close_start],
            &prev_close_text[close_end + 1..]
        );
        cx.set_text_content(close_node, &close_text);
        let open_text = if open_node == close_node {
            close_text.clone()
        } else {
            prev_open_text.clone()
        };
        let next_open = format!(
            "{}{}",
            &open_text[..open_start],
            &open_text[open_start + tag_len..]
        );
        cx.set_text_content(open_node, &next_open);
        let previous_format = cx.range_selection().map(|s| s.format);
        let mut next = cx.create_range_selection();
        let new_offset = close_end + 1 - tag_len * if open_node == close_node { 2 } else { 1 };
        next.anchor = Point::new(open_node, open_start, PointType::Text);
        next.focus = Point::new(close_node, new_offset, PointType::Text);
        cx.set_selection(Some(Selection::Range(next)));
        for &format in &matcher.format {
            cx.selection_format_text(format, Some(format.bit()));
        }
        if let Some(focus) = cx.selection_point(PointRef::Focus) {
            cx.set_selection_point(PointRef::Anchor, focus.key, focus.offset, focus.ty);
        }
        if let Some(selection) = cx.range_selection_mut() {
            for &format in &matcher.format {
                if selection.has_format(format) {
                    selection.toggle_format(format);
                }
            }
            if let Some(format) = previous_format {
                selection.format = format;
            }
        }
        return true;
    }
    false
}

fn offset_in_parent(cx: &Cx, point: &Point) -> usize {
    let node = point.key;
    let mut offset = 0;
    if cx.is_text_node(Some(node)) {
        offset = point.offset;
    } else if cx.is_element_node(Some(node)) {
        for child in cx.get_children(node).into_iter().take(point.offset) {
            offset += cx.get_text_content_size(child);
        }
    }
    let mut sibling = cx.get_previous_sibling(node);
    while let Some(s) = sibling {
        offset += cx.get_text_content_size(s);
        sibling = cx.get_previous_sibling(s);
    }
    offset
}

type ByTrigger<T> = Vec<(String, Vec<Rc<T>>)>;

fn index_by<T>(list: &[Rc<T>], key: impl Fn(&T) -> Option<String>) -> ByTrigger<T> {
    let mut out: ByTrigger<T> = Vec::new();
    for item in list {
        let Some(k) = key(item).filter(|k| !k.is_empty()) else {
            continue;
        };
        match out.iter_mut().find(|(e, _)| *e == k) {
            Some(entry) => entry.1.push(item.clone()),
            None => out.push((k, vec![item.clone()])),
        }
    }
    out
}

struct Shortcuts {
    element: Vec<Rc<ElementTransformer>>,
    element_for_enter: Vec<Rc<ElementTransformer>>,
    multiline: Vec<Rc<MultilineElementTransformer>>,
    text_format_by_trigger: ByTrigger<TextFormatTransformer>,
    text_match_by_trigger: ByTrigger<TextMatchTransformer>,
    composition_end_trigger_chars: HashSet<String>,
}

impl Shortcuts {
    fn transform(&self, cx: &mut Cx, parent: NodeKey, anchor: NodeKey, offset: usize) -> bool {
        run_element_transformers(cx, parent, anchor, offset, &self.element, false)
            || run_multiline_element_transformers(
                cx,
                parent,
                anchor,
                offset,
                &self.multiline,
                false,
            )
            || run_text_match_transformers(cx, anchor, offset, &self.text_match_by_trigger)
            || run_text_format_transformers(cx, anchor, offset, &self.text_format_by_trigger)
    }
}

/// registerMarkdownShortcuts(editor, transformers): runs the transformers
/// on typed text and on Enter. Panics, as Lexical's invariant throws, when a
/// transformer's node dependency is not registered on the editor.
pub fn register_markdown_shortcuts(editor: &Editor, transformers: &[Transformer]) -> Unregister {
    let by = transformers_by_type(transformers);
    let mut composition_end_trigger_chars: HashSet<String> = HashSet::from([" ".to_string()]);
    for t in &by.text_format {
        if let Some(c) = t.tag.chars().last() {
            composition_end_trigger_chars.insert(c.to_string());
        }
    }
    for t in &by.text_match {
        if let Some(trigger) = &t.trigger {
            composition_end_trigger_chars.insert(trigger.clone());
        }
    }
    for transformer in transformers {
        if matches!(transformer, Transformer::TextFormat(_)) {
            continue;
        }
        for node in transformer.dependencies().unwrap_or(&[]) {
            if !editor.has_node(node) {
                panic!(
                    "MarkdownShortcuts: missing dependency {node} for transformer. Ensure node dependency is included in editor initial config."
                );
            }
        }
    }
    let shortcuts = Rc::new(Shortcuts {
        element_for_enter: by
            .element
            .iter()
            .filter(|t| t.trigger_on_enter)
            .cloned()
            .collect(),
        element: by.element.clone(),
        multiline: by.multiline_element.clone(),
        text_format_by_trigger: index_by(&by.text_format, |t| {
            t.tag.chars().last().map(|c| c.to_string())
        }),
        text_match_by_trigger: index_by(&by.text_match, |t| t.trigger.clone()),
        composition_end_trigger_chars,
    });
    let listener_shortcuts = shortcuts.clone();
    let listener_editor = editor.clone();
    let update_listener = editor.register_update_listener(move |payload| {
        let editor = &listener_editor;
        if payload.has_tag(COLLABORATION_TAG) || payload.has_tag(HISTORIC_TAG) {
            return;
        }
        if editor.is_composing() {
            return;
        }
        let is_composition_end = payload.has_tag(COMPOSITION_END_TAG);
        let selection =
            editor.read_state(&payload.editor_state, |cx| cx.range_selection().cloned());
        let prev = editor.read_state(&payload.prev_editor_state, |cx| {
            cx.range_selection().cloned()
        });
        let (Some(selection), Some(prev)) = (selection, prev) else {
            return;
        };
        if !selection.is_collapsed() || (selection.is(&prev) && !is_composition_end) {
            return;
        }
        let anchor_key = selection.anchor.key;
        let anchor_offset = selection.anchor.offset;
        let is_text = editor.read_state(&payload.editor_state, |cx| {
            cx.is_text_node(Some(anchor_key))
        });
        if !is_text || !payload.dirty_leaves.contains(anchor_key) {
            return;
        }
        if !is_composition_end && anchor_offset != 1 {
            let now = editor.read_state(&payload.editor_state, |cx| {
                offset_in_parent(cx, &selection.anchor)
            });
            let before = editor.read_state(&payload.prev_editor_state, |cx| {
                offset_in_parent(cx, &prev.anchor)
            });
            if now > before + 1 {
                return;
            }
        }
        if is_composition_end {
            let close = editor.read_state(&payload.editor_state, |cx| {
                char_before(&cx.get_text_content(anchor_key), anchor_offset).map(|c| c.to_string())
            });
            if !close.is_some_and(|c| {
                listener_shortcuts
                    .composition_end_trigger_chars
                    .contains(&c)
            }) {
                return;
            }
        }
        let shortcuts = listener_shortcuts.clone();
        editor.update(move |cx| {
            if !can_contain_transformable_markdown(cx, Some(anchor_key)) {
                return;
            }
            let Some(parent) = cx.get_parent(anchor_key) else {
                return;
            };
            if cx.is_code(Some(parent)) {
                return;
            }
            if shortcuts.transform(cx, parent, anchor_key, anchor_offset) {
                cx.add_update_tag(HISTORY_PUSH_TAG);
            }
        });
    });
    let enter_shortcuts = shortcuts;
    let enter = editor.register_command(
        &KEY_ENTER_COMMAND,
        move |cx: &mut Cx, event: &Option<KeyEvent>| {
            if event.as_ref().is_some_and(|e| e.shift_key) {
                return false;
            }
            let Some(selection) = cx.range_selection().cloned() else {
                return false;
            };
            if !selection.is_collapsed() {
                return false;
            }
            let offset = selection.anchor.offset;
            let anchor = cx.point_node(&selection.anchor);
            if !cx.is_text_node(Some(anchor))
                || !can_contain_transformable_markdown(cx, Some(anchor))
            {
                return false;
            }
            let Some(parent) = cx.get_parent(anchor) else {
                return false;
            };
            if cx.is_code(Some(parent)) {
                return false;
            }
            if offset != cx.get_text_content(anchor).len() {
                return false;
            }
            if run_multiline_element_transformers(
                cx,
                parent,
                anchor,
                offset,
                &enter_shortcuts.multiline,
                true,
            ) || run_element_transformers(
                cx,
                parent,
                anchor,
                offset,
                &enter_shortcuts.element_for_enter,
                true,
            ) {
                if let Some(e) = event {
                    e.prevent_default();
                }
                return true;
            }
            false
        },
        COMMAND_PRIORITY_LOW,
    );
    merge_register(vec![update_listener, enter])
}

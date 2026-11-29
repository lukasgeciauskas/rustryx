//! ListItemShortcutsPlugin (upstream internal/ListItemShortcutsPlugin.tsx): a
//! Markdown block marker typed at the start of a list item's text re-marks the
//! item, keeping its text: "- ", "1. " or "[ ] " switches its list between
//! bullets, numbers and tasks, and "# " or "> " takes a top-level item out of
//! its list as a heading or a quote. A marker counts only when the editor's
//! transformers make that block from it; each re-mark is one undo step.

use crate::lexical::{
    COLLABORATION_TAG, Cx, Editor, HISTORIC_TAG, HISTORY_PUSH_TAG, HeadingTag, ListType, NodeKey,
    NodeType, PointType, TextFormatType, Unregister,
};
use crate::markdown::lexical_markdown::{Transformer, check_list};
use crate::markdown::task_list::{TaskState, get_task_state, set_task_state};

/// What a marker typed at the start of an item makes of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListItemMarker {
    /// `# ` and friends: out of the list as a heading.
    Heading(HeadingTag),
    /// `> `: out of the list as a quote.
    Quote,
    /// `- `, `* ` or `+ `: a bulleted list.
    Bullet,
    /// `1. `: a numbered list, starting at the number typed.
    Number(u32),
    /// `[ ] ` or `[x] `: a task, checked or not.
    Task(bool),
}

impl ListItemMarker {
    fn is_block(self) -> bool {
        matches!(self, ListItemMarker::Heading(_) | ListItemMarker::Quote)
    }
}

/// markerOf: the marker prefix is (ending in the space just typed), and the
/// line that makes the same block at the start of a paragraph.
pub fn marker_of(prefix: &str) -> Option<(ListItemMarker, String)> {
    let body = prefix.strip_suffix(' ')?;
    if !body.is_empty() && body.len() <= 6 && body.chars().all(|c| c == '#') {
        let tag = match body.len() {
            1 => HeadingTag::H1,
            2 => HeadingTag::H2,
            3 => HeadingTag::H3,
            4 => HeadingTag::H4,
            5 => HeadingTag::H5,
            _ => HeadingTag::H6,
        };
        return Some((ListItemMarker::Heading(tag), prefix.to_string()));
    }
    if body == ">" {
        return Some((ListItemMarker::Quote, prefix.to_string()));
    }
    if matches!(body, "-" | "*" | "+") {
        return Some((ListItemMarker::Bullet, prefix.to_string()));
    }
    if let Some(digits) = body.strip_suffix('.')
        && (1..=9).contains(&digits.len())
        && digits.chars().all(|c| c.is_ascii_digit())
    {
        return Some((
            ListItemMarker::Number(digits.parse().unwrap_or(1)),
            prefix.to_string(),
        ));
    }
    let (bullet, rest) = match body.as_bytes() {
        [b @ (b'-' | b'*' | b'+'), b' ', ..] => (Some(*b as char), &body[2..]),
        _ => (None, body),
    };
    let mut chars = rest.chars();
    if let (Some('['), Some(mark @ (' ' | 'x' | 'X')), Some(']'), None) =
        (chars.next(), chars.next(), chars.next(), chars.next())
    {
        let line = match bullet {
            Some(_) => prefix.to_string(),
            None => format!("- {prefix}"),
        };
        return Some((ListItemMarker::Task(mark != ' '), line));
    }
    None
}

/// transformerFor: the first element transformer that makes a block from all
/// of line.
pub fn transformer_for(line: &str, transformers: &[Transformer]) -> Option<Transformer> {
    transformers
        .iter()
        .find(|t| match t {
            Transformer::Element(e) => e.reg_exp.exec(line).is_some_and(|m| m.full() == line),
            _ => false,
        })
        .cloned()
}

fn holds_nested_list(cx: &Cx, key: Option<NodeKey>) -> bool {
    let Some(key) = key else {
        return false;
    };
    cx.node(key).node_type() == NodeType::ListItem
        && cx.get_children_size(key) == 1
        && cx
            .get_first_child(key)
            .is_some_and(|c| cx.node(c).node_type() == NodeType::List)
}

fn items_of(cx: &Cx, list: NodeKey) -> Vec<NodeKey> {
    cx.get_children(list)
        .into_iter()
        .filter(|c| {
            cx.node(*c).node_type() == NodeType::ListItem && !holds_nested_list(cx, Some(*c))
        })
        .collect()
}

/// $switchList.
fn switch_list(
    cx: &mut Cx,
    list: NodeKey,
    item: NodeKey,
    marker: ListItemMarker,
    is_check_list: bool,
) {
    let items = items_of(cx, list);
    if let ListItemMarker::Task(checked) = marker {
        if is_check_list {
            if cx.list_get_list_type(list) != ListType::Check {
                let states: Vec<_> = items.iter().map(|i| get_task_state(cx, *i)).collect();
                for each in &items {
                    set_task_state(cx, *each, None);
                }
                cx.list_set_list_type(list, ListType::Check);
                for (each, state) in items.iter().zip(states) {
                    cx.list_item_set_checked(*each, Some(state == Some(TaskState::Checked)));
                }
            }
            cx.list_item_set_checked(item, Some(checked));
            return;
        }
        let check_states: Option<Vec<bool>> = (cx.list_get_list_type(list) == ListType::Check)
            .then(|| {
                items
                    .iter()
                    .map(|i| cx.list_item_get_checked(*i) == Some(true))
                    .collect()
            });
        if cx.list_get_list_type(list) != ListType::Bullet {
            cx.list_set_list_type(list, ListType::Bullet);
        }
        for (index, each) in items.iter().enumerate() {
            if let Some(states) = &check_states {
                cx.list_item_set_checked(*each, None);
                set_task_state(
                    cx,
                    *each,
                    Some(if states[index] {
                        TaskState::Checked
                    } else {
                        TaskState::Unchecked
                    }),
                );
            } else if get_task_state(cx, *each).is_none() {
                set_task_state(cx, *each, Some(TaskState::Unchecked));
            }
        }
        set_task_state(
            cx,
            item,
            Some(if checked {
                TaskState::Checked
            } else {
                TaskState::Unchecked
            }),
        );
        return;
    }
    for each in &items {
        if get_task_state(cx, *each).is_some() {
            set_task_state(cx, *each, None);
        }
        if cx.list_item_get_checked(*each).is_some() {
            cx.list_item_set_checked(*each, None);
        }
    }
    let was_numbered = cx.list_get_list_type(list) == ListType::Number;
    match marker {
        ListItemMarker::Number(start) => {
            cx.list_set_list_type(list, ListType::Number);
            if items.first() == Some(&item) {
                cx.list_set_start(list, start as f64);
            } else if !was_numbered {
                cx.list_set_start(list, 1.);
            }
        }
        _ => cx.list_set_list_type(list, ListType::Bullet),
    }
}

/// $takeOutOfList.
fn take_out_of_list(cx: &mut Cx, list: NodeKey, item: NodeKey, block: NodeKey) {
    let mut nested = Vec::new();
    let mut next = cx.get_next_sibling(item);
    while holds_nested_list(cx, next) {
        let n = next.expect("checked");
        nested.push(n);
        next = cx.get_next_sibling(n);
    }
    let after: Vec<NodeKey> = match next {
        Some(n) => std::iter::once(n).chain(cx.get_next_siblings(n)).collect(),
        None => Vec::new(),
    };
    let before = items_of(cx, list)
        .iter()
        .position(|e| *e == item)
        .unwrap_or(0);
    let children = cx.get_children(item);
    cx.append(block, &children);
    cx.insert_after(list, block);
    let mut last = block;
    for holder in nested {
        if let Some(child) = cx.get_first_child(holder)
            && cx.node(child).node_type() == NodeType::List
        {
            cx.insert_after(last, child);
            last = child;
        }
        cx.remove(holder);
    }
    if !after.is_empty() {
        let ty = cx.list_get_list_type(list);
        let start = if ty == ListType::Number {
            cx.list_get_start(list) + before as f64 + 1.
        } else {
            1.
        };
        let rest = cx.create_list_node(ty, start);
        cx.append(rest, &after);
        cx.insert_after(last, rest);
    }
    cx.remove(item);
    if cx.get_children_size(list) == 0 {
        cx.remove(list);
    }
}

/// $remark: re-marks the item whose first text, key, starts with prefix.
pub fn remark(
    cx: &mut Cx,
    key: NodeKey,
    prefix: &str,
    marker: ListItemMarker,
    is_check_list: bool,
) {
    if !cx.has_node(key) || !cx.node(key).is_text() {
        return;
    }
    let Some(item) = cx.get_parent(key) else {
        return;
    };
    let Some(list) = cx.get_parent(item) else {
        return;
    };
    let text = cx.get_text_content(key);
    if !text.starts_with(prefix)
        || cx.node(item).node_type() != NodeType::ListItem
        || cx.get_first_child(item) != Some(key)
        || cx.node(list).node_type() != NodeType::List
        || (marker.is_block() && !cx.is_root_or_shadow_root(cx.get_parent(list)))
    {
        return;
    }
    let rest = &text[prefix.len()..];
    if rest.is_empty() {
        cx.remove(key);
    } else {
        cx.set_text_content(key, rest);
    }
    if marker.is_block() {
        let block = match marker {
            ListItemMarker::Heading(tag) => cx.create_heading_node(tag),
            _ => cx.create_quote_node(),
        };
        take_out_of_list(cx, list, item, block);
        cx.select_start(block);
    } else {
        switch_list(cx, list, item, marker, is_check_list);
        if let Some(previous) = cx.get_previous_sibling(list)
            && cx.node(previous).node_type() == NodeType::List
            && cx.list_get_list_type(previous) == cx.list_get_list_type(list)
        {
            cx.mark_dirty(previous);
        }
        cx.select_start(item);
    }
    cx.add_update_tag(HISTORY_PUSH_TAG);
}

/// registerListItemShortcuts.
pub fn register_list_item_shortcuts(editor: &Editor, transformers: Vec<Transformer>) -> Unregister {
    let ed = editor.clone();
    editor.register_update_listener(move |p| {
        if p.has_tag(COLLABORATION_TAG)
            || p.has_tag(HISTORIC_TAG)
            || p.dirty_leaves.is_empty()
            || ed.is_composing()
            || !ed.is_editable()
        {
            return;
        }
        let previous = ed.read_state(&p.prev_editor_state, |cx| {
            cx.range_selection()
                .filter(|r| r.is_collapsed())
                .map(|r| r.anchor)
        });
        let Some(previous) = previous else {
            return;
        };
        let found = ed.read_state(&p.editor_state, |cx| {
            let r = cx.range_selection().filter(|r| r.is_collapsed())?;
            let (key, offset) = (r.anchor.key, r.anchor.offset);
            if !p.dirty_leaves.contains(key) || previous.key != key || previous.offset + 1 != offset
            {
                return None;
            }
            if r.anchor.ty != PointType::Text || cx.text_has_format(key, TextFormatType::Code) {
                return None;
            }
            let text = cx.get_text_content(key);
            let prefix = text.get(..offset)?.to_string();
            let (marker, line) = marker_of(&prefix)?;
            let transformer = transformer_for(&line, &transformers)?;
            let item = cx.get_parent(key)?;
            let list = cx.get_parent(item)?;
            if cx.node(item).node_type() != NodeType::ListItem
                || cx.get_first_child(item) != Some(key)
                || cx.node(list).node_type() != NodeType::List
            {
                return None;
            }
            if marker.is_block() && !cx.is_root_or_shadow_root(cx.get_parent(list)) {
                return None;
            }
            Some((key, prefix, marker, transformer.ptr_eq(&check_list())))
        });
        if let Some((key, prefix, marker, is_check_list)) = found {
            ed.update(move |cx| remark(cx, key, &prefix, marker, is_check_list));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_markers() {
        assert_eq!(
            marker_of("# ").map(|m| m.0),
            Some(ListItemMarker::Heading(HeadingTag::H1))
        );
        assert_eq!(marker_of("> ").map(|m| m.0), Some(ListItemMarker::Quote));
        assert_eq!(marker_of("* ").map(|m| m.0), Some(ListItemMarker::Bullet));
        assert_eq!(
            marker_of("12. ").map(|m| m.0),
            Some(ListItemMarker::Number(12))
        );
        assert_eq!(
            marker_of("[x] "),
            Some((ListItemMarker::Task(true), "- [x] ".into()))
        );
        assert_eq!(
            marker_of("- [ ] "),
            Some((ListItemMarker::Task(false), "- [ ] ".into()))
        );
        assert_eq!(marker_of("####### "), None);
        assert_eq!(marker_of("1234567890. "), None);
        assert_eq!(marker_of("#"), None);
    }
}

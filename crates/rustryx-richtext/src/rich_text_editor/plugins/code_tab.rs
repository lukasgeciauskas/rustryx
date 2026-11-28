//! CodeTabPlugin (upstream internal/CodeTabPlugin.tsx): Tab and Shift+Tab in a
//! code block indent and outdent every line the selection touches by the
//! block's own indent, the selection kept on the same characters, each press
//! one undo step. It sits at the front of the editor-priority queue, behind
//! TabFocusEscapePlugin's low-priority listener.

use crate::lexical::{
    COMMAND_PRIORITY_BEFORE_EDITOR, Cx, Editor, HISTORY_PUSH_TAG, KEY_TAB_COMMAND, KeyEvent,
    NodeKey, NodeType, Point, PointRef, PointType, Unregister,
};

/// The narrowest space indent a block uses, and the widest.
const MIN_SPACE_INDENT: usize = 2;
const MAX_SPACE_INDENT: usize = 8;

fn leading_spaces(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// codeIndentUnit: a tab when any line starts with one; else the fewest spaces
/// an indented line starts with, between two and eight; else two spaces.
pub fn code_indent_unit(lines: &[&str]) -> String {
    if lines.iter().any(|l| l.starts_with('\t')) {
        return "\t".into();
    }
    let width = lines
        .iter()
        .map(|l| leading_spaces(l))
        .filter(|w| *w > 0)
        .min()
        .unwrap_or(MIN_SPACE_INDENT);
    " ".repeat(width.clamp(MIN_SPACE_INDENT, MAX_SPACE_INDENT))
}

struct CodeLayout {
    children: Vec<NodeKey>,
    starts: Vec<usize>,
    text: String,
}

fn layout_of(cx: &Cx, code: NodeKey) -> CodeLayout {
    let children = cx.get_children(code);
    let mut starts = Vec::with_capacity(children.len());
    let mut text = String::new();
    for &child in &children {
        starts.push(text.len());
        text.push_str(&cx.get_text_content(child));
    }
    CodeLayout {
        children,
        starts,
        text,
    }
}

/// A text node that can take a caret and grow: any but a tab node.
fn is_plain_text(cx: &Cx, key: NodeKey) -> bool {
    cx.node(key).is_text() && cx.node(key).node_type() != NodeType::Tab
}

fn selection_code_block(cx: &Cx) -> Option<NodeKey> {
    let sel = cx.range_selection()?;
    let block_of = |p: &Point| {
        if cx.node(p.key).node_type() == NodeType::Code {
            Some(p.key)
        } else {
            cx.get_parent(p.key)
        }
    };
    let block = block_of(&sel.anchor)?;
    (cx.node(block).node_type() == NodeType::Code && block_of(&sel.focus) == Some(block))
        .then_some(block)
}

fn offset_of(code: NodeKey, layout: &CodeLayout, point: &Point) -> usize {
    if point.key == code {
        return layout
            .starts
            .get(point.offset)
            .copied()
            .unwrap_or(layout.text.len());
    }
    match layout.children.iter().position(|c| *c == point.key) {
        Some(index) => layout.starts[index] + point.offset,
        None => 0,
    }
}

fn place_point(cx: &mut Cx, code: NodeKey, which: PointRef, offset: usize) {
    let children = cx.get_children(code);
    let mut start = 0;
    for (index, &child) in children.iter().enumerate() {
        let size = cx.get_text_content_size(child);
        if is_plain_text(cx, child) && offset >= start && offset <= start + size {
            cx.set_selection_point(which, child, offset - start, PointType::Text);
            return;
        }
        if offset <= start {
            cx.set_selection_point(which, code, index, PointType::Element);
            return;
        }
        start += size;
    }
    let len = children.len();
    cx.set_selection_point(which, code, len, PointType::Element);
}

fn insert_at(cx: &mut Cx, code: NodeKey, offset: usize, text: &str) {
    let layout = layout_of(cx, code);
    for (index, &child) in layout.children.iter().enumerate() {
        let start = layout.starts[index];
        if is_plain_text(cx, child)
            && offset >= start
            && offset <= start + cx.get_text_content_size(child)
        {
            let content = cx.get_text_content(child);
            let at = offset - start;
            let next = format!("{}{}{}", &content[..at], text, &content[at..]);
            cx.set_text_content(child, &next);
            return;
        }
        if offset <= start {
            let node = cx.create_text_node(text);
            cx.insert_before(child, node);
            return;
        }
    }
    let node = cx.create_text_node(text);
    cx.append(code, &[node]);
}

fn remove_at(cx: &mut Cx, code: NodeKey, offset: usize, count: usize) {
    let layout = layout_of(cx, code);
    let mut left = count;
    for (index, &child) in layout.children.iter().enumerate() {
        if left == 0 {
            break;
        }
        let size = cx.get_text_content_size(child);
        if !cx.node(child).is_text() || layout.starts[index] + size <= offset {
            continue;
        }
        let from = offset.saturating_sub(layout.starts[index]);
        let removed = left.min(size - from);
        let content = cx.get_text_content(child);
        let rest = format!("{}{}", &content[..from], &content[from + removed..]);
        if rest.is_empty() {
            cx.remove(child);
        } else {
            cx.set_text_content(child, &rest);
        }
        left -= removed;
    }
}

/// $shiftLines: indents or outdents every line the selection touches.
fn shift_lines(cx: &mut Cx, code: NodeKey, outdent: bool) {
    let Some(sel) = cx.range_selection().cloned() else {
        return;
    };
    let layout = layout_of(cx, code);
    let lines: Vec<String> = layout.text.split('\n').map(str::to_string).collect();
    let mut line_starts = Vec::with_capacity(lines.len());
    let mut at = 0;
    for line in &lines {
        line_starts.push(at);
        at += line.len() + 1;
    }
    let line_at = |offset: usize| {
        let mut line = 0;
        while line + 1 < line_starts.len() && line_starts[line + 1] <= offset {
            line += 1;
        }
        line
    };
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let unit = code_indent_unit(&refs);
    let space_unit = if unit == "\t" {
        MIN_SPACE_INDENT
    } else {
        unit.len()
    };
    let anchor = offset_of(code, &layout, &sel.anchor);
    let focus = offset_of(code, &layout, &sel.focus);
    let (start, end) = (anchor.min(focus), anchor.max(focus));
    let first = line_at(start);
    let mut last = line_at(end);
    if last > first && line_starts[last] == end {
        last -= 1;
    }
    let mut edits: Vec<(usize, isize)> = Vec::new();
    for line in (first..=last).rev() {
        let at = line_starts[line];
        if !outdent {
            insert_at(cx, code, at, &unit);
            edits.push((at, unit.len() as isize));
            continue;
        }
        let removed = if lines[line].starts_with('\t') {
            1
        } else {
            leading_spaces(&lines[line]).min(space_unit)
        };
        if removed > 0 {
            remove_at(cx, code, at, removed);
            edits.push((at, -(removed as isize)));
        }
    }
    let shifted = |offset: usize| {
        edits.iter().fold(offset as isize, |moved, &(at, delta)| {
            let at = at as isize;
            if delta > 0 {
                if offset as isize >= at {
                    moved + delta
                } else {
                    moved
                }
            } else if offset as isize > at {
                moved - (-delta).min(offset as isize - at)
            } else {
                moved
            }
        }) as usize
    };
    place_point(cx, code, PointRef::Anchor, shifted(anchor));
    place_point(cx, code, PointRef::Focus, shifted(focus));
}

/// Registers the code block's Tab rule.
pub fn register_code_tab(editor: &Editor) -> Unregister {
    let ed = editor.clone();
    editor.register_command(
        &KEY_TAB_COMMAND,
        move |cx: &mut Cx, event: &KeyEvent| {
            if !ed.is_editable() || cx.range_selection().is_none() {
                return false;
            }
            let Some(code) = selection_code_block(cx) else {
                return false;
            };
            event.prevent_default();
            cx.add_update_tag(HISTORY_PUSH_TAG);
            shift_lines(cx, code, event.shift_key);
            cx.mark_dirty(code);
            true
        },
        COMMAND_PRIORITY_BEFORE_EDITOR,
    )
}

#[cfg(test)]
mod tests {
    use super::code_indent_unit;

    #[test]
    fn picks_the_blocks_own_indent() {
        assert_eq!(code_indent_unit(&["a", "\tb"]), "\t");
        assert_eq!(code_indent_unit(&["a", "    b", "      c"]), "    ");
        assert_eq!(code_indent_unit(&["a", " b"]), "  ");
        assert_eq!(code_indent_unit(&["a", "b"]), "  ");
        assert_eq!(code_indent_unit(&["a", "            b"]), "        ");
    }
}

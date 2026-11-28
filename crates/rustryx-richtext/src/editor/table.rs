//! The view's half of @lexical/table: the handlers applyTableHandlers adds for
//! the DOM (arrow keys between cells and out of a table, a cell selection from
//! the keyboard, deleting and formatting across a cell selection, Escape out of
//! one). The pointer's cell selection is in [super::state] (a drag across
//! cells). TablePlugin's Tab handler is not registered: upstream passes
//! hasTabHandler={false}, so Tab keeps its editor meaning in a cell.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms):
//! @lexical/table/src/LexicalTableSelectionHelpers.ts ($handleArrowKey,
//! $deleteCellHandler, the FORMAT_TEXT, FORMAT_ELEMENT and KEY_ESCAPE
//! handlers), LexicalTableObserver.ts ($clearText, $formatCells).

use std::rc::Rc;

use super::document::TextPos;
use super::layout::ViewLayout;
use crate::lexical::{
    COMMAND_PRIORITY_HIGH, Cx, DELETE_CHARACTER_COMMAND, DELETE_LINE_COMMAND, DELETE_WORD_COMMAND,
    Editor, ElementFormat, FORMAT_ELEMENT_COMMAND, FORMAT_TEXT_COMMAND, INSERT_PARAGRAPH_COMMAND,
    KEY_ARROW_DOWN_COMMAND, KEY_ARROW_LEFT_COMMAND, KEY_ARROW_RIGHT_COMMAND, KEY_ARROW_UP_COMMAND,
    KEY_BACKSPACE_COMMAND, KEY_DELETE_COMMAND, KEY_ESCAPE_COMMAND, KeyEvent, NodeKey, NodeType,
    Point, PointRef, PointType, RangeSelection, Selection, TableSelection, TextFormatType,
    Unregister, merge_register, toggle_text_format_type,
};

/// Which way an arrow key moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dir {
    Up,
    Down,
    Backward,
    Forward,
}

fn cell_of(cx: &Cx, key: NodeKey) -> Option<NodeKey> {
    cx.find_matching_parent(key, |cx, k| cx.node(k).node_type() == NodeType::TableCell)
}

/// The cells of a table selection, in order.
fn selected_cells(cx: &Cx, ts: &TableSelection) -> Vec<NodeKey> {
    cx.table_selection_get_nodes(ts)
        .into_iter()
        .filter(|k| cx.node(*k).node_type() == NodeType::TableCell)
        .collect()
}

fn table_selection(cx: &Cx) -> Option<TableSelection> {
    match cx.get_selection() {
        Some(Selection::Table(ts)) => Some(ts.clone()),
        _ => None,
    }
}

fn select_cells(cx: &mut Cx, table: NodeKey, anchor: NodeKey, focus: NodeKey) {
    let mut ts = TableSelection::new();
    ts.set(table, anchor, focus);
    cx.set_selection(Some(Selection::Table(ts)));
}

/// TableObserver.$clearText: every selected cell keeps one empty paragraph (a
/// copy of its own, so its format stays); the whole table selected removes
/// the table.
fn clear_cells(cx: &mut Cx, ts: &TableSelection) {
    let Some((anchor, _)) = Selection::Table(ts.clone()).start_end_points() else {
        return;
    };
    let Some(table) = cx.find_table_node(anchor.key) else {
        return;
    };
    let cells = selected_cells(cx, ts);
    let first_row = cx.get_first_child(table);
    let last_row = cx.get_last_child(table);
    let whole = !cells.is_empty()
        && first_row.and_then(|r| cx.get_first_child(r)) == cells.first().copied()
        && last_row.and_then(|r| cx.get_last_child(r)) == cells.last().copied();
    if whole {
        cx.select_previous(table, None, None);
        let parent = cx.get_parent(table);
        cx.remove(table);
        if parent.is_some_and(|p| p.is_root() && cx.is_empty(p)) {
            cx.dispatch_command(&INSERT_PARAGRAPH_COMMAND, &());
        }
        return;
    }
    for cell in cells {
        let first = cx.get_first_child(cell);
        let paragraph = match first {
            Some(f) if cx.node(f).node_type() == NodeType::Paragraph => cx.copy_node(f),
            _ => cx.create_paragraph_node(),
        };
        let text = cx.create_text_node("");
        cx.append(paragraph, &[text]);
        cx.append(cell, &[paragraph]);
        for child in cx.get_children(cell) {
            if child != paragraph {
                cx.remove(child);
            }
        }
    }
}

/// TableObserver.$formatCells: each cell's text toggled together, aligned with
/// the first cell's paragraph.
fn format_cells(cx: &mut Cx, ts: &TableSelection, ty: TextFormatType) {
    let cells = selected_cells(cx, ts);
    let Some(&first) = cells.first() else {
        return;
    };
    let align = cx
        .get_first_child(first)
        .filter(|p| cx.node(*p).node_type() == NodeType::Paragraph)
        .and_then(|p| cx.node(p).element().map(|e| e.text_format))
        .map(|f| toggle_text_format_type(f, ty, None));
    let saved = cx.get_selection().cloned();
    for cell in cells {
        let size = cx.get_children_size(cell);
        cx.set_selection(Some(Selection::Range(RangeSelection::new(
            Point::element(cell, 0),
            Point::element(cell, size),
        ))));
        cx.selection_format_text(ty, align);
    }
    cx.set_selection(saved);
}

/// FORMAT_ELEMENT_COMMAND on a cell selection: the cells and their blocks, or
/// the table when every cell is selected.
fn format_cell_elements(cx: &mut Cx, ts: &TableSelection, format: ElementFormat) -> bool {
    let cells = selected_cells(cx, ts);
    let Some(table) = cells.first().and_then(|c| cx.find_table_node(*c)) else {
        return false;
    };
    let total: usize = cx
        .get_children(table)
        .iter()
        .map(|r| cx.get_children_size(*r))
        .sum();
    if cells.len() == total {
        cx.element_set_format(table, format);
        return true;
    }
    for cell in cells {
        cx.element_set_format(cell, format);
        for child in cx.get_children(cell) {
            if cx.node(child).is_element() && !cx.is_inline(child) {
                cx.element_set_format(child, format);
            }
        }
    }
    true
}

/// The cell next to cell in direction, by the table map (a spanning cell's
/// first slot).
fn adjacent_cell(cx: &Cx, cell: NodeKey, dir: Dir) -> Option<NodeKey> {
    let table = cx.find_table_node(cell)?;
    let (map, _, _) = cx.compute_table_map_skip_cell_check(table, None, None);
    let rect = cx.get_table_cell_node_rect(cell)?;
    let (row, column) = (rect.row_index, rect.column_index);
    let at = |r: isize, c: isize| -> Option<NodeKey> {
        if r < 0 || c < 0 {
            return None;
        }
        map.get(r as usize)?.get(c as usize)?.map(|v| v.cell)
    };
    match dir {
        Dir::Up => at(row as isize - 1, column as isize),
        Dir::Down => at(row as isize + rect.row_span as isize, column as isize),
        Dir::Backward => at(row as isize, column as isize - 1).or_else(|| {
            let prev = row.checked_sub(1)?;
            map.get(prev)?.last()?.map(|v| v.cell)
        }),
        Dir::Forward => at(row as isize, column as isize + rect.col_span as isize).or_else(|| {
            map.get(row + rect.row_span as usize)?
                .first()?
                .map(|v| v.cell)
        }),
    }
}

/// Moves into the cell next to cell, or out of the table past its edge.
fn select_beyond(cx: &mut Cx, cell: NodeKey, dir: Dir) {
    match adjacent_cell(cx, cell, dir) {
        Some(next) => match dir {
            Dir::Up | Dir::Backward => cx.select_end(next),
            Dir::Down | Dir::Forward => cx.select_start(next),
        },
        None => {
            let Some(table) = cx.find_table_node(cell) else {
                return;
            };
            match dir {
                Dir::Up | Dir::Backward => match cx.get_previous_sibling(table) {
                    Some(prev) if cx.node(prev).is_element() => cx.select_end(prev),
                    _ => cx.select_previous(table, None, None),
                },
                Dir::Down | Dir::Forward => match cx.get_next_sibling(table) {
                    Some(next) if cx.node(next).is_element() => cx.select_start(next),
                    _ => cx.select_next(table, None, None),
                },
            }
        }
    }
}

/// Whether a collapsed caret at point is on the cell's first line (Up) or its
/// last (Down), from the layout of the last frame; without one, whether it is
/// in the cell's first or last block.
fn at_vertical_edge(cx: &Cx, layout: &ViewLayout, point: &Point, cell: NodeKey, dir: Dir) -> bool {
    let map = layout.map.borrow().clone();
    let Some(range) = map.cells.get(&cell).cloned() else {
        return true;
    };
    let Some(pos) = map.pos_of_point(point) else {
        return true;
    };
    let edge_entry = match dir {
        Dir::Up => range.start,
        _ => range.end.saturating_sub(1),
    };
    if pos.entry != edge_entry {
        return false;
    }
    let Some(geo) = layout.registry.get(map.entries[pos.entry].id) else {
        return true;
    };
    let line = geo
        .layout
        .line_for_offset(pos.offset, layout.affinity.get());
    let _ = cx;
    match dir {
        Dir::Up => line == 0,
        _ => line + 1 >= geo.layout.line_count(),
    }
}

fn at_horizontal_edge(
    cx: &Cx,
    layout: &ViewLayout,
    point: &Point,
    cell: NodeKey,
    backward: bool,
) -> bool {
    let map = layout.map.borrow().clone();
    let (Some(range), Some(pos)) = (map.cells.get(&cell).cloned(), map.pos_of_point(point)) else {
        let edge = if backward {
            cx.get_first_descendant(cell)
        } else {
            cx.get_last_descendant(cell)
        };
        return edge.is_none();
    };
    if backward {
        pos == TextPos {
            entry: range.start,
            offset: 0,
        }
    } else {
        let last = range.end.saturating_sub(1);
        pos.entry == last && pos.offset >= map.entries[last].len()
    }
}

fn handle_arrow(cx: &mut Cx, layout: &ViewLayout, event: &KeyEvent, dir: Dir) -> bool {
    match cx.get_selection().cloned() {
        Some(Selection::Table(ts)) => {
            let Some((anchor, focus)) = Selection::Table(ts.clone()).start_end_points() else {
                return false;
            };
            let (Some(a), Some(f)) = (
                cell_of(cx, anchor.key).or(Some(anchor.key)),
                cell_of(cx, focus.key).or(Some(focus.key)),
            ) else {
                return false;
            };
            event.prevent_default();
            event.stop_propagation();
            if event.shift_key {
                // $adjustFocusInDirection: the focus cell steps one cell.
                if let Some(next) = adjacent_cell(cx, f, dir)
                    && let Some(table) = cx.find_table_node(a)
                {
                    select_cells(cx, table, a, next);
                }
            } else {
                cx.select_end(f);
            }
            true
        }
        Some(Selection::Range(r)) => {
            let Some(cell) =
                cell_of(cx, r.focus.key).filter(|_| r.is_collapsed() || event.shift_key)
            else {
                // The backward arrow at the start of the block after a table
                // goes into its last cell.
                if dir == Dir::Backward
                    && r.is_collapsed()
                    && r.focus.offset == 0
                    && let Some(block) = cx.find_matching_parent(r.focus.key, |cx, k| {
                        cx.get_parent(k)
                            .is_some_and(|p| cx.is_root_or_shadow_root(Some(p)))
                    })
                    && cx
                        .get_first_descendant(block)
                        .is_none_or(|d| d == r.focus.key || block == r.focus.key)
                    && let Some(prev) = cx.get_previous_sibling(block)
                    && cx.node(prev).node_type() == NodeType::Table
                {
                    event.prevent_default();
                    if event.shift_key {
                        let parent = cx.get_parent(prev).unwrap_or(NodeKey::ROOT);
                        let index = cx.get_index_within_parent(prev).unwrap_or(0);
                        cx.set_selection_point(PointRef::Focus, parent, index, PointType::Element);
                    } else {
                        cx.select_end(prev);
                    }
                    return true;
                }
                return false;
            };
            let anchor_cell = cell_of(cx, r.anchor.key);
            if anchor_cell != Some(cell) {
                return false;
            }
            let exiting = match dir {
                Dir::Up | Dir::Down => at_vertical_edge(cx, layout, &r.focus, cell, dir),
                Dir::Backward | Dir::Forward => {
                    r.is_collapsed()
                        && at_horizontal_edge(cx, layout, &r.focus, cell, dir == Dir::Backward)
                }
            };
            if !exiting {
                return false;
            }
            event.prevent_default();
            event.stop_propagation();
            if event.shift_key {
                let Some(table) = cx.find_table_node(cell) else {
                    return true;
                };
                let next = adjacent_cell(cx, cell, dir).unwrap_or(cell);
                select_cells(cx, table, cell, next);
            } else {
                select_beyond(cx, cell, dir);
            }
            true
        }
        _ => false,
    }
}

/// Registers the table handlers on editor, reading the view's layout.
pub fn register_table_handlers(editor: &Editor, layout: Rc<ViewLayout>) -> Unregister {
    let arrow = |command, dir: Dir| {
        let layout = layout.clone();
        editor.register_command(
            command,
            move |cx: &mut Cx, event: &KeyEvent| handle_arrow(cx, &layout, event, dir),
            COMMAND_PRIORITY_HIGH,
        )
    };
    let mut registrations = vec![
        arrow(&KEY_ARROW_UP_COMMAND, Dir::Up),
        arrow(&KEY_ARROW_DOWN_COMMAND, Dir::Down),
        arrow(&KEY_ARROW_LEFT_COMMAND, Dir::Backward),
        arrow(&KEY_ARROW_RIGHT_COMMAND, Dir::Forward),
        editor.register_command(
            &KEY_ESCAPE_COMMAND,
            |cx: &mut Cx, event: &KeyEvent| {
                let Some(ts) = table_selection(cx) else {
                    return false;
                };
                let Some((_, focus)) = Selection::Table(ts).start_end_points() else {
                    return false;
                };
                let Some(cell) = cell_of(cx, focus.key).or(Some(focus.key)) else {
                    return false;
                };
                event.prevent_default();
                event.stop_propagation();
                cx.select_end(cell);
                true
            },
            COMMAND_PRIORITY_HIGH,
        ),
        editor.register_command(
            &FORMAT_TEXT_COMMAND,
            |cx: &mut Cx, ty: &TextFormatType| {
                let Some(ts) = table_selection(cx) else {
                    return false;
                };
                format_cells(cx, &ts, *ty);
                true
            },
            COMMAND_PRIORITY_HIGH,
        ),
        editor.register_command(
            &FORMAT_ELEMENT_COMMAND,
            |cx: &mut Cx, format: &ElementFormat| {
                let Some(ts) = table_selection(cx) else {
                    return false;
                };
                format_cell_elements(cx, &ts, *format)
            },
            COMMAND_PRIORITY_HIGH,
        ),
    ];
    for command in [
        &DELETE_CHARACTER_COMMAND,
        &DELETE_WORD_COMMAND,
        &DELETE_LINE_COMMAND,
    ] {
        registrations.push(editor.register_command(
            command,
            |cx: &mut Cx, _: &bool| {
                let Some(ts) = table_selection(cx) else {
                    return false;
                };
                clear_cells(cx, &ts);
                true
            },
            COMMAND_PRIORITY_HIGH,
        ));
    }
    for command in [&KEY_BACKSPACE_COMMAND, &KEY_DELETE_COMMAND] {
        registrations.push(editor.register_command(
            command,
            |cx: &mut Cx, event: &KeyEvent| {
                let Some(ts) = table_selection(cx) else {
                    return false;
                };
                event.prevent_default();
                event.stop_propagation();
                clear_cells(cx, &ts);
                true
            },
            COMMAND_PRIORITY_HIGH,
        ));
    }
    registrations.push(editor.register_command(
        &crate::lexical::CUT_COMMAND,
        |cx: &mut Cx, event: &crate::lexical::ClipboardEvent| {
            let Some(ts) = table_selection(cx) else {
                return false;
            };
            let data = cx.get_clipboard_data_from_selection();
            *event.clipboard_data.borrow_mut() = data;
            event.prevent_default();
            clear_cells(cx, &ts);
            true
        },
        COMMAND_PRIORITY_HIGH,
    ));
    merge_register(registrations)
}

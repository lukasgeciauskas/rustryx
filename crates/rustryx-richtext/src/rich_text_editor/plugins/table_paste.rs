//! TablePastePlugin (upstream internal/TablePastePlugin.tsx): a paste that
//! holds a table, made with the selection in one table's cells, goes in cell
//! by cell (adding the rows and columns it reaches past the edge, a merged
//! pasted cell filling only its first cell), or, when it comes with other
//! content, into the cell with each table as text; ahead of TablePlugin's own
//! handler, which refuses the first and merges cells for the second.

use super::code_paste::starts_in_code_block;
use crate::lexical::{
    COMMAND_PRIORITY_LOW, Cx, Editor, NodeKey, NodeType, Point, RangeSelection,
    SELECTION_INSERT_CLIPBOARD_NODES_COMMAND, Selection, Unregister,
};

fn is_table(cx: &Cx, key: NodeKey) -> bool {
    cx.node(key).node_type() == NodeType::Table
}

fn cell_of(cx: &Cx, key: NodeKey) -> Option<NodeKey> {
    cx.find_matching_parent(key, |cx, k| cx.node(k).node_type() == NodeType::TableCell)
}

/// $cellSelection: a selection that starts and ends in cells of one table.
fn cell_selection(cx: &Cx, selection: &Selection) -> Option<(NodeKey, NodeKey, NodeKey)> {
    if !matches!(selection, Selection::Range(_) | Selection::Table(_)) {
        return None;
    }
    let (start, end) = selection.start_end_points()?;
    let anchor = cell_of(cx, start.key)?;
    let focus = cell_of(cx, end.key)?;
    let table = cx.find_matching_parent(anchor, is_table)?;
    cx.is_parent_of(table, focus)
        .then_some((table, anchor, focus))
}

/// $pasteTableIntoCells.
fn paste_table_into_cells(
    cx: &mut Cx,
    pasted: NodeKey,
    selection: &Selection,
    table: NodeKey,
    anchor: NodeKey,
    focus: NodeKey,
) {
    let (grid, a, f) = cx.compute_table_map(table, anchor, focus);
    let rect = cx.compute_table_cell_rect_boundary(&grid, &a, &f);
    let (source, _, _) = cx.compute_table_map_skip_cell_check(pasted, None, None);
    let mut rows = source.len();
    let mut columns = source.iter().map(|r| r.len()).max().unwrap_or(0);
    if matches!(selection, Selection::Table(_)) {
        rows = rows.min(rect.max_row - rect.min_row + 1);
        columns = columns.min(rect.max_column - rect.min_column + 1);
    }
    let mut count = grid.len();
    while count < rect.min_row + rows {
        let (current, _, _) = cx.compute_table_map_skip_cell_check(table, None, None);
        if let Some(Some(last)) = current.last().and_then(|r| r.first()).copied() {
            cx.insert_table_row_at_node(last.cell, true);
        }
        count += 1;
    }
    let mut count = grid.first().map_or(0, |r| r.len());
    while count < rect.min_column + columns {
        let (current, _, _) = cx.compute_table_map_skip_cell_check(table, None, None);
        if let Some(Some(last)) = current.first().and_then(|r| r.last()).copied() {
            cx.insert_table_column_at_node(last.cell, true, false);
        }
        count += 1;
    }
    let (target, _, _) = cx.compute_table_map_skip_cell_check(table, None, None);
    for row in 0..rows {
        for column in 0..columns {
            let Some(Some(entry)) = source.get(row).and_then(|r| r.get(column)).copied() else {
                continue;
            };
            if entry.start_row != row || entry.start_column != column {
                continue;
            }
            let Some(Some(cell)) = target
                .get(rect.min_row + row)
                .and_then(|r| r.get(rect.min_column + column))
                .copied()
            else {
                continue;
            };
            let replaced = cx.get_children(cell.cell);
            let children = cx.get_children(entry.cell);
            cx.append(cell.cell, &children);
            for node in replaced {
                cx.remove(node);
            }
        }
    }
    if let Some(Some(first)) = target
        .get(rect.min_row)
        .and_then(|r| r.get(rect.min_column))
        .copied()
    {
        cx.select_end(first.cell);
    }
}

/// $tableAsParagraphs: a paragraph per row, the cells' text between tabs.
fn table_as_paragraphs(cx: &mut Cx, table: NodeKey) -> Vec<NodeKey> {
    let (grid, _, _) = cx.compute_table_map_skip_cell_check(table, None, None);
    let mut out = Vec::new();
    for (row_index, row) in grid.iter().enumerate() {
        let paragraph = cx.create_paragraph_node();
        for (column, entry) in row.iter().enumerate() {
            if column > 0 {
                let tab = cx.create_tab_node();
                cx.append(paragraph, &[tab]);
            }
            let Some(entry) = entry else { continue };
            if entry.start_row != row_index || entry.start_column != column {
                continue;
            }
            let text = cx
                .get_text_content(entry.cell)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if !text.is_empty() {
                let t = cx.create_text_node(&text);
                cx.append(paragraph, &[t]);
            }
        }
        out.push(paragraph);
    }
    out
}

/// $withTablesAsText.
fn with_tables_as_text(cx: &mut Cx, node: NodeKey) -> Vec<NodeKey> {
    if is_table(cx, node) {
        return table_as_paragraphs(cx, node);
    }
    let inner: Vec<NodeKey> = cx
        .dfs(Some(node), None)
        .into_iter()
        .map(|d| d.node)
        .filter(|k| is_table(cx, *k))
        .collect();
    for table in inner {
        if !cx.has_node(table) {
            continue;
        }
        for paragraph in table_as_paragraphs(cx, table) {
            cx.insert_before(table, paragraph);
        }
        cx.remove(table);
    }
    vec![node]
}

fn holds_table(cx: &Cx, nodes: &[NodeKey]) -> bool {
    nodes
        .iter()
        .any(|n| cx.dfs(Some(*n), None).iter().any(|d| is_table(cx, d.node)))
}

/// Registers the table paste, ahead of TablePlugin's handler.
pub fn register_table_paste(editor: &Editor) -> Unregister {
    editor.register_command(
        &SELECTION_INSERT_CLIPBOARD_NODES_COMMAND,
        |cx: &mut Cx, nodes: &Vec<NodeKey>| {
            let Some(selection) = cx.get_selection().cloned() else {
                return false;
            };
            if starts_in_code_block(cx, Some(&selection)) || !holds_table(cx, nodes) {
                return false;
            }
            let Some((table, anchor, focus)) = cell_selection(cx, &selection) else {
                return false;
            };
            if nodes.len() == 1 && is_table(cx, nodes[0]) {
                paste_table_into_cells(cx, nodes[0], &selection, table, anchor, focus);
            } else {
                let mut all = Vec::new();
                for &n in nodes {
                    all.extend(with_tables_as_text(cx, n));
                }
                if let Selection::Table(_) = selection {
                    // TableSelection.insertNodes: into the focus cell's content.
                    let size = cx.get_children_size(focus);
                    cx.set_selection(Some(Selection::Range(RangeSelection::new(
                        Point::element(focus, 0),
                        Point::element(focus, size),
                    ))));
                    cx.normalize_selection_experimental();
                }
                cx.insert_nodes(&all);
            }
            true
        },
        COMMAND_PRIORITY_LOW,
    )
}

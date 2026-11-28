//! Tables: the table map, table creation, row and column insertion and
//! deletion, table selections, and the table plugin's registration
//! (registerTablePlugin, the unmerge and background transforms).
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): @lexical/table/src/LexicalTableUtils.ts,
//! LexicalTablePluginHelpers.ts, LexicalTableSelection.ts, LexicalTableCommands.ts,
//! @lexical/utils ($unwrapAndFilterDescendants), @lexical/react/src/LexicalTablePlugin.ts.

#![allow(clippy::needless_range_loop)]

use super::commands::*;
use super::cx::Cx;
use super::editor::{Editor, Unregister, merge_register};
use super::node::table_cell_header_states as hs;
use super::node::*;
use super::selection::{PointType, Selection, TableSelection};

/// One cell of the table map: the cell and the row and column it starts at.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct TableMapValue {
    /// The cell.
    pub cell: NodeKey,
    /// Its first row.
    pub start_row: usize,
    /// Its first column.
    pub start_column: usize,
}

/// The table map: rows of cells, a spanning cell repeated in each slot.
pub type TableMap = Vec<Vec<Option<TableMapValue>>>;

/// A rectangle of the table map.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct TableCellRectBoundary {
    /// The first column.
    pub min_column: usize,
    /// The first row.
    pub min_row: usize,
    /// The last column.
    pub max_column: usize,
    /// The last row.
    pub max_row: usize,
}

/// A cell's place (getTableCellNodeRect).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct TableCellRect {
    /// The row.
    pub row_index: usize,
    /// The column.
    pub column_index: usize,
    /// Rows spanned.
    pub row_span: u32,
    /// Columns spanned.
    pub col_span: u32,
}

/// Which headers a new table has (InsertTableCommandPayloadHeaders).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum TableHeaders {
    /// true: the first row and the first column; false: none.
    All(bool),
    /// {rows, columns}.
    Some {
        /// The first row.
        rows: bool,
        /// The first column.
        columns: bool,
    },
}

/// INSERT_TABLE_COMMAND's payload.
#[derive(Clone, Debug)]
pub struct InsertTablePayload {
    /// Rows (a string, as Lexical's payload holds).
    pub rows: String,
    /// Columns.
    pub columns: String,
    /// Headers (default all).
    pub include_headers: Option<TableHeaders>,
}

/// INSERT_TABLE_COMMAND.
pub const INSERT_TABLE_COMMAND: Command<InsertTablePayload> = Command::new("INSERT_TABLE_COMMAND");

fn header_state(current: u32, possible: u32) -> u32 {
    if current == hs::BOTH || current == possible {
        possible
    } else {
        hs::NO_STATUS
    }
}

impl Cx {
    /// $isTableNode.
    pub fn is_table_node(&self, key: impl Into<Option<NodeKey>>) -> bool {
        key.into()
            .is_some_and(|k| self.node(k).ty == NodeType::Table)
    }

    /// $isTableRowNode.
    pub fn is_table_row_node(&self, key: impl Into<Option<NodeKey>>) -> bool {
        key.into()
            .is_some_and(|k| self.node(k).ty == NodeType::TableRow)
    }

    /// $isTableCellNode.
    pub fn is_table_cell_node(&self, key: impl Into<Option<NodeKey>>) -> bool {
        key.into()
            .is_some_and(|k| self.node(k).ty == NodeType::TableCell)
    }

    fn cell(&self, k: NodeKey) -> &TableCellFields {
        self.node(k).table_cell().expect("table cell")
    }

    fn cell_mut(&mut self, k: NodeKey) -> &mut TableCellFields {
        match &mut self.get_writable(k).ext {
            NodeExt::TableCell(c) => c,
            _ => panic!("expected a table cell"),
        }
    }

    /// TableCellNode.setColSpan.
    pub fn table_cell_set_col_span(&mut self, k: NodeKey, v: u32) {
        self.cell_mut(k).col_span = v;
    }

    /// TableCellNode.setRowSpan.
    pub fn table_cell_set_row_span(&mut self, k: NodeKey, v: u32) {
        self.cell_mut(k).row_span = v;
    }

    /// TableCellNode.setHeaderStyles(headerState, mask).
    pub fn table_cell_set_header_styles(&mut self, k: NodeKey, state: u32, mask: u32) {
        let c = self.cell_mut(k);
        c.header_state = (state & mask) | (c.header_state & !mask);
    }

    /// TableCellNode.toggleHeaderStyle.
    pub fn table_cell_toggle_header_style(&mut self, k: NodeKey, state: u32) {
        let c = self.cell_mut(k);
        if c.header_state & state == state {
            c.header_state &= !state;
        } else {
            c.header_state |= state;
        }
    }

    /// TableCellNode.setWidth.
    pub fn table_cell_set_width(&mut self, k: NodeKey, w: Option<f64>) {
        self.cell_mut(k).width = w;
    }

    /// TableCellNode.setBackgroundColor.
    pub fn table_cell_set_background_color(&mut self, k: NodeKey, c: Option<&str>) {
        self.cell_mut(k).background_color = c.map(str::to_string);
    }

    /// TableCellNode.setVerticalAlign.
    pub fn table_cell_set_vertical_align(&mut self, k: NodeKey, v: Option<&str>) {
        self.cell_mut(k).vertical_align = v.filter(|s| !s.is_empty()).map(str::to_string);
    }

    /// TableNode.setColWidths.
    pub fn table_set_col_widths(&mut self, k: NodeKey, widths: Option<Vec<f64>>) {
        if let NodeExt::Table(t) = &mut self.get_writable(k).ext {
            t.col_widths = widths;
        }
    }

    /// TableNode.setRowStriping.
    pub fn table_set_row_striping(&mut self, k: NodeKey, v: bool) {
        if let NodeExt::Table(t) = &mut self.get_writable(k).ext {
            t.row_striping = v;
        }
    }

    /// TableNode.setFrozenColumns.
    pub fn table_set_frozen_columns(&mut self, k: NodeKey, v: f64) {
        if let NodeExt::Table(t) = &mut self.get_writable(k).ext {
            t.frozen_column_count = v;
        }
    }

    /// TableNode.setFrozenRows.
    pub fn table_set_frozen_rows(&mut self, k: NodeKey, v: f64) {
        if let NodeExt::Table(t) = &mut self.get_writable(k).ext {
            t.frozen_row_count = v;
        }
    }

    /// TableRowNode.setHeight.
    pub fn table_row_set_height(&mut self, k: NodeKey, h: Option<f64>) {
        if let NodeExt::TableRow(x) = &mut self.get_writable(k).ext {
            *x = h;
        }
    }

    /// TableNode.getColumnCount: the first row's cells, spans counted.
    pub fn table_get_column_count(&self, table: NodeKey) -> usize {
        let Some(first) = self
            .get_first_child(table)
            .filter(|r| self.node(*r).ty == NodeType::TableRow)
        else {
            return 0;
        };
        self.get_children(first)
            .into_iter()
            .filter(|c| self.node(*c).ty == NodeType::TableCell)
            .map(|c| self.cell(c).col_span as usize)
            .sum()
    }

    /// $createTableNodeWithDimensions(rows, columns, includeHeaders).
    pub fn create_table_node_with_dimensions(
        &mut self,
        rows: usize,
        columns: usize,
        headers: TableHeaders,
    ) -> NodeKey {
        let table = self.create_table_node();
        for r in 0..rows {
            let row = self.create_table_row_node(None);
            for c in 0..columns {
                let mut state = hs::NO_STATUS;
                match headers {
                    TableHeaders::Some {
                        rows: hr,
                        columns: hc,
                    } => {
                        if r == 0 && hr {
                            state |= hs::ROW;
                        }
                        if c == 0 && hc {
                            state |= hs::COLUMN;
                        }
                    }
                    TableHeaders::All(true) => {
                        if r == 0 {
                            state |= hs::ROW;
                        }
                        if c == 0 {
                            state |= hs::COLUMN;
                        }
                    }
                    TableHeaders::All(false) => {}
                }
                let cell = self.create_table_cell_node(state, 1, None);
                let p = self.create_paragraph_node();
                let t = self.create_text_node("");
                self.append(p, &[t]);
                self.append(cell, &[p]);
                self.append(row, &[cell]);
            }
            self.append(table, &[row]);
        }
        table
    }

    /// $findTableNode / $getTableNodeFromLexicalNodeOrThrow without the throw.
    pub fn find_table_node(&self, node: NodeKey) -> Option<NodeKey> {
        self.find_matching_parent(node, |cx, n| cx.node(n).ty == NodeType::Table)
    }

    /// $getTableCellNodeFromLexicalNode.
    pub fn get_table_cell_node_from_lexical_node(&self, node: NodeKey) -> Option<NodeKey> {
        self.find_matching_parent(node, |cx, n| cx.node(n).ty == NodeType::TableCell)
    }

    /// $getNodeTriplet: the cell, row and table around a node.
    pub fn get_node_triplet(&self, source: NodeKey) -> (NodeKey, NodeKey, NodeKey) {
        let cell = if self.node(source).ty == NodeType::TableCell {
            source
        } else {
            match self.get_table_cell_node_from_lexical_node(source) {
                Some(c) => c,
                None => panic!("Expected to find a parent TableCellNode"),
            }
        };
        let row = self.get_parent_or_throw(cell);
        if self.node(row).ty != NodeType::TableRow {
            panic!("Expected TableCellNode to have a parent TableRowNode");
        }
        let grid = self.get_parent_or_throw(row);
        if self.node(grid).ty != NodeType::Table {
            panic!("Expected TableRowNode to have a parent TableNode");
        }
        (cell, row, grid)
    }

    /// $getTableRowIndexFromTableCellNode.
    pub fn get_table_row_index_from_table_cell_node(&self, cell: NodeKey) -> Option<usize> {
        let (_, row, table) = self.get_node_triplet(cell);
        self.get_children(table).iter().position(|r| *r == row)
    }

    /// $getTableColumnIndexFromTableCellNode.
    pub fn get_table_column_index_from_table_cell_node(&self, cell: NodeKey) -> Option<usize> {
        let (_, row, _) = self.get_node_triplet(cell);
        self.get_children(row).iter().position(|c| *c == cell)
    }

    /// $computeTableMapSkipCellCheck(table, cellA, cellB).
    pub fn compute_table_map_skip_cell_check(
        &self,
        table: NodeKey,
        a: Option<NodeKey>,
        b: Option<NodeKey>,
    ) -> (TableMap, Option<TableMapValue>, Option<TableMapValue>) {
        let mut map: TableMap = Vec::new();
        let mut av = None;
        let mut bv = None;
        let rows = self.get_children(table);
        for (ri, &row) in rows.iter().enumerate() {
            if self.node(row).ty != NodeType::TableRow {
                panic!("Expected TableNode children to be TableRowNode");
            }
            while map.len() <= ri {
                map.push(Vec::new());
            }
            let mut ci = 0;
            for cell in self.get_children(row) {
                if self.node(cell).ty != NodeType::TableCell {
                    panic!("Expected TableRowNode children to be TableCellNode");
                }
                while map[ri].get(ci).is_some_and(Option::is_some) {
                    ci += 1;
                }
                let v = TableMapValue {
                    cell,
                    start_row: ri,
                    start_column: ci,
                };
                let (rs, cs) = (
                    self.cell(cell).row_span as usize,
                    self.cell(cell).col_span as usize,
                );
                for j in 0..rs {
                    if ri + j >= rows.len() {
                        break;
                    }
                    while map.len() <= ri + j {
                        map.push(Vec::new());
                    }
                    let mr = &mut map[ri + j];
                    for i in 0..cs {
                        while mr.len() <= ci + i {
                            mr.push(None);
                        }
                        mr[ci + i] = Some(v);
                    }
                }
                if a == Some(cell) && av.is_none() {
                    av = Some(v);
                }
                if b == Some(cell) && bv.is_none() {
                    bv = Some(v);
                }
            }
        }
        (map, av, bv)
    }

    /// $computeTableMap(table, cellA, cellB).
    pub fn compute_table_map(
        &self,
        table: NodeKey,
        a: NodeKey,
        b: NodeKey,
    ) -> (TableMap, TableMapValue, TableMapValue) {
        let (m, av, bv) = self.compute_table_map_skip_cell_check(table, Some(a), Some(b));
        (
            m,
            av.expect("Anchor not found in Table"),
            bv.expect("Focus not found in Table"),
        )
    }

    fn map_at(map: &TableMap, r: usize, c: usize) -> TableMapValue {
        map[r][c].expect("table map cell")
    }

    /// $computeTableCellRectBoundary.
    pub fn compute_table_cell_rect_boundary(
        &self,
        map: &TableMap,
        a: &TableMapValue,
        b: &TableMapValue,
    ) -> TableCellRectBoundary {
        let span = |v: &TableMapValue| {
            (
                self.cell(v.cell).col_span as usize,
                self.cell(v.cell).row_span as usize,
            )
        };
        let (acs, ars) = span(a);
        let (bcs, brs) = span(b);
        let mut min_c = a.start_column.min(b.start_column);
        let mut min_r = a.start_row.min(b.start_row);
        let mut max_c = (a.start_column + acs - 1).max(b.start_column + bcs - 1);
        let mut max_r = (a.start_row + ars - 1).max(b.start_row + brs - 1);
        loop {
            let mut changed = false;
            for row in map {
                for v in row.iter().flatten() {
                    let (cs, rs) = span(v);
                    let end_c = v.start_column + cs - 1;
                    let end_r = v.start_row + rs - 1;
                    if v.start_column <= max_c
                        && end_c >= min_c
                        && v.start_row <= max_r
                        && end_r >= min_r
                    {
                        let (nmc, nxc, nmr, nxr) = (
                            min_c.min(v.start_column),
                            max_c.max(end_c),
                            min_r.min(v.start_row),
                            max_r.max(end_r),
                        );
                        if (nmc, nxc, nmr, nxr) != (min_c, max_c, min_r, max_r) {
                            min_c = nmc;
                            max_c = nxc;
                            min_r = nmr;
                            max_r = nxr;
                            changed = true;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
        TableCellRectBoundary {
            min_column: min_c,
            min_row: min_r,
            max_column: max_c,
            max_row: max_r,
        }
    }

    /// $getTableCellNodeRect.
    pub fn get_table_cell_node_rect(&self, cell: NodeKey) -> Option<TableCellRect> {
        let (cell, _, grid) = self.get_node_triplet(cell);
        let rows: Vec<NodeKey> = self
            .get_children(grid)
            .into_iter()
            .filter(|r| self.node(*r).ty == NodeType::TableRow)
            .collect();
        let n = rows.len();
        let cols = rows.first().map_or(0, |r| self.get_children_size(*r));
        let mut matrix = vec![vec![false; cols.max(1) * 4]; n];
        for (ri, &row) in rows.iter().enumerate() {
            let mut ci = 0;
            for c in self
                .get_children(row)
                .into_iter()
                .filter(|c| self.node(*c).ty == NodeType::TableCell)
            {
                while matrix[ri].get(ci).copied().unwrap_or(false) {
                    ci += 1;
                }
                let rs = self.cell(c).row_span.max(1);
                let cs = self.cell(c).col_span.max(1);
                for i in 0..rs as usize {
                    for j in 0..cs as usize {
                        if ri + i < n {
                            while matrix[ri + i].len() <= ci + j {
                                matrix[ri + i].push(false);
                            }
                            matrix[ri + i][ci + j] = true;
                        }
                    }
                }
                if c == cell {
                    return Some(TableCellRect {
                        row_index: ri,
                        column_index: ci,
                        row_span: rs,
                        col_span: cs,
                    });
                }
                ci += cs as usize;
            }
        }
        None
    }

    /// $moveSelectionToCell.
    pub fn move_selection_to_cell(&mut self, cell: NodeKey) {
        match self.get_first_descendant(cell) {
            None => self.select_start(cell),
            Some(d) => {
                let p = self.get_parent_or_throw(d);
                self.select_start(p);
            }
        }
    }

    fn selection_cells(&self) -> (NodeKey, NodeKey) {
        match self.get_selection() {
            Some(Selection::Range(r)) => (r.anchor.key, r.focus.key),
            Some(Selection::Table(t)) => (t.anchor.key, t.focus.key),
            _ => panic!("Expected a RangeSelection or TableSelection"),
        }
    }

    /// $insertTableRowAtSelection(insertAfter).
    pub fn insert_table_row_at_selection(&mut self, insert_after: bool) -> Option<NodeKey> {
        let (a, f) = self.selection_cells();
        let (ac, _, _) = self.get_node_triplet(a);
        let (fc, _, grid) = self.get_node_triplet(f);
        let (_, fm, am) = self.compute_table_map(grid, fc, ac);
        if insert_after {
            let pick = if am.start_row + self.cell(ac).row_span as usize
                > fm.start_row + self.cell(fc).row_span as usize
            {
                ac
            } else {
                fc
            };
            self.insert_table_row_at_node(pick, true)
        } else {
            let pick = if fm.start_row < am.start_row { fc } else { ac };
            self.insert_table_row_at_node(pick, false)
        }
    }

    /// $insertTableRowAtNode(cell, insertAfter).
    pub fn insert_table_row_at_node(
        &mut self,
        cell: NodeKey,
        insert_after: bool,
    ) -> Option<NodeKey> {
        let (_, _, grid) = self.get_node_triplet(cell);
        let (map, cm, _) = self.compute_table_map(grid, cell, cell);
        let cols = map[0].len();
        let row_idx = if insert_after {
            cm.start_row + self.cell(cell).row_span as usize - 1
        } else {
            cm.start_row
        };
        let new_row = self.create_table_row_node(None);
        for i in 0..cols {
            let v = Self::map_at(&map, row_idx, i);
            let rs = self.cell(v.cell).row_span as usize;
            let keeps = if insert_after {
                v.start_row + rs - 1 <= row_idx
            } else {
                v.start_row == row_idx
            };
            if keeps {
                let h = header_state(self.cell(v.cell).header_state, hs::COLUMN);
                let c = self.create_table_cell_node(h, 1, None);
                let p = self.create_paragraph_node();
                self.append(c, &[p]);
                self.append(new_row, &[c]);
            } else {
                let rs = self.cell(v.cell).row_span;
                self.table_cell_set_row_span(v.cell, rs + 1);
            }
        }
        let row_node = self.get_child_at_index(grid, row_idx).expect("row");
        if insert_after {
            self.insert_after(row_node, new_row);
        } else {
            self.insert_before(row_node, new_row);
        }
        Some(new_row)
    }

    /// $insertTableColumnAtSelection(insertAfter).
    pub fn insert_table_column_at_selection(&mut self, insert_after: bool) -> Option<NodeKey> {
        let (a, f) = self.selection_cells();
        let (ac, _, _) = self.get_node_triplet(a);
        let (fc, _, grid) = self.get_node_triplet(f);
        let (_, fm, am) = self.compute_table_map(grid, fc, ac);
        if insert_after {
            let pick = if am.start_column + self.cell(ac).col_span as usize
                > fm.start_column + self.cell(fc).col_span as usize
            {
                ac
            } else {
                fc
            };
            self.insert_table_column_at_node(pick, true, true)
        } else {
            let pick = if fm.start_column < am.start_column {
                fc
            } else {
                ac
            };
            self.insert_table_column_at_node(pick, false, true)
        }
    }

    /// $insertTableColumnAtNode(cell, insertAfter, shouldSetSelection).
    pub fn insert_table_column_at_node(
        &mut self,
        cell: NodeKey,
        insert_after: bool,
        set_selection: bool,
    ) -> Option<NodeKey> {
        let (_, _, grid) = self.get_node_triplet(cell);
        let (map, cm, _) = self.compute_table_map(grid, cell, cell);
        let rows = map.len();
        let after_col: i64 = if insert_after {
            (cm.start_column + self.cell(cell).col_span as usize) as i64 - 1
        } else {
            cm.start_column as i64 - 1
        };
        let mut row = self
            .get_first_child(grid)
            .expect("Expected firstTable child to be a row");
        let mut first_inserted: Option<NodeKey> = None;
        for i in 0..rows {
            if i != 0 {
                row = self
                    .node(row)
                    .next
                    .expect("Expected row nextSibling to be a row");
            }
            let rm = &map[i];
            let cur_state = rm[if after_col < 0 { 0 } else { after_col as usize }]
                .map_or(0, |v| self.cell(v.cell).header_state);
            let h = header_state(cur_state, hs::ROW);
            let mut make = |cx: &mut Cx| {
                let c = cx.create_table_cell_node(h, 1, None);
                let p = cx.create_paragraph_node();
                cx.append(c, &[p]);
                if first_inserted.is_none() {
                    first_inserted = Some(c);
                }
                c
            };
            if after_col < 0 {
                let c = make(self);
                self.insert_first(row, c);
                continue;
            }
            let ac = after_col as usize;
            let v = rm[ac].expect("cell");
            if v.start_column + self.cell(v.cell).col_span as usize - 1 <= ac {
                let mut insert_after_cell = None;
                let mut column = 0;
                while column <= ac {
                    let cmv = rm[column].expect("cell");
                    if cmv.start_row == i {
                        insert_after_cell = Some(cmv.cell);
                    }
                    let cs = self.cell(cmv.cell).col_span as usize;
                    if cs > 1 {
                        column += cs - 1;
                    }
                    column += 1;
                }
                let c = make(self);
                match insert_after_cell {
                    None => self.insert_first(row, c),
                    Some(x) => {
                        self.insert_after(x, c);
                    }
                }
            } else {
                let cs = self.cell(v.cell).col_span;
                self.table_cell_set_col_span(v.cell, cs + 1);
            }
        }
        if let Some(f) = first_inserted
            && set_selection
        {
            self.move_selection_to_cell(f);
        }
        if let Some(mut w) = self.node(grid).table().and_then(|t| t.col_widths.clone()) {
            let idx = if after_col < 0 { 0 } else { after_col as usize };
            if idx < w.len() {
                let nw = w[idx];
                w.insert(idx, nw);
            }
            self.table_set_col_widths(grid, Some(w));
        }
        first_inserted
    }

    /// $deleteTableRowAtSelection.
    pub fn delete_table_row_at_selection(&mut self) {
        let backward = self.selection_is_backward();
        let (a0, f0) = self.selection_cells();
        let (a, f) = if backward { (f0, a0) } else { (a0, f0) };
        let (ac, _, grid) = self.get_node_triplet(a);
        let (fc, _, _) = self.get_node_triplet(f);
        let (map, am, fm) = self.compute_table_map(grid, ac, fc);
        let anchor_start = am.start_row;
        let focus_end = fm.start_row + self.cell(fc).row_span as usize - 1;
        if map.len() == focus_end + 1 - anchor_start {
            self.select_previous(grid, None, None);
            self.remove(grid);
            return;
        }
        let cols = map[0].len();
        let next_row = map.get(focus_end + 1).cloned();
        let next_row_node = self.get_child_at_index(grid, focus_end + 1);
        let mut row = focus_end as i64;
        while row >= anchor_start as i64 {
            let r = row as usize;
            for column in (0..cols).rev() {
                let v = Self::map_at(&map, r, column);
                if v.start_column != column {
                    continue;
                }
                let rs = self.cell(v.cell).row_span as usize;
                if v.start_row < anchor_start || v.start_row + rs - 1 > focus_end {
                    let is = v.start_row.max(anchor_start);
                    let ie = (rs + v.start_row - 1).min(focus_end);
                    let overflow = if is <= ie { ie - is + 1 } else { 0 };
                    self.table_cell_set_row_span(v.cell, (rs - overflow) as u32);
                }
                if v.start_row >= anchor_start && v.start_row + rs - 1 > focus_end && r == focus_end
                {
                    let nrn = next_row_node.expect("Expected a TableRowNode");
                    let nr = next_row.as_ref().expect("next row");
                    let mut insert_after_cell = None;
                    let mut ci = 0;
                    while ci < column {
                        let cmv = nr[ci].expect("cell");
                        if cmv.start_row == r + 1 {
                            insert_after_cell = Some(cmv.cell);
                        }
                        let cs = self.cell(cmv.cell).col_span as usize;
                        if cs > 1 {
                            ci += cs - 1;
                        }
                        ci += 1;
                    }
                    match insert_after_cell {
                        None => self.insert_first(nrn, v.cell),
                        Some(x) => {
                            self.insert_after(x, v.cell);
                        }
                    }
                }
            }
            let row_node = self.get_child_at_index(grid, r).expect("row");
            self.remove(row_node);
            row -= 1;
        }
        match next_row {
            Some(nr) => {
                let c = nr[0].expect("cell").cell;
                self.move_selection_to_cell(c);
            }
            None => {
                let c = map[anchor_start - 1][0].expect("cell").cell;
                self.move_selection_to_cell(c);
            }
        }
    }

    /// $deleteTableColumnAtSelection.
    pub fn delete_table_column_at_selection(&mut self) {
        let (a, f) = self.selection_cells();
        let (ac, _, grid) = self.get_node_triplet(a);
        let (fc, _, _) = self.get_node_triplet(f);
        let (map, am, fm) = self.compute_table_map(grid, ac, fc);
        let start = am.start_column.min(fm.start_column);
        let end = (am.start_column + self.cell(ac).col_span as usize - 1)
            .max(fm.start_column + self.cell(fc).col_span as usize - 1);
        let selected = end - start + 1;
        let cols = map[0].len();
        if cols == selected {
            self.select_previous(grid, None, None);
            self.remove(grid);
            return;
        }
        for row in &map {
            for (column, slot) in row.iter().enumerate().take(end + 1).skip(start) {
                let v = slot.expect("cell");
                if !self.has_node(v.cell) || !self.is_attached(v.cell) {
                    continue;
                }
                let cs = self.cell(v.cell).col_span as usize;
                if v.start_column < start {
                    if column == start {
                        let overflow_left = start - v.start_column;
                        self.table_cell_set_col_span(
                            v.cell,
                            (cs - selected.min(cs - overflow_left)) as u32,
                        );
                    }
                } else if v.start_column + cs - 1 > end {
                    if column == end {
                        let in_area = end - v.start_column + 1;
                        self.table_cell_set_col_span(v.cell, (cs - in_area) as u32);
                    }
                } else {
                    self.remove(v.cell);
                }
            }
        }
        let frow = &map[fm.start_row];
        let next = if am.start_column > fm.start_column {
            frow.get(am.start_column + self.cell(ac).col_span as usize)
                .copied()
                .flatten()
        } else {
            frow.get(fm.start_column + self.cell(fc).col_span as usize)
                .copied()
                .flatten()
        };
        match next {
            Some(v) => self.move_selection_to_cell(v.cell),
            None => {
                let idx = if fm.start_column < am.start_column {
                    fm.start_column
                } else {
                    am.start_column
                };
                if idx > 0
                    && let Some(v) = frow[idx - 1]
                {
                    self.move_selection_to_cell(v.cell);
                }
            }
        }
        if let Some(mut w) = self.node(grid).table().and_then(|t| t.col_widths.clone()) {
            let s = start.min(w.len());
            let e = (start + selected).min(w.len());
            w.drain(s..e);
            self.table_set_col_widths(grid, Some(w));
        }
    }

    /// $createTableSelectionFrom(table, anchorCell, focusCell).
    pub fn create_table_selection_from(
        &self,
        table: NodeKey,
        anchor: NodeKey,
        focus: NodeKey,
    ) -> TableSelection {
        let mut s = match self.get_selection() {
            Some(Selection::Table(t)) => {
                let mut t = t.clone();
                t.dirty = false;
                t
            }
            _ => TableSelection::new(),
        };
        s.set(table, anchor, focus);
        s
    }

    fn table_selection_is_valid(&self, s: &TableSelection) -> bool {
        !(s.table_key.is_root()
            || s.anchor.key.is_root()
            || s.anchor.ty != PointType::Element
            || s.focus.key.is_root()
            || s.focus.ty != PointType::Element)
            && self.has_node(s.table_key)
            && self.has_node(s.anchor.key)
            && self.has_node(s.focus.key)
    }

    /// TableSelection.getNodes: the table, the rows and the cells (with
    /// their contents) of the selected rectangle.
    pub fn table_selection_get_nodes(&self, s: &TableSelection) -> Vec<NodeKey> {
        if !self.table_selection_is_valid(s) {
            return Vec::new();
        }
        let ac = self
            .get_table_cell_node_from_lexical_node(s.anchor.key)
            .or(Some(s.anchor.key).filter(|k| self.node(*k).ty == NodeType::TableCell));
        let fc = self
            .get_table_cell_node_from_lexical_node(s.focus.key)
            .or(Some(s.focus.key).filter(|k| self.node(*k).ty == NodeType::TableCell));
        let (Some(ac), Some(fc)) = (ac, fc) else {
            return Vec::new();
        };
        let (_, _, table) = self.get_node_triplet(ac);
        let (map, am, fm) = self.compute_table_map(table, ac, fc);
        let b = self.compute_table_cell_rect_boundary(&map, &am, &fm);
        let mut out = vec![table];
        let mut last_row = None;
        for row in map.iter().take(b.max_row + 1).skip(b.min_row) {
            for slot in row.iter().take(b.max_column + 1).skip(b.min_column) {
                let cell = slot.expect("cell").cell;
                let cur_row = self.get_parent_or_throw(cell);
                if Some(cur_row) != last_row {
                    if !out.contains(&cur_row) {
                        out.push(cur_row);
                    }
                    last_row = Some(cur_row);
                }
                if !out.contains(&cell) {
                    let mut stack = vec![vec![cell]];
                    while let Some(arr) = stack.last_mut() {
                        match arr.pop() {
                            None => {
                                stack.pop();
                            }
                            Some(n) => {
                                if !out.contains(&n) {
                                    out.push(n);
                                }
                                if self.node(n).is_element() {
                                    stack.push(self.get_children(n));
                                }
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// TableSelection.getTextContent: cells joined by tabs, rows by newlines.
    pub fn table_selection_get_text_content(&self, s: &TableSelection) -> String {
        let cells: Vec<NodeKey> = self
            .table_selection_get_nodes(s)
            .into_iter()
            .filter(|n| self.node(*n).ty == NodeType::TableCell)
            .collect();
        let mut out = String::new();
        for (i, &c) in cells.iter().enumerate() {
            let row = self.node(c).parent;
            let next_row = cells.get(i + 1).and_then(|n| self.node(*n).parent);
            out.push_str(&self.get_text_content(c));
            out.push(if next_row != row { '\n' } else { '\t' });
        }
        out
    }

    /// TableSelection.getShape: the selected rectangle.
    pub fn table_selection_get_shape(&self, s: &TableSelection) -> Option<TableCellRectBoundary> {
        let ac = self
            .get_table_cell_node_from_lexical_node(s.anchor.key)
            .or(Some(s.anchor.key).filter(|k| self.node(*k).ty == NodeType::TableCell))?;
        let fc = self
            .get_table_cell_node_from_lexical_node(s.focus.key)
            .or(Some(s.focus.key).filter(|k| self.node(*k).ty == NodeType::TableCell))?;
        let a = self.get_table_cell_node_rect(ac)?;
        let f = self.get_table_cell_node_rect(fc)?;
        let sx = a.column_index.min(f.column_index);
        let ex = (a.column_index + a.col_span as usize - 1)
            .max(f.column_index + f.col_span as usize - 1);
        let sy = a.row_index.min(f.row_index);
        let ey = (a.row_index + a.row_span as usize - 1).max(f.row_index + f.row_span as usize - 1);
        Some(TableCellRectBoundary {
            min_column: sx.min(ex),
            min_row: sy.min(ey),
            max_column: sx.max(ex),
            max_row: sy.max(ey),
        })
    }

    /// TableSelection.insertRawText: text with tabs and newlines pasted as
    /// a grid into the cells.
    pub fn table_selection_insert_raw_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let Some(Selection::Table(s)) = self.get_selection().cloned() else {
            return;
        };
        let trimmed = text.strip_suffix('\n').unwrap_or(text);
        let table = self.create_table_node();
        for line in trimmed.split('\n') {
            let row = self.create_table_row_node(None);
            for cell_text in line.split('\t') {
                let c = self.create_table_cell_node(hs::NO_STATUS, 1, None);
                let p = self.create_paragraph_node();
                if !cell_text.is_empty() {
                    let t = self.create_text_node(cell_text);
                    self.append(p, &[t]);
                }
                self.append(c, &[p]);
                self.append(row, &[c]);
            }
            self.append(table, &[row]);
        }
        let anchor_cell = self
            .get_table_cell_node_from_lexical_node(s.anchor.key)
            .unwrap_or(s.anchor.key);
        let size = self.get_children_size(anchor_cell);
        self.select(anchor_cell, Some(0), Some(size));
        self.insert_table_into_grid(table);
    }

    /// $insertTableIntoGrid(table, selection): a pasted table's cells fill
    /// the grid from the selection, adding rows and columns as needed (cell
    /// merging is not reproduced: upstream's table plugin unmerges cells).
    pub fn insert_table_into_grid(&mut self, table: NodeKey) -> bool {
        let Some((anchor, focus)) = self.get_selection().and_then(Selection::start_end_points)
        else {
            return false;
        };
        let is_table_sel = matches!(self.get_selection(), Some(Selection::Table(_)));
        let Some(acell) = self
            .get_table_cell_node_from_lexical_node(anchor.key)
            .or(Some(anchor.key).filter(|k| self.node(*k).ty == NodeType::TableCell))
        else {
            return false;
        };
        let Some(fcell) = self
            .get_table_cell_node_from_lexical_node(focus.key)
            .or(Some(focus.key).filter(|k| self.node(*k).ty == NodeType::TableCell))
        else {
            return false;
        };
        let (_, _, grid) = self.get_node_triplet(acell);
        let (initial, am, fm) = self.compute_table_map(grid, acell, fcell);
        let (template, _, _) = self.compute_table_map_skip_cell_check(table, None, None);
        let irows = initial.len();
        let icols = initial.first().map_or(0, Vec::len);
        let mut start_row = am.start_row;
        let mut start_col = am.start_column;
        let mut rows = template.len();
        let mut cols = template.first().map_or(0, Vec::len);
        if is_table_sel {
            let b = self.compute_table_cell_rect_boundary(&initial, &am, &fm);
            start_row = b.min_row;
            start_col = b.min_column;
            rows = rows.min(b.max_row - b.min_row + 1);
            cols = cols.min(b.max_column - b.min_column + 1);
        }
        let (interim, _, _) = self.compute_table_map_skip_cell_check(grid, None, None);
        let rows_to_insert = (rows + start_row).saturating_sub(irows);
        for _ in 0..rows_to_insert {
            let c = interim[irows - 1][0].expect("cell").cell;
            self.insert_table_row_at_node(c, true);
        }
        let cols_to_insert = (cols + start_col).saturating_sub(icols);
        for _ in 0..cols_to_insert {
            let c = interim[0][icols - 1].expect("cell").cell;
            self.insert_table_column_at_node(c, true, false);
        }
        let (interim, _, _) = self.compute_table_map_skip_cell_check(grid, None, None);
        for row in start_row..start_row + rows {
            for col in start_col..start_col + cols {
                let tr = row - start_row;
                let tc = col - start_col;
                let Some(tv) = template[tr].get(tc).copied().flatten() else {
                    continue;
                };
                if tv.start_row != tr || tv.start_column != tc {
                    continue;
                }
                let tcell = tv.cell;
                let cell = interim[row][col].expect("cell").cell;
                if let Some(bg) = self.cell(tcell).background_color.clone() {
                    self.table_cell_set_background_color(cell, Some(&bg));
                }
                if let Some(va) = self.cell(tcell).vertical_align.clone() {
                    self.table_cell_set_vertical_align(cell, Some(&va));
                }
                let original = self.get_children(cell);
                for child in self.get_children(tcell) {
                    self.append(cell, &[child]);
                }
                for n in original {
                    self.remove(n);
                }
            }
        }
        true
    }

    /// $unwrapAndFilterDescendants(root, predicate): children that fail the
    /// predicate are unwrapped (their matching descendants kept) and removed.
    pub fn unwrap_and_filter_descendants(
        &mut self,
        root: NodeKey,
        pred: &dyn Fn(&Cx, NodeKey) -> bool,
    ) -> bool {
        self.unwrap_and_filter_impl(root, pred, None)
    }

    fn unwrap_and_filter_impl(
        &mut self,
        root: NodeKey,
        pred: &dyn Fn(&Cx, NodeKey) -> bool,
        on_success: Option<NodeKey>,
    ) -> bool {
        let mut mutated = false;
        let mut next = self.get_last_child(root);
        while let Some(node) = next {
            next = self.node(node).prev;
            if pred(self, node) {
                if let Some(target) = on_success {
                    self.insert_after(target, node);
                }
                continue;
            }
            mutated = true;
            if self.node(node).is_element() {
                let target = on_success.unwrap_or(node);
                self.unwrap_and_filter_impl(node, pred, Some(target));
            }
            self.remove(node);
        }
        mutated
    }
}

/// registerTablePlugin(editor, {hasNestedTables}): INSERT_TABLE_COMMAND,
/// pasting into a grid, select all within a table, triple click in a cell,
/// and the table, row and cell normalizing transforms.
pub fn register_table_plugin(editor: &Editor, has_nested_tables: bool) -> Unregister {
    merge_register(vec![
        editor.register_command(
            &INSERT_TABLE_COMMAND,
            move |cx, payload| {
                let selection = cx
                    .get_selection()
                    .cloned()
                    .or_else(|| cx.get_previous_selection());
                let Some(Selection::Range(r)) = selection else {
                    return false;
                };
                if !has_nested_tables && cx.find_table_node(r.anchor.key).is_some() {
                    return false;
                }
                if cx.get_selection().is_none() {
                    cx.state.selection = Some(Selection::Range(r));
                }
                let rows = payload.rows.trim().parse::<f64>().unwrap_or(0.0).max(0.0) as usize;
                let cols = payload
                    .columns
                    .trim()
                    .parse::<f64>()
                    .unwrap_or(0.0)
                    .max(0.0) as usize;
                let table = cx.create_table_node_with_dimensions(
                    rows,
                    cols,
                    payload.include_headers.unwrap_or(TableHeaders::All(true)),
                );
                cx.insert_node_to_nearest_root(table);
                if let Some(d) = cx.get_first_descendant(table)
                    && cx.node(d).is_text()
                {
                    cx.select(d, None, None);
                }
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &SELECTION_INSERT_CLIPBOARD_NODES_COMMAND,
            move |cx, nodes| table_insert_clipboard_nodes(cx, nodes, has_nested_tables),
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &SELECT_ALL_COMMAND,
            |cx, _| table_select_all(cx),
            COMMAND_PRIORITY_LOW,
        ),
        editor.register_command(
            &CLICK_COMMAND,
            |cx, event| {
                if event.detail < 3 {
                    return false;
                }
                let Some(start) = event.target.filter(|t| cx.has_node(*t)) else {
                    return false;
                };
                let Some(block) = cx.find_matching_parent(start, |cx, n| {
                    cx.node(n).is_element() && !cx.is_inline(n)
                }) else {
                    return false;
                };
                if !cx.is_table_cell_node(cx.node(block).parent) {
                    return false;
                }
                cx.select(block, Some(0), None);
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_node_transform("table", table_transform),
        editor.register_node_transform("tablerow", |cx, node| {
            if !cx.is_table_node(cx.node(node).parent) {
                cx.remove(node);
            } else {
                cx.unwrap_and_filter_descendants(node, &|cx, n| {
                    cx.node(n).ty == NodeType::TableCell
                });
            }
        }),
        editor.register_node_transform("tablecell", |cx, node| {
            if !cx.is_table_row_node(cx.node(node).parent) {
                cx.remove(node);
            } else if cx.is_empty(node) {
                let p = cx.create_paragraph_node();
                cx.append(node, &[p]);
            }
        }),
    ])
}

fn table_transform(cx: &mut Cx, node: NodeKey) {
    cx.unwrap_and_filter_descendants(node, &|cx, n| cx.node(n).ty == NodeType::TableRow);
    let (map, _, _) = cx.compute_table_map_skip_cell_check(node, None, None);
    let max_len = map.iter().map(Vec::len).max().unwrap_or(0);
    let rows = cx.get_children(node);
    for (i, row_map) in map.iter().enumerate() {
        let Some(&row) = rows.get(i) else {
            continue;
        };
        let len = row_map.iter().filter(|c| c.is_some()).count();
        if len == max_len {
            continue;
        }
        let last = cx.get_last_child(row);
        let state = match last {
            Some(l) if cx.node(l).ty == NodeType::TableCell => {
                cx.node(l).table_cell().map_or(0, |c| c.header_state) & hs::ROW
            }
            _ => hs::NO_STATUS,
        };
        for _ in len..max_len {
            let c = cx.create_table_cell_node(state, 1, None);
            let p = cx.create_paragraph_node();
            cx.append(c, &[p]);
            cx.append(row, &[c]);
        }
    }
    let widths = cx.node(node).table().and_then(|t| t.col_widths.clone());
    let count = cx.table_get_column_count(node);
    if let Some(w) = widths
        && w.len() != count
    {
        let nw = if count < w.len() {
            Some(w[..count].to_vec())
        } else if !w.is_empty() {
            let fill = *w.last().expect("width");
            let mut v = w.clone();
            v.resize(count, fill);
            Some(v)
        } else {
            None
        };
        cx.table_set_col_widths(node, nw);
    }
}

fn table_select_all(cx: &mut Cx) -> bool {
    let Some(r) = cx.range_selection().cloned() else {
        return false;
    };
    let Some(table) = cx.find_table_node(r.anchor.key) else {
        return false;
    };
    if cx.node(table).parent != Some(NodeKey::ROOT) || cx.get_children_size(NodeKey::ROOT) != 1 {
        return false;
    }
    let (map, _, _) = cx.compute_table_map_skip_cell_check(table, None, None);
    let Some(first) = map.first().and_then(|r| r.first()).copied().flatten() else {
        return false;
    };
    let Some(last) = map.last().and_then(|r| r.last()).copied().flatten() else {
        return false;
    };
    let s = cx.create_table_selection_from(table, first.cell, last.cell);
    cx.set_selection(Some(Selection::Table(s)));
    true
}

fn table_insert_clipboard_nodes(cx: &mut Cx, nodes: &[NodeKey], has_nested: bool) -> bool {
    let has_tables = nodes.iter().any(|&n| {
        cx.node(n).ty == NodeType::Table
            || cx
                .dfs(Some(n), None)
                .iter()
                .any(|d| cx.node(d.node).ty == NodeType::Table)
    });
    let sel = cx.get_selection().cloned();
    if !has_tables {
        if let Some(Selection::Table(_)) = sel {
            let mut text = String::new();
            let mut last_block = false;
            for &n in nodes {
                let is_block = cx.node(n).is_element() && !cx.is_inline(n);
                if !text.is_empty() && (is_block || last_block) {
                    text.push('\n');
                }
                text.push_str(&cx.get_text_content(n));
                last_block = is_block;
            }
            cx.table_selection_insert_raw_text(&text);
            return true;
        }
        return false;
    }
    let inside = match &sel {
        Some(Selection::Range(r)) => {
            cx.get_table_cell_node_from_lexical_node(r.anchor.key)
                .is_some()
                && cx
                    .get_table_cell_node_from_lexical_node(r.focus.key)
                    .is_some()
        }
        Some(Selection::Table(_)) => true,
        _ => false,
    };
    if !inside {
        return false;
    }
    if nodes.len() == 1 && cx.node(nodes[0]).ty == NodeType::Table {
        return cx.insert_table_into_grid(nodes[0]);
    }
    if let Some(Selection::Range(r)) = &sel
        && has_nested
    {
        let multi = cx.node(r.anchor.key).ty == NodeType::TableCell && r.anchor.key != r.focus.key;
        if !multi {
            return false;
        }
    }
    true
}

/// registerTableCellUnmergeTransform: merged cells split back into single
/// cells (TablePlugin's hasCellMerge=false).
pub fn register_table_cell_unmerge_transform(editor: &Editor) -> Unregister {
    editor.register_node_transform("tablecell", |cx, node| {
        let (cs, rs) = {
            let c = cx.node(node).table_cell().expect("cell");
            (c.col_span, c.row_span)
        };
        if cs <= 1 && rs <= 1 {
            return;
        }
        let (_, _, grid) = cx.get_node_triplet(node);
        let (map, _, _) = cx.compute_table_map(grid, node, node);
        let rows = map.len();
        let cols = map[0].len();
        let mut row = cx
            .get_first_child(grid)
            .expect("Expected TableNode first child to be a RowNode");
        let mut unmerged = Vec::new();
        for i in 0..rows {
            if i != 0 {
                row = cx
                    .node(row)
                    .next
                    .expect("Expected TableNode first child to be a RowNode");
            }
            let mut last_row_cell: Option<NodeKey> = None;
            for j in 0..cols {
                let v = map[i][j].expect("cell");
                let c = v.cell;
                let (ccs, crs, hstate) = {
                    let f = cx.node(c).table_cell().expect("cell");
                    (f.col_span, f.row_span, f.header_state)
                };
                if v.start_row == i && v.start_column == j {
                    last_row_cell = Some(c);
                    unmerged.push(c);
                } else if ccs > 1 || crs > 1 {
                    let nc = cx.create_table_cell_node(hstate, 1, None);
                    match last_row_cell {
                        Some(l) => {
                            cx.insert_after(l, nc);
                        }
                        None => cx.insert_first(row, nc),
                    }
                }
            }
        }
        for c in unmerged {
            cx.table_cell_set_col_span(c, 1);
            cx.table_cell_set_row_span(c, 1);
        }
    })
}

/// TablePlugin({hasCellMerge, hasCellBackgroundColor, hasTabHandler,
/// hasHorizontalScroll}): the plugin with upstream's options. The table
/// selection observer (mouse and keyboard cell selection) is the view's;
/// see [Cx::create_table_selection_from].
pub fn register_table_plugin_with(
    editor: &Editor,
    has_cell_merge: bool,
    has_cell_background_color: bool,
) -> Unregister {
    let mut regs = vec![register_table_plugin(editor, false)];
    if !has_cell_merge {
        regs.push(register_table_cell_unmerge_transform(editor));
    }
    if !has_cell_background_color {
        regs.push(editor.register_node_transform("tablecell", |cx, node| {
            if cx
                .node(node)
                .table_cell()
                .is_some_and(|c| c.background_color.is_some())
            {
                cx.table_cell_set_background_color(node, None);
            }
        }));
    }
    merge_register(regs)
}

/// setScrollableTablesActive(editor, active): tables render inside a
/// scrolling wrapper (TablePlugin's hasHorizontalScroll); the HTML export
/// then marks frozen rows and columns as the wrapper does.
pub fn set_scrollable_tables_active(editor: &Editor, active: bool) {
    editor.set_data(std::rc::Rc::new(super::html::ScrollableTables(active)));
}

/// $isScrollableTablesActive(editor).
pub fn is_scrollable_tables_active(editor: &Editor) -> bool {
    editor
        .data::<super::html::ScrollableTables>()
        .is_some_and(|s| s.0)
}

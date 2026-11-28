//! TABLE (GFM pipe tables) and DEFAULT_TRANSFORMERS, the editor's default
//! Markdown transformers.
//!
//! Upstream: packages/richtext/src/markdownTable.ts.

use std::rc::Rc;

use super::code_fence::{backtick_code, tilde_code};
use super::hard_line_break::hard_line_break;
use super::heading::heading_markers;
use super::js::{self, JsRegex};
use super::lexical_markdown::{
    AfterStartMatch, ExportCx, ImportAfterStartMatch, MdNode, MultilineElementTransformer,
    Transformer, bold_italic_star, bold_italic_underscore, bold_star, bold_underscore,
    convert_from_markdown_string, highlight, inline_code, italic_star, italic_underscore,
    strikethrough, text_format_transformers, text_match_transformers, unordered_list,
};
use super::link::link_keeping_destinations;
use super::list_export::list_export;
use super::ordered_list::ordered_list_keeping_start;
use super::quote::quote_markers;
use super::space_runs::convert_to_markdown_keeping_time_linear;
use super::task_list::task_list;
use super::thematic_break::thematic_break;
use crate::lexical::{Cx, ElementFormat, NodeKey, NodeType, table_cell_header_states};

thread_local! {
    static CELL_TRANSFORMERS: Vec<Transformer> = {
        let link = super::lexical_markdown::link();
        let mut list = text_format_transformers();
        list.extend(
            text_match_transformers()
                .into_iter()
                .map(|t| if t.ptr_eq(&link) { link_keeping_destinations() } else { t }),
        );
        list
    };
}

/// CELL_TRANSFORMERS: the inline transformers a table cell imports and
/// exports with.
pub fn cell_transformers() -> Vec<Transformer> {
    CELL_TRANSFORMERS.with(Vec::clone)
}

/// splitTableRow: a row's trimmed cell sources (outer pipes dropped; an
/// escaped pipe stays escaped).
fn split_table_row(line: &str) -> Vec<String> {
    let b = line.as_bytes();
    let mut start = 0;
    let mut end = b.len();
    while start < end && (b[start] == b' ' || b[start] == b'\t') {
        start += 1;
    }
    if b.get(start) == Some(&b'|') {
        start += 1;
        while start < end && b[start] == b' ' {
            start += 1;
        }
    }
    while end > start && b[end - 1] == b' ' {
        end -= 1;
    }
    if end > start && b[end - 1] == b'|' {
        end -= 1;
    }
    let content = &line[start..end];
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut chars = content.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek() == Some(&'|') {
            current.push_str("\\|");
            chars.next();
        } else if c == '|' {
            cells.push(js::trim(&current).to_string());
            current.clear();
        } else {
            current.push(c);
        }
    }
    cells.push(js::trim(&current).to_string());
    cells
}

fn is_delimiter_cell(cell: &str) -> bool {
    let inner = cell.strip_prefix(':').unwrap_or(cell);
    let inner = inner.strip_suffix(':').unwrap_or(inner);
    !inner.is_empty() && inner.bytes().all(|b| b == b'-')
}

fn is_delimiter_row(line: Option<&String>) -> bool {
    let Some(line) = line.filter(|l| l.contains('|')) else {
        return false;
    };
    let cells: Vec<&str> = line
        .split('|')
        .map(js::trim)
        .filter(|c| !c.is_empty())
        .collect();
    !cells.is_empty() && cells.iter().all(|c| is_delimiter_cell(c))
}

fn column_alignment(cell: &str) -> Option<ElementFormat> {
    let left = cell.starts_with(':');
    let right = cell.ends_with(':');
    if left && right {
        Some(ElementFormat::Center)
    } else if right {
        Some(ElementFormat::End)
    } else if left {
        Some(ElementFormat::Start)
    } else {
        None
    }
}

fn delimiter_for(format: ElementFormat) -> &'static str {
    match format {
        ElementFormat::Left | ElementFormat::Start => ":---",
        ElementFormat::Center => ":---:",
        ElementFormat::Right | ElementFormat::End => "---:",
        _ => "---",
    }
}

fn create_cell(
    cx: &mut Cx,
    source: &str,
    is_header: bool,
    alignment: Option<ElementFormat>,
) -> NodeKey {
    let header = if is_header {
        table_cell_header_states::ROW
    } else {
        table_cell_header_states::NO_STATUS
    };
    let cell = cx.create_table_cell_node(header, 1, None);
    let unescaped = source.replace("\\|", "|");
    convert_from_markdown_string(
        cx,
        &unescaped,
        &cell_transformers(),
        Some(cell),
        false,
        false,
    );
    if let Some(format) = alignment {
        cx.element_set_format(cell, format);
    }
    cell
}

/// oneLine: each run of spaces that holds a line break made one space.
fn one_line(markdown: &str) -> String {
    if !markdown.contains('\n') {
        return markdown.to_string();
    }
    let lines: Vec<&str> = markdown.split('\n').collect();
    let mut joined = js::trim_end(lines[0]).to_string();
    for (index, raw) in lines.iter().enumerate().skip(1) {
        let is_last = index == lines.len() - 1;
        let line = if is_last {
            js::trim_start(raw)
        } else {
            js::trim(raw)
        };
        if !line.is_empty() || is_last {
            joined.push(' ');
            joined.push_str(line);
        }
    }
    joined
}

fn cell_markdown(ecx: &ExportCx<'_>, cell: MdNode) -> String {
    let markdown = convert_to_markdown_keeping_time_linear(ecx, &cell_transformers(), cell);
    js::trim(&one_line(&markdown).replace('|', "\\|")).to_string()
}

fn table_export(ecx: &ExportCx<'_>, node: MdNode) -> Option<String> {
    if !ecx.is_type(node, NodeType::Table) {
        return None;
    }
    let mut lines: Vec<String> = Vec::new();
    let rows: Vec<MdNode> = ecx
        .children(node)
        .into_iter()
        .filter(|r| ecx.is_type(*r, NodeType::TableRow))
        .collect();
    for (row_index, row) in rows.iter().enumerate() {
        let cells: Vec<MdNode> = ecx
            .children(*row)
            .into_iter()
            .filter(|c| ecx.is_type(*c, NodeType::TableCell))
            .collect();
        let written: Vec<String> = cells.iter().map(|c| cell_markdown(ecx, *c)).collect();
        lines.push(format!("| {} |", written.join(" | ")));
        if row_index == 0 {
            let delimiters: Vec<&str> = cells
                .iter()
                .map(|c| delimiter_for(ecx.cx().get_format_type(ecx.key(*c))))
                .collect();
            lines.push(format!("| {} |", delimiters.join(" | ")));
        }
    }
    Some(lines.join("\n"))
}

fn table_import(cx: &mut Cx, args: &ImportAfterStartMatch<'_>) -> AfterStartMatch {
    let lines = args.lines;
    let start = args.start_line_index;
    if !is_delimiter_row(lines.get(start + 1)) {
        return AfterStartMatch::Skip;
    }
    let alignments: Vec<Option<ElementFormat>> = split_table_row(&lines[start + 1])
        .iter()
        .map(|c| column_alignment(c))
        .collect();
    let mut rows: Vec<Vec<String>> = vec![split_table_row(&lines[start])];
    let mut last = start + 1;
    while last + 1 < lines.len()
        && lines[last + 1].contains('|')
        && !js::trim(&lines[last + 1]).is_empty()
    {
        last += 1;
        rows.push(split_table_row(&lines[last]));
    }
    let column_count = rows.iter().map(Vec::len).max().unwrap_or(0);
    let table = cx.create_table_node();
    for (row_index, cells) in rows.iter().enumerate() {
        let row = cx.create_table_row_node(None);
        for column in 0..column_count {
            let source = cells.get(column).map_or("", String::as_str);
            let cell = create_cell(
                cx,
                source,
                row_index == 0,
                alignments.get(column).copied().flatten(),
            );
            cx.append(row, &[cell]);
        }
        cx.append(table, &[row]);
    }
    cx.append(args.root_node, &[table]);
    AfterStartMatch::Handled(true, last)
}

thread_local! {
    static TABLE: Transformer = Transformer::from(MultilineElementTransformer {
        dependencies: vec!["table".to_string(), "tablerow".to_string(), "tablecell".to_string()],
        export: Some(Rc::new(|ecx: &ExportCx<'_>, node: MdNode, _: &dyn Fn(MdNode) -> String| table_export(ecx, node))),
        reg_exp_start: JsRegex::new(r"\|"),
        reg_exp_end: None,
        handle_import_after_start_match: Some(Rc::new(table_import)),
        replace: Rc::new(|_, _| false),
    });

    static DEFAULT_TRANSFORMERS: Vec<Transformer> = vec![
        thematic_break(),
        list_export(),
        task_list(),
        tilde_code(),
        heading_markers(),
        quote_markers(),
        unordered_list(),
        ordered_list_keeping_start(),
        backtick_code(),
        inline_code(),
        bold_italic_star(),
        bold_italic_underscore(),
        bold_star(),
        bold_underscore(),
        highlight(),
        italic_star(),
        italic_underscore(),
        strikethrough(),
        link_keeping_destinations(),
        hard_line_break(),
        TABLE.with(Transformer::clone),
    ];
}

/// TABLE.
pub fn table() -> Transformer {
    TABLE.with(Transformer::clone)
}

/// DEFAULT_TRANSFORMERS: thematic breaks, the list export, task items, ~~~
/// fences, Lexical's standard set (with HEADING_MARKERS, QUOTE_MARKERS,
/// ORDERED_LIST_KEEPING_START, BACKTICK_CODE and LINK_KEEPING_DESTINATIONS
/// in place of Lexical's), hard line breaks and GFM tables. The same
/// transformers on every call (per thread).
pub fn default_transformers() -> Vec<Transformer> {
    DEFAULT_TRANSFORMERS.with(Vec::clone)
}

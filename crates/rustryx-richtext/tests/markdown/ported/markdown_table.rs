//! Upstream: markdownTable.test.tsx. The cases that render RichTextEditor and
//! RichTextView (th/td cells, the scroll wrapper) belong to the surface's
//! tests.

use super::support::*;
use rustryx_richtext::lexical::table_cell_header_states::{NO_STATUS, ROW};
use serde_json::Value;

fn only_table(markdown: &str) -> Value {
    let tables: Vec<Value> = root_children(markdown)
        .into_iter()
        .filter(|n| ty(n) == "table")
        .collect();
    assert_eq!(tables.len(), 1, "{markdown:?}");
    tables[0].clone()
}

fn rows(table: &Value) -> Vec<Vec<Value>> {
    children(table).iter().map(children).collect()
}

fn texts(row: &[Value]) -> Vec<String> {
    row.iter().map(plain_text).collect()
}

/// GFM tables.
#[test]
fn imports_a_pipe_table_with_a_header_row() {
    let table = only_table("| Name | Role |\n| --- | --- |\n| Ada | Engineer |");
    let r = rows(&table);
    assert_eq!(texts(&r[0]), vec!["Name", "Role"]);
    assert_eq!(texts(&r[1]), vec!["Ada", "Engineer"]);
    assert_eq!(
        r[0].iter()
            .map(|c| c["headerState"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        vec![ROW as u64, ROW as u64]
    );
    assert_eq!(
        r[1].iter()
            .map(|c| c["headerState"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        vec![NO_STATUS as u64, NO_STATUS as u64]
    );
}

#[test]
fn exports_the_canonical_form_unchanged() {
    let source = "| Name | Role |\n| --- | --- |\n| Ada | Engineer |";
    assert_eq!(round_trip(source), source);
}

#[test]
fn keeps_each_column_alignment() {
    let source =
        "| Left | Center | Right | None |\n| :--- | :---: | ---: | --- |\n| a | b | c | d |";
    let r = rows(&only_table(source));
    for row in &r {
        assert_eq!(
            row.iter()
                .map(|c| c["format"].as_str().unwrap_or("").to_string())
                .collect::<Vec<_>>(),
            vec!["start", "center", "end", ""]
        );
    }
    assert_eq!(round_trip(source), source);
}

#[test]
fn keeps_escaped_pipes_inside_cells_including_inline_code() {
    let source = "| a \\| b | c |\n| --- | --- |\n| \x60x \\| y\x60 | d |";
    let r = rows(&only_table(source));
    assert_eq!(plain_text(&r[0][0]), "a | b");
    assert_eq!(plain_text(&r[1][0]), "x | y");
    assert_eq!(round_trip(source), source);
}

#[test]
fn keeps_inline_formatting_and_links_inside_cells() {
    let source =
        "| **Bold** | [Link](https://example.com) |\n| --- | --- |\n| \x60code\x60 | *em* |";
    assert_eq!(round_trip(source), source);
}

#[test]
fn recognizes_a_table_without_outer_pipes_as_core_markdown_does() {
    let source = "Name | Role\n--- | ---\nAda | Engineer";
    assert_eq!(
        rows(&only_table(source))
            .iter()
            .map(|r| texts(r))
            .collect::<Vec<_>>(),
        vec![vec!["Name", "Role"], vec!["Ada", "Engineer"]]
    );
    assert_eq!(round_trip(source), source);
}

#[test]
fn leaves_a_line_with_pipes_but_no_delimiter_row_as_text() {
    let nodes = root_children("a | b\n\nNext paragraph");
    assert_eq!(
        nodes.iter().map(|n| ty(n).to_string()).collect::<Vec<_>>(),
        vec!["paragraph", "paragraph"]
    );
    assert_eq!(plain_text(&nodes[0]), "a | b");
}

#[test]
fn pads_short_rows_so_every_row_has_every_column_and_no_cell_is_dropped() {
    let table = only_table("| A | B | C |\n| --- | --- | --- |\n| 1 |\n| 1 | 2 | 3 | 4 |");
    assert_eq!(
        rows(&table).iter().map(|r| texts(r)).collect::<Vec<_>>(),
        vec![
            vec!["A", "B", "C", ""],
            vec!["1", "", "", ""],
            vec!["1", "2", "3", "4"]
        ]
    );
}

#[test]
fn ends_a_table_at_a_blank_line_or_at_a_line_without_a_pipe() {
    let types = |md: &str| {
        root_children(md)
            .iter()
            .map(|n| ty(n).to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        types("| A |\n| --- |\n| 1 |\n\nAfter"),
        vec!["table", "paragraph"]
    );
    let nodes = root_children("| A |\n| --- |\n| 1 |\nAfter");
    assert_eq!(
        nodes.iter().map(|n| ty(n).to_string()).collect::<Vec<_>>(),
        vec!["table", "paragraph"]
    );
    assert_eq!(rows(&nodes[0]).len(), 2);
}

#[test]
fn keeps_the_blocks_around_a_table() {
    let source = "# Title\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n\nAfter";
    assert_eq!(
        root_children(source)
            .iter()
            .map(|n| ty(n).to_string())
            .collect::<Vec<_>>(),
        vec!["heading", "table", "paragraph"]
    );
    assert_eq!(round_trip(source), source);
}

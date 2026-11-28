//! Upstream: markdownIndentedTables.test.ts.

use super::support::*;
use serde_json::Value;

fn rows_of(nodes: &[Value], row_type: &str) -> Vec<Vec<String>> {
    let Some(table) = nodes.iter().find(|n| ty(n) == "table") else {
        return Vec::new();
    };
    children(table)
        .iter()
        .filter(|r| ty(r) == row_type)
        .map(|r| children(r).iter().map(text_of).collect())
        .collect()
}

/// an indented table imports with its own columns, as core reads it.
#[test]
fn imports_as_two_columns() {
    for markdown in [
        "  | a | b |\n  | - | - |\n  | 1 | 2 |",
        "\t| a | b |\n\t| - | - |\n\t| 1 | 2 |",
        "| a | b |\n| - | - |\n| 1 | 2 |",
    ] {
        let expected = vec![
            vec!["a".to_string(), "b".to_string()],
            vec!["1".to_string(), "2".to_string()],
        ];
        assert_eq!(
            rows_of(&root_children(markdown), "tablerow"),
            expected,
            "{markdown:?}"
        );
        assert_eq!(
            rows_of(&core_blocks(markdown), "tableRow"),
            expected,
            "{markdown:?}"
        );
    }
}

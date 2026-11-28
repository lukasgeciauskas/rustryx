//! Upstream: markdownListContinuation.test.ts.

use super::support::*;
use serde_json::Value;

fn list_shape(nodes: &[Value], kind: &str) -> String {
    nodes
        .iter()
        .map(|n| {
            if ty(n) == kind {
                format!("[{}]", list_shape(&children(n), kind))
            } else if n.get("children").is_none() {
                String::new()
            } else {
                list_shape(&children(n), kind)
            }
        })
        .collect()
}

/// a nested list after a blank line, on both surfaces.
#[test]
fn nests_the_same_way_as_core() {
    for markdown in [
        "1. a\n\n   - sub\n2. b",
        "1. a\n\n    26. b",
        "- a\n\n  - b\n\n- c",
    ] {
        assert_eq!(
            list_shape(&root_children(markdown), "list"),
            list_shape(&core_blocks(markdown), "list"),
            "{markdown:?}"
        );
    }
}

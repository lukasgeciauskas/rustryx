//! Upstream: markdownOrderedList.test.ts.

use super::support::*;
use serde_json::{Value, json};

fn shape(node: &Value) -> Value {
    let items: Vec<Value> = children(node)
        .iter()
        .flat_map(|item| {
            children(item)
                .iter()
                .map(|c| {
                    if ty(c) == "list" {
                        shape(c)
                    } else {
                        c["text"].clone()
                    }
                })
                .collect::<Vec<_>>()
        })
        .collect();
    json!({"start": node["start"], "items": items})
}

fn lists(markdown: &str) -> Vec<Value> {
    root_children(markdown)
        .iter()
        .filter(|n| ty(n) == "list")
        .map(shape)
        .collect()
}

/// ordered list starts (spec:AST-061 DEC-6).
#[test]
fn starts_a_nested_numbered_list_at_the_number_its_first_item_was_written_with() {
    assert_eq!(
        lists("1. a\n   27. b\n   28. c\n"),
        vec![json!({"start": 1, "items": ["a", {"start": 27, "items": ["b", "c"]}]})]
    );
    assert_eq!(
        lists("3. a\n   0. b\n"),
        vec![json!({"start": 3, "items": ["a", {"start": 0, "items": ["b"]}]})]
    );
}

#[test]
fn keeps_nested_starts_at_every_depth_and_continues_an_existing_nested_list() {
    assert_eq!(
        lists("1. a\n   5. b\n      9. c\n   6. d\n"),
        vec![
            json!({"start": 1, "items": ["a", {"start": 5, "items": ["b", {"start": 9, "items": ["c"]}, "d"]}]})
        ]
    );
}

#[test]
fn leaves_top_level_and_kind_changing_starts_as_they_were_and_round_trips() {
    for markdown in [
        "27. a\n28. b\n",
        "- a\n  27. b\n",
        "1. a\n   27. b\n   28. c\n",
    ] {
        assert_eq!(round_trip(markdown), markdown);
    }
    assert_eq!(
        lists("27. a\n28. b\n"),
        vec![json!({"start": 27, "items": ["a", "b"]})]
    );
}

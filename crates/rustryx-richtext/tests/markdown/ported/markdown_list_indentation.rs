//! Upstream: markdownListIndentation.test.ts.

use super::support::*;
use rustryx_richtext::lexical::{Cx, NodeKey};
use rustryx_richtext::markdown::list_indentation::normalize_list_indentation;
use rustryx_richtext::markdown::util::NodeKinds;
use serde_json::Value;

fn items_of(json: &Value) -> Vec<String> {
    let mut items = Vec::new();
    fn visit(node: &Value, depth: i32, items: &mut Vec<String>) {
        if ty(node) == "listitem" {
            let text: String = children(node)
                .iter()
                .filter(|c| ty(c) == "text")
                .map(|c| c["text"].as_str().unwrap_or("").to_string())
                .collect();
            if !text.is_empty() {
                items.push(format!("{depth}:{text}"));
            }
        }
        let next = if ty(node) == "list" { depth + 1 } else { depth };
        for c in children(node) {
            visit(&c, next, items);
        }
    }
    visit(&json["root"], -1, &mut items);
    items
}

fn list_items(markdown: &str) -> Vec<String> {
    items_of(&state_json(markdown))
}

fn all_list_items(cx: &Cx) -> Vec<NodeKey> {
    let mut items = Vec::new();
    fn visit(cx: &Cx, node: NodeKey, items: &mut Vec<NodeKey>) {
        if cx.is_list_item(Some(node)) {
            items.push(node);
        }
        if cx.is_list(Some(node)) || cx.is_list_item(Some(node)) {
            for c in cx.get_children(node) {
                visit(cx, c, items);
            }
        }
    }
    for c in cx.get_children(cx.get_root()) {
        visit(cx, c, &mut items);
    }
    items
}

fn set_text_of(cx: &mut Cx, from: &str, to: &str) {
    if let Some(t) = cx
        .get_all_text_nodes(cx.get_root())
        .into_iter()
        .find(|t| cx.get_text_content(*t) == from)
    {
        cx.set_text_content(t, to);
    }
}

/// list nesting (spec:AST-061 FR5).
#[test]
fn nests_an_item_under_the_item_whose_content_it_is_indented_to() {
    assert_eq!(
        list_items("- a\n  - b\n    - c\n- d\n"),
        vec!["0:a", "1:b", "2:c", "0:d"]
    );
    assert_eq!(
        list_items("1. a\n   1. b\n   2. c\n2. d\n"),
        vec!["0:a", "1:b", "1:c", "0:d"]
    );
    assert_eq!(
        list_items("- a\n    - four spaces\n"),
        vec!["0:a", "1:four spaces"]
    );
    assert_eq!(list_items("- a\n\t- tab\n"), vec!["0:a", "1:tab"]);
}

#[test]
fn keeps_an_item_that_does_not_reach_its_parent_content_at_the_parent_level() {
    assert_eq!(list_items("- a\n - b\n"), vec!["0:a", "0:b"]);
    assert_eq!(
        list_items("10. a\n   - b\n    - c\n"),
        vec!["0:a", "0:b", "0:c"]
    );
}

#[test]
fn keeps_nesting_across_blank_lines_in_a_loose_list() {
    assert_eq!(
        list_items("- a\n\n  - b\n\n- c\n"),
        vec!["0:a", "1:b", "0:c"]
    );
}

#[test]
fn leaves_non_list_lines_fenced_code_and_the_line_count_alone() {
    let markdown =
        "- a\n  continued\n\n\x60\x60\x60\n  - not a list\n\x60\x60\x60\n\nText\n  - b\n";
    let normalized = normalize_list_indentation(markdown);
    assert_eq!(normalized.split('\n').count(), markdown.split('\n').count());
    assert!(normalized.contains("\x60\x60\x60\n  - not a list\n\x60\x60\x60"));
    assert!(normalized.contains("- a\n  continued"));
}

#[test]
fn measures_the_content_column_across_a_tab_after_the_marker() {
    assert_eq!(
        list_items("-\tparent\n\t-\tchild\n\t\t-\tgrandchild\n"),
        vec!["0:parent", "1:child", "2:grandchild"]
    );
    assert_eq!(list_items("1.\ta\n\t1.\tb\n"), vec!["0:a", "1:b"]);
    assert_eq!(
        list_items("- a\n  -\tb\n      - c\n"),
        vec!["0:a", "1:b", "2:c"]
    );
    assert_eq!(
        list_items("- a\r\n  - b\r\n    - c\r\n"),
        vec!["0:a", "1:b", "2:c"]
    );
}

#[test]
fn writes_an_edited_nested_list_so_it_reads_back_at_the_same_depths() {
    for parent in ["9.", "10.", "100."] {
        let child = " ".repeat(parent.len() + 1);
        let markdown = format!("{parent} a\n{child}- one\n{child}- two\n");
        assert_eq!(
            list_items(&markdown),
            vec!["0:a", "1:one", "1:two"],
            "{parent}"
        );
        let edited = edit_and_export(&markdown, |cx: &mut Cx| set_text_of(cx, "one", "one!"));
        assert_eq!(
            list_items(&edited),
            vec!["0:a", "1:one!", "1:two"],
            "{parent} edited"
        );
        let inserted = edit_and_export(&markdown, |cx: &mut Cx| {
            let two = all_list_items(cx)
                .into_iter()
                .find(|n| cx.get_text_content(*n) == "two");
            if let Some(two) = two {
                let item = cx.create_list_item_node(None);
                let t = cx.create_text_node("three");
                cx.append(item, &[t]);
                cx.insert_after(two, item);
            }
        });
        assert_eq!(
            list_items(&inserted),
            vec!["0:a", "1:one", "1:two", "1:three"],
            "{parent} inserted"
        );
        let moved = edit_and_export(&markdown, |cx: &mut Cx| {
            let items = all_list_items(cx);
            let one = items
                .iter()
                .copied()
                .find(|n| cx.get_text_content(*n) == "one");
            let two = items
                .iter()
                .copied()
                .find(|n| cx.get_text_content(*n) == "two");
            if let (Some(one), Some(two)) = (one, two) {
                cx.insert_before(one, two);
            }
        });
        assert_eq!(
            list_items(&moved),
            vec!["0:a", "1:two", "1:one"],
            "{parent} moved"
        );
    }
    for parent in ["9.", "100."] {
        let child = " ".repeat(parent.len() + 1);
        let next = format!(
            "{}.",
            parent.trim_end_matches('.').parse::<u32>().unwrap() + 1
        );
        let markdown = format!("{parent} a\n{child}- one\n{child}- two\n{next} b\n");
        assert_eq!(
            list_items(&markdown),
            vec!["0:a", "1:one", "1:two", "0:b"],
            "{parent}"
        );
        let edited = edit_and_export(&markdown, |cx: &mut Cx| set_text_of(cx, "one", "one!"));
        assert_eq!(
            list_items(&edited),
            vec!["0:a", "1:one!", "1:two", "0:b"],
            "{parent} mixed edited"
        );
    }
    for ending in ["\n", "\r\n"] {
        let markdown = ["- a", "  - b", "    - c", ""].join(ending);
        let edited = edit_and_export(&markdown, |cx: &mut Cx| set_text_of(cx, "c", "c!"));
        assert_eq!(
            list_items(&edited),
            vec!["0:a", "1:b", "2:c!"],
            "{ending:?}"
        );
    }
}

#[test]
fn keeps_the_authored_indentation_of_an_untouched_list() {
    let markdown = "- a\n  - b\n\n1. a\n   1. b\n";
    assert_eq!(round_trip(markdown), markdown);
}

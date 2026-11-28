//! Upstream: markdownTrailingLineBreak.test.ts.

use super::support::*;
use rustryx_richtext::lexical::{Cx, ListType, NodeKey};
use rustryx_richtext::markdown::source::export_markdown_keeping_source;
use rustryx_richtext::markdown::table::default_transformers;
use serde_json::Value;

fn read_back(markdown: &str) -> Vec<String> {
    fn text(node: &Value) -> String {
        if ty(node) == "linebreak" {
            return "⏎".into();
        }
        if let Some(t) = node["text"].as_str() {
            return t.to_string();
        }
        children(node).iter().map(text).collect()
    }
    root_children(markdown).iter().map(text).collect()
}

fn paragraph(cx: &mut Cx, parts: &[Option<&str>]) -> NodeKey {
    let p = cx.create_paragraph_node();
    for part in parts {
        let node = match part {
            None => cx.create_line_break_node(),
            Some(t) => cx.create_text_node(t),
        };
        cx.append(p, &[node]);
    }
    p
}

fn built(build: impl FnOnce(&mut Cx) -> Vec<NodeKey> + 'static) -> String {
    export_built(move |cx| {
        let root = cx.get_root();
        cx.clear(root);
        let nodes = build(cx);
        cx.append(root, &nodes);
    })
}

const IMAGE: &str = "![Diagram](https://example.com/diagram.png)";

/// a typed line break at the end of its block (spec:AST-062 FR3).
#[test]
fn reads_back_with_no_literal_backslash_before_an_image_block() {
    let markdown = built(|cx| {
        vec![
            paragraph(cx, &[Some("Notes"), None]),
            paragraph(cx, &[Some(IMAGE)]),
        ]
    });
    assert_eq!(read_back(&markdown), vec!["Notes", IMAGE]);
}

#[test]
fn reads_back_with_no_literal_backslash_at_the_end_of_the_document() {
    let markdown = built(|cx| vec![paragraph(cx, &[Some("Last line"), None])]);
    assert_eq!(read_back(&markdown), vec!["Last line"]);
}

#[test]
fn reads_back_with_no_literal_backslash_after_two_typed_breaks() {
    let markdown = built(|cx| {
        vec![
            paragraph(cx, &[Some("Notes"), None, None]),
            paragraph(cx, &[Some("Next")]),
        ]
    });
    assert_eq!(read_back(&markdown), vec!["Notes", "Next"]);
}

#[test]
fn reads_back_with_no_literal_backslash_at_the_end_of_a_checklist_item() {
    let markdown = built(|cx| {
        let list = cx.create_list_node(ListType::Check, 1.0);
        let item = cx.create_list_item_node(Some(false));
        let t = cx.create_text_node("Buy milk");
        let br = cx.create_line_break_node();
        cx.append(item, &[t, br]);
        cx.append(list, &[item]);
        vec![list, paragraph(cx, &[Some(IMAGE)])]
    });
    assert_eq!(read_back(&markdown), vec!["Buy milk", IMAGE]);
}

#[test]
fn exports_the_same_markdown_again_after_it_is_read_back() {
    let markdown = built(|cx| {
        vec![
            paragraph(cx, &[Some("Notes"), None]),
            paragraph(cx, &[Some(IMAGE)]),
        ]
    });
    let e = editor();
    let state = e
        .parse_editor_state_str(&to_state(&markdown))
        .expect("state");
    e.set_editor_state(state, None);
    let again = e.read(|cx| export_markdown_keeping_source(cx, &default_transformers()));
    assert_eq!(again, markdown);
}

/// a typed line break inside its block still round-trips.
#[test]
fn reads_back_as_a_line_break() {
    let markdown = built(|cx| vec![paragraph(cx, &[Some("one"), None, Some("two")])]);
    assert_eq!(markdown.trim_end(), "one\\\ntwo");
    assert_eq!(read_back(&markdown), vec!["one⏎two"]);
}

#[test]
fn drops_a_break_that_only_a_space_follows_and_keeps_the_space() {
    let markdown = built(|cx| vec![paragraph(cx, &[Some("one"), None, Some(" ")])]);
    assert_eq!(read_back(&markdown), vec!["one "]);
}

#[test]
fn keeps_an_authored_backslash_at_the_end_of_a_line_as_text() {
    let markdown = built(|cx| vec![paragraph(cx, &[Some("C:\\temp\\")])]);
    assert_eq!(read_back(&markdown), vec!["C:\\temp\\"]);
}

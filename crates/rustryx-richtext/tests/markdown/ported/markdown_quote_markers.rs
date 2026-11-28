//! Upstream: markdownQuoteMarkers.test.ts.

use super::support::*;
use rustryx_richtext::lexical::{Cx, KEY_ENTER_COMMAND, KeyEvent};

fn rich_blocks(markdown: &str) -> Vec<String> {
    root_children(markdown)
        .iter()
        .map(|n| format!("{}:{}", ty(n), plain_text(n)))
        .collect()
}

fn core(markdown: &str) -> Vec<String> {
    fn text(node: &serde_json::Value) -> String {
        if let Some(v) = node["value"].as_str() {
            return v.to_string();
        }
        children(node).iter().map(text).collect()
    }
    core_blocks(markdown)
        .iter()
        .map(|n| {
            format!(
                "{}:{}",
                if ty(n) == "blockquote" {
                    "quote"
                } else {
                    ty(n)
                },
                text(n)
            )
        })
        .collect()
}

/// a block quote marker reads as core reads it.
#[test]
fn quotes_as_core_does() {
    for markdown in [">a", ">\ta", "   > a", "> a"] {
        assert_eq!(rich_blocks(markdown), vec!["quote:a"], "{markdown:?}");
        assert_eq!(core(markdown), vec!["quote:a"], "{markdown:?}");
    }
}

#[test]
fn reads_four_spaces_of_indentation_as_no_marker_as_core_does() {
    assert_eq!(rich_blocks("    > a"), vec!["paragraph:    > a"]);
    assert_eq!(core("    > a"), vec!["paragraph:    > a"]);
}

#[test]
fn writes_an_edited_quote_back_as_one_that_reads_as_a_quote() {
    let exported = import_edit_export(">a\n", |cx: &mut Cx| {
        let last = cx
            .get_last_descendant(cx.get_root())
            .expect("No text to edit");
        let next = format!("{}x", cx.get_text_content(last));
        cx.set_text_content(last, &next);
    });
    assert_eq!(rich_blocks(&exported), vec!["quote:ax"]);
}

/// typing shortcuts keep the library quote trigger.
#[test]
fn makes_a_quote_from_gt_space_as_before() {
    let e = shortcut_editor();
    type_text(&e, "> ");
    assert_eq!(first_block(&e), "quote:");
}

#[test]
fn leaves_gt_typed_with_indentation_as_text() {
    let e = shortcut_editor();
    type_text(&e, "   > ");
    assert_eq!(first_block(&e), "paragraph:   > ");
}

#[test]
fn leaves_gt_and_enter_as_text() {
    let e = shortcut_editor();
    type_text(&e, ">");
    e.dispatch_command(&KEY_ENTER_COMMAND, &None::<KeyEvent>);
    assert_eq!(first_block(&e), "paragraph:>");
}

fn paragraph_round_trip(lines: &'static [&'static str]) -> (String, Vec<String>) {
    let exported = export_built(move |cx| {
        let root = cx.get_root();
        cx.clear(root);
        let p = cx.create_paragraph_node();
        for (index, line) in lines.iter().enumerate() {
            if index > 0 {
                let br = cx.create_line_break_node();
                cx.append(p, &[br]);
            }
            let t = cx.create_text_node(line);
            cx.append(p, &[t]);
        }
        cx.append(root, &[p]);
    });
    let blocks = rich_blocks(&exported);
    (exported, blocks)
}

/// a paragraph line that starts like a quote marker stays text.
#[test]
fn writes_with_an_escaped_marker_read_back_as_text() {
    let cases: [(&'static [&'static str], &str, &str); 3] = [
        (&[">a"], "\\>a", "paragraph:>a"),
        (&["   >a"], "   \\>a", "paragraph:   >a"),
        (&["> a"], "\\> a", "paragraph:> a"),
    ];
    for (lines, written, block) in cases {
        let (exported, blocks) = paragraph_round_trip(lines);
        assert_eq!(exported.trim_end(), written);
        assert_eq!(blocks, vec![block]);
    }
}

#[test]
fn escapes_a_marker_after_more_spaces_as_a_list_continuation_line_may_add_them() {
    let (exported, blocks) = paragraph_round_trip(&["      >a"]);
    assert_eq!(exported.trim_end(), "      \\>a");
    assert_eq!(blocks, vec!["paragraph:      >a"]);
}

#[test]
fn escapes_the_line_after_a_line_break_too() {
    let (exported, blocks) = paragraph_round_trip(&["a", ">b"]);
    assert_eq!(exported.trim_end(), "a\\\n\\>b");
    assert_eq!(blocks, vec!["paragraph:a>b"]);
}

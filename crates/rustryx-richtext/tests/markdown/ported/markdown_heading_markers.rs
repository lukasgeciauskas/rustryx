//! Upstream: markdownHeadingMarkers.test.ts.

use super::support::*;

fn text_of_node(node: &serde_json::Value) -> String {
    text_of(node)
}

fn rich_blocks(markdown: &str) -> Vec<String> {
    root_children(markdown)
        .iter()
        .map(|n| {
            let kind = if ty(n) == "heading" {
                n["tag"].as_str().unwrap_or("").to_string()
            } else {
                ty(n).to_string()
            };
            format!("{kind}:{}", text_of_node(n))
        })
        .collect()
}

fn core(markdown: &str) -> Vec<String> {
    core_blocks(markdown)
        .iter()
        .map(|n| {
            let kind = if ty(n) == "heading" {
                format!("h{}", n["depth"])
            } else {
                ty(n).to_string()
            };
            format!("{kind}:{}", text_of_node(n))
        })
        .collect()
}

/// an indented ATX heading reads as core reads it.
#[test]
fn imports_as_core_reads_it() {
    for (markdown, expected) in [
        ("   # h", "h1:h"),
        (" ## h", "h2:h"),
        ("# h", "h1:h"),
        ("    # h", "paragraph:    # h"),
    ] {
        assert_eq!(rich_blocks(markdown), vec![expected], "{markdown:?}");
        assert_eq!(core(markdown), vec![expected], "{markdown:?}");
    }
}

/// typing shortcuts keep the library heading trigger.
#[test]
fn makes_a_heading_from_hash_space_as_before() {
    let e = shortcut_editor();
    type_text(&e, "# ");
    assert_eq!(first_block(&e), "heading:");
}

#[test]
fn leaves_hash_typed_with_indentation_as_text() {
    let e = shortcut_editor();
    type_text(&e, "   # ");
    assert_eq!(first_block(&e), "paragraph:   # ");
}

/// paragraph text that starts like a heading marker stays text.
#[test]
fn writes_escaped_read_back_as_text() {
    for (text, written) in [
        ("   # h", "   \\# h"),
        ("      # h", "      \\# h"),
        ("# h", "\\# h"),
    ] {
        let t = text.to_string();
        let exported = export_built(move |cx| {
            let root = cx.get_root();
            cx.clear(root);
            let p = cx.create_paragraph_node();
            let node = cx.create_text_node(&t);
            cx.append(p, &[node]);
            cx.append(root, &[p]);
        });
        assert_eq!(exported.trim_end(), written);
        assert_eq!(rich_blocks(&exported), vec![format!("paragraph:{text}")]);
    }
}

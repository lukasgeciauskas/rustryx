//! Upstream: markdownSpacedBlockStarts.test.ts.

use super::support::*;
use serde_json::Value;

fn text_of_breaks(node: &Value) -> String {
    if ty(node) == "linebreak" || ty(node) == "break" {
        return "\n".into();
    }
    if let Some(t) = node["text"].as_str() {
        return t.to_string();
    }
    if let Some(v) = node["value"].as_str() {
        return v.to_string();
    }
    children(node).iter().map(text_of_breaks).collect()
}

fn rich_blocks(markdown: &str) -> Vec<String> {
    root_children(markdown)
        .iter()
        .map(|n| format!("{}:{}", ty(n), text_of_breaks(n)))
        .collect()
}

fn core_types(markdown: &str) -> Vec<String> {
    core_blocks(markdown)
        .iter()
        .map(|n| ty(n).to_string())
        .collect()
}

/// Exports a paragraph of lines joined by line breaks, trimmed at the end.
pub fn export_paragraph(lines: &'static [&'static str]) -> String {
    export_built(move |cx| {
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
    })
    .trim_end()
    .to_string()
}

/// paragraph text that starts like a block marker after spaces stays text.
#[test]
fn writes_escaped_and_both_surfaces_read_it_back_as_text() {
    let cases: [(&'static [&'static str], &str); 9] = [
        (&["   - a"], "   \\- a"),
        (&["  + a"], "  \\+ a"),
        (&["      - a"], "      \\- a"),
        (&["  1. step"], "  1\\. step"),
        (&["   2) step"], "   2\\) step"),
        (&["   ---"], "   \\---"),
        (&["  ==="], "  \\==="),
        (&["- a"], "\\- a"),
        (&["1. step"], "1\\. step"),
    ];
    for (lines, written) in cases {
        let exported = export_paragraph(lines);
        assert_eq!(exported, written);
        assert_eq!(
            rich_blocks(&exported),
            vec![format!("paragraph:{}", lines[0])]
        );
        assert_eq!(core_types(&exported), vec!["paragraph"]);
    }
}

#[test]
fn escapes_a_spaced_marker_on_the_line_after_a_line_break() {
    let exported = export_paragraph(&["intro", "   - a"]);
    assert_eq!(exported, "intro\\\n   \\- a");
    assert_eq!(rich_blocks(&exported), vec!["paragraph:intro\n   - a"]);
    assert_eq!(core_types(&exported), vec!["paragraph"]);
}

#[test]
fn leaves_a_dash_inside_a_line_alone() {
    assert_eq!(export_paragraph(&["a - b"]), "a - b");
}

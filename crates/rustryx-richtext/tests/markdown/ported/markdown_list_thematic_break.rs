//! Upstream: markdownListThematicBreak.test.ts and
//! markdownListThematicBreakInside.test.ts.

use super::support::*;
use serde_json::Value;

/// a thematic break after a list item, on both surfaces.
#[test]
fn reads_a_list_and_then_a_break_as_core_does() {
    for markdown in [
        "- item\n* * *",
        "- item\n- - -",
        "* item\n* * *",
        "- item\n\n* * *",
    ] {
        let rich: Vec<String> = root_children(markdown)
            .iter()
            .map(|n| ty(n).to_string())
            .collect();
        let core: Vec<String> = core_blocks(markdown)
            .iter()
            .map(|n| match ty(n) {
                "thematicBreak" => "horizontalrule".to_string(),
                other => other.to_string(),
            })
            .collect();
        assert_eq!(rich, vec!["list", "horizontalrule"], "{markdown:?}");
        assert_eq!(core, rich, "{markdown:?}");
    }
}

fn read(markdown: &str) -> (Vec<String>, Vec<String>) {
    let root = state_json(markdown)["root"].clone();
    let mut texts = Vec::new();
    fn visit(node: &Value, texts: &mut Vec<String>) {
        if ty(node) == "text" {
            texts.push(node["text"].as_str().unwrap_or("").trim().to_string());
        }
        for c in children(node) {
            visit(&c, texts);
        }
    }
    visit(&root, &mut texts);
    (
        children(&root).iter().map(|n| ty(n).to_string()).collect(),
        texts,
    )
}

/// a thematic break indented into a list item: renders as a break, never as
/// its source, and keeps every item.
#[test]
fn renders_as_a_break_never_as_its_source_and_keeps_every_item() {
    let cases: [(&str, &[&str]); 5] = [
        ("- a\n  * * *\n  b", &["a", "b"]),
        ("- a\n  ***\n- c", &["a", "c"]),
        ("- a\n    - b\n      ---\n    - c", &["a", "b", "c"]),
        ("- a\n  - b\n    ---\n  - c", &["a", "b", "c"]),
        (
            "- a\r\n    - b\r\n      ---\r\n    - c\r\n",
            &["a", "b", "c"],
        ),
    ];
    for (markdown, texts) in cases {
        let (blocks, read_texts) = read(markdown);
        assert!(
            blocks.iter().any(|b| b == "horizontalrule"),
            "{markdown:?}: {blocks:?}"
        );
        assert_eq!(read_texts, texts, "{markdown:?}");
        assert_eq!(round_trip(markdown), markdown);
    }
}

#[test]
fn leaves_it_as_it_was() {
    let cases: [(&str, &[&str]); 3] = [
        ("* * *", &["horizontalrule"]),
        ("- a\n- b", &["list"]),
        ("- - -\n- a", &["horizontalrule", "list"]),
    ];
    for (markdown, blocks) in cases {
        assert_eq!(read(markdown).0, blocks, "{markdown:?}");
    }
}

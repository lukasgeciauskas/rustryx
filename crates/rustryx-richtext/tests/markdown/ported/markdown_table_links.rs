//! Upstream: markdownTableLinks.test.ts.

use super::support::*;
use rustryx_richtext::lexical::Cx;
use serde_json::Value;

fn links_of(markdown: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    fn visit(node: &Value, found: &mut Vec<(String, String)>) {
        if ty(node) == "link" {
            found.push((
                node["url"].as_str().unwrap_or("").to_string(),
                children(node)
                    .iter()
                    .map(|c| c["text"].as_str().unwrap_or("").to_string())
                    .collect(),
            ));
        }
        for c in children(node) {
            visit(&c, found);
        }
    }
    visit(&state_json(markdown)["root"], &mut found);
    found
}

/// links in table cells (spec:AST-062 FR3).
#[test]
fn keep_a_destination_with_unbalanced_parentheses_through_an_edit_of_the_table() {
    let markdown = [
        "| Name | Link |",
        "| --- | --- |",
        "| Ada | [docs](https://e.com/a\\(b) |",
        "",
    ]
    .join("\n");
    assert_eq!(
        links_of(&markdown),
        vec![("https://e.com/a(b".to_string(), "docs".to_string())]
    );
    let exported = import_edit_export(&markdown, |cx: &mut Cx| {
        let name = cx
            .get_all_text_nodes(cx.get_root())
            .into_iter()
            .find(|t| cx.get_text_content(*t) == "Ada")
            .expect("No Ada cell");
        cx.set_text_content(name, "Grace");
    });
    assert!(exported.contains("Grace"));
    assert_eq!(
        links_of(&exported),
        vec![("https://e.com/a(b".to_string(), "docs".to_string())]
    );
}

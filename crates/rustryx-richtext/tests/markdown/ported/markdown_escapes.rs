//! Upstream: markdownEscapes.test.ts.

use super::support::*;
use rustryx_richtext::lexical::{Cx, LinkAttributes};
use serde_json::Value;

fn core_line(markdown: &str) -> Vec<String> {
    fn flat(node: &Value) -> String {
        match ty(node) {
            "text" => node["value"].as_str().unwrap_or("").to_string(),
            "inlineCode" => format!("\x60{}\x60", node["value"].as_str().unwrap_or("")),
            "link" => format!(
                "<{}|{}>",
                node["url"].as_str().unwrap_or(""),
                children(node).iter().map(flat).collect::<String>()
            ),
            _ => children(node).iter().map(flat).collect(),
        }
    }
    core_blocks(markdown).iter().map(flat).collect()
}

fn rich_text_line(markdown: &str) -> Vec<String> {
    fn flat(node: &Value) -> String {
        if ty(node) == "text" {
            let text = node["text"].as_str().unwrap_or("");
            return if node["format"].as_u64().unwrap_or(0) & 16 != 0 {
                format!("\x60{text}\x60")
            } else {
                text.to_string()
            };
        }
        if ty(node) == "link" || ty(node) == "autolink" {
            return format!(
                "<{}|{}>",
                node["url"].as_str().unwrap_or(""),
                children(node).iter().map(flat).collect::<String>()
            );
        }
        children(node).iter().map(flat).collect()
    }
    root_children(markdown).iter().map(flat).collect()
}

const ESCAPED: [&str; 9] = [
    "\\[x](y) text\n",
    "[x]\\(y) text\n",
    "\\[x\\](y) text\n",
    "See \\[docs](https://example.com) here\n",
    "a \\* b \\_ c \\# d \\! e \\\x60 f \\~ g\n",
    "\\# not a heading\n",
    "1\\. not a list\n",
    "\\\\[x](https://example.com)\n",
    "\x60\\[x\\]\x60 and \\[y\\]\n",
];

/// backslash escapes (spec:AST-061 FR7).
#[test]
fn read_as_core_reads_them() {
    for markdown in ESCAPED {
        assert_eq!(
            rich_text_line(markdown),
            core_line(markdown),
            "{markdown:?}"
        );
    }
}

#[test]
fn round_trip_byte_for_byte() {
    for markdown in ESCAPED {
        assert_eq!(round_trip(markdown), markdown);
    }
}

#[test]
fn keep_code_fences_as_written() {
    assert_eq!(
        rich_text_line("\x60\x60\x60\n\\[x\\](y) \\*\n\x60\x60\x60\n"),
        vec!["\\[x\\](y) \\*"]
    );
}

#[test]
fn keep_a_table_cell_pipe_escaped() {
    assert!(to_state("| a \\| b | c |\n| --- | --- |\n").contains("\"text\":\"a | b\""));
}

fn replace_in_text(markdown: &str, find: &'static str, replace: &'static str) -> String {
    import_edit_export(markdown, move |cx: &mut Cx| {
        let target = cx
            .get_all_text_nodes(cx.get_root())
            .into_iter()
            .find(|t| cx.get_text_content(*t).contains(find))
            .unwrap_or_else(|| panic!("No text holds {find}"));
        let next = cx.get_text_content(target).replacen(find, replace, 1);
        cx.set_text_content(target, &next);
    })
}

/// an edited block with escaped syntax (spec:AST-062 FR3).
#[test]
fn exports_edited_so_it_reads_back_as_the_same_text() {
    let cases: [(&str, &str, &str, Option<&str>); 3] = [
        (
            "\\[x](y) text\n",
            "text",
            "text!",
            Some("\\[x\\](y) text!\n"),
        ),
        (
            "See \\[docs](https://example.com) here\n",
            "here",
            "there",
            None,
        ),
        (
            "\\[x\\](y) text\n",
            "text",
            "text!",
            Some("\\[x\\](y) text!\n"),
        ),
    ];
    for (markdown, find, replace, expected) in cases {
        let exported = replace_in_text(markdown, find, replace);
        if let Some(expected) = expected {
            assert_eq!(exported, expected);
        }
        let want: Vec<String> = rich_text_line(markdown)
            .iter()
            .map(|l| l.replacen(find, replace, 1))
            .collect();
        assert_eq!(rich_text_line(&exported), want, "{markdown:?}");
    }
}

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

/// parentheses in link destinations (spec:AST-062 FR3).
#[test]
fn reads_as_one_link_round_trips_it_and_keeps_it_through_an_edit() {
    for (markdown, url) in [
        ("[x](https://e.com/\\(bar\\)) text\n", "https://e.com/(bar)"),
        ("[x](a\\)b) text\n", "a)b"),
        ("[x](a\\(b) text\n", "a(b"),
        (
            "[x](https://e.com/foo(bar)) text\n",
            "https://e.com/foo(bar)",
        ),
        (
            "[x](https://e.com/foo(bar) \"Title\") text\n",
            "https://e.com/foo(bar)",
        ),
    ] {
        assert_eq!(
            links_of(markdown),
            vec![(url.to_string(), "x".to_string())],
            "{markdown:?}"
        );
        assert_eq!(round_trip(markdown), markdown);
        let edited = import_edit_export(markdown, |cx: &mut Cx| append_to_last_text(cx, "!"));
        assert_eq!(
            links_of(&edited),
            vec![(url.to_string(), "x".to_string())],
            "{edited:?}"
        );
        assert!(edited.contains("text!"));
    }
}

#[test]
fn reads_balanced_parentheses_in_a_destination_as_core_does() {
    let markdown = "[x](https://e.com/foo(bar)) text\n";
    assert_eq!(rich_text_line(markdown), core_line(markdown));
}

#[test]
fn writes_a_link_made_in_the_editor_so_it_reads_back_as_the_same_link() {
    for url in [
        "https://e.com/a(b",
        "https://e.com/a)b",
        "https://e.com/(ok)",
    ] {
        let _ = LinkAttributes::default();
        let exported = export_link(url, None, "x");
        assert_eq!(
            links_of(&exported),
            vec![(url.to_string(), "x".to_string())],
            "{url:?}"
        );
    }
}

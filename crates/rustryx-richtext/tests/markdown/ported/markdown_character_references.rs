//! Upstream: markdownCharacterReferences.test.ts.

use super::support::*;
use rustryx_richtext::lexical::Cx;
use rustryx_richtext::markdown::character_references::protect_code_spans;
use serde_json::Value;

fn rich_text_text(markdown: &str) -> String {
    let mut texts = String::new();
    fn visit(node: &Value, out: &mut String) {
        if let Some(t) = node["text"].as_str() {
            out.push_str(t);
        }
        for c in children(node) {
            visit(&c, out);
        }
    }
    visit(&state_json(markdown)["root"], &mut texts);
    texts
}

fn markdown_text(markdown: &str) -> String {
    core_legacy_inline(markdown)
        .iter()
        .map(|node| {
            if let Some(c) = node.get("content") {
                c.as_str().unwrap_or("").to_string()
            } else if let Some(Value::Array(children)) = node.get("children") {
                children
                    .iter()
                    .map(|c| {
                        c.get("content")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string()
                    })
                    .collect()
            } else {
                String::new()
            }
        })
        .collect()
}

const CASES: [&str; 22] = [
    "&copy;",
    "&#169;",
    "&#xA9; and &#XA9;",
    "Fish &amp; chips",
    "&amp;copy;",
    "&NotEqualTilde;",
    "&unknown;",
    "&copy without a semicolon",
    "& copy;",
    "&#0; &#xD800; &#x110000;",
    "&#12345678;",
    "a&nbsp;b",
    "\\&copy; is escaped",
    "Paths like \x60C:\\\x60 &amp; \x60D:\\\x60 work",
    "Path \x60C:\\\x60 then &#12345678; and &copy;",
    "\\\x60&amp;\x60 stays text",
    "\x60\x60a \x60 &amp; b\x60\x60 and &amp;",
    "Then \x60\x60\x60a \x60\x60 &amp; b\x60\x60\x60 and &copy;",
    "\x60unclosed &amp; text",
    "\\&#169; is escaped too",
    "\\\\&copy; follows an escaped backslash",
    "code \x60&copy;\x60 stays",
];

/// character references (spec:AST-061 FR7, DEC-5).
#[test]
fn import_exactly_as_core_markdown_renders_them() {
    for source in CASES {
        assert_eq!(
            rich_text_text(&format!("{source}\n")),
            markdown_text(source),
            "{source:?}"
        );
    }
}

#[test]
fn decode_the_same_way_in_headings_lists_quotes_links_and_table_cells() {
    let markdown = [
        "# Caf&eacute; &#x2014; menu",
        "",
        "- Fish &amp; chips",
        "> &copy; 2026",
        "",
        "[Terms &amp; conditions](https://example.com/?a=1&amp;b=2 \"T&amp;C\")",
        "",
        "| Item &amp; size | Price |",
        "| --- | --- |",
        "| Tea \\| &frac12; \x60&copy;\x60 **&#169;** | &#12345678; \\&copy; |",
        "",
    ]
    .join("\n");
    let root = state_json(&markdown)["root"].clone();
    let mut texts: Vec<String> = Vec::new();
    let mut links: Vec<(Value, Value)> = Vec::new();
    fn visit(node: &Value, texts: &mut Vec<String>, links: &mut Vec<(Value, Value)>) {
        if let Some(t) = node["text"].as_str() {
            texts.push(t.to_string());
        }
        if ty(node) == "link" {
            links.push((node["url"].clone(), node["title"].clone()));
        }
        for c in children(node) {
            visit(&c, texts, links);
        }
    }
    visit(&root, &mut texts, &mut links);
    let all = texts.join("|");
    for needle in [
        "Café — menu",
        "Fish & chips",
        "© 2026",
        "Terms & conditions",
        "Item & size",
        "½",
        "&#12345678;",
        "&copy;",
    ] {
        assert!(all.contains(needle), "{needle} in {all}");
    }
    assert!(texts.iter().any(|t| t == "&copy;"));
    assert!(texts.iter().any(|t| t == "©"));
    assert_eq!(
        links,
        vec![(
            Value::from("https://example.com/?a=1&b=2"),
            Value::from("T&C")
        )]
    );
}

#[test]
fn decode_thousands_of_references_in_one_pass_without_extra_nodes() {
    for count in [2000usize, 6000, 10000] {
        let unit = "&copy; &#169; &#12345678; \\&amp; &nope; ";
        let markdown = format!("{}\n", unit.repeat(count / 5));
        let started = web_time::Instant::now();
        let root = state_json(&markdown)["root"].clone();
        let elapsed = started.elapsed();
        let paragraph = &children(&root)[0];
        assert_eq!(children(paragraph).len(), 1, "{count}");
        let expected = "© © &#12345678; &amp; &nope; ".repeat(count / 5);
        assert_eq!(
            children(paragraph)[0]["text"].as_str(),
            Some(expected.as_str()),
            "{count}"
        );
        // Upstream bounds this at 5 s; a debug build is slower, so the bound
        // here is generous.
        assert!(elapsed.as_secs_f64() < 60.0, "{count}: {elapsed:?}");
    }
}

#[test]
fn find_code_spans_the_commonmark_way_only_a_run_of_the_same_length_closes_one() {
    assert_eq!(
        rich_text_text("\x60one\x60\x60 &amp; two\x60\n"),
        "one\x60\x60 &amp; two"
    );
    assert_eq!(
        rich_text_text("\x60\x60\x60\r\n&copy;\r\n\x60\x60\x60\r\n\r\n&copy;\r\n"),
        "&copy;©"
    );
}

#[test]
fn stay_literal_in_fenced_code_as_core_markdown_keeps_them() {
    let markdown = "\x60\x60\x60\n&copy; &#169;\n\x60\x60\x60\n";
    assert_eq!(rich_text_text(markdown), "&copy; &#169;");
    assert_eq!(
        core_legacy_blocks(markdown)[0]["content"].as_str(),
        Some("&copy; &#169;")
    );
}

#[test]
fn keep_an_untouched_paragraph_exact_and_write_decoded_text_back_so_it_reads_the_same() {
    let markdown = "A &copy; B &amp;copy; C &#169;\n";
    assert_eq!(round_trip(markdown), markdown);
    let exported = edit_and_export(markdown, |cx: &mut Cx| {
        let text = cx.get_all_text_nodes(cx.get_root())[0];
        let next = format!("{}!", cx.get_text_content(text));
        cx.set_text_content(text, &next);
    });
    assert_eq!(exported, "A © B \\&copy; C ©!\n");
    assert_eq!(rich_text_text(&exported), "A © B &copy; C ©!");
}

/// code spans in table rows.
#[test]
fn reads_a_long_space_run_on_a_table_candidate_line_in_linear_time() {
    let markdown = format!("a | \x60b\x60\n|-{}x", " ".repeat(100_000));
    let start = web_time::Instant::now();
    protect_code_spans(&markdown);
    assert!(start.elapsed().as_secs_f64() < 5.0, "{:?}", start.elapsed());
}

//! Upstream: markdownRefusedLinks.test.tsx. Its "renders no anchor for it"
//! case mounts RichTextView (the editor surface's test).

use super::support::*;
use rustryx_richtext::lexical::Cx;
use rustryx_richtext::markdown::character_references::{core_refuses_url, protect_refused_links};
use serde_json::Value;

fn imported(markdown: &str) -> (Vec<String>, String) {
    let mut links = Vec::new();
    let mut text = String::new();
    fn visit(node: &Value, links: &mut Vec<String>, text: &mut String) {
        if ty(node) == "link" || ty(node) == "autolink" {
            links.push(node["url"].as_str().unwrap_or("").to_string());
        }
        if ty(node) == "text" {
            text.push_str(node["text"].as_str().unwrap_or(""));
        }
        for c in children(node) {
            visit(&c, links, text);
        }
    }
    visit(&state_json(markdown)["root"], &mut links, &mut text);
    (links, text)
}

fn core_text(markdown: &str) -> String {
    fn flat(node: &Value) -> String {
        if ty(node) == "text" {
            return node["value"].as_str().unwrap_or("").to_string();
        }
        children(node).iter().map(flat).collect()
    }
    core_inline(markdown).iter().map(flat).collect()
}

/// links core refuses (spec:AST-061 FR7).
#[test]
fn imports_as_its_source_text_as_core_shows_it() {
    for markdown in [
        "Go [here](javascript:alert(1)) now",
        "Go [here](JavaScript:alert(1)) now",
        "Go [here](&#106;avascript:alert(1)) now",
        "Go [here](vbscript:msgbox) now",
        "Go [here](data:text/html,hi) now",
        "Go **[here](javascript:alert(1))** now",
        "[a [b] c](javascript:alert(1))",
        "[[b]](vbscript:msgbox)",
        "[**a [b]**](javascript:alert(1))",
        "[a [b] c](&#106;avascript:alert(1))",
        "[[b]](&#x76;bscript:msgbox)",
        "See [**a [b]**](JaVaScRiPt:alert(1)) now",
    ] {
        let (links, text) = imported(markdown);
        assert!(links.is_empty(), "{markdown:?}");
        assert_eq!(text, core_text(markdown), "{markdown:?}");
    }
}

#[test]
fn still_links_a_safe_destination_beside_a_refused_one() {
    let (links, text) = imported("[bad](javascript:x) and [good](https://example.com)");
    assert_eq!(links, vec!["https://example.com"]);
    assert_eq!(text, "[bad](javascript:x) and good");
}

#[test]
fn round_trips_a_refused_link_byte_for_byte_and_keeps_it_text_through_an_edit() {
    let markdown = "Go [here](javascript:alert(1)) now\n";
    assert_eq!(round_trip(markdown), markdown);
    let exported = import_edit_export(markdown, |cx: &mut Cx| append_to_last_text(cx, "!"));
    assert_eq!(
        imported(&exported),
        (
            Vec::new(),
            "Go [here](javascript:alert(1)) now!".to_string()
        )
    );
}

const UNSAFE: [&str; 7] = [
    "javascript:alert(1)",
    "JaVaScRiPt:alert(1)",
    "&#106;avascript:alert(1)",
    "&#x6A;avascript:alert(1)",
    "vbscript:msgbox",
    "data:text/html,hi",
    "\\javascript:alert(1)",
];

/// no unsafe URL is ever stored.
#[test]
fn for_link_text_with_random_nested_brackets_and_marks() {
    let mut random = Lcg(7);
    fn text(random: &mut Lcg, depth: u32) -> String {
        let count = 1 + (random.next() * 3.0).floor() as usize;
        (0..count)
            .map(|_| {
                if depth < 3 && random.next() < 0.4 {
                    let open = *random.pick(&["[", "[", "**[", "\\["]);
                    let inner = text(random, depth + 1);
                    let close = *random.pick(&["]", "]", "]**", ""]);
                    format!("{open}{inner}{close}")
                } else {
                    random
                        .pick(&["a", "b c", "*d*", "\x60e\x60", " "])
                        .to_string()
                }
            })
            .collect()
    }
    for _ in 0..300 {
        let lead = *random.pick(&["", "x ", "[", "] "]);
        let body = text(&mut random, 0);
        let url = *random.pick(&UNSAFE);
        let tail = *random.pick(&["", " y", ")", "]"]);
        let markdown = format!("{lead}[{body}]({url}){tail}");
        let (links, _) = imported(&markdown);
        assert!(links.iter().all(|u| !core_refuses_url(u)), "{markdown}");
    }
}

#[test]
fn for_a_link_the_editor_makes_that_the_source_pass_leaves() {
    assert!(imported("[a [b](javascript:alert(1))").0.is_empty());
}

#[test]
fn finds_refused_links_in_linear_time_even_in_bracket_dense_text() {
    for markdown in [
        "[a](".repeat(20_000),
        format!("{}{}", "[".repeat(20_000), "](x".repeat(20_000)),
        format!("{}{}", "[a](".repeat(10_000), ")".repeat(10_000)),
    ] {
        let start = web_time::Instant::now();
        protect_refused_links(&markdown);
        // Upstream: 2 s under Node; scaled for a debug build.
        assert!(
            start.elapsed().as_secs_f64() < 30.0,
            "{:?}",
            start.elapsed()
        );
    }
}

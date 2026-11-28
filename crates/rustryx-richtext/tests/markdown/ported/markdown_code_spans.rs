//! Upstream: markdownCodeSpans.test.ts.

use super::support::*;
use rustryx_richtext::lexical::Cx;
use serde_json::Value;

const FORMATS: [(u64, &str); 4] = [(1, "strong"), (2, "emphasis"), (4, "delete"), (16, "code")];

fn marks_of(format: u64) -> String {
    FORMATS
        .iter()
        .filter(|(bit, _)| format & bit != 0)
        .map(|(_, n)| *n)
        .collect::<Vec<_>>()
        .join("+")
}

fn rich_runs(json: &Value) -> Vec<String> {
    let mut runs = Vec::new();
    fn visit(node: &Value, runs: &mut Vec<String>) {
        if ty(node) == "text" {
            runs.push(format!(
                "{}|{}",
                node["text"].as_str().unwrap_or(""),
                marks_of(node["format"].as_u64().unwrap_or(0))
            ));
        }
        for c in children(node) {
            visit(&c, runs);
        }
    }
    visit(&json["root"], &mut runs);
    runs
}

fn rich_text(markdown: &str) -> Vec<String> {
    rich_runs(&state_json(markdown))
}

fn order(name: &str) -> usize {
    FORMATS
        .iter()
        .position(|(_, n)| *n == name)
        .unwrap_or(usize::MAX)
}

fn core(markdown: &str) -> Vec<String> {
    let mut runs = Vec::new();
    fn visit(node: &Value, marks: &[String], runs: &mut Vec<String>) {
        let sorted = |mut m: Vec<String>| {
            m.sort_by_key(|n| order(n));
            m.join("+")
        };
        match ty(node) {
            "text" => runs.push(format!(
                "{}|{}",
                node["value"].as_str().unwrap_or(""),
                sorted(marks.to_vec())
            )),
            "inlineCode" => {
                let mut m = marks.to_vec();
                m.push("code".into());
                runs.push(format!(
                    "{}|{}",
                    node["value"].as_str().unwrap_or(""),
                    sorted(m)
                ));
            }
            t => {
                let mut next = marks.to_vec();
                if ["strong", "emphasis", "delete"].contains(&t) {
                    next.push(t.to_string());
                }
                for c in children(node) {
                    visit(&c, &next, runs);
                }
            }
        }
    }
    for node in core_blocks(markdown) {
        visit(&node, &[], &mut runs);
    }
    runs
}

/// Code spans read before the marks around them (CommonMark 0.31 §6.1).
#[test]
fn reads_as_core_does_and_round_trips_it() {
    for markdown in [
        "~~a~~ ~~\x60c\x60~~",
        "*a* **b \x60c\x60 d**",
        "*a* *\x60code\x60*",
        "**bold \x60code\x60 more**",
        "\x60a*b*c\x60 and *x*",
        "\x60\x60a\x60b\x60\x60 and ~~\x60x\x60~~",
        "A \x60\\[x\\]\x60 span",
    ] {
        assert_eq!(rich_text(markdown), core(markdown), "{markdown:?}");
        let md = format!("{markdown}\n");
        assert_eq!(round_trip(&md), md);
    }
}

#[test]
fn reads_code_in_table_cells_with_an_escaped_pipe_as_a_pipe() {
    let markdown = "| a | b |\n| --- | --- |\n| ~~x~~ ~~\x60c\x60~~ | \x60p \\| q\x60 |\n";
    assert_eq!(
        rich_text(markdown),
        vec!["a|", "b|", "x|delete", " |", "c|delete+code", "p | q|code"]
    );
    assert_eq!(round_trip(markdown), markdown);
}

#[test]
fn keeps_the_marks_around_code_through_an_edit() {
    let exported = import_edit_export("*a* **b \x60c\x60 d** end\n", |cx: &mut Cx| {
        append_to_last_text(cx, "!")
    });
    assert_eq!(rich_text(&exported), core("*a* **b \x60c\x60 d** end!"));
}

fn rich_links(markdown: &str) -> Vec<(String, Vec<String>)> {
    let mut links: Vec<(String, Vec<String>)> = Vec::new();
    fn visit(node: &Value, link: Option<usize>, links: &mut Vec<(String, Vec<String>)>) {
        if ty(node) == "link" {
            links.push((node["url"].as_str().unwrap_or("").to_string(), Vec::new()));
            let index = links.len() - 1;
            for c in children(node) {
                visit(&c, Some(index), links);
            }
            return;
        }
        if ty(node) == "text"
            && let Some(i) = link
        {
            let code = node["format"].as_u64().unwrap_or(0) & 16 != 0;
            links[i].1.push(format!(
                "{}|{}",
                node["text"].as_str().unwrap_or(""),
                if code { "code" } else { "" }
            ));
        }
        for c in children(node) {
            visit(&c, link, links);
        }
    }
    visit(&state_json(markdown)["root"], None, &mut links);
    links
}

/// Code spans in link text.
#[test]
fn shows_a_refused_link_holding_code_whole_as_core_shows_it() {
    let markdown = "See [\x60x\x60](javascript:y) now";
    assert!(rich_links(markdown).is_empty());
    let plain = |runs: Vec<String>| {
        runs.iter()
            .map(|r| r.strip_suffix('|').unwrap_or(r).to_string())
            .collect::<String>()
    };
    assert!(rich_text(markdown).iter().all(|r| r.ends_with('|')));
    assert_eq!(plain(rich_text(markdown)), plain(core(markdown)));
    assert_eq!(plain(core(markdown)), "See [\x60x\x60](javascript:y) now");
}

#[test]
fn still_links_a_safe_destination_with_its_code_as_code() {
    assert_eq!(
        rich_links("See [\x60x\x60](https://example.com) now"),
        vec![(
            "https://example.com".to_string(),
            vec!["x|code".to_string()]
        )]
    );
}

type Target = (String, Option<String>);

fn targets_of(json: &Value) -> Vec<Target> {
    let mut out = Vec::new();
    fn visit(node: &Value, out: &mut Vec<Target>) {
        if ty(node) == "link" {
            out.push((
                node["url"].as_str().unwrap_or("").to_string(),
                node["title"].as_str().map(str::to_string),
            ));
        }
        for c in children(node) {
            visit(&c, out);
        }
    }
    visit(&json["root"], &mut out);
    out
}

fn rich_targets(markdown: &str) -> Vec<Target> {
    targets_of(&state_json(markdown))
}

fn core_targets(markdown: &str) -> Vec<String> {
    let mut out = Vec::new();
    fn visit(node: &Value, out: &mut Vec<String>) {
        if ty(node) == "link" || ty(node) == "image" {
            out.push(node["url"].as_str().unwrap_or("").to_string());
        }
        for c in children(node) {
            visit(&c, out);
        }
    }
    for n in core_inline(markdown) {
        visit(&n, &mut out);
    }
    out
}

fn edited_targets(markdown: &str) -> (String, Vec<Target>) {
    let exported = import_edit_export(&format!("{markdown} end\n"), |cx: &mut Cx| {
        append_to_last_text(cx, "!")
    });
    let targets = rich_targets(&exported);
    (exported, targets)
}

/// Backticks in a link destination or title are the link's.
#[test]
fn reads_with_the_destination_core_reads() {
    for markdown in [
        "[a](\x60x\x60)",
        "[a](https://e.com/\x60x\x60)",
        "[a](b \"\x60t\x60\")",
        "\x60c\x60 then [a](\x60x\x60)",
    ] {
        let urls: Vec<String> = rich_targets(markdown).into_iter().map(|(u, _)| u).collect();
        assert_eq!(urls, core_targets(markdown), "{markdown:?}");
    }
}

#[test]
fn keeps_a_title_holding_backticks_as_written() {
    assert_eq!(
        rich_targets("[a](b \"\x60t\x60\")"),
        vec![("b".to_string(), Some("\x60t\x60".to_string()))]
    );
}

#[test]
fn keeps_targets_through_an_edit_with_no_stand_in_left_behind() {
    for markdown in [
        "[a](\x60x\x60)",
        "[a](https://e.com/\x60x\x60)",
        "[a](<\x60x\x60>)",
        "![i](\x60x\x60)",
        "[a](b \"\x60t\x60\")",
    ] {
        let before = rich_targets(markdown);
        let (exported, targets) = edited_targets(markdown);
        assert!(!has_private_use(&exported), "{markdown:?}");
        assert_eq!(targets, before, "{markdown:?}");
    }
}

#[test]
fn leaves_no_stand_in_in_any_link_for_random_backticks_in_destinations_titles_and_text() {
    let mut random = Lcg(11);
    for _ in 0..200 {
        let destination = *random.pick(&[
            "\x60x\x60",
            "a\x60b\x60c",
            "https://e.com/\x60\x60y\x60\x60",
            "<\x60x\x60>",
            "\x60x\x60?q=\x60y\x60",
            "p",
        ]);
        let title = *random.pick(&["", " \"\x60t\x60\"", " \"a \x60b\x60 c\""]);
        let text = *random.pick(&["a", "\x60c\x60", "a \x60c\x60 b", "**\x60c\x60**"]);
        let lead = *random.pick(&["", "\x60z\x60 ", "~~s~~ "]);
        let tail = *random.pick(&["", " \x60w\x60"]);
        let markdown = format!("{lead}[{text}]({destination}{title}){tail}");
        assert!(!has_private_use(&to_state(&markdown)), "{markdown}");
        let (exported, _) = edited_targets(&markdown);
        assert!(!has_private_use(&exported), "{markdown}");
    }
}

/// A code span holding | outside a table.
#[test]
fn reads_the_marks_around_as_core_does() {
    for markdown in [
        "~~s~~ ~~\x60a|b\x60~~",
        "*e* **[\x60a|b\x60](https://example.com)**",
    ] {
        assert_eq!(rich_text(markdown), core(markdown), "{markdown:?}");
    }
}

#[test]
fn stays_code_in_link_text_after_an_earlier_code_span_on_the_line() {
    let markdown = "\x60x\x60 and [\x60a|b\x60](https://example.com)";
    assert_eq!(
        rich_links(markdown),
        vec![(
            "https://example.com".to_string(),
            vec!["a|b|code".to_string()]
        )]
    );
    assert_eq!(rich_text(markdown), core(markdown));
}

/// A link with backticks in its destination or title after a code-text link.
#[test]
fn keeps_both_links_through_an_edit() {
    let cases: [(&str, [Target; 2]); 3] = [
        (
            "[\x60a\x60](u) [b](\x60x\x60)",
            [("u".into(), None), ("\x60x\x60".into(), None)],
        ),
        (
            "[\x60a\x60](u) [b](https://e.com/\x60x\x60)",
            [("u".into(), None), ("https://e.com/\x60x\x60".into(), None)],
        ),
        (
            "[\x60a\x60](u) [b](c \"\x60t\x60\")",
            [("u".into(), None), ("c".into(), Some("\x60t\x60".into()))],
        ),
    ];
    for (markdown, expected) in cases {
        assert_eq!(rich_targets(markdown), expected.to_vec(), "{markdown:?}");
        let urls: Vec<String> = rich_targets(markdown).into_iter().map(|(u, _)| u).collect();
        assert_eq!(urls, core_targets(markdown));
        let (exported, targets) = edited_targets(markdown);
        assert!(!has_private_use(&exported));
        assert_eq!(targets, expected.to_vec());
    }
}

#[test]
fn loses_no_link_and_leaves_no_stand_in_for_random_code_text_links_before_backtick_targets() {
    let mut random = Lcg(23);
    for _ in 0..200 {
        let before = *random.pick(&[
            "[\x60a\x60](u)",
            "\x60c\x60 [\x60a\x60](u)",
            "[**\x60a\x60**](u)",
            "[x](u)",
        ]);
        let destination = *random.pick(&[
            "\x60x\x60",
            "p\x60y\x60q",
            "https://e.com/\x60\x60z\x60\x60",
            "p",
        ]);
        let title = *random.pick(&["", " \"\x60t\x60\"", " \"a \x60b\x60 c\""]);
        let tail = *random.pick(&["", " \x60w\x60"]);
        let markdown = format!("{before} and [b]({destination}{title}){tail}");
        let json = to_state(&markdown);
        assert!(!has_private_use(&json), "{markdown}");
        let parsed: Value = serde_json::from_str(&json).expect("JSON");
        let urls: Vec<String> = targets_of(&parsed).into_iter().map(|(u, _)| u).collect();
        assert_eq!(urls, core_targets(&markdown), "{markdown}");
        let (exported, targets) = edited_targets(&markdown);
        assert!(!has_private_use(&exported), "{markdown}");
        assert_eq!(targets, targets_of(&parsed), "{markdown}");
    }
}

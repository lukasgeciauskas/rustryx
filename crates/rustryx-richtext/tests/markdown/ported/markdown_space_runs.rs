//! Upstream: markdownSpaceRuns.test.ts. Upstream's CPU-time bounds are for
//! Node; a debug build is slower, so the bounds here are scaled.

use super::support::*;
use rustryx_richtext::lexical::Cx;
use rustryx_richtext::markdown::lexical_markdown::{ExportCx, MdNode, convert_to_markdown_string};
use rustryx_richtext::markdown::space_runs::convert_to_markdown_keeping_time_linear;
use rustryx_richtext::markdown::table::default_transformers;
use serde_json::Value;

fn edit_last(markdown: &str) -> String {
    import_edit_export(markdown, |cx: &mut Cx| {
        let last = cx
            .get_last_descendant(cx.get_root())
            .expect("No text to edit");
        let next = format!("{}x", cx.get_text_content(last));
        cx.set_text_content(last, &next);
    })
}

fn least_time(run: impl Fn()) -> f64 {
    run();
    (0..5)
        .map(|_| {
            let start = web_time::Instant::now();
            run();
            start.elapsed().as_secs_f64() * 1000.0
        })
        .fold(f64::INFINITY, f64::min)
}

/// runs of spaces inside text.
#[test]
fn keeps_each_space_through_an_edit() {
    let long = " ".repeat(70);
    let cases = [
        ("a     b\n".to_string(), "a     bx\n".to_string()),
        (format!("a{long}b\n"), format!("a{long}bx\n")),
        (format!("**a{long}b** c\n"), format!("**a{long}b** cx\n")),
        (format!("[a{long}b](u) c\n"), format!("[a{long}b](u) cx\n")),
        (
            "**a     b** c\n".to_string(),
            "**a     b** cx\n".to_string(),
        ),
        (
            "[a     b](u) c\n".to_string(),
            "[a     b](u) cx\n".to_string(),
        ),
        ("a\t\t b\n".to_string(), "a\t\t bx\n".to_string()),
        (
            "a\u{a0}\u{a0}b\n".to_string(),
            "a\u{a0}\u{a0}bx\n".to_string(),
        ),
        (
            "| h |\n| - |\n| a     b |\n".to_string(),
            "| h |\n| --- |\n| a     bx |\n".to_string(),
        ),
    ];
    for (markdown, expected) in cases {
        assert_eq!(edit_last(&markdown), expected, "{markdown:?}");
    }
}

#[test]
fn imports_edits_and_exports_with_a_40_kb_run_in_linear_time() {
    let run = " ".repeat(40_000);
    for markdown in [
        format!("a{run}b\nc\n"),
        format!("**a{run}b**\nc\n"),
        format!("[a{run}b](u)\nc\n"),
        format!("| h |\n| - |\n| a{run}b |\n"),
    ] {
        // Upstream: 100 ms under Node; scaled for a debug build.
        let ms = least_time(|| {
            edit_last(&markdown);
        });
        assert!(ms < 5000.0, "{ms} ms");
    }
}

fn links(markdown: &str) -> Vec<(String, Option<String>)> {
    let mut found = Vec::new();
    fn visit(node: &Value, found: &mut Vec<(String, Option<String>)>) {
        if ty(node) == "link" {
            found.push((
                node["url"].as_str().unwrap_or("").to_string(),
                node["title"].as_str().map(str::to_string),
            ));
        }
        for c in children(node) {
            visit(&c, found);
        }
    }
    visit(&state_json(markdown)["root"], &mut found);
    found
}

/// stand-ins never touch what the export writes besides text.
#[test]
fn keeps_a_private_use_character_through_an_edit() {
    let long = " ".repeat(70);
    for markdown in [
        format!("a{long}b [x](https://e.com/\u{e000}) c\n"),
        format!("a{long}b [x](https://e.com \"t\u{e000}\") c\n"),
        format!("| h |\n| - |\n| a{long}b [x](https://e.com/\u{e000}) |\n"),
    ] {
        let before = links(&markdown);
        assert_eq!(before.len(), 1, "{markdown:?}");
        assert_eq!(links(&edit_last(&markdown)), before, "{markdown:?}");
    }
}

#[test]
fn keeps_every_address_and_title_exact_when_they_hold_private_use_characters() {
    let mut random = Lcg(7085);
    let long = " ".repeat(70);
    for _ in 0..60 {
        let mut pu = || char::from_u32(0xe000 + (random.next() * 6.0).floor() as u32).unwrap();
        let url = format!("https://e.com/{}{}", pu(), pu());
        let title = format!("t{}", pu());
        let spaces = " ".repeat(64 + (random.next() * 8.0).floor() as usize);
        let markdown = format!("a{spaces}b [x]({url} \"{title}\") c{long}d\n");
        let before = links(&markdown);
        assert_eq!(before, vec![(url.clone(), Some(title.clone()))]);
        assert_eq!(links(&edit_last(&markdown)), before, "{markdown}");
    }
}

/// ordinary text exports as directly as before.
#[test]
fn exports_3000_paragraphs_with_double_spaces_at_the_direct_export_time() {
    let markdown: Vec<String> = (0..3000)
        .map(|i| format!("Word  {i}  more  words."))
        .collect();
    let e = import_with_plugins(&markdown.join("\n\n"), &[]);
    e.read(|cx| {
        let transformers = default_transformers();
        let mut direct = f64::INFINITY;
        let mut linear = f64::INFINITY;
        let time_direct = || {
            let start = web_time::Instant::now();
            convert_to_markdown_string(cx, &transformers, None, false);
            start.elapsed().as_secs_f64() * 1000.0
        };
        let time_linear = || {
            let start = web_time::Instant::now();
            let ecx = ExportCx::new(cx);
            convert_to_markdown_keeping_time_linear(
                &ecx,
                &transformers,
                MdNode::Node(cx.get_root()),
            );
            start.elapsed().as_secs_f64() * 1000.0
        };
        // The fastest of eight rounds after two warm-ups, in alternating order, so neither
        // export always runs on a warmer cache. The bound is loose on purpose: CI's shared
        // macOS runners swing by more than 2x between runs (this failed there twice with a
        // sound export, under "2x + 5 ms"), while what it guards against, an export that
        // grows quadratically with the space runs, is hundreds of times slower here.
        for round in 0..10 {
            let (d, l) = if round % 2 == 0 {
                let d = time_direct();
                (d, time_linear())
            } else {
                let l = time_linear();
                (time_direct(), l)
            };
            if round >= 2 {
                direct = direct.min(d);
                linear = linear.min(l);
            }
        }
        assert!(
            linear < direct * 4.0 + 25.0,
            "linear {linear} ms, direct {direct} ms"
        );
    });
}

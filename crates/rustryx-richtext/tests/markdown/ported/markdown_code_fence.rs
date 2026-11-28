//! Upstream: markdownCodeFence.test.ts.

use super::support::*;
use rustryx_richtext::lexical::{Cx, NodeKey, NodeType};
use serde_json::{Value, json};

fn blocks(markdown: &str) -> Vec<Value> {
    root_children(markdown)
        .iter()
        .map(|node| {
            if ty(node) == "code" {
                json!({"language": node["language"], "code": text_with_breaks(node)})
            } else {
                Value::from(ty(node))
            }
        })
        .collect()
}

fn core(markdown: &str) -> Vec<Value> {
    core_blocks(markdown)
        .iter()
        .map(|node| {
            if ty(node) == "code" {
                json!({"language": node["lang"], "code": node["value"]})
            } else {
                Value::from(ty(node))
            }
        })
        .collect()
}

fn edit_code(markdown: &str, edit: impl FnOnce(&mut Cx, NodeKey) + 'static) -> String {
    import_edit_export(markdown, move |cx| {
        let code = cx.get_first_child(cx.get_root()).expect("a block");
        assert_eq!(cx.node(code).node_type(), NodeType::Code, "No code block");
        edit(cx, code);
    })
}

fn set_code(text: &'static str) -> impl FnOnce(&mut Cx, NodeKey) {
    move |cx, code| {
        let first = cx.get_first_child(code).expect("No code text");
        cx.set_text_content(first, text);
    }
}

const FENCES: [&str; 2] = ["~~~", "\x60\x60\x60"];

/// Tilde and backtick fences (CommonMark 0.31 §4.5).
#[test]
fn reads_with_the_language_and_code_core_reads_and_round_trips_it() {
    for fence in FENCES {
        for markdown in [
            format!("{fence} js\nx\n{fence}\n"),
            format!("{fence}python title=\"a.py\"\nx = 1\n{fence}\n"),
            format!("{fence} {{.haskell .numberLines}}\nmain = pure ()\n{fence}\n"),
            format!("{fence}c++\nint x;\n{fence}\n"),
            format!("{fence}\nplain\n{fence}\n"),
        ] {
            assert_eq!(blocks(&markdown), core(&markdown), "{markdown:?}");
            assert_eq!(round_trip(&markdown), markdown);
        }
    }
}

#[test]
fn keeps_the_info_string_through_an_edit() {
    for fence in FENCES {
        let edited = edit_code(
            &format!("{fence}python title=\"a.py\"\nx = 1\n{fence}\n"),
            set_code("x = 2"),
        );
        assert_eq!(
            edited,
            format!("{fence}python title=\"a.py\"\nx = 2\n{fence}\n")
        );
        assert_eq!(blocks(&edited), core(&edited));
    }
}

#[test]
fn writes_a_changed_language_first_before_the_rest_of_the_info_string() {
    for fence in FENCES {
        let edited = edit_code(
            &format!("{fence}python title=\"a.py\"\nx = 1\n{fence}\n"),
            |cx, code| {
                cx.code_set_language(code, Some("ruby"));
            },
        );
        assert_eq!(
            edited,
            format!("{fence}ruby title=\"a.py\"\nx = 1\n{fence}\n")
        );
    }
}

/// Fenced code lines.
#[test]
fn keeps_every_line_as_core_reads_it_and_round_trips_it() {
    for fence in FENCES {
        for markdown in [
            format!("{fence}python\n    indented = 1\nx = 2\n{fence}\n"),
            format!("{fence}\n single\nnext\n{fence}\n"),
            format!("{fence}\n\nafter a blank line\n{fence}\n"),
            format!("{fence}\nbefore a blank line\n\n{fence}\n"),
            format!("{fence}\n  only line\n{fence}\n"),
        ] {
            assert_eq!(blocks(&markdown), core(&markdown), "{markdown:?}");
            assert_eq!(round_trip(&markdown), markdown);
        }
    }
}

#[test]
fn keeps_the_first_line_indented_through_an_edit() {
    for fence in FENCES {
        let edited = edit_code(
            &format!("{fence}python\n    indented = 1\nx = 2\n{fence}\n"),
            |cx, code| {
                let text = cx.get_first_child(code).expect("No code text");
                let next = cx.get_text_content(text).replace("x = 2", "x = 3");
                cx.set_text_content(text, &next);
            },
        );
        assert_eq!(
            edited,
            format!("{fence}python\n    indented = 1\nx = 3\n{fence}\n")
        );
    }
}

#[test]
fn keeps_a_longer_fence_through_an_edit() {
    for fence in FENCES {
        let long = fence[..1].repeat(5);
        let edited = edit_code(&format!("{long}\nx\n{long}\n"), set_code("y"));
        assert_eq!(edited, format!("{long}\ny\n{long}\n"));
    }
}

/// Fence info after a space.
#[test]
fn reads_the_language_after_the_space_and_keeps_the_info_as_written_through_an_edit() {
    for fence in FENCES {
        let markdown = format!("{fence} js\nx = 1\n{fence}\n");
        assert_eq!(
            blocks(&markdown),
            vec![json!({"language": "js", "code": "x = 1"})]
        );
        assert_eq!(blocks(&markdown), core(&markdown));
        assert_eq!(
            edit_code(&markdown, set_code("x = 2")),
            format!("{fence} js\nx = 2\n{fence}\n")
        );
        assert_eq!(
            edit_code(&markdown, |cx, code| cx
                .code_set_language(code, Some("ruby"))),
            format!("{fence}ruby\nx = 1\n{fence}\n")
        );
    }
}

/// Tilde code fences.
#[test]
fn reads_tilde_fences_as_core_does_and_round_trips_them() {
    for markdown in [
        "~~~~\n~~~\ninner\n~~~\n~~~~\n",
        "~~~\n\x60\x60\x60\nbackticks\n\x60\x60\x60\n~~~\n",
        "Before\n\n~~~js\nx();\n~~~\n\nAfter\n",
    ] {
        assert_eq!(blocks(markdown), core(markdown), "{markdown:?}");
        assert_eq!(round_trip(markdown), markdown);
    }
}

#[test]
fn runs_the_unclosed_tilde_block_to_the_end_of_the_document_as_core_does() {
    for markdown in ["~~~\nopen\ncode\n", "~~~\nopen\ncode"] {
        assert_eq!(blocks(markdown), core(markdown), "{markdown:?}");
    }
}

#[test]
fn exports_an_edited_tilde_block_with_tildes_longer_than_any_tilde_fence_in_its_code() {
    let edited = edit_code("~~~ts\nconst a = 1;\n~~~\n", set_code("~~~"));
    assert_eq!(edited, "~~~~ts\n~~~\n~~~~\n");
    assert_eq!(
        blocks(&edited),
        vec![json!({"language": "ts", "code": "~~~"})]
    );
}

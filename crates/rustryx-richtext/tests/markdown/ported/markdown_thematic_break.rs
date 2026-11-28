//! Upstream: markdownThematicBreak.test.tsx. Its "draws a rule in the editor
//! and in RichTextView" case belongs to the surface's tests.

use super::support::*;
use rustryx_richtext::lexical::Cx;

fn paragraph_texts(markdown: &str) -> Vec<String> {
    root_children(markdown)
        .iter()
        .filter(|n| ty(n) == "paragraph")
        .map(|n| {
            children(n)
                .iter()
                .map(|c| c["text"].as_str().unwrap_or("").to_string())
                .collect()
        })
        .collect()
}

fn block_types(markdown: &str) -> Vec<String> {
    root_children(markdown)
        .iter()
        .map(|n| ty(n).to_string())
        .collect()
}

/// thematic breaks (spec:AST-061 FR5).
#[test]
fn imports_every_commonmark_thematic_break_as_a_horizontal_rule() {
    for line in [
        "---", "***", "___", "- - -", "* * *", "_ _ _", "   ----", "***   ",
    ] {
        assert_eq!(
            block_types(&format!("Before\n\n{line}\n\nAfter")),
            vec!["paragraph", "horizontalrule", "paragraph"],
            "{line:?}"
        );
    }
}

#[test]
fn leaves_lines_that_are_not_thematic_breaks_as_text() {
    for line in ["--", "-*-", "--- x", "    ---"] {
        assert!(
            !block_types(&format!("Before\n\n{line}\n\nAfter"))
                .iter()
                .any(|t| t == "horizontalrule"),
            "{line:?}"
        );
    }
}

#[test]
fn keeps_a_dash_line_under_a_paragraph_line_as_literal_text_in_that_paragraph() {
    for (markdown, text) in [
        ("Title\n---\n\nAfter", "Title ---"),
        ("  Title\n   ---  \n\nAfter", "Title ---"),
        ("Title\n===\n\nAfter", "Title ==="),
    ] {
        assert_eq!(
            block_types(markdown),
            vec!["paragraph", "paragraph"],
            "{markdown:?}"
        );
        assert_eq!(paragraph_texts(markdown)[0].trim(), text, "{markdown:?}");
    }
    assert_eq!(
        paragraph_texts("A\n---\n\nB\n---\n"),
        vec!["A ---", "B ---"]
    );
}

#[test]
fn breaks_after_a_blank_line_a_heading_a_list_a_quote_or_with_spaced_dashes() {
    for markdown in [
        "Title\n\n---\n\nAfter",
        "# Heading\n---\n\nAfter",
        "> Quote\n---\n\nAfter",
        "Title\n- - -\n\nAfter",
    ] {
        assert!(
            block_types(markdown).iter().any(|t| t == "horizontalrule"),
            "{markdown:?}"
        );
    }
    assert_eq!(
        block_types("- item\n---\n\nAfter"),
        vec!["list", "horizontalrule", "paragraph"]
    );
}

#[test]
fn keeps_an_underlined_paragraph_exact_and_keeps_its_dashes_when_edited() {
    let markdown = "Title\n---\n\nAfter\n";
    assert_eq!(round_trip(markdown), markdown);
    let edit = |needle: &'static str, suffix: &'static str| {
        edit_and_export(markdown, move |cx: &mut Cx| {
            if let Some(node) = cx
                .get_all_text_nodes(cx.get_root())
                .into_iter()
                .find(|t| cx.get_text_content(*t).starts_with(needle))
            {
                let next = format!("{}{suffix}", cx.get_text_content(node));
                cx.set_text_content(node, &next);
            }
        })
    };
    assert_eq!(edit("After", " more"), "Title\n---\n\nAfter more\n");
    assert!(edit("Title", "!").contains("---"));
    assert!(
        !block_types(&edit("Title", "!"))
            .iter()
            .any(|t| t == "horizontalrule")
    );
}

#[test]
fn keeps_an_imported_rule_as_written_and_writes_a_new_rule_as_dashes() {
    assert_eq!(
        round_trip("Before\n\n* * *\n\nAfter"),
        "Before\n\n* * *\n\nAfter"
    );
    let markdown = edit_and_export("Before\n\nAfter", |cx: &mut Cx| {
        let first = cx.get_first_child(cx.get_root()).expect("a block");
        let rule = cx.create_horizontal_rule_node();
        cx.insert_after(first, rule);
    });
    assert_eq!(markdown, "Before\n\n---\n\nAfter");
    assert_eq!(
        block_types(&markdown),
        vec!["paragraph", "horizontalrule", "paragraph"]
    );
}

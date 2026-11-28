//! Upstream: markdownIndentedFences.test.ts.

use super::support::*;

fn rich_code(markdown: &str) -> Vec<String> {
    root_children(markdown)
        .iter()
        .filter(|n| ty(n) == "code")
        .map(text_with_breaks)
        .collect()
}

fn core_code(markdown: &str) -> Vec<String> {
    core_blocks(markdown)
        .iter()
        .filter(|n| ty(n) == "code")
        .map(|n| n["value"].as_str().unwrap_or("").to_string())
        .collect()
}

/// an indented code fence reads as core reads it.
#[test]
fn imports_with_the_code_core_reads() {
    let cases: [(&str, &[&str]); 5] = [
        ("  \x60\x60\x60js\n  x\n    y\n  \x60\x60\x60", &["x\n  y"]),
        (" \x60\x60\x60\na\n \x60\x60\x60", &["a"]),
        ("   ~~~\n   b\n   ~~~", &["b"]),
        ("\x60\x60\x60\ncode\n  \x60\x60\x60\nafter", &["code"]),
        ("Text\n \x60\x60\x60\n code\n \x60\x60\x60", &["code"]),
    ];
    for (markdown, expected) in cases {
        assert_eq!(rich_code(markdown), expected, "{markdown:?}");
        assert_eq!(core_code(markdown), expected, "{markdown:?}");
    }
}

#[test]
fn reads_a_fence_indented_four_spaces_as_no_fence_as_core_does() {
    let markdown = "    \x60\x60\x60\n    x\n    \x60\x60\x60";
    assert!(rich_code(markdown).is_empty());
    assert!(core_code(markdown).is_empty());
}

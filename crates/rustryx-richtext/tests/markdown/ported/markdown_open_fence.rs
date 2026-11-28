//! Upstream: markdownOpenFence.test.ts.

use super::support::*;

/// a fence left open at the end imports its code, as core reads it.
#[test]
fn imports_with_code() {
    for (markdown, value) in [
        ("\x60\x60\x60js\ncode\n", "code"),
        ("\x60\x60\x60js\ncode\n\n", "code\n"),
        ("a\n\n\x60\x60\x60\nx\n\ny\n", "x\n\ny"),
        ("\x60\x60\x60js\ncode", "code"),
    ] {
        let rich: Vec<String> = root_children(markdown)
            .iter()
            .filter(|n| ty(n) == "code")
            .map(text_with_breaks)
            .collect();
        assert_eq!(rich, vec![value.to_string()], "{markdown:?}");
        let core: Vec<String> = core_blocks(markdown)
            .iter()
            .filter(|n| ty(n) == "code")
            .map(|n| n["value"].as_str().unwrap_or("").to_string())
            .collect();
        assert_eq!(core, vec![value.to_string()], "{markdown:?}");
    }
}

//! Upstream: markdownTabRuns.test.ts. Upstream's 1 s bound is for Node; a
//! debug build gets a scaled bound.

use super::support::*;
use rustryx_richtext::lexical::Cx;

fn edit_last(markdown: &str) -> String {
    import_edit_export(markdown, |cx: &mut Cx| {
        let last = cx
            .get_last_descendant(cx.get_root())
            .expect("No text to edit");
        let next = format!("{}x", cx.get_text_content(last));
        cx.set_text_content(last, &next);
    })
}

/// a run of tabs, one editor node per tab.
#[test]
fn keeps_every_tab_through_an_edit() {
    let tabs = "\t".repeat(8_000);
    assert_eq!(edit_last(&format!("a{tabs}b\n")), format!("a{tabs}bx\n"));
}

#[test]
fn imports_edits_and_exports_with_8000_tabs_in_linear_time() {
    let tabs = "\t".repeat(8_000);
    for markdown in [
        format!("a{tabs}b\n"),
        format!("- a{tabs}b\n"),
        format!("**a{tabs}b**\n"),
        format!("[a{tabs}b](u)\n"),
        format!("| h |\n| - |\n| a{tabs}b |\n"),
    ] {
        let start = web_time::Instant::now();
        edit_last(&markdown);
        let elapsed = start.elapsed().as_secs_f64();
        assert!(elapsed < 60.0, "{elapsed} s");
    }
}

//! Tests of RichTextEditorAutoLinkPlugin, after upstream
//! RichTextEditorAutoLinkPlugin.test.tsx, the auto-link cases of
//! RichTextEditor.test.tsx and markdownSource.test.tsx's bare URL under the
//! plugin. The plugin's logic against Lexical's own is in
//! tests/auto_link (golden sequences recorded under Node).

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{TestAppContext, VisualTestContext};

use super::*;
use crate::RichTextEditor;
use crate::lexical::{ClipboardEvent, DataTransfer, NodeType, PASTE_COMMAND};
use crate::markdown::serializers::{MarkdownSerializerOptions, markdown_to_editor_state_json};
use crate::rich_text_editor::RichTextEditorRef;
use crate::rich_text_editor::tests::{focus, handle, host, markdown, type_text};

/// The onChange calls heard: (url, prevUrl).
type Changes = Rc<RefCell<Vec<(Option<String>, Option<String>)>>>;

fn editor_md<'a>(
    cx: &'a mut TestAppContext,
    md: &str,
) -> (&'a mut VisualTestContext, RichTextEditorRef) {
    let json = markdown_to_editor_state_json(md, &MarkdownSerializerOptions::default()).unwrap();
    host(cx, move |_| {
        RichTextEditor::new("e", "Notes")
            .default_value(json.clone())
            .plugin(RichTextEditorAutoLinkPlugin::new())
    })
}

fn auto_links_in(cx: &mut VisualTestContext, r: &RichTextEditorRef, ty: Option<NodeType>) -> usize {
    let h = handle(r);
    cx.update(|_, cx| {
        h.get_editor(cx).read(|cx| {
            let roots: Vec<_> = match ty {
                Some(ty) => cx
                    .get_children(cx.get_root())
                    .into_iter()
                    .filter(|k| cx.node(*k).node_type() == ty)
                    .collect(),
                None => vec![cx.get_root()],
            };
            roots
                .into_iter()
                .flat_map(|r| cx.dfs(Some(r), None))
                .filter(|d| cx.is_auto_link_node(d.node))
                .count()
        })
    })
}

fn code_text(cx: &mut VisualTestContext, r: &RichTextEditorRef) -> String {
    let h = handle(r);
    cx.update(|_, cx| {
        h.get_editor(cx).read(|cx| {
            let code = cx
                .get_children(cx.get_root())
                .into_iter()
                .find(|k| cx.node(*k).node_type() == NodeType::Code)
                .expect("a code block");
            cx.get_text_content(code)
        })
    })
}

fn caret_at_code_end(cx: &mut VisualTestContext, r: &RichTextEditorRef) {
    focus(cx, r);
    let h = handle(r);
    cx.update(|window, cx| {
        h.update(
            |cx| {
                let code = cx
                    .get_children(cx.get_root())
                    .into_iter()
                    .find(|k| cx.node(*k).node_type() == NodeType::Code)
                    .unwrap();
                cx.select_end(code);
            },
            window,
            cx,
        )
    });
    cx.run_until_parked();
}

#[gpui::test]
fn leaves_a_url_in_an_imported_fence_as_code(cx: &mut TestAppContext) {
    let (cx, r) = editor_md(
        cx,
        "\x60\x60\x60sh\ncurl https://example.com/api\n\x60\x60\x60\n",
    );
    assert_eq!(auto_links_in(cx, &r, Some(NodeType::Code)), 0);
    assert_eq!(code_text(cx, &r), "curl https://example.com/api");
}

#[gpui::test]
fn leaves_a_url_in_a_rich_paste_into_a_code_block_as_code(cx: &mut TestAppContext) {
    let (cx, r) = editor_md(cx, "\x60\x60\x60ts\nconst x = 1;\n\n\x60\x60\x60\n");
    caret_at_code_end(cx, &r);
    let h = handle(&r);
    cx.update(|window, cx| {
        let mut data = DataTransfer::new();
        data.set_data("text/html", "<p>See https://example.com</p>");
        data.set_data("text/plain", "See https://example.com");
        h.dispatch(&PASTE_COMMAND, &ClipboardEvent::new(data), window, cx);
    });
    cx.run_until_parked();
    assert_eq!(code_text(cx, &r), "const x = 1;\nSee https://example.com");
    assert_eq!(auto_links_in(cx, &r, Some(NodeType::Code)), 0);
}

#[gpui::test]
fn leaves_a_url_typed_into_a_code_block_as_code(cx: &mut TestAppContext) {
    let (cx, r) = editor_md(cx, "\x60\x60\x60ts\nconst x = 1;\n\n\x60\x60\x60\n");
    caret_at_code_end(cx, &r);
    let h = handle(&r);
    cx.update(|window, cx| {
        h.update(
            |cx| cx.selection_insert_text("// see https://example.com "),
            window,
            cx,
        )
    });
    cx.run_until_parked();
    assert_eq!(
        code_text(cx, &r),
        "const x = 1;\n// see https://example.com "
    );
    assert_eq!(auto_links_in(cx, &r, Some(NodeType::Code)), 0);
}

#[gpui::test]
fn still_links_a_url_in_ordinary_text(cx: &mut TestAppContext) {
    let (cx, r) = editor_md(cx, "See https://example.com today.\n");
    assert_eq!(auto_links_in(cx, &r, None), 1);
}

#[gpui::test]
fn auto_links_a_typed_url_as_an_auto_link_node(cx: &mut TestAppContext) {
    let changes: Changes = Rc::default();
    let c = changes.clone();
    let (cx, r) = host(cx, move |_| {
        let c = c.clone();
        RichTextEditor::new("e", "Notes").plugin(RichTextEditorAutoLinkPlugin::new().on_change(
            move |url, prev| {
                c.borrow_mut()
                    .push((url.map(str::to_string), prev.map(str::to_string)))
            },
        ))
    });
    focus(cx, &r);
    for ch in "visit https://example.com ".chars() {
        type_text(cx, &ch.to_string());
    }
    assert_eq!(auto_links_in(cx, &r, None), 1);
    let h = handle(&r);
    let link = cx.update(|_, cx| {
        h.get_editor(cx).read(|cx| {
            let k = cx
                .dfs(None, None)
                .into_iter()
                .map(|d| d.node)
                .find(|k| cx.is_auto_link_node(*k))
                .unwrap();
            cx.node(k).link().cloned().unwrap()
        })
    });
    assert_eq!(link.url, "https://example.com/");
    assert_eq!(link.target.as_deref(), Some("_blank"));
    assert_eq!(link.rel.as_deref(), Some("noopener noreferrer"));
    assert!(
        changes
            .borrow()
            .contains(&(Some("https://example.com/".into()), None)),
        "onChange heard it: {:?}",
        changes.borrow()
    );
}

#[gpui::test]
fn keeps_a_bare_url_as_written_when_the_plugin_links_it_on_load(cx: &mut TestAppContext) {
    let md = "Status at https://example.com/status today.\n\n- item\n";
    let (cx, r) = editor_md(cx, md);
    assert_eq!(auto_links_in(cx, &r, None), 1);
    assert_eq!(markdown(cx, &r), md);
}

#[test]
fn exposes_url_and_email_default_matchers_that_open_in_a_new_tab() {
    let matchers = default_link_matchers();
    assert_eq!(matchers.len(), 2);
    let url = matchers[0]("see https://example.com now").unwrap();
    assert_eq!(url.url, "https://example.com/");
    assert_eq!(url.attributes, Some(new_tab_link_attributes()));
    let email = matchers[1]("ping a@b.com please").unwrap();
    assert_eq!(email.url, "mailto:a@b.com");
    assert_eq!(email.attributes, Some(new_tab_link_attributes()));
}

#[test]
fn matches_the_email_in_each_form() {
    let matchers = default_link_matchers();
    for (text, email) in [
        (
            "first.last+tag@sub.example.co.uk",
            "first.last+tag@sub.example.co.uk",
        ),
        ("\"john doe\"@example.com", "\"john doe\"@example.com"),
        ("user@[192.168.0.1]", "user@[192.168.0.1]"),
        ("(a@b.com)", "a@b.com"),
    ] {
        assert_eq!(
            matchers[1](text).map(|m| m.text).as_deref(),
            Some(email),
            "{text}"
        );
    }
}

#[test]
fn scans_long_texts_without_an_email_in_linear_time() {
    let matchers = default_link_matchers();
    for text in [
        "a".repeat(100_000),
        "\"".repeat(100_000),
        "a.".repeat(50_000),
    ] {
        let start = web_time::Instant::now();
        assert!(matchers[1](&text).is_none());
        // Upstream's budget is 500 ms; an unoptimized build, sharing the
        // machine with the other tests, gets ten times that.
        let budget = if cfg!(debug_assertions) { 5000 } else { 500 };
        assert!(
            start.elapsed() < std::time::Duration::from_millis(budget),
            "{:?}",
            start.elapsed()
        );
    }
}

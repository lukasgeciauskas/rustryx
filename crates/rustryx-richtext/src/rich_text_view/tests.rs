//! Tests of RichTextView, numbered after upstream RichTextEditor.test.tsx's
//! RichTextView cases.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    Context, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window, div, px,
};

use super::*;
use crate::rich_text_editor::tests::{HELLO_STATE, setup};
use crate::surface::{Block, ListKind};

struct ViewHost(Rc<dyn Fn() -> RichTextView>);

impl Render for ViewHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().p(px(20.)).w(px(640.)).child((self.0)())
    }
}

fn json_of(md: &str) -> String {
    crate::markdown::serializers::markdown_to_editor_state_json(
        md,
        &crate::markdown::serializers::MarkdownSerializerOptions::default(),
    )
    .unwrap()
}

#[gpui::test]
fn renders_serialized_content_read_only_and_follows_value_changes(cx: &mut TestAppContext) {
    setup(cx);
    let value = Rc::new(RefCell::new(HELLO_STATE.to_string()));
    let v = value.clone();
    let (_, cx) = cx.add_window_view(move |_, _| {
        let v = v.clone();
        ViewHost(Rc::new(move || RichTextView::new("v", v.borrow().clone())))
    });
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("v-document-block-0").is_some(),
        "the document is drawn"
    );
    *value.borrow_mut() = json_of("# Changed\n\nMore\n");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("v-document-block-1").is_some(),
        "the new value's two blocks are drawn"
    );
}

#[gpui::test]
fn does_not_throw_on_malformed_json_and_reports_each_failure_once(cx: &mut TestAppContext) {
    setup(cx);
    let errors: Rc<RefCell<Vec<String>>> = Rc::default();
    let value = Rc::new(RefCell::new("{not json".to_string()));
    let (e, v) = (errors.clone(), value.clone());
    let (_, cx) = cx.add_window_view(move |_, _| {
        let (e, v) = (e.clone(), v.clone());
        ViewHost(Rc::new(move || {
            let e = e.clone();
            RichTextView::new("v", v.borrow().clone())
                .on_parse_error(move |err, _, _| e.borrow_mut().push(err.to_string()))
                .error_fallback(
                    div()
                        .debug_selector(|| "fallback".into())
                        .child("Unavailable"),
                )
        }))
    });
    cx.run_until_parked();
    assert_eq!(errors.borrow().len(), 1);
    assert!(cx.debug_bounds("fallback").is_some());
    // A re-render with the same value reports nothing more.
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(errors.borrow().len(), 1);
    // A valid value recovers.
    *value.borrow_mut() = HELLO_STATE.to_string();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(cx.debug_bounds("fallback").is_none());
    assert!(cx.debug_bounds("v-document-block-0").is_some());
}

#[gpui::test]
fn renders_nothing_on_malformed_json_with_no_fallback(cx: &mut TestAppContext) {
    setup(cx);
    let (_, cx) = cx.add_window_view(|_, _| ViewHost(Rc::new(|| RichTextView::new("v", "[]"))));
    cx.run_until_parked();
    assert!(cx.debug_bounds("v-document-block-0").is_none());
}

/// The display tree of a value, as the view reconciles it.
fn document_of(md: &str) -> crate::surface::Document {
    let editor = create_view_editor("t", &[]);
    let state = editor.parse_editor_state_str(&json_of(md)).unwrap();
    editor.set_editor_state(state, None);
    let options = ReconcileOptions {
        disabled_links: false,
        code_languages: Rc::from(Vec::new()),
        decorate: None,
    };
    let r = crate::editor::reconcile(&editor, &options, &Default::default());
    (*r.document).clone()
}

#[test]
fn renders_bullet_numbered_and_nested_lists_with_their_markers() {
    let doc = document_of("- a\n  - b\n\n1. one\n");
    match &doc.blocks[0] {
        Block::List(list) => {
            assert_eq!(list.kind, ListKind::Bullet);
            assert!(
                matches!(list.items[0].blocks.last(), Some(Block::List(nested)) if nested.kind == ListKind::Bullet),
                "the nested list hangs from its item"
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(&doc.blocks[1], Block::List(l) if l.kind == ListKind::Number));
}

#[test]
fn draws_a_rule_and_table_header_and_body_cells() {
    let doc = document_of("| A | B |\n| :-- | --: |\n| 1 | 2 |\n\n---\n");
    match &doc.blocks[0] {
        Block::Table(t) => {
            assert!(
                t.rows[0].cells.iter().all(|c| c.header),
                "the first row is the header (th)"
            );
            assert!(
                t.rows[1].cells.iter().all(|c| !c.header),
                "the body cells are td"
            );
            assert_eq!(
                t.align,
                vec![
                    crate::surface::CellAlign::Start,
                    crate::surface::CellAlign::End
                ]
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(
        matches!(doc.blocks[1], Block::Rule(_)),
        "a thematic break draws a rule"
    );
}

#[test]
fn draws_task_items_with_their_checkbox_state() {
    let doc = document_of("- [ ] open\n- [x] done\n");
    match &doc.blocks[0] {
        Block::List(list) => {
            assert_eq!(list.items[0].checked, Some(false));
            assert_eq!(list.items[1].checked, Some(true));
        }
        other => panic!("{other:?}"),
    }
}

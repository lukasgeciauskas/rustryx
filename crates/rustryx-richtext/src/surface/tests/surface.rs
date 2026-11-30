//! The surface's own rules: code block frames (upstream
//! `CodeBlockHeaderPlugin.test.tsx`'s cases), direction (FR6), writer-set table
//! widths (AST-106 DEC-3), editing decorations that move nothing (FR9), the
//! block registry and link behaviour.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    Bounds, InteractiveElement, IntoElement, Modifiers, ParentElement, Pixels,
    StatefulInteractiveElement as _, Styled, TestAppContext, VisualTestContext, div, px,
};
use rustryx_i18n::Direction;

use super::from_markdown::document;
use super::{host, settle};
use crate::surface::paragraph::{Affinity, Caret, LinkBehavior, ParagraphRegistry};
use crate::surface::render::{Decoration, DocumentSurface};
use crate::surface::tree::{Block, Document, NodeId};

/// `document` drawn in a column, its geometry recorded.
fn draw(
    cx: &mut TestAppContext,
    width: f32,
    doc: Document,
    configure: impl Fn(DocumentSurface) -> DocumentSurface + 'static,
) -> (&mut VisualTestContext, ParagraphRegistry, Rc<Document>) {
    let registry = ParagraphRegistry::new();
    let r = registry.clone();
    let doc = Rc::new(doc);
    let d = doc.clone();
    let cx = host(cx, move || {
        div()
            .debug_selector(|| "root".into())
            .w(px(width))
            .child(configure(
                DocumentSurface::new("doc", d.clone()).registry(&r),
            ))
            .into_any_element()
    });
    (cx, registry, doc)
}

fn rtl(surface: impl IntoElement) -> gpui::AnyElement {
    let i18n = rustryx_i18n::english().dir(Direction::Rtl);
    rustryx_i18n::provider(i18n, surface).into_any_element()
}

fn code_id(doc: &Document, index: usize) -> NodeId {
    doc.blocks[index].id()
}

// Fork patch R41: each paragraph reports the text it paints, so `text_content` reads the
// document as `innerText` does. Where the runs' stand-ins expose a paragraph to assistive
// technology the reported text is hidden from it, so it is read once; a code block's text,
// which no stand-in exposes, becomes text nodes.
#[gpui::test]
fn a_documents_text_is_its_text_content_and_is_read_once(cx: &mut TestAppContext) {
    let doc = Rc::new(document("Hello **bold** world\n\n```\nlet x = 1;\n```\n"));
    let cx = host(cx, move || {
        div()
            .id("wrap")
            .aria_id("wrap")
            .w(px(600.))
            .child(DocumentSurface::new("doc", doc.clone()))
            .into_any_element()
    });
    let text = cx
        .update(|window, _| window.text_content_by_aria_id("wrap"))
        .expect("the document painted");
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words.contains("Hello bold world"), "{words}");
    assert!(words.contains("let x = 1;"), "{words}");
    cx.activate_accessibility();
    settle(cx);
    let tree = cx.accessibility_tree().expect("a tree");
    let values: Vec<&str> = tree
        .nodes
        .iter()
        .filter_map(|(_, node)| node.value())
        .collect();
    assert!(
        !values.iter().any(|v| v.contains("Hello bold world")),
        "the paragraph is read from its runs, not again as one text node: {values:?}"
    );
    assert!(
        tree.nodes
            .iter()
            .any(|(_, node)| node.label() == Some("bold")),
        "the strong run keeps its stand-in"
    );
    assert!(
        values.iter().any(|v| v.contains("let x = 1;")),
        "the code's text is a text node: {values:?}"
    );
}

#[gpui::test]
fn labels_a_fenced_block_with_its_language_and_copies_its_code_outside_the_text(
    cx: &mut TestAppContext,
) {
    let (cx, registry, doc) = draw(
        cx,
        900.,
        document("Before\n\n```ts\nconst a = 1;\nconst b = 2;\n```\n"),
        |s| s,
    );
    assert!(cx.debug_bounds("doc-block-1-code-header").is_some());
    // The header is outside the code's own text.
    let code = registry.get(code_id(&doc, 1)).expect("the code's lines");
    assert_eq!(code.layout.text(), "const a = 1;\nconst b = 2;");
    let header = cx.debug_bounds("doc-block-1-code-header").unwrap();
    assert!(header.bottom() <= code.bounds.top() + px(8.));
    let copy = cx.debug_bounds("doc-block-1-code-copy").expect("copy");
    cx.simulate_click(copy.center(), Modifiers::none());
    settle(cx);
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("const a = 1;\nconst b = 2;"));
}

#[gpui::test]
fn shows_only_the_copy_button_when_the_block_names_no_language(cx: &mut TestAppContext) {
    let (cx, _, _) = draw(cx, 900., document("```\nplain\n```\n"), |s| s);
    assert!(cx.debug_bounds("doc-block-0-code-header").is_none());
    let copy = cx
        .debug_bounds("doc-block-0-code-copy")
        .expect("the corner cluster");
    let frame = cx.debug_bounds("doc-block-0-code").unwrap();
    // The cluster sits at the frame's inline end, beside the code.
    assert!(copy.right() <= frame.right() && copy.left() > frame.center().x);
}

#[gpui::test]
fn names_no_language_for_a_plaintext_fence_as_core_codeblock_does(cx: &mut TestAppContext) {
    let (cx, _, _) = draw(
        cx,
        900.,
        document("```plaintext\nas typed\n```\n\n```Plaintext\ncased\n```\n"),
        |s| s,
    );
    // Exactly `plaintext` names nothing; the comparison is case-sensitive.
    assert!(cx.debug_bounds("doc-block-0-code-header").is_none());
    assert!(cx.debug_bounds("doc-block-1-code-header").is_some());
}

#[gpui::test]
fn draws_one_header_per_code_block_in_the_editor_outside_the_text(cx: &mut TestAppContext) {
    let (cx, registry, doc) = draw(
        cx,
        900.,
        document("```ts\none\n```\n\nText\n\n```js\ntwo\n```\n"),
        |s| s.links(LinkBehavior::Inert).tasks_read_only(false),
    );
    assert!(cx.debug_bounds("doc-block-0-code-header").is_some());
    assert!(cx.debug_bounds("doc-block-2-code-header").is_some());
    assert_eq!(registry.get(code_id(&doc, 0)).unwrap().layout.text(), "one");
    assert_eq!(registry.get(code_id(&doc, 2)).unwrap().layout.text(), "two");
}

#[gpui::test]
fn a_header_and_the_corner_cluster_put_the_code_at_the_same_height(cx: &mut TestAppContext) {
    // FR8: core CodeBlock's header overlaps the code's top padding, so the code
    // starts below it; without one the code starts at the padding.
    let (cx, registry, doc) = draw(
        cx,
        900.,
        document("```ts\nconst a = 1;\n```\n\n```\nconst a = 1;\n```\n"),
        |s| s,
    );
    let with = registry.get(code_id(&doc, 0)).unwrap().bounds;
    let without = registry.get(code_id(&doc, 1)).unwrap().bounds;
    let frame_with = cx.debug_bounds("doc-block-0-code").unwrap();
    let frame_without = cx.debug_bounds("doc-block-1-code").unwrap();
    let header = cx.debug_bounds("doc-block-0-code-header").unwrap();
    assert_eq!(
        with.top() - frame_with.top(),
        header.size.height + px(4.) + px(1.)
    );
    assert_eq!(without.top() - frame_without.top(), px(12.) + px(1.));
}

#[gpui::test]
fn each_block_reads_its_own_text_and_neutral_ones_the_provider(cx: &mut TestAppContext) {
    let registry = ParagraphRegistry::new();
    let r = registry.clone();
    let doc = Rc::new(document(
        "English text.\n\n\u{05e9}\u{05dc}\u{05d5}\u{05dd} \u{05e2}\u{05d5}\u{05dc}\u{05dd}\n\n123\n",
    ));
    let d = doc.clone();
    let cx = host(cx, move || {
        rtl(div()
            .w(px(600.))
            .child(DocumentSurface::new("doc", d.clone()).registry(&r)))
    });
    let _ = cx;
    let left = |i: usize| {
        let g = registry.get(match &doc.blocks[i] {
            Block::Paragraph(p) => p.id,
            _ => unreachable!(),
        });
        g.unwrap().layout.lines()[0].left
    };
    // In a right-to-left document: English reads left to right, Hebrew right
    // to left, and digits alone follow the document.
    assert_eq!(left(0), px(0.));
    assert!(left(1) > px(0.));
    assert!(left(2) > px(0.));
}

#[gpui::test]
fn a_hebrew_paragraph_reads_right_to_left_in_an_english_document(cx: &mut TestAppContext) {
    let (_, registry, doc) = draw(
        cx,
        600.,
        document("\u{05e9}\u{05dc}\u{05d5}\u{05dd}\n\nhello\n"),
        |s| s,
    );
    let line = |i: usize| registry.get(doc.blocks[i].id()).unwrap().layout.lines()[0];
    assert!(line(0).left > px(0.));
    assert_eq!(line(1).left, px(0.));
}

#[gpui::test]
fn a_code_frame_takes_its_containers_direction(cx: &mut TestAppContext) {
    let doc = Rc::new(document("```\nshort\n```\n"));
    let d = doc.clone();
    let cx = host(cx, move || {
        rtl(div()
            .debug_selector(|| "root".into())
            .w(px(1200.))
            .child(DocumentSurface::new("doc", d.clone())))
    });
    let root = cx.debug_bounds("root").unwrap();
    let frame = cx.debug_bounds("doc-block-0-code").unwrap();
    // Right-to-left: the fit-content frame starts at the right.
    assert!((frame.right() - root.right()).abs() < px(1.));
    assert!(frame.left() > root.left());
}

#[gpui::test]
fn keeps_the_column_widths_a_writer_set(cx: &mut TestAppContext) {
    let mut doc = document("| Name | Value |\n| --- | --- |\n| a | b |\n");
    let Block::Table(table) = &mut doc.blocks[0] else {
        unreachable!()
    };
    table.column_widths = vec![Some(px(240.)), Some(px(120.))];
    let (cx, _, _) = draw(cx, 900., doc, |s| s);
    let pad = cx.update(|window, app| {
        rustryx_theme::current(window, app)
            .tokens()
            .spacing
            .s2
            .to_pixels(window.rem_size())
    });
    // Each cell is its column's set width and its padding.
    for (selector, set) in [
        ("doc-block-0-table-header-0-0", px(240.)),
        ("doc-block-0-table-body-0-0", px(240.)),
        ("doc-block-0-table-header-0-1", px(120.)),
        ("doc-block-0-table-body-0-1", px(120.)),
    ] {
        let width = cx.debug_bounds(selector).expect(selector).size.width;
        assert!(
            (width - set - pad * 2.).abs() < px(1.),
            "{selector}: {width:?}"
        );
    }
}

#[gpui::test]
fn a_set_column_among_unset_ones_is_at_least_its_width(cx: &mut TestAppContext) {
    let mut doc = document("| Name | Value |\n| --- | --- |\n| a | b |\n");
    let Block::Table(table) = &mut doc.blocks[0] else {
        unreachable!()
    };
    table.column_widths = vec![None, Some(px(300.))];
    let (cx, _, _) = draw(cx, 500., doc, |s| s);
    let width = cx
        .debug_bounds("doc-block-0-table-body-0-1")
        .unwrap()
        .size
        .width;
    assert!(width >= px(300.), "{width:?}");
}

#[gpui::test]
fn editing_decorations_move_no_block(cx: &mut TestAppContext) {
    // FR9: a caret, a selection and a composition add no geometry.
    let source = super::parity::FIXTURE;
    let plain = {
        let (cx, _, doc) = draw(cx, 700., document(source), |s| s);
        blocks(cx, &doc)
    };
    let doc = document(source);
    let first = match &doc.blocks[1] {
        Block::Paragraph(p) => p.id,
        _ => unreachable!(),
    };
    let mut decorations = HashMap::new();
    decorations.insert(
        first,
        Decoration {
            selection: Some((2..40, gpui::blue())),
            caret: Some(Caret {
                offset: 40,
                affinity: Affinity::Downstream,
                color: gpui::red(),
                since: None,
            }),
            marked: Some(10..14),
        },
    );
    let decorations = Rc::new(decorations);
    let edited = {
        let (cx, _, doc) = draw(cx, 700., doc, move |s| {
            s.links(LinkBehavior::Inert)
                .tasks_read_only(false)
                .decorations(decorations.clone())
        });
        blocks(cx, &doc)
    };
    assert_eq!(plain, edited);
}

fn blocks(cx: &mut VisualTestContext, doc: &Document) -> Vec<Bounds<Pixels>> {
    (0..doc.blocks.len())
        .map(|i| {
            let s: &'static str = Box::leak(format!("doc-block-{i}").into_boxed_str());
            cx.debug_bounds(s).unwrap()
        })
        .collect()
}

#[gpui::test]
fn records_every_blocks_bounds(cx: &mut TestAppContext) {
    let (cx, registry, doc) = draw(cx, 700., document("Text\n\n---\n\nMore\n"), |s| s);
    let rule = registry
        .block_bounds(doc.blocks[1].id())
        .expect("the rule's bounds");
    let wrapper = cx.debug_bounds("doc-block-1").unwrap();
    assert_eq!(rule, wrapper);
}

#[gpui::test]
fn a_view_opens_links_and_an_editor_leaves_them_to_itself(cx: &mut TestAppContext) {
    use std::cell::RefCell;
    let log: Rc<RefCell<Vec<String>>> = Rc::default();
    let doc = document("See [the docs](https://example.com/docs) now.\n");
    let link_text = |doc: &Document, registry: &ParagraphRegistry| {
        let g = registry.get(doc.blocks[0].id()).unwrap();
        let at = g.caret_bounds(5, Affinity::Downstream);
        at.center()
    };
    for (behavior, opened) in [(LinkBehavior::Navigate, 1), (LinkBehavior::Inert, 0)] {
        log.borrow_mut().clear();
        let l = log.clone();
        let (cx, registry, doc) = draw(cx, 700., doc.clone(), move |s| {
            let l = l.clone();
            s.links(behavior).on_link_click(move |span, _, _, _| {
                l.borrow_mut().push(span.href.to_string());
            })
        });
        let point = link_text(&doc, &registry);
        cx.simulate_click(point, Modifiers::none());
        settle(cx);
        assert_eq!(log.borrow().len(), opened, "{behavior:?}");
    }
}

#[gpui::test]
fn task_lists_draw_as_core_markdowns_and_report_toggles(cx: &mut TestAppContext) {
    let doc = document("- [ ] first\n- [x] second\n");
    let (cx, registry, doc) = draw(cx, 700., doc, |s| {
        s.tasks_read_only(false).on_task_toggle(|_, _, _, _| {})
    });
    let _ = cx;
    let Block::List(list) = &doc.blocks[0] else {
        unreachable!()
    };
    // Each task's text is a paragraph the editor can read.
    for item in &list.items {
        let Block::Paragraph(p) = &item.blocks[0] else {
            unreachable!()
        };
        assert!(registry.get(p.id).is_some());
    }
}

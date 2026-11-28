//! The rich paragraph's layout and geometry: offsets, lines, carets, hit
//! testing, selections, vertical motion, word boundaries, the chip, scripts,
//! boxes, code lines and links.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    IntoElement, Modifiers, ParentElement, Styled, TestAppContext, VisualTestContext, div, point,
    px,
};
use rustryx_primitives::{LinkHandler, link_provider};

use super::*;
use crate::surface::tests::{host, settle};
use crate::surface::tree::{AtomicBox, TextFormat};

fn text(id: u64, t: &str) -> Inline {
    Inline::text(id, t, TextFormat::empty())
}

/// A paragraph of `inlines` in a column `width` wide, and its geometry.
fn draw(
    cx: &mut TestAppContext,
    width: f32,
    inlines: Vec<Inline>,
) -> (&mut VisualTestContext, ParagraphGeometry) {
    let registry = ParagraphRegistry::new();
    let r = registry.clone();
    let inlines: Rc<[Inline]> = inlines.into();
    let cx = host(cx, move || {
        div()
            .w(px(width))
            .child(RichParagraph::new("p", 1u64, inlines.clone()).registry(&r))
            .into_any_element()
    });
    let geometry = registry.get(NodeId(1)).expect("drawn");
    (cx, geometry)
}

const LONG: &str =
    "The quick brown fox jumps over the lazy dog and keeps running far past the edge";

#[gpui::test]
fn its_text_joins_runs_breaks_tabs_and_boxes(cx: &mut TestAppContext) {
    let boxed = AtomicBox::new(5, |_, _| div().w(px(10.)).h(px(10.)).into_any_element());
    let (_, g) = draw(
        cx,
        600.,
        vec![
            text(1, "ab"),
            Inline::LineBreak(NodeId(2)),
            Inline::Tab(NodeId(3)),
            Inline::link(4, "https://a.b", [text(6, "cd")]),
            Inline::Box(boxed),
        ],
    );
    let layout = &g.layout;
    assert_eq!(layout.text(), "ab\n\tcd\u{FFFC}");
    let leaves: Vec<(u64, std::ops::Range<usize>)> = layout
        .leaf_ranges()
        .iter()
        .map(|(id, r)| (id.0, r.clone()))
        .collect();
    assert_eq!(
        leaves,
        [(1, 0..2), (2, 2..3), (3, 3..4), (6, 4..6), (5, 6..9)]
    );
    assert_eq!(layout.links()[0].range, 4..6);
    assert_eq!(layout.boxes(), &[(NodeId(5), 6..9)]);
    // The hard break ends the first line.
    assert_eq!(layout.line_count(), 2);
    assert_eq!(layout.line_range(0), 0..2);
    assert_eq!(layout.line_range(1), 3..9);
}

#[gpui::test]
fn wraps_and_maps_offsets_to_positions_and_back(cx: &mut TestAppContext) {
    let (_, g) = draw(cx, 120., vec![text(1, LONG)]);
    let layout = &g.layout;
    assert!(layout.line_count() > 2, "{:?}", layout.lines());
    // The lines tile the text, in order.
    let lines = layout.lines();
    assert_eq!(lines[0].start, 0);
    assert_eq!(lines.last().unwrap().end, LONG.len());
    for pair in lines.windows(2) {
        assert_eq!(pair[0].end, pair[1].start);
        assert!(pair[1].top >= pair[0].top + pair[0].height);
        assert!(!pair[0].hard_end);
    }
    // A wrap's offset sits on either line by its affinity.
    let wrap = lines[0].end;
    let up = layout.position_for_offset(wrap, Affinity::Upstream);
    let down = layout.position_for_offset(wrap, Affinity::Downstream);
    assert_eq!((up.line, down.line), (0, 1));
    assert_eq!(down.x, px(0.));
    // Every offset a caret can take on a line comes back from its position.
    for (i, line) in lines.iter().enumerate() {
        let drawn_end = LONG[..line.end].trim_end().len();
        for offset in line.start..=drawn_end {
            let affinity = if offset == line.end && !line.hard_end {
                Affinity::Upstream
            } else {
                Affinity::Downstream
            };
            let at = layout.position_for_offset(offset, affinity);
            assert_eq!(at.line, i);
            let (back, back_affinity) =
                layout.offset_for_position(point(at.x + px(0.1), at.top + at.height / 2.));
            // The offset itself, or one the caret shows at the same place (the
            // hanging space after a wrapped line's last character).
            let again = layout.position_for_offset(back, back_affinity);
            assert!(
                back == offset || (again.line == at.line && (again.x - at.x).abs() < px(0.5)),
                "line {i} offset {offset} came back as {back}"
            );
        }
    }
    // Window coordinates go through the paragraph's bounds.
    let first = g.caret_bounds(0, Affinity::Downstream);
    assert_eq!(first.origin, g.bounds.origin);
    assert_eq!(
        g.offset_for_point(g.bounds.origin + point(px(-5.), px(1.)))
            .0,
        0
    );
}

#[gpui::test]
fn selects_a_rectangle_per_line(cx: &mut TestAppContext) {
    let (_, g) = draw(cx, 120., vec![text(1, LONG)]);
    let layout = &g.layout;
    let count = layout.line_count();
    let rects = layout.selection_rects(2..LONG.len() - 2);
    assert_eq!(rects.len(), count);
    assert!(rects.iter().all(|r| r.size.width > px(0.)));
    assert!(layout.selection_rects(3..3).is_empty());
    // A selected hard break shows as a space's width at its line's end.
    let (_, g) = draw(
        cx,
        600.,
        vec![text(1, "ab"), Inline::LineBreak(NodeId(2)), text(3, "cd")],
    );
    let rects = g.layout.selection_rects(0..4);
    assert_eq!(rects.len(), 2);
    let end_of_text = g.layout.position_for_offset(2, Affinity::Downstream).x;
    assert!(rects[0].right() > end_of_text);
}

#[gpui::test]
fn moves_up_and_down_with_a_goal_x(cx: &mut TestAppContext) {
    let (_, g) = draw(cx, 120., vec![text(1, LONG)]);
    let layout = &g.layout;
    let goal = px(30.);
    let (below, _) = layout
        .offset_below(0, Affinity::Downstream, goal)
        .expect("a line below");
    assert_eq!(layout.line_for_offset(below, Affinity::Downstream), 1);
    let x = layout.position_for_offset(below, Affinity::Downstream).x;
    assert!((x - goal).abs() < px(12.), "{x:?}");
    let (above, _) = layout
        .offset_above(below, Affinity::Downstream, goal)
        .expect("a line above");
    assert_eq!(layout.line_for_offset(above, Affinity::Downstream), 0);
    assert!(layout.offset_above(0, Affinity::Downstream, goal).is_none());
    let last = LONG.len();
    assert!(
        layout
            .offset_below(last, Affinity::Downstream, goal)
            .is_none()
    );
}

#[gpui::test]
fn finds_words_and_graphemes(cx: &mut TestAppContext) {
    let (_, g) = draw(cx, 600., vec![text(1, "hello wide world")]);
    let layout = &g.layout;
    assert_eq!(layout.word_range(7), 6..10);
    assert_eq!(layout.previous_word_start(10), 6);
    assert_eq!(layout.next_word_end(6), 10);
    assert_eq!(layout.next_grapheme(0), 1);
    assert_eq!(layout.previous_grapheme(5), 4);
}

#[gpui::test]
fn draws_inline_code_as_one_padded_chip(cx: &mut TestAppContext) {
    let (cx, g) = draw(
        cx,
        600.,
        vec![
            text(1, "a "),
            Inline::text(2, "code", TextFormat::CODE),
            text(3, " b"),
        ],
    );
    let padding = cx.update(|window, app| {
        let theme = rustryx_theme::current(window, app);
        crate::surface::theme::chip_look(&theme, window.rem_size()).padding_x
    });
    let layout = &g.layout;
    let start = layout.position_for_offset(2, Affinity::Downstream).x;
    let inner = layout.position_for_offset(3, Affinity::Downstream).x;
    let end = layout.position_for_offset(6, Affinity::Downstream).x;
    // Inside the chip, offsets sit past its padding.
    assert!(inner - start > padding, "{start:?} {inner:?}");
    assert!(end > inner);
}

#[gpui::test]
fn raises_superscript_and_lowers_subscript(cx: &mut TestAppContext) {
    let (_, plain) = draw(cx, 600., vec![text(1, "x2")]);
    let (_, sup) = draw(
        cx,
        600.,
        vec![text(1, "x"), Inline::text(2, "2", TextFormat::SUPERSCRIPT)],
    );
    let (_, sub) = draw(
        cx,
        600.,
        vec![text(1, "x"), Inline::text(2, "2", TextFormat::SUBSCRIPT)],
    );
    let h = |g: &ParagraphGeometry| g.layout.lines()[0].height;
    assert!(h(&sup) >= h(&plain));
    assert!(h(&sub) >= h(&plain));
    // The raised run's line puts the baseline lower in its taller box.
    assert!(sup.layout.lines()[0].baseline >= plain.layout.lines()[0].baseline);
}

#[gpui::test]
fn lays_out_an_inline_box_at_its_size(cx: &mut TestAppContext) {
    let boxed = AtomicBox::new(2, |_, _| div().w(px(40.)).h(px(50.)).into_any_element());
    let (_, g) = draw(
        cx,
        600.,
        vec![text(1, "a"), Inline::Box(boxed), text(3, "b")],
    );
    let layout = &g.layout;
    assert!(layout.lines()[0].height >= px(50.));
    let before = layout.position_for_offset(1, Affinity::Downstream).x;
    let after = layout.position_for_offset(4, Affinity::Downstream).x;
    assert!((after - before - px(40.)).abs() < px(0.5));
}

#[gpui::test]
fn tabs_advance_to_the_next_stop(cx: &mut TestAppContext) {
    let (_, g) = draw(
        cx,
        600.,
        vec![text(1, "a"), Inline::Tab(NodeId(2)), text(3, "b")],
    );
    let layout = &g.layout;
    let a = layout.position_for_offset(1, Affinity::Downstream).x;
    let b = layout.position_for_offset(2, Affinity::Downstream).x;
    let space = layout.space_width;
    assert!((b - space * 8.).abs() < px(0.5), "{a:?} {b:?} {space:?}");
}

#[gpui::test]
fn finds_the_link_under_a_point(cx: &mut TestAppContext) {
    let (_, g) = draw(
        cx,
        600.,
        vec![
            text(1, "see "),
            Inline::link(2, "https://a.b", [text(3, "here")]),
            text(4, " now"),
        ],
    );
    let layout = &g.layout;
    let inside = layout.position_for_offset(5, Affinity::Downstream);
    let point_in = point(inside.x, inside.top + inside.height / 2.);
    assert_eq!(
        layout.link_at(point_in).map(|l| l.href.as_ref()),
        Some("https://a.b")
    );
    let outside = layout.position_for_offset(1, Affinity::Downstream);
    assert!(
        layout
            .link_at(point(outside.x, outside.top + px(2.)))
            .is_none()
    );
    assert!(g.link_at(g.bounds.origin + point_in).is_some());
}

#[gpui::test]
fn lays_out_code_lines_each_in_its_own_direction(cx: &mut TestAppContext) {
    let registry = ParagraphRegistry::new();
    let r = registry.clone();
    let code = "const a = 1;\n// \u{05e9}\u{05dc}\u{05d5}\u{05dd}\n\nlast";
    let cx = host(cx, move || {
        div()
            .w(px(500.))
            .child(RichParagraph::code("c", 1u64, code, Rc::new(Vec::new())).registry(&r))
            .into_any_element()
    });
    let _ = cx;
    let g = registry.get(NodeId(1)).expect("drawn");
    let layout = &g.layout;
    assert_eq!(layout.text(), code);
    assert_eq!(layout.line_count(), 4);
    let lines = layout.lines();
    assert_eq!(lines[0].left, px(0.));
    // The Hebrew comment reads right to left: it sits at the right edge.
    assert!(lines[1].left > px(0.));
    assert!((lines[1].left + lines[1].width - px(500.)).abs() < px(0.5));
    // An empty line keeps its height.
    assert_eq!(lines[2].start, lines[2].end);
    assert!(lines[2].height > px(0.));
    let (offset, _) = layout.offset_for_position(point(px(0.), lines[3].top + px(1.)));
    assert_eq!(offset, code.len() - 4);
}

#[gpui::test]
fn wraps_a_long_code_line(cx: &mut TestAppContext) {
    let registry = ParagraphRegistry::new();
    let r = registry.clone();
    let code = "let value = call(first_argument, second_argument, third_argument);";
    let _cx = host(cx, move || {
        div()
            .w(px(120.))
            .child(RichParagraph::code("c", 1u64, code, Rc::new(Vec::new())).registry(&r))
            .into_any_element()
    });
    let g = registry.get(NodeId(1)).expect("drawn");
    assert!(g.layout.line_count() > 1);
    let lines = g.layout.lines();
    assert_eq!(lines.last().unwrap().end, code.len());
    let at = g
        .layout
        .position_for_offset(lines[1].start, Affinity::Downstream);
    assert_eq!(at.line, 1);
}

#[gpui::test]
fn a_trailing_break_shows_an_empty_line(cx: &mut TestAppContext) {
    let (_, g) = draw(cx, 600., vec![text(1, "ab"), Inline::LineBreak(NodeId(2))]);
    assert_eq!(g.layout.line_count(), 2);
    assert_eq!(g.layout.line_range(1), 3..3);
    let at = g.layout.position_for_offset(3, Affinity::Downstream);
    assert_eq!((at.line, at.x), (1, px(0.)));
}

#[gpui::test]
fn an_empty_paragraph_has_one_line(cx: &mut TestAppContext) {
    let (_, g) = draw(cx, 600., Vec::new());
    assert_eq!(g.layout.line_count(), 1);
    assert!(g.layout.lines()[0].height > px(0.));
    assert_eq!(
        g.layout.position_for_offset(0, Affinity::Downstream).x,
        px(0.)
    );
}

#[gpui::test]
fn the_registry_finds_the_paragraph_under_a_point(cx: &mut TestAppContext) {
    let registry = ParagraphRegistry::new();
    let r = registry.clone();
    let cx = host(cx, move || {
        div()
            .w(px(300.))
            .child(RichParagraph::new("a", 1u64, vec![text(1, "first")]).registry(&r))
            .child(RichParagraph::new("b", 2u64, vec![text(2, "second")]).registry(&r))
            .into_any_element()
    });
    let _ = cx;
    let a = registry.get(NodeId(1)).unwrap();
    let b = registry.get(NodeId(2)).unwrap();
    assert!(b.bounds.top() >= a.bounds.bottom());
    let (id, _) = registry.hit(b.bounds.center()).unwrap();
    assert_eq!(id, NodeId(2));
    // Below everything, the nearest paragraph.
    let (id, _) = registry
        .hit(point(px(10.), b.bounds.bottom() + px(100.)))
        .unwrap();
    assert_eq!(id, NodeId(2));
    assert_eq!(registry.all().len(), 2);
}

type Log = Rc<RefCell<Vec<String>>>;

#[gpui::test]
fn a_navigating_link_opens_on_a_click_and_a_disabled_one_never(cx: &mut TestAppContext) {
    let log: Log = Rc::default();
    let registry = ParagraphRegistry::new();
    let (l, r) = (log.clone(), registry.clone());
    let cx = host(cx, move || {
        let l = l.clone();
        let handler = LinkHandler::new(move |navigation, _, _| {
            l.borrow_mut().push(navigation.href.to_string());
        });
        let mut disabled = super::super::tree::Link {
            id: NodeId(5),
            href: "https://off.example".into(),
            title: None,
            target: None,
            disabled: true,
            children: vec![text(6, "off")],
        };
        disabled.title = Some("A title".into());
        link_provider(
            handler,
            div().w(px(600.)).child(
                RichParagraph::new(
                    "p",
                    1u64,
                    vec![
                        Inline::link(2, "https://on.example/", [text(3, "on")]),
                        text(4, " and "),
                        Inline::Link(disabled),
                    ],
                )
                .registry(&r),
            ),
        )
        .into_any_element()
    });
    let g = registry.get(NodeId(1)).unwrap();
    let click = |cx: &mut VisualTestContext, offset: usize| {
        let at = g.caret_bounds(offset, Affinity::Downstream);
        let p = at.origin + point(px(2.), at.size.height / 2.);
        cx.simulate_click(p, Modifiers::none());
        settle(cx);
    };
    click(cx, 1);
    assert_eq!(*log.borrow(), ["https://on.example/"]);
    let off = g.layout.links()[1].range.start + 1;
    click(cx, off);
    assert_eq!(log.borrow().len(), 1);
}

#[gpui::test]
fn an_inert_link_leaves_the_click_to_the_editor(cx: &mut TestAppContext) {
    let log: Log = Rc::default();
    let registry = ParagraphRegistry::new();
    let (l, r) = (log.clone(), registry.clone());
    let cx = host(cx, move || {
        let l = l.clone();
        let handler = LinkHandler::new(move |navigation, _, _| {
            l.borrow_mut().push(navigation.href.to_string());
        });
        link_provider(
            handler,
            div().w(px(600.)).child(
                RichParagraph::new(
                    "p",
                    1u64,
                    vec![Inline::link(2, "https://a.b/", [text(3, "go")])],
                )
                .links(LinkBehavior::Inert)
                .registry(&r),
            ),
        )
        .into_any_element()
    });
    let g = registry.get(NodeId(1)).unwrap();
    let at = g.caret_bounds(1, Affinity::Downstream);
    cx.simulate_click(at.origin + point(px(1.), px(4.)), Modifiers::none());
    settle(cx);
    assert!(log.borrow().is_empty());
}

#[gpui::test]
fn draws_a_caret_selection_and_composition_without_moving_the_text(cx: &mut TestAppContext) {
    let registry = ParagraphRegistry::new();
    let r = registry.clone();
    let cx = host(cx, move || {
        div()
            .w(px(120.))
            .child(
                RichParagraph::new("p", 1u64, vec![text(1, LONG)])
                    .selection(2..30, gpui::blue())
                    .marked(4..8)
                    .caret(Caret {
                        offset: 30,
                        affinity: Affinity::Downstream,
                        color: gpui::red(),
                        since: None,
                    })
                    .registry(&r),
            )
            .into_any_element()
    });
    // The caret blinks: a frame after half a second still draws.
    cx.executor().advance_clock(CARET_BLINK);
    settle(cx);
    let with = registry.get(NodeId(1)).unwrap();
    let (_, plain) = draw(cx, 120., vec![text(1, LONG)]);
    assert_eq!(with.layout.lines(), plain.layout.lines());
    let caret = with.caret_bounds(30, Affinity::Downstream);
    assert_eq!(caret.size.width, CARET_WIDTH);
}

#[gpui::test]
fn a_heading_paragraph_reports_its_level(_cx: &mut TestAppContext) {
    let p = RichParagraph::new("h", 1u64, vec![text(1, "Title")]).heading_level(2);
    assert_eq!(p.a11y_role(), Some(gpui::Role::Heading));
    let mut node = gpui::accesskit::Node::new(gpui::Role::Heading);
    p.write_a11y_info(&mut node);
    assert_eq!(node.level(), Some(2));
}

#[gpui::test]
fn draws_a_box_inside_a_link(cx: &mut TestAppContext) {
    let boxed = AtomicBox::new(3, |_, _| div().w(px(12.)).h(px(12.)).into_any_element());
    let (_, g) = draw(
        cx,
        600.,
        vec![Inline::link(
            1,
            "https://a.b",
            [text(2, "x"), Inline::Box(boxed)],
        )],
    );
    assert_eq!(g.layout.text(), "x\u{FFFC}");
    assert_eq!(g.layout.links()[0].range, 0..4);
}

#[gpui::test]
fn a_navigating_link_is_a_tab_stop_that_enter_opens(cx: &mut TestAppContext) {
    let log: Log = Rc::default();
    let l = log.clone();
    let cx = host(cx, move || {
        let l = l.clone();
        let handler = LinkHandler::new(move |navigation, _, _| {
            l.borrow_mut().push(navigation.href.to_string());
        });
        link_provider(
            handler,
            div().w(px(600.)).child(RichParagraph::new(
                "p",
                1u64,
                vec![
                    text(1, "see "),
                    Inline::link(2, "https://keys.example/", [text(3, "docs")]),
                ],
            )),
        )
        .into_any_element()
    });
    cx.update(|window, _| window.activate_window());
    cx.simulate_keystrokes("tab");
    settle(cx);
    let enter = gpui::Keystroke::parse("enter").unwrap();
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke: enter.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui::KeyUpEvent { keystroke: enter });
    settle(cx);
    assert_eq!(*log.borrow(), ["https://keys.example/"]);
}

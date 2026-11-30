//! CodeBlock tests, numbered after its spec.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    IntoElement, Modifiers, ParentElement, Styled, TestAppContext, VisualTestContext, div, px,
};

use super::code_block::line_reads_rtl;
use super::*;
use crate::segmented::tests::host;

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
    }
    cx.run_until_parked();
}

fn page(
    cx: &mut TestAppContext,
    build: impl Fn() -> CodeBlock + 'static,
) -> &mut VisualTestContext {
    let cx = host(cx, move || {
        div().w(px(700.)).child(build()).into_any_element()
    });
    settle(cx);
    cx
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let at = cx.debug_bounds(selector).unwrap().center();
    cx.simulate_click(at, Modifiers::none());
    settle(cx);
}

const TEN: &str = "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\n";

#[test]
fn fr16_each_line_takes_its_direction_from_its_first_strong_character() {
    // Upstream's `CodeBlock.direction.test.tsx` lines: punctuation only takes the
    // viewport's left to right, a Latin-first line reads left to right and an Arabic-first
    // line right to left.
    assert!(!line_reads_rtl("});"));
    assert!(!line_reads_rtl("const a = 1;"));
    assert!(line_reads_rtl("\u{645}\u{631}\u{62d}\u{628}\u{627} = 1;"));
    // Weak and neutral characters before the first strong one do not decide.
    assert!(line_reads_rtl("  // \u{5e9}\u{5dc}\u{5d5}\u{5dd}"));
    assert!(line_reads_rtl("1 + \u{5de}"));
    assert!(!line_reads_rtl("  run(\u{645});"));
    assert!(!line_reads_rtl(""));
}

#[gpui::test]
fn fr16_lines_lay_out_on_a_right_to_left_page(cx: &mut TestAppContext) {
    cx.update(|cx| {
        rustryx_i18n::set_i18n(
            rustryx_i18n::I18n::new("en").dir(rustryx_i18n::Direction::Rtl),
            cx,
        )
    });
    let cx = page(cx, || {
        CodeBlock::new(
            "dir",
            "});\nconst a = 1;\n\u{645}\u{631}\u{62d}\u{628}\u{627} = 1;",
        )
        .language("tsx")
        .line_numbers(true)
    });
    for row in ["dir-line-1", "dir-line-2", "dir-line-3"] {
        assert!(cx.debug_bounds(row).is_some(), "{row} draws");
    }
}

#[gpui::test]
fn fr1_fr2_copy_writes_the_exact_code_once(cx: &mut TestAppContext) {
    let copies = Rc::new(RefCell::new(0));
    let cx = page(cx, {
        let copies = copies.clone();
        move || {
            let copies = copies.clone();
            CodeBlock::new("cb", "let a = 1;\n  let b = 2;\n")
                .language("rust")
                .on_copy(move |_, _| *copies.borrow_mut() += 1)
        }
    });
    click(cx, "cb-copy");
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
    assert_eq!(
        copied.as_deref(),
        Some("let a = 1;\n  let b = 2;\n"),
        "the exact string"
    );
    assert_eq!(*copies.borrow(), 1);
}

// FR2: a write the platform refuses (fork patch R40) goes to `on_copy_error` with its
// reason, and is no copy: `on_copy` stays silent and the clipboard keeps what it had.
#[gpui::test]
fn fr2_a_failed_write_reports_its_error_and_is_no_copy(cx: &mut TestAppContext) {
    let copies = Rc::new(RefCell::new(0));
    let errors: Rc<RefCell<Vec<String>>> = Rc::default();
    let cx = page(cx, {
        let (copies, errors) = (copies.clone(), errors.clone());
        move || {
            let (copies, errors) = (copies.clone(), errors.clone());
            CodeBlock::new("cb", "let a = 1;")
                .language("rust")
                .on_copy(move |_, _| *copies.borrow_mut() += 1)
                .on_copy_error(move |error, _, _| errors.borrow_mut().push(error.to_string()))
        }
    });
    cx.set_clipboard_write_error(Some(gpui::ClipboardWriteError::Denied(
        "the document is not focused".into(),
    )));
    click(cx, "cb-copy");
    assert_eq!(errors.borrow().len(), 1, "once");
    assert!(
        errors.borrow()[0].contains("the document is not focused"),
        "{:?}",
        errors.borrow()
    );
    assert_eq!(*copies.borrow(), 0, "no copy");
    let held = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
    assert_ne!(held.as_deref(), Some("let a = 1;"));
    // The next write succeeds and is a copy.
    cx.set_clipboard_write_error(None);
    click(cx, "cb-copy");
    assert_eq!(*copies.borrow(), 1);
}

#[gpui::test]
fn fr3_a_title_or_a_language_label_makes_the_header(cx: &mut TestAppContext) {
    let cx = page(cx, || CodeBlock::new("cb", "x").language("rust"));
    assert!(cx.debug_bounds("cb-header").is_some(), "a language label");
}

#[gpui::test]
fn fr3_plaintext_without_a_title_has_no_header_and_end_content_makes_none(cx: &mut TestAppContext) {
    let cx = page(cx, || {
        CodeBlock::new("cb", "x").end_content(div().child("tool"))
    });
    assert!(cx.debug_bounds("cb-header").is_none());
    assert!(
        cx.debug_bounds("cb-copy").is_some(),
        "headerless copy stays"
    );
}

#[gpui::test]
fn fr5_collapse_needs_the_threshold_and_toggles_the_body(cx: &mut TestAppContext) {
    let cx = page(cx, || {
        CodeBlock::new("cb", TEN).language("rust").collapsible(true)
    });
    let open = cx.debug_bounds("cb-region").unwrap().size.height;
    assert!(open > px(0.));
    click(cx, "cb-header");
    frames(cx, 800);
    assert_eq!(
        cx.debug_bounds("cb-region").unwrap().size.height,
        px(0.),
        "collapsed"
    );
    click(cx, "cb-header");
    frames(cx, 800);
    assert_eq!(
        cx.debug_bounds("cb-region").unwrap().size.height,
        open,
        "expanded again"
    );
}

fn frames(cx: &mut VisualTestContext, ms: u64) {
    for _ in 0..(ms / 16) {
        cx.executor().advance_clock(Duration::from_millis(16));
        settle(cx);
    }
}

#[gpui::test]
fn fr5_collapsing_eases_the_body_height_and_expanding_eases_it_back(cx: &mut TestAppContext) {
    let cx = page(cx, || {
        CodeBlock::new("cb", TEN).language("rust").collapsible(true)
    });
    let open = cx.debug_bounds("cb-region").unwrap().size.height;
    click(cx, "cb-header");
    frames(cx, 112);
    let mid = cx.debug_bounds("cb-region").unwrap().size.height;
    assert!(
        mid > px(1.) && mid < open - px(1.),
        "easing closed: {mid:?}"
    );
    frames(cx, 800);
    assert_eq!(cx.debug_bounds("cb-region").unwrap().size.height, px(0.));
    click(cx, "cb-header");
    frames(cx, 112);
    let mid = cx.debug_bounds("cb-region").unwrap().size.height;
    assert!(mid > px(1.) && mid < open - px(1.), "easing open: {mid:?}");
    frames(cx, 800);
    assert_eq!(cx.debug_bounds("cb-region").unwrap().size.height, open);
}

#[gpui::test]
fn fr5_under_reduced_motion_the_body_collapses_at_once(cx: &mut TestAppContext) {
    cx.update(|cx| rustryx_primitives::set_reduced_motion(true, cx));
    let cx = page(cx, || {
        CodeBlock::new("cb", TEN).language("rust").collapsible(true)
    });
    click(cx, "cb-header");
    assert_eq!(cx.debug_bounds("cb-region").unwrap().size.height, px(0.));
}

#[gpui::test]
fn fr5_below_the_threshold_the_header_does_not_collapse(cx: &mut TestAppContext) {
    let cx = page(cx, || {
        CodeBlock::new("cb", "a\nb")
            .language("rust")
            .collapsible(true)
    });
    let open = cx.debug_bounds("cb-viewport").unwrap().size.height;
    click(cx, "cb-header");
    assert_eq!(cx.debug_bounds("cb-viewport").unwrap().size.height, open);
}

#[gpui::test]
fn fr14_line_numbers_are_file_coordinates_and_clamp_at_one(cx: &mut TestAppContext) {
    let cx = page(cx, || {
        CodeBlock::new("cb", "a\nb\nc")
            .line_numbers(true)
            .start_line_number(40)
            .highlight_lines([41, 99])
    });
    assert!(cx.debug_bounds("cb-line-40").is_some());
    assert!(cx.debug_bounds("cb-line-42").is_some());
    assert!(cx.debug_bounds("cb-line-1").is_none());
}

#[gpui::test]
fn fr14_a_start_below_one_clamps(cx: &mut TestAppContext) {
    let cx = page(cx, || {
        CodeBlock::new("cb", "a\nb")
            .line_numbers(true)
            .start_line_number(0)
    });
    assert!(cx.debug_bounds("cb-line-1").is_some());
    assert!(cx.debug_bounds("cb-line-0").is_none());
}

#[gpui::test]
fn fr11_a_headerless_blocks_controls_sit_beside_the_code_on_its_first_line(
    cx: &mut TestAppContext,
) {
    let cx = page(cx, || CodeBlock::new("cb", "npm install astryx\nmore"));
    let copy = cx.debug_bounds("cb-copy").unwrap();
    let viewport = cx.debug_bounds("cb-viewport").unwrap();
    let first = cx.debug_bounds("cb-line-1").unwrap();
    assert!(copy.left() >= viewport.right(), "never over the viewport");
    assert!(
        (copy.center().y - first.center().y).abs() < px(2.),
        "centred on the first line"
    );
}

#[gpui::test]
fn long_code_tokenizes_in_the_background(cx: &mut TestAppContext) {
    let code: String = (0..400).map(|i| format!("let v{i} = {i};\n")).collect();
    let cx = page(cx, move || {
        CodeBlock::new("cb", code.clone()).language("ts")
    });
    cx.executor().advance_clock(Duration::from_millis(50));
    settle(cx);
    assert!(cx.debug_bounds("cb-line-400").is_some());
}

#[gpui::test]
fn fr4_a_wrapped_block_wraps_its_long_lines(cx: &mut TestAppContext) {
    let long =
        "const message = 'a long line that has to wrap rather than scroll sideways at this width';";
    let cx = host(cx, move || {
        div()
            .w(px(300.))
            .child(
                CodeBlock::new("cb", long)
                    .language("js")
                    .wrapped(true)
                    .width(gpui::relative(1.)),
            )
            .into_any_element()
    });
    settle(cx);
    let line = cx.debug_bounds("cb-line-1").unwrap();
    let block = cx.debug_bounds("cb").unwrap();
    assert!(
        line.size.width <= block.size.width,
        "the line fits the block"
    );
    assert!(line.size.height > px(30.), "and takes several rows");
}

#[gpui::test]
fn fit_content_by_default_at_least_400px(cx: &mut TestAppContext) {
    {
        let cx = page(cx, || CodeBlock::new("cb", "x").language("rust"));
        assert_eq!(cx.debug_bounds("cb").unwrap().size.width, px(400.));
    }
    let cx = page(cx, || {
        CodeBlock::new("cb2", "x")
            .language("rust")
            .width(gpui::relative(1.))
    });
    assert_eq!(
        cx.debug_bounds("cb2").unwrap().size.width,
        px(700.),
        "an explicit width"
    );
}

#[gpui::test]
fn fr5_the_collapsing_body_is_inert_and_tab_skips_it(cx: &mut TestAppContext) {
    let after = Rc::new(RefCell::new(0));
    let cx = host(cx, {
        let after = after.clone();
        move || {
            let after = after.clone();
            // Past its max height the viewport is a tab stop (FR8), while the body is open.
            div()
                .w(px(700.))
                .child(
                    CodeBlock::new("cb", TEN)
                        .language("rust")
                        .collapsible(true)
                        .copy_button(false)
                        .max_height(px(40.)),
                )
                .child(
                    crate::button::Button::new("after", "After")
                        .on_click(move |_, _, _| *after.borrow_mut() += 1),
                )
                .into_any_element()
        }
    });
    settle(cx);
    // The header takes focus from the press and collapses the body.
    click(cx, "cb-header");
    frames(cx, 48);
    assert!(
        cx.debug_bounds("cb-region").unwrap().size.height > px(1.),
        "still collapsing"
    );
    // Tab finds no stop in the body: it goes on to the button after the block.
    crate::segmented::tests::press(cx, "tab");
    crate::segmented::tests::press(cx, "enter");
    settle(cx);
    assert_eq!(*after.borrow(), 1);
}

#[gpui::test]
fn fr5_the_header_names_the_code_region_while_it_is_expanded(cx: &mut TestAppContext) {
    use crate::a11y_support::a11y_tree;
    use gpui::accesskit::Role;
    let cx = page(cx, || {
        CodeBlock::new("cb", TEN).language("rust").collapsible(true)
    });
    let controllers = a11y_tree(cx).controllers();
    assert_eq!(controllers.len(), 1, "the collapse header");
    assert_eq!(controllers[0].0, Role::Button);
    assert_eq!(
        controllers[0]
            .2
            .iter()
            .map(|(role, _)| *role)
            .collect::<Vec<_>>(),
        [Role::Group],
        "upstream's aria-controls: regionId"
    );
    click(cx, "cb-header");
    frames(cx, 800);
    assert!(
        a11y_tree(cx).controllers().is_empty(),
        "collapsed, the region is inert and out of the tree"
    );
}

#[gpui::test]
fn fr5_a_block_that_cannot_collapse_names_nothing(cx: &mut TestAppContext) {
    use crate::a11y_support::a11y_tree;
    let cx = page(cx, || CodeBlock::new("cb", TEN).language("rust"));
    assert!(a11y_tree(cx).controllers().is_empty());
}

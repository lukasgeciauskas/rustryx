//! M15 tests for the first audit group (`rustryx-components-core`'s `m15_tests`), the
//! Table's: right to left, and the row hooks a hover card and a container reveal attach
//! through. Named after upstream's tests and spec items where they exist.

use std::rc::Rc;

use gpui::{
    AnyElement, Context, IntoElement, Modifiers, ParentElement as _, Render, Styled as _,
    TestAppContext, VisualTestContext, Window, div, point, px,
};
use rustryx_i18n::{I18n, provider};
use rustryx_primitives::system::{self, SystemColors};

/// A window rendering whatever the closure builds.
struct Host(Rc<dyn Fn() -> AnyElement>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .items_start()
            .p(px(20.))
            .child((self.0)())
    }
}

fn host(
    cx: &mut TestAppContext,
    forced: bool,
    build: impl Fn() -> AnyElement + 'static,
) -> &mut VisualTestContext {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
        system::init(cx);
        if forced {
            system::set_forced_colors(Some(SystemColors::night_sky()), cx);
        }
    });
    let (_, cx) = cx.add_window_view(move |_, _| Host(Rc::new(build)));
    cx.run_until_parked();
    cx
}

// ---- Right to left ---------------------------------------------------------------

// The table's columns run from the right edge right to left.
#[gpui::test]
fn table_columns_run_right_to_left(cx: &mut TestAppContext) {
    use crate::table::{Table, TableColumn, TableRecord, TableValue};
    #[derive(Clone)]
    struct Row;
    impl TableRecord for Row {
        fn value(&self, key: &str) -> TableValue {
            key.to_string().into()
        }
    }
    let cx = host(cx, false, || {
        provider(
            I18n::new("ar"),
            div()
                .w(px(400.))
                .child(Table::new("t").data(vec![Row]).columns([
                    TableColumn::new("a").header("A"),
                    TableColumn::new("b").header("B"),
                ])),
        )
        .into_any_element()
    });
    let a = cx.debug_bounds("t-header-a").expect("column a");
    let b = cx.debug_bounds("t-header-b").expect("column b");
    assert!(a.origin.x > b.origin.x, "the first column is on the right");
}

// A right-to-left table starts scrolled to its right edge. When its columns then shrink
// to fit (the inbox template narrows them once it measures its pane), it must come back
// into view: the region's overlay no longer counts toward the scrolled width.
#[gpui::test]
fn a_right_to_left_table_that_shrinks_to_fit_comes_back_into_view(cx: &mut TestAppContext) {
    use crate::table::{Table, TableColumn, TableRecord, TableValue, pixel};
    use std::cell::Cell;
    #[derive(Clone)]
    struct Row;
    impl TableRecord for Row {
        fn value(&self, key: &str) -> TableValue {
            key.to_string().into()
        }
    }
    let wide = Rc::new(Cell::new(true));
    let w = wide.clone();
    let cx = host(cx, false, move || {
        let width = if w.get() { 400. } else { 100. };
        provider(
            I18n::new("ar"),
            div()
                .w(px(300.))
                .child(Table::new("t").data(vec![Row]).columns([
                    TableColumn::new("a").header("A").width(pixel(width)),
                    TableColumn::new("b").header("B").width(pixel(width)),
                ])),
        )
        .into_any_element()
    });
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    wide.set(false);
    for _ in 0..4 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    let a = cx.debug_bounds("t-header-a").expect("column a");
    let b = cx.debug_bounds("t-header-b").expect("column b");
    // The host pads by 20: the 300 px column spans 20 to 320, the first column at its right.
    assert_eq!(a.origin.x + a.size.width, px(320.), "{a:?}");
    assert!(b.origin.x >= px(20.), "{b:?}");
}

// Upstream useHoverCard: a hover card on any element, here a table row through its row
// hooks: resting the pointer on the row opens the card after the delay, and leaving the
// row and the card closes it.
#[gpui::test]
fn a_hover_card_attaches_to_a_table_row(cx: &mut TestAppContext) {
    use crate::table::{
        BodyRowProps, Table, TableColumn, TableItem, TablePlugin, TableRecord, TableRowContext,
        TableValue,
    };
    use rustryx_components_core::overlay::{HoverCardContentFn, HoverCardOptions, use_hover_card};
    use std::time::Duration;
    #[derive(Clone)]
    struct Row(&'static str);
    impl TableRecord for Row {
        fn value(&self, key: &str) -> TableValue {
            match key {
                "id" => self.0.to_string().into(),
                _ => key.to_string().into(),
            }
        }
    }
    struct Cards;
    impl TablePlugin<Row> for Cards {
        fn transforms_body(&self) -> bool {
            true
        }
        fn transform_body_row(
            &self,
            mut props: BodyRowProps,
            item: &TableItem<Row>,
            _: &TableRowContext,
            window: &mut Window,
            cx: &mut gpui::App,
        ) -> BodyRowProps {
            let card = use_hover_card(
                format!("row-card-{}", item.index()),
                HoverCardOptions::default(),
                window,
                cx,
            );
            let content: HoverCardContentFn =
                Rc::new(|_, _| div().child("Details").into_any_element());
            let attach = card.attachment(None, content, window, cx);
            props.hooks.push(Box::new(move |row| attach.apply(row)));
            props
        }
    }
    let cx = host(cx, false, || {
        div()
            .w(px(400.))
            .child(
                Table::new("t")
                    .data(vec![Row("one"), Row("two")])
                    .id_key("id")
                    .columns([TableColumn::new("a").header("A")])
                    .plugin("cards", Cards),
            )
            .into_any_element()
    });
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    let row = cx.debug_bounds("t-row-sone").expect("the first row");
    cx.simulate_mouse_move(row.center(), None, Modifiers::none());
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("row-card-0-surface").is_none(),
        "not before the delay"
    );
    cx.executor().advance_clock(Duration::from_millis(350));
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    assert!(
        cx.debug_bounds("row-card-0-surface").is_some(),
        "open after 300 ms"
    );
    assert!(cx.debug_bounds("row-card-1-surface").is_none());
    cx.simulate_mouse_move(point(px(600.), px(600.)), None, Modifiers::none());
    cx.executor().advance_clock(Duration::from_millis(250));
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    assert!(
        cx.debug_bounds("row-card-0-surface").is_none(),
        "closed after the hide delay"
    );
}

// Upstream useContainerReveal on a table row: the reveal applies to the row a row hook
// receives (the Table adds its cells afterwards), and its `hoverDelay` holds the reveal
// until the pointer rests.
#[gpui::test]
fn a_container_reveal_applies_to_a_table_row_with_a_hover_delay(cx: &mut TestAppContext) {
    use crate::table::{
        BodyRowProps, Table, TableColumn, TableItem, TablePlugin, TableRecord, TableRowContext,
        TableValue,
    };
    use rustryx_components_core::container_reveal::{ContainerRevealOptions, use_container_reveal};
    use std::cell::RefCell;
    use std::time::Duration;
    #[derive(Clone)]
    struct Row(&'static str);
    impl TableRecord for Row {
        fn value(&self, key: &str) -> TableValue {
            match key {
                "id" => self.0.to_string().into(),
                _ => key.to_string().into(),
            }
        }
    }
    type Revealed = Rc<RefCell<Vec<bool>>>;
    struct Reveals(Revealed);
    impl TablePlugin<Row> for Reveals {
        fn transforms_body(&self) -> bool {
            true
        }
        fn transform_body_row(
            &self,
            mut props: BodyRowProps,
            item: &TableItem<Row>,
            _: &TableRowContext,
            window: &mut Window,
            cx: &mut gpui::App,
        ) -> BodyRowProps {
            let index = item.index();
            let reveal = use_container_reveal(
                format!("row-reveal-{index}"),
                Default::default(),
                window,
                cx,
            );
            let revealed = self.0.clone();
            props.hooks.push(Box::new(move |row| {
                let row = reveal.apply(
                    row,
                    ContainerRevealOptions {
                        hover_delay: Duration::from_millis(90),
                        ..Default::default()
                    },
                );
                let mut revealed = revealed.borrow_mut();
                if revealed.len() <= index {
                    revealed.resize(index + 1, false);
                }
                revealed[index] = reveal.is_revealed();
                row
            }));
            props
        }
    }
    let revealed: Revealed = Rc::default();
    let shared = revealed.clone();
    let cx = host(cx, false, move || {
        div()
            .w(px(400.))
            .child(
                Table::new("t")
                    .data(vec![Row("one"), Row("two")])
                    .id_key("id")
                    .columns([TableColumn::new("a").header("A")])
                    .plugin("reveals", Reveals(shared.clone())),
            )
            .into_any_element()
    });
    let settle = |cx: &mut VisualTestContext| {
        for _ in 0..3 {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        }
    };
    settle(cx);
    assert_eq!(*revealed.borrow(), vec![false, false]);
    let row = cx.debug_bounds("t-row-sone").expect("the first row");
    cx.simulate_mouse_move(row.center(), None, Modifiers::none());
    cx.executor().advance_clock(Duration::from_millis(40));
    settle(cx);
    assert_eq!(
        *revealed.borrow(),
        vec![false, false],
        "not before the delay"
    );
    // The gate opens once the pointer has rested, then the fade runs.
    cx.executor().advance_clock(Duration::from_millis(100));
    settle(cx);
    cx.executor().advance_clock(Duration::from_millis(500));
    settle(cx);
    assert_eq!(
        *revealed.borrow(),
        vec![true, false],
        "revealed once the pointer rested"
    );
    cx.simulate_mouse_move(point(px(600.), px(600.)), None, Modifiers::none());
    cx.executor().advance_clock(Duration::from_millis(500));
    settle(cx);
    assert_eq!(
        *revealed.borrow(),
        vec![false, false],
        "hidden after leaving"
    );
}

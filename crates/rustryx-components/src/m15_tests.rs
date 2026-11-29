//! M15 tests for the first audit group: forced colors (fork patch R25), right to left, and
//! the gaps the page templates found. Named after upstream's tests and spec items where
//! they exist.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, Context, Hsla, InteractiveElement as _, IntoElement, Modifiers, ParentElement as _,
    Render, Styled as _, TestAppContext, VisualTestContext, Window, div, point, px,
};
use rustryx_i18n::{I18n, provider};
use rustryx_primitives::system::{self, SystemColors};

use crate::button::{Button, ButtonVariant, ToggleButton};
use crate::calendar::Calendar;
use crate::choice::{CheckboxListItem, Switch};
use crate::containers::{Card, Section};
use crate::field::{FieldStatus, StatusType};
use crate::indicator::{CheckboxIndicator, IndicatorState, RadioIndicator};
use crate::input::{NumberInput, TextArea};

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

fn palette() -> SystemColors {
    SystemColors::night_sky()
}

/// The solid fills the last frame painted.
fn fills(cx: &mut VisualTestContext) -> Vec<Hsla> {
    cx.update(|window, _| window.painted_quads())
        .iter()
        .filter_map(|q| q.background.as_solid())
        .filter(|c| c.a > 0.)
        .collect()
}

/// The border colors the last frame painted (quads with a border).
fn borders(cx: &mut VisualTestContext) -> Vec<Hsla> {
    cx.update(|window, _| window.painted_quads())
        .iter()
        .filter(|q| q.border_widths.top.0 > 0. || q.border_widths.left.0 > 0.)
        .map(|q| q.border_color)
        .collect()
}

// ---- Forced colors ---------------------------------------------------------

// Upstream ToggleButton `pressedStyles`: a pressed toggle keeps Highlight and HighlightText.
#[gpui::test]
fn forced_colors_a_pressed_toggle_button_shows_highlight(cx: &mut TestAppContext) {
    let cx = host(cx, true, || {
        ToggleButton::new("bold", "Bold")
            .pressed(true)
            .into_any_element()
    });
    assert!(fills(cx).contains(&palette().highlight));
}

// Upstream Button.forcedColors: a solid variant keeps a ButtonText edge on ButtonFace.
#[gpui::test]
fn forced_colors_a_primary_button_keeps_a_button_text_edge(cx: &mut TestAppContext) {
    let cx = host(cx, true, || {
        Button::new("save", "Save")
            .variant(ButtonVariant::Primary)
            .into_any_element()
    });
    assert!(fills(cx).contains(&palette().button_face));
    assert!(borders(cx).contains(&palette().button_text));
}

// Upstream CheckboxIndicator and RadioIndicator: the marks keep CanvasText.
#[gpui::test]
fn forced_colors_indicator_marks_keep_canvas_text(cx: &mut TestAppContext) {
    let cx = host(cx, true, || {
        div()
            .flex()
            .child(CheckboxIndicator::new(IndicatorState::Indeterminate))
            .child(RadioIndicator::new(true))
            .into_any_element()
    });
    // The marks, not the boxes' border strips (1px wide or tall); a rounded quad paints
    // as several clipped copies of itself, so each is counted once.
    let canvas_text = palette().canvas_text;
    let scale = cx.update(|window, _| window.scale_factor());
    let mut marks: Vec<[i32; 4]> = cx
        .update(|window, _| window.painted_quads())
        .iter()
        .filter(|q| q.background.as_solid() == Some(canvas_text))
        .map(|q| {
            let b = q.bounds;
            [b.origin.x.0, b.origin.y.0, b.size.width.0, b.size.height.0]
                .map(|v| (v / scale).round() as i32)
        })
        .filter(|[_, _, w, h]| *w >= 2 && *h >= 2 && *w <= 12 && *h <= 12)
        .collect();
    marks.sort();
    marks.dedup();
    let marks = marks.len();
    assert_eq!(marks, 2, "the indeterminate bar and the radio dot");
}

// Upstream Switch `trackOn`, `thumbOn`: a Highlight track with a CanvasText border.
#[gpui::test]
fn forced_colors_an_on_switch_has_a_highlight_track(cx: &mut TestAppContext) {
    let cx = host(cx, true, || {
        Switch::new("wifi", "Wi-Fi", true).into_any_element()
    });
    let fills = fills(cx);
    assert!(fills.contains(&palette().highlight));
    assert!(fills.contains(&palette().highlight_text));
    assert!(borders(cx).contains(&palette().canvas_text));
}

// Upstream Calendar `daySelected` and `dayToday`: the selected day is Highlight, and
// today's inset ring (a box shadow) drops.
#[gpui::test]
fn forced_colors_the_selected_day_is_highlight_and_today_ring_drops(cx: &mut TestAppContext) {
    use rustryx_i18n::date::{PlainDate, set_today};
    set_today(PlainDate::new(2026, 11, 25));
    let cx = host(cx, true, || {
        Calendar::new("cal")
            .default_value(PlainDate::new(2026, 11, 10).expect("a date"))
            .into_any_element()
    });
    assert!(fills(cx).contains(&palette().highlight));
    assert!(cx.update(|window, _| window.painted_shadows()).is_empty());
}

#[gpui::test]
fn today_ring_is_an_inset_shadow_outside_forced_colors(cx: &mut TestAppContext) {
    use rustryx_i18n::date::{PlainDate, set_today};
    set_today(PlainDate::new(2026, 11, 25));
    let cx = host(cx, false, || Calendar::new("cal").into_any_element());
    assert!(!cx.update(|window, _| window.painted_shadows()).is_empty());
}

// Upstream FieldStatus `base`: the dropped status fill keeps a CanvasText edge.
#[gpui::test]
fn forced_colors_a_field_status_keeps_its_edge(cx: &mut TestAppContext) {
    let cx = host(cx, true, || {
        FieldStatus::new("status", StatusType::Error, "Required").into_any_element()
    });
    assert!(borders(cx).contains(&palette().canvas_text));
    let cx2 = cx;
    // Outside forced colors no edge is drawn.
    cx2.update(|_, cx| system::set_forced_colors(None, cx));
    cx2.run_until_parked();
    assert!(!borders(cx2).contains(&palette().canvas_text));
}

// ---- Focus requests (upstream ref.focus()) -----------------------------------

#[gpui::test]
fn text_area_focus_moves_focus_into_the_field(cx: &mut TestAppContext) {
    let cx = host(cx, false, || {
        TextArea::new("notes", "Notes", "").into_any_element()
    });
    assert!(cx.update(|window, cx| window.focused(cx)).is_none());
    cx.update(|window, cx| TextArea::focus("notes", window, cx));
    cx.run_until_parked();
    assert!(cx.update(|window, cx| window.focused(cx)).is_some());
}

#[gpui::test]
fn number_input_focus_moves_focus_into_the_field(cx: &mut TestAppContext) {
    let cx = host(cx, false, || {
        NumberInput::new("qty", "Quantity", None).into_any_element()
    });
    cx.update(|window, cx| NumberInput::focus("qty", window, cx));
    cx.run_until_parked();
    assert!(cx.update(|window, cx| window.focused(cx)).is_some());
}

// NumberInput's natural width: an <input>'s default 20 characters.
#[gpui::test]
fn number_input_has_a_natural_width(cx: &mut TestAppContext) {
    let cx = host(cx, false, || {
        div()
            .flex()
            .child(
                div()
                    .debug_selector(|| "probe".into())
                    .child(NumberInput::new("qty", "Quantity", 3.)),
            )
            .into_any_element()
    });
    let width = cx.debug_bounds("probe").expect("the probe").size.width;
    assert!(
        width > px(120.),
        "a 20-character field, not its text: {width:?}"
    );
}

// ---- Section and LayoutContent -----------------------------------------------

// Upstream Section `nestedStyles`: inside a container it escapes the container's padding,
// and a child sized at 100% fills it.
#[gpui::test]
fn section_bleeds_past_its_container_and_a_full_height_child_fills_it(cx: &mut TestAppContext) {
    let cx = host(cx, false, || {
        Card::new()
            .child(
                Section::new()
                    .h(px(200.))
                    .child(div().debug_selector(|| "fill".into()).h_full().w(px(10.))),
            )
            .into_any_element()
    });
    let fill = cx.debug_bounds("fill").expect("the child");
    assert!(
        fill.size.height > px(150.),
        "fills the section: {:?}",
        fill.size
    );
    // The host's padding is 20; the section's own (spacing 4) is 16: the card's padding
    // is escaped.
    assert_eq!(fill.origin.x, px(36.));
}

// ---- CheckboxListItem ----------------------------------------------------------

// Upstream CheckboxListItem standalone mode: its own isChecked and onCheck, and a rich
// description.
#[gpui::test]
fn a_checkbox_list_item_stands_alone(cx: &mut TestAppContext) {
    let log: Rc<RefCell<Vec<bool>>> = Rc::default();
    let seen = log.clone();
    let cx = host(cx, false, move || {
        let seen = seen.clone();
        CheckboxListItem::new("Accept the terms")
            .id("accept")
            .description(div().child("Read them first"))
            .on_check(move |checked, _, _| seen.borrow_mut().push(checked))
            .into_any_element()
    });
    cx.simulate_click(point(px(40.), px(32.)), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(*log.borrow(), [true]);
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

// Upstream table-comparison ModelHeader: an HStack's bubbling onFocus and onBlur.
#[gpui::test]
fn a_stack_hears_focus_come_in_and_leave(cx: &mut TestAppContext) {
    use crate::layout::{Stack, StackDirection};
    let log: Rc<RefCell<Vec<&'static str>>> = Rc::default();
    let seen = log.clone();
    let cx = host(cx, false, move || {
        let (focus, blur) = (seen.clone(), seen.clone());
        div()
            .flex()
            .child(
                Stack::new(StackDirection::Horizontal)
                    .id("header")
                    .on_focus(move |_, _| focus.borrow_mut().push("focus"))
                    .on_blur(move |_, _| blur.borrow_mut().push("blur"))
                    .child(Button::new("inside", "Inside")),
            )
            .child(Button::new("outside", "Outside"))
            .into_any_element()
    });
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert_eq!(*log.borrow(), ["focus"]);
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert_eq!(*log.borrow(), ["focus", "blur"]);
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
    use crate::overlay::{HoverCardContentFn, HoverCardOptions, use_hover_card};
    use crate::table::{
        BodyRowProps, Table, TableColumn, TableItem, TablePlugin, TableRecord, TableRowContext,
        TableValue,
    };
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
    use crate::container_reveal::{ContainerRevealOptions, use_container_reveal};
    use crate::table::{
        BodyRowProps, Table, TableColumn, TableItem, TablePlugin, TableRecord, TableRowContext,
        TableValue,
    };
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

// Upstream useHoverCard `focusTrigger`: focus on the element itself opens the card.
#[gpui::test]
fn a_hover_card_opens_on_its_elements_own_focus(cx: &mut TestAppContext) {
    use crate::overlay::{FocusTrigger, HoverCardContentFn, HoverCardOptions, use_hover_card};
    #[derive(gpui::IntoElement)]
    struct Card(gpui::FocusHandle);
    impl gpui::RenderOnce for Card {
        fn render(self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
            let card = use_hover_card(
                "focus-card",
                HoverCardOptions {
                    focus_trigger: FocusTrigger::Always,
                    ..HoverCardOptions::default()
                },
                window,
                cx,
            );
            let content: HoverCardContentFn =
                Rc::new(|_, _| div().child("Card").into_any_element());
            let attach = card.attachment(Some(&self.0), content, window, cx);
            attach.apply(div().id("target").track_focus(&self.0).size(px(40.)))
        }
    }
    let focus = cx.update(|cx| cx.focus_handle());
    let f = focus.clone();
    let cx = host(cx, false, move || Card(f.clone()).into_any_element());
    cx.update(|window, _| window.activate_window());
    assert!(cx.debug_bounds("focus-card-surface").is_none());
    cx.update(|window, cx| focus.focus(window, cx));
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    assert!(
        cx.debug_bounds("focus-card-surface").is_some(),
        "focus opens it at once"
    );
}

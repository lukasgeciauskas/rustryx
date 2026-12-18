//! A press on a field's label (and its description) reaches its control, as a browser's
//! ~<label for>~ does: the control is focused, then clicked (KNOWN_ISSUES: "Pressing a
//! field's label doesn't focus its input").

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, Modifiers, ParentElement,
    Pixels, Point, Render, SharedString, StatefulInteractiveElement as _, Styled, TestAppContext,
    VisualTestContext, Window, div, point, px,
};

use super::*;
use crate::input::{NumberInput, TextArea, TextInput};

type Build = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

struct Host(Build);

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(16.))
            .p(px(20.))
            .size_full()
            .child((self.0)(window, cx))
    }
}

fn host(
    cx: &mut TestAppContext,
    build: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
) -> &mut VisualTestContext {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
        rustryx_primitives::editing::init(cx);
    });
    let build = Rc::new(build);
    let (_, cx) = cx.add_window_view(move |_, _| Host(build.clone()));
    cx.run_until_parked();
    // The control's place is recorded as it paints: one more frame.
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx
}

fn click(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

/// The text a field stores.
fn text_state() -> (
    Rc<RefCell<SharedString>>,
    impl Fn(SharedString, &mut Window, &mut App) + Clone + 'static,
) {
    let value: Rc<RefCell<SharedString>> = Rc::default();
    let store = {
        let value = value.clone();
        move |next: SharedString, window: &mut Window, _: &mut App| {
            *value.borrow_mut() = next;
            window.refresh();
        }
    };
    (value, store)
}

/// A field whose label sits at y 20 to about 40, its description under it.
fn label_at() -> Point<Pixels> {
    point(px(30.), px(28.))
}

// A TextInput's label focuses its input: typing goes into the field.
#[gpui::test]
fn a_text_inputs_label_focuses_it(cx: &mut TestAppContext) {
    let (value, store) = text_state();
    let cx = host(cx, {
        let value = value.clone();
        move |_, _| {
            TextInput::new("name", "Full name", value.borrow().clone())
                .width(px(300.))
                .on_change(store.clone())
                .into_any_element()
        }
    });
    assert!(cx.update(|window, cx| window.focused(cx).is_none()));
    click(cx, label_at());
    assert!(
        cx.update(|window, cx| window.focused(cx).is_some()),
        "the label focused the field"
    );
    cx.simulate_input("Ada");
    cx.run_until_parked();
    assert_eq!(value.borrow().as_ref(), "Ada");
}

// The description is part of the same target; a TextArea and a NumberInput behave alike.
#[gpui::test]
fn descriptions_and_other_fields_reach_their_controls(cx: &mut TestAppContext) {
    let (notes, store_notes) = text_state();
    let amount = Rc::new(Cell::new(None::<f64>));
    let cx = host(cx, {
        let (notes, amount) = (notes.clone(), amount.clone());
        move |_, _| {
            let amount = amount.clone();
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(
                    TextArea::new("notes", "Notes", notes.borrow().clone())
                        .description("Shown on the invoice")
                        .width(px(300.))
                        .on_change(store_notes.clone()),
                )
                .child(
                    div().debug_selector(|| "lots-field".into()).child(
                        NumberInput::new("lots", "Lot size", amount.get())
                            .width(px(300.))
                            .on_change(move |next, window, _| {
                                amount.set(next);
                                window.refresh();
                            }),
                    ),
                )
                .into_any_element()
        }
    });
    // The TextArea's description, under its label.
    click(cx, point(px(30.), px(46.)));
    cx.simulate_input("ok");
    cx.run_until_parked();
    assert_eq!(
        notes.borrow().as_ref(),
        "ok",
        "the description focused the text area"
    );
    let lots = cx.debug_bounds("lots-field").expect("the number field");
    click(cx, point(lots.origin.x + px(10.), lots.origin.y + px(8.)));
    cx.simulate_input("2");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(
        amount.get(),
        Some(2.),
        "the number field's label focused it"
    );
}

/// A Field around a pressable control, logging its clicks.
fn pressable_field(
    clicks: Rc<Cell<u32>>,
    disabled: bool,
    group: bool,
) -> impl Fn(&mut Window, &mut App) -> AnyElement + 'static {
    move |window, cx| {
        let focus = rustryx_primitives::control_focus(&"trigger".into(), window, cx);
        let clicks = clicks.clone();
        Field::new("plan", "Plan")
            .description("Billed monthly")
            .disabled(disabled)
            .group_label(group)
            .child(
                div()
                    .id("trigger")
                    .debug_selector(|| "trigger".into())
                    .track_focus(&focus)
                    .w(px(200.))
                    .h(px(32.))
                    .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
            )
            .into_any_element()
    }
}

// A popup trigger's label clicks it, as a label's simulated click does (a Selector opens).
#[gpui::test]
fn a_label_clicks_a_button_like_control(cx: &mut TestAppContext) {
    let clicks = Rc::new(Cell::new(0));
    let cx = host(cx, pressable_field(clicks.clone(), false, false));
    click(cx, label_at());
    assert_eq!(clicks.get(), 1, "the label clicked the control");
    assert!(
        cx.update(|window, cx| window.focused(cx).is_some()),
        "and focused it"
    );
    click(cx, point(px(30.), px(46.)));
    assert_eq!(clicks.get(), 2, "the description too");
}

// A disabled field's label, and a group's label, press nothing.
#[gpui::test]
fn disabled_and_group_labels_press_nothing(cx: &mut TestAppContext) {
    let clicks = Rc::new(Cell::new(0));
    let cx = host(cx, pressable_field(clicks.clone(), true, false));
    click(cx, label_at());
    assert_eq!(clicks.get(), 0);
    assert!(cx.update(|window, cx| window.focused(cx).is_none()));

    let mut app = TestAppContext::single();
    let group = Rc::new(Cell::new(0));
    let cx = host(&mut app, pressable_field(group.clone(), false, true));
    click(cx, label_at());
    assert_eq!(group.get(), 0, "a group's label names no one control");
}

//! HoldButton's tests: the pointer's and the keyboard's holds, early releases, reduced motion,
//! and what screen readers are told.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, Context, IntoElement, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton,
    ParentElement, Pixels, Point, Render, Styled, TestAppContext, VisualTestContext, Window, div,
    point, px,
};
use rustryx_primitives::Politeness;
use rustryx_primitives::announce::announcement;

use super::*;

struct Host(Rc<dyn Fn() -> AnyElement>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .items_start()
            .p(px(20.))
            .size_full()
            .child((self.0)())
    }
}

/// A 1.5 s hold button counting its confirmations, built further by `build`.
fn host(
    cx: &mut TestAppContext,
    build: impl Fn(HoldButton) -> HoldButton + 'static,
) -> (Rc<Cell<u32>>, &mut VisualTestContext) {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
    });
    let count = Rc::new(Cell::new(0));
    let counter = count.clone();
    let build = Rc::new(build);
    let (_, cx) = cx.add_window_view(move |_, _| {
        let (counter, build) = (counter.clone(), build.clone());
        Host(Rc::new(move || {
            let counter = counter.clone();
            build(
                HoldButton::new("close-all", "Hold to close all trades")
                    .on_confirm(move |_, _| counter.set(counter.get() + 1)),
            )
            .into_any_element()
        }))
    });
    cx.run_until_parked();
    (count, cx)
}

/// A point inside the button, which starts at (20, 20).
fn center(_: &mut VisualTestContext) -> Point<Pixels> {
    point(px(40.), px(30.))
}

fn advance(cx: &mut VisualTestContext, seconds: f32) {
    // In frames, as a held button redraws.
    let steps = (seconds / 0.05).round() as u32;
    for _ in 0..steps {
        cx.executor().advance_clock(Duration::from_millis(50));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

fn down(cx: &mut VisualTestContext) {
    let at = center(cx);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

fn up(cx: &mut VisualTestContext) {
    let at = center(cx);
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

fn key(cx: &mut VisualTestContext, key: &'static str, is_down: bool, is_held: bool) {
    let keystroke = Keystroke::parse(key).unwrap();
    if is_down {
        cx.simulate_event(KeyDownEvent {
            keystroke,
            is_held,
            prefer_character_input: false,
        });
    } else {
        cx.simulate_event(KeyUpEvent { keystroke });
    }
    cx.run_until_parked();
}

fn progress_width(cx: &mut VisualTestContext) -> Option<f32> {
    cx.debug_bounds("close-all-progress")
        .map(|b| f32::from(b.size.width))
}

fn polite(cx: &mut VisualTestContext) -> String {
    cx.update(|window, cx| announcement(Politeness::Polite, window, cx).to_string())
}

// The pointer's hold: the sweep fills as it is held, and the hold acts once, at its end.
#[gpui::test]
fn a_pointer_hold_confirms_once_at_the_end(cx: &mut TestAppContext) {
    let (count, cx) = host(cx, |b| b);
    assert_eq!(progress_width(cx), None, "no sweep at rest");
    down(cx);
    advance(cx, 0.75);
    let half = progress_width(cx).expect("the sweep shows while held");
    advance(cx, 0.35);
    let more = progress_width(cx).unwrap();
    assert!(more > half && half > 0., "it grows: {half} then {more}");
    assert_eq!(count.get(), 0, "not before its time");
    advance(cx, 0.5);
    assert_eq!(count.get(), 1, "held 1.5 s: done");
    assert_eq!(polite(cx), "Done.");
    assert_eq!(progress_width(cx), None, "the sweep ends with the hold");
    advance(cx, 2.);
    up(cx);
    assert_eq!(count.get(), 1, "once per hold");
}

// A theme styles the held button apart from the one at rest (`hold-button-held`), and only then.
#[gpui::test]
fn a_theme_draws_the_held_button_apart(cx: &mut TestAppContext) {
    use rustryx_theme::{ComponentRule, Declaration, StyleProp, Theme, material::rules};
    let tall = [Declaration::Style(StyleProp::Height(px(60.).into()))];
    let held = ComponentRule {
        when: vec![("variant".into(), "destructive".into())].into(),
        ..rules(&["hold-button-held"], &tall).remove(0)
    };
    let (_, cx) = host(cx, |b| b);
    cx.update(|_, cx| rustryx_theme::set_theme(Theme::default().with_rules([held]), cx));
    cx.run_until_parked();
    let height = |cx: &mut VisualTestContext| {
        cx.debug_bounds("close-all-progress")
            .map(|b| f32::from(b.size.height))
    };
    assert_eq!(height(cx), None, "at rest");
    down(cx);
    advance(cx, 0.5);
    assert_eq!(height(cx), Some(60.), "held: the rule's height");
    // Under the 32 px button at rest, inside the held one's 60: let go, it is no longer there.
    up(cx);
    cx.simulate_mouse_down(
        point(px(40.), px(70.)),
        MouseButton::Left,
        Modifiers::none(),
    );
    advance(cx, 0.2);
    assert_eq!(height(cx), None, "let go: as at rest");
}

// Letting go early cancels: nothing happens, then or later, and screen readers hear it.
#[gpui::test]
fn letting_go_early_does_nothing(cx: &mut TestAppContext) {
    let (count, cx) = host(cx, |b| b);
    down(cx);
    advance(cx, 0.6);
    up(cx);
    assert_eq!(polite(cx), "Let go too early. Nothing was done.");
    advance(cx, 2.);
    assert_eq!(count.get(), 0);
    assert_eq!(progress_width(cx), None);
    // A new hold starts over.
    down(cx);
    advance(cx, 1.0);
    assert_eq!(count.get(), 0, "the earlier 0.6 s doesn't count");
    advance(cx, 0.6);
    assert_eq!(count.get(), 1);
}

// The keyboard's hold: Space or Enter held down; the key's repeats don't restart it, and
// letting go early cancels.
#[gpui::test]
fn space_or_enter_held_confirms(cx: &mut TestAppContext) {
    let (count, cx) = host(cx, |b| b);
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    key(cx, "space", true, false);
    advance(cx, 0.5);
    key(cx, "space", true, true);
    advance(cx, 0.5);
    key(cx, "space", true, true);
    advance(cx, 0.6);
    assert_eq!(count.get(), 1, "Space held 1.5 s");
    key(cx, "space", false, false);

    key(cx, "enter", true, false);
    advance(cx, 0.8);
    key(cx, "enter", false, false);
    advance(cx, 1.);
    assert_eq!(count.get(), 1, "Enter let go early");
    assert!(polite(cx).ends_with("Let go too early. Nothing was done."));

    key(cx, "enter", true, false);
    advance(cx, 0.5);
    key(cx, "escape", true, false);
    advance(cx, 1.5);
    assert_eq!(count.get(), 1, "Escape cancels");

    key(cx, "enter", true, false);
    advance(cx, 1.6);
    assert_eq!(count.get(), 2, "Enter held 1.5 s");
}

// Reduced motion: no sweep, but the hold works the same.
#[gpui::test]
fn reduced_motion_holds_without_a_sweep(cx: &mut TestAppContext) {
    cx.update(|cx| rustryx_primitives::system::set_reduced_motion(true, cx));
    let (count, cx) = host(cx, |b| b);
    down(cx);
    advance(cx, 0.75);
    assert_eq!(progress_width(cx), None, "nothing sweeps");
    advance(cx, 0.8);
    assert_eq!(count.get(), 1);
}

// Disabled and loading buttons take no hold.
#[gpui::test]
fn an_inert_button_takes_no_hold(cx: &mut TestAppContext) {
    let (count, cx) = host(cx, |b| b.disabled(true));
    down(cx);
    advance(cx, 2.);
    up(cx);
    cx.simulate_keystrokes("tab");
    key(cx, "space", true, false);
    advance(cx, 2.);
    assert_eq!(count.get(), 0);
}

// Screen readers: a button named by its label and described by what to do, for how long.
#[gpui::test]
fn screen_readers_are_told_what_to_do(cx: &mut TestAppContext) {
    let (_, cx) = host(cx, |b| b.duration(Duration::from_secs(3)));
    assert!(cx.activate_accessibility());
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let tree = cx.accessibility_tree().expect("a tree");
    let (_, node) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.role() == gpui::Role::Button)
        .expect("the button");
    assert_eq!(node.label(), Some("Hold to close all trades"));
    assert_eq!(
        node.description(),
        Some(
            "Press and hold for 3 seconds, with the pointer or with Space or Enter held down. Letting go early does nothing."
        )
    );
    assert_eq!(
        HoldButton::instructions(DEFAULT_HOLD).as_ref(),
        "Press and hold for 1.5 seconds, with the pointer or with Space or Enter held down. Letting go early does nothing."
    );
}

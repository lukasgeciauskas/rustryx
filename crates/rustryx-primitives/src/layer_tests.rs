//! The layer stack's presence and depth (upstream `useLayerDismissal.test.tsx`'s
//! "presence" cases and `LayerDepthContext`), numbered after `family:overlay-dismissal`'s
//! FR items: FR2 and FR3 route a request to the top-most present layer, FR4 orders layers
//! by depth, and FR11 gives the top-most present layer its outside presses.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    Anchor, App, Context, IntoElement, Modifiers, Render, RenderOnce, TestAppContext,
    VisualTestContext, Window, div, point, prelude::*, px,
};

use super::{MODAL_DEPTH, layer, layer_depth, layer_dismissal, topmost_layer};
use crate::LayerDismissalHandle;

type Log = Rc<RefCell<Vec<&'static str>>>;

/// Two nested layers; the inner one answers presence from `present` when it has one.
/// `closes`: a dismissal closes the layer; else it is only logged.
struct Nested {
    outer: bool,
    inner: bool,
    present: Option<Rc<Cell<bool>>>,
    closes: bool,
    log: Log,
}

impl Render for Nested {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = div().size_full();
        if !self.outer {
            return root;
        }
        let entity = cx.entity();
        let closes = self.closes;
        let dismiss = |name: &'static str, inner: bool| {
            let log = self.log.clone();
            let entity = entity.clone();
            move |_: &mut Window, cx: &mut App| {
                log.borrow_mut().push(name);
                if closes {
                    entity.update(cx, |this, cx| {
                        if inner {
                            this.inner = false;
                        } else {
                            this.outer = false;
                        }
                        cx.notify();
                    });
                }
            }
        };
        let inner = self.inner.then(|| {
            let inner = layer(div().w(px(50.)).h(px(50.)), dismiss("inner", true))
                .anchor(point(px(100.), px(100.)), Anchor::TopLeft);
            match self.present.clone() {
                Some(present) => inner.is_present(move |_, _| present.get()),
                None => inner,
            }
        });
        root = root.child(
            layer(
                div().w(px(80.)).h(px(80.)).children(inner),
                dismiss("outer", false),
            )
            .anchor(point(px(0.), px(0.)), Anchor::TopLeft),
        );
        root
    }
}

fn open(
    cx: &mut TestAppContext,
    present: Option<Rc<Cell<bool>>>,
    closes: bool,
) -> (Log, &mut VisualTestContext) {
    let log = Log::default();
    let (_, cx) = cx.add_window_view({
        let log = log.clone();
        move |_, _| Nested {
            outer: true,
            inner: true,
            present,
            closes,
            log,
        }
    });
    cx.run_until_parked();
    (log, cx)
}

fn escape(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
}

// ---- FR2: an Escape goes to the top-most present layer -------------------------------

#[gpui::test]
fn fr2_skips_a_registered_layer_that_is_not_present(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, Some(Rc::new(Cell::new(false))), true);
    escape(cx);
    assert_eq!(
        *log.borrow(),
        ["outer"],
        "the press reaches the layer beneath"
    );
}

#[gpui::test]
fn fr2_a_present_layer_claims_the_press_over_the_one_beneath(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, Some(Rc::new(Cell::new(true))), true);
    escape(cx);
    assert_eq!(*log.borrow(), ["inner"]);
}

#[gpui::test]
fn fr2_presence_is_asked_at_press_time(cx: &mut TestAppContext) {
    let present = Rc::new(Cell::new(false));
    let (log, cx) = open(cx, Some(present.clone()), false);
    escape(cx);
    // No frame in between: the stack asks again at the press.
    present.set(true);
    escape(cx);
    present.set(false);
    escape(cx);
    assert_eq!(*log.borrow(), ["outer", "inner", "outer"]);
}

// ---- FR3: a close request asks the same top-most rule --------------------------------

/// A layer whose content holds an in-flow region that answers presence from `present`.
struct Region {
    handle: LayerDismissalHandle,
    present: Rc<Cell<bool>>,
    log: Log,
}

impl Render for Region {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let log = |name: &'static str| {
            let log = self.log.clone();
            move |_: &mut Window, _: &mut App| log.borrow_mut().push(name)
        };
        let present = self.present.clone();
        let region = layer_dismissal("region", div().w(px(60.)).h(px(60.)), log("region"))
            .handle(&self.handle)
            .is_present(move |_, _| present.get());
        div().size_full().child(
            layer(div().p(px(20.)).child(region), log("host"))
                .anchor(point(px(0.), px(0.)), Anchor::TopLeft),
        )
    }
}

#[gpui::test]
fn fr3_an_absent_region_is_not_topmost_and_the_host_takes_the_request(cx: &mut TestAppContext) {
    let (log, handle, present) = (
        Log::default(),
        LayerDismissalHandle::new(),
        Rc::new(Cell::new(false)),
    );
    let (_, cx) = cx.add_window_view({
        let (log, handle, present) = (log.clone(), handle.clone(), present.clone());
        move |_, _| Region {
            handle,
            present,
            log,
        }
    });
    cx.run_until_parked();
    assert!(!cx.update(|window, cx| handle.is_topmost(window, cx)));
    let top = cx.update(|window, cx| topmost_layer(window, cx));
    assert_eq!(top.and_then(|t| t.depth()), Some(1), "the host is on top");
    escape(cx);
    assert_eq!(*log.borrow(), ["host"]);
    present.set(true);
    assert!(cx.update(|window, cx| handle.is_topmost(window, cx)));
    escape(cx);
    assert_eq!(*log.borrow(), ["host", "region"]);
}

// ---- FR11: outside presses go to the top-most present layer --------------------------

#[gpui::test]
fn fr11_an_absent_layer_neither_light_dismisses_nor_counts_as_outside(cx: &mut TestAppContext) {
    let present = Rc::new(Cell::new(false));
    let (log, cx) = open(cx, Some(present.clone()), true);
    // On the absent inner layer: a layer above the outer one, so not outside it.
    cx.simulate_click(point(px(120.), px(120.)), Modifiers::none());
    cx.run_until_parked();
    assert!(log.borrow().is_empty(), "{:?}", log.borrow());
    // Outside both: the outer layer, the top-most present one, closes.
    cx.simulate_click(point(px(300.), px(300.)), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(*log.borrow(), ["outer"]);
}

#[gpui::test]
fn fr11_a_present_layer_takes_its_outside_press(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, Some(Rc::new(Cell::new(true))), true);
    cx.simulate_click(point(px(10.), px(10.)), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(*log.borrow(), ["inner"]);
}

// ---- FR4: depth -----------------------------------------------------------------------

type Seen = Rc<RefCell<Vec<(&'static str, usize)>>>;

/// Records the depth it renders at.
#[derive(IntoElement)]
struct Depth(&'static str, Seen);

impl RenderOnce for Depth {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        self.1.borrow_mut().push((self.0, layer_depth(cx)));
        div().size(px(4.))
    }
}

struct Depths(Seen);

impl Render for Depths {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let seen = &self.0;
        let probe = |name| Depth(name, seen.clone());
        let nested = layer(probe("nested"), |_, _| {});
        let in_modal = layer(probe("in-modal"), |_, _| {});
        div()
            .size_full()
            .child(probe("page"))
            .child(layer(div().child(probe("layer")).child(nested), |_, _| {}))
            .child(
                layer(div().child(probe("modal")).child(in_modal), |_, _| {})
                    .modal()
                    .anchor(point(px(200.), px(0.)), Anchor::TopLeft),
            )
            .child(
                layer(probe("min-depth"), |_, _| {})
                    .min_depth(7)
                    .anchor(point(px(300.), px(0.)), Anchor::TopLeft),
            )
    }
}

#[gpui::test]
fn fr4_layer_depth_reads_the_depth_content_renders_at(cx: &mut TestAppContext) {
    let seen = Seen::default();
    let (_, cx) = cx.add_window_view({
        let seen = seen.clone();
        move |_, _| Depths(seen)
    });
    cx.run_until_parked();
    let depth = |name: &str| {
        seen.borrow()
            .iter()
            .rev()
            .find(|(n, _)| *n == name)
            .map(|(_, d)| *d)
            .unwrap_or_else(|| panic!("{name} rendered"))
    };
    assert_eq!(depth("page"), 0, "outside every layer");
    assert_eq!(depth("layer"), 1);
    assert_eq!(depth("nested"), 2, "one deeper for each layer");
    assert_eq!(
        depth("modal"),
        MODAL_DEPTH,
        "a modal is above any non-modal nesting"
    );
    assert_eq!(depth("in-modal"), MODAL_DEPTH + 1);
    assert_eq!(depth("min-depth"), 7);
    let _ = cx;
}

#[gpui::test]
fn fr4_an_open_layer_reads_its_depth_until_it_closes(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, None, true);
    let inner = cx
        .update(|window, cx| topmost_layer(window, cx))
        .expect("a layer is open");
    assert_eq!(inner.depth(), Some(2), "the nested layer is on top");
    assert!(inner.is_open());
    escape(cx);
    assert_eq!(*log.borrow(), ["inner"]);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(!inner.is_open(), "it closed");
    assert_eq!(inner.depth(), None);
    let outer = cx.update(|window, cx| topmost_layer(window, cx));
    assert_eq!(outer.as_ref().and_then(|o| o.depth()), Some(1));
    assert_ne!(outer, Some(inner));
}

/// Two unrelated layers, the later one first raised by `raise`.
struct Siblings {
    raise: Rc<Cell<usize>>,
    log: Log,
}

impl Render for Siblings {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let log = |name: &'static str| {
            let log = self.log.clone();
            move |_: &mut Window, _: &mut App| log.borrow_mut().push(name)
        };
        let surface = |name: &'static str| {
            div()
                .debug_selector(move || name.into())
                .w(px(60.))
                .h(px(60.))
        };
        div()
            .size_full()
            .child(
                layer(surface("first"), log("first"))
                    .min_depth(self.raise.get())
                    .anchor(point(px(0.), px(0.)), Anchor::TopLeft),
            )
            .child(
                layer(surface("second"), log("second"))
                    .anchor(point(px(20.), px(20.)), Anchor::TopLeft),
            )
    }
}

#[gpui::test]
fn fr4_a_layer_whose_depth_changes_reranks_and_draws_at_it(cx: &mut TestAppContext) {
    let (raise, log) = (Rc::new(Cell::new(0)), Log::default());
    let (_, cx) = cx.add_window_view({
        let (raise, log) = (raise.clone(), log.clone());
        move |_, _| Siblings { raise, log }
    });
    cx.update(|window, _| {
        window.set_record_painted_elements(true);
        window.refresh();
    });
    cx.run_until_parked();
    let order = |cx: &mut VisualTestContext| {
        let painted = cx.update(|window, _| window.painted_elements().to_vec());
        let at = |name: &str| {
            painted
                .iter()
                .position(|e| e.selector.as_deref() == Some(name))
                .unwrap_or_else(|| panic!("{name} painted"))
        };
        at("first") < at("second")
    };
    assert!(order(cx), "the later of two unrelated layers draws above");
    escape(cx);
    assert_eq!(*log.borrow(), ["second"], "and takes the press");
    raise.set(3);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(!order(cx), "the raised layer draws above");
    escape(cx);
    assert_eq!(*log.borrow(), ["second", "first"], "and ranks above");
}

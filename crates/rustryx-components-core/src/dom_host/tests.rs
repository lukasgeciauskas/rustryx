//! DomHost's and Turnstile's tests: GPUI's test platform records DOM overlays as the web
//! shows them (fork patch R46), and `set_dom_overlays_supported(Some(false))` takes the
//! native path. Nothing here loads anything: no network.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, DomOverlay, DomOverlayEvent, DomOverlayKind,
    InteractiveElement as _, IntoElement, ParentElement, Pixels, Render, SharedString, Styled,
    TestAppContext, VisualTestContext, Window, div, point, px, size,
};
use rustryx_theme::ThemeMode;

use super::turnstile::{STATES, State, handle};
use super::*;

type Build = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

struct Host(Build);

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .items_start()
            .p(px(20.))
            .size_full()
            .child((self.0)(window, cx))
            .child(
                div()
                    .debug_selector(|| "after".into())
                    .w(px(10.))
                    .h(px(10.)),
            )
    }
}

fn host(
    cx: &mut TestAppContext,
    build: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
) -> &mut VisualTestContext {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
    });
    let build: Build = Rc::new(build);
    let (_, cx) = cx.add_window_view(move |_, _| Host(build.clone()));
    cx.run_until_parked();
    cx
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
}

fn host_overlay(cx: &VisualTestContext, name: &str) -> Option<DomOverlay> {
    cx.dom_overlays()
        .into_iter()
        .find(|o| matches!(&o.kind, DomOverlayKind::Host { name: n } if n.as_ref() == name))
}

fn state(name: &str) -> gpui::Entity<State> {
    STATES
        .with(|states| states.borrow().get(name).and_then(|s| s.upgrade()))
        .unwrap_or_else(|| panic!("no Turnstile {name}"))
}

fn after(cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds("after").expect("the element after it")
}

// DomHost: the hosted element shows at the box, in the focus order, under the box's node.
#[gpui::test]
fn a_dom_host_sits_at_its_box_and_takes_the_focus(cx: &mut TestAppContext) {
    let cx = host(cx, |_, _| {
        DomHost::new("color-input")
            .label("Highlight color")
            .w(px(64.))
            .h(px(32.))
            .into_any_element()
    });
    let overlay = host_overlay(cx, "color-input").expect("the host reaches the platform");
    assert_eq!(overlay.bounds, rect(20., 20., 64., 32.));
    assert_eq!(overlay.clip, overlay.bounds);
    assert!(!overlay.focused);
    assert_eq!(after(cx).origin.y, px(52.), "the box takes its room");

    // Tab reaches it; the page's focus in it comes back as the box's.
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert!(
        host_overlay(cx, "color-input").unwrap().focused,
        "Tab focuses it"
    );
    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked();
    assert!(!host_overlay(cx, "color-input").unwrap().focused);
    assert!(
        cx.simulate_dom_overlay_event(DomOverlayEvent::Focus(gpui::dom_host_overlay_id(
            "color-input"
        )))
    );
    cx.run_until_parked();
    assert!(host_overlay(cx, "color-input").unwrap().focused);

    // Its node names it, where the hosted element joins the tree.
    assert!(cx.activate_accessibility());
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let tree = cx.accessibility_tree().expect("a tree");
    let (node, _) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Highlight color"))
        .expect("the host's node");
    assert_eq!(
        host_overlay(cx, "color-input").unwrap().a11y_node,
        Some(node.0)
    );
}

// DomHost: not focusable, it stays out of the focus order.
#[gpui::test]
fn an_unfocusable_dom_host_is_no_tab_stop(cx: &mut TestAppContext) {
    let cx = host(cx, |_, _| {
        DomHost::new("video")
            .focusable(false)
            .w(px(64.))
            .h(px(32.))
            .into_any_element()
    });
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert!(!host_overlay(cx, "video").unwrap().focused);
}

// DomHost natively: the fallback draws, and no DOM element is asked for.
#[gpui::test]
fn natively_a_dom_host_draws_its_fallback(cx: &mut TestAppContext) {
    cx.update(|cx| rustryx_primitives::set_dom_overlays_supported(Some(false), cx));
    let cx = host(cx, |_, _| {
        DomHost::new("color-input")
            .w(px(64.))
            .h(px(32.))
            .fallback(
                div()
                    .debug_selector(|| "fallback".into())
                    .w(px(100.))
                    .h(px(20.)),
            )
            .into_any_element()
    });
    assert!(cx.dom_overlays().is_empty());
    assert_eq!(cx.debug_bounds("fallback"), Some(rect(20., 20., 100., 20.)));
    assert_eq!(after(cx).origin.y, px(40.));
}

/// A Turnstile whose size, theme and reset key a test changes, logging its callbacks.
#[derive(Clone)]
struct Widget {
    size: Rc<RefCell<TurnstileSize>>,
    theme: Rc<RefCell<Option<TurnstileTheme>>>,
    reset: Rc<RefCell<u64>>,
    width: Rc<RefCell<f32>>,
    log: Rc<RefCell<Vec<String>>>,
}

impl Widget {
    fn new() -> Self {
        Widget {
            size: Rc::new(RefCell::new(TurnstileSize::Normal)),
            theme: Rc::default(),
            reset: Rc::default(),
            width: Rc::new(RefCell::new(500.)),
            log: Rc::default(),
        }
    }

    fn build(&self) -> impl Fn(&mut Window, &mut App) -> AnyElement + 'static {
        let this = self.clone();
        move |_, _| {
            let (tokens, errors) = (this.log.clone(), this.log.clone());
            let mut turnstile = Turnstile::new("sign-in", TURNSTILE_TEST_SITE_KEY)
                .size(*this.size.borrow())
                .reset_key(*this.reset.borrow())
                .on_token(move |token, _, _| {
                    tokens
                        .borrow_mut()
                        .push(format!("token {}", token.as_deref().unwrap_or("none")))
                })
                .on_error(move |code, _, _| errors.borrow_mut().push(format!("error {code}")));
            if let Some(theme) = *this.theme.borrow() {
                turnstile = turnstile.theme(theme);
            }
            div()
                .w(px(*this.width.borrow()))
                .child(turnstile)
                .into_any_element()
        }
    }

    fn log(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
}

fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn report(cx: &mut VisualTestContext, event: TurnstileEvent) {
    let state = state("rustryx-turnstile-sign-in");
    cx.update(|window, cx| handle(&state, event, window, cx));
    cx.run_until_parked();
}

// Turnstile's placement: the widget's size as the box, at its place in the layout.
#[gpui::test]
fn turnstile_takes_the_widgets_size(cx: &mut TestAppContext) {
    let widget = Widget::new();
    let cx = host(cx, widget.build());
    let name = Turnstile::host_name(&"sign-in".into());
    assert_eq!(name.as_ref(), "rustryx-turnstile-sign-in");
    let at = |cx: &VisualTestContext| host_overlay(cx, &name).expect("the widget's host").bounds;
    assert_eq!(at(cx), rect(20., 20., 300., 65.), "normal: 300 by 65");
    assert_eq!(after(cx).origin.y, px(85.));
    *widget.size.borrow_mut() = TurnstileSize::Compact;
    redraw(cx);
    assert_eq!(at(cx), rect(20., 20., 150., 140.), "compact: 150 by 140");
    *widget.size.borrow_mut() = TurnstileSize::Flexible;
    redraw(cx);
    assert_eq!(
        at(cx),
        rect(20., 20., 500., 65.),
        "flexible: the container's width"
    );
    *widget.width.borrow_mut() = 200.;
    redraw(cx);
    assert_eq!(at(cx).size.width, px(300.), "flexible: at least 300 px");
}

// Turnstile renders a new widget when its theme, size or reset key changes, and the old
// widget's token goes with it.
#[gpui::test]
fn turnstile_renders_again_on_a_theme_or_size_change(cx: &mut TestAppContext) {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_theme::set_mode(ThemeMode::Dark, cx);
    });
    let widget = Widget::new();
    let cx = host(cx, widget.build());
    let read = |cx: &mut VisualTestContext| {
        let state = state("rustryx-turnstile-sign-in");
        cx.read(|cx| {
            let s = state.read(cx);
            (
                s.renders,
                s.config.as_ref().map(|c| (c.theme, c.size, c.reset_key)),
            )
        })
    };
    assert_eq!(
        read(cx),
        (1, Some((TurnstileTheme::Dark, TurnstileSize::Normal, 0))),
        "the app's dark mode"
    );
    redraw(cx);
    redraw(cx);
    assert_eq!(read(cx).0, 1, "frames alone render nothing new");

    report(cx, TurnstileEvent::Token("tok-1".into()));
    assert_eq!(widget.log(), ["token tok-1"]);

    cx.update(|_, cx| rustryx_theme::set_mode(ThemeMode::Light, cx));
    cx.run_until_parked();
    assert_eq!(
        read(cx),
        (2, Some((TurnstileTheme::Light, TurnstileSize::Normal, 0))),
        "light mode, a new widget"
    );
    assert_eq!(
        widget.log(),
        ["token tok-1", "token none"],
        "its token went with the old one"
    );

    *widget.size.borrow_mut() = TurnstileSize::Compact;
    redraw(cx);
    assert_eq!(
        read(cx),
        (3, Some((TurnstileTheme::Light, TurnstileSize::Compact, 0)))
    );
    *widget.theme.borrow_mut() = Some(TurnstileTheme::Auto);
    redraw(cx);
    assert_eq!(
        read(cx).1.unwrap().0,
        TurnstileTheme::Auto,
        "a set theme wins"
    );
    *widget.reset.borrow_mut() = 1;
    redraw(cx);
    assert_eq!(
        read(cx),
        (5, Some((TurnstileTheme::Auto, TurnstileSize::Compact, 1))),
        "a new key, a new widget"
    );
    assert_eq!(widget.log().len(), 2, "no token to lose since");
}

// Turnstile's callbacks: a token, then none when it expires; an error code; a script that
// didn't load.
#[gpui::test]
fn turnstile_reports_tokens_and_errors(cx: &mut TestAppContext) {
    let widget = Widget::new();
    let cx = host(cx, widget.build());
    report(cx, TurnstileEvent::Token("tok-1".into()));
    report(cx, TurnstileEvent::Expired);
    report(cx, TurnstileEvent::Expired);
    report(cx, TurnstileEvent::Token("tok-2".into()));
    report(cx, TurnstileEvent::Error("110200".into()));
    report(cx, TurnstileEvent::Timeout);
    report(cx, TurnstileEvent::Unavailable);
    assert_eq!(
        widget.log(),
        [
            "token tok-1",
            "token none",
            "token tok-2",
            "token none",
            "error 110200",
            "error unavailable",
        ],
        "each change of token once; every error"
    );
    let token = cx.read(|cx| state("rustryx-turnstile-sign-in").read(cx).token.clone());
    assert_eq!(token, None::<SharedString>);
}

// Turnstile natively: nothing at all, no box and no DOM element; the app takes another path.
#[gpui::test]
fn natively_turnstile_renders_nothing(cx: &mut TestAppContext) {
    cx.update(|cx| rustryx_primitives::set_dom_overlays_supported(Some(false), cx));
    let widget = Widget::new();
    let cx = host(cx, widget.build());
    assert!(cx.dom_overlays().is_empty());
    assert_eq!(after(cx).origin.y, px(20.), "it takes no room");
    assert!(!cx.update(|window, cx| Turnstile::is_supported(window, cx)));
}

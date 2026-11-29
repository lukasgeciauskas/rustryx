//! Upstream \`Tour.test.tsx\` and \`Tour.announcement.test.tsx\` (\`spec:AST-119\` FR1–FR17,
//! \`component:Tour\` FR1 and AR1), on GPUI's test platform.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, Context, Entity, FocusHandle, Modifiers, Render, ScrollHandle, SharedString,
    TestAppContext, VisualTestContext, Window, div, point, px,
};
use rustryx_primitives::anchor::ScrollRoot;
use rustryx_primitives::announce::announcement;
use rustryx_primitives::{Politeness, announcer, provide, set_reduced_motion};

use super::*;

thread_local! {
    static STATES: RefCell<HashMap<String, Entity<TourState>>> = RefCell::default();
}

/// Keeps each Tour's state where a test can read it.
pub(crate) fn record_state(key: &str, state: &Entity<TourState>, _cx: &mut App) {
    STATES.with(|s| s.borrow_mut().insert(key.to_string(), state.clone()));
}

fn tour_state() -> Entity<TourState> {
    STATES.with(|s| s.borrow().get("tour").cloned().expect("the tour rendered"))
}

type Log = Rc<RefCell<Vec<String>>>;
type MakeSteps = Rc<dyn Fn(&[TourAnchor; 3]) -> Vec<TourStep>>;
type Configure = Rc<dyn Fn(Tour, &Log) -> Tour>;

/// Upstream's \`Harness\`: three anchors, a control that sets the second step, and a tour
/// whose callbacks the page follows.
struct Page {
    active: Option<SharedString>,
    second: bool,
    omit: Vec<&'static str>,
    make: Option<MakeSteps>,
    configure: Configure,
    /// The page takes the ids and ends the tour reports.
    follows: bool,
    /// The second anchor takes no focus as an anchor (a card).
    plain_second: bool,
    log: Log,
    before: FocusHandle,
    first: FocusHandle,
    second_focus: FocusHandle,
    third: FocusHandle,
    elsewhere: FocusHandle,
}

impl Page {
    fn new(cx: &mut Context<Self>) -> Self {
        Page {
            active: Some("one".into()),
            second: true,
            omit: Vec::new(),
            make: None,
            configure: Rc::new(|tour, _| tour),
            follows: true,
            plain_second: false,
            log: Log::default(),
            before: cx.focus_handle().tab_stop(true),
            first: cx.focus_handle().tab_stop(true),
            second_focus: cx.focus_handle().tab_stop(true),
            third: cx.focus_handle().tab_stop(true),
            elsewhere: cx.focus_handle().tab_stop(true),
        }
    }
}

fn set_active(page: &gpui::WeakEntity<Page>, id: Option<&str>, cx: &mut App) {
    let id = id.map(SharedString::from);
    page.update(cx, |p, cx| {
        p.active = id;
        cx.notify();
    })
    .ok();
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let anchors = [
            TourAnchor::new("first"),
            TourAnchor::new("second"),
            TourAnchor::new("third"),
        ];
        let steps = match &self.make {
            Some(make) => make(&anchors),
            None => vec![
                TourStep::new("one", "First title")
                    .body("First body")
                    .anchor(&anchors[0]),
                TourStep::new("two", "Second title")
                    .body("Second body")
                    .anchor(&anchors[1]),
                TourStep::new("three", "Third title").anchor(&anchors[2]),
            ]
            .into_iter()
            .filter(|s| !self.omit.contains(&s.id().as_ref()))
            .collect(),
        };
        let this = cx.entity().downgrade();
        let control = |id: &'static str, focus: &FocusHandle, sets: Option<&'static str>| {
            let this = this.clone();
            div()
                .id(id)
                .debug_selector(move || id.into())
                .track_focus(focus)
                .w(px(80.))
                .h(px(32.))
                .on_click(move |_, _, cx| {
                    if let Some(sets) = sets {
                        set_active(&this, Some(sets), cx);
                    }
                })
        };
        let (log_change, log_end) = (self.log.clone(), self.log.clone());
        let (this_change, this_end) = (this.clone(), this.clone());
        let follows = self.follows;
        let tour = Tour::new(
            "tour",
            steps,
            self.active.clone(),
            move |id, _, cx| {
                log_change.borrow_mut().push(format!("change:{id}"));
                if follows {
                    set_active(&this_change, Some(&id), cx);
                }
            },
            move |reason, _, cx| {
                log_end
                    .borrow_mut()
                    .push(format!("end:{}", reason.as_str()));
                if follows {
                    set_active(&this_end, None, cx);
                }
            },
        );
        let tour = (self.configure)(tour, &self.log);
        div()
            .size_full()
            .p(px(40.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(control("before", &self.before, None))
            .child(
                div()
                    .flex()
                    .gap(px(16.))
                    .child(
                        anchors[0]
                            .wrap(control("first-anchor", &self.first, Some("one")))
                            .focus(&self.first),
                    )
                    .children(self.second.then(|| {
                        let anchor = anchors[1].wrap(control(
                            "second-anchor",
                            &self.second_focus,
                            Some("three"),
                        ));
                        if self.plain_second {
                            anchor
                        } else {
                            anchor.focus(&self.second_focus)
                        }
                    }))
                    .child(
                        anchors[2]
                            .wrap(control("third-anchor", &self.third, None))
                            .focus(&self.third),
                    )
                    .child(control("go-two", &self.elsewhere, Some("two"))),
            )
            .child(tour)
            .child(announcer())
    }
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..8 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

fn open(
    cx: &mut TestAppContext,
    setup: impl FnOnce(&mut Page),
) -> (Entity<Page>, &mut VisualTestContext) {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
    });
    let (page, cx) = cx.add_window_view(|_, cx| {
        let mut page = Page::new(cx);
        setup(&mut page);
        page
    });
    cx.update(|window, _| window.activate_window());
    settle(cx);
    (page, cx)
}

fn update(page: &Entity<Page>, cx: &mut VisualTestContext, f: impl FnOnce(&mut Page)) {
    cx.update(|_, cx| {
        page.update(cx, |p, cx| {
            f(p);
            cx.notify();
        })
    });
    settle(cx);
}

fn log(page: &Entity<Page>, cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|_, cx| page.read(cx).log.borrow().clone())
}

fn clear_log(page: &Entity<Page>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| page.read(cx).log.borrow_mut().clear());
}

/// The step that shows, as the Tour keeps it.
fn shown(cx: &mut VisualTestContext) -> Option<String> {
    let state = tour_state();
    cx.update(|_, cx| state.read(cx).shown.as_ref().map(|s| s.id.to_string()))
}

fn pending(cx: &mut VisualTestContext) -> bool {
    let state = tour_state();
    cx.update(|_, cx| state.read(cx).pending)
}

fn drawn(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let b = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"));
    cx.simulate_click(b.center(), Modifiers::none());
    settle(cx);
}

fn keys(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

/// A key down and up, as a person presses it (a Button's keyboard click fires on the up).
fn press(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = gpui::Keystroke::parse(key).expect("a keystroke");
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui::KeyUpEvent { keystroke });
    settle(cx);
}

fn focus(cx: &mut VisualTestContext, handle: &FocusHandle) {
    let handle = handle.clone();
    cx.update(|window, cx| handle.focus(window, cx));
    settle(cx);
}

fn focused(cx: &mut VisualTestContext, handle: &FocusHandle) -> bool {
    let handle = handle.clone();
    cx.update(|window, _| handle.is_focused(window))
}

fn in_callout(cx: &mut VisualTestContext) -> bool {
    let state = tour_state();
    cx.update(|window, cx| state.read(cx).region.contains_focused(window, cx))
}

fn heading_focused(cx: &mut VisualTestContext) -> bool {
    let state = tour_state();
    cx.update(|window, cx| state.read(cx).heading.is_focused(window))
}

fn handles(page: &Entity<Page>, cx: &mut VisualTestContext) -> [FocusHandle; 5] {
    cx.update(|_, cx| {
        let p = page.read(cx);
        [
            p.before.clone(),
            p.first.clone(),
            p.second_focus.clone(),
            p.third.clone(),
            p.elsewhere.clone(),
        ]
    })
}

fn polite(cx: &mut VisualTestContext) -> String {
    cx.update(|window, cx| announcement(Politeness::Polite, window, cx).to_string())
}

fn ids(list: &[&str]) -> Vec<SharedString> {
    list.iter()
        .map(|s| SharedString::from(s.to_string()))
        .collect()
}

// --- FR1–FR3: steps ---------------------------------------------------------------

#[gpui::test]
fn fr1_renders_nothing_while_active_id_is_none(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |p| p.active = None);
    assert_eq!(shown(cx), None);
    assert!(!drawn(cx, "tour-callout"));
}

#[gpui::test]
fn fr1_shows_the_active_step_with_its_title_and_body(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |_| {});
    assert_eq!(shown(cx).as_deref(), Some("one"));
    assert!(drawn(cx, "tour-callout"));
    assert!(drawn(cx, "tour-heading"));
    assert!(drawn(cx, "tour-body"));
}

#[test]
fn fr1_ignores_the_later_of_two_steps_that_share_an_id() {
    let steps = unique_steps(vec![
        TourStep::new("one", "First title"),
        TourStep::new("one", "Copy"),
        TourStep::new("two", "Second title"),
    ]);
    let titles: Vec<_> = steps.iter().map(|s| s.title().to_string()).collect();
    assert_eq!(titles, ["First title", "Second title"]);
}

#[gpui::test]
fn fr1_a_duplicate_step_is_not_counted(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |p| {
        p.make = Some(Rc::new(|a| {
            vec![
                TourStep::new("one", "First title").anchor(&a[0]),
                TourStep::new("one", "Copy").anchor(&a[2]),
            ]
        }))
    });
    // One step: it is the last, so it shows Done.
    assert!(drawn(cx, "tour-done"));
    assert!(!drawn(cx, "tour-next"));
}

#[gpui::test]
fn fr2_counts_only_the_steps_in_the_array(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| {
        p.omit = vec!["two"];
        p.configure = Rc::new(|tour, _| tour.step_count(true));
    });
    assert!(drawn(cx, "tour-step-count"));
    let i18n = rustryx_i18n::english();
    assert_eq!(step_count_text(&i18n, 0, 2).as_ref(), "1 of 2");
    click(cx, "tour-next");
    assert_eq!(log(&page, cx), ["change:three"]);
    assert_eq!(shown(cx).as_deref(), Some("three"));
    assert_eq!(step_count_text(&i18n, 1, 2).as_ref(), "2 of 2");
    assert!(drawn(cx, "tour-done"));
}

#[test]
fn fr3_promotion_rules() {
    let known = ids(&["one", "two", "three"]);
    let two: SharedString = "two".into();
    // The active step left: the next one that stays takes its place.
    let p = resolve_promotion(&known, None, Some(&two), &ids(&["one", "three"]));
    assert_eq!(
        p,
        Some(Promotion {
            from: two.clone(),
            to: Some("three".into())
        })
    );
    assert_eq!(
        effective_id(Some(&two), &ids(&["one", "three"]), p.as_ref()).as_deref(),
        Some("three")
    );
    // Steps before it that leave with it are passed over.
    let p = resolve_promotion(&known, None, Some(&two), &ids(&["three"]));
    assert_eq!(p.and_then(|p| p.to).as_deref(), Some("three"));
    // With no step after it, none takes its place.
    let p = resolve_promotion(&known, None, Some(&two), &ids(&["new", "one"]));
    assert_eq!(
        p,
        Some(Promotion {
            from: two.clone(),
            to: None
        })
    );
    // An id that was never a step is no promotion.
    assert_eq!(
        resolve_promotion(&known, None, Some(&"nowhere".into()), &ids(&["one"])),
        None
    );
    // The app took the id: no promotion.
    assert_eq!(resolve_promotion(&known, None, Some(&two), &known), None);
}

#[gpui::test]
fn fr3_moves_to_the_step_that_follows_an_active_step_that_leaves(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| p.active = Some("two".into()));
    update(&page, cx, |p| p.omit = vec!["two"]);
    assert_eq!(log(&page, cx), ["change:three"]);
    assert_eq!(shown(cx).as_deref(), Some("three"));
}

#[gpui::test]
fn fr3_ends_as_complete_when_the_active_last_step_leaves(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| p.active = Some("three".into()));
    update(&page, cx, |p| p.omit = vec!["three"]);
    assert_eq!(log(&page, cx), ["end:complete"]);
    assert_eq!(shown(cx), None);
}

#[gpui::test]
fn fr3_moves_past_earlier_steps_that_leave_with_the_active_one(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| p.active = Some("two".into()));
    update(&page, cx, |p| p.omit = vec!["one", "two"]);
    assert_eq!(log(&page, cx), ["change:three"]);
    assert_eq!(shown(cx).as_deref(), Some("three"));
}

#[gpui::test]
fn fr3_shows_the_promoted_step_until_the_app_takes_it(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| {
        p.active = Some("two".into());
        p.follows = false;
    });
    update(&page, cx, |p| p.omit = vec!["two"]);
    assert_eq!(log(&page, cx), ["change:three"]);
    assert_eq!(shown(cx).as_deref(), Some("three"));
}

// --- FR4, FR5, FR12: controls --------------------------------------------------------

#[gpui::test]
fn fr4_fr12_moves_with_next_and_back_and_ends_with_done(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |_| {});
    assert!(!drawn(cx, "tour-back"));
    click(cx, "tour-next");
    assert_eq!(shown(cx).as_deref(), Some("two"));
    click(cx, "tour-back");
    assert_eq!(shown(cx).as_deref(), Some("one"));
    click(cx, "tour-next");
    click(cx, "tour-next");
    assert_eq!(shown(cx).as_deref(), Some("three"));
    assert!(!drawn(cx, "tour-next"));
    click(cx, "tour-done");
    assert_eq!(
        log(&page, cx),
        [
            "change:two",
            "change:one",
            "change:two",
            "change:three",
            "end:complete"
        ]
    );
    assert_eq!(shown(cx), None);
    assert!(!drawn(cx, "tour-callout"));
}

#[gpui::test]
fn fr5_fr12_reports_close_and_skip(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| {
        p.configure = Rc::new(|tour, _| tour.skip_button(true))
    });
    click(cx, "tour-close");
    update(&page, cx, |p| p.active = Some("one".into()));
    click(cx, "tour-skip");
    assert_eq!(log(&page, cx), ["end:close", "end:skip"]);
}

#[gpui::test]
fn fr12_hides_skip_and_the_count_unless_asked(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |_| {});
    assert!(!drawn(cx, "tour-skip"));
    assert!(!drawn(cx, "tour-step-count"));
}

#[gpui::test]
fn fr4_shows_the_step_the_app_sets_from_its_own_handler(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |_| {});
    click(cx, "go-two");
    assert_eq!(shown(cx).as_deref(), Some("two"));
    // The anchor's own click handler sets the next step.
    click(cx, "second-anchor");
    assert_eq!(shown(cx).as_deref(), Some("three"));
    assert!(log(&page, cx).is_empty());
}

#[gpui::test]
fn fr4_reports_a_move_and_an_end_and_keeps_the_step_until_the_app_takes_them(
    cx: &mut TestAppContext,
) {
    let (page, cx) = open(cx, |p| p.follows = false);
    click(cx, "tour-next");
    click(cx, "tour-close");
    assert_eq!(log(&page, cx), ["change:two", "end:close"]);
    assert_eq!(shown(cx).as_deref(), Some("one"));
}

#[gpui::test]
fn fr4_renders_nothing_for_an_active_id_that_matches_no_step(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| p.active = Some("nowhere".into()));
    assert_eq!(shown(cx), None);
    assert!(!drawn(cx, "tour-callout"));
    assert!(log(&page, cx).is_empty());
}

// --- FR6, FR13: anchors and the ring -------------------------------------------------

#[gpui::test]
fn fr6_fr13_a_step_without_an_anchor_shows_centered_with_no_ring(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |p| {
        p.make = Some(Rc::new(|a| {
            vec![
                TourStep::new("one", "First title").anchor(&a[0]),
                TourStep::new("free", "No anchor"),
            ]
        }))
    });
    assert!(drawn(cx, "tour-highlight"));
    click(cx, "tour-next");
    assert_eq!(shown(cx).as_deref(), Some("free"));
    assert!(!drawn(cx, "tour-highlight"));
    let callout = cx
        .debug_bounds("tour-callout")
        .expect("the callout is drawn");
    let viewport = cx.update(|window, _| window.viewport_size());
    let center = callout.center();
    assert!((center.x - viewport.width / 2.).abs() < px(1.));
    assert!((center.y - viewport.height / 2.).abs() < px(1.));
}

#[gpui::test]
fn fr6_the_callout_sits_below_its_anchor_by_default(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |_| {});
    let anchor = cx.debug_bounds("first-anchor").unwrap();
    let callout = cx.debug_bounds("tour-callout").unwrap();
    assert!(callout.top() > anchor.bottom());
    // Aligned to the anchor's start.
    assert_eq!(callout.left(), anchor.left());
}

#[gpui::test]
fn fr13_the_ring_surrounds_the_anchor_and_the_backdrop_dims(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |_| {});
    let anchor = cx.debug_bounds("first-anchor").unwrap();
    let ring = cx.debug_bounds("tour-highlight").unwrap();
    assert!(ring.left() < anchor.left() && ring.right() > anchor.right());
    assert!(ring.top() < anchor.top() && ring.bottom() > anchor.bottom());
    assert!(!drawn(cx, "tour-backdrop"));
    update(&page, cx, |p| {
        p.active = None;
        p.configure = Rc::new(|tour, _| tour.backdrop(true));
    });
    update(&page, cx, |p| p.active = Some("one".into()));
    assert!(drawn(cx, "tour-backdrop"));
    assert!(drawn(cx, "tour-highlight"));
}

// --- FR7: scroll into view -----------------------------------------------------------

struct ScrollPage {
    active: Option<SharedString>,
    scroll: bool,
    handle: ScrollHandle,
}

impl Render for ScrollPage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let deep = TourAnchor::new("deep");
        div()
            .size_full()
            .child(
                div()
                    .id("scroller")
                    .h(px(100.))
                    .w(px(300.))
                    .overflow_y_scroll()
                    .track_scroll(&self.handle)
                    .child(provide(
                        ScrollRoot(self.handle.clone()),
                        div()
                            .flex()
                            .flex_col()
                            .child(div().h(px(300.)))
                            .child(deep.wrap(div().id("deep").h(px(32.)).w(px(80.))))
                            .child(div().h(px(300.))),
                    )),
            )
            .child(
                Tour::new(
                    "tour",
                    vec![TourStep::new("deep", "Deep").anchor(&deep)],
                    self.active.clone(),
                    |_, _, _| {},
                    |_, _, _| {},
                )
                .scroll_into_view(self.scroll),
            )
    }
}

fn scroll_page(
    cx: &mut TestAppContext,
    scroll: bool,
    reduced: bool,
) -> (ScrollHandle, &mut VisualTestContext) {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
        set_reduced_motion(reduced, cx);
    });
    let handle = ScrollHandle::new();
    let h = handle.clone();
    let (page, cx) = cx.add_window_view(move |_, _| ScrollPage {
        active: None,
        scroll,
        handle: h,
    });
    settle(cx);
    cx.update(|_, cx| {
        page.update(cx, |p, cx| {
            p.active = Some("deep".into());
            cx.notify();
        })
    });
    settle(cx);
    (handle, cx)
}

#[gpui::test]
fn fr7_scrolls_an_anchor_out_of_view_into_view_at_once_under_reduced_motion(
    cx: &mut TestAppContext,
) {
    let (handle, _) = scroll_page(cx, true, true);
    // The anchor's bottom (332) lines up with the scroller's (100): the nearest way.
    assert_eq!(handle.offset().y, px(-232.));
}

#[gpui::test]
fn fr7_scrolls_smoothly_otherwise(cx: &mut TestAppContext) {
    let (handle, cx) = scroll_page(cx, true, false);
    cx.executor().advance_clock(Duration::from_millis(500));
    settle(cx);
    assert_eq!(handle.offset().y, px(-232.));
}

#[gpui::test]
fn fr7_leaves_scrolling_to_the_app_with_scroll_into_view_off(cx: &mut TestAppContext) {
    let (handle, cx) = scroll_page(cx, false, true);
    cx.executor().advance_clock(Duration::from_millis(500));
    settle(cx);
    assert_eq!(handle.offset(), point(px(0.), px(0.)));
}

// --- FR8, FR9: missing anchors and preparation ----------------------------------------

fn log_missing(tour: Tour, log: &Log) -> Tour {
    let log = log.clone();
    tour.on_missing_anchor(move |id, _, _| log.borrow_mut().push(format!("missing:{id}")))
}

#[gpui::test]
fn fr8_shows_a_missing_anchor_centered_reports_it_once_and_takes_it_later(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| {
        p.second = false;
        p.configure = Rc::new(log_missing);
    });
    click(cx, "tour-next");
    assert_eq!(shown(cx).as_deref(), Some("two"));
    assert_eq!(log(&page, cx), ["change:two", "missing:two"]);
    assert!(!drawn(cx, "tour-highlight"));
    assert!(drawn(cx, "tour-callout"));
    // A later frame finds the anchor: the callout moves to it, with its ring.
    update(&page, cx, |p| p.second = true);
    assert!(drawn(cx, "tour-highlight"));
    assert_eq!(log(&page, cx), ["change:two", "missing:two"]);
}

#[gpui::test]
fn fr8_skips_forward_after_next_and_back_after_back(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| {
        p.second = false;
        p.configure = Rc::new(|tour, log| {
            log_missing(tour, log).missing_anchor_behavior(TourMissingAnchorBehavior::SkipStep)
        });
    });
    click(cx, "tour-next");
    assert_eq!(shown(cx).as_deref(), Some("three"));
    click(cx, "tour-back");
    assert_eq!(shown(cx).as_deref(), Some("one"));
    assert_eq!(
        log(&page, cx),
        [
            "change:two",
            "missing:two",
            "change:three",
            "change:two",
            "missing:two",
            "change:one"
        ]
    );
}

#[gpui::test]
fn fr8_ends_when_the_skipped_step_is_the_last(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| {
        p.active = Some("two".into());
        p.make = Some(Rc::new(|a| {
            vec![
                TourStep::new("two", "Second title").anchor(&a[1]),
                TourStep::new("gone", "Gone").anchor(&TourAnchor::new("nowhere")),
            ]
        }));
        p.configure =
            Rc::new(|tour, _| tour.missing_anchor_behavior(TourMissingAnchorBehavior::SkipStep));
    });
    click(cx, "tour-next");
    assert_eq!(log(&page, cx), ["change:gone", "end:complete"]);
}

#[gpui::test]
fn fr8_keeps_the_step_that_showed_when_back_skips_the_first(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| {
        p.active = Some("two".into());
        p.make = Some(Rc::new(|a| {
            vec![
                TourStep::new("gone", "Gone").anchor(&TourAnchor::new("nowhere")),
                TourStep::new("two", "Second title").anchor(&a[1]),
            ]
        }));
        p.configure =
            Rc::new(|tour, _| tour.missing_anchor_behavior(TourMissingAnchorBehavior::SkipStep));
    });
    click(cx, "tour-back");
    assert_eq!(log(&page, cx), ["change:gone", "change:two"]);
    assert_eq!(shown(cx).as_deref(), Some("two"));
}

#[gpui::test]
fn fr8_ends_the_tour_as_complete_with_end_tour(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| {
        p.second = false;
        p.configure = Rc::new(|tour, log| {
            log_missing(tour, log).missing_anchor_behavior(TourMissingAnchorBehavior::EndTour)
        });
    });
    click(cx, "tour-next");
    assert_eq!(
        log(&page, cx),
        ["change:two", "missing:two", "end:complete"]
    );
}

#[gpui::test]
fn fr8_skips_forward_from_a_step_the_app_sets(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| {
        p.second = false;
        p.configure =
            Rc::new(|tour, _| tour.missing_anchor_behavior(TourMissingAnchorBehavior::SkipStep));
    });
    click(cx, "go-two");
    assert_eq!(shown(cx).as_deref(), Some("three"));
    assert_eq!(log(&page, cx), ["change:three"]);
}

#[gpui::test]
fn fr8_skips_forward_from_a_promoted_step_whose_anchor_is_missing(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| {
        p.second = false;
        p.configure =
            Rc::new(|tour, _| tour.missing_anchor_behavior(TourMissingAnchorBehavior::SkipStep));
    });
    update(&page, cx, |p| p.omit = vec!["one"]);
    assert_eq!(shown(cx).as_deref(), Some("three"));
    assert_eq!(log(&page, cx), ["change:two", "change:three"]);
}

fn wait(seconds: u64) -> impl Fn(&mut Window, &mut App) -> TourShow + 'static {
    move |_, cx| TourShow::waiting(cx.background_executor().timer(Duration::from_secs(seconds)))
}

#[gpui::test]
fn fr9_waits_for_show_action_before_it_shows_the_step(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |p| {
        p.make = Some(Rc::new(|a| {
            vec![
                TourStep::new("one", "First title")
                    .anchor(&a[0])
                    .show_action(wait(1)),
            ]
        }))
    });
    assert_eq!(shown(cx), None);
    assert!(!drawn(cx, "tour-callout"));
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    assert_eq!(shown(cx).as_deref(), Some("one"));
    assert!(drawn(cx, "tour-highlight"));
}

#[gpui::test]
fn fr9_treats_a_failed_show_action_as_a_missing_anchor(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| {
        p.make = Some(Rc::new(|_| {
            vec![
                TourStep::new("one", "First title")
                    .anchor(&TourAnchor::new("nowhere"))
                    .show_action(|_, _| TourShow::pending(async { Err::<(), &str>("no panel") })),
            ]
        }));
        p.configure = Rc::new(log_missing);
    });
    assert_eq!(log(&page, cx), ["missing:one"]);
    assert_eq!(shown(cx).as_deref(), Some("one"));
    assert!(!drawn(cx, "tour-highlight"));
}

#[gpui::test]
fn fr9_moves_no_focus_while_pending_and_follows_where_focus_is_when_it_ends(
    cx: &mut TestAppContext,
) {
    let (page, cx) = open(cx, |p| {
        p.make = Some(Rc::new(|a| {
            vec![
                TourStep::new("one", "First title").anchor(&a[0]),
                TourStep::new("two", "Second title")
                    .anchor(&a[1])
                    .show_action(wait(1)),
            ]
        }))
    });
    assert!(heading_focused(cx));
    click(cx, "tour-next");
    // Pending: the step does not show, focus is where it was, Next moves no step.
    assert!(pending(cx));
    assert_eq!(shown(cx).as_deref(), Some("one"));
    assert!(in_callout(cx));
    clear_log(&page, cx);
    click(cx, "tour-next");
    assert!(log(&page, cx).is_empty());
    // The person moves focus to the page while the step prepares.
    let [_, _, _, _, elsewhere] = handles(&page, cx);
    focus(cx, &elsewhere);
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    assert_eq!(shown(cx).as_deref(), Some("two"));
    assert!(!pending(cx));
    assert!(focused(cx, &elsewhere));
}

// --- FR10: an anchor that leaves -----------------------------------------------------

#[gpui::test]
fn fr10_the_callout_shows_no_surface_while_its_anchor_is_away(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| p.active = Some("two".into()));
    assert!(drawn(cx, "tour-callout"));
    update(&page, cx, |p| p.second = false);
    assert!(!drawn(cx, "tour-callout"));
    assert_eq!(shown(cx).as_deref(), Some("two"));
    assert!(log(&page, cx).is_empty());
    update(&page, cx, |p| p.second = true);
    assert!(drawn(cx, "tour-callout"));
    assert!(drawn(cx, "tour-highlight"));
}

#[gpui::test]
fn fr10_a_backdrop_step_shows_centered_and_modal_while_its_anchor_is_away(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| {
        p.active = Some("two".into());
        p.configure = Rc::new(|tour, _| tour.backdrop(true));
    });
    update(&page, cx, |p| p.second = false);
    assert!(drawn(cx, "tour-callout"));
    assert!(!drawn(cx, "tour-highlight"));
    assert!(drawn(cx, "tour-backdrop"));
    update(&page, cx, |p| p.second = true);
    assert!(drawn(cx, "tour-highlight"));
}

// --- FR11: words ----------------------------------------------------------------------

#[test]
fn fr11_takes_its_control_words_from_the_catalog_and_the_props_win() {
    let i18n = rustryx_i18n::I18n::new("en").overrides(
        "en",
        [
            ("@astryx.tour.back", "Zurück"),
            ("@astryx.tour.next", "Weiter"),
            ("@astryx.tour.done", "Fertig"),
            ("@astryx.tour.skip", "Überspringen"),
            ("@astryx.tour.close", "Tour schließen"),
            (
                "@astryx.tour.stepCount",
                "{current, number} von {total, number}",
            ),
        ],
    );
    let later: SharedString = "Later".into();
    let labels = TourLabels::resolve(&i18n, None, None, Some(&later));
    assert_eq!(labels.back.as_ref(), "Zurück");
    assert_eq!(labels.next.as_ref(), "Weiter");
    assert_eq!(labels.done.as_ref(), "Fertig");
    assert_eq!(labels.skip.as_ref(), "Later");
    assert_eq!(labels.close.as_ref(), "Tour schließen");
    assert_eq!(step_count_text(&i18n, 1, 3).as_ref(), "2 von 3");
    let (next, done): (SharedString, SharedString) = ("Continue".into(), "Finish".into());
    let labels = TourLabels::resolve(&rustryx_i18n::english(), Some(&next), Some(&done), None);
    assert_eq!(
        (
            labels.next.as_ref(),
            labels.done.as_ref(),
            labels.skip.as_ref()
        ),
        ("Continue", "Finish", "Skip")
    );
    assert_eq!(labels.close.as_ref(), "Close tour");
}

// --- FR14, component:Tour FR1, AR1: modality and the keyboard ------------------------

#[gpui::test]
fn fr14_the_callout_comes_right_before_its_anchor_in_the_tab_order(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| p.active = Some("two".into()));
    let [_, first, second, _, _] = handles(&page, cx);
    assert!(drawn(cx, "tour-focus-entry"));
    // Tab from the control before the anchor enters the callout at its first control.
    focus(cx, &first);
    keys(cx, "tab");
    assert!(in_callout(cx));
    assert!(!heading_focused(cx));
    // Shift+Tab from there goes back to that control.
    keys(cx, "shift-tab");
    assert!(focused(cx, &first));
    // Tab through the callout (close, Back, Next) lands on the anchor.
    keys(cx, "tab tab tab");
    assert!(in_callout(cx));
    keys(cx, "tab");
    assert!(focused(cx, &second));
    // Shift+Tab from the anchor enters the callout at its last control.
    keys(cx, "shift-tab");
    assert!(in_callout(cx));
    keys(cx, "tab");
    assert!(focused(cx, &second));
}

#[gpui::test]
fn fr14_puts_no_focus_entry_in_the_page_with_a_backdrop(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| p.active = Some("two".into()));
    assert!(drawn(cx, "tour-focus-entry"));
    update(&page, cx, |p| {
        p.configure = Rc::new(|tour, _| tour.backdrop(true))
    });
    assert!(!drawn(cx, "tour-focus-entry"));
}

#[gpui::test]
fn fr14_removes_the_focus_entry_when_the_tour_ends(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |p| p.active = Some("two".into()));
    click(cx, "tour-close");
    assert!(!drawn(cx, "tour-focus-entry"));
}

#[gpui::test]
fn fr14_ends_with_escape_only_from_the_callout_or_the_anchor(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |_| {});
    let [_, first, _, _, elsewhere] = handles(&page, cx);
    focus(cx, &elsewhere);
    keys(cx, "escape");
    assert!(log(&page, cx).is_empty());
    focus(cx, &first);
    keys(cx, "escape");
    assert_eq!(log(&page, cx), ["end:escape"]);
    // And from the callout: a start with focus on nothing moves it to the heading.
    cx.update(|window, cx| window.blur(cx));
    update(&page, cx, |p| p.active = Some("one".into()));
    assert!(heading_focused(cx));
    keys(cx, "escape");
    assert_eq!(log(&page, cx), ["end:escape", "end:escape"]);
}

#[gpui::test]
fn fr14_a_backdrop_step_is_modal(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| p.configure = Rc::new(|tour, _| tour.backdrop(true)));
    assert!(heading_focused(cx));
    // Tab stays in the callout: close, Next, and round again.
    keys(cx, "tab tab tab tab tab");
    assert!(in_callout(cx));
    keys(cx, "shift-tab shift-tab shift-tab");
    assert!(in_callout(cx));
    // Escape ends it from anywhere.
    let [_, _, _, _, elsewhere] = handles(&page, cx);
    focus(cx, &elsewhere);
    keys(cx, "escape");
    assert_eq!(log(&page, cx), ["end:escape"]);
}

#[gpui::test]
fn component_fr1_a_press_on_the_page_or_the_anchor_leaves_a_plain_tour_running(
    cx: &mut TestAppContext,
) {
    let (page, cx) = open(cx, |p| p.active = Some("two".into()));
    click(cx, "before");
    click(cx, "third-anchor");
    assert_eq!(shown(cx).as_deref(), Some("two"));
    assert!(log(&page, cx).is_empty());
}

#[gpui::test]
fn component_fr1_a_press_outside_the_callout_ends_a_backdrop_tour(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| p.configure = Rc::new(|tour, _| tour.backdrop(true)));
    // The anchor included.
    click(cx, "first-anchor");
    assert_eq!(log(&page, cx), ["end:backdrop"]);
    update(&page, cx, |p| p.active = Some("one".into()));
    click(cx, "before");
    assert_eq!(log(&page, cx), ["end:backdrop", "end:backdrop"]);
}

#[gpui::test]
fn component_ar1_tab_leaves_a_callout_without_a_backdrop(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |_| {});
    let [_, first, _, _, _] = handles(&page, cx);
    assert!(heading_focused(cx));
    // Close, Next, then the anchor: focus leaves the callout.
    keys(cx, "tab tab tab");
    assert!(focused(cx, &first));
    assert_eq!(shown(cx).as_deref(), Some("one"));
}

// --- FR15, FR16: focus -----------------------------------------------------------------

#[gpui::test]
fn fr15_moves_focus_to_the_heading_when_focus_is_in_the_callout(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |_| {});
    // Focus on nothing at the first step: it goes to the heading.
    assert!(heading_focused(cx));
    keys(cx, "tab tab");
    assert!(in_callout(cx) && !heading_focused(cx));
    press(cx, "enter");
    assert_eq!(shown(cx).as_deref(), Some("two"));
    assert!(heading_focused(cx));
}

#[gpui::test]
fn fr15_moves_focus_to_the_heading_from_the_previous_anchor(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |_| {});
    let [_, first, _, _, _] = handles(&page, cx);
    focus(cx, &first);
    update(&page, cx, |p| p.active = Some("two".into()));
    assert_eq!(shown(cx).as_deref(), Some("two"));
    assert!(heading_focused(cx));
}

#[gpui::test]
fn fr15_leaves_focus_the_person_placed_elsewhere_and_announces_the_step(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |_| {});
    let [_, _, _, _, elsewhere] = handles(&page, cx);
    focus(cx, &elsewhere);
    update(&page, cx, |p| p.active = Some("two".into()));
    assert_eq!(shown(cx).as_deref(), Some("two"));
    assert!(focused(cx, &elsewhere));
    assert_eq!(polite(cx), "Second title");
}

#[gpui::test]
fn fr15_a_step_that_takes_focus_is_not_announced(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |_| {});
    assert!(heading_focused(cx));
    assert_eq!(polite(cx), "");
}

#[gpui::test]
fn fr15_announces_a_step_again_when_the_tour_starts_again_at_it(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| p.active = None);
    let [_, _, _, _, elsewhere] = handles(&page, cx);
    focus(cx, &elsewhere);
    update(&page, cx, |p| p.active = Some("two".into()));
    assert_eq!(polite(cx), "Second title");
    // A later frame of the same step says nothing more.
    cx.executor().advance_clock(Duration::from_secs(10));
    settle(cx);
    update(&page, cx, |p| p.omit = Vec::new());
    assert_eq!(polite(cx), "");
    update(&page, cx, |p| p.active = None);
    assert!(focused(cx, &elsewhere));
    update(&page, cx, |p| p.active = Some("two".into()));
    assert_eq!(polite(cx), "Second title");
}

#[gpui::test]
fn fr15_a_backdrop_step_always_moves_focus_to_its_heading(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| {
        p.active = None;
        p.configure = Rc::new(|tour, _| tour.backdrop(true));
    });
    let [_, _, _, _, elsewhere] = handles(&page, cx);
    focus(cx, &elsewhere);
    update(&page, cx, |p| p.active = Some("two".into()));
    assert!(heading_focused(cx));
}

#[gpui::test]
fn fr16_returns_focus_to_the_anchor_when_the_tour_ends_from_the_callout(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |_| {});
    let [_, first, _, _, _] = handles(&page, cx);
    assert!(heading_focused(cx));
    keys(cx, "escape");
    assert_eq!(log(&page, cx), ["end:escape"]);
    assert!(focused(cx, &first));
}

#[gpui::test]
fn fr16_returns_focus_to_the_anchor_when_the_tour_ends_with_focus_on_nothing(
    cx: &mut TestAppContext,
) {
    let (page, cx) = open(cx, |_| {});
    let [_, first, _, _, _] = handles(&page, cx);
    cx.update(|window, cx| window.blur(cx));
    settle(cx);
    update(&page, cx, |p| p.active = None);
    assert!(focused(cx, &first));
}

#[gpui::test]
fn fr16_leaves_focus_elsewhere_alone_at_the_end(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |_| {});
    let [_, _, _, _, elsewhere] = handles(&page, cx);
    focus(cx, &elsewhere);
    update(&page, cx, |p| p.active = None);
    assert_eq!(shown(cx), None);
    assert!(focused(cx, &elsewhere));
}

#[gpui::test]
fn fr16_returns_focus_where_it_was_when_the_anchor_takes_none(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, |p| {
        p.active = None;
        p.plain_second = true;
    });
    let [before, _, _, _, _] = handles(&page, cx);
    focus(cx, &before);
    update(&page, cx, |p| p.active = Some("two".into()));
    // Focus the person placed stays where it is.
    assert!(focused(cx, &before));
    // They move it into the callout and end the tour from there.
    let state = tour_state();
    let heading = cx.update(|_, cx| state.read(cx).heading.clone());
    focus(cx, &heading);
    keys(cx, "escape");
    assert_eq!(shown(cx), None);
    assert!(focused(cx, &before));
}

/// An anchor inside a layer that holds Tab: a modal Dialog.
struct DialogPage {
    active: Option<SharedString>,
    start: FocusHandle,
    apply: FocusHandle,
}

impl Render for DialogPage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let apply = TourAnchor::new("apply");
        div()
            .size_full()
            .child(
                rustryx_components::overlay::Dialog::new("dialog", true).child(
                    div()
                        .flex()
                        .gap(px(16.))
                        .p(px(16.))
                        .child(
                            div()
                                .id("start-in-dialog")
                                .debug_selector(|| "start-in-dialog".into())
                                .track_focus(&self.start)
                                .w(px(80.))
                                .h(px(32.)),
                        )
                        .child(
                            apply
                                .wrap(
                                    div()
                                        .id("apply")
                                        .debug_selector(|| "apply".into())
                                        .track_focus(&self.apply)
                                        .w(px(80.))
                                        .h(px(32.)),
                                )
                                .focus(&self.apply),
                        ),
                ),
            )
            .child(Tour::new(
                "tour",
                vec![TourStep::new("apply", "Apply step").anchor(&apply)],
                self.active.clone(),
                |_, _, _| {},
                |_, _, _| {},
            ))
    }
}

#[gpui::test]
fn fr6_fr14_a_step_inside_a_modal_dialog_shows_above_it_and_tab_goes_round_both(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
        set_reduced_motion(true, cx);
    });
    let (page, cx) = cx.add_window_view(|_, cx| DialogPage {
        active: None,
        start: cx.focus_handle().tab_stop(true),
        apply: cx.focus_handle().tab_stop(true),
    });
    cx.update(|window, _| window.activate_window());
    settle(cx);
    let (start, apply) = cx.update(|_, cx| {
        let p = page.read(cx);
        (p.start.clone(), p.apply.clone())
    });
    focus(cx, &start);
    cx.update(|_, cx| {
        page.update(cx, |p, cx| {
            p.active = Some("apply".into());
            cx.notify();
        })
    });
    settle(cx);
    assert!(drawn(cx, "tour-callout"));
    assert!(drawn(cx, "tour-highlight"));
    // The anchor is in another layer: the callout draws above it.
    let state = tour_state();
    let host = cx.update(|_, cx| state.read(cx).host.clone());
    assert_eq!(host, Some(Host::AnchorAbove("apply".into())));
    // Focus the person placed stays; Tab from the control before the anchor enters the
    // callout, and on to the anchor, inside the dialog.
    assert!(focused(cx, &start));
    keys(cx, "tab");
    assert!(in_callout(cx));
    // Close, Done, then the anchor; Shift+Tab goes back into the callout.
    keys(cx, "tab tab");
    assert!(focused(cx, &apply));
    keys(cx, "shift-tab");
    assert!(in_callout(cx));
}

/// An anchor in a focus trap (a focus region in the page).
struct TrapPage {
    active: Option<SharedString>,
    a: FocusHandle,
    b: FocusHandle,
}

impl Render for TrapPage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let b = TourAnchor::new("b");
        div()
            .size_full()
            .p(px(40.))
            .child(
                div()
                    .id("region")
                    .tab_trap()
                    .flex()
                    .gap(px(16.))
                    .child(div().id("a").track_focus(&self.a).w(px(80.)).h(px(32.)))
                    .child(
                        b.wrap(div().id("b").track_focus(&self.b).w(px(80.)).h(px(32.)))
                            .focus(&self.b),
                    ),
            )
            .child(Tour::new(
                "tour",
                vec![TourStep::new("b", "B step").anchor(&b)],
                self.active.clone(),
                |_, _, _| {},
                |_, _, _| {},
            ))
    }
}

#[gpui::test]
fn fr14_tab_wraps_through_a_focus_region_and_the_callout(cx: &mut TestAppContext) {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
    });
    let (page, cx) = cx.add_window_view(|_, cx| TrapPage {
        active: Some("b".into()),
        a: cx.focus_handle().tab_stop(true),
        b: cx.focus_handle().tab_stop(true),
    });
    cx.update(|window, _| window.activate_window());
    settle(cx);
    let (a, b) = cx.update(|_, cx| {
        let p = page.read(cx);
        (p.a.clone(), p.b.clone())
    });
    focus(cx, &a);
    // a, then the callout (close, Done), then b, then round to a.
    keys(cx, "tab");
    assert!(in_callout(cx));
    keys(cx, "tab tab");
    assert!(focused(cx, &b));
    keys(cx, "tab");
    assert!(focused(cx, &a));
    // And back the other way.
    keys(cx, "shift-tab");
    assert!(focused(cx, &b));
    keys(cx, "shift-tab");
    assert!(in_callout(cx));
}

// --- FR6, FR14: a step and the layers around it -----------------------------------------

/// What holds the step's anchor, open before the step starts.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Holder {
    /// A modal Dialog.
    Dialog,
    /// A non-modal layer, as a popover is.
    Popover,
}

/// A layer open before the step (`holder`), whose content holds a control and the
/// step's anchor; a step beside that anchor, or a centered one; and a modal Dialog that
/// opens after the step (`later`).
struct LayerPage {
    holder: Option<Holder>,
    anchored: bool,
    later: bool,
    active: Option<SharedString>,
    start: FocusHandle,
    apply: FocusHandle,
    log: Log,
}

impl Render for LayerPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let apply = TourAnchor::new("apply");
        let this = cx.entity().downgrade();
        let close = |entry: &'static str, closes: fn(&mut LayerPage)| {
            let (log, this) = (self.log.clone(), this.clone());
            move |_: &mut Window, cx: &mut App| {
                log.borrow_mut().push(entry.to_string());
                this.update(cx, |p, cx| {
                    closes(p);
                    cx.notify();
                })
                .ok();
            }
        };
        let content = div()
            .debug_selector(|| "holder-content".into())
            .flex()
            .gap(px(16.))
            .p(px(16.))
            .child(
                div()
                    .id("start-in-holder")
                    .debug_selector(|| "start-in-holder".into())
                    .track_focus(&self.start)
                    .w(px(80.))
                    .h(px(32.)),
            )
            .child(
                apply
                    .wrap(
                        div()
                            .id("apply")
                            .debug_selector(|| "apply".into())
                            .track_focus(&self.apply)
                            .w(px(80.))
                            .h(px(32.)),
                    )
                    .focus(&self.apply),
            );
        let holder = self.holder.map(|holder| match holder {
            Holder::Dialog => {
                let close = close("holder:close", |p| p.holder = None);
                rustryx_components::overlay::Dialog::new("holder", true)
                    .on_open_change(move |open, window, cx| {
                        if !open {
                            close(window, cx);
                        }
                    })
                    .child(content)
                    .into_any_element()
            }
            Holder::Popover => layer(content, close("holder:close", |p| p.holder = None))
                .anchor(point(px(40.), px(120.)), gpui::Anchor::TopLeft)
                .light_dismiss(false)
                .into_any_element(),
        });
        // Before the Tour in the tree: the order it draws in is the stack's, not the tree's.
        let later = self.later.then(|| {
            let close = close("later:close", |p| p.later = false);
            rustryx_components::overlay::Dialog::new("later", true)
                .on_open_change(move |open, window, cx| {
                    if !open {
                        close(window, cx);
                    }
                })
                .child(
                    div()
                        .debug_selector(|| "later-content".into())
                        .w(px(200.))
                        .h(px(100.)),
                )
        });
        let step = if self.anchored {
            TourStep::new("apply", "Apply step").anchor(&apply)
        } else {
            TourStep::new("welcome", "Welcome step")
        };
        let (log, this_end) = (self.log.clone(), this.clone());
        div()
            .size_full()
            .children(holder)
            .children(later)
            .child(Tour::new(
                "tour",
                vec![step],
                self.active.clone(),
                |_, _, _| {},
                move |reason, _, cx| {
                    log.borrow_mut().push(format!("end:{}", reason.as_str()));
                    this_end
                        .update(cx, |p, cx| {
                            p.active = None;
                            cx.notify();
                        })
                        .ok();
                },
            ))
    }
}

/// A [`LayerPage`] with `holder` open, then its step started.
fn open_layers(
    cx: &mut TestAppContext,
    holder: Option<Holder>,
    anchored: bool,
) -> (Entity<LayerPage>, &mut VisualTestContext) {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
        set_reduced_motion(true, cx);
    });
    let (page, cx) = cx.add_window_view(|_, cx| LayerPage {
        holder,
        anchored,
        later: false,
        active: None,
        start: cx.focus_handle().tab_stop(true),
        apply: cx.focus_handle().tab_stop(true),
        log: Log::default(),
    });
    cx.update(|window, _| {
        window.activate_window();
        window.set_record_painted_elements(true);
    });
    settle(cx);
    let step = if anchored { "apply" } else { "welcome" };
    layer_page(&page, cx, |p| p.active = Some(step.into()));
    assert!(drawn(cx, "tour-callout"), "the step shows");
    (page, cx)
}

fn layer_page(
    page: &Entity<LayerPage>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&mut LayerPage),
) {
    cx.update(|_, cx| {
        page.update(cx, |p, cx| {
            f(p);
            cx.notify();
        })
    });
    settle(cx);
}

fn layer_log(page: &Entity<LayerPage>, cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|_, cx| page.read(cx).log.borrow().clone())
}

/// Whether the last frame painted `below` before `above`, so `above` shows over it.
fn paints_above(cx: &mut VisualTestContext, above: &str, below: &str) -> bool {
    let painted = cx.update(|window, _| window.painted_elements().to_vec());
    let at = |name: &str| {
        painted
            .iter()
            .position(|e| e.selector.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("{name} was not painted"))
    };
    at(above) > at(below)
}

fn page_focus(page: &Entity<LayerPage>, cx: &mut VisualTestContext) -> (FocusHandle, FocusHandle) {
    cx.update(|_, cx| {
        let p = page.read(cx);
        (p.start.clone(), p.apply.clone())
    })
}

fn above_its_layer(cx: &mut TestAppContext, holder: Holder) {
    let (_, cx) = open_layers(cx, Some(holder), true);
    let state = tour_state();
    let host = cx.update(|_, cx| state.read(cx).host.clone());
    assert_eq!(host, Some(Host::AnchorAbove("apply".into())));
    assert!(
        paints_above(cx, "tour-callout", "holder-content"),
        "the callout shows over the layer that holds its anchor"
    );
}

#[gpui::test]
fn fr6_a_step_beside_an_anchor_in_a_dialog_draws_above_the_dialog(cx: &mut TestAppContext) {
    above_its_layer(cx, Holder::Dialog);
}

#[gpui::test]
fn fr6_a_step_beside_an_anchor_in_a_popover_draws_above_the_popover(cx: &mut TestAppContext) {
    above_its_layer(cx, Holder::Popover);
}

fn later_dialog_above(cx: &mut TestAppContext, holder: Option<Holder>, anchored: bool) {
    let (page, cx) = open_layers(cx, holder, anchored);
    layer_page(&page, cx, |p| p.later = true);
    assert!(
        paints_above(cx, "later-content", "tour-callout"),
        "the later dialog shows over the step"
    );
    // Focus is in the later dialog: its Escape closes it, and the tour keeps running.
    let state = tour_state();
    let region = cx.update(|_, cx| state.read(cx).region.clone());
    assert!(!cx.update(|window, cx| region.contains_focused(window, cx)));
    keys(cx, "escape");
    assert_eq!(layer_log(&page, cx), ["later:close"]);
    assert!(shown(cx).is_some());
}

#[gpui::test]
fn fr6_a_dialog_opened_after_a_step_in_a_popover_draws_above_it(cx: &mut TestAppContext) {
    later_dialog_above(cx, Some(Holder::Popover), true);
}

#[gpui::test]
fn fr6_a_dialog_opened_after_a_centered_step_draws_above_it(cx: &mut TestAppContext) {
    later_dialog_above(cx, None, false);
}

#[gpui::test]
fn fr6_a_centered_step_shows_above_the_dialog_open_as_it_starts_until_it_closes(
    cx: &mut TestAppContext,
) {
    let (page, cx) = open_layers(cx, Some(Holder::Dialog), false);
    let state = tour_state();
    let host = cx.update(|_, cx| state.read(cx).host.clone());
    assert_eq!(host, Some(Host::Center));
    assert!(
        paints_above(cx, "tour-callout", "holder-content"),
        "above the dialog that was open as the step started"
    );
    // The dialog closes: the step no longer shows over it, so a dialog that opens later
    // shows over the step.
    layer_page(&page, cx, |p| p.holder = None);
    layer_page(&page, cx, |p| p.later = true);
    assert!(paints_above(cx, "later-content", "tour-callout"));
}

fn escape_beneath(cx: &mut TestAppContext, holder: Holder, anchored: bool) {
    let (page, cx) = open_layers(cx, Some(holder), anchored);
    let (start, _) = page_focus(&page, cx);
    focus(cx, &start);
    keys(cx, "escape");
    assert_eq!(
        layer_log(&page, cx),
        ["holder:close"],
        "the layer beneath takes the press"
    );
}

#[gpui::test]
fn fr14_escape_goes_to_the_dialog_beneath_while_focus_is_elsewhere_in_it(cx: &mut TestAppContext) {
    escape_beneath(cx, Holder::Dialog, true);
}

#[gpui::test]
fn fr14_escape_goes_to_the_popover_beneath_while_focus_is_elsewhere_in_it(cx: &mut TestAppContext) {
    escape_beneath(cx, Holder::Popover, true);
}

#[gpui::test]
fn fr14_escape_goes_to_the_dialog_beneath_a_centered_step_while_focus_is_in_the_dialog(
    cx: &mut TestAppContext,
) {
    escape_beneath(cx, Holder::Dialog, false);
}

/// Escape with focus on the anchor (`on_anchor`) or in the callout ends the tour.
fn escape_ends(cx: &mut TestAppContext, holder: Holder, anchored: bool, on_anchor: bool) {
    let (page, cx) = open_layers(cx, Some(holder), anchored);
    let target = if on_anchor {
        page_focus(&page, cx).1
    } else {
        let state = tour_state();
        cx.update(|_, cx| state.read(cx).heading.clone())
    };
    focus(cx, &target);
    keys(cx, "escape");
    assert_eq!(layer_log(&page, cx), ["end:escape"]);
}

#[gpui::test]
fn fr14_escape_ends_a_step_in_a_dialog_from_its_anchor(cx: &mut TestAppContext) {
    escape_ends(cx, Holder::Dialog, true, true);
}

#[gpui::test]
fn fr14_escape_ends_a_step_in_a_popover_from_its_callout(cx: &mut TestAppContext) {
    escape_ends(cx, Holder::Popover, true, false);
}

#[gpui::test]
fn fr14_escape_ends_a_centered_step_above_a_dialog_from_its_callout(cx: &mut TestAppContext) {
    escape_ends(cx, Holder::Dialog, false, false);
}

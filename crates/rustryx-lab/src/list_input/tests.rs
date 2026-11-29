//! Upstream `ListInput.test.tsx`, the parts a GPUI window can drive.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    App, Context, Entity, Modifiers, Render, SharedString, TestAppContext, VisualTestContext,
    Window, div, px,
};
use rustryx_components::field::{InputStatus, StatusPlacement};
use rustryx_components::reorderable::{ItemKey, ReorderableOptions, create_reorderable};
use rustryx_primitives::announce::{Politeness, announcement};

use super::*;

#[derive(Clone, Debug, PartialEq)]
struct Guest {
    id: SharedString,
    name: SharedString,
}

fn guest(id: &str, name: &str) -> Guest {
    Guest {
        id: id.to_string().into(),
        name: name.to_string().into(),
    }
}

/// What the renderers saw, per cell: the label, the status, disabled and the id.
type Seen = Rc<RefCell<Vec<(SharedString, Option<InputStatus>, bool, StatusPlacement)>>>;
type Changes = Rc<RefCell<Vec<ListInputChange<Guest>>>>;

#[derive(Default)]
struct Options {
    disabled: bool,
    loading: bool,
    max_items: Option<usize>,
    reorder: Option<rustryx_components::reorderable::Reorderable>,
    statuses: bool,
}

struct Host {
    value: Entity<Vec<Guest>>,
    changes: Changes,
    seen: Seen,
    options: Rc<Options>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let seen = self.seen.clone();
        seen.borrow_mut().clear();
        let columns = vec![ListInputColumn::new(
            "name",
            "Name",
            move |ctx: &ListInputRenderContext<Guest>, _: &mut Window, _: &mut App| {
                seen.borrow_mut().push((
                    ctx.label.clone(),
                    ctx.status.clone(),
                    ctx.is_disabled,
                    ctx.status_placement,
                ));
                div().h(px(32.)).w_full().into_any_element()
            },
        )];
        let (value, changes) = (self.value.clone(), self.changes.clone());
        let counter = Rc::new(RefCell::new(0));
        let mut input = ListInput::new(
            "guests",
            "Guests",
            self.value.read(cx).clone(),
            |g: &Guest| g.id.clone(),
            move || {
                *counter.borrow_mut() += 1;
                guest(&format!("new-{}", counter.borrow()), "")
            },
            columns,
        )
        .item_name("guest")
        .disabled(self.options.disabled)
        .loading(self.options.loading)
        .on_change(move |next, change, _, cx| {
            changes.borrow_mut().push(change);
            value.update(cx, |v, cx| {
                *v = next;
                cx.notify();
            });
        });
        if let Some(max) = self.options.max_items {
            input = input.max_items(max);
        }
        if let Some(r) = self.options.reorder.clone() {
            input = input.reorderable(r);
        }
        if self.options.statuses {
            input = input
                .field_status(|g, column, _| {
                    (column == "name" && g.name.is_empty())
                        .then(|| InputStatus::error("Name is required"))
                })
                .item_status(|g, _| {
                    (g.id == "b").then(|| InputStatus::warning("Check this guest"))
                });
        }
        div().w(px(800.)).child(input)
    }
}

struct Rig<'a> {
    cx: &'a mut VisualTestContext,
    value: Entity<Vec<Guest>>,
    changes: Changes,
    seen: Seen,
}

fn rig(cx: &mut TestAppContext, initial: Vec<Guest>, options: Options) -> Rig<'_> {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
        rustryx_primitives::editing::init(cx);
    });
    let value = cx.update(|cx| cx.new(|_| initial));
    let changes: Changes = Rc::default();
    let seen: Seen = Rc::default();
    let (v, c, s) = (value.clone(), changes.clone(), seen.clone());
    let options = Rc::new(options);
    let (_, cx) = cx.add_window_view(move |_, _| Host {
        value: v,
        changes: c,
        seen: s,
        options,
    });
    cx.update(|window, _| window.activate_window());
    let mut r = Rig {
        cx,
        value,
        changes,
        seen,
    };
    r.settle();
    r
}

impl Rig<'_> {
    fn settle(&mut self) {
        for _ in 0..4 {
            self.cx.update(|window, _| window.refresh());
            self.cx.run_until_parked();
        }
        self.cx
            .executor()
            .advance_clock(std::time::Duration::from_millis(400));
        self.cx.run_until_parked();
    }

    fn click(&mut self, selector: &str) {
        self.settle();
        let b = self
            .cx
            .debug_bounds(Box::leak(selector.to_string().into_boxed_str()))
            .unwrap_or_else(|| panic!("{selector} is drawn"));
        self.cx.simulate_click(b.center(), Modifiers::none());
        self.settle();
    }

    /// Hovers a record, which reveals its Remove, then clicks Remove.
    fn remove(&mut self, key: &str) {
        self.settle();
        let row = self
            .cx
            .debug_bounds(Box::leak(format!("guests-record-{key}").into_boxed_str()))
            .unwrap_or_else(|| panic!("record {key} is drawn"));
        self.cx
            .simulate_mouse_move(row.center(), None, Modifiers::none());
        self.settle();
        self.click(&format!("guests-remove-{key}"));
    }

    fn ids(&mut self) -> Vec<SharedString> {
        self.value
            .read_with(self.cx, |v, _| v.iter().map(|g| g.id.clone()).collect())
    }
}

fn three() -> Vec<Guest> {
    vec![guest("a", "Ada"), guest("b", "Bo"), guest("c", "Cy")]
}

#[gpui::test]
fn emits_add_and_remove_changes_with_the_affected_item_and_index(cx: &mut TestAppContext) {
    let mut r = rig(cx, three(), Options::default());
    r.click("guests-add");
    assert_eq!(r.ids(), ["a", "b", "c", "new-1"]);
    assert_eq!(
        r.changes.borrow()[0],
        ListInputChange::Add {
            item: guest("new-1", ""),
            index: 3
        }
    );
    let said =
        r.cx.update(|window, cx| announcement(Politeness::Polite, window, cx));
    assert!(said.contains('4'), "{said}");
    r.remove("b");
    assert_eq!(r.ids(), ["a", "c", "new-1"]);
    assert_eq!(
        r.changes.borrow()[1],
        ListInputChange::Remove {
            item: guest("b", "Bo"),
            index: 1
        }
    );
}

#[gpui::test]
fn shows_the_empty_state_and_keeps_add_available(cx: &mut TestAppContext) {
    let mut r = rig(cx, Vec::new(), Options::default());
    r.click("guests-add");
    assert_eq!(r.ids(), ["new-1"]);
}

#[gpui::test]
fn names_each_cell_by_its_column_and_its_position_past_the_first(cx: &mut TestAppContext) {
    let r = rig(cx, three(), Options::default());
    let labels: Vec<SharedString> = r.seen.borrow().iter().map(|s| s.0.clone()).collect();
    let i18n = rustryx_i18n::I18n::new("en-US");
    let second = i18n.format(
        "@astryx.listInput.fieldLabelWithPosition",
        &[
            ("header", Arg::from("Name")),
            ("itemName", Arg::from("guest")),
            ("position", Arg::Num(2.)),
            ("total", Arg::Num(3.)),
        ],
    );
    assert_eq!(labels[0], "Name");
    assert_eq!(labels[1], second);
    assert!(
        r.seen
            .borrow()
            .iter()
            .all(|s| s.3 == StatusPlacement::Tooltip && !s.2)
    );
}

#[gpui::test]
fn passes_field_statuses_to_the_renderer(cx: &mut TestAppContext) {
    let r = rig(
        cx,
        vec![guest("a", ""), guest("b", "Bo")],
        Options {
            statuses: true,
            ..Options::default()
        },
    );
    let seen = r.seen.borrow();
    assert_eq!(seen[0].1, Some(InputStatus::error("Name is required")));
    assert_eq!(seen[1].1, None);
}

#[gpui::test]
fn disables_add_at_max_items_while_keeping_removal(cx: &mut TestAppContext) {
    let mut r = rig(
        cx,
        three(),
        Options {
            max_items: Some(3),
            ..Options::default()
        },
    );
    r.click("guests-add");
    assert_eq!(r.ids(), ["a", "b", "c"]);
    r.remove("a");
    assert_eq!(r.ids(), ["b", "c"]);
}

#[gpui::test]
fn locks_every_field_and_mutation_when_disabled_or_loading(cx: &mut TestAppContext) {
    for options in [
        Options {
            disabled: true,
            ..Options::default()
        },
        Options {
            loading: true,
            ..Options::default()
        },
    ] {
        let mut r = rig(cx, three(), options);
        assert!(
            r.seen.borrow().iter().all(|s| s.2),
            "the fields are disabled"
        );
        r.remove("a");
        assert_eq!(r.ids(), ["a", "b", "c"]);
        assert!(r.changes.borrow().is_empty());
        r.cx.update(|window, _| window.remove_window());
    }
}

#[gpui::test]
fn moves_a_record_in_reorder_mode_through_the_owner(cx: &mut TestAppContext) {
    let moves = Rc::new(RefCell::new(Vec::new()));
    let m = moves.clone();
    let reorderable = create_reorderable(ReorderableOptions::new(move |mv, _, _| {
        m.borrow_mut().push((mv.key.clone(), mv.to))
    }));
    let mut r = rig(
        cx,
        three(),
        Options {
            reorder: Some(reorderable.clone()),
            ..Options::default()
        },
    );
    r.cx.update(|window, cx| reorderable.start(ItemKey::Text("a".into()), window, cx));
    r.settle();
    r.cx.simulate_keystrokes("down");
    r.settle();
    assert_eq!(*moves.borrow(), [(ItemKey::Text("a".into()), 1)]);
}

#[gpui::test]
fn the_records_after_a_removal_glide_from_where_they_were(cx: &mut TestAppContext) {
    let mut r = rig(cx, three(), Options::default());
    let top = |r: &mut Rig, key: &str| {
        r.cx.debug_bounds(Box::leak(format!("guests-record-{key}").into_boxed_str()))
            .expect("drawn")
            .origin
            .y
    };
    let (b, c) = (top(&mut r, "b"), top(&mut r, "c"));
    let row = r.cx.debug_bounds("guests-record-b").expect("drawn");
    r.cx.simulate_mouse_move(row.center(), None, Modifiers::none());
    r.settle();
    r.settle();
    let remove = r.cx.debug_bounds("guests-remove-b").expect("revealed");
    r.cx.simulate_click(remove.center(), Modifiers::none());
    r.cx.run_until_parked();
    assert_eq!(r.ids(), ["a", "c"]);
    // The frame of the removal shows c where it was; it glides up to b's place.
    assert!(
        (top(&mut r, "c") - c).abs() < px(0.5),
        "starts where it was"
    );
    r.settle();
    r.settle();
    assert!((top(&mut r, "c") - b).abs() < px(0.5), "ends in b's place");
}

#[gpui::test]
fn a_size_change_lands_the_removal_at_once(cx: &mut TestAppContext) {
    // Removing the first record shows the column labels on the next: its size changes,
    // and nothing glides (upstream's hasSizeChange).
    let mut r = rig(cx, three(), Options::default());
    let a =
        r.cx.debug_bounds("guests-record-a")
            .expect("drawn")
            .origin
            .y;
    r.remove("a");
    let b =
        r.cx.debug_bounds("guests-record-b")
            .expect("drawn")
            .origin
            .y;
    assert!((b - a).abs() < px(0.5));
}

#[gpui::test]
fn a_disabled_list_keeps_its_reorder_handles(cx: &mut TestAppContext) {
    let reorderable = create_reorderable(ReorderableOptions::new(|_, _, _| {}));
    let mut r = rig(
        cx,
        three(),
        Options {
            disabled: true,
            reorder: Some(reorderable),
            ..Options::default()
        },
    );
    let row = r.cx.debug_bounds("guests-record-a").expect("drawn");
    r.cx.simulate_mouse_move(row.center(), None, Modifiers::none());
    r.settle();
    r.settle();
    let handle = r.cx.debug_bounds("guests-records-reorder-a");
    assert!(handle.is_some(), "the handle stays, focusable and inert");
}

struct Scrolled {
    value: Entity<Vec<Guest>>,
    handle: gpui::ScrollHandle,
}

impl Render for Scrolled {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let columns = vec![ListInputColumn::new(
            "name",
            "Name",
            |_: &ListInputRenderContext<Guest>, _: &mut Window, _: &mut App| {
                div().h(px(32.)).w_full().into_any_element()
            },
        )];
        let value = self.value.clone();
        let counter = Rc::new(RefCell::new(0));
        let input = ListInput::new(
            "guests",
            "Guests",
            self.value.read(cx).clone(),
            |g: &Guest| g.id.clone(),
            move || {
                *counter.borrow_mut() += 1;
                guest(&format!("new-{}", counter.borrow()), "")
            },
            columns,
        )
        .on_change(move |next, _, _, cx| {
            value.update(cx, |v, cx| {
                *v = next;
                cx.notify();
            })
        });
        rustryx_components::gestures::scroller::scroller_scope(
            "page",
            Some(&self.handle),
            div()
                .id("page")
                .w(px(800.))
                .h(px(200.))
                .overflow_y_scroll()
                .track_scroll(&self.handle)
                .child(input),
        )
    }
}

#[gpui::test]
fn a_pointers_add_keeps_add_under_the_pointer(cx: &mut TestAppContext) {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
        rustryx_primitives::editing::init(cx);
    });
    let many: Vec<Guest> = (0..8).map(|i| guest(&format!("g{i}"), "x")).collect();
    let value = cx.update(|cx| cx.new(|_| many));
    let handle = gpui::ScrollHandle::new();
    let (v, h) = (value.clone(), handle.clone());
    let (_, cx) = cx.add_window_view(move |_, _| Scrolled {
        value: v,
        handle: h,
    });
    cx.update(|window, _| window.activate_window());
    for _ in 0..4 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    // Scrolled to the end, Add in view.
    let max = handle.max_offset().y;
    handle.set_offset(point(px(0.), -max));
    for _ in 0..4 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    let add = cx.debug_bounds("guests-add").expect("drawn");
    cx.simulate_click(add.center(), Modifiers::none());
    for _ in 0..4 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    assert_eq!(value.read_with(cx, |v, _| v.len()), 9);
    let after = cx.debug_bounds("guests-add").expect("drawn");
    assert!(
        (after.origin.y - add.origin.y).abs() < px(0.5),
        "{add:?} then {after:?}"
    );
}

// ---- The owner's handle option (AST-103 FR1's `handle`) ---------------------------

fn handled(handle: rustryx_components::reorderable::ReorderHandleOptions) -> Options {
    Options {
        reorder: Some(create_reorderable(
            ReorderableOptions::new(|_, _, _| {}).handle(handle),
        )),
        ..Options::default()
    }
}

/// The opacity the element `selector` was last painted with.
fn painted_opacity(r: &mut Rig<'_>, selector: &str) -> f32 {
    r.cx.update(|window, _| {
        window
            .painted_elements()
            .iter()
            .find(|e| e.selector.as_deref() == Some(selector))
            .map(|e| e.opacity)
            .unwrap_or_else(|| panic!("{selector} was not painted"))
    })
}

fn drawn_at(r: &mut Rig<'_>, selector: &str) -> gpui::Bounds<gpui::Pixels> {
    r.settle();
    r.cx.debug_bounds(Box::leak(selector.to_string().into_boxed_str()))
        .unwrap_or_else(|| panic!("{selector} is drawn"))
}

#[gpui::test]
fn fr1_list_input_handles_show_on_hover_or_focus_by_default(cx: &mut TestAppContext) {
    use rustryx_components::reorderable::ReorderHandleOptions;
    let mut r = rig(cx, three(), handled(ReorderHandleOptions::default()));
    r.cx.update(|window, _| window.set_record_painted_elements(true));
    r.settle();
    assert_eq!(
        painted_opacity(&mut r, "guests-records-reorder-a"),
        0.,
        "hidden at rest, in Remove's cell"
    );
    let row = drawn_at(&mut r, "guests-record-a");
    r.cx.simulate_mouse_move(row.center(), None, Modifiers::none());
    r.settle();
    r.settle();
    assert_eq!(painted_opacity(&mut r, "guests-records-reorder-a"), 1.);
    // At the end, after Remove.
    let remove = drawn_at(&mut r, "guests-remove-a");
    assert!(drawn_at(&mut r, "guests-records-reorder-a").left() >= remove.right());
}

#[gpui::test]
fn fr1_always_shows_the_handle_and_remove_beside_it_at_the_end(cx: &mut TestAppContext) {
    use rustryx_components::reorderable::{HandleRevealBehavior, ReorderHandleOptions};
    let mut r = rig(
        cx,
        three(),
        handled(ReorderHandleOptions::default().reveal_behavior(HandleRevealBehavior::Always)),
    );
    r.cx.update(|window, _| window.set_record_painted_elements(true));
    r.settle();
    assert_eq!(painted_opacity(&mut r, "guests-records-reorder-a"), 1.);
    assert_eq!(
        painted_opacity(&mut r, "guests-remove-a"),
        1.,
        "the cell they share does not fade"
    );
}

#[gpui::test]
fn fr1_placement_start_starts_each_record_with_the_handle_before_its_first_field(
    cx: &mut TestAppContext,
) {
    use rustryx_components::reorderable::{HandlePlacement, ReorderHandleOptions};
    let mut r = rig(
        cx,
        three(),
        handled(ReorderHandleOptions::default().placement(HandlePlacement::Start)),
    );
    r.cx.update(|window, _| window.set_record_painted_elements(true));
    r.settle();
    let handle = drawn_at(&mut r, "guests-records-reorder-a");
    let record = drawn_at(&mut r, "guests-record-a");
    let remove = drawn_at(&mut r, "guests-remove-a");
    assert!(
        handle.right() <= record.left() + px(1.),
        "before the record"
    );
    assert!(handle.left() < remove.left());
    // It fades with its record, and keeps its tab stop while hidden.
    assert_eq!(painted_opacity(&mut r, "guests-records-reorder-a"), 0.);
    r.cx.simulate_keystrokes("tab");
    r.settle();
    r.settle();
    let focused = r.cx.update(|window, _| {
        window
            .painted_elements()
            .iter()
            .find(|e| e.selector.as_deref() == Some("guests-records-reorder-a"))
            .map(|e| (e.focused, e.opacity))
    });
    assert_eq!(
        focused,
        Some((true, 1.)),
        "Tab reaches it, and focus shows it"
    );
}

#[gpui::test]
fn fr1_a_hanging_start_handle_takes_no_track_and_the_group_keeps_its_room(cx: &mut TestAppContext) {
    use rustryx_components::reorderable::{HandlePlacement, ReorderHandleOptions};
    let mut r = rig(
        cx,
        three(),
        handled(ReorderHandleOptions::default().placement(HandlePlacement::Start)),
    );
    let group = drawn_at(&mut r, "list-input");
    let record = drawn_at(&mut r, "guests-record-a");
    let handle = drawn_at(&mut r, "guests-records-reorder-a");
    // Outside a container that publishes its padding, the records move in by the
    // whole room: the grip and its target's reach on both sides.
    assert_eq!(record.left() - group.left(), px(24.));
    assert_eq!(
        handle.left(),
        group.left(),
        "its target from the group's edge"
    );
    assert_eq!(handle.right(), record.left(), "to the first field");
}

#[gpui::test]
fn fr1_a_start_handle_that_always_shows_has_a_track_and_the_label_lines_up_past_it(
    cx: &mut TestAppContext,
) {
    use rustryx_components::reorderable::{
        HandlePlacement, HandleRevealBehavior, ReorderHandleOptions,
    };
    let reorderable = create_reorderable(
        ReorderableOptions::new(|_, _, _| {})
            .is_reorderable(|k| *k != ItemKey::from("b"))
            .handle(
                ReorderHandleOptions::default()
                    .placement(HandlePlacement::Start)
                    .reveal_behavior(HandleRevealBehavior::Always),
            ),
    );
    let mut r = rig(
        cx,
        three(),
        Options {
            reorder: Some(reorderable),
            ..Options::default()
        },
    );
    r.cx.update(|window, _| window.set_record_painted_elements(true));
    let group = drawn_at(&mut r, "list-input");
    let record = drawn_at(&mut r, "guests-record-a");
    assert_eq!(record.left(), group.left(), "no room past the group");
    let handle = drawn_at(&mut r, "guests-records-reorder-a");
    assert_eq!(
        handle.left(),
        record.left(),
        "its target from the record's start"
    );
    // A record without a handle keeps the track empty: its field lines up.
    assert!(r.cx.debug_bounds("guests-records-reorder-b").is_none());
    let label = r.cx.update(|window, _| {
        window
            .painted_elements()
            .iter()
            .find(|e| e.kind == "text" && e.text.as_deref() == Some("Name"))
            .map(|e| e.bounds)
    });
    // The label sits past the track (the grip and its reach) and the cell's gap.
    let label = label.expect("the column label");
    assert_eq!(label.left(), record.left() + px(16. + 4. + 4.));
    // So does a field of a record without a handle: its track stays empty.
    let fields = |r: &mut Rig<'_>, key: &str| {
        let record = drawn_at(r, &format!("guests-record-{key}"));
        r.cx.update(|window, _| {
            window
                .painted_elements()
                .iter()
                .filter(|e| {
                    e.kind == "div"
                        && e.bounds.size.height == px(32.)
                        && e.bounds.top() >= record.top()
                        && e.bounds.bottom() <= record.bottom()
                })
                .map(|e| e.bounds.left())
                .fold(px(f32::MAX), |a, b| a.min(b))
        })
    };
    let (with, without) = (fields(&mut r, "a"), fields(&mut r, "b"));
    assert!(with < px(10_000.), "a field was painted");
    assert_eq!(with, without, "every first field starts in one column");
}

#[gpui::test]
fn fr1_an_added_records_first_field_takes_the_focus_not_its_start_handle(cx: &mut TestAppContext) {
    use rustryx_components::reorderable::{HandlePlacement, ReorderHandleOptions};
    let mut r = rig(
        cx,
        three(),
        handled(ReorderHandleOptions::default().placement(HandlePlacement::Start)),
    );
    r.click("guests-add");
    assert_eq!(r.ids(), ["a", "b", "c", "new-1"]);
    let handle_focused = r.cx.update(|window, _| {
        window
            .painted_elements()
            .iter()
            .any(|e| e.selector.as_deref() == Some("guests-records-reorder-new-1") && e.focused)
    });
    assert!(!handle_focused);
}

#[gpui::test]
fn a_record_that_takes_the_first_place_glides_its_fields_from_where_they_were_shown(
    cx: &mut TestAppContext,
) {
    use gpui::{MouseButton, point};
    // The owner applies each move to the value, as an app does.
    let owner: Rc<RefCell<Option<Entity<Vec<Guest>>>>> = Rc::default();
    let o = owner.clone();
    let reorderable = create_reorderable(ReorderableOptions::new(move |mv, _, cx| {
        let ItemKey::Text(key) = &mv.key else {
            return;
        };
        if let Some(value) = o.borrow().as_ref() {
            value.update(cx, |v, cx| {
                if let Some(from) = v.iter().position(|g| g.id == *key) {
                    let moved = v.remove(from);
                    v.insert(mv.to, moved);
                    cx.notify();
                }
            });
        }
    }));
    let mut r = rig(
        cx,
        three(),
        Options {
            reorder: Some(reorderable),
            ..Options::default()
        },
    );
    *owner.borrow_mut() = Some(r.value.clone());
    let b = drawn_at(&mut r, "guests-record-b");
    // The first record carries the column labels above its fields.
    let label = r.cx.update(|window, cx| {
        let theme = rustryx_theme::current(window, cx);
        let t = theme.tokens();
        let rem = window.rem_size();
        t.text.label.size.to_pixels(rem) * t.text.label.leading + t.spacing.s0_5.to_pixels(rem)
    });
    let handle = drawn_at(&mut r, "guests-records-reorder-a").center();
    r.cx.simulate_mouse_down(handle, MouseButton::Left, Modifiers::none());
    let to = point(handle.x, b.bottom() - px(2.));
    for i in 1..=6 {
        let y = handle.y + (to.y - handle.y) * (i as f32 / 6.);
        r.cx.simulate_mouse_move(
            point(handle.x, y),
            Some(MouseButton::Left),
            Modifiers::none(),
        );
        r.cx.run_until_parked();
    }
    r.cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    r.cx.run_until_parked();
    assert_eq!(r.ids(), ["b", "a", "c"]);
    let shown = r.cx.debug_bounds("guests-record-b").expect("drawn");
    // b is first now, with the labels; its fields start where they were shown.
    assert!(
        (shown.top() + label - b.top()).abs() < px(1.),
        "b's fields stay put: {:?} + {label:?} vs {:?}",
        shown.top(),
        b.top()
    );
}

//! The handle option (AST-103 FR1's `handle`, List DD1 and DEC-7, AST-103 DEC-8): where
//! each row's handle sits, when it shows, the room rows keep for it, and its grip, the
//! theme's `list-reorder-handle` icon. Numbered after the FR, DD and DEC items.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, Bounds, Context, InteractiveElement, IntoElement, Modifiers, PaintedElement,
    ParentElement, Pixels, Render, Styled, TestAppContext, VisualTestContext, Window, div, point,
    px,
};

use super::session::{handle_growth, hang_offset};
use super::{
    HandlePlacement, HandleRevealBehavior, ItemKey, ReorderHandleOptions, ReorderHandleSizes,
    ReorderableOptions, create_reorderable,
};
use crate::containers::Card;
use crate::icon::{ComponentIconChoice, IconSource, LIST_REORDER_HANDLE, set_component_icon};
use crate::list::{List, ListEdge, ListItem, ListStyle};

type Build = Rc<dyn Fn() -> AnyElement>;

struct Host(Build);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().pt(px(40.)).pl(px(40.)).child((self.0)())
    }
}

fn host(
    cx: &mut TestAppContext,
    build: impl Fn() -> AnyElement + 'static,
) -> &mut VisualTestContext {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
    });
    let (_, cx) = cx.add_window_view(move |_, _| Host(Rc::new(build)));
    cx.update(|window, _| {
        window.activate_window();
        window.set_record_painted_elements(true);
    });
    settle(cx);
    cx
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

fn wait(cx: &mut VisualTestContext, ms: u64) {
    for _ in 0..(ms / 16) {
        cx.executor().advance_clock(Duration::from_millis(16));
        settle(cx);
    }
}

fn bounds(cx: &mut VisualTestContext, selector: &str) -> Bounds<Pixels> {
    cx.debug_bounds(Box::leak(selector.to_string().into_boxed_str()))
        .unwrap_or_else(|| panic!("{selector} is not drawn"))
}

fn drawn(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.debug_bounds(Box::leak(selector.to_string().into_boxed_str()))
        .is_some()
}

/// The elements the last frame painted.
fn painted(cx: &mut VisualTestContext) -> Vec<PaintedElement> {
    cx.update(|window, _| window.painted_elements().to_vec())
}

/// The painted element with the debug selector `selector`.
fn painted_one(cx: &mut VisualTestContext, selector: &str) -> PaintedElement {
    painted(cx)
        .into_iter()
        .find(|e| e.selector.as_deref() == Some(selector))
        .unwrap_or_else(|| panic!("{selector} was not painted"))
}

/// What the handle `selector` draws inside it: its SVGs' sources.
fn grip_sources(cx: &mut VisualTestContext, selector: &str) -> Vec<String> {
    let all = painted(cx);
    let Some(at) = all
        .iter()
        .position(|e| e.selector.as_deref() == Some(selector))
    else {
        panic!("{selector} was not painted");
    };
    let inside = |mut i: usize| {
        while let Some(parent) = all[i].parent {
            if parent == at {
                return true;
            }
            i = parent;
        }
        false
    };
    (0..all.len())
        .filter(|i| all[*i].kind == "svg" && inside(*i))
        .filter_map(|i| all[i].source.as_ref().map(|s| s.to_string()))
        .collect()
}

/// A list of three rows, reorderable with `handle` (none: not reorderable), whose rows
/// `fixed` keep their place.
#[derive(Clone)]
struct Rows {
    /// Prefixes the list's and rows' ids, so two lists can share a host.
    prefix: &'static str,
    handle: Option<ReorderHandleOptions>,
    reorderable: bool,
    fixed: Option<&'static str>,
    edge: ListEdge,
    list_style: ListStyle,
    in_card: bool,
    start_content: bool,
    end_content: bool,
    disabled: bool,
}

impl Default for Rows {
    fn default() -> Self {
        Rows {
            prefix: "",
            handle: None,
            reorderable: true,
            fixed: None,
            edge: ListEdge::Padded,
            list_style: ListStyle::None,
            in_card: true,
            start_content: false,
            end_content: false,
            disabled: false,
        }
    }
}

const NAMES: [&str; 3] = ["Inbox", "Sent", "Trash"];

fn rows(r: Rows) -> impl Fn() -> AnyElement + 'static {
    move || {
        let mut options = ReorderableOptions::new(|_, _, _| {});
        if let Some(handle) = r.handle {
            options = options.handle(handle);
        }
        if let Some(fixed) = r.fixed {
            options = options.is_reorderable(move |k| *k != ItemKey::from(fixed));
        }
        let p = r.prefix;
        let mut list = List::new(format!("{p}mail"))
            .aria_label("Mail")
            .edge(r.edge)
            .list_style(r.list_style);
        if r.reorderable {
            list = list.reorderable(create_reorderable(options));
        }
        let list = list.children(NAMES.iter().map(|name| {
            let mut row = ListItem::new(format!("{p}{name}"), *name)
                .item_key(*name)
                .disabled(r.disabled);
            if r.start_content {
                row = row.start_content(
                    div()
                        .debug_selector(move || format!("{p}{name}-start"))
                        .size(px(16.)),
                );
            }
            if r.end_content {
                row = row.end_content(
                    div()
                        .debug_selector(move || format!("{p}{name}-end"))
                        .size(px(16.)),
                );
            }
            row
        }));
        let body = if r.in_card {
            Card::new().child(list).into_any_element()
        } else {
            list.into_any_element()
        };
        div()
            .debug_selector(move || format!("{p}host"))
            .w(px(320.))
            .child(body)
            .into_any_element()
    }
}

/// Two lists, one above the other: `a` and `b` (`b`'s ids prefixed `p-`).
fn both(a: Rows, b: Rows) -> impl Fn() -> AnyElement + 'static {
    let (a, b) = (rows(a), rows(Rows { prefix: "p-", ..b }));
    move || {
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(a())
            .child(b())
            .into_any_element()
    }
}

fn adaptive() -> ReorderHandleOptions {
    ReorderHandleOptions::default().reveal_behavior(HandleRevealBehavior::Adaptive)
}

fn at_start() -> ReorderHandleOptions {
    ReorderHandleOptions::default().placement(HandlePlacement::Start)
}

fn hover(cx: &mut VisualTestContext, at: gpui::Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    settle(cx);
}

// ---- FR1: the handle option --------------------------------------------------

#[test]
fn fr1_the_handle_option_defaults_to_the_end_and_leaves_the_reveal_to_the_collection() {
    let options = ReorderHandleOptions::default();
    assert_eq!(options.placement, HandlePlacement::End);
    assert_eq!(options.reveal_behavior, None);
    assert!(options.is_always_visible(HandleRevealBehavior::Always));
    assert!(!options.is_always_visible(HandleRevealBehavior::Adaptive));
    let given = options.reveal_behavior(HandleRevealBehavior::Always);
    assert!(given.is_always_visible(HandleRevealBehavior::Adaptive));
}

#[test]
fn fr1_an_adapted_object_places_its_handles_as_the_owners_does() {
    let owner = create_reorderable(ReorderableOptions::new(|_, _, _| {}).handle(at_start()));
    let adapted = owner.adapt(ReorderableOptions::new(|_, _, _| {}));
    assert_eq!(adapted.handle_options().placement, HandlePlacement::Start);
    let own = owner.adapt(ReorderableOptions::new(|_, _, _| {}).handle(adaptive()));
    assert_eq!(
        own.handle_options(),
        adaptive(),
        "an adapter's own option wins"
    );
}

#[gpui::test]
fn fr1_the_handle_ends_each_row_by_default_after_its_end_content(cx: &mut TestAppContext) {
    let cx = host(
        cx,
        rows(Rows {
            end_content: true,
            ..Rows::default()
        }),
    );
    let handle = bounds(cx, "mail-reorder-Inbox");
    let label = bounds(cx, "Inbox-label");
    let end = bounds(cx, "Inbox-end");
    assert!(handle.left() > label.right(), "after the label");
    // In the end slot its grip sits against the end content; its target reaches past it.
    assert_eq!(handle.left() + px(4.), end.right(), "after the end content");
}

#[gpui::test]
fn fr1_placement_start_starts_each_row_before_its_start_content(cx: &mut TestAppContext) {
    let cx = host(
        cx,
        rows(Rows {
            handle: Some(at_start()),
            start_content: true,
            end_content: true,
            ..Rows::default()
        }),
    );
    let handle = bounds(cx, "mail-reorder-Inbox");
    let start = bounds(cx, "Inbox-start");
    let label = bounds(cx, "Inbox-label");
    let end = bounds(cx, "Inbox-end");
    assert!(handle.right() <= start.left(), "before the start content");
    assert!(start.right() <= label.left());
    assert!(
        end.left() >= label.right(),
        "the end keeps only the end content"
    );
    assert!(handle.right() < end.left());
}

#[gpui::test]
fn fr1_placement_start_puts_the_handle_after_the_list_marker(cx: &mut TestAppContext) {
    let cx = host(
        cx,
        rows(Rows {
            handle: Some(at_start()),
            list_style: ListStyle::Decimal,
            ..Rows::default()
        }),
    );
    let handle = bounds(cx, "mail-reorder-Inbox");
    let marker = painted(cx)
        .into_iter()
        .find(|e| e.kind == "text" && e.text.as_deref() == Some("1."))
        .expect("the counter");
    assert!(marker.bounds.right() <= handle.left(), "after the marker");
    assert!(handle.right() <= bounds(cx, "Inbox-label").left());
}

#[gpui::test]
fn fr1_list_handles_always_show_by_default(cx: &mut TestAppContext) {
    let cx = host(cx, rows(Rows::default()));
    assert_eq!(painted_one(cx, "mail-reorder-Inbox").opacity, 1.);
    assert_eq!(painted_one(cx, "mail-reorder-Sent").opacity, 1.);
}

#[gpui::test]
fn fr1_adaptive_shows_the_handle_while_its_row_is_hovered_and_keeps_its_tab_stop(
    cx: &mut TestAppContext,
) {
    let cx = host(
        cx,
        rows(Rows {
            handle: Some(adaptive()),
            ..Rows::default()
        }),
    );
    assert_eq!(
        painted_one(cx, "mail-reorder-Sent").opacity,
        0.,
        "hidden at rest"
    );
    let at = bounds(cx, "Sent-label").center();
    hover(cx, at);
    wait(cx, 400);
    assert_eq!(painted_one(cx, "mail-reorder-Sent").opacity, 1., "hovered");
    assert_eq!(painted_one(cx, "mail-reorder-Inbox").opacity, 0.);
    // Hidden, it keeps its tab stop: Tab reaches it, and the focus shows it.
    hover(cx, point(px(5.), px(5.)));
    wait(cx, 400);
    cx.simulate_keystrokes("tab");
    settle(cx);
    wait(cx, 400);
    let first = painted_one(cx, "mail-reorder-Inbox");
    assert!(first.focused, "the first handle takes the focus");
    assert_eq!(first.opacity, 1., "focused, it shows");
}

#[gpui::test]
fn fr1_adaptive_keeps_the_handle_shown_while_the_pointer_is_on_it(cx: &mut TestAppContext) {
    let cx = host(
        cx,
        rows(Rows {
            handle: Some(adaptive().placement(HandlePlacement::Start)),
            ..Rows::default()
        }),
    );
    let at = bounds(cx, "Sent-label").center();
    hover(cx, at);
    wait(cx, 400);
    // The handle hangs outside the row's box: the pointer on it keeps it shown.
    let handle = bounds(cx, "mail-reorder-Sent");
    assert!(handle.left() < bounds(cx, "Sent").left(), "outside the row");
    hover(cx, point(handle.left() + px(2.), handle.center().y));
    wait(cx, 400);
    assert_eq!(painted_one(cx, "mail-reorder-Sent").opacity, 1.);
}

#[gpui::test]
fn fr1_adaptive_hangs_outside_the_rows_text_taking_room_from_the_hosts_padding(
    cx: &mut TestAppContext,
) {
    let cx = host(
        cx,
        both(
            Rows {
                handle: Some(adaptive().placement(HandlePlacement::Start)),
                ..Rows::default()
            },
            Rows {
                reorderable: false,
                ..Rows::default()
            },
        ),
    );
    let plain = bounds(cx, "p-Inbox-label");
    let label = bounds(cx, "Inbox-label");
    assert_eq!(label.left(), plain.left(), "the text keeps its place");
    assert_eq!(label.right(), plain.right(), "and its width");
    // Its target stops at the row's content.
    let handle = bounds(cx, "mail-reorder-Inbox");
    assert_eq!(handle.right(), label.left());
    assert_eq!(handle.size.width, px(24.));
}

#[gpui::test]
fn fr1_adaptive_at_the_end_hangs_past_the_rows_text(cx: &mut TestAppContext) {
    let cx = host(
        cx,
        rows(Rows {
            handle: Some(adaptive()),
            end_content: true,
            ..Rows::default()
        }),
    );
    let end = bounds(cx, "Inbox-end");
    let row = bounds(cx, "Inbox");
    assert_eq!(
        end.right(),
        row.right() - px(8.),
        "the end content keeps the row's end"
    );
    let handle = bounds(cx, "mail-reorder-Inbox");
    assert_eq!(
        handle.left(),
        end.right(),
        "its target starts at the content"
    );
}

#[gpui::test]
fn fr1_adaptive_moves_rows_in_by_the_room_a_host_without_padding_lacks(cx: &mut TestAppContext) {
    let cx = host(
        cx,
        rows(Rows {
            handle: Some(adaptive().placement(HandlePlacement::Start)),
            in_card: false,
            ..Rows::default()
        }),
    );
    let host_box = bounds(cx, "host");
    let row = bounds(cx, "Inbox");
    // The room: the hang and its target's reach, less a padded row's inset.
    let sizes = ReorderHandleSizes::at(px(16.));
    assert_eq!(row.left() - host_box.left(), hang_offset(sizes) - px(8.));
    let handle = bounds(cx, "mail-reorder-Inbox");
    assert!(
        handle.left() >= host_box.left(),
        "no handle reaches past the host"
    );
}

#[gpui::test]
fn fr1_adaptive_sits_in_the_row_under_outset_and_bleed(cx: &mut TestAppContext) {
    let cx = host(
        cx,
        rows(Rows {
            handle: Some(adaptive().placement(HandlePlacement::Start)),
            edge: ListEdge::Outset,
            ..Rows::default()
        }),
    );
    let row = bounds(cx, "Inbox");
    let handle = bounds(cx, "mail-reorder-Inbox");
    assert!(handle.left() >= row.left(), "inside the row");
    assert!(handle.right() <= bounds(cx, "Inbox-label").left());
}

#[gpui::test]
fn fr1_adaptive_under_a_coarse_pointer_always_shows_in_the_row(cx: &mut TestAppContext) {
    cx.update(|cx| rustryx_primitives::modality::set_primary_pointer_coarse(Some(true), cx));
    let cx = host(
        cx,
        rows(Rows {
            handle: Some(adaptive().placement(HandlePlacement::Start)),
            ..Rows::default()
        }),
    );
    assert_eq!(painted_one(cx, "mail-reorder-Inbox").opacity, 1.);
    let row = bounds(cx, "Inbox");
    let handle = bounds(cx, "mail-reorder-Inbox");
    assert!(handle.left() >= row.left(), "in its row");
    assert!(handle.right() <= bounds(cx, "Inbox-label").left());
    cx.update(|_, cx| rustryx_primitives::modality::set_primary_pointer_coarse(None, cx));
}

#[gpui::test]
fn fr1_at_the_start_a_row_that_stays_put_keeps_its_neighbours_handle_room(cx: &mut TestAppContext) {
    let cx = host(
        cx,
        rows(Rows {
            handle: Some(at_start()),
            fixed: Some("Trash"),
            ..Rows::default()
        }),
    );
    assert!(!drawn(cx, "mail-reorder-Trash"));
    assert_eq!(
        bounds(cx, "Trash-label").left(),
        bounds(cx, "Inbox-label").left(),
        "the labels line up"
    );
}

#[gpui::test]
fn fr1_at_the_end_a_row_that_stays_put_keeps_no_room(cx: &mut TestAppContext) {
    let cx = host(
        cx,
        rows(Rows {
            fixed: Some("Trash"),
            ..Rows::default()
        }),
    );
    let trash = bounds(cx, "Trash-label");
    assert_eq!(trash.left(), bounds(cx, "Inbox-label").left());
    assert!(
        trash.right() > bounds(cx, "Inbox-label").right(),
        "its text runs to its end"
    );
}

#[gpui::test]
fn fr1_after_a_marker_a_row_that_stays_put_keeps_the_handle_room(cx: &mut TestAppContext) {
    let cx = host(
        cx,
        rows(Rows {
            handle: Some(adaptive().placement(HandlePlacement::Start)),
            fixed: Some("Trash"),
            list_style: ListStyle::Disc,
            ..Rows::default()
        }),
    );
    assert_eq!(
        bounds(cx, "Trash-label").left(),
        bounds(cx, "Inbox-label").left(),
        "after a marker the handles always take their place"
    );
}

#[gpui::test]
fn fr1_a_disabled_rows_hanging_handle_dims_itself(cx: &mut TestAppContext) {
    let cx = host(
        cx,
        rows(Rows {
            handle: Some(adaptive()),
            disabled: true,
            ..Rows::default()
        }),
    );
    let at = bounds(cx, "Inbox-label").center();
    hover(cx, at);
    wait(cx, 400);
    let handle = painted_one(cx, "mail-reorder-Inbox");
    assert_eq!(handle.opacity, 0.5, "half, as the row's text");
}

// ---- DEC-8: the grip is the shared `drag` icon, through a component icon slot -------

fn core_path(name: &str) -> String {
    rustryx_icons::core_icon_path(name)
        .expect("a core icon")
        .to_string()
}

#[gpui::test]
fn dec8_the_grip_is_the_drag_icon_at_the_sm_size(cx: &mut TestAppContext) {
    let cx = host(cx, rows(Rows::default()));
    assert_eq!(
        grip_sources(cx, "mail-reorder-Inbox"),
        [core_path("drag")],
        "one icon, the drag meaning"
    );
    let svg = painted(cx)
        .into_iter()
        .find(|e| e.kind == "svg" && e.source.as_deref() == Some(core_path("drag").as_str()))
        .expect("the grip");
    assert_eq!(svg.bounds.size, gpui::size(px(16.), px(16.)), "the sm size");
    assert!(
        svg.role.is_none() && svg.label.is_none(),
        "decoration, hidden from assistive technology"
    );
}

#[gpui::test]
fn dec8_the_theme_replaces_the_grip_and_null_draws_none_but_keeps_the_handle(
    cx: &mut TestAppContext,
) {
    let cx = host(cx, rows(Rows::default()));
    let at = bounds(cx, "mail-reorder-Inbox");
    cx.update(|_, cx| {
        set_component_icon(
            LIST_REORDER_HANDLE,
            |_| ComponentIconChoice::Icon(IconSource::Named("menu".into())),
            cx,
        )
    });
    settle(cx);
    assert_eq!(grip_sources(cx, "mail-reorder-Inbox"), [core_path("menu")]);
    cx.update(|_, cx| set_component_icon(LIST_REORDER_HANDLE, |_| ComponentIconChoice::Hidden, cx));
    settle(cx);
    assert!(grip_sources(cx, "mail-reorder-Inbox").is_empty(), "no grip");
    // It keeps its name, its place, its target and its toggle.
    let handle = painted_one(cx, "mail-reorder-Inbox");
    assert_eq!(handle.label.as_deref(), Some("Reorder Inbox"));
    assert_eq!(bounds(cx, "mail-reorder-Inbox"), at);
    cx.simulate_click(at.center(), Modifiers::none());
    settle(cx);
    assert!(
        drawn(cx, "mail-hint-down"),
        "reorder mode, from the bare target"
    );
    cx.update(|_, cx| crate::icon::clear_component_icon(LIST_REORDER_HANDLE, cx));
}

// ---- List DD1 and DEC-7: the handle is its grip alone --------------------------------

#[gpui::test]
fn dd1_a_24px_target_round_a_1rem_grip_that_takes_only_the_grip_in_its_row(
    cx: &mut TestAppContext,
) {
    let cx = host(
        cx,
        both(
            Rows::default(),
            Rows {
                reorderable: false,
                ..Rows::default()
            },
        ),
    );
    let plain = bounds(cx, "p-Inbox");
    let handle = bounds(cx, "mail-reorder-Inbox");
    assert_eq!(handle.size, gpui::size(px(24.), px(24.)), "the target");
    assert_eq!(
        bounds(cx, "Inbox").size.height,
        plain.size.height,
        "a compact row stays compact"
    );
    // A padded row's handle sits in its inset: its target reaches the row's edge.
    assert_eq!(handle.right(), bounds(cx, "Inbox").right() - px(4.));
}

#[gpui::test]
fn dd1_quiet_at_rest_and_reorder_mode_fills_the_target(cx: &mut TestAppContext) {
    let cx = host(cx, rows(Rows::default()));
    let rest = painted_one(cx, "mail-reorder-Inbox");
    assert!(
        rest.background.is_none_or(|b| b.a == 0.),
        "no fill at rest: {:?}",
        rest.background
    );
    let at = bounds(cx, "mail-reorder-Inbox").center();
    cx.simulate_click(at, Modifiers::none());
    settle(cx);
    let pressed = painted_one(cx, "mail-reorder-Inbox");
    let fill = cx.update(|window, cx| {
        rustryx_theme::current(window, cx)
            .tokens()
            .color
            .overlay_pressed
    });
    assert_eq!(pressed.background, Some(fill));
    assert_eq!(pressed.corner_radii.top_left, px(4.), "rounded corners");
    let icon = cx.update(|window, cx| {
        rustryx_theme::current(window, cx)
            .tokens()
            .color
            .icon_secondary
    });
    assert_eq!(pressed.text_color, icon, "the secondary icon color");
}

// ---- The handle's sizes and a finger's reach ------------------------------------------

#[test]
fn the_handle_sizes_derive_from_the_grip_and_the_touch_target() {
    let sizes = ReorderHandleSizes::at(px(16.));
    assert_eq!(sizes.grip, px(16.));
    assert_eq!(sizes.target_reach, px(4.), "to 24 px");
    let min = rustryx_primitives::gestures::hit_area::MIN_TOUCH_TARGET;
    assert_eq!(
        sizes.touch_reach,
        (px(min) - px(16.)) / 2.,
        "half of what 44 px leaves"
    );
    assert_eq!(
        ReorderHandleSizes::at(px(20.)).target_reach,
        px(4.),
        "at least 4 px"
    );
}

#[test]
fn a_fingers_target_grows_toward_44px_but_stays_inside_its_list() {
    use rustryx_primitives::gestures::hit_area::HitRect;
    let list = Bounds::new(point(px(0.), px(100.)), gpui::size(px(300.), px(200.)));
    // The first row's handle, 10 px below the list's top.
    let target = HitRect {
        left: 270.,
        top: 110.,
        right: 294.,
        bottom: 134.,
    };
    let growth = handle_growth(&target, list);
    assert_eq!(growth.left, 10.);
    assert_eq!(growth.right, 10.);
    assert_eq!(growth.top, 10., "up to the list's top");
    assert_eq!(growth.bottom, 10.);
    let first = HitRect {
        top: 104.,
        bottom: 128.,
        ..target
    };
    assert_eq!(
        handle_growth(&first, list).top,
        4.,
        "clamped at the list's top"
    );
}

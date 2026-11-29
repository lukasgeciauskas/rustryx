//! Table Infinity's tests: upstream's `scrollWindow.test.ts` (the logical positions) and
//! `useTableInfinityVirtualization.test.tsx` (the window, both directions, the scrollbars),
//! the latter on a headless window with a screen reader attached, so each check reads the
//! accessibility tree as upstream's read the DOM.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, Context, HeadlessAppContext, InteractiveElement,
    IntoElement, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    NoopTextSystem, ParentElement, Pixels, PlatformInput, Point, Render, RenderOnce, ScrollDelta,
    ScrollEvent, StatefulInteractiveElement, Styled, Window, accesskit, div, point, px, size,
};
use rustryx_components::table::{Record, Table, TableColumn, pixel};
use rustryx_i18n::Direction;

use super::scroll_window::*;
use super::*;

// ---- scrollWindow.test.ts: InfinityList logical position ----------------------------

const GEOMETRY: ScrollGeometry = ScrollGeometry {
    item_count: 1_000_000_000,
    item_height: 32.,
    viewport_height: 320.,
};

fn at(index: usize, offset: f64) -> ScrollPosition {
    ScrollPosition { index, offset }
}

#[test]
fn retains_fractional_input_at_a_distant_index_in_both_directions() {
    let initial = jump_to_item(&GEOMETRY, 750_000_003);
    let forward = move_position(&GEOMETRY, initial, 32.25);
    assert_eq!(forward, at(750_000_004, 0.25));
    assert_eq!(
        move_position(&GEOMETRY, forward, -32.5),
        at(750_000_002, 31.75)
    );
}

#[test]
fn clamps_only_at_the_actual_list_ends_including_a_partial_last_viewport() {
    let partial = ScrollGeometry {
        viewport_height: 310.,
        ..GEOMETRY
    };
    let start = jump_to_item(&partial, 0);
    assert_eq!(move_position(&partial, start, -1e15), start);
    assert_eq!(
        move_position(&partial, start, 1e15),
        at(partial.item_count - 10, 10.)
    );
    assert_eq!(
        read_scroll_window(&partial, end_position(&partial)).end,
        partial.item_count
    );
    assert_eq!(move_position(&partial, start, f64::INFINITY), start);
}

#[test]
fn retains_the_mounted_range_until_a_visible_item_would_leave_it() {
    let initial = jump_to_item(&GEOMETRY, 750_000_003);
    let range = read_scroll_window(&GEOMETRY, initial);
    assert_eq!(
        range,
        ScrollRange {
            start: initial.index - 4,
            end: initial.index + 14,
        }
    );
    assert!(covers_viewport(
        &GEOMETRY,
        move_position(&GEOMETRY, initial, 128.),
        range
    ));
    let next = move_position(&GEOMETRY, initial, 128.25);
    assert!(!covers_viewport(&GEOMETRY, next, range));
    assert!(covers_viewport(
        &GEOMETRY,
        next,
        read_scroll_window(&GEOMETRY, next)
    ));
}

#[test]
fn maps_scrollbar_endpoints_to_the_logical_endpoints() {
    let end = end_position(&GEOMETRY);
    assert_eq!(position_at_fraction(&GEOMETRY, -0.5), at(0, 0.));
    assert_eq!(position_at_fraction(&GEOMETRY, 1.5), end);
    assert_eq!(scroll_fraction(&GEOMETRY, end), 1.);
    let quarter = scroll_fraction(&GEOMETRY, position_at_fraction(&GEOMETRY, 0.25));
    assert!((quarter - 0.25).abs() < 0.005, "{quarter}");
}

#[test]
fn handles_empty_and_fitting_lists() {
    for item_count in [0, 3] {
        let model = ScrollGeometry {
            item_count,
            ..GEOMETRY
        };
        let position = move_position(&model, jump_to_item(&model, 42), 120.);
        assert_eq!(position, at(0, 0.));
        assert_eq!(
            read_scroll_window(&model, position),
            ScrollRange {
                start: 0,
                end: item_count,
            }
        );
    }
}

// ---- useTableInfinityVirtualization.test.tsx: Table Infinity window ------------------

/// The fixture's options and its host's direction.
#[derive(Clone, Copy)]
struct Config {
    direction: Option<Direction>,
    /// The direction a provider above the fixture sets (upstream's host `dir`).
    host: Option<Direction>,
    viewport_height: u32,
    row_count: usize,
    column_count: usize,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            direction: None,
            host: None,
            viewport_height: 320,
            row_count: 1_000_000_000,
            column_count: 1_000_000,
        }
    }
}

type Stash = Rc<RefCell<Option<TableInfinity<Record>>>>;

fn options(config: Config) -> TableInfinityOptions<Record> {
    TableInfinityOptions {
        row_count: config.row_count,
        column_count: config.column_count,
        row_height: 32,
        column_width: 112,
        viewport_width: 448,
        viewport_height: config.viewport_height,
        header_height: 36,
        direction: config.direction,
        viewport_label: "Table viewport".into(),
        row_scrollbar_label: "Scroll rows".into(),
        column_scrollbar_label: "Scroll columns".into(),
        get_row: Rc::new(|index| Record::new().with("id", index)),
        get_column: Rc::new(|index| {
            TableColumn::new(index.to_string())
                .width(pixel(112.))
                .header(format!("Column {}", index + 1))
        }),
    }
}

/// Upstream's `Fixture`: a Middle button and the table.
#[derive(IntoElement)]
struct Fixture {
    config: Config,
    stash: Stash,
}

impl RenderOnce for Fixture {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let infinity = use_table_infinity_virtualization("t", options(self.config), window, cx)
            .expect("the fixture's geometry is valid");
        *self.stash.borrow_mut() = Some(infinity.clone());
        let jump = infinity.clone();
        div()
            .child(
                div()
                    .id("middle")
                    .debug_selector(|| "middle".into())
                    .w(px(80.))
                    .h(px(24.))
                    .on_click(move |_, window, cx| {
                        jump.scroll_to_cell(500_000_000, 500_000, window, cx)
                    }),
            )
            .child(infinity.table_props(Table::new("archive").id_key("id").label("Archive")))
    }
}

struct Host {
    config: Rc<RefCell<Config>>,
    stash: Stash,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let config = *self.config.borrow();
        let content = div().size_full().child(Fixture {
            config,
            stash: self.stash.clone(),
        });
        match config.host {
            Some(dir) => rustryx_i18n::provider(rustryx_i18n::current(cx).dir(dir), content)
                .into_any_element(),
            None => content.into_any_element(),
        }
    }
}

/// A headless window with a screen reader attached.
struct Screen {
    cx: HeadlessAppContext,
    window: AnyWindowHandle,
    config: Rc<RefCell<Config>>,
    stash: Stash,
}

impl Screen {
    fn open(config: Config) -> Self {
        let mut cx = HeadlessAppContext::new(Arc::new(NoopTextSystem));
        cx.update(|cx| {
            rustryx_theme::init(cx);
            rustryx_primitives::focus::init(cx);
        });
        let config = Rc::new(RefCell::new(config));
        let stash: Stash = Rc::default();
        let (host_config, host_stash) = (config.clone(), stash.clone());
        let window: AnyWindowHandle = cx
            .open_window(size(px(1000.), px(800.)), move |_, cx| {
                cx.new(|_| Host {
                    config: host_config,
                    stash: host_stash,
                })
            })
            .expect("a headless window opens")
            .into();
        cx.update_window(window, |_, window, _| window.activate_window())
            .ok();
        assert!(
            cx.activate_accessibility(window),
            "a screen reader attaches"
        );
        let mut screen = Screen {
            cx,
            window,
            config,
            stash,
        };
        screen.frame();
        screen
    }

    /// Upstream's `frame()`: the frames a change asks for.
    fn frame(&mut self) {
        for _ in 0..3 {
            self.cx
                .update_window(self.window, |_, window, _| window.refresh())
                .ok();
            self.cx.run_until_parked();
            self.cx.simulate_scheduled_frame(self.window);
            self.cx.run_until_parked();
        }
    }

    fn rerender(&mut self, f: impl FnOnce(&mut Config)) {
        f(&mut self.config.borrow_mut());
        self.frame();
    }

    fn bounds(&mut self, selector: &str) -> Bounds<Pixels> {
        self.cx
            .debug_bounds(self.window, selector)
            .unwrap_or_else(|| panic!("nothing drew {selector}"))
    }

    fn shown(&mut self, selector: &str) -> bool {
        self.cx.debug_bounds(self.window, selector).is_some()
    }

    fn tree(&mut self) -> Tree {
        let scale = self
            .cx
            .update_window(self.window, |_, window, _| window.scale_factor())
            .unwrap_or(1.) as f64;
        Tree {
            update: self.cx.accessibility_tree(self.window).expect("a tree"),
            scale,
        }
    }

    fn infinity(&self) -> TableInfinity<Record> {
        self.stash.borrow().clone().expect("the fixture rendered")
    }

    /// Upstream's translations: the table's sideways shift and the body's upward one.
    fn translation(&mut self) -> (f64, f64) {
        let infinity = self.infinity();
        self.cx.update(|cx| {
            let c = infinity.controller.read(cx);
            let paint = frame_paint(&c.axes, c.position, c.mounted, c.inline_sign);
            (paint.table_x, -paint.body_y)
        })
    }

    /// A wheel event with the DOM's deltas (positive towards the end); whether the table
    /// took it (upstream's `preventDefault`).
    fn wheel(&mut self, at: Point<Pixels>, dx: f32, dy: f32, modifiers: Modifiers) -> bool {
        let handled = self.cx.simulate_event(
            self.window,
            PlatformInput::Scroll(ScrollEvent {
                position: at,
                delta: ScrollDelta::Pixels(point(px(-dx), px(-dy))),
                modifiers,
                ..Default::default()
            }),
        );
        self.cx.run_until_parked();
        handled
    }

    fn down(&mut self, at: Point<Pixels>) {
        self.cx.simulate_event(
            self.window,
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: at,
                click_count: 1,
                ..Default::default()
            }),
        );
        self.cx.run_until_parked();
    }

    fn drag_to(&mut self, at: Point<Pixels>) {
        self.cx.simulate_event(
            self.window,
            PlatformInput::MouseMove(MouseMoveEvent {
                position: at,
                pressed_button: Some(MouseButton::Left),
                ..Default::default()
            }),
        );
        self.cx.run_until_parked();
    }

    fn up(&mut self, at: Point<Pixels>) {
        self.cx.simulate_event(
            self.window,
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: at,
                click_count: 1,
                ..Default::default()
            }),
        );
        self.cx.run_until_parked();
    }

    fn click(&mut self, selector: &str) {
        let at = self.bounds(selector).center();
        self.down(at);
        self.up(at);
        self.frame();
    }

    fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(self.window, keys);
    }
}

/// The accessibility tree of the last frame.
struct Tree {
    update: accesskit::TreeUpdate,
    scale: f64,
}

impl Tree {
    fn nodes(&self) -> impl Iterator<Item = (accesskit::NodeId, &accesskit::Node)> {
        self.update.nodes.iter().map(|(id, node)| (*id, node))
    }

    fn find(&self, role: accesskit::Role, name: &str) -> (accesskit::NodeId, &accesskit::Node) {
        self.nodes()
            .find(|(_, n)| n.role() == role && n.label() == Some(name))
            .unwrap_or_else(|| panic!("no {role:?} named {name}"))
    }

    fn count(&self, role: accesskit::Role) -> usize {
        self.nodes().filter(|(_, n)| n.role() == role).count()
    }

    fn parent(&self, child: accesskit::NodeId) -> &accesskit::Node {
        self.nodes()
            .find(|(_, n)| n.children().contains(&child))
            .map(|(_, n)| n)
            .expect("a parent")
    }

    /// The node of this role that covers these bounds.
    fn at(&self, role: accesskit::Role, bounds: Bounds<Pixels>) -> accesskit::NodeId {
        let near = |a: f64, b: Pixels| (a / self.scale - f64::from(f32::from(b))).abs() < 0.75;
        self.nodes()
            .find(|(_, n)| {
                n.role() == role
                    && n.bounds().is_some_and(|r| {
                        near(r.x0, bounds.left())
                            && near(r.y0, bounds.top())
                            && near(r.x1, bounds.right())
                            && near(r.y1, bounds.bottom())
                    })
            })
            .map(|(id, _)| id)
            .unwrap_or_else(|| panic!("no {role:?} at {bounds:?}"))
    }

    fn node(&self, id: accesskit::NodeId) -> &accesskit::Node {
        self.nodes()
            .find(|(i, _)| *i == id)
            .map(|(_, n)| n)
            .expect("the node")
    }

    fn value(&self, name: &str) -> f64 {
        self.find(accesskit::Role::ScrollBar, name)
            .1
            .numeric_value()
            .expect("a value")
    }
}

/// Upstream's `verifyCell`: the cell `R{row} C{column}` is mounted, at its column's
/// place in the full table, in a row at its place among every row (the header is 1).
fn verify_cell(s: &mut Screen, row: usize, column: usize) {
    let bounds = s.bounds(&format!("archive-cell-s{}-{}", row - 1, column - 1));
    let tree = s.tree();
    let cell = tree.at(accesskit::Role::Cell, bounds);
    assert_eq!(
        tree.node(cell).column_index(),
        Some(column),
        "R{row} C{column}"
    );
    assert_eq!(
        tree.parent(cell).row_index(),
        Some(row + 1),
        "R{row} C{column}"
    );
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn mounts_a_bounded_native_table_and_replaces_both_ranges_in_one_frame() {
    let mut s = Screen::open(Config::default());
    let tree = s.tree();
    let (_, table) = tree.find(accesskit::Role::Table, "Archive");
    assert_eq!(table.row_count(), Some(1_000_000_001));
    assert_eq!(table.column_count(), Some(1_000_000));
    verify_cell(&mut s, 1, 1);

    s.click("middle");
    verify_cell(&mut s, 500_000_001, 500_001);
    assert!(s.tree().count(accesskit::Role::Cell) <= 247);

    let viewport = s.bounds("t-viewport");
    let anchor = s.bounds("archive-cell-s500000000-500000");
    assert!(s.wheel(viewport.center(), 1.25, 2.5, Modifiers::none()));
    s.frame();
    // The same range: the anchor keeps its cell, and the table moves instead.
    assert!(s.shown("archive-cell-s500000000-500000"));
    let (x, y) = s.translation();
    assert!(near(x, -449.25) && near(y, -130.5), "{x} {y}");
    let moved = s.bounds("archive-cell-s500000000-500000");
    assert!((f32::from(anchor.left() - moved.left()) - 1.25).abs() < 0.51);
    assert!((f32::from(anchor.top() - moved.top()) - 2.5).abs() < 0.51);

    let zoom = Modifiers {
        control: true,
        ..Modifiers::none()
    };
    assert!(!s.wheel(viewport.center(), 800., 600., zoom));
    s.frame();
    let (x, _) = s.translation();
    assert!(near(x, -449.25), "{x}");

    s.wheel(viewport.center(), 1_120., 640., Modifiers::none());
    s.frame();
    verify_cell(&mut s, 500_000_021, 500_011);
}

#[test]
fn inherits_the_document_direction_unless_an_explicit_direction_is_supplied() {
    let mut s = Screen::open(Config {
        host: Some(Direction::Rtl),
        ..Config::default()
    });
    // Right to left the first column holds the right edge.
    assert!(s.bounds("archive-header-0").left() > s.bounds("archive-header-1").left());
    s.rerender(|c| c.direction = Some(Direction::Ltr));
    assert!(s.bounds("archive-header-0").left() < s.bounds("archive-header-1").left());
}

#[test]
fn uses_the_new_direction_after_the_host_changes_without_remounting() {
    let mut s = Screen::open(Config {
        host: Some(Direction::Ltr),
        ..Config::default()
    });
    let controller = s.infinity().controller.entity_id();
    let scrollbar = s
        .tree()
        .find(accesskit::Role::ScrollBar, "Scroll columns")
        .0;
    s.rerender(|c| c.host = Some(Direction::Rtl));
    assert_eq!(s.infinity().controller.entity_id(), controller);
    assert_eq!(
        s.tree()
            .find(accesskit::Role::ScrollBar, "Scroll columns")
            .0,
        scrollbar
    );
    s.click("t-scrollbar-columns-thumb");
    s.keys("left");
    s.frame();
    assert_eq!(s.tree().value("Scroll columns"), 1.);
    let viewport = s.bounds("t-viewport");
    s.wheel(viewport.center(), -112., 0., Modifiers::none());
    s.frame();
    assert_eq!(s.tree().value("Scroll columns"), 2.);
    let (x, _) = s.translation();
    assert!(near(x, 224.), "{x}");
}

/// Upstream's `moves $label by track press and thumb drag in RTL`.
fn track_press_and_thumb_drag_in_rtl(axis: Axis) {
    let mut s = Screen::open(Config {
        direction: Some(Direction::Rtl),
        row_count: 18,
        column_count: 12,
        ..Config::default()
    });
    let (label, track, thumb) = match axis {
        Axis::Row => ("Scroll rows", "t-scrollbar-rows", "t-scrollbar-rows-thumb"),
        Axis::Column => (
            "Scroll columns",
            "t-scrollbar-columns",
            "t-scrollbar-columns-thumb",
        ),
    };
    let rect = s.bounds(track);
    // Upstream presses halfway along each track (position 4 of 8). Its rows' press lands
    // on the track element whatever is over it; here the rows' 178 px thumb covers the
    // track's middle, so the press goes three quarters down instead (position 6), whose
    // new window puts the body at the same shift. The columns' press is upstream's: 224
    // px from the inline start, the right edge right to left.
    let (press, value) = match axis {
        Axis::Row => (point(rect.center().x, rect.top() + px(240.)), 6.),
        Axis::Column => (point(rect.right() - px(224.), rect.center().y), 4.),
    };
    s.down(press);
    s.up(press);
    s.frame();
    assert_eq!(s.tree().value(label), value);
    let translation = s.translation();
    match axis {
        Axis::Row => assert!(near(translation.1, -128.), "{translation:?}"),
        Axis::Column => assert!(near(translation.0, 448.), "{translation:?}"),
    }

    let start = s.bounds(thumb).center();
    let end = match axis {
        Axis::Row => point(start.x, start.y - px(320.)),
        Axis::Column => point(start.x + px(448.), start.y),
    };
    s.down(start);
    s.drag_to(end);
    s.up(end);
    s.frame();
    assert_eq!(s.tree().value(label), 0.);
    assert_eq!(s.translation(), (0., 0.));
    let tree = s.tree();
    let (id, _) = tree.find(accesskit::Role::ScrollBar, label);
    assert_eq!(tree.update.focus, id, "the thumb keeps the focus");
}

#[test]
fn moves_scroll_rows_by_track_press_and_thumb_drag_in_rtl() {
    track_press_and_thumb_drag_in_rtl(Axis::Row);
}

#[test]
fn moves_scroll_columns_by_track_press_and_thumb_drag_in_rtl() {
    track_press_and_thumb_drag_in_rtl(Axis::Column);
}

#[test]
fn announces_the_full_range_of_a_partially_overflowing_row() {
    let mut s = Screen::open(Config {
        row_count: 10,
        viewport_height: 310,
        ..Config::default()
    });
    let tree = s.tree();
    let (_, bar) = tree.find(accesskit::Role::ScrollBar, "Scroll rows");
    assert_eq!(bar.min_numeric_value(), Some(0.));
    let max = bar.max_numeric_value().expect("a maximum");
    assert!(max > 0.);
    assert_eq!(bar.numeric_value(), Some(0.));
    s.click("t-scrollbar-rows-thumb");
    s.keys("end");
    s.frame();
    assert_eq!(s.tree().value("Scroll rows"), max);
}

#[test]
fn moves_the_inline_scrollbar_logically_in_rtl_and_keeps_axes_independent() {
    let mut s = Screen::open(Config {
        direction: Some(Direction::Rtl),
        ..Config::default()
    });
    s.click("t-scrollbar-columns-thumb");
    s.keys("left");
    s.frame();
    assert_eq!(s.tree().value("Scroll columns"), 1.);
    let (x, _) = s.translation();
    assert!(near(x, 112.), "{x}");
    assert_eq!(s.tree().value("Scroll rows"), 0.);
}

// ---- Upstream's RangeErrors --------------------------------------------------------

fn validate_with(f: impl FnOnce(&mut TableInfinityOptions<Record>)) -> Option<TableInfinityError> {
    let mut opts = options(Config::default());
    f(&mut opts);
    validate(&opts).err()
}

#[test]
fn rejects_geometry_that_is_not_positive_whole_pixels() {
    assert_eq!(
        validate_with(|o| o.row_count = 0),
        Some(TableInfinityError::Geometry)
    );
    assert_eq!(
        validate_with(|o| o.row_count = 1_000_000_001),
        Some(TableInfinityError::Geometry)
    );
    assert_eq!(
        validate_with(|o| o.column_width = 0),
        Some(TableInfinityError::Geometry)
    );
    assert_eq!(
        validate_with(|o| o.viewport_height = 65_537),
        Some(TableInfinityError::Geometry)
    );
    assert_eq!(
        validate_with(|o| o.header_height = 0),
        Some(TableInfinityError::HeaderHeight)
    );
    assert_eq!(
        validate_with(|o| {
            o.row_height = 1;
            o.column_width = 1;
        }),
        Some(TableInfinityError::CellBudget)
    );
    assert_eq!(validate_with(|_| {}), None);
    assert_eq!(
        TableInfinityError::CellBudget.to_string(),
        "Table Infinity viewport exceeds the mounted cell budget."
    );
}

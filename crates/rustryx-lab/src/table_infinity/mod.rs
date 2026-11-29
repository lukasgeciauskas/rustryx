//! Table Infinity (upstream lab `TableInfinity/useTableInfinityVirtualization.tsx` with
//! `useTableInfinityScroll.ts`): experimental two-axis scrolling for a read-only,
//! fixed-pitch [`Table`] that exceeds layout limits (a billion rows, a million columns).
//!
//! The table still renders its own header and body, but only the window of cells near
//! the viewport: each axis keeps a logical position (an item and the distance into it,
//! [`scroll_window`]) instead of a scroll offset, which layout could not reach. A clipping
//! viewport ([`Table::scroll_wrapper`]) replaces the table's scroll region; the table
//! moves sideways and its body rows move up under the header by the position's distance
//! into the mounted range. The mounted range stays until a visible item would leave it,
//! and then both ranges change in the same frame as the move, so no frame shows a gap.
//!
//! Wheel and trackpad input scroll the cells; two scrollbars ([`scrollbar`]) each reach
//! the full range by track press, thumb drag and keys. Only mounted cells exist for
//! assistive technology, which reads their place in the full table from `aria-rowindex`,
//! `aria-colindex` and the table's counts.

pub mod examples;
mod scroll_window;
mod scrollbar;

#[cfg(test)]
mod tests;

use std::fmt;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AbsoluteLength, AnyElement, App, ElementId, Entity, GridTrack, Role, ScrollDelta, ScrollEvent,
    ScrollSource, SharedString, StyleRefinement, TextDirection, Window, div, px,
};
use rustryx_components::doc::{ComponentDoc, PropMapping, RustApi};
use rustryx_components::table::{
    BodyCellProps, BodyRowProps, HeaderCellProps, HeaderRowProps, RowModel, ScrollWrapperProps,
    Table, TableColumn, TableDividers, TableItem, TablePlugin, TableRecord, TableRenderContext,
    TableRenderProps, TableRowContext, TableTextOverflow, pixel,
};
use rustryx_i18n::{Direction, use_direction};
use rustryx_theme::current;

use scroll_window::{
    INITIAL_POSITION, ScrollGeometry, ScrollPosition, ScrollRange, covers_viewport, end_position,
    jump_to_item, logical_position, move_position, read_scroll_window, scroll_fraction,
};
use scrollbar::InfinityScrollbar;

/// A row getter (upstream `getRow`): the row at a zero-based index.
pub type GetRowFn<T> = Rc<dyn Fn(usize) -> T>;

/// A column getter (upstream `getColumn`): the column at a zero-based index. Its width is
/// replaced with the fixed `column_width`.
pub type GetColumnFn<T> = Rc<dyn Fn(usize) -> TableColumn<T>>;

/// The hook's options (upstream `TableInfinityOptions<T>`). Pixel sizes are whole
/// logical pixels; keep the geometry fixed for a mount.
pub struct TableInfinityOptions<T> {
    /// Upstream `rowCount`: the body rows, 1 to 1,000,000,000.
    pub row_count: usize,
    /// Upstream `columnCount`: the columns, 1 to 1,000,000,000.
    pub column_count: usize,
    /// Upstream `rowHeight`: every body row's height, 1 to 65,536.
    pub row_height: u32,
    /// Upstream `columnWidth`: every column's width, 1 to 65,536.
    pub column_width: u32,
    /// Upstream `viewportWidth`: the body viewport's width, 1 to 65,536.
    pub viewport_width: u32,
    /// Upstream `viewportHeight`: the body viewport's height, the header not included,
    /// 1 to 65,536.
    pub viewport_height: u32,
    /// Upstream `headerHeight`: the header row's height, 1 to 65,536.
    pub header_height: u32,
    /// Upstream `direction`: `None` inherits the direction in effect (and follows its
    /// changes); `Some` overrides it.
    pub direction: Option<Direction>,
    /// Upstream `viewportLabel`: the viewport group's name, in the app's language.
    pub viewport_label: SharedString,
    /// Upstream `rowScrollbarLabel`: the vertical scrollbar's name.
    pub row_scrollbar_label: SharedString,
    /// Upstream `columnScrollbarLabel`: the horizontal scrollbar's name.
    pub column_scrollbar_label: SharedString,
    /// Upstream `getRow`: synchronous, indexed from zero.
    pub get_row: GetRowFn<T>,
    /// Upstream `getColumn`: synchronous, indexed from zero.
    pub get_column: GetColumnFn<T>,
}

/// Why the options cannot form a Table Infinity (upstream's `RangeError`s).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableInfinityError {
    /// A count, a pitch or a viewport extent is out of range.
    Geometry,
    /// The viewport would mount more than 16,384 cells.
    CellBudget,
    /// The header height is out of range.
    HeaderHeight,
}

impl fmt::Display for TableInfinityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            TableInfinityError::Geometry => {
                "Table Infinity requires a positive count and fixed, whole-pixel geometry."
            }
            TableInfinityError::CellBudget => {
                "Table Infinity viewport exceeds the mounted cell budget."
            }
            TableInfinityError::HeaderHeight => {
                "Table Infinity requires a positive whole-pixel header height."
            }
        })
    }
}

impl std::error::Error for TableInfinityError {}

/// One of the two logical scroll axes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Axis {
    /// The block axis: body rows.
    Row,
    /// The inline axis: columns.
    Column,
}

/// A value per axis (upstream `Axes<T>`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Axes<T> {
    pub(crate) row: T,
    pub(crate) column: T,
}

impl<T: Copy> Axes<T> {
    pub(crate) fn get(&self, axis: Axis) -> T {
        match axis {
            Axis::Row => self.row,
            Axis::Column => self.column,
        }
    }

    fn with(mut self, axis: Axis, value: T) -> Self {
        match axis {
            Axis::Row => self.row = value,
            Axis::Column => self.column = value,
        }
        self
    }
}

/// The frame controller's state (upstream `useTableInfinityScroll`): two logical
/// positions, the committed window and the inline sign.
pub(crate) struct Controller {
    pub(crate) axes: Axes<ScrollGeometry>,
    pub(crate) position: Axes<ScrollPosition>,
    /// The ranges the last frame mounted.
    pub(crate) mounted: Axes<ScrollRange>,
    /// -1 right to left: physical inline input runs against the logical axis.
    pub(crate) inline_sign: f64,
}

const ORIGIN: Axes<ScrollPosition> = Axes {
    row: INITIAL_POSITION,
    column: INITIAL_POSITION,
};

impl Controller {
    fn new(axes: Axes<ScrollGeometry>) -> Self {
        Controller {
            axes,
            position: ORIGIN,
            mounted: Axes {
                row: read_scroll_window(&axes.row, ORIGIN.row),
                column: read_scroll_window(&axes.column, ORIGIN.column),
            },
            inline_sign: 1.,
        }
    }

    /// One frame (upstream `schedule`'s frame): each axis keeps its mounted range while
    /// it covers the viewport, else plans a new one, both before anything moves.
    fn frame(&mut self, axes: Axes<ScrollGeometry>, inline_sign: f64) -> Axes<ScrollRange> {
        self.axes = axes;
        self.inline_sign = inline_sign;
        let target = self.position;
        let previous = self.mounted;
        let row = if covers_viewport(&axes.row, target.row, previous.row) {
            previous.row
        } else {
            read_scroll_window(&axes.row, target.row)
        };
        let column = if covers_viewport(&axes.column, target.column, previous.column) {
            previous.column
        } else {
            read_scroll_window(&axes.column, target.column)
        };
        self.mounted = Axes { row, column };
        self.mounted
    }

    /// Upstream `navigate`: false when the position does not change.
    pub(crate) fn navigate(&mut self, next: Axes<ScrollPosition>) -> bool {
        if self.position == next {
            return false;
        }
        self.position = next;
        true
    }

    /// Upstream `navigateAxis`.
    pub(crate) fn navigate_axis(&mut self, axis: Axis, next: ScrollPosition) -> bool {
        self.navigate(self.position.with(axis, next))
    }

    /// Upstream `moveAxis`: a move by `delta` pixels along one axis.
    pub(crate) fn move_axis(&mut self, axis: Axis, delta: f64) -> bool {
        let next = move_position(&self.axes.get(axis), self.position.get(axis), delta);
        self.navigate_axis(axis, next)
    }
}

/// Runs a navigation and draws the next frame when it moved anything.
pub(crate) fn navigate(
    controller: &Entity<Controller>,
    window: &mut Window,
    cx: &mut App,
    f: impl FnOnce(&mut Controller) -> bool,
) -> bool {
    let moved = controller.update(cx, |c, _| f(c));
    if moved {
        window.refresh();
    }
    moved
}

/// A wheel delta along one axis (upstream `advance`): lines scroll whole items.
fn advance(
    geometry: &ScrollGeometry,
    position: ScrollPosition,
    delta: f64,
    lines: bool,
) -> ScrollPosition {
    let scale = if lines { geometry.item_height } else { 1. };
    move_position(geometry, position, delta * scale)
}

fn validate_axis(
    count: usize,
    pitch: u32,
    viewport: u32,
) -> Result<ScrollGeometry, TableInfinityError> {
    let whole = |v: u32| (1..=65_536).contains(&v);
    if !(1..=1_000_000_000).contains(&count) || !whole(pitch) || !whole(viewport) {
        return Err(TableInfinityError::Geometry);
    }
    Ok(ScrollGeometry {
        item_count: count,
        item_height: pitch as f64,
        viewport_height: viewport as f64,
    })
}

/// The two axes, or upstream's `RangeError` for options that cannot form them: whole
/// pixels and counts in range, at most 16,384 mounted cells, a header.
fn validate<T>(
    options: &TableInfinityOptions<T>,
) -> Result<Axes<ScrollGeometry>, TableInfinityError> {
    let row = validate_axis(
        options.row_count,
        options.row_height,
        options.viewport_height,
    )?;
    let column = validate_axis(
        options.column_count,
        options.column_width,
        options.viewport_width,
    )?;
    let rows = options
        .row_count
        .min((row.viewport_height / row.item_height).ceil() as usize + 9);
    let columns = options
        .column_count
        .min((column.viewport_height / column.item_height).ceil() as usize + 9);
    if (rows + 1) * columns > 16_384 {
        return Err(TableInfinityError::CellBudget);
    }
    if !(1..=65_536).contains(&options.header_height) {
        return Err(TableInfinityError::HeaderHeight);
    }
    Ok(Axes { row, column })
}

/// The thumb's extent (upstream `thumbSize`): proportional, at least 24 px.
fn thumb_size(geometry: &ScrollGeometry) -> f64 {
    let ScrollGeometry {
        item_count,
        item_height,
        viewport_height,
    } = *geometry;
    viewport_height
        .min((viewport_height * viewport_height / (item_count as f64 * item_height)).max(24.))
}

/// A scrollbar's paint: where its thumb sits and the value it announces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ThumbPaint {
    pub(crate) size: f64,
    /// The thumb's distance from the track's start (the inline start for columns).
    pub(crate) offset: f64,
    /// Upstream `aria-valuenow`: the logical position in items.
    pub(crate) value: f64,
}

/// What a frame paints (upstream `paint`): the two translations and the thumbs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FramePaint {
    /// The table's physical sideways shift (upstream `table.style.translate`'s x).
    pub(crate) table_x: f64,
    /// The body's upward shift (upstream `tbody.style.translate`'s y, negated).
    pub(crate) body_y: f64,
    pub(crate) thumbs: Axes<ThumbPaint>,
}

fn frame_paint(
    axes: &Axes<ScrollGeometry>,
    position: Axes<ScrollPosition>,
    range: Axes<ScrollRange>,
    sign: f64,
) -> FramePaint {
    let dx = (position.column.index as f64 - range.column.start as f64) * axes.column.item_height
        + position.column.offset;
    let dy = (position.row.index as f64 - range.row.start as f64) * axes.row.item_height
        + position.row.offset;
    let thumb = |geometry: &ScrollGeometry, position: ScrollPosition| {
        let size = thumb_size(geometry);
        ThumbPaint {
            size,
            offset: scroll_fraction(geometry, position) * (geometry.viewport_height - size),
            value: logical_position(geometry, position),
        }
    };
    FramePaint {
        table_x: -sign * dx,
        body_y: dy,
        thumbs: Axes {
            row: thumb(&axes.row, position.row),
            column: thumb(&axes.column, position.column),
        },
    }
}

/// What the hook returns (upstream `{tableProps, scrollToCell}`): spread it on a
/// [`Table`] with [`Self::table_props`]; move with [`Self::scroll_to_cell`].
pub struct TableInfinity<T> {
    controller: Entity<Controller>,
    axes: Axes<ScrollGeometry>,
    data: Rc<[T]>,
    columns: Vec<TableColumn<T>>,
    row_count: usize,
    row_index_start: usize,
    plugin: InfinityPlugin,
}

impl<T> Clone for TableInfinity<T> {
    fn clone(&self) -> Self {
        TableInfinity {
            controller: self.controller.clone(),
            axes: self.axes,
            data: self.data.clone(),
            columns: self.columns.clone(),
            row_count: self.row_count,
            row_index_start: self.row_index_start,
            plugin: self.plugin.clone(),
        }
    }
}

impl<T: TableRecord> TableInfinity<T> {
    /// Upstream `tableProps`, spread on `table`: the mounted rows and columns, the full
    /// row count, the first row's index, the `infinity` plugin, the clipping viewport,
    /// truncation and no dividers. Give the table a stable `id_key` and a name (`label`);
    /// do not combine it with `virtualization` or plugins that change the row or column
    /// structure.
    pub fn table_props(&self, table: Table<T>) -> Table<T> {
        let plugin = self.plugin.clone();
        table
            .data(self.data.clone())
            .columns(self.columns.iter().cloned())
            // Upstream passes `rowCount + 1`, its header row included; this table adds
            // its header row to the count itself.
            .row_count(self.row_count)
            .row_index_start(self.row_index_start)
            .plugin("infinity", self.plugin.clone())
            .scroll_wrapper(move |props, table, _, _| plugin.viewport(props, table))
            .text_overflow(TableTextOverflow::Truncate)
            .dividers(TableDividers::None)
    }
}

impl<T> TableInfinity<T> {
    /// Upstream `scrollToCell`: aligns the zero-based row and column with the viewport's
    /// start, clamped at the table's ends. Indexes past JavaScript's safe integers are
    /// ignored, as upstream ignores them.
    pub fn scroll_to_cell(
        &self,
        row_index: i64,
        column_index: i64,
        window: &mut Window,
        cx: &mut App,
    ) {
        const SAFE: i64 = (1 << 53) - 1;
        if (-SAFE..=SAFE).contains(&row_index) && (-SAFE..=SAFE).contains(&column_index) {
            let next = Axes {
                row: jump_to_item(&self.axes.row, row_index),
                column: jump_to_item(&self.axes.column, column_index),
            };
            navigate(&self.controller, window, cx, |c| c.navigate(next));
        }
    }
}

/// Upstream `useTableInfinityVirtualization`: windows both axes of a read-only,
/// fixed-pitch table. Its state lives under `id` (upstream's `useId`), which also names
/// the viewport the scrollbars control. Upstream's `RangeError`s are errors here.
pub fn use_table_infinity_virtualization<T: TableRecord>(
    id: impl Into<ElementId>,
    options: TableInfinityOptions<T>,
    window: &mut Window,
    cx: &mut App,
) -> Result<TableInfinity<T>, TableInfinityError> {
    let axes = validate(&options)?;
    let TableInfinityOptions {
        row_count,
        column_count,
        row_height,
        column_width,
        viewport_width,
        viewport_height,
        header_height,
        direction,
        viewport_label,
        row_scrollbar_label,
        column_scrollbar_label,
        get_row,
        get_column,
    } = options;
    let id = id.into();
    let name = SharedString::from(format!("{id}"));
    // A direction change moves the inline start without remounting: the sign follows
    // the direction in effect every frame.
    let resolved = direction.unwrap_or_else(|| use_direction(cx));
    let sign = if resolved.is_rtl() { -1. } else { 1. };
    let controller = window.use_keyed_state(
        ElementId::Name(format!("{name}-table-infinity").into()),
        cx,
        move |_, _| Controller::new(axes),
    );
    let (position, range) = controller.update(cx, |c, _| {
        let range = c.frame(axes, sign);
        (c.position, range)
    });
    let paint = frame_paint(&axes, position, range, sign);

    let data: Rc<[T]> = (range.row.start..range.row.end)
        .map(|i| get_row(i))
        .collect();
    let mounted: Vec<TableColumn<T>> = (range.column.start..range.column.end)
        .map(|i| get_column(i).width(pixel(column_width as f32)))
        .collect();
    let plugin = InfinityPlugin(Rc::new(PluginState {
        name,
        controller: controller.clone(),
        axes,
        paint,
        sign,
        direction,
        column_start: range.column.start,
        mounted_columns: mounted.len(),
        column_count,
        column_width: column_width as f32,
        row_height: row_height as f32,
        header_height: header_height as f32,
        viewport_width: viewport_width as f32,
        viewport_height: viewport_height as f32,
        viewport_label,
        row_scrollbar_label,
        column_scrollbar_label,
    }));
    Ok(TableInfinity {
        controller,
        axes,
        data,
        columns: mounted,
        row_count,
        row_index_start: range.row.start + 2,
        plugin,
    })
}

/// What one frame's plugin draws from.
struct PluginState {
    name: SharedString,
    controller: Entity<Controller>,
    axes: Axes<ScrollGeometry>,
    paint: FramePaint,
    sign: f64,
    direction: Option<Direction>,
    column_start: usize,
    mounted_columns: usize,
    column_count: usize,
    column_width: f32,
    row_height: f32,
    header_height: f32,
    viewport_width: f32,
    viewport_height: f32,
    viewport_label: SharedString,
    row_scrollbar_label: SharedString,
    column_scrollbar_label: SharedString,
}

/// The `infinity` plugin (upstream's `TablePlugin`): ARIA's place of every mounted cell
/// in the full table, the fixed pitches, the translations and the frame with the
/// scrollbars.
#[derive(Clone)]
struct InfinityPlugin(Rc<PluginState>);

fn refine(style: &mut StyleRefinement, f: impl FnOnce(StyleRefinement) -> StyleRefinement) {
    *style = f(std::mem::take(style));
}

fn text_direction(sign: f64) -> TextDirection {
    if sign < 0. {
        TextDirection::Rtl
    } else {
        TextDirection::Ltr
    }
}

impl InfinityPlugin {
    /// Upstream `Viewport`, the table's `scrollWrapper`: a clipping box with the
    /// plugins' wrapper props, the table and its chrome. Right to left its table
    /// overflows on the left, from the inline start.
    fn viewport(&self, props: ScrollWrapperProps, table: AnyElement) -> AnyElement {
        let s = &self.0;
        let mut el = div()
            .id(ElementId::Name(format!("{}-viewport", s.name).into()))
            .debug_selector({
                let selector = format!("{}-viewport", s.name);
                move || selector.clone()
            })
            .overflow_hidden()
            .text_direction(text_direction(s.sign));
        el.style().refine(&props.style);
        for hook in props.hooks {
            el = hook(el);
        }
        el.children(props.before_table)
            .child(table)
            .children(props.after_table)
            .into_any_element()
    }

    fn cell_props(
        &self,
        style: &mut StyleRefinement,
        hooks: &mut Vec<rustryx_components::table::ElementHook>,
        index: usize,
    ) {
        let column = self.0.column_start + index + 1;
        hooks.push(Box::new(move |el| el.aria_column_index(column)));
        // Upstream's truncating cells keep every cell's content on one line (`white-space:
        // nowrap` on the cell, which custom content inherits); this Table truncates only
        // its default text, so the fixed pitch asks for it here.
        refine(style, |s| s.py_0().whitespace_nowrap().text_ellipsis());
    }
}

impl<T: TableRecord> TablePlugin<T> for InfinityPlugin {
    fn row_model(&self) -> Option<RowModel> {
        Some(RowModel::Flat)
    }

    fn direction(&self) -> Option<Direction> {
        self.0.direction
    }

    fn transform_table(
        &self,
        mut props: TableRenderProps,
        _: &mut Window,
        _: &mut App,
    ) -> TableRenderProps {
        let s = &self.0;
        let count = s.column_count;
        props
            .hooks
            .push(Box::new(move |el| el.aria_column_count(count)));
        let width = px(s.mounted_columns as f32 * s.column_width);
        let shift = px(s.paint.table_x as f32);
        refine(&mut props.style, |style| {
            style.w(width).min_w(width).left(shift)
        });
        // The body clips at its top, so rows moving up pass under the header.
        props
            .body_hooks
            .push(Box::new(|body| body.overflow_hidden()));
        props
    }

    fn transform_header_row(
        &self,
        mut props: HeaderRowProps,
        window: &mut Window,
        cx: &mut App,
    ) -> HeaderRowProps {
        let theme = current(window, cx);
        let surface = theme.tokens().color.background_surface;
        let height = px(self.0.header_height);
        props.hooks.push(Box::new(|el| el.aria_row_index(1)));
        refine(&mut props.style, |s| s.h(height).bg(surface));
        props
    }

    fn transform_header_cell(
        &self,
        mut props: HeaderCellProps,
        _: &TableColumn<T>,
        _: &[TableColumn<T>],
        _: &mut Window,
        _: &mut App,
    ) -> HeaderCellProps {
        let index = props.column_index;
        self.cell_props(&mut props.style, &mut props.hooks, index);
        props
    }

    fn transform_body_cell(
        &self,
        mut props: BodyCellProps,
        _: &TableColumn<T>,
        _: &TableItem<T>,
        _: &[TableColumn<T>],
        _: &TableRowContext,
        _: &mut Window,
        _: &mut App,
    ) -> BodyCellProps {
        let index = props.column_index;
        self.cell_props(&mut props.style, &mut props.hooks, index);
        props
    }

    fn transform_body_row(
        &self,
        mut props: BodyRowProps,
        _: &TableItem<T>,
        _: &TableRowContext,
        _: &mut Window,
        _: &mut App,
    ) -> BodyRowProps {
        let height = px(self.0.row_height);
        let shift = px(-self.0.paint.body_y as f32);
        refine(&mut props.style, |s| s.h(height).flex_none().top(shift));
        props
    }

    fn transform_scroll_wrapper(
        &self,
        mut props: ScrollWrapperProps,
        _: &TableRenderContext,
        _: &mut Window,
        _: &mut App,
    ) -> ScrollWrapperProps {
        let s = &self.0;
        let (name, label) = (s.name.clone(), s.viewport_label.clone());
        props.hooks.push(Box::new(move |el| {
            el.aria_id(format!("{name}-viewport"))
                .role(Role::Group)
                .aria_label(label)
        }));
        let height = px(s.viewport_height + s.header_height);
        refine(&mut props.style, |style| style.h(height));
        props
    }

    fn transform_table_context(
        &self,
        child: AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let s = &self.0;
        let theme = current(window, cx);
        let bar = theme.tokens().spacing.s3.to_pixels(window.rem_size());
        let rtl = s.sign < 0.;
        // Rustryx mirrors grids itself: right to left the scrollbar column comes first.
        let (main, side) = if rtl { (2, 1) } else { (1, 2) };
        let fill = GridTrack::MinMax(
            Box::new(GridTrack::Length(AbsoluteLength::Pixels(px(0.)))),
            Box::new(GridTrack::Fr(1.)),
        );
        let gutter = GridTrack::Length(AbsoluteLength::Pixels(bar));
        let tracks = if rtl {
            vec![gutter, fill.clone()]
        } else {
            vec![fill.clone(), gutter]
        };
        let controller = s.controller.clone();
        let mut frame = div()
            .id(ElementId::Name(format!("{}-frame", s.name).into()))
            .debug_selector({
                let selector = format!("{}-frame", s.name);
                move || selector.clone()
            })
            .grid()
            .grid_template_columns(tracks)
            .grid_template_rows([fill, GridTrack::Auto])
            .w(px(s.viewport_width) + bar)
            .text_direction(text_direction(s.sign))
            // Upstream `justify-self: start`: right to left, the inline start is the right.
            .when(rtl, |d| d.ml_auto())
            .on_scroll(move |event: &ScrollEvent, window, cx| {
                // Ctrl+wheel zooms; a touch pan is not a wheel.
                if event.modifiers.control || event.source == ScrollSource::Touch {
                    return;
                }
                // GPUI's deltas are positive towards the start; the DOM's towards the end.
                let (mut dx, mut dy, lines) = match event.delta {
                    ScrollDelta::Pixels(p) => (
                        -f64::from(f32::from(p.x)),
                        -f64::from(f32::from(p.y)),
                        false,
                    ),
                    ScrollDelta::Lines(l) => (-(l.x as f64), -(l.y as f64), true),
                };
                if event.modifiers.shift && dx == 0. {
                    dx = dy;
                    dy = 0.;
                }
                let handled = navigate(&controller, window, cx, |c| {
                    let current = c.position;
                    let next = Axes {
                        row: advance(&c.axes.row, current.row, dy, lines),
                        column: advance(&c.axes.column, current.column, dx * c.inline_sign, lines),
                    };
                    c.navigate(next)
                });
                if handled {
                    cx.stop_propagation();
                }
            })
            .child(
                div()
                    .col_start(main)
                    .col_end(main + 1)
                    .row_start(1)
                    .row_end(2)
                    .min_w_0()
                    .child(child),
            );
        for axis in [Axis::Row, Axis::Column] {
            let geometry = s.axes.get(axis);
            let (col, row) = match axis {
                Axis::Row => (side, 1),
                Axis::Column => (main, 2),
            };
            let end = end_position(&geometry);
            if end.index == 0 && end.offset == 0. {
                frame = frame.child(
                    div()
                        .col_start(col)
                        .col_end(col + 1)
                        .row_start(row)
                        .row_end(row + 1),
                );
                continue;
            }
            let (label, suffix) = match axis {
                Axis::Row => (s.row_scrollbar_label.clone(), "rows"),
                Axis::Column => (s.column_scrollbar_label.clone(), "columns"),
            };
            frame = frame.child(InfinityScrollbar {
                id: ElementId::Name(format!("{}-scrollbar-{suffix}", s.name).into()),
                axis,
                geometry,
                controls: format!("{}-viewport", s.name).into(),
                label,
                thumb: s.paint.thumbs.get(axis),
                inline_sign: s.sign,
                controller: s.controller.clone(),
                place: (col, row),
            });
        }
        frame.into_any_element()
    }
}

const fn p(prop: &'static str, rust: RustApi) -> PropMapping {
    PropMapping { prop, rust }
}

/// The docs entry of lab `useTableInfinityVirtualization`: its upstream params and returns
/// mapped to the Rust API, and its example.
pub const USE_TABLE_INFINITY_VIRTUALIZATION_DOC: ComponentDoc = ComponentDoc {
    name: "useTableInfinityVirtualization",
    rust_type: "rustryx::lab::table_infinity::use_table_infinity_virtualization",
    props: &[
        p(
            "options",
            RustApi::Argument("options (TableInfinityOptions)"),
        ),
        p("tableProps", RustApi::Method("table_props")),
        p("scrollToCell", RustApi::Method("scroll_to_cell")),
    ],
    example: include_str!("examples.rs"),
};

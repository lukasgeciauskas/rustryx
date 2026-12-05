//! Table (upstream `Table.tsx` with `BaseTable.tsx`): a data-driven table,
//! or the caller's composition of TableHeader, TableBody and TableFooter.
//!
//! Layout: a data-driven table uses upstream's fixed layout, columns from
//! their definitions, never from content (FR13), as one grid template that
//! every row repeats, so each row keeps its own box. Children mode uses
//! upstream's automatic layout, each column as wide as its content needs
//! (FR24), as one shared grid whose rows lay out their cells as its own
//! (`display: contents`); there each cell paints its row's fill.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, Entity, FocusHandle, GridTrack, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Pixels, RenderOnce, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, StyleRefinement, Styled, Window, canvas, div, point, prelude::*,
    px,
};
use rustryx_i18n::{LogicalStyled, current as i18n, use_direction};
use rustryx_primitives::{ListPitch, WindowedList, provide, use_context};
use rustryx_theme::current;
use smallvec::SmallVec;

use super::cells::{
    CellPlace, RowState, TableDensity, TableDividers, TableStyle, TableTextOverflow,
    TableVerticalAlign, cell, kept_cell_box, row_background, row_theme_props,
};
use super::menu;
use super::model::{
    ColumnHeader, IdKey, RowKey, TableColumn, TableItem, TableRecord, column_tracks,
    generate_columns, resolve_identity, resolve_table_min_width,
};
use super::plugin::{
    BodyCellProps, BodyRowProps, HeaderCellProps, HeaderRowProps, PlanRow, RowKind,
    ScrollWrapperFn, ScrollWrapperProps, SyntheticRow, TableMode, TablePlugin, TableRenderContext,
    TableRenderProps, TableRowContext, admitted_row_model, order_plugins,
};
use crate::containers::EmptyState;
use crate::layout::{ContainerChild, ContainerCorners, ContainerPadding};
use crate::text::Text;

enum EmptyChoice {
    Default,
    Custom(AnyElement),
    Off,
}

/// A table (upstream `Table`): rows from `data` through `columns`, or the
/// caller's composition (children mode, [`Table::composed`]).
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct Table<T: TableRecord> {
    id: ElementId,
    data: Option<Rc<[T]>>,
    columns: Option<Vec<TableColumn<T>>>,
    id_key: Option<IdKey<T>>,
    density: TableDensity,
    dividers: TableDividers,
    striped: bool,
    hover: bool,
    vertical_align: TableVerticalAlign,
    text_overflow: TableTextOverflow,
    /// `text_overflow` was given (windowed rows default to truncation).
    text_overflow_set: bool,
    virtualization: Option<super::virtualization::TableVirtualization>,
    /// The header stays at the top of the table's own viewport, on this fill.
    pinned_header: Option<Option<gpui::Hsla>>,
    kept_rows: Option<KeptRows<T>>,
    plugins: Vec<(SharedString, Rc<dyn TablePlugin<T>>)>,
    row_index_start: Option<usize>,
    row_count: Option<usize>,
    empty: EmptyChoice,
    label: Option<SharedString>,
    column_widths: Vec<Option<Pixels>>,
    scroll_tab_stop: bool,
    scroll_handle: Option<ScrollHandle>,
    scroll_wrapper: Option<ScrollWrapperFn>,
    children: SmallVec<[AnyElement; 3]>,
    style: StyleRefinement,
}

/// Rows kept between frames ([`Table::keep_rows`]; not upstream).
///
/// A table draws every row it shows each time its view is drawn. With kept rows each row is
/// a view of its own that GPUI keeps, and it is drawn again only when
///
/// - its record changed, by the comparison given here (`Rc::ptr_eq` for rows kept as
///   `Rc`s through `live::share_rows`, or `==`);
/// - its place changed (sorting, rows before it added or removed), or the number of rows;
/// - the table's columns, style, pitch or a plugin's row state changed
///   (`TablePlugin::rows_revision`: the active row, for one);
/// - [`Self::revision`] changed: whatever else its cells draw from;
/// - it is hovered or focused, or the window is refreshed (a theme change).
///
/// The price is a contract. A kept row's cells are the ones drawn the last time it
/// changed: a `render_cell` closure must draw from the record and from entities it reads,
/// not from values it captured that can change without the record changing (give those
/// to [`Self::revision`]). And a kept row needs a windowed table
/// (`use_table_rows_virtualization`) whose plugins all report a rows revision; with any
/// other the table draws every row as before.
pub struct KeptRows<T> {
    same: SameRecord<T>,
    revision: u64,
}

/// Whether a row's record is what it was.
type SameRecord<T> = Rc<dyn Fn(&T, &T) -> bool>;

impl<T> Clone for KeptRows<T> {
    fn clone(&self) -> Self {
        Self {
            same: self.same.clone(),
            revision: self.revision,
        }
    }
}

impl<T> KeptRows<T> {
    /// Rows are kept while `same(old, new)` holds for their record.
    pub fn new(same: impl Fn(&T, &T) -> bool + 'static) -> Self {
        Self {
            same: Rc::new(same),
            revision: 0,
        }
    }

    /// A number that changes when anything the cells draw from, besides their record,
    /// changes: a display currency, a column an app shows or hides in its own cells.
    #[must_use]
    pub fn revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }
}

impl<T: PartialEq> KeptRows<T> {
    /// Rows are kept while their record is equal to what it was.
    pub fn by_eq() -> Self {
        Self::new(|old, new| old == new)
    }
}

/// A body row as a view GPUI keeps: the builder of the frame it was last given, and
/// what it was built for.
struct KeptRow<T: TableRecord> {
    builder: Option<Rc<RowBuilder<T>>>,
    index: usize,
    aria: usize,
    revision: u64,
}

impl<T: TableRecord> gpui::Render for KeptRow<T> {
    fn render(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        match self.builder.clone() {
            Some(builder) => {
                builder
                    .build(self.index, self.index, Some(self.aria), window, cx)
                    .0
            }
            None => div().into_any_element(),
        }
    }
}

/// The row at `index` as a kept view: drawn again when its record, its place or the
/// table's `revision` changed since the frame it was last drawn in.
#[allow(clippy::too_many_arguments)]
fn kept_row<T: TableRecord>(
    builder: &Rc<RowBuilder<T>>,
    kept: &KeptRows<T>,
    revision: u64,
    index: usize,
    aria: usize,
    pitch: f32,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let key = builder.identity[index]
        .key
        .as_ref()
        .map_or_else(|| format!("i{index}"), key_text);
    let view = window.use_keyed_state(
        ElementId::Name(format!("{}-kept-{key}", builder.name).into()),
        cx,
        |_, _| KeptRow::<T> {
            builder: None,
            index,
            aria,
            revision,
        },
    );
    let stale = {
        let row = view.read(cx);
        match &row.builder {
            None => true,
            Some(old) => {
                row.index != index
                    || row.aria != aria
                    || row.revision != revision
                    || old.data.len() != builder.data.len()
                    || !(kept.same)(&old.data[row.index], &builder.data[index])
            }
        }
    };
    // The newest builder either way: a row drawn again for its own reasons (a hover) uses
    // this frame's cells.
    view.update(cx, |row, _| {
        row.builder = Some(builder.clone());
        row.index = index;
        row.aria = aria;
        row.revision = revision;
    });
    let mut style = StyleRefinement::default();
    style.size.width = Some(gpui::relative(1.).into());
    style.size.height = Some(px(pitch).into());
    gpui::AnyView::from(view)
        .cached(style)
        .stale(stale)
        .into_any_element()
}

impl Table<super::model::Record> {
    /// A table the caller composes from TableHeader, TableBody and
    /// TableFooter (upstream children mode).
    pub fn composed(id: impl Into<ElementId>) -> Self {
        Table::new(id)
    }
}

impl<T: TableRecord> Table<T> {
    /// An empty table with this element id.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Table {
            id: id.into(),
            data: None,
            columns: None,
            id_key: None,
            density: TableDensity::Balanced,
            dividers: TableDividers::Rows,
            striped: false,
            hover: false,
            vertical_align: TableVerticalAlign::Middle,
            text_overflow: TableTextOverflow::Wrap,
            text_overflow_set: false,
            virtualization: None,
            pinned_header: None,
            kept_rows: None,
            plugins: Vec::new(),
            row_index_start: None,
            row_count: None,
            empty: EmptyChoice::Default,
            label: None,
            column_widths: Vec::new(),
            scroll_tab_stop: true,
            scroll_handle: None,
            scroll_wrapper: None,
            children: SmallVec::new(),
            style: StyleRefinement::default(),
        }
    }

    /// Keeps each row between frames and draws it again only when its record changes
    /// ([`KeptRows`]), in a table that windows its rows. Not upstream: for a live table
    /// where an answer changes a few rows of many.
    pub fn keep_rows(mut self, kept: KeptRows<T>) -> Self {
        self.kept_rows = Some(kept);
        self
    }

    /// Keeps the header row at the top while the rows scroll under it, in a table that
    /// windows its rows and so scrolls in its own viewport ([`Self::virtualization`] with
    /// `use_table_rows_virtualization`). Not upstream, whose header scrolls away with the
    /// rows; a table of thousands of rows wants its column names kept. The header is
    /// painted on the card's background, to cover the rows passing under it: give
    /// [`Self::pin_header_on`] the surface's color when the table sits on another.
    pub fn pin_header(mut self, pin: bool) -> Self {
        self.pinned_header = pin.then_some(None);
        self
    }

    /// [`Self::pin_header`] with the color of the surface the table sits on, which the
    /// pinned header is filled with.
    pub fn pin_header_on(mut self, surface: gpui::Hsla) -> Self {
        self.pinned_header = Some(Some(surface));
        self
    }

    /// Upstream `data`: one row per item.
    pub fn data(mut self, data: impl Into<Rc<[T]>>) -> Self {
        self.data = Some(data.into());
        self
    }

    /// Upstream `columns`; generated from the first item's keys without.
    pub fn columns(mut self, columns: impl IntoIterator<Item = TableColumn<T>>) -> Self {
        self.columns = Some(columns.into_iter().collect());
        self
    }

    /// Upstream `idKey` as a field: its string or finite number, as a string.
    pub fn id_key(mut self, field: impl Into<SharedString>) -> Self {
        self.id_key = Some(IdKey::Field(field.into()));
        self
    }

    /// Upstream `idKey` as a function: a string or finite number, kept as
    /// it is.
    pub fn id_key_fn(mut self, f: impl Fn(&T) -> super::model::TableValue + 'static) -> Self {
        self.id_key = Some(IdKey::Fn(Rc::new(f)));
        self
    }

    /// Upstream `idKey` as a ready key (a field or a function), or none:
    /// what a state hook hands back.
    pub fn id_key_with(mut self, key: Option<IdKey<T>>) -> Self {
        self.id_key = key;
        self
    }

    /// Upstream `density`.
    pub fn density(mut self, density: TableDensity) -> Self {
        self.density = density;
        self
    }

    /// Upstream `dividers`.
    pub fn dividers(mut self, dividers: TableDividers) -> Self {
        self.dividers = dividers;
        self
    }

    /// Upstream `isStriped`: a wash on the even-numbered body rows.
    pub fn striped(mut self, striped: bool) -> Self {
        self.striped = striped;
        self
    }

    /// Upstream `hasHover`: rows highlight under a pointer.
    pub fn hover(mut self, hover: bool) -> Self {
        self.hover = hover;
        self
    }

    /// Upstream `verticalAlign`.
    pub fn vertical_align(mut self, align: TableVerticalAlign) -> Self {
        self.vertical_align = align;
        self
    }

    /// Upstream `textOverflow`.
    pub fn text_overflow(mut self, overflow: TableTextOverflow) -> Self {
        self.text_overflow = overflow;
        self.text_overflow_set = true;
        self
    }

    /// Upstream `virtualization`: rows, columns or both
    /// (`use_table_rows_virtualization`, `use_table_columns_virtualization`,
    /// combined with `with`). Rows window only for flat data with a valid
    /// `id_key`, default or fixed-height cells and no wrapping (text then
    /// truncates by default); otherwise the table renders every row.
    pub fn virtualization(
        mut self,
        virtualization: super::virtualization::TableVirtualization,
    ) -> Self {
        self.virtualization = Some(virtualization);
        self
    }

    /// Upstream `plugins`: a named plugin. Known names run in their
    /// canonical order, others after them as added (FR9).
    pub fn plugin(
        mut self,
        name: impl Into<SharedString>,
        plugin: impl TablePlugin<T> + 'static,
    ) -> Self {
        self.plugins.push((name.into(), Rc::new(plugin)));
        self
    }

    /// A named plugin already shared.
    pub fn plugin_rc(
        mut self,
        name: impl Into<SharedString>,
        plugin: Rc<dyn TablePlugin<T>>,
    ) -> Self {
        self.plugins.push((name.into(), plugin));
        self
    }

    /// Upstream `rowIndexStart`: the ARIA row index of the first body row,
    /// which opts the table into row indexes.
    pub fn row_index_start(mut self, start: usize) -> Self {
        self.row_index_start = Some(start);
        self
    }

    /// Upstream `rowCount`: every body row across pages.
    pub fn row_count(mut self, count: usize) -> Self {
        self.row_count = Some(count);
        self
    }

    /// Upstream `emptyState`: what shows when `data` is empty.
    pub fn empty_state(mut self, empty: impl IntoElement) -> Self {
        self.empty = EmptyChoice::Custom(empty.into_any_element());
        self
    }

    /// Upstream `emptyState={false}`: no empty state.
    pub fn no_empty_state(mut self) -> Self {
        self.empty = EmptyChoice::Off;
        self
    }

    /// The table's name (upstream `aria-label`); its scroll region takes it.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// A composed table's column widths, in order: a set column's track is
    /// exactly that wide (its cells' padding included), an unset one keeps
    /// the table's own track. Columns past the list keep the table's track.
    pub fn column_widths(mut self, widths: impl IntoIterator<Item = Option<Pixels>>) -> Self {
        self.column_widths = widths.into_iter().collect();
        self
    }

    /// Whether the scroll region takes a tab stop while it scrolls (on by
    /// default). A table inside an editable surface turns it off: the caret
    /// scrolls it there, and a stop would break the surface's Tab.
    pub fn scroll_tab_stop(mut self, tab_stop: bool) -> Self {
        self.scroll_tab_stop = tab_stop;
        self
    }

    /// The scroll region's handle, so its owner can read and set the sideways
    /// scroll (an editor revealing its caret); the table keeps its own
    /// without.
    pub fn scroll_handle(mut self, handle: ScrollHandle) -> Self {
        self.scroll_handle = Some(handle);
        self
    }

    /// Upstream `scrollWrapper`: the container around the table element, in place of
    /// the table's own scroll region (its scroll, tab stop, keys and edge fades). It
    /// gets the plugins' wrapper props (`transform_scroll_wrapper`) and the table, and
    /// the plugins' context transforms wrap what it returns.
    pub fn scroll_wrapper(
        mut self,
        wrapper: impl Fn(ScrollWrapperProps, AnyElement, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.scroll_wrapper = Some(Rc::new(wrapper));
        self
    }
}

impl<T: TableRecord> Styled for Table<T> {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl<T: TableRecord> ParentElement for Table<T> {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

fn id_text(id: &ElementId) -> String {
    match id {
        ElementId::Name(n) => n.to_string(),
        other => format!("{other:?}"),
    }
}

fn key_text(key: &RowKey) -> String {
    match key {
        RowKey::Number(n) => format!("n{n}"),
        RowKey::Text(t) => format!("s{t}"),
    }
}

/// The scroll region's state: its scroll and its focus.
struct Region {
    scroll: ScrollHandle,
    focus: FocusHandle,
    /// Right to left, whether the region was brought to its inline start (the right
    /// edge) once it could scroll, as a right-to-left scroller starts there.
    rtl_started: bool,
}

impl<T: TableRecord> RenderOnce for Table<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // A plugin that fixes the direction (upstream: a `dir` attribute on its frame)
        // lays the table out in it, and everything the table renders reads it.
        let fixed = order_plugins(&self.plugins)
            .iter()
            .find_map(|p| p.direction())
            .filter(|dir| *dir != use_direction(cx));
        match fixed {
            Some(dir) => {
                let i18n = i18n(cx).dir(dir);
                let table =
                    rustryx_primitives::with_context(&i18n, cx, |cx| self.render_table(window, cx));
                provide(i18n, table).into_any_element()
            }
            None => self.render_table(window, cx).into_any_element(),
        }
    }
}

impl<T: TableRecord> Table<T> {
    fn render_table(mut self, window: &mut Window, cx: &mut App) -> gpui::Div {
        let theme = current(window, cx);
        let t = theme.tokens();
        let rem = window.rem_size();
        let dir = use_direction(cx);
        let i18n = i18n(cx);
        let host = use_context::<ContainerPadding>(cx);
        let corners = use_context::<ContainerCorners>(cx).unwrap_or_default();
        let place = use_context::<ContainerChild>(cx);
        let style = TableStyle {
            density: self.density,
            dividers: self.dividers,
            striped: self.striped,
            hover: self.hover,
            vertical_align: self.vertical_align,
            text_overflow: self.text_overflow,
            host,
            dir,
        };
        let name = id_text(&self.id);
        let region = window.use_keyed_state(
            ElementId::Name(format!("{name}-table-region").into()),
            cx,
            |_, cx| Region {
                scroll: ScrollHandle::new(),
                focus: cx.focus_handle().tab_stop(false),
                rtl_started: false,
            },
        );
        let (scroll, focus) = {
            let r = region.read(cx);
            (
                self.scroll_handle
                    .clone()
                    .unwrap_or_else(|| r.scroll.clone()),
                r.focus.clone(),
            )
        };
        // A right-to-left region starts at its right edge, where its first columns are
        // (browsers start a right-to-left scroller at its inline start).
        if dir.is_rtl() && !region.read(cx).rtl_started {
            let max = scroll.max_offset().x;
            if max > px(0.) {
                let y = scroll.offset().y;
                scroll.set_offset(gpui::point(-max, y));
                region.update(cx, |r, _| r.rtl_started = true);
            }
        }
        let plugins: Vec<Rc<dyn TablePlugin<T>>> = order_plugins(&self.plugins);
        let label = self.label.clone();
        let data_mode = self.data.is_some() || self.columns.is_some() || self.children.is_empty();

        // ---- The table ---------------------------------------------------
        let (table, render_context) = if data_mode {
            let data = self.data.clone().unwrap_or_else(|| Rc::from(Vec::new()));
            let (table, context) = render_data(
                &mut self, &data, &plugins, &style, &scroll, &focus, window, cx,
            );
            // What a cell's lazily rendered controls read (a tree's expander).
            (
                provide(
                    super::cells::CellDensity(style.density, style.dividers),
                    table,
                )
                .into_any_element(),
                context,
            )
        } else {
            let context = TableRenderContext {
                block_viewport: false,
                table: name.clone().into(),
                mode: TableMode::Children,
                row_model: admitted_row_model(&plugins),
                logical_row_count: 0,
                header_row_count: 0,
                viewport: scroll.clone(),
                viewport_focus: Some(focus.clone()),
                whole_row_owners: 0,
            };
            let tracks = match self.text_overflow {
                TableTextOverflow::Wrap => vec![GridTrack::Auto],
                TableTextOverflow::Truncate => vec![GridTrack::MinMax(
                    Box::new(GridTrack::Length(gpui::AbsoluteLength::Pixels(px(0.)))),
                    Box::new(GridTrack::Fr(1.)),
                )],
            };
            let mut table = div()
                .id(ElementId::Name(format!("{name}-table").into()))
                .grid()
                .grid_auto_columns(tracks.clone())
                .w_full()
                .role(Role::Table);
            if self.column_widths.iter().any(Option::is_some) {
                let own = tracks.first().cloned().unwrap_or(GridTrack::Auto);
                table = table.grid_template_columns(self.column_widths.iter().map(|w| match w {
                    Some(w) => GridTrack::Length(gpui::AbsoluteLength::Pixels(*w)),
                    None => own.clone(),
                }));
                // The set columns' total is the grid's least width, so a
                // table wider than its region scrolls there.
                let least = self
                    .column_widths
                    .iter()
                    .flatten()
                    .fold(px(0.), |a, w| a + *w);
                table = table.min_w(least);
            }
            if let Some(label) = &label {
                table = table.aria_label(label.clone());
            }
            theme.refine(table.style(), "table", &[], None);
            let children = std::mem::take(&mut self.children);
            let table = provide(
                super::parts::TableParts {
                    style,
                    table: name.clone().into(),
                },
                table.children(children),
            )
            .into_any_element();
            (table, context)
        };

        // ---- The scroll region (FR1) ----------------------------------------
        let mut wrapper = ScrollWrapperProps {
            style: StyleRefinement::default(),
            before_table: Vec::new(),
            after_table: Vec::new(),
            hooks: Vec::new(),
            fade_off_start: false,
            fade_off_end: false,
        };
        for p in &plugins {
            wrapper = p.transform_scroll_wrapper(wrapper, &render_context, window, cx);
        }
        // Upstream `scrollWrapper`: the caller's container replaces the region.
        if let Some(scroll_wrapper) = self.scroll_wrapper.clone() {
            let mut out = scroll_wrapper(wrapper, table, window, cx);
            for p in plugins.iter().rev() {
                out = p.transform_table_context(out, window, cx);
            }
            let mut root = div().w_full().min_w_0();
            root.style().refine(&self.style);
            return root.child(out);
        }
        // A tab stop once it scrolls, with the arrows scrolling it. Windowed
        // rows scroll in the region itself (a block viewport), sized by the
        // table's parent.
        let block = render_context.block_viewport;
        let scrollable = self.scroll_tab_stop
            && (scroll.max_offset().x > px(0.) || (block && scroll.max_offset().y > px(0.)));
        let region_name = label
            .clone()
            .unwrap_or_else(|| i18n.t("@astryx.table.label"));
        let step = px(40.);
        let keys_scroll = scroll.clone();
        let mut region_el = div()
            .id(ElementId::Name(format!("{name}-scroll").into()))
            .track_focus(&focus.clone().tab_stop(scrollable))
            .track_scroll(&scroll)
            .when(!block, |d| d.overflow_x_scroll())
            .when(block, |d| d.overflow_scroll().flex_1().min_h_0())
            // Upstream `overscroll: 'contain'`, with the block axis chaining when the
            // table windows its rows in its own viewport.
            .when(scroll.max_offset().x > px(0.), |d| d.overscroll_x_contain())
            .relative()
            .role(Role::Group)
            .aria_label(region_name)
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let max = keys_scroll.max_offset();
                let offset = keys_scroll.offset();
                let page = keys_scroll.bounds().size.height;
                let (x, y) = match (event.keystroke.key.as_str(), block) {
                    ("left", _) => (offset.x + step, offset.y),
                    ("right", _) => (offset.x - step, offset.y),
                    ("home", false) => (px(0.), offset.y),
                    ("end", false) => (-max.x, offset.y),
                    ("up", true) => (offset.x, offset.y + step),
                    ("down", true) => (offset.x, offset.y - step),
                    ("pageup", true) => (offset.x, offset.y + page),
                    ("pagedown", true) => (offset.x, offset.y - page),
                    ("home", true) => (offset.x, px(0.)),
                    ("end", true) => (offset.x, -max.y),
                    _ => return,
                };
                keys_scroll.set_offset(point(x.min(px(0.)).max(-max.x), y.min(px(0.)).max(-max.y)));
                cx.stop_propagation();
                window.refresh();
            });
        // The ring and the edge fades sit over the visible area (AST-025 FR22).
        let focus_visible = rustryx_primitives::is_focus_visible(&focus, window);
        let axis = if block {
            rustryx_primitives::scroll_area::ScrollAxis::Both
        } else {
            rustryx_primitives::scroll_area::ScrollAxis::Inline
        };
        let scroll_state = rustryx_primitives::scroll_area::measure(axis, &scroll);
        let fades = crate::scrollable_area::fade::scroll_edge_fades(
            &format!("{name}-scroll"),
            scroll_state.inline,
            crate::scrollable_area::fade::FadeScrollbar::Native,
            rustryx_primitives::coarse_primary_pointer(window, cx),
            // Forced colors drop the fade as a ring does (upstream `scrollEdgeFade`).
            focus_visible || rustryx_primitives::forced_colors(cx).is_some(),
            (wrapper.fade_off_start, wrapper.fade_off_end),
            &rustryx_effects::edge_fade_stops(px(0.), t.spacing.s8.to_pixels(rem)),
            dir,
            window.supports_offscreen_layers(),
            t,
        );
        // The viewport itself is masked (fork patch R3), as upstream's `mask-image`.
        region_el = fades.mask(region_el);
        // Right to left its vertical scrollbar runs along the left edge, as browsers
        // place it.
        region_el = region_el.text_direction(crate::gpui_direction(dir));
        let mut overlay = crate::scrollable_area::fade::visible_box(&scroll).children(fades.edges);
        if focus_visible {
            overlay = overlay.child(crate::focus::focus_ring_inset(t, px(0.), rem));
        }
        region_el = region_el.child(overlay);
        // It bleeds to its padding host's edges (containerBleed).
        if let Some(host) = host {
            region_el = region_el
                .margin_start_logical(dir, -host.inline_start)
                .margin_end_logical(dir, -host.inline_end);
            if place.is_some_and(|p| p.first) {
                region_el = region_el
                    .mt(-host.block_start)
                    .rounded_tl(corners.start_start)
                    .rounded_tr(corners.start_end);
            }
            if place.is_some_and(|p| p.last) {
                region_el = region_el
                    .mb(-host.block_end)
                    .rounded_bl(corners.end_start)
                    .rounded_br(corners.end_end);
            }
        }
        theme.refine(region_el.style(), "table-scroll-wrapper", &[], None);
        region_el.style().refine(&wrapper.style);
        for hook in wrapper.hooks {
            region_el = hook(region_el);
        }
        let mut out: AnyElement = region_el
            .child(crate::gestures::scroller::scroll_begin(
                ElementId::Name(format!("{name}-scroll").into()),
                Some(&scroll),
                (true, block),
            ))
            .children(wrapper.before_table)
            .child(table)
            .children(wrapper.after_table)
            .child(crate::gestures::scroller::scroll_end())
            .into_any_element();
        // Providers: the first plugin wraps outermost (FR11).
        for p in plugins.iter().rev() {
            out = p.transform_table_context(out, window, cx);
        }
        let mut root = div()
            .w_full()
            .min_w_0()
            .when(block, |d| d.h_full().flex().flex_col());
        root.style().refine(&self.style);
        root.child(out)
    }
}

/// Builds a product row: its cells through every plugin, then the row
/// (shared by the full body and the windowed one).
struct RowBuilder<T: TableRecord> {
    name: String,
    data: Rc<[T]>,
    identity: Rc<[super::model::RowIdentity]>,
    columns: Rc<Vec<TableColumn<T>>>,
    plugins: Rc<[Rc<dyn TablePlugin<T>>]>,
    context: TableRenderContext,
    row_model: super::plugin::RowModel,
    header_rows: usize,
    tracks: Vec<GridTrack>,
    count: usize,
    style: TableStyle,
    scroll: ScrollHandle,
    rows_shown: usize,
    /// Column windowing: which columns mount.
    mounted: Option<Rc<[bool]>>,
    focused_column: Entity<Option<SharedString>>,
    /// Windowed rows: their minimum height, and where they report the
    /// height they painted at.
    measure: Option<(f32, Rc<std::cell::RefCell<Vec<f32>>>)>,
}

impl<T: TableRecord> RowBuilder<T> {
    fn build(
        &self,
        i: usize,
        display: usize,
        aria_row_index: Option<usize>,
        window: &mut Window,
        cx: &mut App,
    ) -> (AnyElement, Vec<AnyElement>) {
        let id = &self.identity[i];
        let item = &TableItem::new(self.data.clone(), i);
        let row_key = id.key.as_ref().map_or_else(|| format!("i{i}"), key_text);
        // The row's focus, made before any transform so plugins and row hooks
        // read focus inside the row.
        let focus = window
            .use_keyed_state(
                ElementId::Name(format!("{}-row-{row_key}-focus", self.name).into()),
                cx,
                |_, cx| cx.focus_handle(),
            )
            .read(cx)
            .clone();
        let row_context = TableRowContext {
            key: id.key.clone(),
            identity_status: id.status,
            kind: if self.row_model == super::plugin::RowModel::Flat {
                RowKind::Product
            } else {
                RowKind::Unknown
            },
            logical_index: i,
            logical_row_count: self.data.len(),
            header_row_count: self.header_rows,
            render: self.context.clone(),
            focus: focus.clone(),
        };
        let last_row = if self.measure.is_some() {
            i + 1 == self.data.len()
        } else {
            display + 1 == self.rows_shown
        };
        // The row's fill, for its pinned cells: set when the row resolves it.
        let backdrop: RowBackdrop = Rc::default();
        let mut cells: Vec<(AnyElement, bool)> = Vec::new();
        for (ci, col) in self.columns.iter().enumerate() {
            let mut props = BodyCellProps {
                column_index: ci,
                ..BodyCellProps::default()
            };
            for p in self.plugins.iter() {
                props = p.transform_body_cell(
                    props,
                    col,
                    item,
                    &self.columns,
                    &row_context,
                    window,
                    cx,
                );
            }
            if let Some(mounted) = &self.mounted {
                // Offscreen columns are not built at all.
                if !mounted[ci] && props.pinned.is_none() {
                    continue;
                }
                let (focused, key) = (self.focused_column.clone(), col.key.clone());
                let (pressed, press_key) = (self.focused_column.clone(), col.key.clone());
                props.hooks.push(Box::new(move |el| {
                    el.on_key_up(move |_, _, cx| {
                        focused.update(cx, |f, _| *f = Some(key.clone()));
                    })
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        move |_, _, cx| {
                            pressed.update(cx, |f, _| *f = Some(press_key.clone()));
                        },
                    )
                }));
            }
            cells.push(body_cell(
                &self.name,
                &row_key,
                col,
                item,
                props,
                ci,
                self.count,
                last_row,
                &self.style,
                &self.scroll,
                &backdrop,
                window,
                cx,
            ));
        }
        cells.sort_by_key(|(_, pinned)| *pinned);
        let mut props = BodyRowProps {
            children: cells.into_iter().map(|(cell, _)| cell).collect(),
            aria_row_index,
            ..BodyRowProps::default()
        };
        for p in self.plugins.iter() {
            props = p.transform_body_row(props, item, &row_context, window, cx);
        }
        if let Some((min, heights)) = self.measure.clone() {
            props.hooks.push(Box::new(move |row| {
                row.min_h(px(min)).child(
                    canvas(
                        move |bounds, _, _| {
                            heights.borrow_mut().push(f32::from(bounds.size.height))
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                )
            }));
        }
        let after_row = std::mem::take(&mut props.after_row);
        let row = body_row(
            &self.name,
            &row_key,
            display,
            self.tracks.clone(),
            props,
            RowFocus {
                row: focus,
                region: self.context.viewport_focus.clone(),
            },
            &self.style,
            &backdrop,
            window,
            cx,
        );
        (row.into_any_element(), after_row)
    }
}

/// A usable size: finite and above zero.
fn positive_finite(value: f64) -> bool {
    value.is_finite() && value > 0.
}

/// A row's fill and hover, as its pinned cells replay them.
type RowBackdrop =
    Rc<std::cell::Cell<Option<(Option<gpui::Hsla>, Option<(SharedString, gpui::Hsla)>)>>>;

/// The row's fill under a pinned cell's content, read once the row has
/// resolved it (the cell is built first).
#[derive(IntoElement)]
struct PinnedBackdrop(RowBackdrop);

impl RenderOnce for PinnedBackdrop {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (fill, hover) = self.0.take().unwrap_or((None, None));
        self.0.set(Some((fill, hover.clone())));
        let mut el = div().absolute().top_0().left_0().size_full();
        if let Some(fill) = fill {
            el = el.bg(fill);
        }
        if let Some((group, hover)) = hover {
            el = el.group_hover(group, move |s| s.bg(hover));
        }
        el
    }
}

/// Pins a cell to its edge: it follows the region's sideways scroll,
/// covers what scrolls under it with an opaque base (the row's fill on top),
/// and casts a shadow from its run's inner edge while content is under it
/// (upstream's `position: sticky` cells).
fn pin_cell(
    el: gpui::Stateful<gpui::Div>,
    pin: super::plugin::CellPin,
    viewport: &ScrollHandle,
    backdrop: Option<RowBackdrop>,
    theme: &rustryx_theme::ResolvedTheme,
    dir: rustryx_i18n::Direction,
) -> gpui::Stateful<gpui::Div> {
    use super::plugin::PinEdge;
    let t = theme.tokens();
    let scrolled = -viewport.offset().x;
    let max = viewport.max_offset().x;
    // Right to left a start-pinned column holds the right edge, an end-pinned one
    // the left (upstream's `inset-inline-start` and `inset-inline-end`).
    let edge = match (pin.edge, dir.is_rtl()) {
        (PinEdge::Start, false) | (PinEdge::End, true) => PinEdge::Start,
        (PinEdge::End, false) | (PinEdge::Start, true) => PinEdge::End,
    };
    let (shift, under) = match edge {
        PinEdge::Start => (scrolled, scrolled > px(0.5)),
        PinEdge::End => (scrolled - max, scrolled < max - px(0.5)),
    };
    let mut el = el.left(shift).bg(t.color.background_card);
    // Its shadow bleeds past its edge.
    el.style().overflow.x = Some(gpui::Overflow::Visible);
    el.style().overflow.y = Some(gpui::Overflow::Visible);
    if let Some(backdrop) = backdrop {
        el = el.child(PinnedBackdrop(backdrop));
    }
    if pin.boundary && under {
        let width = px(6.);
        let shadow = t.color.shadow;
        let clear = gpui::Hsla { a: 0., ..shadow };
        let strip = div().absolute().top_0().bottom_0().w(width);
        el = el.child(match edge {
            PinEdge::Start => strip.right(-width).bg(gpui::linear_gradient(
                90.,
                gpui::linear_color_stop(shadow, 0.),
                gpui::linear_color_stop(clear, 1.),
            )),
            PinEdge::End => strip.left(-width).bg(gpui::linear_gradient(
                270.,
                gpui::linear_color_stop(shadow, 0.),
                gpui::linear_color_stop(clear, 1.),
            )),
        });
    }
    el
}

/// The grid line a column starts on: its place from the left, so right to left the
/// first column takes the last line.
fn grid_column(index: usize, count: usize, dir: rustryx_i18n::Direction) -> i16 {
    if dir.is_rtl() {
        (count.max(index + 1) - index) as i16
    } else {
        index as i16 + 1
    }
}

/// A plugin's synthetic row: one cell across every column.
#[allow(clippy::too_many_arguments)]
fn synthetic_row(
    table: &str,
    row: &SyntheticRow,
    context: &TableRenderContext,
    tracks: Vec<GridTrack>,
    count: usize,
    aria_row_index: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let props = (row.render)(context, window, cx);
    let selector = format!("{table}-row-g{}", row.key);
    let mut el = div()
        .id(ElementId::Name(selector.clone().into()))
        .debug_selector(move || selector.clone())
        .grid()
        .grid_template_columns(tracks)
        .w_full()
        .role(Role::Row);
    if let Some(i) = aria_row_index {
        el = el.aria_row_index(i);
    }
    el.style().refine(&props.style);
    for hook in props.hooks {
        el = hook(el);
    }
    let mut cell = div()
        .id(ElementId::Name(format!("{table}-cell-g{}", row.key).into()))
        .col_start(1)
        .col_end((count.max(1) + 1) as i16)
        .min_w_0()
        .role(Role::Cell);
    cell.style().refine(&props.cell_style);
    el.child(cell.child(props.content)).into_any_element()
}

/// Logical margins, for the bleed.
trait LogicalMargins: Styled + Sized {
    fn margin_start_logical(self, dir: rustryx_i18n::Direction, v: Pixels) -> Self {
        if dir.is_rtl() { self.mr(v) } else { self.ml(v) }
    }

    fn margin_end_logical(self, dir: rustryx_i18n::Direction, v: Pixels) -> Self {
        if dir.is_rtl() { self.ml(v) } else { self.mr(v) }
    }
}

impl<E: Styled> LogicalMargins for E {}

/// A data-driven table's element and render context.
#[allow(clippy::too_many_arguments)]
fn render_data<T: TableRecord>(
    this: &mut Table<T>,
    data: &Rc<[T]>,
    plugins: &[Rc<dyn TablePlugin<T>>],
    style: &TableStyle,
    scroll: &ScrollHandle,
    focus: &FocusHandle,
    window: &mut Window,
    cx: &mut App,
) -> (AnyElement, TableRenderContext) {
    let theme = current(window, cx);
    let t = theme.tokens();
    let rem = window.rem_size();
    let name = id_text(&this.id);

    // ---- Columns ---------------------------------------------------------
    let mut columns = this
        .columns
        .take()
        .unwrap_or_else(|| generate_columns(data));
    for p in plugins {
        columns = p.transform_columns(columns, window, cx);
    }
    // Right to left the columns run from the right edge: the tracks reverse and each
    // cell takes the mirrored line (`grid_column`).
    let mut tracks = column_tracks(&columns);
    if style.dir.is_rtl() {
        tracks.reverse();
    }
    let min_width = resolve_table_min_width(&columns);
    let count = columns.len();
    let row_model = admitted_row_model(plugins);
    // Canonical identity when a plugin needs it (FR16): id_key values with
    // missing, invalid and duplicate keys marked.
    let virt = this.virtualization.unwrap_or_default();
    let canonical = virt.rows.is_some() || plugins.iter().any(|p| p.needs_canonical_identity());
    // The same rows have the same identities: kept from frame to frame for data that is
    // the same `Rc`, so a table of thousands of rows does not key every one of them again
    // each time it draws (a scroll, a hover). A key function can change with the same
    // data, so only a field's keys are kept.
    let identity_cache = window.use_keyed_state(
        ElementId::Name(format!("{name}-identity").into()),
        cx,
        |_, _| IdentityCache::<T>::default(),
    );
    let key_field = match this.id_key.as_ref() {
        Some(super::model::IdKey::Field(field)) => Some(Some(field.clone())),
        None => Some(None),
        Some(super::model::IdKey::Fn(_)) => None,
    };
    let kept = key_field.as_ref().and_then(|field| {
        identity_cache
            .read(cx)
            .of(data, field, canonical)
            .map(|(identity, keys)| (identity.clone(), keys.clone()))
    });
    let (identity, row_keys) = match kept {
        Some(kept) => kept,
        None => {
            let identity: Rc<[super::model::RowIdentity]> =
                resolve_identity(data, this.id_key.as_ref(), canonical).into();
            let keys: Rc<[RowKey]> = identity.iter().filter_map(|id| id.key.clone()).collect();
            if let Some(field) = key_field {
                identity_cache.update(cx, |cache, _| {
                    *cache = IdentityCache {
                        data: Some(data.clone()),
                        field,
                        canonical,
                        identity: identity.clone(),
                        keys: keys.clone(),
                    };
                });
            }
            (identity, keys)
        }
    };
    let header_rows = usize::from(count > 0);
    let row_plan = plugins.iter().find_map(|p| p.row_plan());
    // Rows window only where every row keeps the fixed pitch: flat rows
    // with valid unique keys, default or fixed-height cells, no wrapping
    // (FR6, FR14). Anything else renders every row.
    let virtual_rows = virt.rows.filter(|v| {
        positive_finite(v.row_height as f64)
            && positive_finite(v.initial_viewport_height as f64)
            && row_model == super::plugin::RowModel::Flat
            && row_plan.is_none()
            && !(this.text_overflow_set && this.text_overflow == TableTextOverflow::Wrap)
            && identity
                .iter()
                .all(|id| id.status == super::model::IdentityStatus::Valid && id.key.is_some())
            && columns
                .iter()
                .all(|c| (c.has_default_renderer() || c.fixed_height) && c.wrappers.is_empty())
    });
    // Windowed rows truncate unless told otherwise.
    let style_owned = TableStyle {
        text_overflow: if virtual_rows.is_some() && !this.text_overflow_set {
            TableTextOverflow::Truncate
        } else {
            style.text_overflow
        },
        ..*style
    };
    let style = &style_owned;
    let context = TableRenderContext {
        block_viewport: virtual_rows.is_some(),
        table: name.clone().into(),
        mode: TableMode::Data,
        row_model,
        logical_row_count: data.len(),
        header_row_count: header_rows,
        viewport: scroll.clone(),
        viewport_focus: Some(focus.clone()),
        whole_row_owners: plugins
            .iter()
            .filter(|p| p.whole_row_owner().is_some())
            .count(),
    };
    // A loading source counts only where the table admits loading: flat
    // product rows (FR22).
    let admitted = row_model == super::plugin::RowModel::Flat;
    let loading = admitted && plugins.iter().any(|p| p.is_loading(cx) == Some(true));
    let has_more = admitted && plugins.iter().any(|p| p.has_more(cx) == Some(true));

    // ---- The table's props -------------------------------------------------
    let mut table_props = TableRenderProps::default();
    for p in plugins {
        table_props = p.transform_table(table_props, window, cx);
    }

    // ---- Column windowing --------------------------------------------------
    // The column a focused cell is in stays mounted (recorded as keys and
    // presses reach a cell); it is forgotten once focus leaves the table.
    let focused_column = window.use_keyed_state(
        ElementId::Name(format!("{name}-focused-column").into()),
        cx,
        |_, _| None::<SharedString>,
    );
    if !focus.contains_focused(window, cx) && focused_column.read(cx).is_some() {
        focused_column.update(cx, |f, _| *f = None);
    }
    let mounted: Option<Rc<[bool]>> = virt
        .columns
        .filter(|c| positive_finite(c.initial_viewport_width as f64))
        .map(|c| {
            // An overflowing table renders at its minimum width: the
            // columns' floors place them.
            let floors = super::model::resolve_column_floor_widths(&columns);
            let measured = f32::from(scroll.bounds().size.width);
            let viewport = if measured > 0. {
                measured
            } else {
                c.initial_viewport_width
            };
            let from = -f32::from(scroll.offset().x);
            let mut x = 0.;
            let spans: Vec<(f32, f32)> = floors
                .iter()
                .map(|w| {
                    let start = x;
                    x += w;
                    (start, x)
                })
                .collect();
            let first = spans.iter().position(|(_, end)| *end > from).unwrap_or(0);
            let last = spans
                .iter()
                .rposition(|(start, _)| *start < from + viewport)
                .unwrap_or(spans.len().saturating_sub(1));
            // One column past each edge.
            let (lo, hi) = (first.saturating_sub(1), last + 1);
            let focused = focused_column.read(cx).clone();
            columns
                .iter()
                .enumerate()
                .map(|(i, col)| (lo..=hi).contains(&i) || focused.as_ref() == Some(&col.key))
                .collect()
        });

    // ---- The header (FR2, FR11) ------------------------------------------
    let header_row = (count > 0).then(|| {
        let mut cells: Vec<(AnyElement, bool)> = columns
            .iter()
            .enumerate()
            .filter_map(|(i, col)| {
                let content = match &col.header {
                    Some(ColumnHeader::Text(text)) => text.clone().into_any_element(),
                    Some(ColumnHeader::Element(f)) => f(window, cx),
                    None => col.key.clone().into_any_element(),
                };
                let mut props = HeaderCellProps {
                    style: StyleRefinement::default(),
                    before: Vec::new(),
                    content: Some(content),
                    after: Vec::new(),
                    overlay: Vec::new(),
                    below: Vec::new(),
                    context_menu: Vec::new(),
                    aria_label: None,
                    pinned: None,
                    column_index: i,
                    hooks: Vec::new(),
                };
                for p in plugins {
                    props = p.transform_header_cell(props, col, &columns, window, cx);
                }
                let pinned = props.pinned.is_some();
                // An unmounted column's track stays; it just has no cell.
                if !pinned && mounted.as_ref().is_some_and(|m| !m[i]) {
                    return None;
                }
                Some((
                    header_cell(&name, col, props, i, count, style, scroll, window, cx),
                    pinned,
                ))
            })
            .collect();
        // Pinned cells paint over the cells that scroll under them.
        cells.sort_by_key(|(_, pinned)| *pinned);
        let mut props = HeaderRowProps {
            style: StyleRefinement::default(),
            children: cells.into_iter().map(|(cell, _)| cell).collect(),
            hooks: Vec::new(),
        };
        for p in plugins {
            props = p.transform_header_row(props, window, cx);
        }
        let mut row = div()
            .id(ElementId::Name(format!("{name}-header-row").into()))
            .grid()
            .grid_template_columns(tracks.clone())
            .w_full()
            // Right to left the tracks pack against the right edge (CSS's `start`).
            .when(style.dir.is_rtl(), |row| row.justify_end())
            .role(Role::Row);
        theme.refine(row.style(), "table-row", &[], None);
        row.style().refine(&props.style);
        for hook in props.hooks {
            row = hook(row);
        }
        row.children(props.children)
    });

    // ---- The body ----------------------------------------------------------
    let aria_indexes = this.row_index_start.is_some() || this.row_count.is_some();
    let first_index = this.row_index_start.unwrap_or(1);
    let mut body: Vec<AnyElement> = Vec::new();
    // The body's rows: a plugin's plan (synthetic rows among the product
    // rows), else every product row in order.
    let plan: Rc<[PlanRow]> =
        row_plan.unwrap_or_else(|| (0..data.len()).map(PlanRow::Product).collect());
    let rows_shown = plan.len();
    // Windowed rows: equal rows taller than `row_height` become the pitch
    // (FR17), measured as they paint.
    let pitch = virtual_rows.map(|v| {
        let measured = window.use_keyed_state(
            ElementId::Name(format!("{name}-row-pitch").into()),
            cx,
            |_, _| {
                (
                    None::<f32>,
                    Rc::new(std::cell::RefCell::new(Vec::<f32>::new())),
                )
            },
        );
        let heights = measured.read(cx).1.clone();
        let seen = std::mem::take(&mut *heights.borrow_mut());
        if let Some(first) = seen.first().copied()
            && seen.iter().all(|h| (h - first).abs() <= 0.75)
        {
            let pitch = (first > v.row_height + 0.75).then_some(first);
            if measured.read(cx).0 != pitch {
                measured.update(cx, |m, _| m.0 = pitch);
            }
        }
        let pitch = measured.read(cx).0.unwrap_or(v.row_height);
        (v, pitch, heights)
    });
    let builder = Rc::new(RowBuilder {
        name: name.clone(),
        data: data.clone(),
        identity: identity.clone(),
        columns: Rc::new(columns),
        plugins: plugins.to_vec().into(),
        context: context.clone(),
        row_model,
        header_rows,
        tracks: tracks.clone(),
        count,
        style: *style,
        scroll: scroll.clone(),
        rows_shown,
        mounted: mounted.clone(),
        focused_column: focused_column.clone(),
        measure: pitch
            .as_ref()
            .map(|(v, _, heights)| (v.row_height, heights.clone())),
    });
    match &pitch {
        Some((v, pitch, _)) => {
            let keys = row_keys.clone();
            let rows = builder.clone();
            // Kept rows: when every plugin can say what its rows depend on.
            let kept = this.kept_rows.clone().and_then(|kept| {
                use std::hash::{Hash as _, Hasher as _};
                let mut hasher = std::hash::DefaultHasher::new();
                kept.revision.hash(&mut hasher);
                for plugin in plugins {
                    plugin.rows_revision(cx)?.hash(&mut hasher);
                }
                for column in rows.columns.iter() {
                    column.key.hash(&mut hasher);
                }
                format!("{:?}{:?}{:?}", rows.style, rows.tracks, rows.mounted).hash(&mut hasher);
                (rows.count, header_rows, pitch.to_bits()).hash(&mut hasher);
                Some((kept, hasher.finish()))
            });
            let row_pitch = *pitch;
            body.push(
                WindowedList::new(
                    ElementId::Name(format!("{name}-window").into()),
                    keys,
                    ListPitch::Fixed(px(*pitch)),
                    // Truthful positions: the header's rows, then the row's
                    // place in the full data (FR5).
                    move |i, window, cx| match &kept {
                        Some((kept, revision)) => kept_row(
                            &rows,
                            kept,
                            *revision,
                            i,
                            header_rows + i + 1,
                            row_pitch,
                            window,
                            cx,
                        ),
                        None => rows.build(i, i, Some(header_rows + i + 1), window, cx).0,
                    },
                )
                .scroll(scroll)
                .viewport_focus(focus)
                .initial_viewport(px(v.initial_viewport_height))
                .w_full()
                .into_any_element(),
            );
        }
        None => {
            for (display, entry) in plan.iter().enumerate() {
                match entry {
                    PlanRow::Product(i) if *i < data.len() => {
                        let (row, after_row) = builder.build(
                            *i,
                            display,
                            aria_indexes.then_some(first_index + display),
                            window,
                            cx,
                        );
                        body.push(row);
                        body.extend(after_row);
                    }
                    PlanRow::Product(_) => {}
                    PlanRow::Synthetic(row) => body.push(synthetic_row(
                        &name,
                        row,
                        &context,
                        tracks.clone(),
                        count,
                        aria_indexes.then_some(first_index + display),
                        window,
                        cx,
                    )),
                }
            }
        }
    }
    // Empty when no row shows: collapsed groups' headers still count.
    let empty = if rows_shown == 0 {
        match std::mem::replace(&mut this.empty, EmptyChoice::Off) {
            EmptyChoice::Custom(el) => Some(el),
            // While the first rows load, "No data" would be wrong (FR22).
            EmptyChoice::Default if !loading => Some(
                EmptyState::new(i18n(cx).t("@astryx.table.noData"))
                    .compact(true)
                    .into_any_element(),
            ),
            _ => None,
        }
    } else {
        None
    };

    // ---- Assembly ----------------------------------------------------------
    let mut table = div()
        .id(ElementId::Name(format!("{name}-table").into()))
        .flex()
        .flex_col()
        .w_full()
        .min_w(px(min_width))
        .role(Role::Table);
    if let Some(label) = &this.label {
        table = table.aria_label(label.clone());
    }
    // An unknown total (ARIA's -1, while more rows may come or with no
    // count given) has no AccessKit form: no count is exposed then.
    // Windowed rows expose the full table's count (FR5).
    let total = this
        .row_count
        .or_else(|| virtual_rows.is_some().then_some(data.len()));
    if let Some(total) = total.filter(|_| !has_more) {
        table = table.aria_row_count(total + header_rows);
    }
    theme.refine(table.style(), "table", &[], None);
    table.style().refine(&table_props.style);
    for hook in table_props.hooks {
        table = hook(table);
    }
    let mut header = div()
        .id(ElementId::Name(format!("{name}-header").into()))
        .w_full()
        .role(Role::RowGroup);
    theme.refine(header.style(), "table-header", &[], None);
    // Pinned: it sticks to the top of the table's own viewport and covers the rows that
    // pass under it (the fork's `position: sticky`, which also draws above its siblings).
    if let Some(fill) = this.pinned_header.filter(|_| virtual_rows.is_some()) {
        header = header
            .sticky_top(px(0.))
            .bg(fill.unwrap_or(t.color.background_card));
    }
    let mut body_el = div()
        .id(ElementId::Name(format!("{name}-body").into()))
        .flex()
        .flex_col()
        .w_full()
        .role(Role::RowGroup);
    theme.refine(body_el.style(), "table-body", &[], None);
    for hook in table_props.body_hooks {
        body_el = hook(body_el);
    }
    let body_el = match empty {
        Some(empty) => body_el.child({
            let selector = format!("{name}-empty");
            div()
                .debug_selector(move || selector)
                .w_full()
                .py(t.spacing.s4.to_pixels(rem))
                .child(empty)
        }),
        None => body_el.children(body),
    };
    let table = table
        .when_some(header_row, |table, row| {
            header = header.child(row);
            table.child(header)
        })
        .child(body_el);
    (table.into_any_element(), context)
}

/// The identities of a table's rows and what they were resolved from, kept between frames.
struct IdentityCache<T> {
    /// The rows, held so the same pointer is the same rows.
    data: Option<Rc<[T]>>,
    field: Option<SharedString>,
    canonical: bool,
    identity: Rc<[super::model::RowIdentity]>,
    keys: Rc<[RowKey]>,
}

impl<T> Default for IdentityCache<T> {
    fn default() -> Self {
        Self {
            data: None,
            field: None,
            canonical: false,
            identity: Rc::from([]),
            keys: Rc::from([]),
        }
    }
}

impl<T> IdentityCache<T> {
    /// The kept identities, when they were resolved from these rows in this way.
    #[allow(clippy::type_complexity)]
    fn of(
        &self,
        data: &Rc<[T]>,
        field: &Option<SharedString>,
        canonical: bool,
    ) -> Option<(&Rc<[super::model::RowIdentity]>, &Rc<[RowKey]>)> {
        let same = self
            .data
            .as_ref()
            .is_some_and(|kept| Rc::ptr_eq(kept, data))
            && self.field == *field
            && self.canonical == canonical;
        same.then_some((&self.identity, &self.keys))
    }
}

/// A header cell from its props' slots: `before`, the label row (the
/// label then `after`), the `overlay` laid over the cell and `below`.
#[allow(clippy::too_many_arguments)]
fn header_cell<T>(
    table: &str,
    col: &TableColumn<T>,
    props: HeaderCellProps,
    index: usize,
    count: usize,
    style: &TableStyle,
    viewport: &ScrollHandle,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let dir = rustryx_i18n::use_direction(cx);
    let theme = current(window, cx);
    let t = theme.tokens();
    let rem = window.rem_size();
    let truncate = style.text_overflow == TableTextOverflow::Truncate;
    let place = CellPlace {
        header: true,
        first: index == 0,
        last: index + 1 == count,
        last_row: false,
        align: col.align,
    };
    let content = props
        .content
        .unwrap_or_else(|| col.key.clone().into_any_element());
    // The label fills the cell, so a control around it (sorting) does too.
    let label = div()
        .w_full()
        .min_w_0()
        .when(truncate, |d| d.truncate())
        .child(content);
    // A wrapping table's text heading shows in full on hover (upstream's
    // native `title`); a truncating one discloses a cut heading on focus.
    let title = (!truncate)
        .then(|| match &col.header {
            Some(ColumnHeader::Text(t)) => Some(t.clone()),
            None => Some(col.key.clone()),
            Some(ColumnHeader::Element(_)) => None,
        })
        .flatten()
        .filter(|t| !t.is_empty());
    let label = crate::overlay::with_tooltip(
        &ElementId::Name(format!("{table}-header-{}-title", col.key).into()),
        title,
        false,
        label,
    );
    // A truncating heading is disclosed only while keyboard focus is in its
    // header (its sort control) and its text is cut.
    let cell_focus = window
        .use_keyed_state(
            ElementId::Name(format!("{table}-header-{}-focus", col.key).into()),
            cx,
            |_, cx| cx.focus_handle(),
        )
        .read(cx)
        .clone();
    let label = match (truncate, col.header_text().filter(|t| !t.is_empty())) {
        (true, Some(text)) => {
            let cut = window.use_keyed_state(
                ElementId::Name(format!("{table}-header-{}-cut", col.key).into()),
                cx,
                |_, _| false,
            );
            let probe_cut = cut.clone();
            let measured = text.clone();
            let probe = gpui::canvas(
                move |bounds, window, cx| {
                    let style = window.text_style();
                    let rem = window.rem_size();
                    let size = style.font_size.to_pixels(rem);
                    let runs = [style.to_run(measured.len())];
                    let width = window
                        .text_system()
                        .shape_line(measured.clone(), size, &runs, None)
                        .width;
                    let over = width > bounds.size.width + px(0.5);
                    if *probe_cut.read(cx) != over {
                        probe_cut.update(cx, |c, _| *c = over);
                        window.defer(cx, |window, _| window.refresh());
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full();
            let open = *cut.read(cx)
                && cell_focus.contains_focused(window, cx)
                && rustryx_primitives::is_focus_within_visible(&cell_focus, window, cx);
            crate::overlay::Tooltip::new(
                ElementId::Name(format!("{table}-header-{}-cut-tip", col.key).into()),
                text,
            )
            .open(Some(open))
            .child(
                div()
                    .relative()
                    .w_full()
                    .min_w_0()
                    .child(label)
                    .child(probe),
            )
            .into_any_element()
        }
        _ => label,
    };
    let label_row = if props.after.is_empty() {
        label
    } else {
        div()
            .flex_row_logical(dir)
            .items_center()
            .gap(t.spacing.s1.to_pixels(rem))
            .w_full()
            .min_w_0()
            .child(div().flex_1().min_w_0().child(label))
            .children(props.after)
            .into_any_element()
    };
    let mut el = cell(&theme, style, place, rem)
        .id(ElementId::Name(
            format!("{table}-header-{}", col.key).into(),
        ))
        .debug_selector({
            let s = format!("{table}-header-{}", col.key);
            move || s.clone()
        })
        .track_focus(&cell_focus)
        .col_start(grid_column(index, count, style.dir))
        .col_end(grid_column(index, count, style.dir) + 1)
        // One row: an explicit line keeps auto-placement from wrapping a
        // pinned cell, which paints last, onto a row of its own.
        .row_start(1)
        .row_end(2)
        .role(Role::ColumnHeader);
    if let Some(pin) = props.pinned {
        el = pin_cell(el, pin, viewport, None, &theme, style.dir);
    }
    if let Some(label) = props.aria_label.clone().or_else(|| col.header_text()) {
        el = el.aria_label(label);
    }
    theme.refine(
        el.style(),
        "table-header-cell",
        &[("density", style.density.as_str())],
        None,
    );
    el.style().refine(&props.style);
    for hook in props.hooks {
        el = hook(el);
    }
    let el = if props.before.is_empty() {
        el.child(label_row)
    } else {
        el.child(
            div()
                .flex_row_logical(dir)
                .items_center()
                .gap(t.spacing.s2.to_pixels(rem))
                .min_w_0()
                .children(props.before)
                .child(label_row),
        )
    }
    .children(props.overlay)
    .children(props.below);
    menu::with_actions(
        el,
        ElementId::Name(format!("{table}-header-{}-menu", col.key).into()),
        props.context_menu,
        col.header_text(),
        window,
        cx,
    )
    .into_any_element()
}

/// A body cell: the column's renderer, or the default text (one line with a
/// tooltip when it is cut, under truncation), unless suppressed.
#[allow(clippy::too_many_arguments)]
fn body_cell<T: TableRecord>(
    table: &str,
    row_key: &str,
    col: &TableColumn<T>,
    item: &TableItem<T>,
    props: BodyCellProps,
    index: usize,
    count: usize,
    last_row: bool,
    style: &TableStyle,
    viewport: &ScrollHandle,
    backdrop: &RowBackdrop,
    window: &mut Window,
    cx: &mut App,
) -> (AnyElement, bool) {
    let theme = current(window, cx);
    let rem = window.rem_size();
    let content: Option<AnyElement> = if props.content_suppressed {
        None
    } else if let (Some(same), Some(render)) = (&col.keep_cells, &col.render_cell) {
        Some(kept_cell(
            table, row_key, col, item, render, same, style, window, cx,
        ))
    } else {
        match &col.render_cell {
            Some(render) => Some(render(item, window, cx)),
            None => {
                let text = item.value(&col.key).display_text();
                if text.is_empty() {
                    None
                } else if style.text_overflow == TableTextOverflow::Truncate {
                    Some(Text::new(text).max_lines(1).into_any_element())
                } else {
                    Some(text.into_any_element())
                }
            }
        }
    };
    // Plugins' decorations wrap the content, empty or not (a tree's indent
    // and expander).
    let content = if props.content_suppressed || col.wrappers.is_empty() {
        content
    } else {
        let mut el = content.unwrap_or_else(|| div().into_any_element());
        for wrap in &col.wrappers {
            el = wrap(item, el, window, cx);
        }
        Some(el)
    };
    let place = CellPlace {
        header: false,
        first: index == 0,
        last: index + 1 == count,
        last_row,
        align: col.align,
    };
    let selector = format!("{table}-cell-{row_key}-{}", col.key);
    let mut el = cell(&theme, style, place, rem)
        .id(ElementId::Name(selector.clone().into()))
        .debug_selector(move || selector.clone())
        .col_start(grid_column(index, count, style.dir))
        .col_end(grid_column(index, count, style.dir) + 1)
        // One row: an explicit line keeps auto-placement from wrapping a
        // pinned cell, which paints last, onto a row of its own.
        .row_start(1)
        .row_end(2)
        .role(Role::Cell);
    let pinned = props.pinned;
    if let Some(pin) = pinned {
        el = pin_cell(el, pin, viewport, Some(backdrop.clone()), &theme, style.dir);
    }
    theme.refine(
        el.style(),
        "table-cell",
        &[("density", style.density.as_str())],
        None,
    );
    el.style().refine(&props.style);
    for hook in props.hooks {
        el = hook(el);
    }
    // The cell's own menu, over the whole cell (TableCell FR4).
    let el = menu::with_actions(
        el.children(content),
        ElementId::Name(format!("{table}-cell-{row_key}-{}-menu", col.key).into()),
        props.context_menu,
        None,
        window,
        cx,
    )
    .into_any_element();
    (el, pinned.is_some())
}

/// A cell's content kept between frames (`TableColumn::keep_cells`; not upstream).
struct KeptCell<T: 'static> {
    render: Option<super::model::CellFn<T>>,
    item: Option<TableItem<T>>,
    style: Option<TableStyle>,
    align: Option<super::model::TableColumnAlign>,
}

impl<T: TableRecord> gpui::Render for KeptCell<T> {
    fn render(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        match (&self.render, &self.item, &self.style) {
            (Some(render), Some(item), Some(style)) => kept_cell_box(style, self.align)
                .child(render(item, window, cx))
                .into_any_element(),
            _ => div().into_any_element(),
        }
    }
}

/// The cell's content as a cached view, the cell's content box: drawn again when the column
/// says its record changed (or the table's style did), else replayed, also inside a row drawn
/// again (GPUI fork patch R71).
#[allow(clippy::too_many_arguments)]
fn kept_cell<T: TableRecord>(
    table: &str,
    row_key: &str,
    col: &TableColumn<T>,
    item: &TableItem<T>,
    render: &super::model::CellFn<T>,
    same: &super::model::SameFn<T>,
    style: &TableStyle,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let view = window.use_keyed_state(
        ElementId::Name(format!("{table}-kept-cell-{row_key}-{}", col.key).into()),
        cx,
        |_, _| KeptCell::<T> {
            render: None,
            item: None,
            style: None,
            align: None,
        },
    );
    let stale = {
        let cell = view.read(cx);
        match (&cell.item, &cell.style) {
            (Some(old), Some(old_style)) => {
                !same(old, item)
                    || old_style.vertical_align != style.vertical_align
                    || old_style.dir != style.dir
                    || cell.align != col.align
            }
            _ => true,
        }
    };
    view.update(cx, |cell, _| {
        cell.render = Some(render.clone());
        cell.item = Some(item.clone());
        cell.style = Some(*style);
        cell.align = col.align;
    });
    let mut box_style = StyleRefinement::default();
    box_style.size.width = Some(gpui::relative(1.).into());
    box_style.size.height = Some(gpui::relative(1.).into());
    gpui::AnyView::from(view)
        .cached(box_style)
        .stale(stale)
        .into_any_element()
}

/// A body row's focus ([`TableRowContext::focus`]) and the table region's,
/// which a press on a row that takes no focus focuses instead.
struct RowFocus {
    row: FocusHandle,
    region: Option<FocusHandle>,
}

/// A body row: the column grid, its paint (selection's wash, the hover
/// overlay, the even rows' stripe) and its theme rule.
#[allow(clippy::too_many_arguments)]
fn body_row(
    table: &str,
    key: &str,
    index: usize,
    tracks: Vec<GridTrack>,
    props: BodyRowProps,
    focus: RowFocus,
    style: &TableStyle,
    backdrop: &RowBackdrop,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Stateful<gpui::Div> {
    let theme = current(window, cx);
    let t = theme.tokens();
    let rem = window.rem_size();
    let BodyRowProps {
        style: props_style,
        children,
        aria_row_index,
        paint,
        tab_stop,
        key_shortcuts,
        row_action,
        hooks,
        ..
    } = props;
    let selector = format!("{table}-row-{key}");
    let mut row = div()
        .id(ElementId::Name(selector.clone().into()))
        .debug_selector(move || selector.clone())
        .grid()
        .grid_template_columns(tracks)
        .w_full()
        // Right to left the tracks pack against the right edge (CSS's `start`).
        .when(style.dir.is_rtl(), |row| row.justify_end())
        .role(Role::Row);
    // One resolver paints the row from every plugin's state (FR21).
    let state = RowState {
        index,
        hovered: false,
        selected_wash: paint.selected && paint.highlight,
        active: paint.active,
    };
    let fill = row_background(&theme, style, state);
    if let Some(bg) = fill {
        row = row.bg(bg);
    }
    let group: SharedString = format!("{table}-row-{key}-group").into();
    let hover =
        (style.hover && !state.selected_wash && !state.active).then_some(t.color.overlay_hover);
    if let Some(hover) = hover {
        row = row.group(group.clone()).hover(move |s| s.bg(hover));
    }
    // Its pinned cells replay the same fill over their opaque base.
    backdrop.set(Some((fill, hover.map(|h| (group, h)))));
    if let Some(i) = aria_row_index {
        row = row.aria_row_index(i);
    }
    if paint.selected {
        row = row.aria_selected(true);
    }
    // The active row: `aria-current` and an inline-start marker that does not
    // rely on colour (activation DD1, AR5).
    if paint.active {
        let marker = format!("{table}-row-{key}-active");
        row = row.aria_current(gpui::AriaCurrent::True).child(
            div()
                .debug_selector(move || marker.clone())
                .absolute()
                .top_0()
                .bottom_0()
                .when(style.dir.is_rtl(), |d| d.right_0())
                .when(!style.dir.is_rtl(), |d| d.left_0())
                .w(px(3.))
                .bg(t.color.accent),
        );
    }
    let mut theme_props = row_theme_props(style, Some(index));
    if paint.selected {
        theme_props.push(("selected", "true"));
    }
    theme.refine(row.style(), "table-row", &theme_props, None);
    row.style().refine(&props_style);
    if !key_shortcuts.is_empty() {
        row = row.aria_keyshortcuts(SharedString::from(key_shortcuts.join(" ")));
    }
    // The row tracks its focus either way, so focus inside it is the row's
    // (upstream `:focus-within`). A focusable row is a tab stop, or focusable
    // out of the tab order.
    let focusable = tab_stop.is_some() || row_action.is_some();
    let RowFocus { row: focus, region } = focus;
    let focus = focus.tab_stop(focusable && tab_stop != Some(false));
    row = row.track_focus(&focus);
    if !focusable {
        // A row that takes no focus: a press on it, not on a control in it,
        // focuses the table's region, as it would without the row's handle.
        row = row.on_any_mouse_down(move |_, window, cx| {
            if window.default_prevented() {
                return;
            }
            window.prevent_default();
            if let Some(region) = &region {
                window.focus(region, cx);
            }
        });
    }
    if rustryx_primitives::is_focus_visible(&focus, window) {
        row = row.child(crate::focus::focus_ring_inset(t, px(0.), rem));
    }
    for hook in hooks {
        row = hook(row);
    }
    // The whole-row action runs after every other handler of the row.
    if let Some(action) = row_action {
        let (on_click, row_focus) = (action.clone(), focus.clone());
        row = row
            .on_click(move |event, window, cx| {
                // Keyboard presses activate on key down, below.
                if event.is_keyboard() || window.default_prevented() {
                    return;
                }
                // A nested control took the press: it holds the focus.
                if row_focus.contains_focused(window, cx) && !row_focus.is_focused(window) {
                    return;
                }
                on_click(window, cx);
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let stroke = &event.keystroke;
                if !focus.is_focused(window) || stroke.modifiers.modified() {
                    return;
                }
                let space = stroke.key == "space";
                if !space && stroke.key != "enter" {
                    return;
                }
                let cancelled = window.default_prevented();
                // Space never scrolls the page from an activatable row.
                if space {
                    window.prevent_default();
                    cx.stop_propagation();
                }
                if !cancelled && !event.is_held {
                    action(window, cx);
                }
            });
    }
    row.relative().children(children)
}

//! The plugin pipeline (upstream `TablePlugin` and the render props it
//! transforms, `types.ts`): a plugin rewrites the columns, then each
//! structural level's props as the table renders.
//!
//! Plugins compose in order: each transform receives what the plugins before
//! it returned (FR10). The order is the named record's (FR9): the known names
//! in the sequence `columnSettings`, `sort`, `tree`, `selection`,
//! `pagination`, then every other name in insertion order. Context
//! transforms run in reverse, so the first plugin wraps outermost (FR11).
//!
//! Upstream's props carry HTML attributes and event handlers; here a
//! plugin adds handlers and attributes to an element through its props'
//! `hooks`, each a function of the element the table builds.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, FocusHandle, ScrollHandle, SharedString, Stateful, StyleRefinement,
    Window,
};

use super::model::{IdentityStatus, RowKey, TableColumn, TableItem};
use rustryx_components_core::icon::IconSource;

pub(crate) use rustryx_primitives::dev_warn_once;

/// A change to an element the table builds: handlers, attributes.
pub type ElementHook = Box<dyn FnOnce(Stateful<Div>) -> Stateful<Div>>;

/// A plugin that claims a whole row's press (upstream `wholeRowOwner`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WholeRowOwner {
    /// Row activation: a press runs the row's action.
    Activation,
    /// Row expansion: a press opens or closes the row's detail.
    Expansion,
    /// Row navigation: a press follows the row's link.
    Navigation,
}

/// The branch a table renders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableMode {
    /// Rows from `data`.
    Data,
    /// The caller's composition.
    Children,
}

/// The row model the plugins admit (FR17).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowModel {
    /// One product row per item.
    Flat,
    /// Rows nested under their parents (tree rows).
    Tree,
    /// Product rows under group header rows.
    Grouped,
    /// Product rows each followed by a detail panel (row expansion).
    Detail,
    /// A body transform that declares no model.
    Custom,
}

/// What a row is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    /// A row of a flat dataset.
    Product,
    /// A row a plugin added among the product rows (a group's header).
    Synthetic,
    /// A row under a row model other than flat, which the table cannot classify.
    Unknown,
}

/// Facts about the table the row, cell and wrapper transforms read
/// (upstream `TableRenderContext`).
#[derive(Clone)]
pub struct TableRenderContext {
    /// The table's id, as text: a prefix for names that must be unique in
    /// the window (accessibility relations).
    pub table: SharedString,
    /// Whether rows come from `data` or from the caller's composition.
    pub mode: TableMode,
    /// The row model the plugins admit.
    pub row_model: RowModel,
    /// The product rows in the complete data.
    pub logical_row_count: usize,
    /// 1 when the table renders a header, else 0.
    pub header_row_count: usize,
    /// The scroll container around the table.
    pub viewport: ScrollHandle,
    /// The table windows its rows in its own block viewport (it scrolls
    /// both ways, sized by its parent).
    pub block_viewport: bool,
    /// The scroll container's focus: where focus goes when chrome that held
    /// it goes away (infinite scroll's exhausted command).
    pub viewport_focus: Option<FocusHandle>,
    /// The plugins that claim a whole row's action (activation, row
    /// expansion): more than one neutralizes activation (FR17).
    pub whole_row_owners: usize,
}

/// Facts about one body row (upstream `TableRowContext`).
#[derive(Clone)]
pub struct TableRowContext {
    /// Its `id_key` value, or its index without one.
    pub key: Option<RowKey>,
    /// Whether the row's key is valid, missing, invalid or a duplicate.
    pub identity_status: IdentityStatus,
    /// What the row is.
    pub kind: RowKind,
    /// Its position in the complete data.
    pub logical_index: usize,
    /// The product rows in the complete data.
    pub logical_row_count: usize,
    /// 1 when the table renders a header, else 0.
    pub header_row_count: usize,
    /// Facts about the whole table.
    pub render: TableRenderContext,
    /// The row's focus. The row tracks it whether or not it takes focus
    /// itself, so a transform, or a row hook that keeps it, reads upstream's
    /// `:focus-within` on the row ([`Self::is_focus_within`]) and `:focus`
    /// ([`Self::is_focused`]) from it, to style or reveal content. A row
    /// that is no tab stop and has no whole-row action never takes focus from
    /// a press: the press focuses the table's region, as it would without
    /// the handle.
    pub focus: FocusHandle,
}

impl TableRowContext {
    /// Upstream `:focus-within` on the row: the row or anything in it has
    /// focus (as of the last frame).
    pub fn is_focus_within(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx)
    }

    /// Upstream `:focus` on the row: the row itself has focus.
    pub fn is_focused(&self, window: &Window) -> bool {
        self.focus.is_focused(window)
    }
}

type SelectFn = Rc<dyn Fn(&mut Window, &mut App)>;
type ActionsFn = Rc<dyn Fn(&mut App) -> Vec<TableContextAction>>;

/// One right-click action a plugin contributes (upstream
/// `TableContextAction`).
#[derive(Clone)]
pub struct TableContextAction {
    /// Unique within a menu.
    pub id: SharedString,
    /// The action's visible label.
    pub label: SharedString,
    /// An icon before the label.
    pub icon: Option<IconSource>,
    /// Runs when the action is chosen.
    pub on_select: SelectFn,
    /// The action shows but cannot be chosen.
    pub disabled: bool,
    /// Related actions cluster, with a divider between groups, in first-seen
    /// order; actions without one form a trailing group.
    pub group: Option<SharedString>,
    /// Drawn checked (the active sort direction).
    pub checked: Option<bool>,
    /// In the error colour (Delete row).
    pub destructive: bool,
}

impl TableContextAction {
    /// An enabled action with this id and label that runs `on_select`.
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        on_select: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            on_select: Rc::new(on_select),
            disabled: false,
            group: None,
            checked: None,
            destructive: false,
        }
    }

    /// An icon before the label.
    #[must_use]
    pub fn icon(mut self, icon: impl Into<IconSource>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// Whether the action shows but cannot be chosen.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The group the action clusters with, divided from the other groups.
    #[must_use]
    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// Draws the action checked or not (the active sort direction).
    #[must_use]
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    /// Draws the action in the error color (Delete row).
    #[must_use]
    pub fn destructive(mut self, destructive: bool) -> Self {
        self.destructive = destructive;
        self
    }
}

/// A cell's actions: a list, or a getter run when the menu opens (upstream
/// `TableContextActions`).
#[derive(Clone)]
pub enum TableContextActions {
    /// A fixed list.
    List(Vec<TableContextAction>),
    /// A getter run when the menu opens.
    Lazy(ActionsFn),
}

impl TableContextActions {
    /// Actions computed by `f` when the menu opens.
    pub fn lazy(f: impl Fn(&mut App) -> Vec<TableContextAction> + 'static) -> Self {
        TableContextActions::Lazy(Rc::new(f))
    }

    pub(crate) fn resolve(&self, cx: &mut App) -> Vec<TableContextAction> {
        match self {
            TableContextActions::List(list) => list.clone(),
            TableContextActions::Lazy(f) => f(cx),
        }
    }
}

/// The `<table>` element's props.
#[derive(Default)]
pub struct TableRenderProps {
    /// Style added to the table element.
    pub style: StyleRefinement,
    /// Changes to the table element: handlers, attributes.
    pub hooks: Vec<ElementHook>,
    /// Changes to the body row group, before its rows join it. Upstream plugins reach
    /// the `<tbody>` through the table's DOM (`tBodies[0]`); Table Infinity clips it
    /// under the header.
    pub body_hooks: Vec<ElementHook>,
}

/// The header row's props: its cells, built.
pub struct HeaderRowProps {
    /// Style added to the header row.
    pub style: StyleRefinement,
    /// The header cells, built.
    pub children: Vec<AnyElement>,
    /// Changes to the header row element.
    pub hooks: Vec<ElementHook>,
}

/// A header cell's props, in named slots so plugins do not collide
/// (upstream `HeaderCellRenderProps`): `before` the label (a selection
/// checkbox), the label `content` (a sort control may wrap it), `after` it
/// (a sort indicator), an `overlay` laid over the cell (a resize handle,
/// never part of the header's name) and content `below` it (inline filters).
#[derive(Default)]
pub struct HeaderCellProps {
    /// Style added to the header cell.
    pub style: StyleRefinement,
    /// Content before the label (a selection checkbox).
    pub before: Vec<AnyElement>,
    /// The label; a sort control may wrap it.
    pub content: Option<AnyElement>,
    /// Content after the label (a sort indicator).
    pub after: Vec<AnyElement>,
    /// Content laid over the cell (a resize handle), never part of the header's name.
    pub overlay: Vec<AnyElement>,
    /// Content below the label (inline filters).
    pub below: Vec<AnyElement>,
    /// Actions the cell's right-click menu offers.
    pub context_menu: Vec<TableContextActions>,
    /// The header's accessible name, when a plugin names it.
    pub aria_label: Option<SharedString>,
    /// Pinned to an edge (sticky columns).
    pub pinned: Option<CellPin>,
    /// Its place among the final columns.
    pub column_index: usize,
    /// Changes to the header cell element.
    pub hooks: Vec<ElementHook>,
}

/// Which edge a pinned cell stays at (upstream `useTableStickyColumns`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinEdge {
    /// The inline start edge.
    Start,
    /// The inline end edge.
    End,
}

/// A pinned cell: it stays at its edge while the table scrolls sideways,
/// over the cells that scroll under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellPin {
    /// The edge it stays at.
    pub edge: PinEdge,
    /// The pinned run's inner edge: it casts the shadow over scrolled
    /// content.
    pub boundary: bool,
}

/// A body row's props: its cells, built (upstream `BodyRowRenderProps`).
#[derive(Default)]
pub struct BodyRowProps {
    /// Style added to the row.
    pub style: StyleRefinement,
    /// The row's cells, built.
    pub children: Vec<AnyElement>,
    /// Rendered right after the row: a detail panel.
    pub after_row: Vec<AnyElement>,
    /// Upstream `aria-rowindex`: the row's 1-based place among all rows, for a windowed table.
    pub aria_row_index: Option<usize>,
    /// What the row plugins publish for its paint (FR21): one resolver
    /// paints it from every plugin's state.
    pub paint: RowPaint,
    /// Upstream `tabIndex`: `Some(true)` makes the row a tab stop,
    /// `Some(false)` focusable but out of the tab order (`-1`), `None`
    /// leaves it unfocusable.
    pub tab_stop: Option<bool>,
    /// Upstream `aria-keyshortcuts`, one token each.
    pub key_shortcuts: Vec<SharedString>,
    /// The one whole-row action (activation, FR17): a primary click on the
    /// row or a non-repeated Enter or Space while the row itself is
    /// focused runs it, after the row's other handlers, unless one called
    /// `window.prevent_default()`. Presses on a nested control never do.
    pub row_action: Option<RowAction>,
    /// Changes to the row element: handlers, attributes, a reveal or a hover card.
    pub hooks: Vec<ElementHook>,
}

/// A row a plugin adds among the product rows (a group's header): one cell
/// across every column. Other plugins' row and cell transforms never see it.
#[derive(Clone)]
pub struct SyntheticRow {
    /// Unique among the synthetic rows (its selector reads `g` and this).
    pub key: SharedString,
    /// Builds the row's props each frame.
    pub render: SyntheticRowFn,
}

/// Builds a synthetic row's props.
pub type SyntheticRowFn =
    Rc<dyn Fn(&TableRenderContext, &mut Window, &mut App) -> SyntheticRowProps>;

/// What a synthetic row renders: its row's style and hooks, and its one
/// cell's style and content.
pub struct SyntheticRowProps {
    /// Style added to the row.
    pub style: StyleRefinement,
    /// Style added to its one cell.
    pub cell_style: StyleRefinement,
    /// The cell's content.
    pub content: AnyElement,
    /// Changes to the row element.
    pub hooks: Vec<ElementHook>,
}

/// One body row of a plan (upstream's render plan): a product row by its
/// index in the data, or a plugin's synthetic row.
#[derive(Clone)]
pub enum PlanRow {
    /// A product row, by its index in the data.
    Product(usize),
    /// A plugin's synthetic row.
    Synthetic(SyntheticRow),
}

/// A whole row's action ([`BodyRowProps::row_action`]).
pub type RowAction = Rc<dyn Fn(&mut Window, &mut App)>;

/// What the row plugins publish for a row's paint (upstream `rowPaint.ts`,
/// FR21): selection's wash wins while the row is selected with
/// `highlight`; otherwise the active row's fill; then hover and the stripe.
/// The active row also carries its inline-start marker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RowPaint {
    /// Selected (`aria-selected`, the theme's `selected` state).
    pub selected: bool,
    /// Selection paints its wash on a selected row (`hasRowHighlight`).
    pub highlight: bool,
    /// The current item (activation: `aria-current`, fill and marker).
    pub active: bool,
}

/// A body cell's props (upstream `BodyCellRenderProps`).
#[derive(Default)]
pub struct BodyCellProps {
    /// Style added to the cell.
    pub style: StyleRefinement,
    /// Actions the cell's right-click menu offers.
    pub context_menu: Vec<TableContextActions>,
    /// Its place among the final columns.
    pub column_index: usize,
    /// The cell renders empty: neither the column's renderer nor the default
    /// one runs (a row a plugin replaces wholesale).
    pub content_suppressed: bool,
    /// Pinned to an edge (sticky columns).
    pub pinned: Option<CellPin>,
    /// Changes to the cell element.
    pub hooks: Vec<ElementHook>,
}

/// The scroll wrapper's props: the container around the table (upstream
/// `ScrollWrapperRenderProps`).
pub struct ScrollWrapperProps {
    /// Style added to the scroll container.
    pub style: StyleRefinement,
    /// Chrome inside the scroll container, before and after the table.
    pub before_table: Vec<AnyElement>,
    /// Chrome inside the scroll container, after the table.
    pub after_table: Vec<AnyElement>,
    /// Changes to the scroll container element.
    pub hooks: Vec<ElementHook>,
    /// Turns the scroll-edge fade off on an edge that marks its overflow another
    /// way (upstream `scrollEdgeFadeOff`): pinned columns' shadows.
    pub fade_off_start: bool,
    /// Turns the scroll-edge fade off on the end edge.
    pub fade_off_end: bool,
}

/// Upstream `scrollWrapper`: builds the container around the table element from the
/// plugins' wrapper props and the table, in place of the table's own scroll region.
pub type ScrollWrapperFn =
    Rc<dyn Fn(ScrollWrapperProps, AnyElement, &mut Window, &mut App) -> AnyElement>;

/// A table plugin (upstream `TablePlugin<T>`): every transform is optional
/// and receives what the plugins before it produced.
#[allow(unused_variables)]
pub trait TablePlugin<T> {
    /// The row model its body transforms keep (`Flat` for one product row
    /// per item). A body transform without one makes the model `Custom`.
    fn row_model(&self) -> Option<RowModel> {
        None
    }

    /// The direction the table lays out in, when the plugin fixes it. Upstream sets a
    /// `dir` attribute on the frame its `transformTableContext` wraps the table in, which
    /// the table's layout inherits; here the table and everything it renders read it.
    /// The first plugin with one decides.
    fn direction(&self) -> Option<rustryx_i18n::Direction> {
        None
    }

    /// Whether it transforms body rows or cells (for the row model).
    fn transforms_body(&self) -> bool {
        false
    }

    /// The body's rows, when it plans them (grouped rows): product rows by
    /// index, with its synthetic rows among them. The first plugin with a
    /// plan decides.
    fn row_plan(&self) -> Option<Rc<[PlanRow]>> {
        None
    }

    /// The whole-row action it claims, if any (FR17): more than one owner
    /// neutralizes activation.
    fn whole_row_owner(&self) -> Option<WholeRowOwner> {
        None
    }

    /// Whether it needs the rows' canonical identity: `id_key` values, with
    /// missing, invalid and duplicate keys reported (FR16).
    fn needs_canonical_identity(&self) -> bool {
        false
    }

    /// What of this plugin's state a body row's drawing depends on, as one number, for a
    /// table that keeps its rows between frames ([`super::KeptRows`]): kept rows are drawn
    /// again when it changes. `None`, the default, says the plugin cannot tell, and such a
    /// table then keeps no rows. A plugin that leaves body rows alone returns `Some(0)`.
    fn rows_revision(&self, cx: &App) -> Option<u64> {
        None
    }

    /// Whether the table's data is loading (upstream `renderState`): an
    /// empty table that loads shows no default empty state.
    fn is_loading(&self, cx: &App) -> Option<bool> {
        None
    }

    /// Whether more rows may come (upstream `renderState.hasMore`).
    fn has_more(&self, cx: &App) -> Option<bool> {
        None
    }

    /// Filters, reorders or adds columns, before any element transform.
    fn transform_columns(
        &self,
        columns: Vec<TableColumn<T>>,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<TableColumn<T>> {
        columns
    }

    /// Changes the table element's props.
    fn transform_table(
        &self,
        props: TableRenderProps,
        window: &mut Window,
        cx: &mut App,
    ) -> TableRenderProps {
        props
    }

    /// Changes the header row's props.
    fn transform_header_row(
        &self,
        props: HeaderRowProps,
        window: &mut Window,
        cx: &mut App,
    ) -> HeaderRowProps {
        props
    }

    /// Changes a header cell's props.
    fn transform_header_cell(
        &self,
        props: HeaderCellProps,
        column: &TableColumn<T>,
        columns: &[TableColumn<T>],
        window: &mut Window,
        cx: &mut App,
    ) -> HeaderCellProps {
        props
    }

    /// Changes a body row's props.
    fn transform_body_row(
        &self,
        props: BodyRowProps,
        item: &TableItem<T>,
        context: &TableRowContext,
        window: &mut Window,
        cx: &mut App,
    ) -> BodyRowProps {
        props
    }

    /// Changes a body cell's props.
    #[allow(clippy::too_many_arguments)]
    fn transform_body_cell(
        &self,
        props: BodyCellProps,
        column: &TableColumn<T>,
        item: &TableItem<T>,
        columns: &[TableColumn<T>],
        context: &TableRowContext,
        window: &mut Window,
        cx: &mut App,
    ) -> BodyCellProps {
        props
    }

    /// Changes the scroll container's props.
    fn transform_scroll_wrapper(
        &self,
        props: ScrollWrapperProps,
        context: &TableRenderContext,
        window: &mut Window,
        cx: &mut App,
    ) -> ScrollWrapperProps {
        props
    }

    /// Wraps the table in providers.
    fn transform_table_context(
        &self,
        child: AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        child
    }
}

/// The canonical sequence of the known plugin names (FR9).
pub const KNOWN_PLUGIN_ORDER: [&str; 5] =
    ["columnSettings", "sort", "tree", "selection", "pagination"];

/// The plugins in pipeline order: the known names in their sequence, then
/// the others as given (FR9).
pub(crate) fn order_plugins<P: Clone>(named: &[(SharedString, P)]) -> Vec<P> {
    let mut out = Vec::with_capacity(named.len());
    for known in KNOWN_PLUGIN_ORDER {
        out.extend(
            named
                .iter()
                .filter(|(n, _)| n.as_ref() == known)
                .map(|(_, p)| p.clone()),
        );
    }
    out.extend(
        named
            .iter()
            .filter(|(n, _)| !KNOWN_PLUGIN_ORDER.contains(&n.as_ref()))
            .map(|(_, p)| p.clone()),
    );
    out
}

/// The row model the plugins admit (upstream `resolveTableAdmission`).
pub(crate) fn admitted_row_model<T>(plugins: &[Rc<dyn TablePlugin<T>>]) -> RowModel {
    let modifier = plugins.iter().find(|p| {
        p.row_model() != Some(RowModel::Flat) && (p.row_model().is_some() || p.transforms_body())
    });
    match modifier {
        None => RowModel::Flat,
        Some(p) => p.row_model().unwrap_or(RowModel::Custom),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fr9_known_names_first_in_their_sequence_then_the_rest_as_given() {
        let named: Vec<(SharedString, &str)> =
            ["mine", "pagination", "sort", "other", "columnSettings"]
                .iter()
                .map(|n| (SharedString::from(*n), *n))
                .collect();
        assert_eq!(
            order_plugins(&named),
            ["columnSettings", "sort", "pagination", "mine", "other"]
        );
    }
}

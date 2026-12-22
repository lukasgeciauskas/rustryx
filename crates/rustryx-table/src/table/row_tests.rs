//! Stage-3 plugins: selection with its state and toolbar, row status, row
//! numbers and activation (the activation contract's FR items), and the
//! row's focus as plugins and row hooks read it.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    App, FocusHandle, Modifiers, ScrollHandle, SharedString, TestAppContext, VisualTestContext,
    Window, div, prelude::*, px,
};

use super::tests::{bounds, host, rows, settle, shown};
use super::*;

type Keys = Rc<RefCell<Vec<SharedString>>>;

fn sorted(keys: &HashSet<SharedString>) -> Vec<SharedString> {
    let mut keys: Vec<SharedString> = keys.iter().cloned().collect();
    keys.sort();
    keys
}

fn id_of(r: &Record) -> String {
    r.value("id").display_text().to_string()
}

fn click(cx: &mut VisualTestContext, selector: &str) {
    let at = bounds(cx, selector).center();
    cx.simulate_click(at, Modifiers::none());
    settle(cx);
}

fn press(cx: &mut VisualTestContext, key: &'static str, held: bool) {
    let keystroke = gpui::Keystroke::parse(key).unwrap();
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: held,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui::KeyUpEvent { keystroke });
    settle(cx);
}

/// A table with its own selection (row "c" locked), the toolbar above.
fn selection_table(
    seen: Keys,
    start: &'static [&'static str],
    selectable: bool,
) -> impl Fn(&mut Window, &mut App) -> gpui::AnyElement {
    move |window, cx| {
        let keys = window.use_keyed_state("keys", cx, |_, _| {
            start
                .iter()
                .map(|k| SharedString::from(*k))
                .collect::<HashSet<_>>()
        });
        let current = keys.read(cx).clone();
        let mut config = SelectionStateConfig::new(rows(), "id")
            .selected_keys(current, move |next, window, cx| {
                keys.update(cx, |k, _| *k = next);
                window.refresh();
            })
            .is_item_enabled(|r: &Record| id_of(r) != "c");
        if !selectable {
            config = config.is_item_selectable(|r: &Record| id_of(r) != "c");
        }
        let sel = use_table_selection_state("sel", config, window, cx);
        *seen.borrow_mut() = sorted(&sel.state.selected_keys);
        div()
            .child(TableSelectionToolbar::new("bar", sel.state.clone()))
            .child(
                Table::new("t")
                    .data(rows())
                    .columns([TableColumn::new("name").header("Name")])
                    .id_key("id")
                    .plugin("selection", sel.plugin),
            )
            .into_any_element()
    }
}

const SEL: &str = SELECTION_COLUMN_KEY;

#[gpui::test]
fn a_row_checkbox_toggles_its_key(cx: &mut TestAppContext) {
    let seen = Keys::default();
    let cx = host(cx, 600., selection_table(seen.clone(), &[], true));
    // The checkbox column comes first, 36 px wide.
    let check = bounds(cx, &format!("t-header-{SEL}"));
    assert!(check.left() < bounds(cx, "t-header-name").left());
    assert_eq!(f32::from(check.size.width), 36.);
    click(cx, &format!("t-cell-sb-{SEL}"));
    assert_eq!(*seen.borrow(), ["b"]);
    click(cx, &format!("t-cell-sb-{SEL}"));
    assert!(seen.borrow().is_empty());
}

#[gpui::test]
fn select_all_takes_the_actionable_rows_and_keeps_frozen_ones(cx: &mut TestAppContext) {
    let seen = Keys::default();
    // "c" is locked (disabled) while selected: frozen.
    let cx = host(cx, 600., selection_table(seen.clone(), &["c"], true));
    click(cx, &format!("t-header-{SEL}"));
    assert_eq!(*seen.borrow(), ["a", "b", "c"]);
    // All selected: the header now deselects, and "c" stays.
    click(cx, &format!("t-header-{SEL}"));
    assert_eq!(*seen.borrow(), ["c"]);
    // A locked row's checkbox never changes.
    click(cx, &format!("t-cell-sc-{SEL}"));
    assert_eq!(*seen.borrow(), ["c"]);
}

#[gpui::test]
fn a_partial_selection_selects_all_from_the_header(cx: &mut TestAppContext) {
    let seen = Keys::default();
    let cx = host(cx, 600., selection_table(seen.clone(), &["a"], true));
    click(cx, &format!("t-header-{SEL}"));
    assert_eq!(*seen.borrow(), ["a", "b"]);
}

#[gpui::test]
fn an_unselectable_row_has_no_checkbox(cx: &mut TestAppContext) {
    let seen = Keys::default();
    let cx = host(cx, 600., selection_table(seen.clone(), &[], false));
    click(cx, &format!("t-cell-sc-{SEL}"));
    assert!(seen.borrow().is_empty());
}

#[gpui::test]
fn the_toolbar_counts_and_clears_the_whole_selection(cx: &mut TestAppContext) {
    let seen = Keys::default();
    let cx = host(cx, 600., selection_table(seen.clone(), &[], true));
    assert!(!shown(cx, "bar-selection-count"), "nothing while empty");
    click(cx, &format!("t-cell-sa-{SEL}"));
    assert!(shown(cx, "bar-selection-count"));
    // Clear takes every key, a frozen one too.
    click(cx, "bar-clear");
    assert!(seen.borrow().is_empty());
    assert!(!shown(cx, "bar-selection-count"));
}

fn row_context(
    key: Option<RowKey>,
    status: IdentityStatus,
    owners: usize,
    cx: &mut App,
) -> TableRowContext {
    TableRowContext {
        key,
        identity_status: status,
        kind: RowKind::Product,
        logical_index: 0,
        logical_row_count: 3,
        header_row_count: 1,
        render: TableRenderContext {
            table: "t".into(),
            block_viewport: false,
            mode: TableMode::Data,
            row_model: RowModel::Flat,
            logical_row_count: 3,
            header_row_count: 1,
            viewport: ScrollHandle::new(),
            viewport_focus: None,
            whole_row_owners: owners,
        },
        focus: cx.focus_handle(),
    }
}

#[gpui::test]
fn fr21_selection_publishes_the_rows_paint(cx: &mut TestAppContext) {
    let cx = host(cx, 100., |_, _| div().into_any_element());
    let data: Rc<[Record]> = rows().into();
    let plugin = |highlight: bool| {
        TableSelection::new(
            |r: &Record| id_of(r) == "b",
            |_, _, _, _| {},
            |_, _, _| {},
            || false,
        )
        .row_highlight(highlight)
    };
    cx.update(|window, cx| {
        let context = row_context(Some("b".into()), IdentityStatus::Valid, 0, cx);
        let item = TableItem::new(data.clone(), 1);
        let on =
            plugin(true).transform_body_row(BodyRowProps::default(), &item, &context, window, cx);
        assert_eq!(
            on.paint,
            RowPaint {
                selected: true,
                highlight: true,
                active: false
            }
        );
        // Without the wash the row stays selected.
        let off =
            plugin(false).transform_body_row(BodyRowProps::default(), &item, &context, window, cx);
        assert!(off.paint.selected && !off.paint.highlight);
        let other = TableItem::new(data.clone(), 0);
        let none =
            plugin(true).transform_body_row(BodyRowProps::default(), &other, &context, window, cx);
        assert!(!none.paint.selected);
    });
}

// ---- Row status and row numbers ---------------------------------------------

#[gpui::test]
fn the_status_gutter_comes_first_and_is_named(cx: &mut TestAppContext) {
    let cx = host(cx, 100., |_, _| div().into_any_element());
    let plugin = use_table_row_status(|r: &Record| {
        (id_of(r) == "a").then(|| TableRowStatus::error("Failed"))
    });
    cx.update(|window, cx| {
        let columns = plugin.transform_columns(vec![TableColumn::new("name")], window, cx);
        assert_eq!(columns[0].key.as_ref(), ROW_STATUS_COLUMN_KEY);
        assert_eq!(columns[0].width, Some(pixel(28.)));
        assert!(!columns[0].resizable);
        let props = HeaderCellProps::default();
        let named = plugin.transform_header_cell(props, &columns[0], &columns, window, cx);
        assert_eq!(named.aria_label.as_deref(), Some("Row status"));
        let props = HeaderCellProps::default();
        let other = plugin.transform_header_cell(props, &columns[1], &columns, window, cx);
        assert_eq!(other.aria_label, None);
    });
    // A semantic status keeps its glyph: an icon is ignored.
    let status = TableRowStatus::success("Done").icon("info");
    assert_eq!(status.label().as_ref(), "Done");
}

#[gpui::test]
fn the_status_column_renders_in_a_table(cx: &mut TestAppContext) {
    let cx = host(cx, 600., |_, _| {
        Table::new("t")
            .data(rows())
            .columns([TableColumn::new("name")])
            .id_key("id")
            .plugin(
                "rowStatus",
                use_table_row_status(|r: &Record| match id_of(r).as_str() {
                    "a" => Some(TableRowStatus::success("Done")),
                    "b" => Some(TableRowStatus::color(TableRowStatusColor::Blue, "Queued")),
                    _ => None,
                }),
            )
            .into_any_element()
    });
    let gutter = bounds(cx, &format!("t-header-{ROW_STATUS_COLUMN_KEY}"));
    assert_eq!(f32::from(gutter.size.width), 28.);
    assert!(gutter.left() < bounds(cx, "t-header-name").left());
}

#[gpui::test]
fn row_numbers_follow_positions_or_the_given_order(cx: &mut TestAppContext) {
    let cx = host(cx, 100., |_, _| div().into_any_element());
    let data: Rc<[Record]> = rows().into();
    // The table shows c, a, b (sorted); the original order is a, b, c.
    let shown_rows: Rc<[Record]> = vec![data[2].clone(), data[0].clone(), data[1].clone()].into();
    cx.update(|window, cx| {
        let by_position = TableRowIndex::<Record>::new();
        let column = TableColumn::new(ROW_INDEX_COLUMN_KEY);
        for i in 0..3 {
            let item = TableItem::new(shown_rows.clone(), i);
            let mut context = row_context(None, IdentityStatus::Valid, 0, cx);
            context.logical_index = i;
            by_position.transform_body_cell(
                BodyCellProps::default(),
                &column,
                &item,
                &[],
                &context,
                window,
                cx,
            );
        }
        let n = |p: &TableRowIndex<Record>, i: usize| {
            p.number_for(&TableItem::new(shown_rows.clone(), i))
        };
        assert_eq!((n(&by_position, 0), n(&by_position, 2)), (Some(1), Some(3)));
        let keyed = TableRowIndex::new().data_keyed(data.clone(), |r: &Record| id_of(r).into());
        assert_eq!((n(&keyed, 0), n(&keyed, 1)), (Some(3), Some(1)));
        let equal = TableRowIndex::new().data(data.clone()).start_from(0);
        assert_eq!((n(&equal, 0), n(&equal, 2)), (Some(2), Some(1)));
        // The same data: each row is its own item.
        let same = TableRowIndex::new().data(shown_rows.clone());
        assert_eq!(n(&same, 0), Some(1));
    });
    let index = TableRowIndex::<Record>::new();
    cx.update(|window, cx| {
        let columns = index.transform_columns(vec![TableColumn::new("name")], window, cx);
        assert_eq!(columns[0].width, Some(pixel(48.)));
        assert_eq!(columns[0].align, Some(TableColumnAlign::End));
        assert_eq!(columns[0].header_text().as_deref(), Some("#"));
    });
}

// ---- Activation -------------------------------------------------------------

type Activations = Rc<RefCell<Vec<RowKey>>>;

/// A plugin that claims the whole row too, or cancels the row's press.
struct Other {
    owner: bool,
    cancel: bool,
}

impl TablePlugin<Record> for Other {
    fn whole_row_owner(&self) -> Option<WholeRowOwner> {
        self.owner.then_some(WholeRowOwner::Expansion)
    }

    fn transform_body_row(
        &self,
        mut props: BodyRowProps,
        _: &TableItem<Record>,
        _: &TableRowContext,
        _: &mut Window,
        _: &mut App,
    ) -> BodyRowProps {
        if self.cancel {
            props.hooks.push(Box::new(|row| {
                row.on_click(|_, window, _| window.prevent_default())
                    .on_key_down(|_, window, _| window.prevent_default())
            }));
        }
        props
    }
}

fn activation_table(
    log: Activations,
    id_key: bool,
    other: Option<(bool, bool)>,
) -> impl Fn(&mut Window, &mut App) -> gpui::AnyElement {
    move |_, _| {
        let log = log.clone();
        let mut table = Table::new("t")
            .data(rows())
            .columns([TableColumn::new("name")])
            .plugin(
                "selection",
                TableSelection::new(|_: &Record| false, |_, _, _, _| {}, |_, _, _| {}, || false),
            )
            .plugin(
                "activation",
                TableActivation::new(Some("b"), move |_: &Record, key, _, _| {
                    log.borrow_mut().push(key.clone())
                })
                .is_item_activatable(|r: &Record| id_of(r) != "c"),
            );
        if id_key {
            table = table.id_key("id");
        }
        if let Some((owner, cancel)) = other {
            table = table.plugin("other", Other { owner, cancel });
        }
        table.into_any_element()
    }
}

#[gpui::test]
fn fr3_the_active_row_shows_its_marker(cx: &mut TestAppContext) {
    let log = Activations::default();
    let cx = host(cx, 600., activation_table(log, true, None));
    assert!(shown(cx, "t-row-sb-active"));
    assert!(!shown(cx, "t-row-sa-active") && !shown(cx, "t-row-sc-active"));
}

#[gpui::test]
fn fr5_a_click_activates_with_the_rows_key(cx: &mut TestAppContext) {
    let log = Activations::default();
    let cx = host(cx, 600., activation_table(log.clone(), true, None));
    click(cx, "t-cell-sa-name");
    assert_eq!(*log.borrow(), [RowKey::from("a")]);
    // FR4: an ineligible row never activates.
    click(cx, "t-cell-sc-name");
    assert_eq!(log.borrow().len(), 1);
}

#[gpui::test]
fn fr6_a_nested_control_never_activates_its_row(cx: &mut TestAppContext) {
    let log = Activations::default();
    let cx = host(cx, 600., activation_table(log.clone(), true, None));
    click(cx, &format!("t-cell-sa-{SEL}"));
    assert!(log.borrow().is_empty());
}

#[gpui::test]
fn fr5_fr8_enter_and_space_on_the_focused_row_activate_once(cx: &mut TestAppContext) {
    let log = Activations::default();
    let cx = host(cx, 600., activation_table(log.clone(), true, None));
    // Focus the row with a click, then use the keyboard.
    click(cx, "t-cell-sb-name");
    log.borrow_mut().clear();
    press(cx, "enter", false);
    assert_eq!(*log.borrow(), [RowKey::from("b")]);
    // A repeated key never activates.
    press(cx, "enter", true);
    press(cx, "space", true);
    assert_eq!(log.borrow().len(), 1);
    press(cx, "space", false);
    assert_eq!(log.borrow().len(), 2);
    // Tab moves into the row's checkbox: Enter there never activates the row.
    cx.simulate_keystrokes("tab");
    settle(cx);
    press(cx, "enter", false);
    assert_eq!(log.borrow().len(), 2);
}

#[gpui::test]
fn fr5_an_earlier_handlers_prevent_default_cancels(cx: &mut TestAppContext) {
    let log = Activations::default();
    let cx = host(
        cx,
        600.,
        activation_table(log.clone(), true, Some((false, true))),
    );
    click(cx, "t-cell-sa-name");
    press(cx, "enter", false);
    assert!(log.borrow().is_empty());
}

#[gpui::test]
fn fr2_without_a_canonical_identity_activation_is_inert(cx: &mut TestAppContext) {
    let log = Activations::default();
    let cx = host(cx, 600., activation_table(log.clone(), false, None));
    click(cx, "t-cell-i0-name");
    assert!(log.borrow().is_empty());
    assert!(!shown(cx, "t-row-i1-active"));
}

#[gpui::test]
fn fr9_a_second_whole_row_owner_neutralizes_it(cx: &mut TestAppContext) {
    let log = Activations::default();
    let cx = host(
        cx,
        600.,
        activation_table(log.clone(), true, Some((true, false))),
    );
    click(cx, "t-cell-sa-name");
    assert!(log.borrow().is_empty());
    assert!(!shown(cx, "t-row-sb-active"));
}

#[gpui::test]
fn fr2_keys_compare_strictly(cx: &mut TestAppContext) {
    let cx = host(cx, 100., |_, _| div().into_any_element());
    let data: Rc<[Record]> = rows().into();
    let plugin = TableActivation::new(Some(RowKey::Number(1)), |_: &Record, _, _, _| {});
    cx.update(|window, cx| {
        let item = TableItem::new(data.clone(), 0);
        // A text key "1" is not the number 1.
        let context = row_context(Some("1".into()), IdentityStatus::Valid, 1, cx);
        let props = plugin.transform_body_row(BodyRowProps::default(), &item, &context, window, cx);
        assert!(!props.paint.active);
        assert!(props.row_action.is_some() && props.tab_stop == Some(true));
        assert_eq!(props.key_shortcuts, ["Enter", "Space"]);
        let context = row_context(Some(RowKey::Number(1)), IdentityStatus::Valid, 1, cx);
        // An earlier `tab_stop(false)` survives (FR7).
        let earlier = BodyRowProps {
            tab_stop: Some(false),
            key_shortcuts: vec!["Enter".into()],
            ..BodyRowProps::default()
        };
        let props = plugin.transform_body_row(earlier, &item, &context, window, cx);
        assert!(props.paint.active);
        assert_eq!(props.tab_stop, Some(false));
        assert_eq!(props.key_shortcuts, ["Enter", "Space"]);
        // A duplicate key is inert.
        let context = row_context(Some(RowKey::Number(1)), IdentityStatus::Duplicate, 1, cx);
        let props = plugin.transform_body_row(BodyRowProps::default(), &item, &context, window, cx);
        assert!(!props.paint.active && props.row_action.is_none());
    });
}

// ---- Row focus --------------------------------------------------------------

type RowHandles = Rc<RefCell<HashMap<String, FocusHandle>>>;
type CellReads = Rc<RefCell<HashMap<String, bool>>>;

/// Reads each row's focus in its transforms: the cell transform records
/// whether focus is in the row, and a row hook reveals `within-<key>` while
/// it is and `focused-<key>` while the row itself has it.
struct FocusProbe {
    /// Rows are tab stops (upstream `tabIndex: 0`), else they take no focus.
    tab_stop: bool,
    handles: RowHandles,
    cells: CellReads,
}

impl TablePlugin<Record> for FocusProbe {
    fn transform_body_cell(
        &self,
        props: BodyCellProps,
        _: &TableColumn<Record>,
        item: &TableItem<Record>,
        _: &[TableColumn<Record>],
        context: &TableRowContext,
        window: &mut Window,
        cx: &mut App,
    ) -> BodyCellProps {
        let key = id_of(&item.data()[item.index()]);
        self.cells
            .borrow_mut()
            .insert(key, context.is_focus_within(window, cx));
        props
    }

    fn transform_body_row(
        &self,
        mut props: BodyRowProps,
        item: &TableItem<Record>,
        context: &TableRowContext,
        window: &mut Window,
        cx: &mut App,
    ) -> BodyRowProps {
        let key = id_of(&item.data()[item.index()]);
        self.handles
            .borrow_mut()
            .insert(key.clone(), context.focus.clone());
        if self.tab_stop {
            props.tab_stop = Some(true);
        }
        let within = context.is_focus_within(window, cx);
        let focused = context.is_focused(window);
        props.hooks.push(Box::new(move |row| {
            let marker = |name: String| {
                div()
                    .debug_selector(move || name.clone())
                    .absolute()
                    .size(px(1.))
            };
            row.when(within, |row| row.child(marker(format!("within-{key}"))))
                .when(focused, |row| row.child(marker(format!("focused-{key}"))))
        }));
        props
    }
}

/// A focusable control outside the table, and a table whose `go` column
/// holds a focusable control in every row (each control's handle goes into
/// `handles` under its id).
fn focus_table(
    tab_stop: bool,
    handles: RowHandles,
    cells: CellReads,
) -> impl Fn(&mut Window, &mut App) -> gpui::AnyElement {
    move |window, cx| {
        let controls = handles.clone();
        let control = move |id: String, window: &mut Window, cx: &mut App| {
            let handle = window
                .use_keyed_state(SharedString::from(format!("{id}-focus")), cx, |_, cx| {
                    cx.focus_handle().tab_stop(true)
                })
                .read(cx)
                .clone();
            controls.borrow_mut().insert(id.clone(), handle.clone());
            div()
                .id(SharedString::from(id.clone()))
                .debug_selector(move || id.clone())
                .track_focus(&handle)
                .w(px(40.))
                .h(px(20.))
                .child("Go")
                .into_any_element()
        };
        let outside = control.clone()("outside".into(), window, cx);
        div()
            .child(outside)
            .child(
                Table::new("t")
                    .data(rows())
                    .columns([
                        TableColumn::new("name"),
                        TableColumn::new("go").render_cell(move |r: &Record, window, cx| {
                            control(format!("go-{}", id_of(r)), window, cx)
                        }),
                    ])
                    .id_key("id")
                    .plugin(
                        "probe",
                        FocusProbe {
                            tab_stop,
                            handles: handles.clone(),
                            cells: cells.clone(),
                        },
                    ),
            )
            .into_any_element()
    }
}

fn within(cx: &mut VisualTestContext) -> Vec<&'static str> {
    ["a", "b", "c"]
        .into_iter()
        .filter(|k| shown(cx, &format!("within-{k}")))
        .collect()
}

fn cells_within(cells: &CellReads) -> Vec<String> {
    let mut keys: Vec<String> = cells
        .borrow()
        .iter()
        .filter(|(_, within)| **within)
        .map(|(k, _)| k.clone())
        .collect();
    keys.sort();
    keys
}

#[gpui::test]
fn a_row_hook_sees_the_rows_focus_and_focus_inside_it(cx: &mut TestAppContext) {
    let (handles, cells) = (RowHandles::default(), CellReads::default());
    let cx = host(cx, 600., focus_table(true, handles.clone(), cells.clone()));
    assert!(within(cx).is_empty());
    // The row itself: its handle is the one the row tracks.
    let b = handles.borrow()["b"].clone();
    cx.update(|window, cx| window.focus(&b, cx));
    settle(cx);
    assert_eq!(within(cx), ["b"]);
    assert!(shown(cx, "focused-b"));
    assert_eq!(cells_within(&cells), ["b"], "cell transforms see it too");
    // A press on the row's cell focuses the row (a tab stop).
    click(cx, "t-cell-sa-name");
    assert_eq!(within(cx), ["a"]);
    assert!(shown(cx, "focused-a") && !shown(cx, "focused-b"));
    // A control inside the row: focus within, not on, the row.
    click(cx, "go-c");
    assert_eq!(within(cx), ["c"]);
    assert!(!shown(cx, "focused-c"));
    assert_eq!(cells_within(&cells), ["c"]);
    // Focus leaves the table: no row sees it.
    click(cx, "outside");
    assert!(within(cx).is_empty());
    assert!(cells_within(&cells).is_empty());
}

#[gpui::test]
fn a_row_that_takes_no_focus_still_sees_focus_inside_it(cx: &mut TestAppContext) {
    let (handles, cells) = (RowHandles::default(), CellReads::default());
    let cx = host(cx, 600., focus_table(false, handles.clone(), cells.clone()));
    // A press on the row itself moves focus out of the outside control, to the
    // table's region, never to the row.
    click(cx, "outside");
    let outside = handles.borrow()["outside"].clone();
    assert!(cx.update(|window, _| outside.is_focused(window)));
    click(cx, "t-cell-sb-name");
    let b = handles.borrow()["b"].clone();
    assert!(cx.update(|window, cx| {
        !outside.is_focused(window)
            && !b.contains_focused(window, cx)
            && window.focused(cx).is_some()
    }));
    assert!(within(cx).is_empty());
    // A control inside it is focus within the row.
    click(cx, "go-b");
    assert_eq!(within(cx), ["b"]);
    assert!(!shown(cx, "focused-b"));
    assert_eq!(cells_within(&cells), ["b"]);
    // Focus leaves.
    click(cx, "outside");
    assert!(within(cx).is_empty());
    assert!(cells_within(&cells).is_empty());
}

/// A row menu's button that starts its cell, in rows that activate: a press on it opens
/// the menu and never reaches the row, whatever the theme's cell padding.
#[gpui::test]
fn fr6_a_button_at_its_cells_edge_never_activates_its_row(cx: &mut TestAppContext) {
    use rustryx_components_core::overlay::{DropdownMenu, MenuItem};
    use rustryx_theme::{Declaration, StyleProp, Theme, material};
    for start in [0., 1., 8.] {
        let log = Activations::default();
        let seen = log.clone();
        let cx = host(&mut *cx, 600., move |_, _| {
            let log = log.clone();
            Table::new("t")
                .data(rows())
                .id_key("id")
                .hover(true)
                .columns([
                    TableColumn::new("name"),
                    TableColumn::new("more")
                        .header("")
                        .width(pixel(48.))
                        .fixed_height()
                        .render_cell(|r: &Record, _, _| {
                            DropdownMenu::new(gpui::ElementId::Name(
                                format!("menu-{}", id_of(r)).into(),
                            ))
                            .button_label("More")
                            .icon_only(true)
                            .button_size(rustryx_primitives::ElementSize::Sm)
                            .entry(MenuItem::new("open", "Open"))
                            .into_any_element()
                        }),
                ])
                .plugin(
                    "activation",
                    TableActivation::new(None::<&str>, move |_: &Record, key, _, _| {
                        log.borrow_mut().push(key.clone())
                    }),
                )
                .into_any_element()
        });
        let padding =
            Declaration::Style(StyleProp::PaddingInline(px(start).into(), px(14.).into()));
        cx.update(|window, cx| {
            let rules = material::rules(&["table-cell", "table-header-cell"], &[padding]);
            rustryx_theme::set_theme(Theme::default().with_rules(rules), cx);
            window.refresh();
        });
        settle(cx);
        let cell = bounds(cx, "t-cell-sa-more");
        for x in [1., 5., 14., 26.] {
            let at = gpui::point(cell.left() + px(start + x), cell.center().y);
            cx.simulate_click(at, Modifiers::none());
            settle(cx);
            assert!(
                seen.borrow().is_empty(),
                "padding {start}, {x} px into the button"
            );
            cx.simulate_keystrokes("escape");
            settle(cx);
        }
    }
}

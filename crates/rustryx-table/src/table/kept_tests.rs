//! Kept rows (`Table::keep_rows`, not upstream): a row is drawn again when its record, its
//! place or what the table says its rows depend on changes, and not otherwise.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    Context, Entity, IntoElement, ParentElement, Render, Styled, TestAppContext, VisualTestContext,
    Window, div, px,
};

use super::*;

#[derive(Clone, Debug, PartialEq)]
struct Quote {
    id: u32,
    price: u32,
}

impl TableRecord for Quote {
    fn value(&self, key: &str) -> TableValue {
        match key {
            "id" => format!("q{}", self.id).into(),
            "price" => i64::from(self.price).into(),
            _ => TableValue::Null,
        }
    }
}

type Draws = Rc<RefCell<HashMap<u32, usize>>>;

/// A view that shows quotes in a windowed table whose price cells count their draws.
struct Board {
    quotes: Rc<[Quote]>,
    draws: Draws,
    kept: Option<u64>,
    active: Option<&'static str>,
    pinned: bool,
}

impl Render for Board {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let draws = self.draws.clone();
        let mut table = Table::new("t")
            .data(self.quotes.clone())
            .columns([
                TableColumn::new("id"),
                TableColumn::new("price")
                    .fixed_height()
                    .render_cell(move |quote: &Quote, _, _| {
                        *draws.borrow_mut().entry(quote.id).or_default() += 1;
                        div().child(quote.price.to_string()).into_any_element()
                    }),
            ])
            .id_key("id")
            .virtualization(use_table_rows_virtualization(40., 400.));
        if let Some(revision) = self.kept {
            table = table.keep_rows(KeptRows::by_eq().revision(revision));
        }
        if let Some(active) = self.active {
            table = table.plugin(
                "activation",
                TableActivation::new(Some(active), |_: &Quote, _, _, _| {}),
            );
        }
        if self.pinned {
            // A plugin that does not say what its rows depend on.
            table = table.plugin("sticky", TableStickyColumns::new().start_keys(["id"]));
        }
        div().w(px(600.)).h(px(400.)).child(table)
    }
}

fn quotes(count: u32) -> Rc<[Quote]> {
    (0..count)
        .map(|id| Quote {
            id,
            price: 100 + id,
        })
        .collect()
}

fn board(
    cx: &mut TestAppContext,
    kept: Option<u64>,
) -> (Entity<Board>, Draws, &mut VisualTestContext) {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
    });
    let draws = Draws::default();
    let (view, cx) = cx.add_window_view({
        let draws = draws.clone();
        move |_, _| Board {
            quotes: quotes(200),
            draws,
            kept,
            active: None,
            pinned: false,
        }
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    // The first frames measure the rows' pitch; draw until nothing changes.
    for _ in 0..3 {
        redraw(&view, cx, |_| {});
    }
    (view, draws, cx)
}

/// Changes the board and draws it, as an answer from a backend would: a notify, not a
/// refresh of the window.
fn redraw(view: &Entity<Board>, cx: &mut VisualTestContext, change: impl FnOnce(&mut Board)) {
    view.update(cx, |board, cx| {
        change(board);
        cx.notify();
    });
    cx.run_until_parked();
}

/// The rows drawn since `before`, by quote.
fn drawn_since(draws: &Draws, before: &HashMap<u32, usize>) -> Vec<u32> {
    let mut ids: Vec<u32> = draws
        .borrow()
        .iter()
        .filter(|(id, count)| before.get(id).copied().unwrap_or(0) != **count)
        .map(|(id, _)| *id)
        .collect();
    ids.sort();
    ids
}

fn with_price(quotes: &Rc<[Quote]>, id: u32, price: u32) -> Rc<[Quote]> {
    quotes
        .iter()
        .map(|quote| Quote {
            price: if quote.id == id { price } else { quote.price },
            ..quote.clone()
        })
        .collect()
}

#[gpui::test]
fn without_kept_rows_every_row_in_view_is_drawn_each_time(cx: &mut TestAppContext) {
    let (view, draws, cx) = board(cx, None);
    let before = draws.borrow().clone();
    redraw(&view, cx, |_| {});
    let drawn = drawn_since(&draws, &before);
    assert!(drawn.len() >= 10, "{drawn:?}");
    assert!(drawn.contains(&0) && drawn.contains(&5));
}

#[gpui::test]
fn a_kept_row_is_drawn_again_when_its_record_changes_and_not_otherwise(cx: &mut TestAppContext) {
    let (view, draws, cx) = board(cx, Some(0));
    assert!(draws.borrow().get(&0).copied().unwrap_or(0) >= 1, "it drew");

    // The same rows again, as a new slice: nothing is drawn.
    let before = draws.borrow().clone();
    redraw(&view, cx, |board| board.quotes = quotes(200));
    assert_eq!(drawn_since(&draws, &before), Vec::<u32>::new());

    // One price moves: that row, and no other.
    let before = draws.borrow().clone();
    redraw(&view, cx, |board| {
        board.quotes = with_price(&board.quotes, 3, 999)
    });
    assert_eq!(drawn_since(&draws, &before), [3]);
    assert_eq!(draws.borrow()[&3], before[&3] + 1, "once");

    // And it is kept again from that frame.
    let before = draws.borrow().clone();
    redraw(&view, cx, |_| {});
    assert_eq!(drawn_since(&draws, &before), Vec::<u32>::new());
}

#[gpui::test]
fn a_kept_row_is_drawn_again_when_its_place_changes(cx: &mut TestAppContext) {
    let (view, draws, cx) = board(cx, Some(0));
    let before = draws.borrow().clone();
    // The second and third rows change places.
    redraw(&view, cx, |board| {
        let mut rows = board.quotes.to_vec();
        rows.swap(1, 2);
        board.quotes = rows.into();
    });
    assert_eq!(drawn_since(&draws, &before), [1, 2]);

    // A row removed above: every row below it moved.
    let before = draws.borrow().clone();
    redraw(&view, cx, |board| {
        board.quotes = board.quotes.iter().skip(1).cloned().collect();
    });
    let drawn = drawn_since(&draws, &before);
    assert!(drawn.len() >= 10 && drawn.contains(&5), "{drawn:?}");
}

#[gpui::test]
fn the_tables_revision_draws_every_kept_row_again(cx: &mut TestAppContext) {
    let (view, draws, cx) = board(cx, Some(0));
    let before = draws.borrow().clone();
    redraw(&view, cx, |board| board.kept = Some(1));
    let drawn = drawn_since(&draws, &before);
    assert!(drawn.len() >= 10 && drawn.contains(&0), "{drawn:?}");
}

#[gpui::test]
fn a_plugins_row_state_draws_kept_rows_again(cx: &mut TestAppContext) {
    let (view, draws, cx) = board(cx, Some(0));
    redraw(&view, cx, |board| board.active = Some("q2"));
    // Settled with an active row: nothing more is drawn.
    let before = draws.borrow().clone();
    redraw(&view, cx, |_| {});
    assert_eq!(drawn_since(&draws, &before), Vec::<u32>::new());
    // Another row becomes the active one.
    let before = draws.borrow().clone();
    redraw(&view, cx, |board| board.active = Some("q4"));
    let drawn = drawn_since(&draws, &before);
    assert!(drawn.contains(&2) && drawn.contains(&4), "{drawn:?}");
}

#[gpui::test]
fn a_plugin_that_cannot_say_keeps_no_rows(cx: &mut TestAppContext) {
    let (view, draws, cx) = board(cx, Some(0));
    redraw(&view, cx, |board| board.pinned = true);
    let before = draws.borrow().clone();
    redraw(&view, cx, |_| {});
    let drawn = drawn_since(&draws, &before);
    assert!(
        drawn.len() >= 10,
        "every row is drawn, as without kept rows: {drawn:?}"
    );
}

#[gpui::test]
fn scrolling_brings_kept_rows_in_with_their_records(cx: &mut TestAppContext) {
    let (view, draws, cx) = board(cx, Some(0));
    assert!(!draws.borrow().contains_key(&150));
    let at = super::tests::bounds(cx, "t-row-sq3").center();
    cx.simulate_event(gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-6000.))),
        modifiers: gpui::Modifiers::none(),
        ..Default::default()
    });
    cx.run_until_parked();
    redraw(&view, cx, |_| {});
    assert!(
        draws.borrow().contains_key(&150),
        "the rows scrolled to are drawn"
    );
    assert!(super::tests::shown(cx, "t-row-sq150"));
}

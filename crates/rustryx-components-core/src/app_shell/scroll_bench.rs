//! The scroll bench (Rustryx's own, for LAM ASM's 100× run, attempt 15; `docs/perf/100x`):
//! an AppShell around a page as dense as LAM ASM's MT5 Stats › Historical (six stat cards and a
//! 160-row, eight-column table whose rows take the pointer), scrolled as LAM ASM's
//! `perf.mjs --suite scroll` scrolls: wheel steps, then a fling down and back. It times every
//! scroll frame (the event and the frame it draws) and counts how often the page was built.
//!
//! Two pages: drawn inline in the root view's render, as LAM ASM draws its pages, and as a kept
//! view (fork patch R68) inside AppShell's scroll area. `cargo test -p rustryx-components --lib
//! app_shell::scroll_bench -- --ignored --nocapture` prints the numbers; the test that is not
//! ignored holds what the bench relies on.
//!
//! The push bench (LAM ASM's Overview, fork patch R84): the page kept and drawn again on every
//! push, a push moving one stat card's figure, its cards and table drawn in its render or as kept
//! sections (`push_bench`, `push_bench_sections`); it counts how often the table was built.

use std::cell::Cell;
use std::rc::Rc;
use web_time::Instant;

use gpui::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement, IntoElement, Modifiers,
    ParentElement, Render, ScrollDelta, ScrollEvent, StatefulInteractiveElement as _, Styled,
    TestAppContext, TouchPhase, VisualTestContext, Window, div, point, px, rgb, size,
};

use gpui::prelude::FluentBuilder as _;

use super::*;
use crate::overlay::{CommandPalette, Dialog};
use crate::search::{SearchItem, static_source};
use crate::side_nav::{SideNav, SideNavItem};
use crate::top_nav::{TopNav, TopNavItem};

/// The page: stat cards and a table, each row a hoverable, clickable box of eight cells.
fn dense(builds: &Cell<usize>) -> AnyElement {
    builds.set(builds.get() + 1);
    let card = |i: usize| {
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .p(px(12.))
            .w(px(180.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(0x3a3a3a))
            .bg(rgb(0x1e1e1e))
            .child(format!("Metric {i}"))
            .child(format!("{:.2}", 1234.5678 * i as f64))
            .child(format!("+{:.1}% this month", 0.7 * i as f64))
    };
    let row = |r: usize| {
        div()
            .id(("bench-row", r))
            .flex()
            .flex_row()
            .h(px(32.))
            .items_center()
            .border_b_1()
            .border_color(rgb(0x2a2a2a))
            .when(r % 2 == 1, |el| el.bg(rgb(0x181818)))
            .hover(|s| s.bg(rgb(0x262626)))
            .on_click(|_, _, _| {})
            .children((0..8).map(move |c| {
                div().w(px(120.)).px(px(8.)).child(match c {
                    0 => format!("2026-12-{:02} 10:{:02}", r % 28 + 1, r % 60),
                    1 => format!("EURUSD #{r}"),
                    2 => (if r.is_multiple_of(3) { "Sell" } else { "Buy" }).to_string(),
                    _ => format!("{:.2}", (r * 31 + c * 7) as f64 / 3.0),
                })
            }))
    };
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .p(px(16.))
        .text_color(rgb(0xe0e0e0))
        .child(
            div()
                .flex()
                .flex_row()
                .gap(px(12.))
                .children((1..=6).map(card)),
        )
        .child(div().flex().flex_col().children((0..160).map(row)))
        .into_any_element()
}

/// The page as a kept view.
struct Page {
    builds: Rc<Cell<usize>>,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        dense(&self.builds)
    }
}

/// The root view: AppShell, its navs, and the page, inline or kept.
struct Bench {
    page: Option<Entity<Page>>,
    builds: Rc<Cell<usize>>,
    /// LAM ASM's frame also draws its closed overlays on every frame: two CommandPalettes (the
    /// command palette and the account switcher, their items built each frame) and a Dialog
    /// (the shortcuts, its rows built each frame).
    overlays: bool,
}

/// The palette's items, built every frame as LAM ASM builds its palettes'.
fn palette_items() -> Vec<SearchItem> {
    (0..40)
        .map(|i| SearchItem::new(format!("item-{i}"), format!("Go to page {i}")).group("Pages"))
        .collect()
}

/// LAM ASM's closed overlays (`Bench::overlays`).
fn closed_overlays() -> impl Iterator<Item = AnyElement> {
    [
        CommandPalette::new("bench-palette", false, static_source(palette_items()))
            .into_any_element(),
        CommandPalette::new("bench-switcher", false, static_source(palette_items()))
            .into_any_element(),
        Dialog::new("bench-shortcuts", false)
            .child(div().flex().flex_col().children((0..30).map(|i| {
                div()
                    .flex()
                    .justify_between()
                    .child(format!("Shortcut {i}"))
                    .child(format!("Ctrl+{i}"))
            })))
            .into_any_element(),
    ]
    .into_iter()
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let content = match &self.page {
            Some(page) => page.clone().kept().into_any_element(),
            None => dense(&self.builds),
        };
        div()
            .size_full()
            .children(self.overlays.then(closed_overlays).into_iter().flatten())
            .child(
                AppShell::new("bench")
                    .top_nav_beside_side_nav(true)
                    .top_nav(|| TopNav::new("top").start_content(TopNavItem::new("docs", "Docs")))
                    .side_nav(|| {
                        SideNav::new("nav")
                            .child(SideNavItem::new("home", "Home"))
                            .child(SideNavItem::new("stats", "MT5 Stats"))
                    })
                    .child(
                        div()
                            .id("bench-page")
                            .debug_selector(|| "bench-page".into())
                            .child(content),
                    ),
            )
    }
}

fn open(cx: &mut TestAppContext, kept: bool) -> (&mut VisualTestContext, Rc<Cell<usize>>) {
    open_with(cx, kept, false)
}

/// `moved_reuse`: fork patch R75's switch (a kept view moved by a scroll replays its last
/// frame moved).
fn open_with(
    cx: &mut TestAppContext,
    kept: bool,
    moved_reuse: bool,
) -> (&mut VisualTestContext, Rc<Cell<usize>>) {
    open_shell(cx, kept, moved_reuse, false)
}

/// `overlays`: LAM ASM's closed overlays drawn on every frame too (`Bench::overlays`).
fn open_shell(
    cx: &mut TestAppContext,
    kept: bool,
    moved_reuse: bool,
    overlays: bool,
) -> (&mut VisualTestContext, Rc<Cell<usize>>) {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
    });
    let builds = Rc::new(Cell::new(0));
    let (_, cx) = cx.add_window_view({
        let builds = builds.clone();
        move |_, cx| Bench {
            page: kept.then(|| {
                let builds = builds.clone();
                cx.new(|_| Page { builds })
            }),
            builds,
            overlays,
        }
    });
    cx.update(|window, _| window.set_moved_view_reuse(moved_reuse));
    cx.simulate_resize(size(px(1440.), px(900.)));
    cx.run_until_parked();
    (cx, builds)
}

/// One wheel step over the main region and the frame it draws: its time in ms.
fn step(cx: &mut VisualTestContext, dy: f32) -> f64 {
    let at = point(px(800.), px(500.));
    let start = Instant::now();
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
        ..Default::default()
    });
    cx.run_until_parked();
    start.elapsed().as_secs_f64() * 1000.
}

/// Wheel steps of 40 px down, then a fling of 2,400 px down and back in 48 px steps, as
/// `perf.mjs --suite scroll` does: each frame's time and the page's builds over them.
fn scroll(cx: &mut VisualTestContext, builds: &Cell<usize>) -> (Vec<f64>, usize) {
    // Warm: the first frames shape the page's text.
    for _ in 0..3 {
        step(cx, -40.);
        step(cx, 40.);
    }
    let before = builds.get();
    let mut frames = Vec::new();
    for _ in 0..30 {
        frames.push(step(cx, -40.));
    }
    for _ in 0..50 {
        frames.push(step(cx, -48.));
    }
    for _ in 0..50 {
        frames.push(step(cx, 48.));
    }
    (frames, builds.get() - before)
}

fn quantile(frames: &[f64], q: f64) -> f64 {
    let mut sorted = frames.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted[((sorted.len() - 1) as f64 * q).round() as usize]
}

fn report(name: &str, frames: &[f64], builds: usize) {
    println!(
        "scroll-bench {name}: {} frames, p50 {:.2} ms, p95 {:.2} ms, max {:.2} ms, page built {builds} times",
        frames.len(),
        quantile(frames, 0.5),
        quantile(frames, 0.95),
        quantile(frames, 1.0),
    );
}

/// What the bench relies on: a wheel step scrolls AppShell's main region, and the page drawn
/// inline is built again on every scroll frame (the cost the kept page and fork patch R75
/// remove).
#[gpui::test]
fn a_scroll_step_scrolls_the_main_region_and_builds_an_inline_page(cx: &mut TestAppContext) {
    let (cx, builds) = open(cx, false);
    // The first step leaves the start (the area's state changes, a frame more).
    step(cx, -40.);
    let top = cx.debug_bounds("bench-page").map(|b| b.top());
    let before = builds.get();
    step(cx, -40.);
    let moved = cx.debug_bounds("bench-page").map(|b| b.top());
    assert!(
        matches!((top, moved), (Some(a), Some(b)) if b < a),
        "the page moved up: {top:?} -> {moved:?}"
    );
    assert_eq!(builds.get(), before + 1, "built again for the scroll frame");
}

/// The bench itself: `--ignored --nocapture`.
#[gpui::test]
#[ignore]
fn scroll_bench(cx: &mut TestAppContext) {
    let (cx, builds) = open(cx, false);
    let (frames, built) = scroll(cx, &builds);
    report("inline page", &frames, built);
}

/// The bench with the page as a kept view: `--ignored --nocapture`.
#[gpui::test]
#[ignore]
fn scroll_bench_kept(cx: &mut TestAppContext) {
    let (cx, builds) = open(cx, true);
    let (frames, built) = scroll(cx, &builds);
    report("kept page", &frames, built);
}

/// The bench with the page as a kept view replayed moved (fork patch R75):
/// `--ignored --nocapture`.
#[gpui::test]
#[ignore]
fn scroll_bench_kept_moved(cx: &mut TestAppContext) {
    let (cx, builds) = open_with(cx, true, true);
    let (frames, built) = scroll(cx, &builds);
    report("kept page, moved replays (R75)", &frames, built);
}

/// The bench as LAM ASM draws its frame today: the page kept and replayed moved (R75), and the
/// frame's closed overlays drawn on every frame (two CommandPalettes and a Dialog):
/// `--ignored --nocapture`. Against `scroll_bench_kept_moved`, what the closed overlays cost.
#[gpui::test]
#[ignore]
fn scroll_bench_kept_moved_overlays(cx: &mut TestAppContext) {
    let (cx, builds) = open_shell(cx, true, true, true);
    let (frames, built) = scroll(cx, &builds);
    report(
        "kept page, moved replays (R75), closed overlays",
        &frames,
        built,
    );
}

/// Fork patch R75 on the bench's page: a kept page that a scroll moves is replayed, not built
/// again, until the scroll passes what it painted (the main region's height again above and
/// below), and the page still scrolls.
#[gpui::test]
fn a_kept_page_moved_by_a_scroll_is_replayed_with_moved_reuse(cx: &mut TestAppContext) {
    let (cx, builds) = open_with(cx, true, true);
    // The first step draws it under the wider area; the next ones replay it.
    step(cx, -40.);
    let before = builds.get();
    let top = cx.debug_bounds("bench-page").map(|b| b.top());
    for _ in 0..5 {
        step(cx, -40.);
    }
    assert_eq!(builds.get(), before, "replayed, not built");
    let moved = cx.debug_bounds("bench-page").map(|b| b.top());
    assert!(
        matches!((top, moved), (Some(a), Some(b)) if b < a),
        "the page moved up: {top:?} -> {moved:?}"
    );
}

// ------------------------------------------------------------------------------------------------
// The push bench (LAM ASM's Overview, fork patch R84).

/// The stat cards of the push bench's page, the first showing `first`, the figure a push moves.
fn cards(first: usize) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .gap(px(12.))
        .children((1..=6).map(|i| {
            let figure = if i == 1 { first } else { i };
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .p(px(12.))
                .w(px(180.))
                .rounded(px(8.))
                .border_1()
                .border_color(rgb(0x3a3a3a))
                .bg(rgb(0x1e1e1e))
                .child(format!("Metric {i}"))
                .child(format!("{:.2}", 1234.5678 * figure as f64))
                .child(format!("+{:.1}% this month", 0.7 * i as f64))
        }))
        .into_any_element()
}

/// The push bench's table (the scroll bench's), counting its builds.
fn table(builds: &Cell<usize>) -> AnyElement {
    builds.set(builds.get() + 1);
    let row = |r: usize| {
        div()
            .id(("push-row", r))
            .flex()
            .flex_row()
            .h(px(32.))
            .items_center()
            .border_b_1()
            .border_color(rgb(0x2a2a2a))
            .when(r % 2 == 1, |el| el.bg(rgb(0x181818)))
            .hover(|s| s.bg(rgb(0x262626)))
            .on_click(|_, _, _| {})
            .children((0..8).map(move |c| {
                div().w(px(120.)).px(px(8.)).child(match c {
                    0 => format!("2026-12-{:02} 10:{:02}", r % 28 + 1, r % 60),
                    1 => format!("EURUSD #{r}"),
                    2 => (if r.is_multiple_of(3) { "Sell" } else { "Buy" }).to_string(),
                    _ => format!("{:.2}", (r * 31 + c * 7) as f64 / 3.0),
                })
            }))
    };
    div()
        .flex()
        .flex_col()
        .children((0..160).map(row))
        .into_any_element()
}

/// The cards as a kept section: handed the figure it shows.
struct CardsSection {
    first: usize,
}

impl Render for CardsSection {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        cards(self.first)
    }
}

/// The table as a kept section: a push hands it nothing new.
struct TableSection {
    builds: Rc<Cell<usize>>,
}

impl Render for TableSection {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        table(&self.builds)
    }
}

/// The push bench's page, a kept view drawn again on every push, as LAM ASM's page is when a live
/// frame moves a figure it shows: its cards and table drawn in its render, or as kept sections it
/// hands what they show (the cards called stale when their figure moved).
struct PushPage {
    first: usize,
    builds: Rc<Cell<usize>>,
    sections: Option<(Entity<CardsSection>, Entity<TableSection>)>,
}

impl Render for PushPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .p(px(16.))
            .text_color(rgb(0xe0e0e0));
        match &self.sections {
            Some((cards, table)) => {
                let first = self.first;
                let stale = cards.update(cx, |cards, _| {
                    let stale = cards.first != first;
                    cards.first = first;
                    stale
                });
                page.child(cards.clone().kept().stale(stale))
                    .child(table.clone().kept())
            }
            None => page.child(cards(self.first)).child(table(&self.builds)),
        }
    }
}

/// The push bench's root: AppShell and its navs around the page, kept, as LAM ASM's frame.
struct PushBench {
    page: Entity<PushPage>,
}

impl Render for PushBench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(
            AppShell::new("push-bench")
                .top_nav_beside_side_nav(true)
                .top_nav(|| TopNav::new("top").start_content(TopNavItem::new("docs", "Docs")))
                .side_nav(|| {
                    SideNav::new("nav")
                        .child(SideNavItem::new("home", "Home"))
                        .child(SideNavItem::new("stats", "MT5 Stats"))
                })
                .child(div().id("push-page").child(self.page.clone().kept())),
        )
    }
}

fn open_push(
    cx: &mut TestAppContext,
    sections: bool,
) -> (&mut VisualTestContext, Entity<PushPage>, Rc<Cell<usize>>) {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
    });
    let builds = Rc::new(Cell::new(0));
    let page = cx.new(|cx| PushPage {
        first: 1,
        builds: builds.clone(),
        sections: sections.then(|| {
            (
                cx.new(|_| CardsSection { first: 1 }),
                cx.new(|_| TableSection {
                    builds: builds.clone(),
                }),
            )
        }),
    });
    let (_, cx) = cx.add_window_view({
        let page = page.clone();
        move |_, _| PushBench { page }
    });
    cx.simulate_resize(size(px(1440.), px(900.)));
    cx.run_until_parked();
    (cx, page, builds)
}

/// One push (the first card's figure moves, the page is notified) and the frame it draws: its
/// time in ms.
fn push(cx: &mut VisualTestContext, page: &Entity<PushPage>) -> f64 {
    let start = Instant::now();
    page.update(cx, |page, cx| {
        page.first += 1;
        cx.notify();
    });
    cx.run_until_parked();
    start.elapsed().as_secs_f64() * 1000.
}

/// 60 pushes after 5 to warm: each frame's time and the table's builds over them.
fn pushes(
    cx: &mut VisualTestContext,
    page: &Entity<PushPage>,
    builds: &Cell<usize>,
) -> (Vec<f64>, usize) {
    for _ in 0..5 {
        push(cx, page);
    }
    let before = builds.get();
    let frames = (0..60).map(|_| push(cx, page)).collect();
    (frames, builds.get() - before)
}

fn report_push(name: &str, frames: &[f64], builds: usize) {
    println!(
        "push-bench {name}: {} frames, p50 {:.2} ms, p95 {:.2} ms, max {:.2} ms, table built {builds} times",
        frames.len(),
        quantile(frames, 0.5),
        quantile(frames, 0.95),
        quantile(frames, 1.0),
    );
}

/// What the push bench relies on: a push draws the page again and shows the new figure, and a
/// page that draws its table inline builds it on every push.
#[gpui::test]
fn a_push_draws_the_page_again_and_an_inline_table_with_it(cx: &mut TestAppContext) {
    let (cx, page, builds) = open_push(cx, false);
    let before = builds.get();
    push(cx, &page);
    push(cx, &page);
    assert_eq!(
        builds.get(),
        before + 2,
        "the inline table built on each push"
    );
    assert_eq!(page.read_with(cx, |page, _| page.first), 3);
}

/// The push bench, the page's parts drawn in its render: `--ignored --nocapture`.
#[gpui::test]
#[ignore]
fn push_bench(cx: &mut TestAppContext) {
    let (cx, page, builds) = open_push(cx, false);
    let (frames, built) = pushes(cx, &page, &builds);
    report_push("page drawn whole", &frames, built);
}

/// The push bench with the page's parts as kept sections: `--ignored --nocapture`. On a fork
/// with patch R84 a push draws the cards again and replays the table; before it, a kept view
/// inside a kept view drawn again was drawn again too.
#[gpui::test]
#[ignore]
fn push_bench_sections(cx: &mut TestAppContext) {
    let (cx, page, builds) = open_push(cx, true);
    let (frames, built) = pushes(cx, &page, &builds);
    report_push("kept sections", &frames, built);
}

//! The live-data cache against GPUI's test clock: each promise of the module's header.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gpui::{Context, IntoElement, Render, TestAppContext, VisualTestContext, Window, div};

use super::*;

const TWO: Duration = Duration::from_secs(2);

/// A backend: what it answers, and how often it was asked.
#[derive(Clone, Default)]
struct Backend {
    calls: Rc<Cell<usize>>,
    answer: Rc<RefCell<Vec<u32>>>,
    fail: Rc<Cell<bool>>,
}

impl Backend {
    fn new(answer: &[u32]) -> Self {
        let backend = Self::default();
        backend.set(answer);
        backend
    }

    fn set(&self, answer: &[u32]) {
        *self.answer.borrow_mut() = answer.to_vec();
    }

    fn calls(&self) -> usize {
        self.calls.get()
    }

    fn resource(&self, key: &'static str) -> Resource<Vec<u32>> {
        let backend = self.clone();
        Resource::new(key, move |_cx| {
            backend.calls.set(backend.calls.get() + 1);
            let answer = backend.answer.borrow().clone();
            let fail = backend.fail.get();
            async move {
                if fail {
                    anyhow::bail!("the backend is down");
                }
                Ok(answer)
            }
        })
    }
}

/// A view that reads a resource and counts its draws.
struct Reader {
    live: Live<Vec<u32>>,
    draws: Rc<Cell<usize>>,
}

impl Render for Reader {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.draws.set(self.draws.get() + 1);
        div()
    }
}

fn reader(
    resource: &Resource<Vec<u32>>,
    poll: Poll,
    cx: &mut TestAppContext,
) -> (
    gpui::Entity<Reader>,
    Rc<Cell<usize>>,
    &'static mut VisualTestContext,
) {
    let draws = Rc::new(Cell::new(0));
    let (view, cx) = cx.add_window_view({
        let draws = draws.clone();
        let resource = resource.clone();
        move |_, cx| Reader {
            live: subscribe(&resource, poll, cx),
            draws,
        }
    });
    cx.run_until_parked();
    // SAFETY of the lifetime: the test context outlives the test, as GPUI's own helpers assume.
    let cx: &'static mut VisualTestContext = unsafe { std::mem::transmute(cx) };
    (view, draws, cx)
}

fn data(view: &gpui::Entity<Reader>, cx: &mut VisualTestContext) -> Option<Vec<u32>> {
    view.read_with(cx, |reader, cx| reader.live.data(cx).map(|d| (*d).clone()))
}

fn advance(cx: &mut VisualTestContext, duration: Duration) {
    cx.executor().advance_clock(duration);
    cx.run_until_parked();
}

#[gpui::test]
fn several_readers_of_one_resource_are_one_request(cx: &mut TestAppContext) {
    let backend = Backend::new(&[1, 2]);
    let resource = backend.resource("accounts");
    let (first, _, _) = reader(&resource, Poll::once(), cx);
    let (second, _, vcx) = reader(&resource, Poll::once(), cx);
    // The second reader arrived once the first's request had answered: mounting fetches
    // again (stale while revalidate), and both show the same data.
    assert_eq!(backend.calls(), 2);
    assert_eq!(data(&first, vcx), Some(vec![1, 2]));
    assert_eq!(data(&second, vcx), Some(vec![1, 2]));

    // Readers that start together share the request in flight.
    let together = Backend::new(&[7]);
    let resource = together.resource("health");
    let tasks = cx.update(|cx| (fetch_now(&resource, cx), fetch_now(&resource, cx)));
    cx.run_until_parked();
    assert_eq!(together.calls(), 1);
    drop(tasks);
}

#[gpui::test]
fn a_resource_polls_at_its_fastest_readers_interval_and_stops_with_the_last(
    cx: &mut TestAppContext,
) {
    let backend = Backend::new(&[1]);
    let resource = backend.resource("accounts");
    let (slow, _, _) = reader(&resource, Poll::every(Duration::from_secs(10)), cx);
    let (fast, _, vcx) = reader(&resource, Poll::every(TWO), cx);
    let mounted = backend.calls();

    advance(vcx, Duration::from_secs(10));
    // Every 2 s for 10 s; the first grid point may fall within a second of mounting.
    let polled = backend.calls() - mounted;
    assert!((4..=5).contains(&polled), "polled {polled} times in 10 s");

    // Without the fast reader the resource polls every 10 s.
    vcx.update(|_, cx| fast.update(cx, |_, _| ()));
    drop(fast);
    vcx.update(|window, _| window.remove_window());
    vcx.run_until_parked();
    let before = backend.calls();
    advance(vcx, Duration::from_secs(10));
    assert_eq!(backend.calls() - before, 1);

    // And with no reader at all, never.
    drop(slow);
    cx.update(|cx| {
        for window in cx.windows() {
            window
                .update(cx, |_, window, _| window.remove_window())
                .ok();
        }
    });
    cx.run_until_parked();
    let before = backend.calls();
    cx.executor().advance_clock(Duration::from_secs(60));
    cx.run_until_parked();
    assert_eq!(backend.calls(), before);
}

#[gpui::test]
fn resources_on_one_cadence_are_asked_in_the_same_wakeup(cx: &mut TestAppContext) {
    let accounts = Backend::new(&[1]);
    let health = Backend::new(&[2]);
    let (_a, _, vcx) = reader(&accounts.resource("accounts"), Poll::every(TWO), cx);
    // The second starts 700 ms later, off the first's phase.
    advance(vcx, Duration::from_millis(700));
    let (_h, _, vcx) = reader(&health.resource("health"), Poll::every(TWO), cx);

    // Step to just before the next grid point, then over it: both go out in that step.
    advance(vcx, Duration::from_millis(1200));
    let (a, h) = (accounts.calls(), health.calls());
    advance(vcx, Duration::from_millis(200));
    assert_eq!(accounts.calls(), a + 1, "accounts at the 2 s grid point");
    // Health was asked 1.3 s ago, more than half an interval: it goes out too.
    assert_eq!(health.calls(), h + 1, "health at the same grid point");
}

#[gpui::test]
fn a_tick_soon_after_a_request_is_skipped(cx: &mut TestAppContext) {
    let backend = Backend::new(&[1]);
    let resource = backend.resource("accounts");
    // Mount 1.5 s into the grid: the tick at 2 s is half a second after the mount's fetch.
    cx.executor().advance_clock(Duration::from_millis(1500));
    let (_reader, _, vcx) = reader(&resource, Poll::every(TWO), cx);
    assert_eq!(backend.calls(), 1);
    advance(vcx, Duration::from_millis(600));
    assert_eq!(backend.calls(), 1, "the tick at 2 s is skipped");
    advance(vcx, TWO);
    assert_eq!(backend.calls(), 2, "the tick at 4 s is not");
}

#[gpui::test]
fn an_equal_answer_keeps_the_data_and_draws_nothing(cx: &mut TestAppContext) {
    let backend = Backend::new(&[1, 2, 3]);
    let resource = backend.resource("accounts");
    let (view, draws, vcx) = reader(&resource, Poll::every(TWO), cx);
    let first = view
        .read_with(vcx, |reader, cx| reader.live.data(cx))
        .unwrap();
    let drawn = draws.get();

    advance(vcx, Duration::from_secs(6));
    assert!(backend.calls() >= 3);
    let now = view
        .read_with(vcx, |reader, cx| reader.live.data(cx))
        .unwrap();
    assert!(Rc::ptr_eq(&first, &now), "the same data, by pointer");
    assert_eq!(
        draws.get(),
        drawn,
        "three polls that changed nothing drew nothing"
    );

    backend.set(&[1, 2, 4]);
    advance(vcx, TWO);
    assert_eq!(data(&view, vcx), Some(vec![1, 2, 4]));
    assert_eq!(draws.get(), drawn + 1, "one draw for the changed answer");
}

#[gpui::test]
fn watching_the_request_draws_when_it_starts_and_ends(cx: &mut TestAppContext) {
    let backend = Backend::new(&[1]);
    let resource = backend.resource("accounts");
    let (_view, draws, vcx) = reader(&resource, Poll::every(TWO).watch_loading(true), cx);
    let drawn = draws.get();
    advance(vcx, TWO);
    assert!(draws.get() > drawn);
}

#[gpui::test]
fn a_failed_request_keeps_the_data_and_the_next_answer_clears_the_error(cx: &mut TestAppContext) {
    let backend = Backend::new(&[5]);
    let resource = backend.resource("accounts");
    let (view, _, vcx) = reader(&resource, Poll::every(TWO), cx);
    backend.fail.set(true);
    advance(vcx, TWO);
    let state = view.read_with(vcx, |reader, cx| reader.live.state(cx));
    assert_eq!(state.data.as_deref(), Some(&vec![5]));
    assert_eq!(
        state.error.map(|e| e.to_string()).as_deref(),
        Some("the backend is down")
    );
    assert!(!state.loading);

    // A refresh that fails resolves to nothing.
    let refreshed = Rc::new(Cell::new(None));
    vcx.update(|_, cx| {
        let task = fetch_now(&resource, cx);
        let refreshed = refreshed.clone();
        cx.spawn(async move |_| refreshed.set(Some(task.await.is_none())))
            .detach();
    });
    vcx.run_until_parked();
    assert_eq!(refreshed.get(), Some(true));

    backend.fail.set(false);
    advance(vcx, TWO);
    let state = view.read_with(vcx, |reader, cx| reader.live.state(cx));
    assert!(state.error.is_none());
    assert!(state.updated_at.is_some());
}

#[gpui::test]
fn data_outlives_its_reader_for_a_while_and_a_new_reader_refreshes_it(cx: &mut TestAppContext) {
    let backend = Backend::new(&[1]);
    let resource = backend.resource("accounts");
    let live = cx.update(|cx| subscribe_with(&resource, Poll::once(), Rc::new(|_, _| {}), cx));
    cx.run_until_parked();
    drop(live);

    // Nine minutes later the data is still there for a reader to show at once.
    cx.executor().advance_clock(Duration::from_secs(9 * 60));
    cx.run_until_parked();
    assert_eq!(
        cx.update(|cx| peek(&resource, cx)).data.as_deref(),
        Some(&vec![1])
    );
    backend.set(&[2]);
    let (view, _, vcx) = reader(&resource, Poll::once(), cx);
    assert_eq!(data(&view, vcx), Some(vec![2]), "and it was fetched again");
    drop(view);
    cx.update(|cx| {
        for window in cx.windows() {
            window
                .update(cx, |_, window, _| window.remove_window())
                .ok();
        }
    });
    cx.run_until_parked();

    // Ten minutes after the last reader, it is forgotten.
    cx.executor().advance_clock(KEEP + Duration::from_secs(1));
    cx.run_until_parked();
    assert!(cx.update(|cx| peek(&resource, cx)).data.is_none());
}

#[gpui::test]
fn a_paused_reader_asks_for_nothing(cx: &mut TestAppContext) {
    let backend = Backend::new(&[1]);
    let resource = backend.resource("accounts");
    let (view, _, vcx) = reader(&resource, Poll::every(TWO).enabled(false), cx);
    advance(vcx, Duration::from_secs(10));
    assert_eq!(backend.calls(), 0);

    // Resuming sends nothing by itself; the grid's next point does.
    vcx.update(|_, cx| view.update(cx, |reader, cx| reader.live.set_poll(Poll::every(TWO), cx)));
    vcx.run_until_parked();
    assert_eq!(backend.calls(), 0);
    advance(vcx, TWO);
    assert_eq!(backend.calls(), 1);
}

#[gpui::test]
fn invalidating_a_prefix_refetches_what_is_read_and_marks_the_rest_stale(cx: &mut TestAppContext) {
    let scheduler = Backend::new(&[1]);
    let account = Backend::new(&[2]);
    let other = Backend::new(&[3]);
    let unread = Backend::new(&[4]);
    let (_s, _, _) = reader(&scheduler.resource("ea-scheduler"), Poll::once(), cx);
    let (_a, _, _) = reader(
        &account.resource("ea-scheduler/account/FTMO-01"),
        Poll::once(),
        cx,
    );
    let (_o, _, _) = reader(&other.resource("ea-scheduler-archive"), Poll::once(), cx);
    let unread_resource = unread.resource("ea-scheduler/switches");
    let fetched = cx.update(|cx| fetch_now(&unread_resource, cx));
    cx.run_until_parked();
    drop(fetched);
    assert!(
        cx.update(|cx| peek(&unread_resource, cx))
            .updated_at
            .is_some()
    );

    cx.update(|cx| invalidate("ea-scheduler", cx));
    cx.run_until_parked();
    assert_eq!(scheduler.calls(), 2, "the key itself");
    assert_eq!(account.calls(), 2, "a key under it");
    assert_eq!(
        other.calls(),
        1,
        "a key that only starts with the same letters"
    );
    assert_eq!(unread.calls(), 1, "nobody reads it: not fetched");
    let state = cx.update(|cx| peek(&unread_resource, cx));
    assert!(state.updated_at.is_none(), "but marked stale");
    assert_eq!(state.data.as_deref(), Some(&vec![4]));
}

#[gpui::test]
fn data_put_in_the_cache_reaches_its_readers(cx: &mut TestAppContext) {
    let backend = Backend::new(&[1, 2]);
    let resource = backend.resource("accounts");
    let (view, draws, vcx) = reader(&resource, Poll::once(), cx);
    let drawn = draws.get();

    // A WebSocket frame that changes one value.
    vcx.update(|_, cx| {
        set_data(
            &resource,
            |current| {
                let mut next = current.cloned().unwrap_or_default();
                next[1] = 20;
                next
            },
            cx,
        );
    });
    vcx.run_until_parked();
    assert_eq!(data(&view, vcx), Some(vec![1, 20]));
    assert_eq!(draws.get(), drawn + 1);

    // A frame that changes nothing draws nothing.
    vcx.update(|_, cx| {
        set_data(
            &resource,
            |current| current.cloned().unwrap_or_default(),
            cx,
        )
    });
    vcx.run_until_parked();
    assert_eq!(draws.get(), drawn + 1);
}

/// A view that reads one row of a list.
struct RowReader {
    _live: Live<Vec<Rc<(u32, u32)>>>,
    draws: Rc<Cell<usize>>,
}

impl Render for RowReader {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.draws.set(self.draws.get() + 1);
        div()
    }
}

#[gpui::test]
fn a_reader_of_one_row_is_drawn_when_that_row_changes(cx: &mut TestAppContext) {
    let rows: Rc<RefCell<Vec<(u32, u32)>>> = Rc::new(RefCell::new(vec![(1, 10), (2, 20), (3, 30)]));
    let resource: Resource<Vec<Rc<(u32, u32)>>> = Resource::new("fleet", {
        let rows = rows.clone();
        move |_cx| {
            let rows = rows.borrow().clone();
            async move { Ok(rows.into_iter().map(Rc::new).collect()) }
        }
    })
    .share(
        |previous: Option<&Vec<Rc<(u32, u32)>>>, next: Vec<Rc<(u32, u32)>>| {
            share_rows(previous.map_or(&[][..], Vec::as_slice), next, |row| row.0)
        },
    );

    let draws: Vec<Rc<Cell<usize>>> = (0..3).map(|_| Rc::new(Cell::new(0))).collect();
    let mut views = Vec::new();
    for (index, count) in draws.iter().enumerate() {
        let id = index as u32 + 1;
        let (view, _) = cx.add_window_view({
            let resource = resource.clone();
            let count = count.clone();
            move |_, cx| RowReader {
                _live: subscribe_selected(
                    &resource,
                    Poll::every(TWO),
                    move |fleet| fleet.and_then(|rows| rows.iter().find(|r| r.0 == id).cloned()),
                    cx,
                ),
                draws: count,
            }
        });
        views.push(view);
    }
    cx.run_until_parked();
    let before: Vec<usize> = draws.iter().map(|d| d.get()).collect();
    let kept = cx.update(|cx| peek(&resource, cx)).data.unwrap();

    // The second row changes; the others keep their pointers and their views stay as drawn.
    rows.borrow_mut()[1].1 = 21;
    cx.executor().advance_clock(TWO);
    cx.run_until_parked();
    let after: Vec<usize> = draws.iter().map(|d| d.get()).collect();
    assert_eq!(after, [before[0], before[1] + 1, before[2]]);
    let now = cx.update(|cx| peek(&resource, cx)).data.unwrap();
    assert!(Rc::ptr_eq(&kept[0], &now[0]));
    assert!(!Rc::ptr_eq(&kept[1], &now[1]));
    assert!(Rc::ptr_eq(&kept[2], &now[2]));
    assert_eq!(*now[1], (2, 21));
}

/// A view that reads from inside its render.
struct Hooked {
    resource: Resource<Vec<u32>>,
    shown: Rc<RefCell<Option<Vec<u32>>>>,
    read: bool,
}

impl Render for Hooked {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.read {
            let state = use_resource(&self.resource, Poll::every(TWO), window, cx);
            *self.shown.borrow_mut() = state.data.map(|d| (*d).clone());
        }
        div()
    }
}

#[gpui::test]
fn reading_inside_a_render_follows_the_data_and_stops_with_the_element(cx: &mut TestAppContext) {
    let backend = Backend::new(&[1]);
    let shown = Rc::new(RefCell::new(None));
    let (view, vcx) = cx.add_window_view({
        let resource = backend.resource("accounts");
        let shown = shown.clone();
        move |_, _| Hooked {
            resource,
            shown,
            read: true,
        }
    });
    vcx.run_until_parked();
    assert_eq!(*shown.borrow(), Some(vec![1]));

    backend.set(&[2]);
    advance(vcx, TWO);
    assert_eq!(*shown.borrow(), Some(vec![2]));

    // The view stops reading: the polling stops with the element's state.
    view.update(vcx, |view, cx| {
        view.read = false;
        cx.notify();
    });
    vcx.run_until_parked();
    advance(vcx, TWO);
    let before = backend.calls();
    advance(vcx, Duration::from_secs(20));
    assert_eq!(backend.calls(), before);
}

#[test]
fn rows_that_did_not_change_keep_their_pointers() {
    let previous: Vec<Rc<(u32, &str)>> = vec![Rc::new((1, "a")), Rc::new((2, "b"))];
    let next = share_rows(&previous, vec![(2, "b"), (1, "z"), (3, "c")], |row| row.0);
    assert!(Rc::ptr_eq(&next[0], &previous[1]), "the same row, moved");
    assert!(!Rc::ptr_eq(&next[1], &previous[0]), "a changed row is new");
    assert_eq!(*next[2], (3, "c"));
}

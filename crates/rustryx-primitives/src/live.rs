//! Live data: one cache of what an app reads from its backend, shared by every view.
//!
//! A port of LAM ASM's information controller (its React frontend's `info/store.ts` and
//! `info/hooks.ts`), with React's re-render replaced by GPUI's notify:
//!
//! - The same [`Resource`] read by several views is one request.
//! - A resource polls at the fastest interval any reader asked for, and stops when none is
//!   left. Polls sit on the interval's grid, so every resource on one cadence goes out in the
//!   same wakeup: forty rows polled every 2 s wake the app once every 2 s.
//! - A grid tick that falls within half an interval of the last request is skipped, so a
//!   short visit costs one request.
//! - A view that comes back shows the last data at once and refreshes it; data nobody reads
//!   is dropped after [`KEEP`].
//! - An answer equal to the data it replaces changes nothing: the same `Rc`, no notify, no
//!   frame. [`share_rows`] keeps the rows of a list that didn't change, so a row can tell by
//!   pointer whether it has anything new to draw.
//! - [`invalidate`] after a save refetches what is on screen under a key prefix, and
//!   [`set_data`] writes into the cache: an optimistic update, a save's answer, or a
//!   WebSocket frame.
//!
//! A view reads with [`subscribe`] (it keeps the [`Live`] handle in a field) or, inside any
//! `render`, with [`use_resource`]:
//!
//! ```
//! # use std::time::Duration;
//! # use gpui::{App, Window};
//! use rustryx_primitives::live::{self, Poll, Resource};
//!
//! #[derive(PartialEq)]
//! struct Health { ok: bool }
//!
//! fn health() -> Resource<Health> {
//!     Resource::new("health", |_cx| async { Ok(Health { ok: true }) })
//! }
//!
//! fn render_status(window: &mut Window, cx: &mut App) -> &'static str {
//!     let state = live::use_resource(&health(), Poll::every(Duration::from_secs(2)), window, cx);
//!     match state.data.as_deref() {
//!         Some(Health { ok: true }) => "Connected",
//!         Some(_) => "Degraded",
//!         None => "Connecting",
//!     }
//! }
//! ```

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::Hash;
use std::rc::{Rc, Weak};
use std::time::Duration;

use futures::FutureExt as _;
use futures::channel::oneshot;
use futures::future::LocalBoxFuture;
use gpui::{
    App, AsyncApp, BackgroundExecutor, Context, ElementId, ForegroundExecutor, Global,
    SharedString, Subscription, Task, Window,
};
use web_time::Instant;

/// How long data nobody reads is kept, for a view that comes back to show at once.
pub const KEEP: Duration = Duration::from_secs(10 * 60);

type Fetch<T> = Rc<dyn Fn(&mut AsyncApp) -> LocalBoxFuture<'static, anyhow::Result<T>>>;
type Share<T> = Rc<dyn Fn(Option<&T>, T) -> T>;

/// Something an app reads from its backend: a key and how to fetch it.
///
/// Keys are path-like (`"ea-scheduler/account/FTMO-01"`), so [`invalidate`]`("ea-scheduler")`
/// reaches every resource under it. Two resources with one key are the same data: the
/// cache holds one entry, and the newest fetch closure is the one it uses.
pub struct Resource<T> {
    key: SharedString,
    fetch: Fetch<T>,
    share: Option<Share<T>>,
}

impl<T> Clone for Resource<T> {
    fn clone(&self) -> Self {
        Self {
            key: self.key.clone(),
            fetch: self.fetch.clone(),
            share: self.share.clone(),
        }
    }
}

impl<T: PartialEq + 'static> Resource<T> {
    /// A resource under `key`, read by `fetch`. The future runs on the main thread;
    /// send parsing that takes time to `cx.background_executor()`.
    pub fn new<Fut>(
        key: impl Into<SharedString>,
        fetch: impl Fn(&mut AsyncApp) -> Fut + 'static,
    ) -> Self
    where
        Fut: Future<Output = anyhow::Result<T>> + 'static,
    {
        Self {
            key: key.into(),
            fetch: Rc::new(move |cx| fetch(cx).boxed_local()),
            share: None,
        }
    }

    /// Builds each answer from the data it replaces, keeping the parts that didn't change:
    /// `share(previous, answer)` returns what the cache stores. With rows held as `Rc`s
    /// and [`share_rows`], a poll that changed three rows of forty leaves thirty-seven
    /// with the pointers they had.
    #[must_use]
    pub fn share(mut self, share: impl Fn(Option<&T>, T) -> T + 'static) -> Self {
        self.share = Some(Rc::new(share));
        self
    }

    /// The resource's key.
    pub fn key(&self) -> &SharedString {
        &self.key
    }
}

/// What the cache holds for a resource.
pub struct ResourceState<T> {
    /// The last answer, kept through a failed refresh.
    pub data: Option<Rc<T>>,
    /// Why the last request failed; `None` once one succeeds.
    pub error: Option<Rc<anyhow::Error>>,
    /// A request is in flight.
    pub loading: bool,
    /// When the data last arrived; `None` before the first answer and after
    /// [`invalidate`] marked it stale.
    pub updated_at: Option<Instant>,
}

impl<T> Clone for ResourceState<T> {
    fn clone(&self) -> Self {
        Self {
            data: self.data.clone(),
            error: self.error.clone(),
            loading: self.loading,
            updated_at: self.updated_at,
        }
    }
}

impl<T> Default for ResourceState<T> {
    fn default() -> Self {
        Self {
            data: None,
            error: None,
            loading: false,
            updated_at: None,
        }
    }
}

/// How a reader wants a resource kept fresh (the hook's options upstream).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Poll {
    /// Poll this often while the reader lives; the fastest reader of a resource wins.
    pub every: Option<Duration>,
    /// `false` pauses polling without fetching and without dropping the data.
    pub enabled: bool,
    /// Fetch when the reader starts. On by default.
    pub fetch_on_mount: bool,
    /// Also redraw the reader when a request starts and ends, for a view that shows a
    /// spinner. Off by default: a poll that changes nothing then draws no frame.
    pub watch_loading: bool,
}

impl Default for Poll {
    fn default() -> Self {
        Self::once()
    }
}

impl Poll {
    /// Fetch when the reader starts, then only when asked ([`Live::refresh`],
    /// [`invalidate`]).
    pub const fn once() -> Self {
        Self {
            every: None,
            enabled: true,
            fetch_on_mount: true,
            watch_loading: false,
        }
    }

    /// Fetch when the reader starts, then every `interval`.
    pub const fn every(interval: Duration) -> Self {
        Self {
            every: Some(interval),
            ..Self::once()
        }
    }

    /// `false` pauses: no request, no poll, the data stays.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// `false` shows what the cache has without asking for it again.
    #[must_use]
    pub const fn fetch_on_mount(mut self, fetch: bool) -> Self {
        self.fetch_on_mount = fetch;
        self
    }

    /// `true` redraws the reader when a request starts and ends.
    #[must_use]
    pub const fn watch_loading(mut self, watch: bool) -> Self {
        self.watch_loading = watch;
        self
    }
}

/// What changed in an entry, for its listeners.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Change {
    data: bool,
    error: bool,
    loading: bool,
}

type Listener = Rc<dyn Fn(Change, &mut App)>;
/// Starts a request for an entry: its typed half, behind a closure.
type Load = Rc<dyn Fn(&mut App)>;

struct Entry {
    /// The `Resource<T>` last read under this key.
    resource: Rc<dyn Any>,
    /// The `Rc<T>`, boxed.
    data: Option<Rc<dyn Any>>,
    error: Option<Rc<anyhow::Error>>,
    updated_at: Option<Instant>,
    /// When the last request went out.
    started: Option<Instant>,
    /// The request in flight; dropping it cancels it.
    inflight: Option<Task<()>>,
    /// Those waiting for the request in flight: they hear whether it succeeded.
    waiters: Vec<oneshot::Sender<bool>>,
    subs: HashMap<u64, Poll>,
    /// The interval the entry polls at: its fastest enabled reader's.
    every: Option<Duration>,
    /// Forgets the entry [`KEEP`] after its last reader left.
    gc: Option<Task<()>>,
    listeners: Vec<(u64, Listener)>,
    load: Load,
}

struct Inner {
    entries: RefCell<HashMap<SharedString, Rc<RefCell<Entry>>>>,
    /// One timer for each interval in use: every entry on a cadence is asked in one wakeup.
    grids: RefCell<HashMap<Duration, Task<()>>>,
    next_id: Cell<u64>,
    /// Where the grids' time starts.
    origin: Instant,
    background: BackgroundExecutor,
    foreground: ForegroundExecutor,
    /// The app, for the timers a dropped reader leaves to start (no context reaches a drop).
    app: AsyncApp,
}

struct Store(Rc<Inner>);

impl Global for Store {}

fn store(cx: &mut App) -> Rc<Inner> {
    if let Some(store) = cx.try_global::<Store>() {
        return store.0.clone();
    }
    let inner = Rc::new(Inner {
        entries: RefCell::default(),
        grids: RefCell::default(),
        next_id: Cell::new(1),
        origin: cx.background_executor().now(),
        background: cx.background_executor().clone(),
        foreground: cx.foreground_executor().clone(),
        app: cx.to_async(),
    });
    cx.set_global(Store(inner.clone()));
    inner
}

impl Inner {
    fn id(&self) -> u64 {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        id
    }

    fn entry(&self, key: &SharedString) -> Option<Rc<RefCell<Entry>>> {
        self.entries.borrow().get(key).cloned()
    }

    /// Stops the timers of intervals no entry polls at.
    fn drop_unused_grids(&self) {
        let entries = self.entries.borrow();
        self.grids.borrow_mut().retain(|every, _| {
            entries
                .values()
                .any(|entry| entry.borrow().every == Some(*every))
        });
    }

    /// Forgets `key`'s entry [`KEEP`] from now, unless a reader arrives first.
    fn release(self: &Rc<Self>, key: &SharedString) {
        let Some(entry) = self.entry(key) else {
            return;
        };
        let mut state = entry.borrow_mut();
        if !state.subs.is_empty() || state.gc.is_some() {
            return;
        }
        let timer = self.background.timer(KEEP);
        let this = Rc::downgrade(self);
        let key = key.clone();
        let held = Rc::downgrade(&entry);
        state.gc = Some(self.foreground.spawn(async move {
            timer.await;
            let (Some(this), Some(held)) = (this.upgrade(), held.upgrade()) else {
                return;
            };
            if let Some(gc) = held.borrow_mut().gc.take() {
                gc.detach();
            }
            if !held.borrow().subs.is_empty() {
                return;
            }
            let mut entries = this.entries.borrow_mut();
            if entries.get(&key).is_some_and(|e| Rc::ptr_eq(e, &held)) {
                entries.remove(&key);
            }
        }));
    }
}

/// The entry of `resource`, made if it is new. A fresh closure for a known key replaces
/// the old one: the same request.
fn entry_for<T: PartialEq + 'static>(
    inner: &Rc<Inner>,
    resource: &Resource<T>,
) -> Rc<RefCell<Entry>> {
    if let Some(entry) = inner.entry(&resource.key) {
        entry.borrow_mut().resource = Rc::new(resource.clone());
        return entry;
    }
    let load: Load = {
        let inner = Rc::downgrade(inner);
        let key = resource.key.clone();
        Rc::new(move |cx| {
            if let Some(inner) = inner.upgrade() {
                load::<T>(&inner, &key, cx);
            }
        })
    };
    let entry = Rc::new(RefCell::new(Entry {
        resource: Rc::new(resource.clone()),
        data: None,
        error: None,
        updated_at: None,
        started: None,
        inflight: None,
        waiters: Vec::new(),
        subs: HashMap::new(),
        every: None,
        gc: None,
        listeners: Vec::new(),
        load,
    }));
    inner
        .entries
        .borrow_mut()
        .insert(resource.key.clone(), entry.clone());
    // Only fetched or looked at: forgotten in time unless someone subscribes.
    inner.release(&resource.key);
    entry
}

fn emit(entry: &Rc<RefCell<Entry>>, change: Change, cx: &mut App) {
    if change == Change::default() {
        return;
    }
    let listeners: Vec<Listener> = entry
        .borrow()
        .listeners
        .iter()
        .map(|(_, listener)| listener.clone())
        .collect();
    for listener in listeners {
        listener(change, cx);
    }
}

/// Fetches now, or joins the request already in flight.
fn load<T: PartialEq + 'static>(inner: &Rc<Inner>, key: &SharedString, cx: &mut App) {
    let Some(entry) = inner.entry(key) else {
        return;
    };
    let resource = {
        let mut state = entry.borrow_mut();
        if state.inflight.is_some() {
            return;
        }
        state.started = Some(inner.background.now());
        let Some(resource) = state.resource.downcast_ref::<Resource<T>>() else {
            return;
        };
        resource.clone()
    };
    let task = cx.spawn({
        let inner = Rc::downgrade(inner);
        let key = key.clone();
        async move |cx| {
            let result = (resource.fetch)(cx).await;
            let Some(inner) = inner.upgrade() else {
                return;
            };
            cx.update(|cx| finish(&inner, &key, result, cx));
        }
    });
    entry.borrow_mut().inflight = Some(task);
    emit(
        &entry,
        Change {
            loading: true,
            ..Change::default()
        },
        cx,
    );
}

/// Stores a request's answer.
fn finish<T: PartialEq + 'static>(
    inner: &Rc<Inner>,
    key: &SharedString,
    result: anyhow::Result<T>,
    cx: &mut App,
) {
    let Some(entry) = inner.entry(key) else {
        return;
    };
    let ok = result.is_ok();
    let mut change = Change {
        loading: true,
        ..Change::default()
    };
    let waiters = {
        let mut state = entry.borrow_mut();
        // This runs inside the request's own task, so let it finish instead of cancelling it.
        if let Some(task) = state.inflight.take() {
            task.detach();
        }
        match result {
            Ok(answer) => {
                change.data = put(&mut state, answer);
                change.error = state.error.take().is_some();
                state.updated_at = Some(inner.background.now());
            }
            Err(error) => {
                state.error = Some(Rc::new(error));
                change.error = true;
            }
        }
        std::mem::take(&mut state.waiters)
    };
    for waiter in waiters {
        waiter.send(ok).ok();
    }
    emit(&entry, change, cx);
}

/// Puts `answer` in the entry, sharing with the data it replaces; `false` when it is
/// equal to that data, which then stays as it is.
fn put<T: PartialEq + 'static>(state: &mut Entry, answer: T) -> bool {
    let previous = state
        .data
        .clone()
        .and_then(|data| data.downcast::<T>().ok());
    let share = state
        .resource
        .downcast_ref::<Resource<T>>()
        .and_then(|resource| resource.share.clone());
    let answer = match share {
        Some(share) => share(previous.as_deref(), answer),
        None => answer,
    };
    if previous.as_deref() == Some(&answer) {
        return false;
    }
    state.data = Some(Rc::new(answer));
    true
}

/// The interval an entry polls at now, and the timers that follow from it.
fn reschedule(inner: &Rc<Inner>, entry: &Rc<RefCell<Entry>>) {
    let every = {
        let mut state = entry.borrow_mut();
        state.every = state
            .subs
            .values()
            .filter(|poll| poll.enabled)
            .filter_map(|poll| poll.every)
            .filter(|every| !every.is_zero())
            .min();
        state.every
    };
    inner.drop_unused_grids();
    let Some(every) = every else {
        return;
    };
    if inner.grids.borrow().contains_key(&every) {
        return;
    }
    let grid = inner.app.spawn({
        let inner = Rc::downgrade(inner);
        async move |cx| {
            loop {
                let Some(timer) = inner.upgrade().map(|inner| {
                    // On the interval's grid: everything polled every 2 s goes out together.
                    let since = inner.background.now().duration_since(inner.origin);
                    let past = Duration::from_nanos((since.as_nanos() % every.as_nanos()) as u64);
                    inner.background.timer(every - past)
                }) else {
                    return;
                };
                timer.await;
                let Some(inner) = inner.upgrade() else {
                    return;
                };
                cx.update(|cx| tick(&inner, every, cx));
            }
        }
    });
    inner.grids.borrow_mut().insert(every, grid);
}

/// A grid point of `every`: asks for each entry on that cadence, except one asked for
/// within half an interval (the fetch as its reader started, a refresh).
fn tick(inner: &Rc<Inner>, every: Duration, cx: &mut App) {
    let now = inner.background.now();
    let due: Vec<Load> = inner
        .entries
        .borrow()
        .values()
        .filter_map(|entry| {
            let state = entry.borrow();
            let fresh = state
                .started
                .is_some_and(|started| now.duration_since(started) < every / 2);
            (state.every == Some(every) && !fresh).then(|| state.load.clone())
        })
        .collect();
    for load in due {
        load(cx);
    }
}

/// A reader's hold on a resource: the resource polls as the reader asked while this
/// lives, and the cache keeps the data for [`KEEP`] after the last one is dropped.
pub struct Live<T> {
    resource: Resource<T>,
    inner: Weak<Inner>,
    id: u64,
    poll: Poll,
}

impl<T: PartialEq + 'static> Live<T> {
    /// What the cache holds now.
    pub fn state(&self, cx: &App) -> ResourceState<T> {
        peek_in(self.inner.upgrade().as_ref(), &self.resource.key, cx)
    }

    /// The data, if any has arrived.
    pub fn data(&self, cx: &App) -> Option<Rc<T>> {
        self.state(cx).data
    }

    /// Fetches now, or joins the request in flight; resolves to the data, or `None` if the
    /// request failed.
    pub fn refresh(&self, cx: &mut App) -> Task<Option<Rc<T>>> {
        fetch_now(&self.resource, cx)
    }

    /// Changes how the reader polls. A new interval or a pause never sends a request by
    /// itself.
    pub fn set_poll(&mut self, poll: Poll, _cx: &mut App) {
        if poll == self.poll {
            return;
        }
        self.poll = poll;
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        let Some(entry) = inner.entry(&self.resource.key) else {
            return;
        };
        entry.borrow_mut().subs.insert(self.id, poll);
        reschedule(&inner, &entry);
    }

    /// The resource this reads.
    pub fn resource(&self) -> &Resource<T> {
        &self.resource
    }
}

impl<T> Drop for Live<T> {
    fn drop(&mut self) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        let Some(entry) = inner.entry(&self.resource.key) else {
            return;
        };
        {
            let mut state = entry.borrow_mut();
            state.subs.remove(&self.id);
            state.listeners.retain(|(id, _)| *id != self.id);
        }
        // The readers left may poll more slowly, or not at all.
        reschedule(&inner, &entry);
        inner.release(&self.resource.key);
    }
}

fn subscribe_with<T: PartialEq + 'static>(
    resource: &Resource<T>,
    poll: Poll,
    listener: Listener,
    cx: &mut App,
) -> Live<T> {
    let inner = store(cx);
    let entry = entry_for(&inner, resource);
    let id = inner.id();
    {
        let mut state = entry.borrow_mut();
        if let Some(gc) = state.gc.take() {
            drop(gc);
        }
        state.subs.insert(id, poll);
        state.listeners.push((id, listener));
    }
    reschedule(&inner, &entry);
    if poll.fetch_on_mount && poll.enabled {
        load::<T>(&inner, &resource.key, cx);
    }
    Live {
        resource: resource.clone(),
        inner: Rc::downgrade(&inner),
        id,
        poll,
    }
}

/// Reads `resource` for a view: the view is redrawn when the data or the error changes
/// (and when a request starts and ends, with [`Poll::watch_loading`]). Keep the handle in
/// the view; dropping it stops the reader's polling.
pub fn subscribe<T: PartialEq + 'static, V: 'static>(
    resource: &Resource<T>,
    poll: Poll,
    cx: &mut Context<V>,
) -> Live<T> {
    // By id: a listener can run while the view is being built or updated (its own
    // subscription starts a request), when the view itself cannot be borrowed.
    let view = cx.entity_id();
    let listener: Listener = Rc::new(move |change: Change, cx: &mut App| {
        if change.data || change.error || (change.loading && poll.watch_loading) {
            cx.notify(view);
        }
    });
    subscribe_with(resource, poll, listener, cx)
}

/// Reads a part of `resource` for a view: the view is redrawn only when `select`'s result
/// changes. A row that selects its own record out of the fleet's list is redrawn when that
/// record changes and not when its neighbor's does.
pub fn subscribe_selected<T, S, V>(
    resource: &Resource<T>,
    poll: Poll,
    select: impl Fn(Option<&T>) -> S + 'static,
    cx: &mut Context<V>,
) -> Live<T>
where
    T: PartialEq + 'static,
    S: PartialEq + 'static,
    V: 'static,
{
    let view = cx.entity_id();
    let key = resource.key.clone();
    // What the selection is now, for the first answer to be compared with.
    let last = RefCell::new(select(peek(resource, cx).data.as_deref()));
    let listener: Listener = Rc::new(move |change: Change, cx: &mut App| {
        if !change.data {
            return;
        }
        let data = peek_in::<T>(cx.try_global::<Store>().map(|s| &s.0), &key, cx).data;
        let selected = select(data.as_deref());
        if *last.borrow() != selected {
            *last.borrow_mut() = selected;
            cx.notify(view);
        }
    });
    subscribe_with(resource, poll, listener, cx)
}

struct Held<T> {
    live: Live<T>,
}

/// Reads `resource` from inside a `render`: the state now, and the view being drawn is
/// redrawn when it changes. The reader lives while the element is drawn in consecutive
/// frames, as `Window::use_keyed_state`'s state does.
pub fn use_resource<T: PartialEq + 'static>(
    resource: &Resource<T>,
    poll: Poll,
    window: &mut Window,
    cx: &mut App,
) -> ResourceState<T> {
    let key = ElementId::Name(format!("live:{}", resource.key).into());
    let held = window.use_keyed_state(key, cx, |_, cx| Held {
        live: subscribe(resource, poll, cx),
    });
    held.update(cx, |held, cx| held.live.set_poll(poll, cx));
    held.read(cx).live.state(cx)
}

/// Fetches now, or joins the request in flight; resolves to the data, or `None` if the
/// request failed.
pub fn fetch_now<T: PartialEq + 'static>(
    resource: &Resource<T>,
    cx: &mut App,
) -> Task<Option<Rc<T>>> {
    let inner = store(cx);
    let entry = entry_for(&inner, resource);
    let (sender, receiver) = oneshot::channel();
    entry.borrow_mut().waiters.push(sender);
    load::<T>(&inner, &resource.key, cx);
    let resource = resource.clone();
    cx.spawn(async move |cx| {
        if !receiver.await.unwrap_or(false) {
            return None;
        }
        cx.update(|cx| peek(&resource, cx).data)
    })
}

fn peek_in<T: 'static>(
    inner: Option<&Rc<Inner>>,
    key: &SharedString,
    _cx: &App,
) -> ResourceState<T> {
    let Some(entry) = inner.and_then(|inner| inner.entry(key)) else {
        return ResourceState::default();
    };
    let state = entry.borrow();
    ResourceState {
        data: state
            .data
            .clone()
            .and_then(|data| data.downcast::<T>().ok()),
        error: state.error.clone(),
        loading: state.inflight.is_some(),
        updated_at: state.updated_at,
    }
}

/// What the cache holds for `resource`, without asking for it.
pub fn peek<T: PartialEq + 'static>(resource: &Resource<T>, cx: &App) -> ResourceState<T> {
    peek_in(cx.try_global::<Store>().map(|s| &s.0), &resource.key, cx)
}

/// Calls `listener` whenever `resource`'s state changes, until the subscription is dropped.
/// It reads nothing itself: pair it with a reader, or with [`fetch_now`].
pub fn listen<T: PartialEq + 'static>(
    resource: &Resource<T>,
    cx: &mut App,
    listener: impl Fn(&ResourceState<T>, &mut App) + 'static,
) -> Subscription {
    let inner = store(cx);
    let entry = entry_for(&inner, resource);
    let id = inner.id();
    let resource = resource.clone();
    entry.borrow_mut().listeners.push((
        id,
        Rc::new(move |_, cx| {
            let state = peek(&resource, cx);
            listener(&state, cx);
        }),
    ));
    let entry = Rc::downgrade(&entry);
    Subscription::new(move || {
        if let Some(entry) = entry.upgrade() {
            entry.borrow_mut().listeners.retain(|(l, _)| *l != id);
        }
    })
}

/// Something under `prefix` changed (the app just saved it): what is being read now is
/// fetched again, and the rest is fetched when it is next shown.
pub fn invalidate(prefix: &str, cx: &mut App) {
    let inner = store(cx);
    let hit: Vec<Rc<RefCell<Entry>>> = inner
        .entries
        .borrow()
        .iter()
        .filter(|(key, _)| {
            key.as_ref() == prefix
                || key
                    .strip_prefix(prefix)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
        .map(|(_, entry)| entry.clone())
        .collect();
    for entry in hit {
        let load = {
            let mut state = entry.borrow_mut();
            if state.subs.is_empty() {
                state.updated_at = None;
                None
            } else {
                Some(state.load.clone())
            }
        };
        if let Some(load) = load {
            load(cx);
        }
    }
}

/// Puts a value straight into the cache: an optimistic update, a save's answer, or a
/// WebSocket frame applied to what is there (`update` gets the current data).
pub fn set_data<T: PartialEq + 'static>(
    resource: &Resource<T>,
    update: impl FnOnce(Option<&T>) -> T,
    cx: &mut App,
) {
    let inner = store(cx);
    let entry = entry_for(&inner, resource);
    let changed = {
        let mut state = entry.borrow_mut();
        let current = state
            .data
            .clone()
            .and_then(|data| data.downcast::<T>().ok());
        let next = update(current.as_deref());
        state.updated_at = Some(inner.background.now());
        put(&mut state, next)
    };
    emit(
        &entry,
        Change {
            data: changed,
            ..Change::default()
        },
        cx,
    );
}

/// A list's rows as shared pointers that survive an answer: each row of `next` equal to
/// the row of `previous` with its key takes that row's `Rc`. Use it in
/// [`Resource::share`]; a row view then compares pointers ([`Rc::ptr_eq`]) to know
/// whether it changed.
///
/// `next`'s rows can be plain (`R`) or already shared (`Rc<R>`).
pub fn share_rows<R, N, K>(
    previous: &[Rc<R>],
    next: impl IntoIterator<Item = N>,
    key: impl Fn(&R) -> K,
) -> Vec<Rc<R>>
where
    R: PartialEq,
    N: std::borrow::Borrow<R> + Into<Rc<R>>,
    K: Eq + Hash,
{
    let old: HashMap<K, &Rc<R>> = previous.iter().map(|row| (key(row), row)).collect();
    next.into_iter()
        .map(|row| match old.get(&key(row.borrow())) {
            Some(kept) if ***kept == *row.borrow() => (*kept).clone(),
            _ => row.into(),
        })
        .collect()
}

#[cfg(test)]
mod tests;

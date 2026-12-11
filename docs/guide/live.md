# Live data

`rustryx::primitives::live` is one cache of what an app reads from its backend, shared by
every view. It is a port of LAM ASM's information controller (its React frontend's
`info/store.ts` and `info/hooks.ts`): the same rules, with React's re-render replaced by
GPUI's notify. Use it instead of a timer and a fetch in each view.

## What it does

- **One request for one resource**, however many views read it; readers that start together
  share the request in flight.
- **Polling at the fastest reader's interval**, stopped when the last reader goes. Polls sit
  on the interval's grid, so everything on one cadence goes out in one wakeup of the app.
- **A tick within half an interval of the last request is skipped**, so a short visit costs
  one request.
- **Stale while revalidate:** a view that comes back shows the last data at once and
  refreshes it. Data nobody reads is dropped after ten minutes (`live::KEEP`).
- **An answer equal to the data it replaces changes nothing:** the same `Rc`, no notify, no
  frame. A dashboard whose numbers did not move costs its polls and nothing else.
- **`invalidate(prefix)`** after a save refetches what is on screen under that key and marks
  the rest stale; **`set_data`** writes into the cache: an optimistic update, a save's
  answer, a WebSocket frame.

## Defining resources

A resource is a key and a fetch. Keys are path-like, so `invalidate("ea-scheduler")` reaches
`ea-scheduler` and `ea-scheduler/account/FTMO-01` and not `ea-scheduler-archive`. Keep them
in one module, as LAM ASM's `resources.ts` does.

```rust
use std::rc::Rc;
use rustryx::primitives::live::{self, Resource};

#[derive(Clone, PartialEq)]
pub struct Account { pub name: String, pub equity: f64 }

pub fn accounts() -> Resource<Vec<Rc<Account>>> {
    Resource::new("accounts", |cx| {
        let client = cx.update(|cx| cx.http_client());
        async move { api::accounts(client).await }
    })
    // Rows that did not change keep their pointers from one answer to the next.
    .share(|previous, next| {
        live::share_rows(previous.map_or(&[][..], Vec::as_slice), next, |a| a.name.clone())
    })
}

pub fn trades(account: &str) -> Resource<Vec<Trade>> {
    let name = account.to_string();
    Resource::new(format!("account/{account}/trades"), move |cx| { /* ... */ })
}
```

The data type needs `PartialEq`: that is how an unchanged answer is recognised. The fetch
runs on the main thread; send parsing that takes time to `cx.background_executor()`.

## Reading

In a view with fields, keep the handle; the view is redrawn when the data or the error
changes:

```rust
struct Fleet { accounts: live::Live<Vec<Rc<Account>>> }

impl Fleet {
    fn new(cx: &mut Context<Self>) -> Self {
        Self { accounts: live::subscribe(&accounts(), Poll::every(Duration::from_secs(2)), cx) }
    }
}
// In render: self.accounts.data(cx), self.accounts.state(cx).error, self.accounts.refresh(cx)
```

Inside any `render`, like upstream's hook:

```rust
let state = live::use_resource(&accounts(), Poll::every(Duration::from_secs(2)), window, cx);
```

A view that shows one part of a resource reads that part, and is redrawn only when it
changes:

```rust
live::subscribe_selected(&accounts(), poll, move |fleet| {
    fleet.and_then(|rows| rows.iter().find(|a| a.name == name).cloned())
}, cx)
```

`Poll`: `Poll::once()` fetches when the reader starts; `Poll::every(interval)` then keeps
polling; `.enabled(false)` pauses without fetching or dropping the data (a hidden tab, a
closed drawer); `.fetch_on_mount(false)` shows what the cache has; `.watch_loading(true)`
also redraws when a request starts and ends, for a spinner. Without it a poll that changes
nothing draws nothing, which is the point.

## Writing

```rust
live::invalidate("ea-scheduler", cx);              // after a save
live::set_data(&accounts(), |current| patched(current, frame), cx);  // a WebSocket frame
live::fetch_now(&accounts(), cx)                   // Task<Option<Rc<T>>>: None if it failed
live::peek(&accounts(), cx)                        // the state, without asking
live::listen(&health(), cx, |state, cx| { /* ... */ })  // outside a view; keep the Subscription
```

## What an update costs

Every reader of changed data is redrawn, so what a tick costs is what those views cost to
draw. Read a resource in the smallest view that shows it, select the part a view needs, and
keep rows as `Rc`s through `share_rows`. Window a long table
(`use_table_rows_virtualization`; a column with its own `render_cell` needs
`.fixed_height()`, and the table a parent with a definite height), so a tick builds the
rows in view. A text that changes is laid out again with everything around it, up to the
window, because a text is sized by its string. Draw a number that changes in place with
`rustryx::primitives::value_text(text)` instead: its box is as wide as its parent allows
and one line high whatever it says, so a new value is painted where the old one was and
nothing is laid out. It wants a parent with a width of its own (a table cell has one), is
placed by the text alignment (a column's `align`), and neither wraps nor truncates. Where
an answer changes a few rows of
many, `.keep_rows(KeptRows::by_eq())` keeps each row as a view that is drawn again only when
its record changes (the type's docs have the contract: cells draw from their record, and
plugins must report what their rows depend on). The numbers for the LAM ASM example are in
`docs/HANDOFF.md`, "Performance": start it with `LAM_ASM_LIVE=40` (the web build:
`?live=40`) for forty accounts that report every second, and build it with
`--features profiler` and `LAM_ASM_FRAMES=frames.log` to see what each frame took, by phase
(`rustryx::primitives::frame_times`).

## Charts that grow, and long ones

```rust
use rustryx::charts::{Chart, SeriesBuffer, LineOptions, datum, line};

// In the view: a series that grows a point at a time.
let mut equity = SeriesBuffer::with_capacity(50_000);   // or SeriesBuffer::new()
equity.push(datum! { "t" => time_ms, "equity" => value });  // a tick, a WebSocket frame
equity.replace_last(datum! { "t" => time_ms, "equity" => value });  // a bucket still filling

// In render: the same Rc until the series changes, so an unchanged chart keeps its layout.
Chart::new("equity", equity.rows(), "t")
    .series([line("equity", LineOptions::new())])
    .max_points(1200)   // about what the plot's width can show
```

`max_points` thins the rows by Largest-Triangle-Three-Buckets inside the chart, once for
each change of the data: peaks and troughs survive, gaps stay gaps, and fifty thousand rows
cost what a thousand do to lay out and paint. `rustryx::charts::downsample` is the same
thing as a function, for data thinned before it reaches a chart (a server can do it too).
It is for lines and areas over a numeric or time axis; leave bars and categories whole.

## The network

`rustryx::primitives::net` is the same API natively and in a browser.

```rust
use rustryx::primitives::{live, net};

// Once, after the window has drawn (natively it loads certificates: about 15 ms).
net::install_http_client("lam-asm/2.2", cx);

// A resource's fetch: JSON through the app's HTTP client.
Resource::new("accounts", |cx| {
    let client = cx.update(|cx| cx.http_client());
    async move { net::get_json::<Vec<Account>>(&client, "https://example.com/api/data").await }
});

// A save.
let saved: serde_json::Value =
    net::send_json(&client, Method::PUT, &url, &schedule).await?;
live::invalidate("ea-scheduler", cx);

// A WebSocket kept open: frames patch the cache, a reconnect refetches.
let socket = net::listen("wss://example.com/ws", cx, move |event, cx| match event {
    net::SocketEvent::Frame(net::Frame::Text(text)) => {
        if let Ok(tick) = serde_json::from_str::<Tick>(text) {
            live::set_data(&accounts(), |fleet| patched(fleet, &tick), cx);
        }
    }
    net::SocketEvent::Open => live::invalidate("accounts", cx),
    _ => {}
});
// Keep `socket` (a Task) for as long as the connection should live.
```

- **HTTP** is GPUI's `cx.http_client()`: the browser's `fetch` on the web; natively reqwest
  on rustls with the system's certificates, in a build with the `net` feature (`rustryx`'s
  `net`). A status outside 200 to 299 is a `net::HttpError` with the status and the body
  (`error.downcast_ref::<net::HttpError>()`: a 401 signs out, a 409 shows what the server
  said).
- **WebSocket**: `net::Socket` is the browser's on the web and async-tungstenite natively
  (`net` again), on the HTTP client's threads. `Socket::connect` gives `Open`, frames and a
  final `Closed` with the reason; `net::listen` keeps one open and connects again after a
  loss, waiting 1 s, 2 s, 4 s and so on up to 30 s. `Socket::connect_with` and
  `net::listen_with` send headers on the handshake natively (a session's `Cookie`, the `Origin`
  a server checks); a browser sends the page's own and lets it set none. A tape keeps no
  header, so no cookie lands in one.
- **LAM ASM's live frames** (the LAM ASM example, `src/live.rs`): one `/ws/view/<account>`
  socket an account the last `/api/data` answer listed, each a `welcome` (its `live` field is
  the last summary as JSON in a string) and then a `live` frame each time the account's PC
  reports (`{t, account, t0, d: {equity, balance, margin, ts, algo, open}}`, every value text
  but `open`), which `live::set_data` applies to the fleet's row between polls. `/ws/browser`
  carries no account data; a view socket is what makes its PC report each second.
- **Without `net`** a native build has the same functions and no client: the HTTP client
  stays whatever the app installed, and a socket closes at once saying so. The feature adds
  about 3.4 MB to a release executable and 1 MB of memory, and nothing at idle.
- **Building with `net`** compiles aws-lc (rustls' cryptography), which wants CMake and a C
  compiler on the machine; it built here with CMake 4.4 and clang, without NASM.

## Tapes: a recorded backend

`net::tape` records the app's traffic against a real backend once and replays it with none,
so a screen is tested against real answers in a headless script or a `cargo test`.

```rust
use rustryx::primitives::net::tape::{self, Tape};

// In the real app, behind a switch: everything the HTTP client and the sockets carry is
// written to the file as it happens (the example: LAM_ASM_NET_RECORD=tape.json).
tape::record(Some("tape.json".into()), cx);

// In a test: the tape is the network.
let replay = tape::replay(Tape::load("tests/tapes/fleet.json")?, cx);
// ... open the screen, advance the clock, look at it ...
assert!(replay.misses().is_empty());
```

- **A headless run** takes `--net-replay tape.json`: the tape is in place before the app
  sets itself up, the run says how many requests it answered, and it fails naming any
  request or connection the tape had nothing for.
- **A tape is JSON to read and edit**: `http` is a list of exchanges (`method`, `url`,
  `status`, and `request` and `response` as `{"json": …}` or `{"text": "…"}`); `sockets` a
  list of sessions (`url` and `events`, each with `at_ms` and `"open"`, `{"text": …}`,
  `{"binary": […]}`, `{"closed": …}`, or `{"sent": …}` for what the app sent). Writing one
  by hand is a fine way to test a screen before its backend exists.
- **HTTP replays in order**: a request takes the next exchange recorded for its method and
  address, and the last one again once they are used up, so a polled endpoint shows its
  recorded changes and then holds. The address is matched whole, or by its path and query
  (a tape recorded against one host replays against another). Request bodies are kept for
  the reader and not compared, unless the replay matches them
  (`replay.match_request_bodies(true)`, or `"match_request_bodies": true` at the top of a
  tape a headless run replays): then an exchange that names a `request` body takes only a
  request that sends that body (JSON compared as values), and one that names none takes any.
- **Sockets replay on the app's clock**: each connection plays the next session recorded
  for its address, its events at the times they arrived; in a headless run that is the
  virtual clock, so a tick due after 1.2 s arrives when the run has advanced 1.2 s. What
  the app sends is kept (`replay.sent()`), not checked.
- **`net::install_http_client`** leaves a replaying tape's client in place and wraps the
  platform's in a recording one, so an app's start needs no change; an app that installs
  a client of its own passes it through `tape::client_for`.
- A recording reads each body whole to keep it, so a streamed answer arrives at once;
  bodies that are not JSON are kept as text. One tape replays or records at a time, on
  the thread that started it.

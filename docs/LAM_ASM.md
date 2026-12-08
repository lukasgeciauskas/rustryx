# Rustryx for LAM ASM

Rustryx is the UI layer of LAM ASM's Rust rewrite (`C:/Users/lukas/Desktop/CodingProjects/LAM ASM`):
the Windows desktop app and the hosted web app/PWA, both in Rust (the owner's choice,
2026-11-30). This file says what LAM ASM's UI needs, what Rustryx covers, what M25 added,
how each of LAM ASM's temporary UI connections (its `docs/RUSTRYX_BRIDGES.md`) is replaced,
and what is left. Updated 2026-12-04, after the web build's work for LAM ASM (M23 stage 5).

## What LAM ASM's UI is today

- `frontend/`: React 19, about 40,600 lines in 253 files, 22 apps (MT5 Account Stats, Risk
  Management, Account and EA Schedulers, EA Controller and Hub, Trade Copying, Strategy Lab
  with Backtesting and the Portfolio Tester, ID Gathering, AI Review, Economic Calendar,
  System Functions and Console, EA Deployer, PCs, Settings with Billing, Social).
- Its kit: a shadcn-style set over Radix (Dialog, DropdownMenu, Popover, Tooltip, Switch,
  Checkbox), `cmdk` for the command palette, 130 Lucide icons, Recharts, Tailwind, Inter and
  JetBrains Mono.
- `connector/cmd/lamasm-desktop`: the Windows setup wizard and tray app, Go with Wails
  (WebView2) and a system tray.
- `docs/DESIGN.md`: its rules (tokens, the app frame, saving, safety tiers, WCAG 2.2 AA).

## Covered by Rustryx

| LAM ASM uses | Rustryx |
|---|---|
| Button, Badge, Card, Skeleton, empty and error states, Notice, Banner | Button, Badge, Card, Skeleton, EmptyState, Banner |
| Dialog, Sheet, Menu, Popover, Tooltip, Kbd | Dialog, AlertDialog, Drawer, BottomSheet, DropdownMenu, ContextMenu, Popover, Tooltip, Kbd |
| Switch, Checkbox, Segmented, Tabs, pill tabs | Switch, Checkbox, SegmentedControl, TabList |
| Text, number, password, email, date, time and file fields, select, textarea | TextInput, NumberInput, DateInput, TimeInput, DateRangeInput, FileInput, Selector, TextArea |
| Combobox, symbol and timezone pickers, account switcher, `cmdk` palette | Typeahead, Selector, MultiSelector, CommandPalette |
| 23 sortable tables | Table (sorting, selection, pagination, virtualization, sticky columns) |
| Toasts with Undo; the press-and-hold confirmation (T3) | Toast (end content for Undo); HoldButton (an extension, M25 stage 3) |
| Recharts line, bar, area, scatter and composed charts, brush, reference lines; the SVG candlestick chart | rustryx-charts (line, bar, area, dot, candlestick, reference line, tooltip, legend); the lab chart's brush and range |
| The console's live logs; AI Review's text | LogStream; Markdown |
| Sidebar, top bar, page header | AppShell, SideNav, TopNav, Layout |
| Lucide icons; Inter and JetBrains Mono | rustryx-icons (Lucide); the example draws in Inter and JetBrains Mono, its own files with Latin, Greek and Cyrillic (M23 stage 5, "Performance" below) |
| Accent and LIVE colour customization | Themes built at run time (`define_theme`); the ColorPicker comes in M25 |
| Local storage, clipboard, time zones, `Intl` dates and numbers | `rustryx_primitives::storage`, GPUI's clipboard, `rustryx::intl` zones (the browser's own zone on the web), rustryx-i18n (dates and times from the browser's `Intl` on the web) |
| Regular expressions (search, Markdown, code) | `rustryx::regex` (JavaScript's syntax; the browser's `RegExp` on the web) |

Rustryx has much more than LAM ASM uses today, for its UI upgrade: PowerSearch filters,
Schedule, Stat, TreeList, rich text, themes with light and dark modes, high contrast and
forced colours, right to left, and screen-reader support on native platforms.

## M25: what LAM ASM needs that Rustryx did not have

| Need | Where | Status |
|---|---|---|
| ColorPicker | Rustryx (an extension: Astryx has none) | done (M25 stage 1) |
| `save_file`: a save dialog natively, a download on the web (AI Review's export) | rustryx-primitives | done (M25 stage 1) |
| URL routing on the web (the address bar and Back follow the app) | rustryx-primitives (`route`) | done (M25 stage 1); the gallery uses it |
| A LAM ASM-like example app proving every part, native and web, snapshot-tested in CI | `examples/lam-asm` | done (M25 stage 1): every screen type, 10 headless snapshot tests |
| A system tray icon with a menu and a state colour | the fork (R47); tray pictures in `rustryx::icons::tray` (a status dot or tint in a token colour, 16 to 32 px at 1x and 2x) | done (M25 stage 2): the example's `desktop` module (green, amber and red icon, the menu, hide to tray), 9 tests on the test platform; `rustryx docs desktop` |
| Desktop notifications | the fork (R48); `rustryx::primitives::notify` (a desktop notification when allowed, else a Toast; actions and a response either way) | done (M25 stage 2): the example's problem alert opens the window; Windows' identity and activator in `desktop::start`; on the web, Toasts and `web_push` (stage 3) |
| Screen readers on the web (an ARIA mirror of the accessibility tree) | the fork's gpui_web (R44); Rustryx's accessibility tree as it is | done (M25 stage 3): no Rustryx wiring needed. Chrome's own accessibility tree of the example's web build (2026-11-30) reads its landmarks (banner, main, navigation), links, the accounts table's column headers and cells, the scheduler's grid with row and column headers, switches with their descriptions, the console's log and radio group, the sign-in form's email and password fields, Turnstile's frame and the ColorPicker's value |
| Password autofill on the web (real DOM credential inputs) | the fork's gpui_web (R45); TextInput's `credential` and `auto_complete` (upstream `autoComplete`) | done (M25 stage 3): username, email as username, email, current and new password, one-time code, in a named form; the example's sign-in uses them |
| A real DOM element at an element's box on the web (Turnstile) | the fork's gpui_web (R46); DomHost and Turnstile (extensions) | done (M25 stage 3): Turnstile loads Cloudflare's script, renders the widget in a hosted element, hands `on_token` the token and renders again on a theme, size or reset-key change; natively nothing (the example's desktop sign-in offers the device flow) |
| The PWA's host page (manifest, service worker), Web Push from Rust | `tools/web-template`, `cargo xtask web --app <example>`, `rustryx_primitives::web_push` | done (M25 stage 3): manifest and icons, a service worker (offline start, versioned cache, push messages shown and their clicks focusing the app), the download's progress; `web_push` asks for permission and subscribes through the service worker's PushManager with a VAPID key. The example's page is the template's |
| A release wasm build small enough for phones | the `wasm-release` profile, `cargo xtask web --release` (and `deploy`) | done (M25 stage 3): the example 3.9 MB with brotli (5.9 before), the gallery 7.5 MB (10.5); below |
| Press-and-hold confirmation (T3) | HoldButton (an extension) | done (M25 stage 3): the sweep shows progress, letting go early cancels, Space or Enter held, screen readers told what to do and when it is done, reduced motion holds without the sweep; the example's safety tiers use it |
| A press on a field's label focuses (or presses) its control | Field and FieldLabel | done (M25 stage 3): the browser's `<label for>` for every Field-built control |

### The browser build's size (M25 stage 3)

(History: the build profile chosen on 2026-11-30. What the build is now is under
"Performance" below: 1.30 MB to start, from 3.94 MB here.)

What a phone downloads is wasm-bindgen's module (`*_bg.wasm`), served compressed. Measured
2026-11-30 (MB are MiB; gzip at level 9 and brotli at quality 11 by Node's zlib), each
setting on the LAM ASM example, built for `wasm32-unknown-unknown`:

| Settings | Module | gzip | brotli |
|---|---|---|---|
| `release` as it was (opt-level 3, thin LTO, 1 codegen unit, line-table debug info) | 32.30 MB | 9.60 MB | 5.91 MB |
| opt-level `s` | 33.20 MB | 8.69 MB | 5.27 MB |
| opt-level `z` | 35.16 MB | 8.33 MB | 5.08 MB |
| `z`, no debug info, symbols stripped | 19.92 MB | 6.60 MB | 4.39 MB |
| `z`, fat LTO | 21.50 MB | 6.56 MB | 4.32 MB |
| `z`, fat LTO, no debug info, stripped, `panic = "abort"` | 15.88 MB | 5.69 MB | 3.93 MB |
| the same at opt-level `s` | 18.66 MB | 6.59 MB | 4.41 MB |
| the same at opt-level 3 | 24.40 MB | 8.10 MB | 5.16 MB |
| **`wasm-release`** (the row above's best, symbols kept for wasm-bindgen, which drops the names) | **15.84 MB** | **5.69 MB** | **3.94 MB** |
| `wasm-release` then `wasm-opt -Oz` | 14.71 MB | 5.71 MB | 4.01 MB |

The gallery: 62.06 MB, 17.67 MB gzip, 10.47 MB brotli in `release`; **30.81 MB, 11.06 MB
gzip, 7.47 MB brotli** in `wasm-release` (28.38, 11.08 and 7.54 MB after `wasm-opt -Oz`).
Debug builds are 127 MB (the example) and 206 MB (the gallery).

- `cargo xtask web --release` (and `deploy`) builds `wasm-release`: the example's module halves
  (32.3 to 15.8 MB) and its brotli download shrinks by a third; the gallery's by 29 %.
- `panic = "abort"` changes nothing here: it is already `wasm32-unknown-unknown`'s only
  strategy. One codegen unit was already `release`'s.
- `strip = true` also drops the `target_features` section wasm-bindgen reads (it warns), so
  the profile keeps symbols and `xtask web --release` passes `--remove-name-section` and
  `--remove-producers-section` to wasm-bindgen: the same size, no warning.
- `wasm-opt` (Binaryen) isn't required: on this machine only wasm-pack's download of
  version 117 exists, not on `PATH`, so `xtask` runs it only when `WASM_OPT` names it. Its
  `-Oz` (and `-Os`) makes the module 7 % smaller, which the browser parses and keeps in
  memory, but the compressed download 0.2 to 2 % larger, so it buys nothing on the wire.
- Serve the module compressed (brotli where the host offers it): 3.9 MB for the example,
  7.5 MB for the gallery; the template's service worker keeps it after the first visit.
- What the module holds, measured 2026-12-01 (`tools/wasm-size.mjs`; the table is in
  [HANDOFF.md](HANDOFF.md), "Performance"): the platform under every screen (renderer, text
  shaping, SVG, image decoders, GPUI) is 42 % of the download, locale data 19 %, the
  components 14 %, fonts 4 %. The budget for LAM ASM's PWA is 2.5 MB; the cuts are M23
  stage 5.

Not Rustryx's job (LAM ASM's Rust code, with ordinary crates): start at sign-in, a single
instance, WebSockets, Stripe (server-side; the app links out with `open_url`, as the Excel
download does), the connector's file protocol, and the few browser calls LAM ASM makes
outside its UI (`visibilitychange` in its preferences and reminders, `display-mode:
standalone` in its push setup: a line of `web-sys` each). A rescan of LAM ASM's frontend
(2026-11-30) found nothing else: it uses no drag and drop, canvas, iframes, media, IndexedDB
or workers, and its charts are Recharts' line, bar (with per-bar colours), scatter, reference
line, grid and tooltip, all in rustryx-charts.

### What needs a real machine (not checked here)

Everything above is tested headless or in headless Chrome. These need a person, a desktop or
a server, and are worth doing once before LAM ASM ships:

- The tray icon in Windows' notification area, macOS's menu bar and a Linux desktop's tray
  host (`cargo run -p gpui --example astryx_tray` in the fork, or the example app); a real
  toast, its click after the app has quit (the COM activator), and macOS's permission prompt.
- Web Push end to end: a VAPID key pair, a push server, a message reaching the service worker.
- Turnstile with a real site key, and Tab into and out of its frame in a real browser.
- Password managers' save prompt after a real sign-in (the form leaving the page is the
  signal; nothing stores a `PasswordCredential`).
- A screen reader (NVDA, VoiceOver, TalkBack) over the web build.
- Phones (the performance program's item 6): which renderer a mid-range Android and an iPhone
  pick, frame time while a long table scrolls, memory after ten minutes of live data, the
  installed PWA's launch to interactive, text drawn by the browser on a phone, and touch
  selection (not built; pinch-zoomed pages are soft).

A device test plan goes through these with four hooks:

- `cargo xtask deploy --app lam-asm --preview --scope lamit` publishes the example's release
  web build to the Vercel project `rustryx-lam-asm` (LAM ASM's own repository: `rustryx web
  deploy --scope <team> --preview`) (`--no-deploy` only assembles
  `target/site/rustryx-lam-asm` and lists it). Its `vercel.json` serves `.wasm` as
  `application/wasm` and has `index.html` and `sw.js` revalidated on every load.
- `?diag` in the address shows the web template's readout in a corner: the context the app
  drew with and the GPU adapter, the module, the screen, the load marks, the frames of the
  last 10 s and their cost, the wasm and JS memory, the battery and the time since load. Copy
  takes it as text; a tap folds it. Without `diag` the page fetches and runs none of it.
- `?turnstile=<site key>` (`LAM_ASM_TURNSTILE`) gives the sign-in's bot check a real
  widget's key in place of Cloudflare's test key. The page's HTML sign-in shell has no bot
  check; the app's sign-in page has (`?signed-in&turnstile=<key>#/sign-in` opens on it).
- `?vapid=<public key>` (`LAM_ASM_VAPID`) adds a Web Push test under Settings, Display,
  Notifications, on the web: it subscribes this browser and shows the subscription's JSON
  to send pushes to, and "Stop test pushes" ends it. `node tools/push-test.mjs keys` makes a
  key pair (`target/push-test/vapid.json`) and prints the public key; `node
  tools/push-test.mjs send --sub <file, JSON or clipboard>` sends one push (JSON `{title,
  body, url, urgent}`, encrypted and signed with Node's built-ins). `node
  tools/push-check.mjs` runs the test end to end in headless Chrome: the app's button
  subscribes through FCM, FCM takes a push (headless Chrome never receives it; a real
  browser does), the service worker shows one DevTools hands it, and the subscription ends.

For example, `?diag&signed-in&live=40&vapid=<key>#/settings/display`. Natively the
two variables change nothing the desktop app shows.

## Performance: what LAM ASM can rely on

A study of LAM ASM (`../lamasm-perf-study`, 2026-12-01) measured Rustryx against today's
React frontend and set budgets for the Windows app and the PWA. The work is planned in
[PLAN.md](PLAN.md) (M20 stage 2, M22 stages 4 and 5, M23 stages 4 to 7); the numbers,
before and after, are in [HANDOFF.md](HANDOFF.md), "Performance". What holds today:

- **Release builds work on Windows** (2026-12-01). `cargo build --release` of the example
  takes about 7½ minutes from clean with 8 jobs (1 min 41 s after an edit to the app) and at
  most 3.6 GB per rustc, so it fits the 32 GB dev machine and a 16 GB CI runner. CI builds
  the example and the gallery in release on Windows for every push, and each binary draws a
  frame headless. LAM ASM's own workspace needs nothing special: the crash the study met was
  one function in `rustryx-theme`, fixed there (KNOWN_ISSUES, Tooling).
- **The native example in release:** its window in 164 ms (budget 200), 57 to 60 MB of working set, a
  36.8 MB executable. The example links GPUI's `test-support` for its headless mode
  (`rustryx`'s `headless` feature); an app that ships without `--snap` leaves it out.
- **It idles at zero** (2026-12-01, fork patch R51). A window draws when something asks:
  `cx.notify()`, an animation, input, a timer of the app's. With nothing asking, no thread
  of the app runs natively (0.025 % of a core, which is the graphics driver's own threads)
  and the browser build runs no animation-frame callback. So what LAM ASM's dashboard costs
  between updates is what its own timers cost: poll through one shared timer (M22 stage 4's
  live-data layer), notify only the views whose data changed, and never keep a
  `request_animation_frame` loop running to "stay fresh".
- **Live data has a home** (2026-12-01): `rustryx::primitives::live` is the dashboard's
  information controller in Rust (`frontend/src/info/store.ts` and `hooks.ts`, rule for
  rule; `rustryx docs live`). `resource(key, fetch)` is `Resource::new`, `useResource` is
  `live::use_resource` inside a render or `live::subscribe` in a view, and `invalidate`,
  `setData`, `fetchNow` and `peek` keep their names in snake case. Two things differ, both
  on purpose: a request starting and ending redraws a reader only when it asks
  (`Poll::watch_loading`), and `live::share_rows` keeps the `Rc` of every row an answer did
  not change, which is what `replaceEqualDeep` did for React's memos.
- **The network is one API on both platforms** (2026-12-01, the owner's choice of Zed's
  stack): `rustryx::primitives::net` has `get_json` and `send_json` over the app's HTTP
  client, and `Socket` and `listen` for WebSockets. In a browser they are the browser's
  fetch and WebSocket; in the desktop app, built with `rustryx`'s `net` feature, reqwest on
  rustls and async-tungstenite. It costs the executable about 3.4 MB and nothing at idle;
  call `net::install_http_client` once the window has drawn. `api.ts`'s functions become
  `get_json` calls inside resources, and the hub's WebSocket a `net::listen` whose frames
  go to `live::set_data`.
- **Trade history and other tables of thousands of rows:** window the rows
  (`use_table_rows_virtualization(row_height, viewport_height)`), put `.fixed_height()` on
  every column that has its own `render_cell`, pin the header (`pin_header_on(surface)`),
  give the table a parent with a definite height, and keep the rows in one `Rc<[T]>` (a
  field, or `window.use_keyed_state`) instead of building them on each render. The
  example's History tab is five thousand trades done that way: 5.7 ms a frame while
  scrolling, natively in release.
- **A live table where an answer changes a few rows:** add
  `.keep_rows(KeptRows::by_eq())` (or `KeptRows::new(|a, b| Rc::ptr_eq(a, b))` over rows
  kept as `Rc`s). Each row is then a view GPUI keeps and draws again only when its record
  changes. The contract: a cell draws from its record and from entities it reads, not from
  values its closure captured (give those to `KeptRows::revision`); the table must window
  its rows; and its plugins must be ones that say what their rows depend on (sorting and
  activation do; selection, row expansion and pinned columns do not yet, and with them the
  table draws every row as before). On the example's fleet with four of forty accounts
  moving, a tick's frame is 4.5 ms against 7.2 ms.
- **Equity curves and other long or growing series:** `rustryx::charts::SeriesBuffer` for a
  series that gets a point a tick, and `Chart::max_points` to draw a long one in what its
  plot can show (`rustryx docs live`, "Charts that grow, and long ones"). LAM ASM's
  `equity(account, from, to, points)` endpoint already thins on the server; the chart's
  own thinning is for what arrives whole or grows in place.
- **The first visit on the web:** make the sign-in the page's own HTML
  (`web/shell.html`): it paints and takes typing at about 0.4 s, a few kilobytes in, while
  the module downloads and the app starts underneath. Its script calls
  `rustryxShell.hold()`, asks the server on submit, and hands the session on with
  `rustryxShell.done({…})`; the app starts signed out (`web_start::shell_holds()`), reads
  the values (`shell_value`) and goes on when told (`when_shell_done`). A returning
  visitor's shell is the app's frame instead. The example's `web/shell.html` and
  `main.rs` are the pattern; Turnstile, being DOM, goes straight into that form.
- **Testing a screen with no backend:** record the real backend once
  (`rustryx::primitives::net::tape::record`, behind a switch such as the example's
  `LAM_ASM_NET_RECORD=tape.json`), commit the tape, and replay it in a headless script
  (`--net-replay tape.json`) or a test (`tape::replay`): HTTP answers in recorded order and
  WebSocket sessions on the run's clock. The example's fleet page has such a test
  (`tests/tapes/fleet.json`). This is the "one scripted test per app before porting it"
  of LAM ASM's plan, without its Python backend running.
- **Selecting and copying text:** wrap the window's content in
  `rustryx::components::selectable::SelectableText` (`.size_full()`, inside the accent's
  tokens so the highlight is the user's accent). Traders then drag over cells, double
  click a number and press Ctrl+C or right click and Copy, and a few rows paste into a
  spreadsheet as rows. A dialog's or a popover's content needs its own. What it does not
  do (touch, Shift+arrows, more rows than are drawn) is in KNOWN_ISSUES; a table that
  must be copied whole needs its Export.
- **Zoom and notches in the web app:** browser zoom works from the keyboard, the wheel and
  a trackpad. In the installed PWA on a phone, `AppShell` keeps its bars and the end of
  the page clear of the status bar and the home indicator. Two-finger zoom of the whole
  page on a phone is the owner's choice for LAM ASM: call
  `rustryx::primitives::web_start::zoom_page_on_pinch()` before the window opens, as the
  example does (in-app pinch gestures then get nothing in a phone's browser; the picture
  is soft while zoomed in).
- **A number that changes in place:** draw it with
  `rustryx::primitives::value_text(text)` in a cell of a column with `fixed_height()`. Its
  box is the column's width and a line high whatever it says, so a new value lays nothing
  out. It is placed by the column's `align`, and it neither wraps nor truncates, so the
  column must be wide enough for its largest value.
- **What an update costs today:** forty accounts changing every second take 6.2 ms of CPU
  a tick natively, under 1 % of one core (the budget is 2 ms), 3.8 ms when four of them
  change, and 1.7 % of a browser's main thread (the budget is 3 %, which is also what the
  React dashboard takes for one poll every 2 s). Four things an app does about it, all in
  the example's fleet page: window a long table (`use_table_rows_virtualization`, with
  `fixed_height()` on every column that has its own `render_cell`, inside a parent with a
  definite height), keep its rows (`keep_rows`), draw changing numbers as values in boxes,
  and keep rows as `Rc`s through `live::share_rows`. What is left is Rustryx's and the
  fork's (HANDOFF, "Performance"): the example still draws its whole window as one view,
  and the shell around a page is 1.7 ms of every frame.
- **The browser build meets its budgets** (2026-12-04): 1.24 MB with brotli to start (1268 KB
  transferred) in a browser with WebGPU, against 2.5 MB; interactive in 2.6 s on Chrome's
  "Fast 4G" with a 4x slower CPU (budget 3 s), about 0.7 s on broadband and 0.4 s on a
  repeat visit; zero animation frames at idle. The sign-in form, as the page's HTML, is
  usable at about 0.4 s. React's sign-in is 291 KB; the owner's direction is toward 1 MB
  (PLAN, "The web's first load"). The steps and their numbers are in HANDOFF's
  "Performance". Checked in Chrome, Firefox and Safari (CI's macOS job).
- **Build as the example does** (`examples/lam-asm/Cargo.toml`): `rustryx` with
  `default-features = false` and the one theme, without `locales` (the 30 translated
  catalogs) and without `collation` (ICU's sort tables, 1 MB of data: tables then sort by
  `rustryx::i18n::plain_compare`, letters with accents and case set aside, the same in every
  locale), and without `image-formats` (only PNG decodes). Dates and numbers still follow
  the reader's region.
- **What the web build borrows from the browser** (each behind `cfg(target_family = "wasm")`,
  the desktop unchanged): regular expressions (`rustryx::regex::Pattern`, written in
  JavaScript's syntax and flags: upstream's patterns as they are), time zones
  (`rustryx::intl::Zone`), dates, times, ranges, relative times and display names
  (rustryx-i18n over `rustryx-intl`), SVG and images (GPUI, fork patch R58), and text
  shaping and glyphs (fork patch R59, the app's `browser-text` feature). Use them, not the
  crates they replace: `node tools/wasm-guard.mjs --package <your web crate>` fails when the
  build links `regex`, `fancy-regex`, jiff's zone database, `icu_datetime`, usvg, resvg
  or a PNG decoder, and says who pulls each in. Run it in LAM ASM's CI once `lamasm-core`
  is linked into the web app (bridges B-03 to B-06, B-12, B-13): a core crate that turns on
  jiff's zone features would bring 76 KB back.
- **Pages as lazy parts:** give the app a `split` feature, mark each page that is not the
  first screen with `wasm_split::lazy_loader!` (the example's `src/split.rs` is the pattern:
  a page drawn through a loader, the app's loading state until its part is in, a prefetch
  after the first frame), and set `"split": true` in `web/app.json`; `rustryx web build
  --release` then splits (`--no-split` builds whole). A part that cannot arrive is retried
  until the network is back, and the page says it is waiting. The example's eight lazy
  pages took the first download from 2227 to 1649 KB.
- **Text drawn by the browser:** `"features": ["browser-text"]` in `web/app.json` with an app
  feature forwarding to `gpui_platform/browser-text` (the example's `Cargo.toml`): 313 KB
  off, and Chinese, Arabic and Hebrew draw with the system's fonts where the canvas drew
  boxes. Text is antialiased in grayscale and looks like the browser's (KNOWN_ISSUES).
- **The service worker and the API:** list the paths the worker must never answer from its
  cache in `web/app.json`'s `network_only` (the example carries LAM ASM's: `/api`, `/auth`,
  `/ws`, `/push`, `/billing`, `/download`, `/device`, `/stripe`, `/_internal`). Answers
  marked `no-store` or `private` are never kept.
- **Developing against the Worker:** `web/app.json`'s `dev_proxy` (`{"target":
  "http://127.0.0.1:8787", "paths": ["/api", "/auth", "/billing", "/push", "/ws"]}`) makes
  `rustryx web serve` forward those paths to `wrangler dev`, WebSockets
  included (`--proxy`, `--no-proxy`). The page's own `Host` goes with each request, so the
  Worker's Origin check (`sameOrigin`, "Bad origin.") sees one site; `"change_host": true`
  sends the target's instead.
  - Checked on 2026-12-05 against LAM ASM's merged Worker (`cloud/` under `wrangler dev` with
    `cloud/e2e/wrangler.engine.jsonc`, as `engine/harness/merged_worker.py` starts it, from a
    scratch copy): a customer from `POST /_dev/customer`, five accounts from
    `engine/loadgen/loadgen.mjs` (`LAMASM_LOADGEN_CUSTOMER` naming that customer, `--pcs 1
    --accounts 5`), the example served with `cargo xtask web --app lam-asm --proxy
    http://127.0.0.1:8799` and opened at `?signed-in&api=http://127.0.0.1:8094#/mt-stats`. In
    headless Chrome the page signed in through the proxy (`/auth/login` 200, its
    `Secure; SameSite=Strict` cookie kept on 127.0.0.1), `/auth/me` answered, the app's own
    polls of `/api/data` drew the fleet, and `/ws/browser` upgraded. Before the fix the
    proxy sent the target's `Host` and the sign-in was refused (403, "Bad origin.").
- **The fleet's API:** the example reads LAM ASM's `GET /api/data` (`src/live.rs`): one row an
  account, every value a string as the connector reports it ("Account Name", "Current
  Balance", "Equity", "Status", `trades` and the rest), and `tests/tapes/fleet.json` is that
  Worker's answer, recorded (`LAM_ASM_API`, `LAM_ASM_COOKIE=lamasm_session=…` natively,
  `LAM_ASM_NET_RECORD`) and replayed in `a_recorded_backend_drives_the_fleet_with_no_backend`.
  A browser sends the page's own session cookie; natively `net::get_json_with` sends one.
- **The fleet's live frames** (2026-12-08): beside polling, the example opens LAM ASM's
  `/ws/view/<account>` for each account the last answer listed (`account_name`, the engine's
  name, which frames go by), and each `live` frame moves the row's balance, equity, open
  trades and Algo Trading button about once a second; `deals` frames bring the day's deposits
  and withdrawals, so today's change stays right between polls. Polling keeps the status and
  the day's start, and is the fallback while a socket reconnects. Natively the handshake
  carries `LAM_ASM_COOKIE` and an `Origin` equal to the API's (`net::listen_with`); a browser
  sends the page's own. `/ws/browser` is not used: it carries no account data, and a view
  socket already switches its PC to 1-second reports. Checked against the local Worker
  (five accounts from `loadgen.mjs`): natively, and in headless Chrome through `rustryx web
  serve`'s proxy (five sockets, 21 `live` frames in four seconds). `tests/tapes/live.json` is
  that Worker recorded (two answers and four seconds of each socket, 58 KB), replayed in
  `recorded_live_frames_move_the_fleet_between_polls`.
- **Bring LAM ASM's fonts** as the example does (`examples/lam-asm/src/fonts.rs`): build
  without `bundled-fonts`, fetch Inter and JetBrains Mono with Latin, Greek and Cyrillic
  (`node tools/fetch-fonts.mjs --family Inter --weights 400,500,600,700 --out <dir>`; 39
  and 31 KB a weight with brotli), name them as the fallback families before
  `rustryx::init`, register them (`include_bytes!` natively), and lead the theme's stacks
  with them (`fonts::map_stacks`). For the browser list them in `web/app.json`: `fonts` for
  the weights the first screen draws with, `fonts_later` for the rest; the app registers
  `web_start::page_fonts().await` before it opens its window and
  `web_start::later_fonts().await` after. In the browser Inter can be one variable file for
  all its weights (`node tools/fetch-fonts.mjs --family Inter --variable 400..700 --out
  <dir>`, which needs Python's fontTools when Google sends a wider axis; fork patch R73): 58
  KB with brotli where three static weights are 116 KB, as the example's `web/app.json` does.
  Natively keep the static files: GPUI on the desktop reads one weight a file.
- **Two modules for the browser:** give the app a `webgl` feature of its own that turns on
  `gpui_platform/webgl`, make it a default, and set `"webgpu_module": true` in
  `web/app.json`. `rustryx web build --release` then builds the app with its
  default features and with none; the page loads the smaller, WebGPU-only module where the
  browser has an adapter and the other where it has not (or where WebGPU failed to start
  once, or was lost after the app had drawn: fork patch R72, and the page reloads onto WebGL2). The fallback module costs 0.46 MB more and starts more slowly (KNOWN_ISSUES).
- **The page** (`tools/web-template`, `rustryx web build` in LAM ASM's repository: README,
  "The browser build"): put the app's frame in
  `web/shell.html` as plain HTML and CSS (the example's mirrors its header, side navigation
  and cards), and call `rustryx::primitives::web_start::announce_first_frame(window)` when
  the window opens; the page shows the shell with the download's progress until that frame.
  It preloads the module, compiles it as it streams, and registers the service worker once
  the app runs. Serve the files with brotli and with an ETag or Last-Modified (any static
  host does), so the worker's install revalidates the module and does not download it twice.
- **Decided for LAM ASM's web build (the owner, 2026-12-01):** English text with regional
  date and number formats (no translated catalogs); Inter and JetBrains Mono covering
  Latin, Greek and Cyrillic, as separately cached font files; PNG as the only image decoder;
  two modules, WebGPU-only and with the WebGL2 fallback, the page loading the one the
  browser can run. Each is a choice the app makes; Rustryx's defaults keep everything.
- **Measuring your own app:** `node tools/wasm-size.mjs <module.wasm> --map <link.map>
  --compressed` says what a browser build holds, by crate, code and data, raw and on the
  wire (`rustryx web build --release` writes the map; `--max-brotli` makes it a CI budget).
  `node tools/web-load.mjs --serve <dist> --network fast4g --cpu 4` says how it loads (first
  paint, the app's first frame, bytes, the repeat visit; `--max-interactive` and the like
  make budgets of them).
  `node tools/web-load.mjs --serve <dist> --idle 10 --max-idle-frames 0` fails when the page
  runs animation-frame callbacks with nothing to draw.
  `powershell -File tools/measure-native.ps1 -Exe <exe>` measures a native app (time
  to the window, idle CPU and wakeups by thread, memory, size). Give the app an off-screen switch as
  the example has (`LAM_ASM_HEADLESS`: `WindowOptions { focus: false, offscreen: true, .. }`,
  no `cx.activate`, no tray), so measuring never puts a window on screen.

## LAM ASM's bridges: what replaces each

LAM ASM's `docs/RUSTRYX_BRIDGES.md` lists every temporary UI connection its Rust rewrite
leaves for the Rustryx UI, and `docs/UI_CONTRACT.md` every call the UI makes (166 HTTP calls,
59 polled resources, 32 methods and 4 events of the Windows app, the service worker's
rules). What Rustryx gives each:

| Bridge | What the Rustryx UI does | In Rustryx |
|---|---|---|
| B-01 the Windows app (Wails, systray, go-toast) | one Rustryx native app linking the connector's crates | the tray (R47, `rustryx::icons::tray`), notifications and their activation (R48, `primitives::notify`), `rustryx docs desktop`; single instance (`primitives::single_instance`) |
| B-02 the app shells out to `lamasm-connector app` | call the connector's functions in process | nothing needed: a native Rustryx app links any crate |
| B-03 to B-06, B-12, B-13 rules copied into the page | call `lamasm-core` from the web app | the web build links any wasm32 crate; `tools/wasm-guard.mjs` keeps its size honest |
| B-07 polling every 2 s | `primitives::live` fed by `/ws/view` frames, polling only what has none | `live` (mirrors `store.ts`), `net::listen` for the WebSocket, `live::set_data` |
| B-08 the dev server's proxy to Python | proxy `/api`, `/auth`, `/billing`, `/push`, `/ws` to `wrangler dev` | `web/app.json`'s `dev_proxy` |
| B-09 two copies of the design tokens | one theme for web and native | `define_theme` and the token system; the example's theme |
| B-10 the hand-written service worker | the web template's worker with the same never-cache list | `tools/web-template`, `network_only`, push display and click focus |
| B-11 about 170 hand-typed fetch calls | typed client functions over shared serde types | `net::get_json` and `send_json` over the app's HTTP client, both platforms; the types are LAM ASM's |

Before porting an app, record its traffic once and keep the tape
(`net::tape::record`, `--net-replay`): LAM ASM's plan asks for a scripted test per app, and
its frontend has none today.

## Later (planned, documented, not needed for LAM ASM)

M25 went first; these stay planned in [PLAN.md](PLAN.md) and follow it. None of them blocks
LAM ASM.

- **M21, fidelity:** the side-by-side check of every component against upstream's Storybook
  (`tools/storybook-shots.mjs` captured all 3,088 stories; the comparison is still to do),
  and the accessibility audits of stages 2 and 3. R41's limits: `aria-hidden` text still
  counts in `text_content` (TableSelectionToolbar, Selector), and a tooltip that repeats its
  trigger's name stays in the tree.
- **M20, layout and scrolling:** Rustryx adopting R42 and R43 (Carousel and TabList snapping,
  ScrollableArea's keys through `scroll_by_keyboard`); scrollbar gutters, content measured
  past direct children, `position: fixed`; partial redraw; paragraph bidi; per-side
  forced-colours borders; letter spacing beyond LogStream and Sankey.
- **M19 stage 3:** hot-patching on Linux (needs a display in WSL).
- **M22:** system media controls and native dictation.
- **M23:** what is left of the performance program: phones (item 6), the native window's
  16 ms over budget and the native live tick (PLAN, HANDOFF).
- **M24:** the renames and the 1.0 release.
- **Smaller items found during M25:** a `Layout` set to fill inside AppShell's scroller grows
  with its content; headless `--tree` doesn't list a text field's text; the touch keyboard's
  textarea stays in its corner while a field has focus on the web (R44); element transforms
  don't move the web's ARIA mirror or DOM overlays; HoldButton's sweep disappears under forced
  colours. Each is in [KNOWN_ISSUES.md](KNOWN_ISSUES.md) or the fork's notes.

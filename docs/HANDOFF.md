# Handoff: where the port stands, and how to pick it up

Read this at the start of a new session, after `CLAUDE.md`. It records the state
of the work, the owner's standing instructions, the workflow that every
milestone has followed, and what comes next. Update it at the end of each
milestone.

_Last updated: 2026-12-08 (v0.4.1, then v0.5.0's work, from the owner's answers of 2026-12-08 in `../missed questions.md`). v0.4.1 is released (serde_json's RUSTSEC-2026-0649, which the weekly advisories job caught; the reproducible split build). GPUI is at fork `c931767`: its browser crates are linted for wasm, R72 reloads a page that lost its WebGPU device onto WebGL2 (shown on CI's Linux runners with a real loss), R73 draws a variable font's weights in browser text and R74 asks the page's `RegExp` for Unicode properties. The browser build's first download is 1198 KB (from 1267; not 1 MB). The LAM ASM example reads LAM ASM's live frames (`/ws/view/<account>`, `net::listen_with`). v0.5.0 is released (`e0aa3a9`, 2026-12-09, with the owner's yes; serde 1.0.230 in it after 1.0.229's yank) and checked as an app would take it, and the gallery is deployed._

## State

- **Milestones done:** M0, M1, M1.5, M2, M3, M4, M5, M6, M7, M8, M9, M10, M11, macOS
  support (a first-class platform), M12, M13, M14 and M15: every milestone of the first plan.
  Added since and done: M16 (the last right-to-left gaps, then backdrop blur), M17
  (headless agent tooling after rune), M18 (closed 2026-11-30) and M25 (LAM ASM readiness,
  2026-11-30, ahead of M19 to M24, which are in progress). Details and dates are in
  [`PLAN.md`](PLAN.md); each milestone's notes list what was pulled forward,
  invented or carried.
- **Parity:** core 110/110, charts 6/6, lab 47/47, richtext 4/4, page templates 58/58 (`cargo run -q -p rustryx-cli -- parity`,
  which counts each package).
- **Last commits on `main`:** M25, LAM ASM readiness (`e801b6d`, `ad8f7d9`); then the
  performance work for LAM ASM (2026-12-01): release builds fixed, built in CI and
  measured (M23 stage 4), the browser build's download and start (stage 5), and an app
  that idles at zero (M20 stage 2, fork patch R51); "Performance" below.
  CI runs on ubuntu, windows, macos and wasm for each push, with a Windows release build;
  check it with `gh run list`.
- **GPUI:** the owner's public fork, https://github.com/lukasgeciauskas/zed,
  branch `astryx`, cloned at `../zed-astryx`. The workspace pins rev
  `c9317676bc37ce620ad33d90202b9423ae4d8d53` (patches R1 to R3, R5 to R70 and R72 to R74 on Zed
  `c486b4e`, 2026-12-05, with R3's Metal path and R16's macOS and Linux pickers; since 2026-12-08
  its browser crates pass clippy for wasm, which the weekly workflow checks, and a lost browser
  graphics device tells the page, R72; see
  [`gpui-fork.md`](gpui-fork.md)). The `[patch.crates-io]` block in
  `Cargo.toml` (async-task, calloop) is legitimate and stays.
- **The components' crates** (2026-12-18, LAM ASM's session Job A): `rustryx-components-core` (every
  component but four), `rustryx-table` (Table, Power Search) above it, `rustryx-chat` (Chat, Markdown)
  above both, and `rustryx-components` re-exporting them under one path with the docs' registry
  (`doc::REGISTRY`). The core's base is one cycle of modules (in its non-test code twelve:
  overlay, button, input, field, choice, list, layout, text, status, containers, slider, link), so
  the cut runs along its leaves. A crate above the core reaches its internals only through items
  marked `#[doc(hidden)] pub`, and its tests the core's helpers through the `test-support` feature.
  What it saves, and how to measure a further cut: [`perf/BUILD_TIMES.md`](perf/BUILD_TIMES.md).
- **Look at the gallery headless:** `target/debug/rustryx-gallery.exe --snap shot.png --scene
  Buttons` (and `--tree` for every painted element, `--a11y`, `--script`, `--keys`, `--dir rtl`,
  `--mode dark`; `rustryx docs headless`) draws
  with no window at all, in under a second. Use it for every visual check; give helpers the
  same command.
- **Window captures are headless too:** `tools/capture-window.ps1` runs the gallery with
  `GALLERY_HEADLESS=1`: its console window starts hidden and its window opens off every
  display as a tool window that never takes focus (`WindowOptions::offscreen`). The owner
  plays full-screen games while sessions run: never launch the gallery or another windowed
  program any other way, and tell helpers the same.
- **Linux on this machine:** WSL's Ubuntu 24.04 (WSL 1) has Rust 1.100.0 (rustup), the
  build tools, GPUI's Linux libraries, GStreamer 1.24 with the base, good, bad and libav
  plugins, GTK 4.14, Mesa's software Vulkan, ffmpeg, Hunspell's en_US and the patched dx
  0.7.10 (`cargo xtask install-dx`, 2026-11-30; it needs the dioxus-cli source in Cargo's
  registry, which `cargo fetch` of a crate depending on `dioxus-cli = "=0.7.10"` brings
  without building the stock CLI). Build there with
  the target directory in WSL's home (the Windows filesystem is slow from WSL 1):
  `wsl -d Ubuntu -- bash -lc 'cd "/mnt/c/Users/lukas/Desktop/CodingProjects/Rust Rewrite/Astryx Rust" && CARGO_TARGET_DIR=~/rustryx-target cargo test --locked -p rustryx-primitives'`.
  WSL 1 has no GPU and no display: headless runs draw on Mesa's software Vulkan.
- **Repository:** https://github.com/lukasgeciauskas/rustryx, public (made public for
  unlimited Actions minutes).
  Upstream Astryx (the specification) is at `../Astryx`.

### Carried into later milestones (recorded in each doc and in KNOWN_ISSUES)

| What | Waits for |
|---|---|
| The GTK picker on a Linux desktop: X11 placement, Wayland parenting, focus as it opens | A desktop session (WSL 1 opens no windows); its tests ran without a display |

## Performance: LAM ASM's budgets

Rustryx is LAM ASM's UI layer, and a study of LAM ASM (`../lamasm-perf-study`: `PLAN.md`,
`results/`; read only) measured it against today's React frontend and set budgets. The work
is planned in [`PLAN.md`](PLAN.md) (M20 stage 2, M22 stages 4 and 5, M23 stages 4 to 7).
This section holds the numbers, before and after, against those budgets; add a row when a
stage moves one.

Measured on the dev machine (Windows 10, 16 threads, 32 GB, RTX 3060, a 144 Hz display).
MB are MiB.

### The native app (`examples/lam-asm`, M23 stage 4)

`powershell -File tools/measure-native.ps1 -Exe target/release/lam-asm-example.exe` runs the
app five times with its window off every display (`LAM_ASM_HEADLESS=1`: no focus, no taskbar
button, no tray icon) and reports the time from starting the process to its visible window,
then 30 s of idle: CPU, memory, which threads ran and how often each was woken. Idle CPU is
read from the processor's cycle counter (`cyclePctOfOneCore`): the process's CPU clock only
sees a thread that is running when the timer ticks, 64 times a second, and reported 0 ms for
an app that woke 195 times a second. The tool also says what the compositor is doing
(`display`), because a cost that follows the frame rate can only be compared at one rate.

| Measure | Before (debug, the only build there was) | Now (release) | Budget |
|---|---|---|---|
| `cargo build --release` | rustc ran out of memory in `rustryx-theme` and died (0xc0000409) | builds: about 7½ min from clean with 8 jobs (2 min 10 s for the dependencies, 5 min 13 s for the workspace's crates and the link), 1 min 41 s after an edit to the app, at most 3.6 GB per rustc (the gallery: 7 min more, 6.3 GB) | builds |
| Time to the window | 597 ms (570 to 650) | 164 ms (162 to 186) since 2026-12-04 (fork patch R66 and the release build as a GUI program; 226 ms before in the same session) | ≤ 200 ms |
| Idle memory, working set | 71.6 MB | 57 to 60 MB | ≤ 60 MB |
| Idle memory, private bytes | 76.7 MB | 75 MB | |
| Idle CPU, share of one core | 2.9 % | 0.025 % since fork patch R51 (M20 stage 2). Before it, in release: 0.34 % by the same counter in the same session (the compositor at 62 Hz), and 3.0 to 4.5 % by the CPU clock at 144 Hz | ≤ 1 % (the study); ≤ 0.2 % (M20 stage 2) |
| Idle wakeups of the app's own threads | | none since R51. Before it 135 a second at 62 Hz (`main` 70, `VSyncProvider` 64), following the display's rate. The graphics driver's two threads wake 61 times a second either way | none |
| The executable | 60.1 MB | 36.8 MB (and an 80 MB `.pdb` beside it) | |
| `--snap` opens its scene in | 769 ms | 195 ms | |

- **The study's own numbers for the debug build** were a window in 128 ms, 77 MB and 1.7 %.
  Its script waited for `Process.MainWindowHandle`, and the example is a console program,
  whose console window is its first window; the app's window took 597 ms. Measure with
  `tools/measure-native.ps1`, which skips console windows.
- **Idle CPU met its budget with fork patch R51 (M20 stage 2), not with the release build.**
  While the app idled only two threads ran: `main` (2.6 % of a core at 144 Hz) and GPUI's
  `VSyncProvider` (0.4 %). The fork's Windows platform waited for every display refresh
  (`DwmFlush`) and invalidated every window (`RedrawWindow`), so the main thread took a
  `WM_PAINT` at the display's rate to find nothing to draw. Now a window asks for its
  frames and the vsync thread sleeps otherwise ("Idle and live updates" below).
- **Time to the window: 164 ms, within its 200 ms budget** (2026-12-04; 226 ms before in the
  same session). Where it went (`LAM_ASM_STARTUP=<file>` logs each step): DirectX device
  creation, about 130 ms a process in NVIDIA's driver, now made on its own thread while
  the platform starts (fork patch R66, about 26 ms); the console Windows started for a
  console program, about 21 ms before `main` (the release example is a GUI program now:
  `windows_subsystem = "windows"` in release; headless runs attach to the parent's console
  to print); GPUI's drag-and-drop helper, 20 ms, now beside the devices. The main thread
  still waits about 100 ms for the devices; the first frame takes 18 ms to draw and 37 ms
  to present.
- **The release picture is the debug picture:** `--snap --scene stats` writes the same PNG,
  byte for byte, from both builds.

### Idle and live updates (M20 stage 2)

An app with nothing to draw should run nothing. Measured on the LAM ASM example
(2026-12-01):

| Measure | Before | Now | Budget |
|---|---|---|---|
| Native, idle CPU (cycle counter, the compositor at 62 Hz) | 0.34 % of one core | 0.025 % | ≤ 0.2 % |
| Native, wakeups of `main` and `VSyncProvider` at idle | 70 and 64 a second | 0 and 0 | no timer or vsync wake-ups |
| Native, the same after a mouse move's frames end | | 0 and 0 (within 5 s; a hover's fade draws about 40 frames first) | |
| Browser, animation-frame callbacks in 10 s of idle | | 0, on the dashboard, the console, the statistics pages, an account and the scheduler | none |
| Browser, main thread busy while idle | | 0 % | |

- **Natively:** `powershell -File tools/measure-native.ps1 -Exe target/release/lam-asm-example.exe`.
  What still wakes in the process is the graphics driver (NVIDIA's `nvwgf2umx.dll`, two
  threads, 61 times a second, 0.025 % of a core together): the tool names a thread without
  a name by the module it started in.
- **In the browser:** `node tools/web-load.mjs --serve target/web/lam-asm --gpu --no-repeat
  --runs 1 --idle 10 --path '?signed-in#/console'` counts the page's `requestAnimationFrame`
  callbacks and its main thread's busy share once the load has settled
  (`--max-idle-frames 0` makes it a budget). The browser build already drew on demand;
  this is its first measurement.
- **The real window, checked without showing it** (the gallery off-screen, a mouse move
  posted to it, two captures compared, wakeups counted): a static page wakes nothing; a
  page with a spinner draws once a compositor frame (65 a second at 62 Hz) and no more; the
  Time page, whose clock ticks, wakes about 5 times a second; a mouse move draws its hover
  and the window is silent again within seconds.
- **The battery on phones** is not measured: it needs the devices (M23 stage 6).

**Forty account rows that change every second** (the example's fleet page with
`LAM_ASM_LIVE=40`, `?live=40` in the browser: a simulated backend read through the
live-data cache, every online account's equity and P/L moving on every answer). "Before" is
the page as first ported: the whole window one view, every row built.

| Measure | The React dashboard | Before | Now (rows windowed and kept, values in boxes) | Budget |
|---|---|---|---|---|
| Native, CPU a tick (all threads, cycle counter) | | 12.7 ms | 6.0 ms on Zed `c486b4e` (2026-12-05; 5.9 to 6.2 in two runs, 3.8 ms with four moving); 6.2 ms since 2026-12-04 (the shell kept, fork patch R68; numbers composed, R69; 8.6 ms before in the same session); 3.8 ms when four of the forty move | ≤ 2 ms |
| Native, the frame a tick draws | | 11.5 ms: render 3.6, layout 6.2, paint 1.5 | 7.7 ms: render 1.7, layout 4.4 (the kept rows are drawn there), paint 1.3; present 0.15. 4.2 ms when four of the forty move | |
| Native, the page redrawn with nothing changed (a hover) | | 4.7 ms: render 2.6, layout 0.7, paint 1.3 | | |
| Native, Home with the same feed (four tiles change) | | 2.6 ms a frame | | |
| Browser, main thread busy at one tick a second | 3 % at one poll every 2 s, 23 accounts | 2.8 % | 2.0 % (20 ms a tick; one animation frame a tick) | ≤ 3 % |
| Browser, the same with a 4x slower CPU | | 14.4 % | 10 % | |

- **Where a native tick goes: layout, because a number that changes is laid out again.**
  GPUI keeps its layout tree between frames (a page redrawn with nothing changed spends
  0.7 ms there). A text is a measured node, and one whose string changed is dirty together
  with every ancestor, so each row with a changed number lays its grid out again: about
  180 µs a row.
- **It is not text shaping.** That was the first guess (and what commit `366514f`'s notes
  say): GPUI's DirectWrite path builds a text format and a layout object for every line.
  A benchmark in the fork (`direct_write::tests::shaping_cost`, run by hand) says a short
  line costs 11 µs in Segoe UI, 10 in Consolas and 14 in Inter, of which the two objects
  are 0.9 µs. Shaping the 115 numbers of a tick is 1.6 ms of the 11.5.
- **Proved by taking the numbers out of the layout:** with each number painted in a box
  sized by its style (a `canvas` that shapes the line when it paints) the same tick's
  layout fell from 6.2 to 1.25 ms and the frame from 11.5 to 8.7 ms, with the same picture.
  It is not in the example: text drawn that way is missing from the accessibility tree and
  from the headless element tree, and could never be selected. The form to build is in
  GPUI's text element: a text sized by its box and aligned when painted, so its string is
  no part of the layout.
- **Values in boxes** (`rustryx::primitives::value_text`, fork patch R53, on the fleet's
  four money columns; `LAM_ASM_LIVE_BOXED=0` turns it off to compare). A boxed text's
  string reaches no layout node, so a new number lays nothing out. Measured in one build,
  all forty accounts moving, 22 rows in view:

  | | Ordinary text | Values in boxes |
  |---|---|---|
  | Rows not kept (`LAM_ASM_LIVE_KEEP=0`) | 8.8 ms: render 3.0, layout 4.1, paint 1.35 | 7.6 ms: render 4.4, layout 1.5, paint 1.3 |
  | Rows kept | 8.6 ms: render 1.7, layout 5.3, paint 1.35 | 7.7 ms: render 1.7, layout 4.4, paint 1.3 |
  | Rows kept, four of forty moving | 4.4 ms | 4.2 ms |
  | CPU a tick (cycle counter, plain release) | 10.3 ms | 9.4 ms |

  Layout itself falls from 4.1 to 1.5 ms, as the experiment said it would. The frame
  falls by 1 ms, not 3, because a boxed text is shaped when it is built: the 1.4 ms of
  shaping about ninety changed numbers moved from the layout phase into rendering (and
  with kept rows both are counted under layout, where kept views are drawn). The browser's
  tick is 2 % of the main thread either way.
- **What a tick of forty changed rows is made of now (7.7 ms):** the shell 1.7 ms (render
  1.05, layout 0.24, paint 0.36: measured on a page with nothing else, same feed);
  shaping the changed numbers about 1.4 ms (12 to 15 µs each, the platform's cost);
  building the 22 rows in view, the tiles and the table's header about 1.9 ms (a row is
  about 80 µs: seven cells, a badge, a status dot); the page's layout 1.3 ms and its paint
  1 ms. A tick in which four rows change is 4.2 ms: the same without most of the rows and
  the shaping.
- **When few rows change, kept rows** (`Table::keep_rows`, now on the example's fleet; M22
  stage 4): with four of forty accounts moving on each answer (`LAM_ASM_LIVE_MOVING=4`) a
  tick's frame is 4.5 ms (render 1.7, layout 1.5, paint 0.95) against 7.2 ms without
  (`LAM_ASM_LIVE_KEEP=0`). With all forty moving there is nothing to keep: 8.5 ms either
  way, the rows' rendering only moves from the render phase into layout, where kept views
  are drawn.
- **Windowing the rows** (now in the example) builds the 22 rows the window shows instead
  of forty. A column with its own `render_cell` must promise it keeps the row's height
  (`TableColumn::fixed_height()`, public since this stage; upstream keeps that switch to
  its plugins), and the table needs a parent with a definite height. The table's header is
  not pinned: it scrolls away with the rows (KNOWN_ISSUES).
- **The rest is the whole window drawn again:** the shell (sidebar, top bar, the palette's
  and dialogs' closed states) is about 1.6 ms of every frame.
- **How it was measured:** `LAM_ASM_LIVE=40 LAM_ASM_ROUTE=mt-stats` with
  `tools/measure-native.ps1` for the CPU a tick (the share of a core, times ten, at one
  tick a second), and a build with `--features profiler` and `LAM_ASM_FRAMES=frames.log`
  for the phases (`rustryx::primitives::frame_times`, from GPUI's profiler). The redraw
  with nothing changed is a mouse move posted to the off-screen window four times a second.
  In the browser: `node tools/web-load.mjs --serve target/web/lam-asm --gpu --no-repeat
  --runs 1 --idle 20 --path '?live=40&signed-in#/mt-stats'` (`signed-in` since the page's
  shell became the sign-in form).
- **Scrolling five thousand rows** (M22 stage 4; the example's History tab,
  `LAM_ASM_ROUTE=mt-stats/FTMO-01/history`, a wheel notch posted sixty times a second to
  the off-screen window, release with `--features profiler`): 5.7 ms a frame (render 3.05,
  layout 0.9, paint 1.37), worst 10 ms, so every frame fits a 60 Hz display and most a
  144 Hz one. It was 7.4 ms (render 4.45) while the table keyed all five thousand rows
  again on every frame; their identities are kept now for data that is the same `Rc`.
  What is left of a frame is the whole window drawn again (the shell is about 1.6 ms).
- **The native network clients** (M22 stage 4; `--features net` on the example): the
  executable grows from 32.6 to 36.0 MB and the working set from 60.8 to 61.7 MB; idle is
  unchanged (no thread of the client wakes); the window opens as soon as before (250 ms
  against 243, medians of five) when `net::install_http_client` runs after the first frame,
  and about 15 ms later when it runs before the window.
- **Long charts** (M22 stage 4): a line of fifty thousand rows costs 3.9 ms of layout each
  time its chart is drawn. `Chart::max_points(900)` thins it once, in 1.7 ms, and the
  layout is then 65 µs (`cargo test -p rustryx-charts --release --lib -- --ignored
  thinning_cost --nocapture`).
- **The shell kept, numbers composed (2026-12-04; fork patches R68 and R69).** The sidebar
  and top bar are kept views sized by their content (`Entity::kept()`), handed the inputs
  they draw from and marked stale when those change: the shell alone 1.66 to 0.74 ms a
  frame. On Windows a line of only digits, separators and a sign is composed from glyphs
  shaped once (24 % of a tick's busy time was DirectWrite shaping). All forty moving:
  CPU a tick 8.62 to 6.17 ms, the frame 7.48 to 5.14 ms (render 1.03, layout 2.73, paint
  1.10); four moving 4.85 to 3.82 ms; the browser's tick 1.9 to 1.7 % of the main thread.
  What is left between 6.2 ms and 2 ms (about 1 ms is present and driver time outside the
  frame): a changed row draws all its cells again (about 2.5 ms; GPUI would have to
  replay a reused parent around a child drawn again, or cells be kept views exempt from
  the rule that drawing a cached view draws everything cached inside it), the page laid
  out again for the tiles' numbers (0.7 ms; a box that lays out again only when its text's
  width changes), the table (1 ms) and the rest of the shell (0.3 ms). Even with all of
  them, a tick would be near 3 ms.
- **The 2 ms budget is not met and the cuts so far say what it would take.** Done: rows
  windowed, rows kept, values in boxes (12.7 to 9.4 ms of CPU a tick; 5.2 ms when few rows
  change). What is left, largest first:
  - *The shell as kept views* (1.7 ms of every frame, on every page). A view GPUI keeps
    (`AnyView::cached`) must be given its size, and the sidebar and the top bar take theirs
    from their content (the sidebar's width is animated by `AppShell`). The general form
    is a fork patch: a kept view sized by its content, which hands its parent the layout
    subtree of its last draw instead of a fixed box. The page's content cannot be the kept
    one instead: a view that is drawn again takes its ancestors with it.
  - *Shaping* (1.4 ms): a floor of the platform's shaper for strings that changed. Numbers
    could be put together from glyphs kept per digit, which is only right for fonts whose
    digits and separators neither kern nor substitute; it would have to check that.
  - *A row's build* (about 80 µs) and *the page's paint* (1 ms): GPUI builds and paints
    every element of a view that changed.
  With all of them a tick of forty changed rows would be near 4 ms, not 2. **Decided by
  the owner (2026-12-01): the tick stays where it is** (under 1 % of a core; the browser
  inside its budget) and the work moves on to items 5 to 7. The cuts above are M20's, for
  when a page needs them.

- **Re-measured on Zed `c486b4e` (2026-12-05, release with `--features profiler`, all forty
  moving):** a tick's frame 4.7 to 5.0 ms (render 1.0, layout 2.45 with the kept rows drawn
  there, paint 1.0), present 0.11 ms; CPU a tick 6.0 ms, so about 1 ms goes outside the frame.
  Four moving: 2.8 ms (render 1.0, layout 1.0, paint 0.55). The rebase changed nothing here.
- **Why a changed row draws all its cells (the next cut, fork patch R71).** `prepaint_view`
  (`gpui/src/view.rs`) sets `window.refreshing` while a cached view draws again, so no cached
  view inside it may reuse its last frame. Upstream needs that: when an ancestor was reused
  whole, a nested view's recorded ranges point into an older frame. R71 would stamp each
  view's ranges with the frame that recorded them and let a nested view reuse ranges recorded
  in the frame just drawn, keeping `refreshing` for a window-wide refresh.
  - **Built and measured the same night, on branches only** (fork `astryx-r71` at `fc7c852`,
    Rustryx `kept-cells`: `TableColumn::keep_cells(same)`, the example keeping its Account,
    Status and Balance cells; `LAM_ASM_LIVE_KEEP_CELLS=0` compares): a tick's frame 4.75 ms
    without kept cells, 4.43 ms with, about 0.3 ms (7 %), far less than estimated. A kept cell
    is a view with its own bookkeeping, and the moving cells and the row still draw.
  - **And a limit:** a row reused whole leaves its cells' recorded ranges behind, so the first
    time it draws again its kept cells draw too; cells replay only while their row draws on
    consecutive frames (the forty-moving case, not a sparse one). Lifting that means rebasing
    nested views' ranges whenever an ancestor is reused, deep in GPUI's caching.
  - So R71 is not on `main`: the owner decides (`../missed questions.md`). With it, R72 (a text
    box that lays out again only when its width changes, which needs tabular figures in the
    tiles) and the present path, the tick would still be near 3 to 4 ms, not 2.

### The browser build (`examples/lam-asm`, M23 stage 5)

`cargo xtask web --app lam-asm --release --no-serve` builds it and writes the linker's map
beside cargo's module. Two tools read the result, both with Node's built-ins only:

- `node tools/wasm-size.mjs target/wasm32-unknown-unknown/wasm-release/lam-asm-example.wasm
  --map target/wasm32-unknown-unknown/wasm-release/lam-asm-example.map --compressed` says
  what is in the module (`--max-brotli <bytes>` fails over a budget).
- `node tools/web-load.mjs --serve target/web/lam-asm --gpu --network fast4g --cpu 4 --floor`
  says how it loads, in headless Chrome: the directory served as a static host serves it
  (brotli, revalidated caching), a fresh browser profile for each cold load, then reloads
  from the service worker's cache. "Interactive" is the moment the app says its first
  frame is drawn (`rustryx_primitives::web_start::announce_first_frame`, the page's
  `rustryx:interactive` mark). `--max-interactive`, `--max-repeat` and `--max-transfer`
  fail over a budget.

"Before" is commit `614a8e1` (the morning of 2026-12-01); medians of three runs on the dev
machine's GPU (the app picks WebGPU there).

| Measure | The React PWA today | Before | Now, a browser with WebGPU | Budget |
|---|---|---|---|---|
| First download, brotli | 291 KB | 3.96 MB (the module 3.94 MB, 15.84 MB raw) | 1198 KB on 2026-12-08 (the main module 1109 KB of wasm, Inter as one variable file of 58 KB); 1265 KB on 2026-12-05 (the main module 1119 KB of wasm; 1281 KB after the rebase, before its cuts); 1.24 MB, 1268 KB at v0.3.0 (the main module 1.10 MB, 3.79 MB raw, its pages and closed dialogs in lazy parts, its text the browser's; three weights of Inter 113 KB; its JavaScript 17 KB; the page 6 KB), then 157 KB of fonts once the app has drawn | ≤ 2.5 MB (the owner: toward 1 MB) |
| First paint of the shell | 616 ms cold, 60 to 212 ms warm | 400 ms | 380 to 480 ms, where an empty page paints at 304 to 396 ms in the same browser | ≤ 300 ms |
| Interactive, a 50 Mbit/s connection | | | 1.07 s | ≤ 1.5 s |
| Interactive, no network limit | | 0.63 s | 0.54 s | |
| Interactive, "Fast 4G" with a 4x slower CPU | | about 5.9 s | 2.62 s (the app; the sign-in shell is usable at about 0.4 s) | ≤ 3 s |
| Interactive, repeat visit | | 0.16 s (0.54 s with the 4x slower CPU) | 0.12 s (0.39 s) | ≤ 1 s |

A browser without WebGPU loads the other module, which keeps the WebGL2 fallback: 3.36 MB to
download (the module 3.22 MB, 12.84 MB raw), interactive in 6.61 s on "Fast 4G" with the
slower CPU and in 0.92 s on a repeat visit there. Its start is the slow part: after
the last byte it takes 2.5 s on that CPU (0.9 s from the cache) before the app runs, where
the WebGPU module takes 0.13 s, because naga translates the shaders to GLSL and the browser
compiles them, on the main thread, at every start.

The steps, each measured (the module's brotli size, and "Fast 4G" with the slower CPU):

| Step | Module | Interactive |
|---|---|---|
| `614a8e1`, the start | 3.94 MB | about 5.9 s |
| No translated catalogs, no collation tables (`locales`, `collation`) | 3.58 MB | 5.50 s |
| The page: preloads, the response straight to the compiler, the worker registered late | 3.58 MB | 5.24 s |
| PNG as the only image decoder (fork patch R49, `image-formats` off) | 3.37 MB | |
| A WebGPU-only module, picked by the page (fork patch R50, `webgl` off) | 2.91 MB | 4.41 s |
| The fonts as files the page fetches (`bundled-fonts` off; Inter and JetBrains Mono) | 2.77 MB, and 113 KB of fonts beside it | 4.35 s |
| The live-data layer, the network, long tables and charts, kept rows, values in boxes (M20, M22 stage 4; measured 2026-12-01 at `299958e`) | 2.86 MB (2994 KB transferred in all) | |
| Text selection, zoom and safe areas, tapes (M22 stage 5, M23 stage 7; measured at `17d1780`) | 2.88 MB (3014 KB transferred in all; 11.27 MB raw) | 4.46 s |
| The sign-in as the page's shell (`6ca171a`; measured again 2026-12-02 beside the next row, `?signed-in`) | 2.81 MB (3016 KB transferred in all; 11.27 MB raw) | 4.42 s |
| Regular expressions through the browser's `RegExp` (`rustryx-regex`, fork patch R57; 2026-12-02) | 2.62 MB (2821 KB transferred in all; 10.40 MB raw); the WebGL2 module 3147 KB | 4.18 s |
| Time zones through the browser's `Intl` (`rustryx_intl::Zone`; 2026-12-02; measured with the row above's build beside it, which read 4.41 s that time) | 2.56 MB (2758 KB transferred in all; 10.14 MB raw); the WebGL2 module 3083 KB | 4.33 s |
| Dates, times, ranges, instants, relative times and display names through `Intl` (2026-12-03; beside the row above's build, which read 4.28 s) | 2.34 MB (2542 KB transferred in all; 9.11 MB raw); the WebGL2 module 2867 KB | 3.98 s |
| SVG and images drawn and decoded by the browser (fork patch R58; 2026-12-03; beside the zones build, which read 4.25 s) | 2.04 MB (2233 KB transferred in all; 7.75 MB raw); the WebGL2 module 2561 KB | 3.62 s |
| Binaryen's `wasm-opt -O1` (2026-12-03; beside the row above's build, which read 3.64 s) | 2.04 MB (2226 KB transferred in all; 7.49 MB raw); the WebGL2 module 2552 KB | 3.65 s |
| Step 3's prototype: Scheduler, Settings and AI Review as lazy chunks (`--split`; 2026-12-03; the unsplit build beside it read 3.50 s) | 1.67 MB (1856 KB transferred in all; 6.00 MB raw); chunks of 98, 218 and 294 KB; the WebGL2 module 2187 KB | 3.14 s |
| Step 3: every page but home as a lazy part, prefetched after the first frame (the default build; 2026-12-03; `--no-split` beside it read 3.59 s) | 1.47 MB (1649 KB transferred in all; 5.18 MB raw); parts of 62 to 331 KB; the WebGL2 module 1981 KB | 2.90 s |
| Step 4: text shaped and drawn by the browser (fork patch R59, the example's `browser-text`; 2026-12-03; the cosmic-text build beside it read 2.89 s) | 1.16 MB (1336 KB transferred in all; 4.05 MB raw); the WebGL2 module 1666 KB | 2.62 s |
| The shell's closed dialogs as a lazy part; numbers, plurals, lists and units through `Intl` (2026-12-04; the build before read 2.74 s that day) | 1.10 MB (1268 KB transferred in all; 3.79 MB raw) | 2.62 s |
| The rebase onto Zed `c486b4e` (2026-12-05: jiff 0.2 and its zone database came with it), then jiff and `url` out of GPUI's browser build (fork `993b5bd`, `6d43bf6`) and normalization from the page (`rustryx_intl::normalize`) | 1119 KB of wasm (1265 KB transferred in all; 3.82 MB raw); 1281 KB after the rebase alone | 2.50 s |
| 2026-12-08, the four planned cuts, measured one after another against the same morning's build (1267 KB transferred, 1121 KB of wasm). Interactive times that day swung with the machine's load (another session's tests and a game on the GPU: the same build read 2.72 to 6.46 s on "Fast 4G"), so the cuts are compared by bytes, and by the start without throttling (interactive 792 ms before, 770 ms after; the start's own cost the same in every build) | | |
| 1. Fonts, **kept**: Inter as one variable file for 400 to 700 (fork patch R73: a variable face draws its weight range in browser text; `tools/fetch-fonts.mjs --variable`, `tools/woff2.mjs`), where the first screen fetched three static weights. 147 KB raw, 58 KB with brotli, against 116 KB; Inter 700 (39 KB) no longer comes later either. woff2 was 61 KB against 59.7 KB for the TTF with brotli, and GPUI reads the font's tables itself, so the page keeps TTF. Natively the four static files stay in the binary. Chrome and Firefox draw the same text (glyph edges differ by antialiasing only) | 1120 KB of wasm (1209 KB transferred in all) | |
| 2. The account menu and the mobile navigation sheet as a lazy part, **not kept**: `MenuList::render` and `BottomSheet`'s `render_sheet` stay in the main module whatever the shell does, since selectable text's context menu (`SelectableText` → `with_context_menu`) and `Popover` reach them on the home screen. Removing the account switcher and both mobile drawers outright (an experiment, not a change) took the main module from 1147.0 to 1141.6 KB with brotli: 5.4 KB at most, less with a part's trigger and loader | (1209 KB) | |
| 3. gpui_web's Unicode tables through the page's `RegExp`, **kept** (fork patch R74): unicode-properties' and unicode-script's tables (46 and 27 KB raw) leave the main module, 74 KB raw; the classification agrees with the crates' tables on every code point both know, and emoji, CJK, Hangul, Arabic and Hebrew typed in the palette draw pixel for pixel as before | the WebGPU module 1147.0 → 1137.1 KB with brotli (−9.9 KB; the WebGL2 module −12.5 KB) | |
| 4. `Tokens::set` by a binary search of the sorted names, **kept**: 14,394 instructions → 1,710, the main module 3,854 → 3,826 KB raw, but only 1137.1 → 1135.8 KB with brotli (−1.3 KB): the match's string comparisons were repetitive and compressed well. `Tokens::get` (5,258 instructions) is the same kind of match, left as it is | 1109 KB of wasm (1198 KB transferred in all; 3.83 MB raw) | |

- **Before's times are for the same moment as now's.** The page of that commit took its
  splash away when the module's `init` returned, which is 0.2 s (0.7 s on the slow CPU)
  before the app's first frame: WebGPU's device and pipelines come first. Measured with
  today's module, which is 374 KB smaller, that page was interactive in 5.50 s on "Fast
  4G"; the 374 KB add 0.4 s there.
- **What moved the download:** the example builds without `rustryx`'s default features
  now (the owner's choices): no translated catalogs (`locales`) and no ICU collation tables
  (`collation`, new; tables sort by `rustryx::i18n::plain_compare`), together 387 KB of
  brotli; no image decoder but PNG (`image-formats`, fork patch R49), 216 KB; and, in the
  module a browser with WebGPU loads, no WebGL2 path (`webgl`, fork patch R50), 468 KB.
- **Fonts are files, not bytes in the module.** The example builds without
  `bundled-fonts` (new: `rustryx-theme`'s fallback faces and each theme's own) and brings
  LAM ASM's typefaces, Inter and JetBrains Mono, one file a weight holding Latin, Greek and
  Cyrillic (`tools/fetch-fonts.mjs`: 94 and 70 KB, 39 and 31 KB with brotli, a third of the
  full fonts). Natively they are in the binary. In a browser the page fetches them
  (`web/app.json`'s `fonts` and `fonts_later`; since 2026-12-08 Inter is one variable file in
  the browser, 58 KB, fork patch R73): Inter's three weights of the first screen
  beside the module, Inter's bold and JetBrains Mono once the app has drawn
  (`web_start::page_fonts`, `later_fonts`). The first download barely moved (31 KB less):
  Inter with three scripts is twice the Latin-only Figtree it replaces. What it buys is
  the right typefaces, Greek and Cyrillic that draw at all (Figtree has neither, and a
  canvas has no system fonts to fall back to), and fonts a browser caches apart from the
  app.
- **Two modules.** `cargo xtask web --app lam-asm --release` builds the example twice
  (`web/app.json`'s `webgpu_module`): with its default features and with none, as
  `lam-asm-example-webgpu`. The page starts downloading the WebGPU one where the browser has
  `navigator.gpu`, asks for an adapter beside it (the answer takes 0.2 to 0.4 s in a cold
  browser, so the download doesn't wait for it), and starts over on the other module where
  there is none. If the WebGPU module cannot start after all, GPUI's
  `gpui:graphics-unavailable` event makes the page remember that for the version and reload
  onto the other. `web-load --simulate no-webgpu` and `--simulate webgpu-fails` run both
  paths. Since fork patch R72 (2026-12-08) a WebGPU device lost after the app has drawn does
  the same (`gpui:graphics-lost`), and the page tells a module with the fallback to start on
  WebGL2 (`window.gpuiBackend`), so a single-module app recovers too
  (`tools/checks/webgpu-lost-init.js` simulates the loss; CI's Linux Chrome has a real one, and
  its web job checks the reload: `33963c9`, two loads, 165 colours on the reloaded page).
- **What moved the time:** the page (`tools/web-template`). The module and its script are
  preloaded, so both downloads start with the page instead of after the script ran; the
  response goes straight to `WebAssembly.instantiateStreaming`; the service worker
  registers once the app runs. With the same module that is 0.25 s on "Fast 4G".
- **The shell** is the app's frame as plain HTML and CSS (`examples/lam-asm/web/shell.html`:
  the header, the side navigation, the content panel and its cards, measured from
  `--tree`), with the download's bar in it. It paints with the page. The 300 ms budget
  cannot be read off this harness: a cold navigation in headless Chrome paints even an
  empty page at about 350 ms (`--floor`), and the shell is within 50 ms of that.
- **On a slow link the bytes are nearly all of it.** After the last byte the app starts in
  0.12 s and draws in another 0.6 s on the 4x slower CPU (0.03 s and 0.12 s at full speed).
  Compiling is not the cost: V8 compiles each function when it is first called. So 3 s on
  "Fast 4G" (about 1 MB a second, 165 ms a round trip) needs a module near 2 MB, whatever
  the page does.

What the module holds (2026-12-01): 11.41 MB of code in 41,033 functions and 5.33 MB of
data. A generic function counts for the crate that instantiated it. The last columns are a
group's code and data compressed on their own, and its share of the 4.71 MB those parts sum
to (a little more than the module's own 3.94 MB, since a group compressed alone cannot
borrow from its neighbours).

| Group | Code, KB | Data, KB | Brotli alone, KB | Share |
|---|---|---|---|---|
| rustryx-components | 2,299 | 158 | 680 | 14.1 % |
| ICU4X (dates, numbers, plurals, collation) | 220 | 1,874 | 602 | 12.5 % |
| wgpu, naga, glow (the renderer and its shader compiler) | 1,525 | 173 | 521 | 10.8 % |
| gpui | 1,379 | 340 | 489 | 10.1 % |
| Text shaping and font reading (cosmic-text, harfrust, swash, skrifa, Unicode tables) | 1,469 | 337 | 459 | 9.5 % |
| SVG and paths (resvg, usvg, tiny-skia, lyon) | 1,007 | 45 | 295 | 6.1 % |
| Image decoding (`image`: PNG, JPEG, GIF, WebP, TIFF, OpenEXR, QOI) | 806 | 201 | 266 | 5.5 % |
| rustryx-i18n (CLDR tables, 30 translated catalogs) | 268 | 666 | 251 | 5.2 % |
| regex, fancy-regex | 580 | 331 | 234 | 4.8 % |
| rustryx-theme (579 KB of its data are two font families) | 97 | 607 | 192 | 4.0 % |
| rustryx-primitives | 469 | 1 | 161 | 3.4 % |
| The app itself | 338 | 69 | 115 | 2.4 % |
| std, core, alloc | 196 | 42 | 87 | 1.8 % |
| jiff (the time zone database) | 44 | 241 | 76 | 1.6 % |
| rustryx-markdown, -lab, -charts, -syntax | 435 | 83 | 194 | 4.0 % |
| Everything else | 502 | 289 | 195 | 4.1 % |

- **Fonts are 4 %, not the bulk.** The example sets one theme, so link-time optimization
  already drops the other six themes' tables and fonts; what is left are Figtree and
  JetBrains Mono at four weights each (579 KB raw; fonts barely compress).
- **Locale data is the largest data:** ICU's collation tables 1,031 KB, its date and time
  patterns 675 KB, rustryx-i18n's CLDR tables and catalogs 666 KB, the time zone database
  221 KB. LAM ASM's UI is English only today.
- **Icons are 15 KB** (61 SVGs). The SVG renderer that draws them is 295 KB compressed.
- **Themes as data would save little here:** rustryx-theme without its fonts is 28 KB of
  data and 97 KB of code (`Tokens::set`, one match over every token name, is 39 KB).
- **Charts, lab, Markdown and syntax together are 4 %**, and rich text isn't linked at all.
  Loading them later moves little; the weight is the platform under every screen (renderer,
  text, SVG, images, GPUI: 42 %), locale data (19 %) and the components (14 %).
- **Generic instances are 47 % of the code** (5.37 of 11.41 MB): GPUI's `render_view` (118
  copies, 319 KB), `Drawable`'s four methods (201 copies each, 366 KB), `App::update_entity`'s
  closure (571 copies, 192 KB), `Window::use_keyed_state` (109, 90 KB), drop glue (3,572,
  226 KB), slice sorts (97 each, 291 KB), hashbrown's rehash (197, 123 KB).
- **The renderer carries a shader compiler for WebGL2:** naga (570 KB of code) reads WGSL
  and writes GLSL at run time, under wgpu-core (318 KB) and wgpu-hal's GLES backend
  (131 KB); the WebGPU path needs none of the three. gpui_wgpu also holds four variants of
  its shader source (296 KB of data).
- **Decoders LAM ASM doesn't need:** JPEG (267 KB of code), WebP (124), OpenEXR (94), TIFF
  (59), GIF and QOI come with GPUI's `image` features. LAM ASM shows one kind of image, a
  backtest's graph, a PNG (47 KB).
- **The two web budgets pull against each other.** Chrome's "Fast 4G" delivers about 1 MB a
  second, so 2.5 MB takes about 2.5 s to arrive, before any start-up work on a 4x slower
  CPU. Interactive within 3 s there needs less than 2.5 MB on the path to the first screen.
- **The table above is the module of `614a8e1`,** before the first cuts; run the tool again
  for today's.

### Scrolling (LAM ASM's 100× run, attempt 15, 2026-12-16)

LAM ASM's heaviest pages drop nearly every frame of a scroll at 200 Hz: a scroll notifies the view that
paints the scroll area (the root), so every step builds, lays out and paints the whole page, and a kept
view (R68) moved by a scroll is drawn again because its bounds changed. Rustryx's own bench and ledger
for it are in [`docs/perf/100x`](perf/100x/README.md) (`app_shell::scroll_bench`). On it (debug build,
GPUI's test platform, other builds running; two runs each):

| The page in AppShell's scroll area | Scroll frame p50 | p95 | Page built |
|---|---|---|---|
| Drawn inline in the root's render (LAM ASM today) | 53.8-54.1 ms | 63.5-63.8 ms | every frame |
| A kept view (R68) | 53.8-56.0 ms | 63.1-67.3 ms | every frame |
| A kept view replayed moved (fork patch R75, `Window::set_moved_view_reuse(true)`) | 4.7-4.9 ms | 6.6-8.1 ms | once (its first frame, 62-66 ms) |

- R75 is a prototype behind a switch that is off; its limits are in `docs/gpui-fork.md`. An app turns it
  on with `window.set_moved_view_reuse(true)` and draws its page as a kept view (`entity.kept()`) inside
  AppShell; AppShell needs no change for that (a kept view is a child like any other).
- A scroll area as a view of its own would not by itself spare the page: `notify` marks the notified view's
  ancestors dirty too, and the root view is drawn on every frame, so the page built in the root's render is
  built again whoever is notified. What spares it is the page as a kept view that the scroll only moves.
- What the 4.7 ms still holds: the root's render (AppShell and its navs, not kept in the bench) and the
  replay, which inserts every primitive the page painted (all of it, mostly clipped away). Next: replay only
  the primitives that land in view, and the navs as kept views.
- **Its third step (2026-12-17, `b197e19`)**: the wider draw happens only while the view is scrolled (from the first
  frame a scroll moves it until 2 s after the last, `MOVED_REPLAY_HOLD`). Until then every draw of a kept page
  painted the whole page, in view or not: LAM ASM's phone-sized Home took 190 ms more for a cold load's first
  data frame (4× CPU) and 70 ms for a warm one's. The first step of a scroll now draws the page once, as the
  bench's table counts it. A first version without the hold drew the page twice for each change during a
  scroll (as it shows, then wider), and lost half the gain on LAM ASM's heavy pages.
- **Its second step (2026-12-17, `6a3c8fa`, `c3e96a4`, `9ff11a2`)**: the replay copies only the primitives that land
  in view (each recorded once, shared between frames with its offset), and replays paths, accessibility
  nodes and inner scroll containers, which kept LAM ASM's pages from it: their charts are paths, and a
  browser's accessibility mirror is always on (gpui_web), so the first step never replayed a LAM ASM page in
  a browser. An app's frame must not be notified by its own scrolls for the page to stay kept: LAM ASM draws
  its frame (AppShell) in a view of its own, so the scroll notifies that view, and marks the page stale on
  any notify of its app (its `shell::FrameView` and `shell::PageView`). Known limits: a hover under a
  pointer that stays still while the page moves waits for the next pointer move (LAM ASM draws the page once
  more 200 ms after a scroll settles); a listener reading the window's mouse position sees the unmoved one.
  In a browser the accessibility mirror rewrote every node of the moved view each frame (a third of a scroll
  frame on LAM ASM's Analytics); a node that moved with its parent is now left as it is, and text painted
  outside a page's own nodes hangs under its nearest node, so an app gives its page's box a node (LAM ASM: a
  `Pane`) for that text to move with it.

## The owner's standing instructions

- **A 1:1 replica.** Every upstream prop, behavior and FR item is ported. Where
  GPUI lacks something, build it (in this layer, or as a fork patch) rather than
  defer it: the inline text flow, the focus traps, the press model and the text
  field context menu were all invented this way. Defer only to a milestone
  that builds the missing dependency, and record it as `RustApi::Pending` or in
  the table above.
- **Finish a whole section.** A milestone is done when everything in it works,
  including items earlier milestones carried into it. Don't stop halfway, and
  don't leave stale "lands in Mx" notes behind (grep for them before closing a
  milestone).
- **Permissions.** Ask before installing software or accepting any agreement.
  Don't capture other apps' windows; only the gallery, and only headless (above).
- **Privacy.** The owner's email never goes to an outside service.
- **Publish the gallery after each milestone.** Once a milestone is closed and its CI is
  green, run `cargo xtask deploy --scope lamit`: it builds the browser gallery in release
  and publishes it to https://rustryx-gallery.vercel.app (the `rustryx-gallery` project of
  the "lamit" Vercel team) through the logged-in Vercel CLI.
- **Commits.** Each stage: run the gate, then commit and push to `main` with the
  global git identity. Messages end with the attribution lines the session
  supplies (`Co-Authored-By: ...`). Never commit a
  `gpui-local` `[patch]` block.

## Workflow per stage

1. `cargo run -q -p rustryx-cli -- component <Name> --dense` for the props, then
   read `../Astryx/packages/core/src/<Name>/` and
   `../Astryx/docs/specs/components/<Name>/<Name>.spec.md`. Number the tests after
   the FR items.
2. Implement in `crates/rustryx-components-core/src/<module>/` (the Table and Power Search in
   `crates/rustryx-table`, Chat and Markdown in `crates/rustryx-chat`), with every prop mapped
   in a `ComponentDoc` (registered in `crates/rustryx-components/src/doc.rs`) and a gallery
   example in `examples.rs`.
3. Tests: `#[gpui::test]` with a host view; see the patterns in
   `overlay/menu_tests.rs`, `overlay/lightbox_tests.rs` and
   `overlay/palette_tests.rs`.
4. Look at it: temporarily default an example open (mark the line
   `// TEMP-SCREENSHOT`), `cargo build -p rustryx-gallery`, then
   `$env:GALLERY_PAGE='overlays'; $env:GALLERY_SCROLL='400'; powershell -File
   tools/capture-window.ps1 -Exe target/debug/rustryx-gallery.exe -Out <png>
   -WaitSeconds 20`, read the PNG, and revert (grep `TEMP-SCREENSHOT` must find
   nothing).
5. Update `PLAN.md` (the milestone's notes), `KNOWN_ISSUES.md` and this file.
6. The gate, in this order, with fmt's check last:
   - `cargo fmt --all`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo test --workspace`
   - `cargo xtask codegen --check`
   - `cargo build -p rustryx-gallery --target wasm32-unknown-unknown`
   - `cargo build --release -p rustryx-lam-asm-example` (2 to 6 minutes once its
     dependencies are built; the gallery's release build is CI's)
   - `cargo fmt --all -- --check`
7. Commit, push, and watch CI: `gh run list --limit 3`, `gh run watch <id>`.

## Lessons from the v0.4.1 and v0.5.0 session (2026-12-08)

- **Lint the fork's browser crates for wasm** (`docs/gpui-fork.md`, "Working on a patch"): on the
  fork's stable toolchain with `--no-default-features` (gpui_web's `multithreaded` needs
  nightly). Zed never lints them for the browser, so Zed's own code can trip a lint there: allow
  it with a comment rather than change it.
- **LAM ASM's account data streams only on `/ws/view/<account>`** (one socket an account; the
  `welcome`'s `live` is JSON inside a string). `/ws/browser` only switches watched PCs to
  1-second reports, which a view socket already does. Natively the handshake needs the session's
  `Cookie` and an `Origin` whose host is the Worker's (`net::listen_with`).
- **Bytes saved raw are not bytes saved on the wire.** `Tokens::set`'s `match` on every name was
  28 KB of code and 1.3 KB with brotli: string comparisons repeat. Compare a cut by its brotli
  size (`node -e` with zlib's brotli at quality 11 on the module) before estimating.
- **An upper-bound experiment must let the optimizer see the constant.** `std::hint::black_box(false)`
  keeps the code it guards in the module; a plain `false` removes it.
- **What keeps a function in the main module** can be read from the named split module: a
  walrus-based walk of calls and table entries (a scratch tool, 2026-12-08) showed selectable
  text's context menu reaching `MenuList` and `BottomSheet` from the home screen.
- **Google Fonts does not answer a variable range the same way twice:** the same request came
  back cut to 400–700 and as the whole 100–900 axis on the same day. `fetch-fonts.mjs --variable`
  cuts a wider axis with fontTools.
- **Timing the browser build needs a quiet machine.** With another session's tests and a game on
  the GPU the same build read 2.7 to 6.5 s on "Fast 4G"; compare builds back to back, and by
  their start without throttling when the machine is busy.
- **`cargo test -p gpui_wgpu` in the fork needs `--features test-support`:** its dev-dependency
  turns on gpui's `bench-support` alone, which compiles the test platform without the fields
  `test-support` adds, and gpui fails to build.

## Lessons from the overnight session (2026-12-05)

- **Stop a running `cargo xtask web` before the gate.** The dev server is `xtask.exe`; while
  it runs, `cargo xtask codegen --check` cannot rebuild xtask and fails with "Access is
  denied. (os error 5)".
- **The browser's accessibility mirror holds controls, not headings or text.** A headless
  Chrome check finds a page by a button or a link on it (`tools/checks/split-details.json`
  looks for the Details page's link).
- **Frame callbacks run before their frame draws** (`on_next_frame`): to act on the frame
  after a change, wait two callbacks (R70's press). A test window is inactive, so its frames
  are throttled: tests deliver `RequestFrameOptions { require_presentation: true, .. }`.
- **The splitter follows vtables** (data relocations). A lazy part holds what only its page
  reaches; a component the main module also reaches stays there (Text's inline flow reaches
  Link). Measure a part before concluding where its code went.
- **A dev proxy must keep the page's `Host`** for a backend that checks `Origin` against it,
  as LAM ASM's Worker does. Only a real backend showed this; the proxy's own tests could not.
- **LAM ASM's fleet API is `GET /api/data`**, every value a string; the Worker runs locally
  from a scratch copy (`docs/LAM_ASM.md`, "Developing against the Worker"), and its load
  generator (`engine/loadgen/loadgen.mjs` with `LAMASM_LOADGEN_CUSTOMER`) gives it accounts.
- **A split build is reproducible now** (the splitter vendored with a fixed-seed hasher and
  sorted data symbols). A set of id_arena ids is not enough on its own: their hash includes a
  per-process arena counter. Check with two `cargo xtask web --app lam-asm --release
  --no-serve` runs and `cmp` over `target/web/lam-asm`.
- **What a rebase can bring into the browser build:** Zed's move to jiff added jiff 0.2 and its
  zone database (wasm-guard caught the database in CI). After each rebase compare the web
  build's main module (`tools/wasm-size.mjs`, `cargo tree -d --target wasm32-unknown-unknown`).

## Lessons from M4 and M5

GPUI facts are in [`guide/gpui.md`](guide/gpui.md) and this layer's patterns in
[`guide/conventions.md`](guide/conventions.md) (both also print with
`rustryx docs gpui` / `rustryx docs conventions`). The ones that cost the most
time:

- **Keyed state is scoped to where `render` runs.** A component that makes
  keyed state for another component it renders does not see that component's
  state. Hand the entity over instead (`Popover::controller`).
- **`on_next_frame` never runs in tests.** To act after the frame that first
  draws something, paint a `canvas` probe whose paint calls `window.defer`.
- **Escape reaches layers through `observe_keystrokes`,** after dispatch, so an
  action handler cannot stop it. A surface that wants Escape (a drilled menu) blocks
  its layer's Escape (`EscapeBehavior::Block`) while it handles the key. A key-down
  handler that calls `stop_propagation` does stop it: GPUI runs no keystroke observer
  for that key (the calendar dropping a range in progress inside a popover).
- **Clippy:** `type_complexity` fires on `Rc<dyn Fn(...)>` fields and
  `too_many_arguments` past seven; add type aliases and small structs as you
  write, not after.
- **Shell:** the bash tool breaks on inline Python heredocs that contain quotes.
  Write edit scripts to the scratchpad with the Write tool and run them with
  `python <file> .`. Re-read code after `cargo fmt` before matching text in it.
- **Tests:** an element needs `.debug_selector(..)` for `cx.debug_bounds`; menu
  rows carry `<list id>-<row key>`, palette rows `command-palette-item-<id>`.
  Read announcements with `rustryx_primitives::announce::announcement(..)`.
  Background `spawn` needs `Send`; items holding an `Rc` use `cx.spawn`.

## Lessons from M6

- **Element paths hold state.** `use_keyed_state` keys by the element id path, so
  wrapping a subtree in an element with an id (an `AnchoredLayer`) only some frames
  gives its controls new focus handles and drops focus. Wrap always, and add the
  layer's surface only when it shows (`keyboard_hint::KeyboardHint::wrap`). Keep
  state that must outlive a move between parents (a dragged row's handle) in a
  session keyed by data, not by path.
- **Geometry comes from probes.** GPUI tells no element's bounds by focus or id:
  read them in prepaint with a `canvas` (or `on_children_prepainted` on a `Div`)
  and use them next frame. `window.content_mask()` in prepaint is the clip of every
  scroller above, which is how `WindowedList` windows in any scroller.
- **Focus after a frame's own moves:** a deferral that defers again
  (`request_focus`) runs after a closing layer's focus return; `on_next_frame`
  never runs under the test platform.
- **GPUI clicks on Enter's release:** tests send the key-up themselves
  (`simulate_event(KeyUpEvent { .. })`) after `simulate_keystrokes`.
- **The live region coalesces:** an announcement already waiting is not repeated;
  advance the clock past its clear delay before asserting the same text again.
- **Temporary injections for screenshots:** a drag or reorder mode can be shown by
  starting it from the example after a few frames (and reverting the code); a real
  app's window receives the OS's pointer events, so hold the injected state against
  them.

## Lessons from M7

- **A `RenderOnce` renders at layout, after its parent's render returned.** A cell's
  control can read what the table learned from rows built after it (the tree's
  `aria-controls`, a pinned cell's row fill): share an `Rc<Cell<..>>` and read it in
  `render`.
- **Grid auto-placement wraps out-of-order cells.** Cells moved later in a row (pinned
  cells, which must paint last) need explicit row and column lines, or they land on a
  new row.
- **Paint above later siblings with `deferred`.** It keeps the scroll region's clip and
  hit-tests last: the resize boundary runs through the body rows that way.
- **Time on wasm is `web_time::Instant`.** The executor's `now()` returns it; mixing in
  `std::time::Instant` builds natively and fails the wasm build.
- **Upstream gives each table cell its own context menu** (TableCell FR4), not one menu
  per row, whatever an older code comment says; read the spec when the two disagree.

## Lessons from M8

- **A BottomSheet slides in by a transform.** Debug bounds give its laid-out place, but its
  hit areas sit below the window until the entrance ends: tests advance the clock (1 s)
  after opening a sheet before they click or scroll inside it.
- **Touch arrives three ways.** A tap synthesizes mouse presses; a pan becomes
  `ScrollEvent`s with `ScrollSource::Touch`, followed by GPUI's own momentum; an element
  that wants the raw finger claims a `TouchDragEvent` by calling `prevent_default` at
  `Started` (the wheel does, from a canvas probe's `window.on_mouse_event`). Tests drive
  touches with `simulate_event(TouchEvent { .. })`.
- **Read the pointer with `coarse_primary_pointer`,** not `last_input_was_touch`: a key
  press is no pointer.
- **GPUI turns Enter and Space on a focused clickable element into a click**
  (`ClickEvent::Keyboard`). An element whose keys mean something else checks
  `event.is_keyboard()` in `on_click`.
- **Focus listeners run inside a draw,** where `window.refresh()` is lost: defer the work
  (`window.defer`). A window that loses activation also fires focus-out, since the focus
  event reads the window's activity (the native picker's popup does this on Windows).
- **`gpui-local` must patch every fork crate the workspace names.** `gpui_web` was
  missing, so local wasm builds linked two copies of it; the xtask now patches it too.
- **Browser captures without Claude in Chrome:** run `cargo xtask web`, then headless
  Chrome: `chrome --headless=new --use-angle=swiftshader --enable-unsafe-swiftshader
  --virtual-time-budget=30000 --window-size=1300,900 --screenshot=<png>
  "http://127.0.0.1:8080/?page=dates&backend=webgl"`, with a scratch
  `--user-data-dir`. The query picks the page, theme, mode and scroll.

## Lessons from macOS support

- **Check macOS from Windows first.** `rustup target add aarch64-apple-darwin` is installed;
  `cargo check --target aarch64-apple-darwin` type-checks the workspace and the fork's
  Apple crates once `gpui_apple`'s `OUT_DIR` has a placeholder `shaders.metallib` (its
  build script compiles Metal only on a Mac). The fork's examples need a C compiler for
  the Mac target, so check them natively instead. Metal shader errors show only on the Mac
  runner: read the job log (`gh run view --job=<id> --log`).
- **The macOS job is the Mac.** `tools/ci-macos.sh gallery|fork` runs each window,
  captures it alone with `screencapture -l` and uploads `macos-screenshots`; read them
  with `gh run download <id> -n macos-screenshots`. The runner is an M1 VM with a working
  Metal device, Xcode 26 with the Metal toolchain, and a 1024 by 768 screen, which clamps
  the gallery's window.
- **`gpui_platform` needs `font-kit` on macOS,** or GPUI uses its no-op text system and
  draws no text at all.
- **Platform rules read `cx.platform_info()`,** not `cfg!(target_os)`: the web build runs
  on every platform, and tests can report a Mac (`cx.set_platform_info`) to check the
  macOS bindings on Windows. Tests type `secondary-` for Cmd/Ctrl shortcuts.
- **AppKit from a test thread:** `NSSpellChecker` and the haptics run only on the main
  thread (`MainThreadMarker::new()`), so unit tests on macOS see neither.
- **Showing an AppKit popover from GPUI's update re-enters it** (the popover takes key
  status from the window): open it from the window's foreground executor, as `prompt`
  does.

## Lessons from M12

- **Port against upstream's own output.** The theme export writes each shipped theme's
  `defineTheme` input (`spec/theme-definitions`) and each palette's generator request
  (`spec/palettes`); `define_theme` and the generator are checked against the resolved
  themes and palettes exactly, and helpers compared each module with upstream's built
  `dist` under Node on thousands of inputs.
- **JavaScript's number rules live in `authoring::js`** (`Math.round`, `toFixed`,
  `String(n)`): Rust's formatting rounds ties and picks digits differently, and a token
  value must be upstream's string.
- **Key order matters for rules.** A later component rule wins, so definitions are
  exported in upstream's key order and `rustryx-theme`'s JSON reader keeps it
  (`serde_json/preserve_order`).

## Lessons from M13

- **Two helpers in parallel, one verified snapshot per commit.** While helpers edit the
  working tree, a stage is committed from a chosen set of files (a crate root's module
  list written as a blob with `git update-index --cacheinfo` when unfinished modules
  must stay out), then checked in a git worktree (`../astryx-verify`) with a shared
  `CARGO_TARGET_DIR` before the push.
- **Check computations against upstream's own code under Node.** Helpers bundled
  upstream's TypeScript with the esbuild in `../Astryx` and compared hundreds to
  hundreds of thousands of cases bit for bit (d3, layouts, projections, formatters).
  JavaScript details matter: V8's fdlibm `Math.sin`/`cos` (`crates/rustryx-lab/src/trig.rs`),
  V8's sort with NaN comparisons, `-0`, `Math.min`/`max` with NaN.
- **Large data is generated, never copied:** the emoji set and the SVG icons come from
  upstream through `tools/export` and `cargo xtask codegen` like the tokens.
- **ICU4X differs from browsers' ICU** in places (CLDR versions, no interval patterns,
  data defects such as Portuguese month-year); KNOWN_ISSUES lists what remains.

## Lessons from M14

- **Port the engine, not the DOM.** Lexical's logic ported headless (`rustryx_richtext::lexical`)
  and replayed against Lexical under Node step by step (JSON and selection after every
  step) caught every divergence early; the view only reconciles state to a display tree.
  The harnesses are committed: `node crates/rustryx-richtext/tests/<lexical/harness |
  markdown/gen | editor_gen | auto_link/gen>/build.cjs` rewrite the golden files.
- **Split a crate between helpers by module, and snapshot by staging.** Helpers kept the
  shared crate compiling by adding a module only once it type-checked. A stage was staged
  (`git add` plus `git update-index --cacheinfo` blobs for shared files such as `lib.rs`
  and the gallery's `pages/mod.rs`), committed, then checked in `../astryx-verify` with
  `CARGO_TARGET_DIR=target/verify`; the worktree's `target` is a junction to that folder,
  because `cargo xtask web` reads the wasm from the worktree's own `target`.
- **Test keys per platform.** Editor tests type `secondary-` for shortcuts and read
  `cx.platform_info()` for word and line moves; each has a twin that reports macOS, so
  Windows runs catch what only the Mac job used to.
- **A browser check without Claude in Chrome:** a small Node script drives headless Chrome
  over the DevTools protocol (Node 24 has `WebSocket`): it collects console messages and
  exceptions (look for `panicked at`), samples `requestAnimationFrame` intervals for a few
  seconds, and saves a screenshot. Gallery URLs take `?page=<title>` (spaces as `%20`).

## Lessons from M15

- **Forced colors belong in the renderer.** A browser recolors by CSS property, so a theme-token
  remap cannot reproduce it (one token colors both backgrounds and text). Fork patch R25
  recolors at paint time by property and forced-color role, with `forced-color-adjust`;
  components set roles and port upstream's explicit `@media (forced-colors: active)` rules.
- **Right to left is explicit in GPUI.** Elements and taffy have no direction: mirror rows
  with `flex_row_logical` (call it before `.inline_flex()`, which it would reset), use
  `JustifyContent::FlexStart`/`FlexEnd` in a reversed row (`justify_start` does not flip),
  set `text_direction(Rtl)` on scrollers, and test with `GALLERY_DIR=rtl`.
- **A live clock read twice never agrees with itself.** A motion engine's settle check that
  read the clock twice asked for a frame on every frame at rest; compare against one read.
  One animating element redraws the whole window, so idle pages must be truly idle: the
  scene-animated Spinner and StatusDot avoid full redraws.
- **The browser probe passes its URL encoded.** Chrome's `/json/new?<url>` endpoint cuts an
  unencoded URL at its first `&`, so a probe silently dropped `section`, `mode` and
  `scroll`; encode it (`encodeURIComponent`), or the wrong page is measured.
- **When new helpers cannot be started** (Claude Code's auto-mode check refused Agent calls
  several times even after the owner approved), finished helpers can be resumed with
  SendMessage, keeping their context; a helper near its context limit stops partway, so give
  long work to a helper with room.

## Lessons from M16 and M17

- **Taffy knows direction; GPUI now passes it (R27).** Columns and blocks lay out right to
  left from the inherited `text_direction`; rows stay as Rustryx mirrors them. A box that
  scrolls sideways must stay left to right, because GPUI scrolls only towards content past
  the right edge: the first R27 build lost the Filterable Table's columns that way, and the
  before/after captures caught it. Set the direction on columns you lay out
  (`with_direction`) and pack reversed rows with `justify_row_start`/`justify_row_end`.
- **Check a layout change with before/after captures of every page.** 153 captures (pages
  at two scrolls, every Lab, 3D and template section) and a pixel diff found two
  regressions and two components never mirrored; reviewing diffs is fast with
  side-by-side images.
- **Headless runs are GPUI's test platform with a real renderer.** The test platform's
  defaults differ from a desktop: scale 2 (the harness sets the scale), always-visible
  scrollbars (R26 makes them auto-hide), a light appearance, and no accessibility tree
  until a screen reader connects (`Headless::tree` connects one). Debug selectors are
  recorded in debug builds only.
- **Read the element tree before a screenshot.** `--tree` answers "what color, what size,
  what font, is it clipped" exactly, in a few kilobytes; a picture is for what a tree can't
  say (blur, antialiasing, overlap).
- **An element with an offscreen layer hides what is behind it from itself.** A mask, a
  layer opacity or a filter renders the element into its own texture, so a backdrop blur
  painted inside reads an empty texture. R2 paints the blur just before the layer, with the
  layer's mask and opacity.
- **macOS: nothing headless may build a `MacPlatform`.** It panics off the main thread,
  where `cargo test` runs; make the text system (`gpui_macos::headless_text_system`) and
  renderer on their own.
- **`rustfmt` on a crate root formats every module it declares.** Format the files you
  changed, not `gpui.rs` or `lib.rs`, or unrelated files join the commit.
- **In the fork, `aria_label` is the name; `a11y_name` is R15's `aria_id`.**
- **WSL 1 can't finish a systemd upgrade.** Installing GTK's development packages upgrades
  systemd, whose setup calls `systemd-sysusers`, which needs a lock WSL 1 lacks ("Failed to
  take /etc/passwd lock"). Its users already exist, so with `systemd-sysusers` swapped for
  a no-op during `dpkg --configure -a` and put back after, dpkg ends clean.

## Lessons from M18

- **Memory bounds the builds that can run at once.** The machine has 32 GB; two helpers
  building GPUI (one in WSL, whose memory is Windows'), rust-analyzer and a workspace
  test build ran it out of commit charge ("The paging file is too small", os error 1455),
  and rustc then crashed (0xc0000409) or left invalid metadata. Run the gate when at most
  one other build is going, or with `CARGO_BUILD_JOBS=8`.
- **A verify worktree needs its own target directory.** Sharing `target/` between the main
  tree and `../astryx-verify` corrupted metadata; use `CARGO_TARGET_DIR=target/verify`.
  `cargo xtask` runs the xtask binary last built, whose `workspace_root()` is the tree it
  was compiled in: build xtask in the tree you mean before `cargo xtask web`.
- **pnpm 11 installs before it runs.** `pnpm -F @astryxdesign/core build` in `../Astryx`
  installed the packages its moved lockfile listed before building; check
  `git -C ../Astryx diff <last synced> -- pnpm-lock.yaml` and ask the owner first.
- **Mesa's lavapipe crashes on WSL 1** at device creation (Mesa 25.2): headless pictures
  can't be drawn there, but `--tree`, `--a11y` and `--script` start no renderer and work.
  Linux pictures come from CI's runner.
- **A helper's `gpui-local on` once rode into a commit (`5236ac3`, fixed in `fb1894a`).**
  A helper that points the workspace at ../zed-astryx edits `Cargo.toml` and the lockfile
  while it works; a commit made meanwhile carries the patch and CI fails on the missing
  path. `cargo xtask codegen --check` now fails while the patch is in `Cargo.toml`. Don't
  commit in this repo while a helper has the local fork on, and tell helpers that commit
  windows exist.
- **The context-mode plugin is uninstalled (2026-11-30, at the owner's request);** its hooks
  leave with the next restart of Claude Code. Until then the lesson below holds.
- **Edit on disk when a context plugin rewrites reads.** With the context-mode plugin on,
  reading a file over about 4 KB through the Read tool returns a search placeholder rather
  than the text; writing that back destroyed `tools/export/export-cldr.mjs` once (restored
  from git). Read in slices (`sed -n a,bp`) and edit through a Node script that reads and
  writes the file itself.
- **Two builds at once run out of memory.** With a helper building the fork beside a
  `cargo test --workspace` here, rustc failed with "The paging file is too small" (os error
  1455) and with `0xc0000409` fast-fails: 37 of 48 GB of commit space was in use. Give each
  side `CARGO_BUILD_JOBS=4` when two builds run together; a crash like these is memory, not
  code, so rerun before debugging.
- **Commit in the fork as blobs while helpers edit it.** `git add <file>` took a helper's
  half-done edits along in a shared file; build each file's committed version from
  `git show HEAD:<file>` plus your own edits, `git hash-object -w` it and stage it with
  `git update-index --cacheinfo`, so the commit holds your hunks alone.
- **GPUI hides hover after a key press; browsers don't.** Fork patch R36's
  `App::set_keyboard_hides_hover(false)` keeps `:hover` while someone types (a chart's
  tooltip card stayed open on a key in upstream, and closed here).
- **Run clippy on Linux for Linux-only code** (WSL: `cargo clippy -p <crate> --all-targets`
  with `CARGO_TARGET_DIR=~/rustryx-target`); Windows' clippy never sees it.
- **Upstream's `Intl` forms can be exported and filled with ICU4X's fields.** Date ranges
  match V8 in all 80 locales this way (`format_date_range`): export each form's parts and
  sample text from Node, turn each run of one end's fields into a CLDR pattern, and let
  ICU4X write it.

## Lessons from the browser start (M23 stage 5)

- **Time the app's first frame, not the module's `init`.** `init` returns when the app has
  started, and GPUI's start is asynchronous: the WebGPU adapter, device and pipelines come
  before the window. A page that hides its splash at `init` shows an empty canvas for
  0.2 s (0.7 s on a slow CPU), and a number taken there flatters it. The app announces
  its first frame (`web_start::announce_first_frame`), and the page marks it.
- **Compare two pages at the same moment.** A mark set inside the event's listener and one
  set after an `await` on it are a whole frame of the app's work apart (the awaiting code
  runs when the frame's callback returns): 0.15 s on the slow CPU, which read as a
  regression for an hour.
- **Nothing scripted goes in the module's path.** Counting bytes in a `TransformStream`
  before `instantiateStreaming` cost 0.6 s on a repeat visit: every chunk crossed the
  main thread, and the page could not paint until the last. The bar reads a
  `response.clone()` instead, and only on a first visit.
- **A first load isn't over when the app draws.** For about 0.7 s afterwards Chrome's main
  thread is busy with the module it just compiled (its code cache), and a reload in that
  window stalls before the page is even parsed. `web-load` waits 3 s before its repeat
  visits, as a person does.
- **Headless Chrome's own start is in every cold first paint:** about 350 ms for an empty
  page on this machine (a new renderer process). `--floor` measures it beside the page.
- **Chrome's CPU throttle slows the main thread only,** and its network throttle the page
  only: the service worker's own fetches run at full speed in the harness. On a real phone
  they share the link, which is why the worker now registers after the app runs and
  revalidates the module from the browser's cache.

- **GPUI knows a font by its family, weight and style.** Two files that agree on all three
  are one font to it: a Latin core and an extension of the same face, split as a web page
  splits a font with `unicode-range`, drew the extension's glyphs from the core's outlines
  (wrong letters, not boxes) on DirectWrite. One file a weight; a second part would need a
  family name of its own, as a fallback in the stack.
- **A script variable can outlive its script.** A `let root = ...` in one REPL script
  replaced the session's `root` path with a file's text; every later command that used it
  failed with "name too long". Name scratch values for what they hold.

## Lessons from the release build (M23 stage 4)

- **Only a release build tests the optimizer.** Every check ran in debug, and the browser
  build is sized (`opt-level = "z"`), so nothing had compiled the workspace at `opt-level = 3`
  for x86-64 until the LAM ASM study did. The gate and CI's `release` job now do.
- **One rustc that grows without end is the compiler, not the machine.** M18's crashes were
  several builds at once. This one was a single process: `rustryx-theme` alone grew by
  100 MB a second past 14 GB. Watch each process: a script that samples every `rustc`'s
  private bytes with its `--crate-name`, and kills one over a cap, turns a crashed PC into
  a log line. Never raise `RUST_MIN_STACK` to "fix" 0xc0000409: the exit code was LLVM's
  out-of-memory abort, and a 256 MB stack per thread only spent the memory faster.
- **Finding the function.** `cargo rustc --release -p <crate> --lib -- -C
  llvm-args=-opt-bisect-limit=-1` prints every pass LLVM runs and the function it runs on;
  the last line before the growth names both (here `inline` on `deep_merge_components`).
  `-C remark=inline` then prints each inlining with its call chain: 2,461 frames deep, the
  same four functions over and over.
- **The cause: a recursion LLVM cannot see.** `without_undefined` handed itself to
  `read_map` as a `&dyn Fn`. No call graph edge says it recurses, so once `read_map` was
  inlined and the callback became a direct call, LLVM inlined that too, which exposed the
  next one, without end. `#[inline(never)]` on the function that passes itself ends the
  chain. When a function recurses through a callback it passes, mark it so. The generated
  theme and token tables were never involved: they are `const` data and compile in seconds.
- **Don't open the example's window to measure it.** `LAM_ASM_HEADLESS=1` opens it off
  every display, as `GALLERY_HEADLESS=1` does for the gallery; `tools/measure-native.ps1`
  sets both.

## Lessons about the disk (2026-12-01)

- **`target` grew to 350 GB and filled the disk to 96 %.** `target/debug` alone was 255 GB
  after weeks of GPUI revisions, feature sets and test binaries, each leaving its own
  copies; `wasm32-unknown-unknown` 46 GB, `size` 17 GB, `release` 13 GB. The owner asked
  for it to be cleared. Look at `df -h .` before a long build session and again after a
  GPUI pin or a new feature set; when it is tight, stop every build and remove the cache
  directories (`target/debug`, `release`, `wasm32-unknown-unknown`, `wasm-release`,
  `size`): everything in them is rebuilt. Keep `target/dx-src`, `target/headless`,
  `target/web` and `target/gallery-dev-state.txt`, which are not caches.
- **A clean rebuild at 8 jobs can run the machine out of memory** when other programs hold
  most of it: with 17 GB of commit free at rest, eight rustc at once took it to 3 GB and the
  watchdog stopped one (the gate then reports a crate that "could not compile", exit
  0xffffffff, with no error of its own). Read the watchdog's log before the code, and run
  that build with 4 jobs.
- **A stopped background task leaves its cargo running.** Stopping the gate's shell did not
  stop `cargo test` or its `rustc`s; find them by command line and stop them before
  touching `target`. A few proc-macro DLLs stay locked while the editor's rust-analyzer
  has them open, which does no harm.

## Lessons from the browser's engines (M23 stage 5, 2026-12-02 and 03)

- **Measure an engine's share before porting it.** A scratch copy of `tools/wasm-size.mjs`
  with one group per crate (its group table is near line 485) said what each part would
  free: the regex engines 234 KB, jiff's zones 76 KB, dates 225 KB, SVG about 250 KB, and
  the rest of ICU4X's numbers only 17 KB, which the owner then held.
- **The browser is upstream's engine.** Upstream's patterns and `Intl` option bags run as
  written in a browser, so the web half is more faithful than the native one; test it in
  Node with `wasm-bindgen-test` (pinned `=0.3.80` to keep wasm-bindgen at 0.2.130) against
  Node's own `Intl`, and keep native answers exact.
- **A dependency that is unused still decides features.** jiff's `tzdb-bundle-platform`
  (a default) bundles zones on wasm; the workspace's jiff has no default features and
  `rustryx-intl` turns the zone features on natively only. `cargo tree -e features -i
  <crate> --target wasm32-unknown-unknown` shows who turns what on.
- **jiff had no zone in a browser.** Without its `js` feature `TimeZone::system()` is UTC on
  wasm32-unknown-unknown: every "local" time in the browser build was UTC until zones went
  through `Intl`. A test in Node with `TZ` set catches it.
- **`wasm-opt -Oz` can grow the download.** It shrank the module 0.7 MB raw and grew it
  11 KB with brotli; `-O1` is what xtask runs. Binaryen 133 is at
  `C:\Users\lukas\tools\binaryen-version_133\binaryen-version_133\bin\wasm-opt.exe`, named by
  the user's `WASM_OPT` (set with `setx`; a shell started before that needs it passed).
- **An elevated shell breaks headless Chrome.** Started as administrator, Chrome relaunches
  itself de-elevated with `--do-not-de-elevate` and the process a tool started exits 0, so
  `web-load` and `browser-check` reported "Chrome exited with 0" and left headless
  browsers running. The tools pass `--do-not-de-elevate` now. Stop leftovers by their
  profile folder (`%TEMP%\web-load-*`, `browser-check-*`), never the owner's browser.
- **Memory with a game running.** With League of Legends and its client up, free commit at
  rest fell to 8 GB and a components test build needs about 4 GB a rustc: the watchdog
  (stops rustc under 4 GB free) fired even at one job. Stop building while the owner
  plays; rust-analyzer alone held 16 GB on 2026-12-02.
- **Delegating a long port works with the survey and the rules in the brief.** The dates
  stage and fork patch R58 were each built by a helper given the survey, the safety rules
  (jobs, no windows, no commits) and the checks to run; the lead measured, gated and
  committed.

## Lessons from the sign-in shell (M23 stage 5)

- **The fastest megabyte is the one the visitor does not wait for.** React's 291 KB is its
  sign-in page. Ours is now a few kilobytes of HTML that is usable at the first paint,
  and the 3 MB arrive while an email is typed.
- **A page under a form must not take the keyboard.** GPUI focuses its own input when it
  starts, which took the caret out of the email field. What the app adds to the page is
  made inert as it is added (a `MutationObserver`), and a focus that still lands outside
  the shell is sent back.
- **The app starts signed out and is told.** It runs underneath from the moment it
  arrives (`web_start::shell_holds`), remembers where the address pointed, and goes there
  when the form is through (`when_shell_done`); the page takes the shell away two frames
  later, so no frame of the sign-in page behind it is seen.
- **Measurements of the app itself now say they are signed in.** The example's page opens
  on the form unless its address has `?signed-in` (or the browser remembers a sign-in):
  `tools/web-load.mjs --path '?live=40&signed-in#/mt-stats'`.

## Lessons from tapes (M23 stage 7)

- **Put the seam where the app already goes through.** Every request goes through
  `cx.http_client()` and every connection through `Socket::connect`, so a tape needs no
  change in an app: `install_http_client` and `Socket` ask the tape first.
- **A socket has no `cx`.** `Socket::connect` is called with an address alone, so what
  replays or records is a thread-local, and the tape keeps the app's executor to play
  events on its clock: the virtual one in a headless run, which is what makes a replayed
  tick arrive exactly when the script has advanced to it.
- **Do not block inside a future that is being blocked on.** A stand-in backend that read
  its request with `block_on` inside `send` panicked ("LocalPool executor from within
  another executor"): read it in the returned future.
- **Real servers in a gpui test** need `cx.executor().allow_parking()` and
  `cx.foreground_executor().block_test(future)`: the test's scheduler then waits for the
  network threads instead of declaring a deadlock.
- **Git Bash rewrites `--scene /mt-stats`** into a Windows path: give the scene's name
  (`--scene stats`).

## Lessons from zoom and safe areas (M22 stage 5)

- **Ask the browser what it was told.** Whether the app left a wheel to the browser is one
  listener on `window` reading `defaultPrevented` after the canvas's own: `tools/
  browser-check.mjs --wheel`. No zoom has to be observed.
- **The fork's own workspace cannot check gpui_web for wasm on stable** (a dependency's
  default feature wants nightly). Check it through Rustryx with `cargo xtask gpui-local
  on` and `cargo xtask web --no-serve`.
- **Tests' hosts have margins.** The components' test host pads its content by 20 px:
  compare an element with itself before and after, not with the window's edges.
- **A synthetic pinch that zooms nothing proves nothing.** `Input.synthesizePinchGesture`
  left even a plain page at 1x in headless Chrome. A control page first: real touch
  points (`Input.dispatchTouchEvent`) with `--enable-pinch` zoom it, and then the same
  check means something on the app.
- **Upstream already says what to do.** The gesture host's comment "a second finger is a
  pinch: zooming the page stays available" and its Ctrl+wheel pinch were the contract;
  the fork only had to stop swallowing what nothing took.

## Lessons from text selection (M22 stage 5)

- **Paint order is the document.** The frame's text record (R41) was made for
  `innerText`; it turned out to be what a selection needs too: order, breaks between
  cells and rows, and what was clipped. Selection, its highlight and the copied text all
  read that one record, so they cannot disagree.
- **Paint the highlight where the text paints.** Painted afterwards by the area, it would
  cover whatever painted over the text (a pinned header over the rows under it).
- **Listen in the capture phase.** Table rows stop their presses, so a listener that waits
  for a press to bubble never hears one on a cell. The area hears the press first and
  begins only on selectable text; whether a blank press drops the selection is decided
  from where the controls are (`is_unselectable_at`), not from who let the press through.
- **Stop the release, not the press.** A drag that selected text must not become a click.
  The area's release listener is registered after its child's, so in the capture phase
  the elements under it have let go of their pressed states before it stops the event.
- **A double click on a row that opens on click opens it.** The first click is a click.
  That is a browser's behavior too; test double clicks on text that does nothing.
- **A harness's mouse-up moves the mouse first.** A double click then "dragged" a pixel
  and collapsed the word to characters: what a press took (a word, a line) stays selected
  until the pointer has really travelled.
- **Memory, again.** With a game and the editor's three rust-analyzer processes running
  (19 to 20 GB between them) free commit was 8 to 9 GB at rest, and the editor's own
  `cargo check` starts after every save. What fits then: one compiler at a time
  (`GATE_JOBS=1` for the scratchpad's gate script, `CARGO_BUILD_JOBS=1`), started after
  `rustc` is gone from the task list. The release build of `rustryx-components` alone
  takes about 4.2 GB, the test build about 3.8 GB. A watchdog that stops the compiler
  below 4 GB of free commit stopped that release build twice; at 2.5 GB it let it
  through with 4.3 GB still free at its lowest. A failed step is then run again by
  itself, and the gate counts when every step has passed on the same tree.

## Lessons from values in boxes (M20 stage 2)

- **Move a cost and the profiler's phases move with it.** GPUI's "render" is the request
  for layout, "layout" is prepaint. A boxed text is shaped while it is requested, an
  ordinary one while it is measured, and a kept view is rendered inside prepaint. Compare
  whole frames, and switch one thing at a time in one build (`LAM_ASM_LIVE_BOXED`,
  `LAM_ASM_LIVE_KEEP`, `LAM_ASM_LIVE_MOVING`).
- **An experiment that leaves work out promises too much.** The canvas experiment shaped
  its numbers while painting, so its "layout 6.2 to 1.25 ms" hid where the shaping went.
  The frame's total was the honest number (11.5 to 8.7 ms), and the shipped form gives the
  same kind of gain.
- **Measure the floor on an empty page.** A route with no page of its own under the same
  feed (`LAM_ASM_ROUTE=pcs`) draws only the shell: 1.7 ms. Subtracting it is how the
  page's own share is known.
- **A percentage width is the whole trick.** The box is `width: 100%` and a line high, so
  it needs a parent whose width does not come from its content, and the text's alignment,
  not the box's, places the number.

## Lessons from kept rows (M22 stage 4)

- **A notify from inside a draw is too late for that frame.** The frame's dirty views are
  taken from the invalidator once, when the draw starts; a notify during it reaches the
  next set, does not mark the window dirty and wakes nothing. A parent that must have a
  cached child drawn again in the frame it is rendering needs `ViewElement::stale` (fork
  patch R52), not a notify.
- **Keeping views moves their cost between phases.** A kept row that does change is
  rendered when it is prepainted, so `frame_times` shows it under layout, not render.
  Compare whole frames.
- **Closures cannot be compared, so keeping rows is a contract.** The table can tell that a
  record, a place, its columns' keys, its style or a plugin's reported state changed; it
  cannot tell what a `render_cell` closure captured. `KeptRows::revision` is where the app
  says so, and a plugin that reports no `rows_revision` turns keeping off for the table
  rather than risk a stale row.
- **A test of "not drawn again" must draw by notify.** The Table tests' `settle` refreshes
  the window, which redraws every cached view; the kept-row tests have their own host view
  and count draws in the cells.

## Lessons from the long table (M22 stage 4)

- **Look for work that grows with the data, not the screen.** A windowed table built
  seventeen rows and still spent 1.4 ms a frame resolving five thousand identities
  (`resolve_identity`: a key string for every row, then a count of duplicates). Anything a
  component computes from all its data belongs in keyed state, keyed by the data's pointer;
  hold the `Rc` in the cache, so the same pointer is the same rows.
- **An app that makes its `Rc<[T]>` again on every render defeats that cache.** Keep long
  data in a field or in `window.use_keyed_state`, as the example's History tab does.
- **A headless test that captures the frame in a loop is the slow part.** `h.elements()`
  for each of five thousand trades took seven minutes; one capture, searched, takes
  seconds.
- **A wheel for the off-screen window:** `WM_MOUSEWHEEL` (0x020A) wants the pointer in
  screen coordinates in its `lParam` (`ClientToScreen`) and the notch in the high word of
  its `wParam`; send a `WM_MOUSEMOVE` first so the pointer is over the table.
- **`sticky_top` already draws above its siblings**, so a pinned header is the style and a
  fill to cover the rows; the fill has to be the surface the table sits on, which only the
  app knows (`pin_header_on`).

## Lessons from the transport (M22 stage 4)

- **Zed's own WebSocket code is in a GPL crate** (`client`). `net` was written from
  async-tungstenite's API, and shares only what is Apache-2.0: `reqwest_client` (its
  runtime too: `reqwest_client::runtime()`) and `http_client_tls::tls_config()`.
- **async-tungstenite 0.33:** the TLS connector's type alias is private, so pass
  `Some(Arc::new(tls_config()).into())` and let it be inferred; `split()` gives a sender with
  its own `send` and `close(None)`, not a `Sink`.
- **Test a reconnecting loop without sockets.** `listen` is `keep_open` over any source of
  event streams, so its test hands it channels and moves GPUI's test clock; the real
  sockets are tested apart, blocking, against servers in threads.
- **`cargo xtask gpui-local on` must patch every fork crate the workspace names**, or the
  local GPUI and a git `reqwest_client` each bring their own `http_client` and the trait
  objects no longer match. The block lists `reqwest_client` and `http_client_tls` now.
- **The license list followed the default features.** `cargo metadata` leaves out crates
  only an optional feature links, so the profiler's histogram and all of `net`'s stack were
  missing while `--check` passed. It runs with `--all-features` now.
- **Parse the workflow file after editing it.** A step's `run:` that ended in `net::` was
  a mapping to YAML, and GitHub failed the whole run in zero seconds with no job to read.
  `python -c "import yaml; yaml.safe_load(open('.github/workflows/ci.yml', encoding='utf-8'))"`
  says so locally; quote a command that ends in a colon.
- **Make the HTTP client after the first frame.** Building it loads the system's
  certificates and starts threads: 15 ms the window does not need to wait for.

## Lessons from the live updates (M20 stage 2, M22 stage 4)

- **Time the suspect before writing its fix.** A tick's cost rose with the number of
  changed strings, at about 48 µs each, and GPUI's DirectWrite path does build two objects
  a line: the obvious culprit. A twenty-line benchmark in the fork said the platform shapes
  a line in 11 to 14 µs and the objects are under 1 µs. The fix that was being designed (a
  faster shaping path) would have bought nothing.
- **Then move the suspect, and see whether the cost moves.** Painting the numbers in boxes
  that do not depend on them took 5 ms out of layout and put 2 ms of shaping into paint:
  the cost was the layout a changed measured node causes, not the measuring.
- **GPUI's phases, by frame:** `rustryx::primitives::frame_times` (the `profiler`
  feature) logs render, layout, paint and present medians. A hover posted to the off-screen
  window gives the same page with nothing changed, which is the baseline every "what does
  a change cost" needs.
- **A windowed table needs two things the first attempt lacked:** every column with its own
  renderer must promise its height (`fixed_height()`), and the table's parent must have a
  definite height. `size_full()` inside `LayoutContent` is not one: its children are
  hosted as the content's own, and the page scrolled instead of the table. Without both the
  table quietly builds every row; assert the row count in a headless test.
- **Git Bash rewrites an environment value that starts with a slash** into a Windows path:
  `LAM_ASM_ROUTE=/mt-stats` arrived as `C:/Program Files/Git/mt-stats`. Pass
  `mt-stats`.
- **A listener can run while its view is being built.** `live::subscribe` starts a
  request, which tells listeners, inside the view's own constructor: updating the view there
  panics ("already being updated"). Listeners notify by entity id.
- **A handle dropped has no context.** A reader's `Drop` must stop timers and may have to
  start one (the readers left poll more slowly), so the cache keeps an `AsyncApp` and the
  executors, and never needs a `cx` to reschedule.

## Lessons from frames on demand (M20 stage 2)

- **GPUI already knew when a window wants a frame; Windows didn't listen.** The invalidator
  calls a platform waker when a window becomes dirty, `on_next_frame` and a deferred frame
  call it too, and `schedule_frame` covers a frame that only needs presenting. macOS and
  the web stop their frame sources on that contract and a GPUI test holds every demand
  source to it. The patch (R51) was mostly the Windows side: a flag a window, an event, a
  vsync thread that sleeps.
- **Before removing a loop, list what else rode on it.** The per-frame invalidation also
  noticed a removed graphics device, a cloaked window (a virtual desktop switch sends no
  message), updated Direct Manipulation (touchpad gestures, updated by hand), and redrew a
  frame that was put off because another draw was running. Each got its own trigger: an
  event from the device, a WinEvent hook, frames while a gesture runs, a second request.
  Grep the platform for comments that say "every vsync" or "next frame".
- **Sleep only after an idle frame, wake with the frame.** The thread parks once a vertical
  blank has passed with no request, and serves the request that wakes it at once. Parking
  any earlier lets a fast mouse draw more than one frame a refresh; waiting for the next
  vertical blank after waking adds a frame of latency to every first hover.
- **The process's CPU clock cannot see short wakeups.** `TotalProcessorTime` reported 0 ms
  for 195 wakeups a second. Use the cycle counter (`QueryProcessCycleTime`) and count
  context switches by thread (`Win32_PerfRawData_PerfProc_Thread`); name unnamed threads by
  the module they started in, which is how the driver's threads were told from ours.
- **A frame-rate cost can only be compared at one frame rate.** The first numbers (3 to
  4.5 %) were taken at 144 Hz on a quiet machine; the before and after of this stage with
  the compositor at 62 Hz behind a full-screen game. `measure-native.ps1` now prints the
  compositor's rate with every result.
- **Check a real window without showing it:** the gallery off every display, `PostMessage`
  of a `WM_MOUSEMOVE`, two `PrintWindow` captures compared by hash, and wakeups counted by
  thread. Don't minimize it to test restoring: a minimized tool window shows a caption stub
  on the desktop.
- **`use super::*` in a gpui_windows test module brings in `gpui::test`**, so `#[test]`
  expands itself without end ("recursion limit reached"). Write
  `#[core::prelude::v1::test]` there.

## Next

- **2026-12-08's session (v0.4.1, toward v0.5.0):** done as the owner decided, each stage gated
  and green on CI: the fork's wasm lint, R72 (a lost WebGPU device), the four download cuts
  (three kept, "The browser build"), the example's live frames. The two left from that list
  are done: `Tokens::get` finds the name by a binary search (**v0.5.1**, 2026-12-10; LAM ASM's
  build went from 1,630 to 1,629 KB with brotli), and LAM ASM fetches JetBrains Mono as one
  variable file (its own change, 2026-12-10). The fork's squash to one commit per patch is the
  first step of January's rebase.
- **v0.5.2 (2026-12-11):** text fields are typing targets. The editing engine's field carried
  `AstryxTextInput` only while `hotkeys` skip `AstryxTypingTarget`, so LAM ASM's "g h" fired
  while typing "tight"; the field now carries both (`editing::state::field_context`, tests on a
  real field). LAM ASM's UI is on it.
- **v0.5.3 (2026-12-11), the five LAM ASM asked for** (its owner's decisions of 2026-12-11), each
  test-first with a planted revert:
  - *The menu's "keyboard pick":* two bugs. A headless script's keys were pressed and never
    released, and GPUI clicks a focused control on Enter's or Space's release, so a script's
    Enter picked nothing and its next click landed on the open list (`Headless::keys` now
    releases). And a closed menu's press model kept its surfaces and rows, so a press where
    the list had been picked a row no longer drawn (`MenuPress::reset` forgets them).
    Left open: a menu opened by the pointer gives focus back to what had it before, not to
    its trigger (KNOWN_ISSUES).
  - *The headless wheel* worked; a padded LayoutContent scrolled by its top padding (its
    zero-size probes sat at the padding box's corner, and GPUI measures content from the first
    child), and GPUI's gesture latch kept the first wheel with it. The probes now sit where
    the content starts. Other padded scrollers with a probe at the corner (Dialog bodies,
    popovers, menus) may do the same; the real fix is GPUI's content measure (a fork patch).
  - *Markdown's text in the tree:* Text's inline flow paints its runs itself, so `--tree`
    had none of its words (the accessibility tree had them). The flow reports its runs
    (`primitives::painted_text`) while a tool records, and the tree adds them.
  - *An app's purple:* the generated themes hold rule colours, not `var(--token)`;
    `with_token_values` now moves a rule's colour that equals the token's old value (the
    owner's choice over a 0.6 with real references).
  - *Tapes matching bodies,* opt-in: `Replay::match_request_bodies`, or
    `"match_request_bodies": true` at a tape's top (no new `Args` field: its fields are
    public, so one would break struct literals).
- **v0.5.4 (2026-12-11), for LAM ASM's Windows app** (its block 7, which links LAM ASM's
  connector into an app on Rustryx's lock): the lock moves rustls to 0.23.48 (the connector's
  X25519MLKEM768 first needs it), and `lock-check` lists an app's own crates.io version in a
  semver series none of ours is in "beside ours" instead of failing (the connector's
  tungstenite 0.29 beside GPUI's 0.28, which the fork's async-tungstenite pins; Cargo keeps
  both and our requirements never resolve to the app's). Same series, another source, or
  Rustryx's and the fork's own crates still fail. Next candidates from LAM ASM: a click on a
  chart's bar, and icon-only menus that don't close on an outside press or Escape in its
  headless runs (a first Rustryx test didn't reproduce it).
- **The `web` job's outside-app check is flaky on CI's software WebGPU** (seen 2026-12-10): on
  90e0cf0 it failed twice and passed the third time, the parent commit passed twice the same
  evening. When it fails, the first paint shows one colour and wgpu panics on the `unwrap` of
  the browser's `copyExternalImageToTexture` (`wgpu/src/backend/webgpu.rs:3027` at 40f4aac),
  then the lost-device steps fail after it. 90e0cf0 changed only `Tokens::get`, semantically
  the same (every name maps to the same field), so the cause is more likely a race in the
  image upload or the device's start on SwiftShader. Worth a look before the next release:
  run the outside app under `--use-angle=swiftshader` locally, and keep the wgpu error
  instead of the `unwrap` (a fork patch) so the page can say what failed.

- **M25, LAM ASM readiness, is done (2026-11-30).** Rustryx is the UI layer of LAM ASM's Rust
  rewrite, desktop and web both; `docs/LAM_ASM.md` maps LAM ASM's UI onto Rustryx, lists
  what M25 added (ColorPicker, `save_file`, `route`, the tray and `notify`, credential
  fields, DomHost and Turnstile, HoldButton, `web_push`, the web template, the
  `wasm-release` profile, label presses) and the fork patches under them (R44 to R48), and
  what needs a real machine before LAM ASM ships. `examples/lam-asm` is the proof: every
  kind of screen LAM ASM has, native and web, tested headless in CI.
- **The performance work for LAM ASM comes first now** (the owner's order, 2026-12-01; the
  numbers and budgets are in "Performance" above, the stages in `docs/PLAN.md`). Done:
  release builds (M23 stage 4); in stage 5, the report of what the browser build holds, the
  load-time harness, the page's startup path with its HTML shell, and the owner's four
  choices (no catalogs or collation tables; PNG only, fork patch R49; a WebGPU-only module
  beside the fallback one, R50; Inter and JetBrains Mono as files the page fetches). Then,
  in order: the rest of stage 5, which is what the measurements still ask for (the
  download is 3.01 MB against 2.5 MB (it was 2.90 MB before the live-data layer, the
  network, text selection and tapes); PLAN lists the candidates: regex's Unicode tables,
  ICU's calendars, usvg's text support, GPUI's per-view generic functions),
  the rest of M20 stage 2 (idle is done: fork patch R51; forty rows updating every second
  cost 9.4 ms a tick natively against 2 ms and 2.0 % in a browser against 3 %, and
  "Performance" says where the time goes and what to do about it, largest first; a
  touchpad's gestures want a look on a laptop), the rest of the live-data layer (the cache is in: `rustryx::primitives::live`,
  `rustryx docs live`; left are a fetch and WebSocket transport for native and web, which
  needs the owner's choice of native client, keyed Table rows and appending charts; M22
  stage 4), what a canvas loses on the web (M22 stage 5), phones
  (M23 stage 6), and record and replay of HTTP and WebSocket traffic in headless scripts
  (M23 stage 7). Ask the owner before dropping a font, a locale or a feature from a default
  build.
- **Decided by the owner for the live-data layer (2026-12-01; PLAN, M22 stage 4):** the
  native transport is Zed's stack (the fork's `reqwest_client` for HTTP, async-tungstenite
  for WebSocket, behind an optional feature; the browser's own fetch and WebSocket on the
  web); and item 4 is finished (the transport, then the Table's pinned header and keyed
  rows) before the native tick is cut further. The cache, the transport
  (`rustryx::primitives::net`), the charts' thinning and growing series, the fleet's
  windowed rows, the Table's pinned header and kept identities (a five-thousand-row History
  tab in the example) and kept rows (`Table::keep_rows`, fork patch R52) are in: item 4 is
  done. Back on the native tick: values in boxes (fork patch R53, `value_text`) are in
  and "Performance" says what is left and why 2 ms is out of reach without several more
  fork patches. The owner chose to leave the tick there. Item 5 (what a canvas loses on
  the web, M22 stage 5) has its first part: text selection and copy (fork patch R54,
  `SelectableText`), browser zoom on the desktop (R55) and AppShell's safe areas. A
  phone's pinch zooms the page where an app asks (the owner's decision, 2026-12-01: on
  for LAM ASM, the gallery keeps in-app pinch; fork patch R56,
  `web_start::zoom_page_on_pinch`). Item 5 is done as far as this machine goes; what
  needs a phone is item 6's (PLAN lists it). Item 7 is done: `net::tape` records and
  replays HTTP and WebSocket traffic, and the headless runner takes `--net-replay` (M23
  stage 7). Left of the program: item 6 (phones: needs devices), and item 2's remainder,
  which the owner has widened (2026-12-02): the web's first download is to come toward
  React's, "even just 1 MB", with web-only work accepted and the desktop unchanged. PLAN
  has why it is ten times larger and the four steps. Step 1 is in: the sign-in is the
  page's HTML shell, usable at 0.4 s while the app downloads underneath. Step 2 is the
  browser's own `RegExp` and `Intl` (and its SVG and image decoders) in the web build in
  place of the regex engine, ICU4X and the time-zone database, about 0.85 MB. Its first
  part is in (2026-12-02): regular expressions run on the page's `RegExp`
  (`rustryx-regex`, `rustryx::regex`; fork patch R57 took GPUI's one regex out), 195 KB
  off the download (3016 to 2821 KB) and 0.24 s off "Fast 4G" (4.42 to 4.18 s); PLAN has
  what changed, the two public APIs included. `Intl` is surveyed (PLAN: who links ICU4X,
  what stays, the `rustryx-intl` crate, the stages) and its first stage is in: time zones
  come from the browser (`rustryx_intl::Zone`), 64 KB off (2821 to 2758 KB), and the
  browser build no longer reads every "local" time as UTC, which it did before (jiff had
  no zone in a browser). Its second stage is in too: dates, times, ranges, instants,
  relative times and display names are the browser's (216 KB off, 2758 to 2542 KB; the
  2.5 MB budget is met). The rest of `Intl` (numbers, plurals, lists, units) measured
  17 KB and the owner chose "later". SVG and images are the browser's too (fork patch
  R58): 309 KB off, 2542 to 2233 KB. Binaryen's `wasm-opt -O1` (installed at the owner's
  word) took 7 KB more. Step 3 is done: every page but home is a lazy wasm part
  (Dioxus's wasm-split, the example's default web build), prefetched after the first
  frame: 2227 to 1649 KB, interactive 3.59 to 2.90 s on "Fast 4G", both budgets met.
  Step 4 is researched and its design (b) built and kept (fork patch R59): the browser
  shapes and draws text in the example's web build, 1649 to 1336 KB, interactive 2.62 s.
  Firefox is checked (installed portable at `C:\Users\lukas\tools\firefox-161.0.1\app\core\
  firefox.exe`; `tools/firefox-check.mjs`): it draws as Chrome does, and fork patch R60
  fixed text under its fingerprinting protection. Safari 27.2 passes in CI's macOS job
  (`tools/safari-check.mjs` on the release build, artifact `safari-screenshots`, now
  required). The owner's list for LAM ASM (2026-12-04): Rustryx's side of LAM ASM's
  bridges first: the service worker's never-cache list, the dev server's proxy to
  `wrangler dev`, lazy pages that retry, `tools/wasm-guard.mjs`, `docs/LAM_ASM.md` brought
  up to date (with LAM ASM's bridges mapped), and browser text made ready for production
  with pictures fixed under fingerprinting protection (fork patches R61 to R65) are in
  (PLAN). The window's budget is met (164 ms, fork patch R66) and apps have single
  instance (`rustryx::primitives::single_instance`). Next: toward 1 MB (the shell's dialogs
  as lazy parts, numbers through `Intl`, GPUI's generic code), the WebGL2 start, and the
  native tick; testing on devices waits. The shell's dialogs and numbers through `Intl`
  are in: 1268 KB. GPUI's generic code was measured and not landed (6.7 KB). A browser
  without WebGPU starts about 1 s sooner (fork patch R67). The native tick is 28 % cheaper
  (8.6 to 6.2 ms: the shell kept as content-sized views, R68, and numbers composed from
  glyphs shaped once, R69); 2 ms needs more large fork patches (below), so it stops here.
  What is left for LAM ASM is testing on devices (phones, a real tray and toasts, Web
  Push, Turnstile, password managers, screen readers). Its hooks are in (2026-12-04): `?diag`
  (the web template's readout, for a phone with no inspector), `cargo xtask deploy --app
  lam-asm --preview` (HTTPS for a phone), the example's `?turnstile=` and `?vapid=`
  switches, `tools/push-test.mjs` (keys and a push, Node's built-ins) and
  `tools/push-check.mjs` (the push test end to end in headless Chrome: all nine checks
  pass; FCM takes the push, which headless Chrome never receives). The Settings part grew
  301 to 310 KB with the push test. `push-check` found that a screen reader's press misses a
  control outside the visible part of a scrolled page (KNOWN_ISSUES): a fork patch to come. What stands between 1.34 MB and 1 MB is GPUI's generic
  instances (behind `dyn`) and the components the shell draws on every route (PLAN).
- **Rustryx as a dependency for other repositories (2026-12-04; PLAN, M24 stage 0, and the
  stability plan at https://claude.ai/artifact/VFvgbPfPpDRYJnVSwfaEvR).** No release tags yet;
  Zed patches three crates in our graph that we take unpatched; apps outside the workspace
  are untested; the web pipeline works only for examples here. Step 1 is done
  (`cargo xtask check-pins`, the lockfile check in CI, `bump-gpui` rewriting UPSTREAM's row,
  MAINTENANCE corrected), and step 2 (Zed's patches of khronos-egl, async-process and
  windows-capture repeated; `cargo xtask patch-check`), and step 3 (releases: the owner
  chose 0.MINOR.PATCH and v0.1.0 now; CHANGELOG.md, `cargo xtask release`; v0.1.0 is out),
  and step 4 (GPUI re-exported, `rustryx new`, `cargo xtask outside-app` in CI). Also
  chosen: cargo-deny and weekly scheduled jobs. v0.2.0 carries the re-export. Step 5 is in
  (`deny.toml`, `cargo xtask lock-check`, wasm-bindgen pinned exactly, the weekly
  workflow), and step 6's parts that need no rebase (the patch-to-commit map in
  gpui-fork.md, `cargo xtask fork-reach`), and step 7 (`crates/rustryx-web`: `rustryx web
  build|serve|deploy` for an app in any repository; the outside app's web build checked in
  CI). Left: the rebase around 29 December (ask about squashing first), a release with
  steps 5 to 7 when the owner says, and M24's stages toward 1.0.
- **Decided by the owner for LAM ASM's web build (2026-12-01; PLAN, M23 stage 5):** English
  text with regional date and number formats; fonts that cover Latin, Greek and Cyrillic,
  as separately cached files; PNG as the only image decoder; and two modules, WebGPU-only
  and with the WebGL2 fallback, of which the page loads the one the browser can run.
  Rustryx's defaults stay complete: these are an app's choices, made in `examples/lam-asm`.
- After that, all planned in `docs/PLAN.md` and none blocking LAM ASM: Rustryx adopting
  R42 and R43 (snapping in Carousel and TabList, ScrollableArea's keys); M21's Storybook
  comparison (the captures exist) and audits; the rest of M20 (gutters, `position: fixed`,
  partial redraw, paragraph bidi); M23's phone-first performance budgets for LAM ASM's PWA;
  M19 stage 3, M22 and M24. `docs/MAINTENANCE.md` is the monthly Zed and upstream update.

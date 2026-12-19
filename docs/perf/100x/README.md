# Rustryx's 100× run

Rustryx's own part of LAM ASM's 100× run (LAM ASM's `docs/NEXT_SESSION_PROMPT.md`, section 8): the
same laws, kept in the same format as LAM ASM's `docs/perf/100x`. A metric's target is its baseline ÷ 100;
three real attempts come before a limit test; nothing gets worse.

- [targets.json](targets.json): the metrics, their baselines and targets.
- [ledger.jsonl](ledger.jsonl): the baseline, then each attempt's line and its before and after.
- [limits.json](limits.json): the limit tests (none yet).

**The scroll bench** (`crates/rustryx-components-core/src/app_shell/scroll_bench.rs`): an AppShell (its top nav
beside its side nav, as LAM ASM's) around a page as dense as LAM ASM's MT5 Stats › Historical (six stat
cards and a 160-row, eight-column table whose rows take the pointer), scrolled as LAM ASM's
`perf.mjs --suite scroll` scrolls: 30 wheel steps of 40 px, then a fling of 2,400 px down and back in 48 px
steps. Each frame is timed (the wheel event and the frame it draws), and the page's builds are counted.
Three pages: drawn inline in the root view's render (as LAM ASM draws its pages), a kept view (fork patch
R68), and a kept view replayed moved (fork patch R75, `Window::set_moved_view_reuse`):

```
cargo test -p rustryx-components-core --lib app_shell::scroll_bench -- --ignored --nocapture --test-threads 1
```

**The push bench** (the same file, `push_bench` and `push_bench_sections`, LAM ASM's Overview): the bench's page
as a kept view inside AppShell, drawn again on every push (a push moves one stat card's figure and notifies the
page, as a live frame moves LAM ASM's equity), its cards and table drawn in its render, or as kept sections
the page hands what they show (the cards called stale when their figure moved). 60 pushes are timed after 5,
and the table's builds counted. On fork patch R84 a push draws the cards and replays the table: frame p50
13.9-14.8 → 1.22-1.25 ms (the debug build, other builds running, three runs each; on the pinned fork the kept
sections cost what the whole page does, 12.8-13.4 ms, the table built on every push; 2026-12-19):

```
cargo test -p rustryx-components-core --lib app_shell::scroll_bench::push_bench -- --ignored --nocapture --test-threads 1
```

It runs on GPUI's test platform: CPU work per frame (build, layout, prepaint, paint, the scene), not the GPU.
The browser and native numbers of the real example (`tools/browser-check.mjs`, `tools/measure-native.ps1`,
the `profiler` feature's frame times) are not taken yet.

**The page's start** (2026-12-18, LAM ASM's `open-desktop` goal: Home drawn with its data in under 300 ms
live). The bench is the example's release web build loaded by `tools/web-load.mjs --gpu --floor` (a fresh
browser each run) and, for what a browser in use sees, LAM ASM's own build loaded the way its `live.mjs`
loads it (one Chrome profile kept warm on the GPU; before each load the HTTP cache, the service worker
and its caches cleared), A and B interleaved. Where the time went before (a Chrome trace and the V8
profile of LAM ASM's start): after the module started, GPUI asked for the WebGPU adapter twice and the
device (100-400 ms in a cold browser, ~25 ms for the device in a warm one), the first 2D canvas made
Chrome's shared GPU context (19-35 ms, synchronous, while the GPU process was busy), gpui's readback
probe read a GPU canvas back (131-151 ms in a fresh browser), then the app's init and its first frame
(~110 ms: layout, text measuring, lazy compilation of the wasm functions it runs, ~75 ms of
`wasm.CompileLazy` in all).

| Change | Where | LAM ASM's first frame, a browser in use (3 interleaved takes, medians) |
|---|---|---|
| The adapter and GPUI's device asked, and the module compiled, while the page loads | `tools/web-template` | 306 → 250 ms (base 315 / 306 / 298, after 293 / 236 / 250); a second set with the warm-up below 341 → 257 |
| The 2D canvas's GPU context and the locale's number data made once the shell has painted | `tools/web-template` | GPUI's first `FinalizeFrame` 19-35 → 0 ms (trace) |
| The readback probe on a canvas made to be read back (fork patch R80) | the fork's `gpui` | a fresh browser: the probe 131-151 → 0-64 ms, the app started 70-180 ms sooner; a browser in use: within the noise |

Taken while three other agents built on the same machine: the lead's live A/B judges them.

**The dropped frames** (LAM ASM's `scroll-desktop` goal, 2026-12-19, Agent B). LAM ASM's V8 profile of a scroll (its
`perf.mjs --suite scroll --scroll-profile --named`, headless on the GPU, Home, Historical and Analytics, builds running)
put the browser's accessibility mirror at 11-22% of the main thread's busy time (`A11yMirror::update`, nearly all of it
`Writer::write_children`), the frame view (AppShell and what it draws) at 11-13% to lay out and 14-19% to paint (the
kept page's replay inside it), and a closed CommandPalette at 3.6% (Home). Two changes:

| Change | Where | Measured (three interleaved takes, medians; other agents building) |
|---|---|---|
| A closed CommandPalette builds nothing (its field, rows, footer and editor wiring were built every frame for a closed Dialog that dropped them); a closed Dialog returns before it reads the theme | `overlay/command_palette.rs`, `dialog.rs` | the scroll bench with LAM ASM's closed overlays (`scroll_bench_kept_moved_overlays`, release): frame p50 0.86 → 0.57 ms (0.68-0.90 → 0.56-0.62), p95 0.99 → 0.93 ms |
| The mirror asks the DOM only where a node may move, hashes with FxHash, copies nothing per node, skips the reach pass while the tree keeps its shape, looks for the focus's owner among the nodes that claim one; a release build keeps no per-frame copy of the tree for the debug dump | fork patch R82 (`gpui_web/src/a11y.rs`, `a11y_map.rs`, `gpui/src/window/a11y/debug.rs`) | the example's release build, MT5 Stats at 1280×600, Chrome headless on the GPU, three flings of 2,400 px down and back: `A11yMirror` 7.1% → 2.0% of the busy time (268 → 65 ms, V8 profile); frame work p95 2.9 → 2.7 ms (within the noise on this page's 201 nodes) |

The mirror's DOM is the same: the example's `#gpui-a11y` dumped after loads, route changes and wheel scrolls is
byte-identical on the pinned fork and on R82 (20 states, two runs each). What is left: the frame view's layout and
paint on every scroll frame (the navs are kept views in LAM ASM already; the shell around them is built and laid out
again because the scroll notifies the view that draws it).

**The wheel bench** (`tools/browser-check.mjs --wheel-glide`, LAM ASM's `scroll-smooth` goal, fork patch R79): a
person's mouse wheel over a page's middle in Chrome (a notch of deltaY 100 every 60 ms, 20 down and 20 up, as
LAM ASM's `perf.mjs --suite wheel` sends it), then a trackpad-like stream (deltaY 4 a frame); every animation
frame records how far the content moved (the median move of up to five leaf nodes of the accessibility mirror,
right of the page's first quarter). It reports the share of the frames that moved while the wheel turned, the
largest and median step, and precise input's lag. The gallery's release build, page Typography, the GPU, headless:

```
cargo xtask web --release --no-serve
node tools/browser-check.mjs --serve apps/gallery/dist --page Typography --gpu --wheel-glide
```

2026-12-18, three interleaved takes each (other agents' builds running): before R79 (the fork at R78) the content
moved on 14.0-15.8% of the frames, every step a whole notch (100 px); with R79 on 83.1-87.7% (the frames whose
anchors could be read: about 96%), steps of 21-32 px (median) and 37-47 px at most, precise input's lag unchanged
(p50 25.2-26.5 ms before, 9.7-25.7 after). The gallery's Typography page draws at 50-70 frames a second while it
glides here (118-162 frames in the 2.4 s of the wheel), so a frame carries more of the glide than LAM ASM's pages
at 200 Hz (95.6-97.6% of the frames moved there, LAM ASM's suite, the same night). The lead's headed take on
LAM ASM (182 Hz screen, 15 pages, three interleaved takes): 9.1-9.2% of the frames moved before, 94.2-95.7% at worst
with R79, the largest step 23-29 px on the heaviest pages; R79's last commit (`f4a7679`) holds a frame's step to a
quarter of a notch, the rest carried to the frames after.

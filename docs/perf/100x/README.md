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

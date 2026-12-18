# Rustryx's 100× run

Rustryx's own part of LAM ASM's 100× run (LAM ASM's `docs/NEXT_SESSION_PROMPT.md`, section 8): the
same laws, kept in the same format as LAM ASM's `docs/perf/100x`. A metric's target is its baseline ÷ 100;
three real attempts come before a limit test; nothing gets worse.

- [targets.json](targets.json): the metrics, their baselines and targets.
- [ledger.jsonl](ledger.jsonl): the baseline, then each attempt's line and its before and after.
- [limits.json](limits.json): the limit tests (none yet).

**The scroll bench** (`crates/rustryx-components/src/app_shell/scroll_bench.rs`): an AppShell (its top nav
beside its side nav, as LAM ASM's) around a page as dense as LAM ASM's MT5 Stats › Historical (six stat
cards and a 160-row, eight-column table whose rows take the pointer), scrolled as LAM ASM's
`perf.mjs --suite scroll` scrolls: 30 wheel steps of 40 px, then a fling of 2,400 px down and back in 48 px
steps. Each frame is timed (the wheel event and the frame it draws), and the page's builds are counted.
Three pages: drawn inline in the root view's render (as LAM ASM draws its pages), a kept view (fork patch
R68), and a kept view replayed moved (fork patch R75, `Window::set_moved_view_reuse`):

```
cargo test -p rustryx-components --lib app_shell::scroll_bench -- --ignored --nocapture --test-threads 1
```

It runs on GPUI's test platform: CPU work per frame (build, layout, prepaint, paint, the scene), not the GPU.
The browser and native numbers of the real example (`tools/browser-check.mjs`, `tools/measure-native.ps1`,
the `profiler` feature's frame times) are not taken yet.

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
at 200 Hz (95.6-97.6% of the frames moved there, LAM ASM's suite, the same night).

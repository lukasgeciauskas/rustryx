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

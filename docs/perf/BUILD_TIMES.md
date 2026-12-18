# Build times: the components split

How long an edit takes to rebuild, measured to decide and to prove the split of `rustryx-components` into
crates (2026-12-18, LAM ASM's session Job A: `rustryx-components-core`, `rustryx-table`, `rustryx-chat` and
the facade `rustryx-components`; PR 5). Taken again, the same way, for any later cut.

## The method

- **The variants:** `main` at `e501ff3` (`rustryx-components` one crate of 203,970 lines) against the split at
  `b438f4d` (`rustryx-components-core` ~162,000 lines, `rustryx-table` = table + power_search 25,389,
  `rustryx-chat` = chat + markdown 16,026, the facade a few hundred), each in its own worktree.
- **The conditions:** LAM ASM's PC (16 threads, 32 GB), on mains power, nothing else building (every other agent
  in a quiet window, LAM ASM's live-run lock held), 05:20-06:22. Both variants build into the same `target/`
  (`[profile.dev]`: opt-level 1, incremental), warm: one untimed build of each first.
- **An edit:** one comment line inserted in a function body (above the first line of the file that starts a
  `fn` and ends in `{`), so the lines below it move as a real edit's do. (A comment changed in place moves no
  span, and incremental reuses everything: ~11 s no-op builds, which were thrown away.)
- **What is timed:** `cargo test -q -p <the crate that owns the file> --no-run` (`rustryx-components` before;
  `rustryx-chat`, `rustryx-table` or `rustryx-components-core` after), then `cargo build -q -p rustryx-gallery`.
- **The takes:** three, before and after interleaved (take 1 before then after, take 2 after then before, take 3
  before then after); the median of each.

## The numbers

| The edit | The file | `cargo test --no-run` (s): before → after, median | the takes | `cargo build -p rustryx-gallery` (s): before → after, median | the takes |
|---|---|---|---|---|---|
| a leaf: chat | `chat/bubble.rs` | 112.2 → **41.4** (37%) | 120.6, 112.2, 83.9 → 42.4, 41.4, 39.9 | 67.9 → 58.1 (86%) | 67.9, 72.5, 57.1 → 58.1, 61.7, 26.3 |
| a leaf: table | `table/cells.rs` | 91.6 → **15.1** (16%) | 97.0, 91.2, 91.6 → 16.2, 15.1, 15.1 | 58.6 → 28.8 (49%) | 62.2, 57.2, 58.6 → 29.2, 28.4, 28.8 |
| the core: overlay | `overlay/dialog.rs` | 110.4 → **82.6** (75%) | 116.7, 110.4, 110.3 → 108.2, 82.6, 82.1 | 62.6 → 54.1 (86%) | 66.1, 62.4, 62.6 → 57.0, 53.9, 54.1 |
| the core: button | `button/mod.rs` | 110.7 → **82.2** (74%) | 119.5, 110.7, 110.7 → 83.3, 82.2, 82.0 | 67.3 → 57.4 (85%) | 70.7, 67.3, 66.3 → 59.4, 57.4, 57.4 |

## What they say

- **The targets** (Job A): an edit in a leaf crate rebuilds its tests in **16-37%** of the time before (target:
  at most 40%, met); an edit in the core is **25% faster**, not slower (target: within 5%, met): its crate is a
  fifth smaller, and its test program no longer carries the Table's and Chat's tests.
- **The gallery** after a leaf edit takes 49-86% of the time before: it is bound by what sits above the leaf (the
  facade, `rustryx`, the lab, rich text, the gallery itself and its link), which the split does not touch. A
  core edit now passes through two more crates on its way up (`rustryx-table`, then `rustryx-chat`, which the
  lab and rich text wait for); with incremental builds each costs a second or two, less than the core's own
  rebuild saves.
- **What is next** (only after this split is merged and released, judged by the same proof): the ~45,000 lines
  between the core's base cycle and the leaves (the date and time inputs, the calendar, the wheel, the
  tokenizer, the typeahead, the multi selector, pagination, people, code blocks and their theme, theming and the
  rest) as a crate of their own. In non-test code the base cycle is only twelve modules (overlay, button, input,
  field, choice, list, layout, text, status, containers, slider, link: ~57,000 lines); the rest of the 43-module
  cycle closes through tests and their shared host, so a deeper cut would move those tests up first.

# Handoff: where the port stands, and how to pick it up

Read this at the start of a new session, after `CLAUDE.md`. It records the state
of the work, the owner's standing instructions, the workflow that every
milestone has followed, and what comes next. Update it at the end of each
milestone.

_Last updated: 2026-11-29, after M15 (RTL, high contrast, polish): every planned milestone is done._

## State

- **Milestones done:** M0, M1, M1.5, M2, M3, M4, M5, M6, M7, M8, M9, M10, M11, macOS
  support (a first-class platform), M12, M13, M14 and M15: every milestone of the first plan.
  Added since and done: M16 (the last right-to-left gaps, then backdrop blur) and M17
  (headless agent tooling after rune). Details and dates are in
  [`PLAN.md`](PLAN.md); each milestone's notes list what was pulled forward,
  invented or carried.
- **Parity:** core 110/110, charts 6/6, lab 47/47, richtext 4/4, page templates 58/58 (`cargo run -q -p rustryx-cli -- parity`,
  which counts each package).
- **Last commits on `main`:** M16 and M17: layout direction (R27) and the right-to-left
  gaps, backdrop blur (R2) on every renderer and the four components upstream blurs behind,
  and the headless tooling after rune (pictures, both trees, scripts, keycaps, CI's
  headless runs). CI runs on
  ubuntu, windows, macos and wasm for each push; check it with `gh run list`.
- **GPUI:** the owner's public fork, https://github.com/lukasgeciauskas/zed,
  branch `astryx`, cloned at `../zed-astryx`. The workspace pins rev
  `b2f0ad87310dfe6eef6c8260b4c03a1d2806f2d3` (patches R1 to R3 and R5 to R48 on Zed `06e8349`,
  2026-11-29, with R3's Metal path and R16's macOS and Linux pickers; see
  [`gpui-fork.md`](gpui-fork.md)). The `[patch.crates-io]` block in
  `Cargo.toml` (async-task, calloop) is legitimate and stays.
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
2. Implement in `crates/rustryx-components/src/<module>/`, with every prop mapped
   in a `ComponentDoc` (`doc.rs` registry) and a gallery example in
   `examples.rs`.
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
   - `cargo fmt --all -- --check`
7. Commit, push, and watch CI: `gh run list --limit 3`, `gh run watch <id>`.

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

## Next

- M18 to M24 (`docs/PLAN.md`) take the port to 1.0. M18 is closed (CI green on
  `b20c035` and `b3629c1`, gallery deployed 2026-11-30, build folders cleaned). Built
  since: the GStreamer media engine (M19), GTK 4 pickers (fork patch R16 on Linux),
  backdrop filters with Chromium's mirrored edge, Skia's downsampling and `saturate`
  (R35), hover through key presses (R36), scroll latching (R37), R28 to R34, `Intl`'s
  date forms and M21 stage 3's relations (`aria-controls` in about 35 cases, header
  `aria-labelledby`, live regions), with `--a11y` reporting relations, and R41's text
  content in use (decoration `aria_hidden` as upstream marks it, the inline flow's and
  rich text's painted text, `AnnounceRenderedText`, names read from content). To find
  decoration that leaks into the tree, diff the text nodes of every scene's `--a11y` dump
  before and after a change (`--list-scenes`, about 40 s for all of them).
- Next, in order: RichTextEditor's relations (M21); the rest of M20 (letter spacing as
  R38, sticky containment, the scrolling bundle, partial redraw, paragraph bidi,
  per-side forced-colors borders); M19 stage 3 (hot-patching on Linux needs `dx` in
  WSL: ask the owner before installing); M21 stages 2 and 3's audits; M22 to M24.
  `docs/MAINTENANCE.md` is the monthly Zed and upstream update.

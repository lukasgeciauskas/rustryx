# Rustryx — agent guide

A 1:1 Rust port of Meta's Astryx design system (`../Astryx`, React) onto Zed's
GPUI, through the owner's fork (`docs/gpui-fork.md`) pinned to one revision. The
roadmap is `docs/PLAN.md` (milestones M0–M15); known problems are in
`docs/KNOWN_ISSUES.md`.

**Starting a session:** read `docs/HANDOFF.md` first. It records where the work
stands, the owner's standing instructions (a 1:1 replica; build what GPUI lacks;
finish whole milestones), the per-stage workflow and what comes next.
`docs/MAINTENANCE.md` is the monthly Zed and upstream update.

## Before writing code, look things up

Don't guess. GPUI changes often, and upstream Astryx is the specification.

- `cargo run -q -p rustryx-cli -- docs`: guides.
  - `gpui`: a cheat sheet verified at the pinned rev, with the test patterns.
  - `conventions`, `customization`, `effects`, `porting`.
  - `headless`: pictures, element trees and scripted input with no window.
  - `live`: the live-data cache (polling, shared requests, unchanged answers that draw
    nothing), the network under it (`net`: JSON over HTTP, WebSockets, native and web),
    growing and long charts, what an update costs, and tapes (`net::tape`: a backend
    recorded once and replayed in tests and headless runs).
- `cargo run -q -p rustryx-cli -- component <Name> --dense`: upstream props and guidance,
  plus the Rust API once ported. `component --list` lists everything; `parity` shows what
  is left.
- `cargo run -q -p rustryx-cli -- tokens <filter> --theme neutral --mode dark`: token
  names, Rust fields and values.
- `cargo xtask gpui-src`: where the pinned GPUI source is. Grep `crates/gpui/src` and
  `crates/gpui/examples` for any API you are unsure of.
- Upstream behavior specs: `../Astryx/docs/specs/components/<Name>/<Name>.spec.md`
  (numbered FR/AR items become tests).

## Commands

| Task | Command |
|---|---|
| Inner loop | `cargo check -p <crate>` (~1–2 s incremental) |
| Gallery, native | `cargo run -p rustryx-gallery` (`GALLERY_THEME=butter GALLERY_MODE=light GALLERY_PAGE=buttons GALLERY_SCROLL=400` to pick a start state; `GALLERY_SECTION=Schedule` picks a section of the Lab, 3D or Templates page; `GALLERY_CONTRAST=more`, `GALLERY_MOTION=reduce` and `GALLERY_FORCED_COLORS=night-sky` simulate the system's settings; `GALLERY_DIR=rtl` lays pages out right to left) |
| Gallery edit loop | `cargo xtask dev`: a save rebuilds and relaunches the gallery in place (same page, theme, mode, window, scroll) in about 4 s; editing `spec/themes/*.json` re-applies the theme live with no rebuild |
| True hot-patching | `cargo xtask install-dx` once, then `cargo xtask dev --hot-patch`: edits patch into the running gallery in about 0.6 s; layout or dependency changes need the hot-restart loop (`docs/KNOWN_ISSUES.md`) |
| Gallery, browser | `cargo xtask web` (http://127.0.0.1:8080; `?page=buttons&theme=butter&mode=light&scroll=400` picks the start state; `&section=` too) |
| Check the browser gallery | `cargo xtask web --no-serve`, then `node tools/browser-check.mjs --serve apps/gallery/dist --pages "Buttons,Overlays" --out-dir shots/`: headless Chrome over the DevTools protocol (Node's built-ins only) reports console errors, exceptions and `panicked at`, frame timing (`--max-p95 MS` fails a slow page) and saves screenshots; SwiftShader by default, `--gpu` for the real GPU (`--use-angle=d3d11`); `--wheel` checks that a Ctrl+wheel is left to the browser's zoom and `--pinch page|app` what two fingers do on a phone; `--theme`, `--mode`, `--scroll`, `--section`, `--dir`, `--json` |
| Other browsers | `node tools/firefox-check.mjs --serve target/web/lam-asm --path '?signed-in' --out shot.png`: headless Firefox over WebDriver BiDi (portable at `C:\Users\lukas\tools\firefox-161.0.1\app\core\firefox.exe`), with `--steps`, `--pref`, `--size`, `--dpr`; `tools/safari-check.mjs` drives safaridriver on macOS (CI's macOS job runs it: `tools/ci-macos.sh safari`, artifact `safari-screenshots`) |
| Upstream's stories as pictures | Build `../Astryx`'s Storybook without installing (`cd ../Astryx/apps/storybook && node ../../scripts/generate-i18n-runtime.mjs && STORYBOOK_DISABLE_TELEMETRY=1 node_modules/.bin/storybook build -o dist`), then `node tools/storybook-shots.mjs --dist ../Astryx/apps/storybook/dist --out-dir shots/sb --match core-button` (`--first`, `--theme`, `--mode`, `--dir`, `--list`): each story's rendered root as a PNG, for a side-by-side check with `--snap` |
| A release apps pin | Push, wait for CI, then `cargo xtask release X.Y.Z` (version, CHANGELOG's Unreleased notes with what it is built on, README's snippet, a commit and an annotated tag; it refuses a dirty tree, a red or missing CI run, pins that disagree); `git push origin main vX.Y.Z` with the owner's yes (`docs/MAINTENANCE.md`, step 5) |
| The fork's history | `cargo xtask fork-reach`: every fork revision Rustryx has pinned is held by a branch or tag on GitHub (fetches `../zed-astryx`; `bump-gpui` runs it); `docs/gpui-fork.md`'s "Patches and their commits" maps each patch to its commits |
| Dependencies | `cargo deny check` (`deny.toml`; cargo-deny 0.22.3 is installed); `cargo xtask lock-check [<app>/Cargo.lock] [--warn]` compares an app's lock with ours and fails on a package at a version or source ours lacks |
| Publish the gallery | `cargo xtask deploy --scope lamit` (after each milestone; https://rustryx-gallery.vercel.app) |
| An example on real devices | `cargo xtask deploy --app lam-asm --preview --scope lamit`: the release web build as a Vercel preview, HTTPS for a phone (`--no-deploy` assembles `target/site/rustryx-lam-asm` and lists it); `?diag` in the address shows the web template's readout (renderer, adapter, module, load marks, frames and their cost, memory, battery; Copy, tap to fold); `?turnstile=<site key>` and `?vapid=<public key>` are the example's switches (`docs/LAM_ASM.md`, "What needs a real machine") |
| An app's browser build (any repository) | In the app's directory: `rustryx web build --release` (into `target/web/<package>`; `--check` is the quick build that only checks it builds and runs: the `wasm-check` profile, no LTO, opt-level 1, one module, into `target/web-check/<package>`, never shipped or measured; `cargo xtask web --check` for the gallery), `rustryx web serve` (the dev server, with `dev_proxy`), `rustryx web deploy --scope <team> --no-deploy`; from this checkout `cargo run -q -p rustryx-cli -- web build --manifest-path ../app/Cargo.toml`. `cargo xtask outside-app --web` builds the starter app that way and checks it in headless Chrome (`target/headless/outside-app-web.png`) |
| Web Push by hand | `node tools/push-test.mjs keys`, then `send --sub <file, JSON or clipboard>` (Node's built-ins: RFC 8291 encryption, VAPID; `selftest`); `node tools/push-check.mjs` runs the example's push test end to end in headless Chrome |
| Look at the gallery (any OS) | `target/debug/rustryx-gallery.exe --snap shot.png --scene Buttons`: no window at all, the platform's renderer on a virtual clock (`--dir rtl --mode dark --forced-colors night-sky --scroll 800 --scale 2`, `--tree tree.json` for every painted element's bounds, colors and text style, `--a11y a11y.json` for the accessibility tree, `--script s.json` to click and type by accessible name, `--net-replay tape.json` to answer the app's HTTP and WebSockets from a recorded tape, `--out`, `--strip`, `--video`; `--list-scenes`, `--help-headless`; see `rustryx docs headless`). Prefer it to window captures |
| Screenshot of the real window (Windows) | `powershell -File tools/capture-window.ps1 -Exe target/debug/rustryx-gallery.exe -Out shot.png`: the window opens off-screen, unfocused and out of the taskbar (`GALLERY_HEADLESS=1`); `-Visible` opens it normally; for a running window, `tools/capture-running.ps1 -Name rustryx-gallery -Out shot.png` |
| Screenshots (macOS) | CI's `macos` job runs `tools/ci-macos.sh gallery|fork`; `gh run download <id> -n macos-screenshots`, then read the PNGs |
| Type-check for macOS | `cargo check --target aarch64-apple-darwin` (see HANDOFF's macOS lessons for the Metal placeholder) |
| What is in the browser build | `cargo xtask web --app lam-asm --release --no-serve`, then `node tools/wasm-size.mjs target/wasm32-unknown-unknown/wasm-release/lam-asm-example.wasm --map target/wasm32-unknown-unknown/wasm-release/lam-asm-example.map --compressed`: code and data by crate, generic instances, each group's size on the wire; `--max-brotli BYTES` fails over a budget. The example's release web build splits its pages into lazy parts (`web/app.json`'s `split`; `--no-split` builds the whole module): the main module and each part, with their function names, are in `target/wasm32-unknown-unknown/wasm-release/lam-asm-example-split/` (and `-webgpu-split/`) |
| Guard what an app's browser build links | `node tools/wasm-guard.mjs --package <pkg> [--features a,b] [--no-default-features --webgpu-only]`: `cargo tree` for wasm32 fails when the build links what the web build leaves out (regex engines, jiff's zone database, `icu_datetime`, the SVG renderer and PNG decoder; with `--webgpu-only` naga, wgpu-core and wgpu-hal), saying why, what to use instead and who pulls it in; `--max-brotli BYTES --module FILE` adds `wasm-size`'s budget. Run it on an app that links crates of its own |
| How the browser build loads | `node tools/web-load.mjs --serve target/web/lam-asm --gpu --network fast4g --cpu 4 --floor`: headless Chrome, the directory served with brotli as a static host does; first paint, interactive (the app's first frame), bytes and the repeat visit from the service worker; `--network broadband`, `--max-interactive MS`, `--shot-shell PNG`, `--verbose`; `--idle 10 --max-idle-frames 0` counts the animation-frame callbacks of a page with nothing to draw; `--path '?signed-in#/console'` opens a route (the example's page opens on its sign-in form, an HTML shell, unless the address says `signed-in`) |
| Measure a native app (Windows) | `powershell -File tools/measure-native.ps1 -Exe target/release/lam-asm-example.exe`: time to the window, idle CPU (by the cycle counter) and wakeups by thread, memory and size, with the window off-screen (`LAM_ASM_HEADLESS=1`, `GALLERY_HEADLESS=1`); the numbers and budgets are in HANDOFF's "Performance" |
| What a frame costs (native) | `cargo build --release -p rustryx-lam-asm-example --features profiler`, then run it with `LAM_ASM_FRAMES=frames.log`: every five seconds a line with the frames drawn and their median render, layout, paint and present times (`rustryx::primitives::frame_times`). `LAM_ASM_LIVE=40` makes the fleet forty accounts that report every second (`?live=40` in the browser) and `LAM_ASM_ROUTE=mt-stats` opens on a page (no leading slash from Git Bash, which rewrites one as a path) |
| Tests | `cargo xtask check` while working: fmt, clippy and the tests of the crates a change touches and every crate that depends on them, plus the quick xtask checks (27 s after a one-crate edit on the dev machine; `--dry-run` lists the steps); `cargo xtask check --full` (the whole finish list, as CI) before a release; `cargo test --workspace` alone runs every test. Dev and test builds are at opt-level 1 (`[profile.dev]`): the tests run about 3× faster for a slower first build; never measure speed on them |
| A new app on Rustryx | `cargo run -q -p rustryx-cli -- new ../my-app` (`--path .` takes `rustryx` from this checkout rather than README's tag; `--split` adds a page in a lazy browser part): its own workspace, README's dependency and `[patch.crates-io]`, our toolchain, build profiles and `Cargo.lock`, a window, `--snap`, a test and a CI workflow (`apps/cli/src/new.rs`, `apps/cli/starter/`) |
| Check an app outside the workspace | `cargo xtask outside-app --wasm --snap` (`--web --split`: its split release web build in headless Chrome): that app in the OS's temp dir with a path to this checkout, built on this repo's target dir (here about 1 min natively, 50 s for wasm32), its test run, its window drawn to `target/headless/outside-app.png`, then how its `Cargo.lock` differs from ours (`--dir`, `--wasm-only`; CI runs it) |
| Regenerate from upstream | `node tools/export/export-all.mjs ../Astryx`, then `cargo xtask codegen` (see `UPSTREAM.md`) |

Measured on the dev machine (Windows, debug): an edit in `rustryx-theme` or
`rustryx-primitives` rebuilds the gallery in about 3.7 s, and `cargo check` takes
1–2 s. The first build of GPUI takes minutes. A worktree or a helper agent builds into a
slot of this checkout's build folder (`CARGO_TARGET_DIR=<this checkout>/target/agent-<letter>`),
kept from session to session, not a fresh `target/` of its own: a cold build of the
workspace is 4-7 minutes. A try of an app's browser build that only has to build and run
takes `rustryx web build --check`; a release build is for numbers and what ships. CI takes
about 32 minutes (the macOS checks run as three jobs, and only `main` saves caches): push
early and keep working while it runs.

## Rules

- **Generated files:** never hand-edit `*/generated/*`, `spec/`,
  `crates/rustryx-icons/assets/` or `crates/rustryx-themes/fonts/`. Change
  `tools/export` or `xtask/src/codegen` and regenerate. CI runs
  `cargo xtask codegen --check`.
- **Tokens:** read them during render with `rustryx_theme::current(window, cx)`. Never
  hard-code a value a token provides.
- **Fonts:** never set `.font_family()` to an unregistered font; GPUI panics. Use
  `ThemeStyled::font_stack`.
- **GPUI:** it comes from our fork (`docs/gpui-fork.md`), pinned to one revision that every
  app shares. Renderer patches go to the fork via `cargo xtask gpui-local on`; everything
  else is filled in this layer (see `rustryx docs effects`).
- **Licensing:** code adapted from GPUI or gpui-component (Apache-2.0) keeps an
  attribution comment. Never copy from Zed's GPL crates (`editor`, `ui`, the Zed app).
- **New components:** follow `rustryx docs porting`. A component's module goes into
  `crates/rustryx-components-core/src/<name>/` (the Table and Power Search are `rustryx-table`'s,
  Chat and Markdown `rustryx-chat`'s, above the core); `rustryx-components` re-exports every module
  under one path (`rustryx::components::<name>`). That includes registering a `ComponentDoc` in
  `crates/rustryx-components/src/doc.rs` (the registry; the types are the core's) and a gallery example.
- **Before you finish** (`cargo fmt --all`, then `cargo xtask check` runs the rest of this list for what
  the change touches: its crates and every crate that depends on them, and the quick xtask checks always;
  a change outside the crates, or `--full`, is all of it. Without `--full` it leaves the release build
  and cargo-deny to CI, which runs both on every pull request; `--dry-run` lists the steps):
  - `cargo fmt --all`;
  - `cargo clippy --workspace --all-targets -- -D warnings`;
  - `cargo test --workspace`;
  - the optional features, which neither of those builds: `cargo clippy -p rustryx-primitives
    -p rustryx-lam-asm-example --features
    rustryx-primitives/profiler,rustryx-primitives/net,rustryx-lam-asm-example/profiler,rustryx-lam-asm-example/net
    --all-targets -- -D warnings` and `cargo test -p rustryx-primitives --features net --lib
    net::`;
  - `cargo xtask codegen --check`;
  - `cargo xtask check-pins` (one fork revision in Cargo.toml, Cargo.lock, README and
    UPSTREAM; no `gpui-local` block) and `cargo xtask patch-check` (Zed's
    `[patch.crates-io]` entries our graph needs, repeated here and in README);
  - `cargo xtask lock-check` (one version of what must match GPUI or a tool; wasm-bindgen at the
    CLI's version) and `cargo deny check` (`deny.toml`: advisories, yanked crates, sources,
    licences);
  - `cargo xtask licenses --check` (after a dependency change, `cargo xtask licenses`
    rewrites `licenses/THIRD_PARTY_LICENSES.md`);
  - `cargo build -p rustryx-gallery --target wasm32-unknown-unknown`;
  - `cargo build --release -p rustryx-lam-asm-example` (only a release build shows what the
    optimizer does; with other builds running, `CARGO_BUILD_JOBS=8`).

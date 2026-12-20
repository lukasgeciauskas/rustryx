# Rustryx

## cold and L9

Rustryx is a Rust port of [Astryx](https://github.com/meta/astryx), Meta's open source
design system, built on [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui),
Zed's GPU-accelerated UI framework. It runs natively on Windows, macOS and Linux
and in the browser (WebAssembly), with no React or web view.

> **Status:** every milestone of the plan (M0 to M15) is done: the theme pipeline and
> tooling, foundations, controls, the editing engine and fields, overlays, collections,
> tables, dates, the shell and navigation, content (Markdown, CodeBlock, Chat), motion and
> touch, theme authoring, charts, the lab, rich text, right-to-left mirroring, forced colors
> and the system's accessibility settings. All of upstream's 110 core components, 6 chart
> components, 47 lab components, 4 rich-text components and 58 page templates are ported.
> See
> [`docs/PLAN.md`](docs/PLAN.md) for the full-parity roadmap,
> [`docs/HANDOFF.md`](docs/HANDOFF.md) for the current state,
> [`UPSTREAM.md`](UPSTREAM.md) for the synced upstream commit, and
> [`docs/KNOWN_ISSUES.md`](docs/KNOWN_ISSUES.md).

## Crates

| Crate | Purpose |
|---|---|
| `rustryx` | Facade. Depend on this one. |
| `rustryx-theme` | Design tokens, themes, light/dark appearance |
| `rustryx-primitives` | Headless behavior: context, focus, keyboard, layers, editing |
| `rustryx-i18n` | Locales, message catalogs (ICU MessageFormat), text direction |
| `rustryx-effects` | CSS effects GPUI lacks: multi-stop gradients, edge fades, shapes |
| `rustryx-themes` | The seven published themes and their fonts, one cargo feature each |
| `rustryx-icons` | Built-in icons |
| `rustryx-components` | The components, under one path (`rustryx::components`), and the registry of their docs |
| `rustryx-components-core` | The components but the four below, one module per upstream component |
| `rustryx-table` | The Table and Power Search, above the core |
| `rustryx-chat` | Chat and the Markdown component, above the core and the Table |
| `rustryx-syntax` | Syntax highlighting for CodeBlock and the code editors |
| `rustryx-markdown` | Markdown: upstream's parser and its mdast-aligned AST |
| `rustryx-charts` | Charts: scales, shapes, `Chart` and its marks |
| `rustryx-lab` | The lab components (upstream's experimental package) |
| `rustryx-richtext` | Rich text: a document engine, RichTextEditor and its toolbar, RichTextView, the lossless Markdown round trip |
| `rustryx-headless` | Headless runs for agents and tests: an app with no window on the platform's renderer and a virtual clock, scripted input, pictures and element trees (`rustryx docs headless`) |
| `rustryx-web` | An app's browser build: the wasm, the web template's page, a dev server and a Vercel deploy (the CLI's `rustryx web`, `cargo xtask web --app`) |
| `rustryx-cli` (`apps/cli`) | The `rustryx` CLI |

## Using Rustryx in your app

GPUI is not published on crates.io at a current version, so Rustryx depends on our fork of
Zed's git repository at one pinned revision, and **re-exports it**: write `rustryx::gpui`
and `rustryx::gpui_platform`, and never name `gpui` or `gpui_platform` in your own
`Cargo.toml`. A copy of your own at another revision would build, but its types would not
mix with Rustryx's.

Pin a release tag (`CHANGELOG.md` lists them, each with the GPUI revision, toolchain and
patches it is built on). Rustryx follows 0.MINOR.PATCH until 1.0: a MINOR release asks
something of your app (a new GPUI revision, toolchain or patch, or an API change), a PATCH
release does not. Commit your app's `Cargo.lock`, starting from Rustryx's at the tag, and a
`rust-toolchain.toml` copied from it, and move both only with a new tag: an app's lock is
its own, so without that its dependencies can come out newer than anything Rustryx tested
(see [Your lockfile](#your-lockfile) below).

```toml
[dependencies]
# GPUI comes with it (`rustryx::gpui`, `rustryx::gpui_platform`). Features: see below.
rustryx = { git = "https://github.com/lukasgeciauskas/rustryx", tag = "v0.12.0" } # or path = "../rustryx/crates/rustryx"

# Zed patches these crates for GPUI. Patches apply only at a workspace root,
# so your app must repeat them, exactly as Rustryx's Cargo.toml does.
[patch.crates-io]
async-task = { git = "https://github.com/smol-rs/async-task", rev = "41fd3359c75e221bd8b187a8ee361aa309c1714c" }
calloop = { git = "https://github.com/zed-industries/calloop", rev = "3759371fee14c40066d64777e2a36b6ffcc22590" }
khronos-egl = { git = "https://github.com/zed-industries/khronos-egl", rev = "42214b36347b108fd9630ca6254b96dde59e04fe" }
async-process = { git = "https://github.com/zed-industries/async-process.git", rev = "0b6d6713570af61806e1e5cb40e0f757cb93fd9d" }
windows-capture = { git = "https://github.com/zed-industries/windows-capture.git", rev = "f0d6c1b6691db75461b732f6d5ff56eed002eeb9" }
```

(Rustryx 0.1.0 predates the re-export: an app pinned to `v0.1.0` names `gpui` and
`gpui_platform` itself, at the same revision, as that tag's README shows.)

**Features** of `rustryx`, set on that line (`features = ["charts", "headless"]`):

- On by default: every theme with its fonts (`themes`, `bundled-fonts`), the translated
  catalogs (`locales`), each locale's sort order (`collation`), every image format beyond
  PNG (`image-formats`), and `webgl`. To ship fewer fonts, turn off default features and
  pick `theme-neutral` (or any other `theme-*`).
- The optional packages: `charts`, `lab`, `richtext`; `headless` (native targets: runs
  with no window, `rustryx docs headless`); `net` (the native HTTP and WebSocket clients);
  `json-themes`.
- GPUI's platform: what each platform needs is always on (Wayland and X11 on Linux, the Core
  Text text system on macOS). `webgl` keeps the browser's WebGL2 fallback for browsers
  without WebGPU; `browser-text` has the page shape and draw the text, for a smaller browser
  build; `gtk-pickers` gives the native date and time pickers on Linux (GTK 4; without it
  the native picker modes fall back to Astryx's own); `runtime-shaders` compiles the Metal
  shaders when a macOS app starts rather than with Xcode's `metal` when it builds.

A browser build can be made smaller by leaving parts out (`docs/LAM_ASM.md`, "Performance",
and `examples/lam-asm/Cargo.toml`): `rustryx` without its default features (the translated
catalogs, ICU's sort tables, every image format beyond PNG, the themes you don't use), and a
second module without `webgl` for browsers that have WebGPU.

Then set up Rustryx when the app starts. GPUI's derive macros (`IntoElement`, `Render`,
`Action`), `actions!` and `#[gpui::test]` write `gpui::` paths, which `use rustryx::gpui;`
resolves in the modules that use them:

```rust
use rustryx::gpui;

rustryx::gpui_platform::application()
    .with_assets(rustryx::Assets::new()) // serves the icons; wrap your own source with `with_fallback`
    .run(|cx: &mut gpui::App| {
        rustryx::init(cx);
        rustryx::theme::set_theme(rustryx::themes::neutral::theme(), cx);
        rustryx::theme::set_mode(rustryx::theme::ThemeMode::System, cx);
        // open windows; components read `rustryx::theme::current(window, cx)`
    });
```

In a browser, call `rustryx::gpui_platform::web_init()` first (panics and logs to the
console).

Use the Rust toolchain in [`rust-toolchain.toml`](rust-toolchain.toml); it matches the
pinned Zed revision. Linux builds also need GStreamer for media playback and, with
`gtk-pickers`, GTK 4: on Debian and Ubuntu, `libgstreamer1.0-dev
libgstreamer-plugins-base1.0-dev gstreamer1.0-plugins-base gstreamer1.0-plugins-good
gstreamer1.0-libav libgtk-4-dev`. `examples/consumer` is an app that uses `rustryx` alone.

### A starter app: `rustryx new`

The `rustryx` CLI writes an app set up as this section says, with a window, a headless
`--snap`, a test and a CI workflow:

```sh
cargo run -q -p rustryx-cli -- new ../my-app                # from a Rustryx checkout: rustryx at the tag above
cargo run -q -p rustryx-cli -- new ../my-app --path .       # rustryx from this checkout instead
cargo run -q -p rustryx-cli -- new ../my-app --split        # also a page in a lazy browser part
cd ../my-app && cargo run                                   # settles Cargo.lock; commit it
```

It writes `Cargo.toml` (its own `[workspace]`, the dependency and `[patch.crates-io]` above,
Rustryx's build profiles), `rust-toolchain.toml`, `Cargo.lock` (Rustryx's, as the CLI was
built with it), `.gitignore`, `src/main.rs`, `web/app.json` (the browser build's page, below)
and `.github/workflows/ci.yml` (build, test and a headless picture on Linux, Windows and macOS,
and the browser build). With `--split` it adds `src/details.rs`, a page behind
`wasm_split::lazy_loader!` that a release browser build (`rustryx web build --release`) fetches
when the page first opens. `cargo xtask outside-app` builds such an app outside this repository,
as CI does, and with `--web` its browser build, opened in headless Chrome (`--split`: the lazy
page fetched only when opened, then drawn from its part).

### The browser build

`cargo build --target wasm32-unknown-unknown` builds the app's module; `rustryx web` builds the
page around it as Rustryx's own examples have it: the web template's host page (a shell painted
at once with the download's progress, a web app manifest and icons, a service worker for an
offline start and Web Push, `?diag` for a readout on a device), lazy parts where the app splits
its pages, `wasm-opt` when Binaryen is installed, GPUI's WebGL prewarm and the app's fonts, all
set in the app's `web/app.json` ([docs/guide/desktop.md](docs/guide/desktop.md), "The web",
lists the fields). In the app's directory:

```sh
rustryx web build --release                    # into target/web/<package>
rustryx web serve                              # builds, then serves on http://127.0.0.1:8080
rustryx web deploy --scope <team> --no-deploy  # the Vercel site, in target/site/<package>
```

Install the CLI from the tag your app pins (`cargo install --locked --git
https://github.com/lukasgeciauskas/rustryx --tag <tag> rustryx-cli`), or run it from a checkout at
that tag (`cargo run -q -p rustryx-cli -- web build --manifest-path ../my-app/Cargo.toml`). It
needs the wasm-bindgen CLI at the version in the app's `Cargo.lock` (below), and says so when
another is installed. The checks in `tools/` (the page in headless Chrome, how it loads, what the
module links and holds) need only Node, and run from the app's directory: the same guide,
"From another repository".

### Your lockfile

Cargo builds an app with the app's own `Cargo.lock`; Rustryx's applies only inside this
repository. An app that starts without it resolves each of its roughly 700 crates to the
newest version that day, which Rustryx's CI never built (a weekly job builds Rustryx on the
newest versions, as an early warning, not a promise). So, with `tag` the tag of your
`rustryx` line (`tag=$(sed -n 's/^rustryx = {.*tag = "\([^"]*\)".*/\1/p' Cargo.toml)`):

- **Seed the lock from Rustryx's at that tag** before the first build (`rustryx new` does):
  `curl -fsSL "https://raw.githubusercontent.com/lukasgeciauskas/rustryx/$tag/Cargo.lock" -o
  Cargo.lock`, then `cargo build`. Cargo keeps every entry it can use, drops the rest and
  adds your own crates. To move to a new tag, change the tag and do the same with its lock;
  your own crates resolve again, so read `git diff Cargo.lock`.
- **Check it** from a Rustryx checkout at the same tag: `cargo xtask lock-check
  ../my-app/Cargo.lock`. It fails on every package your lock has at a version or source
  Rustryx's lacks, GPUI's graph first, with the `cargo update -p <crate>@<yours> --precise
  <ours>` that moves each crates.io one back. A crates.io crate your own code needs in
  another semver series than ours (tungstenite 0.29 beside GPUI's 0.28) is listed "beside
  ours", not failed: Cargo keeps both, and Rustryx's crates never resolve to yours. With
  `--warn` it only reports, for a crate you need newer on purpose. Without a checkout, in your CI after the build (the fork is
  then in Cargo's cache, and xtask builds in about a minute):

  ```sh
  git clone --depth 1 --branch "$tag" https://github.com/lukasgeciauskas/rustryx "$RUNNER_TEMP/rustryx"
  cargo run -q --manifest-path "$RUNNER_TEMP/rustryx/Cargo.toml" -p xtask -- lock-check Cargo.lock
  ```

Rustryx pins one crate exactly, `wasm-bindgen` (`=` in its Cargo.toml): the wasm-bindgen
CLI that prepares a browser build must be that very version (`cargo install
wasm-bindgen-cli --version <the version in Rustryx's Cargo.lock> --locked`), so it moves only
with a Rustryx release, whose CHANGELOG entry says so.

## Accessibility and right to left

Rustryx reads the system's settings natively on Windows, macOS, Linux and in the browser,
and components follow them as upstream follows the browser's media features: reduced
motion, contrast (Windows high contrast and macOS Increase Contrast), and forced colors with
the platform's system colors (`rustryx::primitives::system`; an app can override each).

Right to left comes from the app's locale (`rustryx::i18n::set_i18n(I18n::new("ar"), cx)`
or `.dir(Direction::Rtl)`), and components mirror themselves. GPUI's text and layout have
no direction of their own, so an app whose root reads right to left also sets
`.text_direction(gpui::TextDirection::Rtl).text_right()` on that root: scrollbars move to
the left and text starts on the right, as a browser's `dir="rtl"` does.

## Development

```sh
cargo run -p rustryx-gallery          # the component gallery, native
cargo xtask dev                      # edit loop: relaunches the gallery in place on save; theme JSON reloads live
cargo xtask web                      # the gallery in the browser, at http://127.0.0.1:8080
cargo test --workspace
cargo run -q -p rustryx-cli -- help   # the rustryx CLI: component docs, templates, tokens, guides, parity
cargo xtask gpui-src                 # where the pinned GPUI source is checked out
```

Coding agents start at [`CLAUDE.md`](CLAUDE.md). The `rustryx` CLI is the Rust
port's counterpart of upstream's agent-facing CLI: `rustryx component Button --dense`
shows upstream's props and guidance next to the Rust API, and `rustryx parity`
shows what is left to port. Guides are in [`docs/guide/`](docs/guide/).

`cargo xtask web` needs `wasm-bindgen-cli` at the version in `Cargo.lock`
(`cargo install wasm-bindgen-cli --version <version>`).

Windows release builds compile GPUI's shaders with `fxc.exe` from the Windows
10/11 SDK; debug builds compile them at run time.

macOS builds compile GPUI's Metal shaders with Xcode's `metal` compiler (in Xcode 26
the Metal Toolchain component: `xcodebuild -downloadComponent MetalToolchain`);
`rustryx`'s `runtime-shaders` feature (`gpui_platform`'s `runtime_shaders`) compiles them at
run time instead.

## License

MIT, like Astryx. See [`LICENSE`](LICENSE). Bundled fonts and icons keep their
own licenses; see [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

"Astryx" is Meta's name for its design system. This port is not affiliated with
or endorsed by Meta.

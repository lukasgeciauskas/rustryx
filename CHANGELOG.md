# Changelog

What changes in each release of Rustryx, newest first. The form follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow the policy in
[docs/MAINTENANCE.md](docs/MAINTENANCE.md) (step 5): 0.MINOR.PATCH until 1.0, where MINOR is
anything an app must act on (an API change, a GPUI revision, a toolchain, a new
`[patch.crates-io]` entry) and PATCH is a fix that keeps all of those.

Each release says what it is built on: the GPUI fork's revision, the Rust toolchain and the
upstream Astryx commit. An app takes GPUI through `rustryx::gpui` (one that still names `gpui`
pins that revision), copies `rust-toolchain.toml`, repeats README's `[patch.crates-io]` block,
and commits its `Cargo.lock`, moving it only with a new release.

## [Unreleased]

## [0.2.0] - 2026-12-04

Built on: the GPUI fork (`lukasgeciauskas/zed`) at `ceb7972ffba77eb0638f5834c0add0a718eb58b7` on Zed `06e8349`; Rust 1.100.0; upstream Astryx `5d3a652`. Apps take GPUI through `rustryx::gpui` (one that names it pins this revision), copy `rust-toolchain.toml` and repeat README's `[patch.crates-io]` block.

### Added

- GPUI re-exported from the facade: `rustryx::gpui` and `rustryx::gpui_platform`, at the
  revision Rustryx is built on, so an app names no GPUI crate of its own. `rustryx` sets what
  each platform needs (Wayland and X11 on Linux, Core Text on macOS) and forwards the optional
  parts as features: `webgl` (now a default), `browser-text`, `gtk-pickers` and
  `runtime-shaders` (gpui_platform's `runtime_shaders`). An app that still names `gpui` at
  the same revision keeps working: it is the same crate.
- `rustryx new <dir> [--path <checkout>]`: a starter app with its own workspace, README's
  dependency and `[patch.crates-io]`, Rustryx's toolchain, build profiles and `Cargo.lock`
  (embedded in the CLI when it is built), a window with Rustryx's components, `--snap` for a
  headless picture, a test, and a CI workflow (build, test and a picture on Linux, Windows and
  macOS; the browser build).
- `cargo xtask outside-app [--dir <dir>] [--wasm] [--wasm-only] [--snap]`: that app, written
  outside the repository with a path to the checkout, built natively and for the browser on
  this repository's target directory, its test run and its window drawn headless; then how its
  `Cargo.lock` differs from ours. CI runs it on Linux (natively, with the picture) and in the
  web job (for the browser).

### Changed

- README's snippet for apps: `rustryx` at the tag and the `[patch.crates-io]` block, with no
  `gpui` or `gpui_platform` lines; apps write `rustryx::gpui`. `cargo xtask check-pins` lets
  README name no fork revision (one it names must still be the pinned one).
- `examples/consumer` depends on `rustryx` alone.

## [0.1.0] - 2026-12-04

Built on: the GPUI fork (`lukasgeciauskas/zed`) at `ceb7972ffba77eb0638f5834c0add0a718eb58b7` on Zed `06e8349`; Rust 1.100.0; upstream Astryx `5d3a652`. Apps pin the same GPUI revision, copy `rust-toolchain.toml` and repeat README's `[patch.crates-io]` block.

The first release: what the port is today.

### The library

- Every component of upstream Astryx (`@astryxdesign/core` 0.7.18): 110 core components, 6
  chart components, 47 lab components, 4 rich-text components and 58 page templates, on
  GPUI, natively on Windows, macOS and Linux and in the browser (WebGPU, with a WebGL2
  fallback).
- The seven published themes from upstream's tokens, theme authoring (`define_theme`), light
  and dark, right to left, forced colors, the system's contrast and reduced-motion settings.
- Crates: `rustryx` (the facade: depend on this one; `charts`, `lab`, `richtext`,
  `headless`, `net` and the `theme-*` features), `rustryx-theme`, `rustryx-themes`,
  `rustryx-primitives`, `rustryx-components`, `rustryx-i18n`, `rustryx-intl`,
  `rustryx-regex`, `rustryx-effects`, `rustryx-icons`, `rustryx-syntax`,
  `rustryx-markdown`, `rustryx-charts`, `rustryx-lab`, `rustryx-richtext`,
  `rustryx-headless`, and the `rustryx` CLI.
- For apps (LAM ASM's needs, M25): a system tray, desktop notifications, single instance,
  credential fields, DOM hosts and Turnstile, HoldButton, ColorPicker, routes, `save_file`,
  Web Push, live data (`primitives::live`, `primitives::net`, recorded tapes), and the web
  template (an HTML shell, a service worker, lazy pages, `?diag`).
- Headless runs for tests and agents: pictures, element and accessibility trees, scripted
  input and recorded network traffic with no window (`rustryx docs headless`).

### Requirements

- The GPUI fork at the revision below, for `gpui` and `gpui_platform` (and `gpui_web` for a
  browser build), and README's `[patch.crates-io]` block repeated: async-task, calloop,
  khronos-egl, async-process and windows-capture, Zed's own patches.
- Linux: GStreamer for media, GTK 4 for the native pickers (README lists the packages).

### Known issues

- [docs/KNOWN_ISSUES.md](docs/KNOWN_ISSUES.md) lists what differs from upstream or is not
  built. Among them: a screen reader's press misses a control outside the visible part of a
  scrolled page; forty rows changing every second cost 6.2 ms a tick natively against a 2 ms
  budget.

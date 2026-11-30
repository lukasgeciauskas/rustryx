# Rustryx for LAM ASM

Rustryx is the UI layer of LAM ASM's Rust rewrite (`C:/Users/lukas/Desktop/CodingProjects/LAM ASM`):
the Windows desktop app and the hosted web app/PWA, both in Rust (the owner's choice,
2026-11-30). This file says what LAM ASM's UI needs, what Rustryx covers, what M25 adds and
what is left for later. Keep it current as M25 lands.

## What LAM ASM's UI is today

- `frontend/`: React 19, about 40,600 lines in 253 files, 22 apps (MT5 Account Stats, Risk
  Management, Account and EA Schedulers, EA Controller and Hub, Trade Copying, Strategy Lab
  with Backtesting and the Portfolio Tester, ID Gathering, AI Review, Economic Calendar,
  System Functions and Console, EA Deployer, PCs, Settings with Billing, Social).
- Its kit: a shadcn-style set over Radix (Dialog, DropdownMenu, Popover, Tooltip, Switch,
  Checkbox), `cmdk` for the command palette, 130 Lucide icons, Recharts, Tailwind, Inter and
  JetBrains Mono.
- `connector/cmd/lamasm-desktop`: the Windows setup wizard and tray app, Go with Wails
  (WebView2) and a system tray.
- `docs/DESIGN.md`: its rules (tokens, the app frame, saving, safety tiers, WCAG 2.2 AA).

## Covered by Rustryx

| LAM ASM uses | Rustryx |
|---|---|
| Button, Badge, Card, Skeleton, empty and error states, Notice, Banner | Button, Badge, Card, Skeleton, EmptyState, Banner |
| Dialog, Sheet, Menu, Popover, Tooltip, Kbd | Dialog, AlertDialog, Drawer, BottomSheet, DropdownMenu, ContextMenu, Popover, Tooltip, Kbd |
| Switch, Checkbox, Segmented, Tabs, pill tabs | Switch, Checkbox, SegmentedControl, TabList |
| Text, number, password, email, date, time and file fields, select, textarea | TextInput, NumberInput, DateInput, TimeInput, DateRangeInput, FileInput, Selector, TextArea |
| Combobox, symbol and timezone pickers, account switcher, `cmdk` palette | Typeahead, Selector, MultiSelector, CommandPalette |
| 23 sortable tables | Table (sorting, selection, pagination, virtualization, sticky columns) |
| Toasts with Undo; the press-and-hold confirmation (T3) | Toast (end content for Undo); HoldButton (an extension, M25 stage 3) |
| Recharts line, bar, area, scatter and composed charts, brush, reference lines; the SVG candlestick chart | rustryx-charts (line, bar, area, dot, candlestick, reference line, tooltip, legend); the lab chart's brush and range |
| The console's live logs; AI Review's text | LogStream; Markdown |
| Sidebar, top bar, page header | AppShell, SideNav, TopNav, Layout |
| Lucide icons; Inter and JetBrains Mono | rustryx-icons (Lucide); themes register fonts (Inter would be registered by LAM ASM's theme) |
| Accent and LIVE colour customization | Themes built at run time (`define_theme`); the ColorPicker comes in M25 |
| Local storage, clipboard, time zones, `Intl` dates and numbers | `rustryx_primitives::storage`, GPUI's clipboard, jiff, rustryx-i18n |

Rustryx has much more than LAM ASM uses today, for its UI upgrade: PowerSearch filters,
Schedule, Stat, TreeList, rich text, themes with light and dark modes, high contrast and
forced colours, right to left, and screen-reader support on native platforms.

## M25: what LAM ASM needs that Rustryx did not have

| Need | Where | Status |
|---|---|---|
| ColorPicker | Rustryx (an extension: Astryx has none) | done (M25 stage 1) |
| `save_file`: a save dialog natively, a download on the web (AI Review's export) | rustryx-primitives | done (M25 stage 1) |
| URL routing on the web (the address bar and Back follow the app) | rustryx-primitives (`route`) | done (M25 stage 1); the gallery uses it |
| A LAM ASM-like example app proving every part, native and web, snapshot-tested in CI | `examples/lam-asm` | done (M25 stage 1): every screen type, 10 headless snapshot tests |
| A system tray icon with a menu and a state colour | the fork (R47); tray pictures in `rustryx::icons::tray` (a status dot or tint in a token colour, 16 to 32 px at 1x and 2x) | done (M25 stage 2): the example's `desktop` module (green, amber and red icon, the menu, hide to tray), 9 tests on the test platform; `rustryx docs desktop` |
| Desktop notifications | the fork (R48); `rustryx::primitives::notify` (a desktop notification when allowed, else a Toast; actions and a response either way) | done (M25 stage 2): the example's problem alert opens the window; Windows' identity and activator in `desktop::start`; on the web, Toasts and `web_push` (stage 3) |
| Screen readers on the web (an ARIA mirror of the accessibility tree) | the fork's gpui_web (R44) | built in the fork (`66deab3`); Rustryx wiring next |
| Password autofill on the web (real DOM credential inputs) | the fork's gpui_web (R45); TextInput's `credential` and `auto_complete` (upstream `autoComplete`) | done (M25 stage 3): username, email as username, email, current and new password, one-time code, in a named form; the example's sign-in uses them |
| A real DOM element at an element's box on the web (Turnstile) | the fork's gpui_web (R46); DomHost and Turnstile (extensions) | done (M25 stage 3): Turnstile loads Cloudflare's script, renders the widget in a hosted element, hands `on_token` the token and renders again on a theme, size or reset-key change; natively nothing (the example's desktop sign-in offers the device flow) |
| The PWA's host page (manifest, service worker), Web Push from Rust | `tools/web-template`, `cargo xtask web --app <example>`, `rustryx_primitives::web_push` | done (M25 stage 3): manifest and icons, a service worker (offline start, versioned cache, push messages shown and their clicks focusing the app), the download's progress; `web_push` asks for permission and subscribes through the service worker's PushManager with a VAPID key. The example's page is the template's |
| A release wasm build small enough for phones | the `wasm-release` profile, `cargo xtask web --release` (and `deploy`) | done (M25 stage 3): the example 3.9 MB with brotli (5.9 before), the gallery 7.5 MB (10.5); below |
| Press-and-hold confirmation (T3) | HoldButton (an extension) | done (M25 stage 3): the sweep shows progress, letting go early cancels, Space or Enter held, screen readers told what to do and when it is done, reduced motion holds without the sweep; the example's safety tiers use it |
| A press on a field's label focuses (or presses) its control | Field and FieldLabel | done (M25 stage 3): the browser's `<label for>` for every Field-built control |

### The browser build's size (M25 stage 3)

What a phone downloads is wasm-bindgen's module (`*_bg.wasm`), served compressed. Measured
2026-11-30 (MB are MiB; gzip at level 9 and brotli at quality 11 by Node's zlib), each
setting on the LAM ASM example, built for `wasm32-unknown-unknown`:

| Settings | Module | gzip | brotli |
|---|---|---|---|
| `release` as it was (opt-level 3, thin LTO, 1 codegen unit, line-table debug info) | 32.30 MB | 9.60 MB | 5.91 MB |
| opt-level `s` | 33.20 MB | 8.69 MB | 5.27 MB |
| opt-level `z` | 35.16 MB | 8.33 MB | 5.08 MB |
| `z`, no debug info, symbols stripped | 19.92 MB | 6.60 MB | 4.39 MB |
| `z`, fat LTO | 21.50 MB | 6.56 MB | 4.32 MB |
| `z`, fat LTO, no debug info, stripped, `panic = "abort"` | 15.88 MB | 5.69 MB | 3.93 MB |
| the same at opt-level `s` | 18.66 MB | 6.59 MB | 4.41 MB |
| the same at opt-level 3 | 24.40 MB | 8.10 MB | 5.16 MB |
| **`wasm-release`** (the row above's best, symbols kept for wasm-bindgen, which drops the names) | **15.84 MB** | **5.69 MB** | **3.94 MB** |
| `wasm-release` then `wasm-opt -Oz` | 14.71 MB | 5.71 MB | 4.01 MB |

The gallery: 62.06 MB, 17.67 MB gzip, 10.47 MB brotli in `release`; **30.81 MB, 11.06 MB
gzip, 7.47 MB brotli** in `wasm-release` (28.38, 11.08 and 7.54 MB after `wasm-opt -Oz`).
Debug builds are 127 MB (the example) and 206 MB (the gallery).

- `cargo xtask web --release` (and `deploy`) builds `wasm-release`: the example's module halves
  (32.3 to 15.8 MB) and its brotli download shrinks by a third; the gallery's by 29 %.
- `panic = "abort"` changes nothing here: it is already `wasm32-unknown-unknown`'s only
  strategy. One codegen unit was already `release`'s.
- `strip = true` also drops the `target_features` section wasm-bindgen reads (it warns), so
  the profile keeps symbols and `xtask web --release` passes `--remove-name-section` and
  `--remove-producers-section` to wasm-bindgen: the same size, no warning.
- `wasm-opt` (Binaryen) isn't required: on this machine only wasm-pack's download of
  version 117 exists, not on `PATH`, so `xtask` runs it only when `WASM_OPT` names it. Its
  `-Oz` (and `-Os`) makes the module 7 % smaller, which the browser parses and keeps in
  memory, but the compressed download 0.2 to 2 % larger, so it buys nothing on the wire.
- Serve the module compressed (brotli where the host offers it): 3.9 MB for the example,
  7.5 MB for the gallery; the template's service worker keeps it after the first visit.

Not Rustryx's job (LAM ASM's Rust code, with ordinary crates): start at sign-in, a single
instance, WebSockets, Stripe (server-side; the app links out), the connector's file
protocol.

## Later (planned, documented, not needed for LAM ASM)

The rest of M19 to M24 in [PLAN.md](PLAN.md): the side-by-side check against upstream's
Storybook (`tools/storybook-shots.mjs` captures it), the remaining scrolling work
(gutters, content measured past direct children, position fixed), partial redraw,
paragraph bidi, per-side forced-colours borders, M22's system media controls and native
dictation, M23's profiling, and M24's renames and the 1.0 release. Known differences are
in [KNOWN_ISSUES.md](KNOWN_ISSUES.md).

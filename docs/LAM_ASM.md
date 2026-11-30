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
| Toasts with Undo; the planned press-and-hold delete | Toast (end content for Undo); the long-press gesture |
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
| A system tray icon with a menu and a state colour | the fork (R47) | stage 2, in progress |
| Desktop notifications | the fork (R48) | stage 2, in progress |
| Screen readers on the web (an ARIA mirror of the accessibility tree) | the fork's gpui_web (R44) | built in the fork (`66deab3`); Rustryx wiring next |
| Password autofill on the web (real DOM credential inputs) | the fork's gpui_web (R45) | built in the fork (`66deab3`); TextInput's credential fields next |
| A real DOM element at an element's box on the web (Turnstile) | the fork's gpui_web (R46) | built in the fork (`66deab3`); a Turnstile host in Rustryx next |
| The PWA's host page (manifest, service worker), Web Push from Rust | Rustryx and the gallery's host page | stage 3, after R44-R46 |
| A release wasm build small enough for phones | xtask and the build profile | stage 3, after R44-R46 |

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

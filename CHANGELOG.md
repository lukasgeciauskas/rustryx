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

## [0.13.1] - 2026-12-22

Built on: the GPUI fork (`lukasgeciauskas/zed`) at `2840383144b4ba1bff6618c34197a98ac9d06d9c` on Zed `c486b4e`; Rust 1.100.0; upstream Astryx `5d3a652`. Apps take GPUI through `rustryx::gpui` (one that names it pins this revision), copy `rust-toolchain.toml` and repeat README's `[patch.crates-io]` block.

### Fixed

- **A held `HoldButton` can be read in any theme:** while it is held its fill is its variant's own, so a theme that draws
  a destructive button as an outline with red words got red words on red. The new theming target `hold-button-held`
  (`variant`, `size`) draws the button while it is held, on top of `button`'s rules.
- **A toast whose words wrap on a phone** no longer hangs below its place: under 400 px it is given its width outright, so
  it is measured with the lines it shows.

## [0.13.0] - 2026-12-22

Built on: the GPUI fork (`lukasgeciauskas/zed`) at `2840383144b4ba1bff6618c34197a98ac9d06d9c` on Zed `c486b4e`; Rust 1.100.0; upstream Astryx `5d3a652`. Apps take GPUI through `rustryx::gpui` (one that names it pins this revision), copy `rust-toolchain.toml` and repeat README's `[patch.crates-io]` block.

Every theme draws as before: all of this is asked for by a rule or a call.

### Added

- **Metal edges and glass surfaces** (`rustryx::theme::material`; Rustryx's own): `Metal` is one light at up to five
  strengths along an edge (`Metal::VERTICAL`, `VERTICAL_LOW`, `HORIZONTAL`, `RULE`, `FRAME`, or `Metal::white(angle,
  stops)`), and `Glass` a smoked pane with its fill, blur, saturation, metal frame, bevel, corners, shadow and text.
  `Theme::with_rules(Glass::obsidian().rules(FLOATING))` makes every floating surface glass: dialogs, drawers, sheets,
  popovers, menus, submenus, toasts, tooltips and the charts' tooltip. On an element of the app's own:
  `div().metal(Metal::VERTICAL, px(2.))`, `div().glass(&Glass::obsidian())`, `div().bg(Metal::RULE)`.
- **Fields on a line**: `line_field(FIELDS, fill, line, focus)` gives text fields and pickers a well with a bottom line
  and no box; the line thickens under the pointer and takes the focus color, and there is no ring. Any rule that leaves
  a field only a bottom border (`StyleProp::BorderWidths`) does it.
- `StyleProp` takes `BorderWidths`, `Bevel`, `BackgroundGradient`, `BorderGradient`, `BackdropBlur`,
  `BackdropSaturate` and `Glow`; an app that matches it exhaustively adds the arms. `ResolvedTheme::declared`,
  `declared_radius` and `declared_background` read what a rule sets.
- **Theming targets**: `switch-thumb` (and token re-definitions on `switch`), `tab-indicator`, `submenu`,
  `top-nav-mega-menu-panel`, `chart-tooltip`, `chart-crosshair` and `tab-bar-lens`. The focus rings of the switch, the
  checkbox and the segmented control follow a radius the theme sets, so they can be square.
- **`Sparkline`** (charts): a series as one bare line for a list row, with an optional fill, baseline and end dot.
- `ChartTooltip::on_hover(|index, window, cx| ..)`, `crosshair_color` and `crosshair_dash`: a crosshair whose value a
  figure above the chart can read.
- **`TabBar::docked(true)`** (lab): the bar across the whole bottom edge with square corners, instead of the floating
  capsule.
- `ToastViewport::bottom_offset(px)`: the toasts stand above a bar the app docks to the bottom edge.
- `DropdownMenu::menu_max_width(px)`: a menu's greatest width, within which descriptions wrap (`menu_width` is the
  least).
- The GPUI fork's patch R88: `linear_gradient_stops` (two to five stops), `Styled::border_gradient`, `Styled::glow`,
  `Styled::bevel` and `Background::grain`.

### Changed

- A toast whose background a theme sets writes in the text color that background needs, not in the inverse of the
  page's.
- A menu's surface (the fill, border, corners, shadow and backdrop of the `dropdown-menu` rules) is drawn once, by the box
  around its rows, header and footer; a theme that styled both `popover` and `dropdown-menu` got one inside the other.
  A context menu takes its surface from `context-menu` alone.

### Fixed

- A toast on a window narrower than 432 px (a phone) stays between the side gutters; its start was cut off.
- The headless harness: a name that a table's cell or row takes from the control inside it is now that control, so
  `click("More for Demo 7")` presses the button; it pressed the middle of the cell, which missed a small button at the
  cell's start and ran the row's action. (The table was right: a press on the button never reached the row.)

## [0.12.0] - 2026-12-20

Built on: the GPUI fork (`lukasgeciauskas/zed`) at `ccf3192d82c02bd05c584a9f209046fac9fe6a4f` on Zed `c486b4e`; Rust 1.100.0; upstream Astryx `5d3a652`. Apps take GPUI through `rustryx::gpui` (one that names it pins this revision), copy `rust-toolchain.toml` and repeat README's `[patch.crates-io]` block.

### Added
- **Status colors on `Text` and `Heading`** (Rustryx's own; upstream's `color` has none): `TextColor::Error`,
  `TextColor::Warning` and `TextColor::Success` draw in the theme's `--color-text-error`, `-warning` and `-success`
  tokens, so a heading can take a tone, such as a settings page's danger zone heading in the error color
  (`Heading::new(HeadingLevel::H2, "Danger zone").color(TextColor::Error)`). A theme rule sees them as
  `color: error | warning | success`. An app that matches `TextColor` exhaustively adds the three arms.

## [0.11.0] - 2026-12-19

Built on: the GPUI fork (`lukasgeciauskas/zed`) at `ccf3192d82c02bd05c584a9f209046fac9fe6a4f` on Zed `c486b4e`; Rust 1.100.0; upstream Astryx `5d3a652`. Apps take GPUI through `rustryx::gpui` (one that names it pins this revision), copy `rust-toolchain.toml` and repeat README's `[patch.crates-io]` block.

### Added
- **`AppShell::top_nav_drawer(build)`** (Rustryx's own): the top nav as the phone's drawer shows it, built apart from
  the bar. Below the mobile breakpoint AppShell draws the top nav twice, as the bar and in the drawer, and built
  `top_nav`'s builder for both; with its own builder for the drawer, an app can keep its bar as a view between frames
  (`Entity::kept`, which a frame draws once) and build it only when it changes. Without it nothing changes.

### Changed

- **A scroll that leaves or reaches an edge no longer draws the whole window again** (LAM ASM's `scroll-desktop` goal):
  `use_scrollable_area`'s viewport published its new edge state (`at_start`, `at_end`, `is_scrollable`) with a
  window refresh, which drew every kept view again; it now draws again only the view that drew the viewport, the one
  that reads the state in its render. What that view shows is the same. In LAM ASM's fling (down 2,400 px and back) the
  four edge crossings were four of the 7-9 long frames (10-25 ms) on every page whose AppShell main region scrolls.

### Fixed

- **A Table fades its hidden edge from its first frames**: it drew its edge fades, tab stop and overscroll containment
  from its scroll region's last layout, which its first render does not have, and waited for something else to draw
  it again (the window refresh above came along). It now draws itself again when a frame's layout changes what it
  drew from.

## [0.10.0] - 2026-12-19

Built on: the GPUI fork (`lukasgeciauskas/zed`) at `ccf3192d82c02bd05c584a9f209046fac9fe6a4f` on Zed `c486b4e`; Rust 1.100.0; upstream Astryx `5d3a652`. Apps take GPUI through `rustryx::gpui` (one that names it pins this revision), copy `rust-toolchain.toml` and repeat README's `[patch.crates-io]` block.

### Added

- **The push bench** (LAM ASM's Overview, fork patch R84): the scroll bench's `push_bench` and `push_bench_sections`
  draw a page kept inside AppShell again on every push (a push moves one stat card's figure), its cards and table drawn
  in its render or as kept sections, time 60 pushes and count the table's builds (`docs/perf/100x`). On R84 a push
  draws the cards and replays the table: frame p50 13.9-14.8 → 1.22-1.25 ms (a debug build).

### Changed

- **A kept view inside a kept view drawn again replays** (fork patch R84, LAM ASM's `idle` and `actions-phone`
  goals): a kept view drawn again no longer draws every kept view inside it again. One that was not notified or called
  stale, under the same text style, direction and rem size and at the same bounds, clip and opacity, replays its last
  frame when it was drawn or replayed by itself in the frame before; so a page drawn again on each push draws only the
  sections whose figures moved. A cached view drawn again, `Window::refresh` and the inspector draw everything under
  them again, as before; what a frame draws is the same (the fork's equivalence test).
- **MobileNav takes `child_when_shown`**: a child built only in a frame that shows the drawer. TopNav's drawer hands
  it AppShell's side nav, so a phone, which draws its shell every frame, no longer builds the whole side nav for a
  closed drawer (LAM ASM's phone frame: 2.5-2.9% of a scroll's work, headless at 4x; nothing drawn changes).

### Fixed

- **Firefox's mouse notches glide** (fork patch R85, LAM ASM's `scroll-smooth` goal): Firefox gives a notch in pixels
  to a page whose script read the wheel's deltas before GPUI did, and those pixels jumped as a trackpad's; the legacy
  `wheelDelta`'s whole ticks now mark them as a notch, which glides as Chromium's does. A notch in lines reaches the
  app in CSS pixels at Firefox's line, 17 px: a notch moves 102 px, as in Firefox's own pages, where it moved six lines
  of the app's line height (120 px on LAM ASM's pages). A trackpad, touch, Chromium and Safari as before.
- **A scroll lifts an inactive window's frame limit** (fork patch R86, LAM ASM's `scroll-smooth` goal): a mouse wheel
  scrolls a window without the focus (Windows; a browser page whose document lacks it) at a person's pace, under the
  input rate that lifted the inactive window's 30 fps limit, so a glide moved once in about 6.5 frames on a 200 Hz
  display. A scroll now lifts the limit for a second; it asks for no frame itself, and a window nobody scrolled still
  waits for its frame.

## [0.9.0] - 2026-12-19

Built on: the GPUI fork (`lukasgeciauskas/zed`) at `90b47c5f05eaa0bc1859d6ad5fe6b95850d7ad86` on Zed `c486b4e`; Rust 1.100.0; upstream Astryx `5d3a652`. Apps take GPUI through `rustryx::gpui` (one that names it pins this revision), copy `rust-toolchain.toml` and repeat README's `[patch.crates-io]` block.

### Added

- **A headless run turns a mouse wheel that clicks**: `Headless::notch(target, n)` and a script's `notch` event (`n`
  notches, 1 by default, negative up) send what Windows reports for a `WM_MOUSEWHEEL` of whole notches (three lines a
  notch, `ScrollSource::Wheel`), so a scroller's glide (fork patch R79) is seen frame by frame on the virtual clock
  (`wheel` stays a trackpad's precise pixels). Its scenes, frames at 200 Hz: a notch (78 px) glides 150 ms, eased out,
  to where reduced motion's jump lands; a notch every 60 ms moves the page on 228 of 228 frames, 6.8 px at most.

### Changed

- **Keys glide as a wheel's notch does** (fork patch R83, LAM ASM's `scroll-smooth` goal): an arrow, Page Up and Page
  Down, Space, Home and End outside a snap container glide 150 ms, eased out, as one motion with the wheel's glide (a key
  during a notch's glide, or a notch during a key's, goes on from where the first was going), instead of easing in and
  out on their own; GPUI's `list` element glides a wheel's notch too, as the other scrollers have since R79. In a snap
  container, with `Instant` and under reduced motion they move as before.
- **The browser's accessibility mirror does less each frame** (fork patch R82, LAM ASM's `scroll-desktop` goal): it asks
  the DOM only where a node may move, and works out what the root reaches only when the tree's shape may have changed;
  the DOM it writes is the same. Its share of a scroll's busy time on the LAM ASM example 7.1% → 2.0%. A release build
  keeps no per-frame copy of the accessibility tree for the debug dump: there `Window::debug_a11y_tree_json` says no tree
  was kept (a debug build as before).
- **A closed CommandPalette builds nothing, a closed Dialog reads nothing** (LAM ASM's `scroll-desktop` goal): closed, the
  palette builds neither its input field nor its items, and a Dialog returns before it reads the theme; the scroll
  bench's `scroll_bench_kept_moved_overlays` (LAM ASM's closed overlays) frame p50 0.86 → 0.57 ms. Its accessibility
  tree is the same.

### Fixed

- **The canvas's size under Chrome's device emulation** (fork patch R81): with DevTools' device mode or the DevTools
  protocol's `Emulation.setDeviceMetricsOverride`, Chrome reports the canvas's device-pixel box in CSS pixels, so an
  emulated 390 x 844 phone at 3x was laid out a third as wide and drawn three times too large; it now gets the phone's
  own layout. A real phone and a desktop browser take the path they took.
- **The touch wheel turns one row for a browser's pixel notch**: under a finger, Chromium's notch (100 px, which fork
  patch R79 marks a wheel's) took the trackpad's pan; it now turns one row as Windows' notch in lines does (TimeInput,
  DateInput's month and year).

## [0.8.0] - 2026-12-18

Built on: the GPUI fork (`lukasgeciauskas/zed`) at `cc60303e2b75f31e88360a3780d04edd7389fbcf` on Zed `c486b4e`; Rust 1.100.0; upstream Astryx `5d3a652`. Apps take GPUI through `rustryx::gpui` (one that names it pins this revision), copy `rust-toolchain.toml` and repeat README's `[patch.crates-io]` block.

### Added

- **A mouse wheel glides** (fork patch R79, LAM ASM's `scroll-smooth` goal): a wheel's notch no longer jumps a
  scroller by a whole notch in one frame; GPUI's scrollers (the `overflow_scroll` div, `uniform_list`) glide it over
  150 ms, eased out, to exactly where the jump would have ended, a notch during the glide extending it, a quarter of a
  notch at most in one frame. Windows' whole notches and a browser's line or page wheel (Chromium's pixel notch too, off
  macOS) are notches; a trackpad, touch, the scrollbar, keys and `set_offset` move at once as before, and reduced motion
  jumps. LAM ASM's pages, headed on a 182 Hz screen: the content moves on 94-96% of the frames while the wheel turns (9%
  before).
- `tools/browser-check.mjs --wheel-glide`: the wheel bench (per-frame steps of a person's wheel, from the accessibility
  mirror), with its numbers in `docs/perf/100x`.
- The web page starts the GPU adapter and device, and compiles the module, while it loads; the readback probe draws on a
  canvas made to be read back (fork patch R80): LAM ASM's app starts 70-180 ms sooner.

### Changed

- **`gpui::ScrollSource::Wheel`** (fork patch R79): a mouse wheel's notch is no longer `ScrollSource::Pointer`. Code that
  tests `source == ScrollSource::Pointer` to mean "not a finger" should test `!= ScrollSource::Touch` (the date input's
  month scroller and the lab's chat virtualizer do now). In a scroll-snap container a browser's wheel notch now goes to the
  next snap position, as it does natively.
- **`rustryx-components` is split into crates**, so that an edit rebuilds a fraction of it:
  `rustryx-components-core` (every component but four, about 162,000 lines), `rustryx-table` (the
  Table and Power Search, about 25,000) above it, and `rustryx-chat` (Chat and the Markdown component,
  about 16,000) above both. An edit's tests now rebuild in 16-37% of the time before in a leaf crate and
  in 75% in the core ([docs/perf/BUILD_TIMES.md](docs/perf/BUILD_TIMES.md)). `rustryx-components` stays, and puts them back together: every
  `rustryx_components::<module>` and `rustryx::components::<module>` path resolves as before, and it
  holds the registry of every component's doc (`doc::REGISTRY`; the doc types are the core's). An app
  changes nothing. What does change: a type's name as `std::any::type_name` gives it now names the
  crate that defines it (`rustryx_components_core::button::Button`, `rustryx_table::table::Table`), and
  a source location the crate's folder (`crates/rustryx-components-core/src/…`), so the element paths
  of a headless `--tree` name them so too; the gallery's 126 scenes draw the same trees otherwise.
- The crates above the core reach a few of its internals: those are public now and hidden from the
  docs (`#[doc(hidden)]`), not part of the API. Their tests use the core's test helpers (its test
  host, the accessibility tree, the focus rings' record) through its `test-support` feature, which
  only a dev-dependency turns on.

### Fixed

- CI's browser job: a WebGPU device the browser reports as destroyed is a lost device (the page reloads onto WebGL2), and a
  glyph copy into a lost device no longer panics (fork patch R78).

## [0.7.0] - 2026-12-17

Built on: the GPUI fork (`lukasgeciauskas/zed`) at `5429f71b1b5bd2639bb0b81ecb1829415f3fa913` on Zed `c486b4e`; Rust 1.100.0; upstream Astryx `5d3a652`. Apps take GPUI through `rustryx::gpui` (one that names it pins this revision), copy `rust-toolchain.toml` and repeat README's `[patch.crates-io]` block.

What an app must change for 0.7: nothing breaks; an app that names `gpui` itself moves its pin to this
revision of the fork (patches R75, R76 and R77 on top of 0.6.0's).

### Added

- **Fork patch R75, a prototype that is off** (`Window::set_moved_view_reuse(true)` turns it on): a kept
  view moved by a scroll replays its last frame moved instead of being drawn again (`docs/gpui-fork.md`).
  Nothing changes while it is off. Its second step (`6a3c8fa`, `c3e96a4`, `9ff11a2`): a moved replay draws paths
  (their tiles and curves moved), accessibility nodes (a browser's mirror is always on) and the scroll
  containers inside the view, and copies only the primitives that land in view (the rest are shared
  between frames); a sticky element sticks where the view shows, and a view with one is drawn again when
  moved; `Window::moved_view_counts` counts replays and says why a view could not be replayed, for an
  app's tests. In a browser, the accessibility mirror leaves a node that moved with its parent as it is
  (it rewrote every node of a moved view each frame: a third of a scroll frame on LAM ASM's Analytics).
  Its third step (`b197e19`): a kept view is drawn over more than shows only while it is scrolled (from the
  first frame a scroll moves it until 2 s after the last), so a page that stands still or only changes
  pays nothing for what is out of view (LAM ASM's phone-sized Home: a cold load's first data frame 700 →
  500 ms at 4× CPU, a warm one's 249 → 175, 1.6 MB less memory).
- **The scroll bench** (`app_shell::scroll_bench`, `docs/perf/100x`): an AppShell around a page as dense
  as LAM ASM's Historical, scrolled as LAM ASM's scroll suite scrolls.

### Changed

- **Fork patch R76**: a request from the page's main thread reaches `fetch()` before the next frame
  (`FetchHttpClient` no longer goes through the foreground executor's queue there).
- **Fork patch R77**: a scene's paint operations hold no primitive in place (24 bytes each), so a frame
  with thousands of them, a page drawn for moved replays above all, takes less of a browser's memory.

## [0.6.0] - 2026-12-12

Built on: the GPUI fork (`lukasgeciauskas/zed`) at `c9317676bc37ce620ad33d90202b9423ae4d8d53` on Zed `c486b4e`; Rust 1.100.0; upstream Astryx `5d3a652`. Apps take GPUI through `rustryx::gpui` (one that names it pins this revision), copy `rust-toolchain.toml` and repeat README's `[patch.crates-io]` block.

What an app must change for 0.6: a `TextStyleTokens` it builds itself needs `tracking` (0.0 keeps
today's text). Nothing else breaks. LAM ASM's redesign (its block 5.5) is the reason for this release.

### Added

- **A text style's tracking.** `TextStyleTokens` has a `tracking` (letter spacing in em; 0 is normal), and
  every text style a token `--text-<style>-tracking` an app sets with `Theme::with_token_values`
  (`--text-body-tracking` at `TokenValue::Number(-0.011)`, say). No theme sets one, so every text draws as
  before. `ThemeStyled::text_style`, and so `Text`, `Heading` and the 130 components that draw through it,
  draws it as letter spacing. Rustryx's own token, not upstream's: the codegen adds it to every text style.
- **`Theme::with_density(Density::Compact)`**: controls 4 px lower (`--size-element-*`) and the spacing steps
  4 and 6 one step smaller, in both modes; `Density::Comfortable` leaves the theme as it is. What LAM ASM's
  compact setting did by hand, for every app.
- **`tools/fetch-fonts.mjs --full`**: a family's files cut here from its full font in google/fonts (fontTools),
  where Google's subset service drops every stylistic set and character variant. `--weights` are static
  instances (any weight, so JetBrains Mono's 450), `--variable` a cut of the axis, `--opsz N` pins an optical
  size, and `--freeze cv11,ss01,ss03` makes those features' glyphs the defaults, so every text has them without
  asking. The subset keeps the numeric features (`tnum`, `zero`, fractions). A static weight names itself as
  Google's files do, with the typographic family beside, so Windows finds each weight of a family.

- **`Chart::on_point_click(|index, window, cx| ..)`**: a press on the plot calls back with the row nearest it by x, the
  row the tooltip shows (recharts' `onClick` on a bar or point). The plot shows a pointer cursor. An app marks the pick
  with a per-row colour (`ColorAccessor::per_datum`). The tooltip's swatches still show the series' colours, not a
  per-row one.
- **`AppShell::top_nav_beside_side_nav(true)`**: the top nav sits beside the side nav, which runs from the banner to the
  window's bottom, instead of across both; the banner still spans the window (Rustryx's own; upstream has none). In the
  fill height while the side nav is inline; the auto height and the phone's bar and drawer are upstream's.

### Changed

- The LAM ASM example's fonts are cut with `--full`: Inter with cv11, ss01 and ss03 frozen at the text optical
  size (14), and JetBrains Mono with a 450 weight natively and one variable file in the browser.

## [0.5.4] - 2026-12-11

Built on: the GPUI fork (`lukasgeciauskas/zed`) at `c9317676bc37ce620ad33d90202b9423ae4d8d53` on Zed `c486b4e`; Rust 1.100.0; upstream Astryx `5d3a652`. Apps take GPUI through `rustryx::gpui` (one that names it pins this revision), copy `rust-toolchain.toml` and repeat README's `[patch.crates-io]` block.

### Changed

- The lock moves rustls to 0.23.48 (from 0.23.46), the release an app's own rustls needs to offer the post-quantum
  X25519MLKEM768 first (LAM ASM's connector, which its Windows app will link). The `net` module builds and tests on it.
- `lock-check` lists an app's own crates.io version in another semver series than ours "beside ours" instead of failing on
  it (LAM ASM's connector needs tungstenite 0.29, GPUI's `net` path 0.28): Cargo keeps both, and our crates' and GPUI's
  requirements never resolve to the app's. A version in the same series, from another source, or of Rustryx's or the
  fork's own crates still fails.

### Documentation

- A split app's split points must be in a library crate, the app a library with a thin binary as `examples/lam-asm` is: in a
  binary crate the splitter moves nothing (the guide's `split` row, KNOWN_ISSUES). Found by LAM ASM's split build.

## [0.5.3] - 2026-12-11

Built on: the GPUI fork (`lukasgeciauskas/zed`) at `c9317676bc37ce620ad33d90202b9423ae4d8d53` on Zed `c486b4e`; Rust 1.100.0; upstream Astryx `5d3a652`. Apps take GPUI through `rustryx::gpui` (one that names it pins this revision), copy `rust-toolchain.toml` and repeat README's `[patch.crates-io]` block.

### Fixed

- A menu that closed no longer answers presses where its list was. DropdownMenu's press model (also MoreMenu's, a
  Breadcrumb's and every trigger that opens a menu) kept the closed menu's surfaces and rows, and its trigger listens to
  the window on every frame, so a press on a button under the closed list picked the row that had been there, and a
  click meant for that button could be lost. Closing the menu now forgets them. Found by LAM ASM's System Functions,
  where a PC picked by keyboard left Run diagnosis, under the closed list, answering wrongly.
- A headless script's keys (`"type": "key"`, `Headless::keys`) are now released as well as pressed. GPUI clicks a
  focused control on Enter's or Space's release, so a script's Enter picked no menu row and pressed no button: the menu
  stayed open, and the script's next click landed on its list. This, not the menu, is what LAM ASM's System Functions
  test met (its "keyboard pick" was the click that followed); a real keyboard was never affected.
- A padded LayoutContent or LayoutPanel whose content fits no longer scrolls by its padding. Their zero-size probes sat at
  the padding box's corner, and GPUI measures a scroller's content from its first child, so the top padding counted
  twice: the region scrolled by it, and the first wheel over it scrolled that and nothing else (GPUI keeps a wheel
  gesture with the scroller that took it), leaving the page around it where it was. The probes now sit where the
  content starts. Found by LAM ASM, whose account pages ate the first wheel notch; a headless test now checks that a
  script's wheel scrolls what is under it.
- An app's value for a colour token now reaches the theme's component rules generated from that token. Upstream writes
  them as `var(--token)` (a purple Badge's `var(--color-background-purple)`), which reaches Rustryx's themes as the
  token's colour, so `Theme::with_token_values` changed the token while the Badge kept the theme's own purple. It now
  also moves a rule's background, text or border colour that equals the token's old value in that appearance to the
  new one. A rule that wrote the same colour for another reason follows too (KNOWN_ISSUES, "Theme rules"). Found by
  LAM ASM's LIVE pill, which had been styled directly.
- The headless element tree (`--tree`, `Headless::elements`) now has the text of Markdown's headings and paragraphs, and
  of any Text with inline content (links, nested Texts, inline boxes). That text is shaped and painted by Text's inline
  flow, not GPUI's text element, so the tree had the boxes and none of the words. The flow now reports each run while a
  tool records (`primitives::painted_text`, new), and the tree adds it as a text element inside the box that painted it.
  The accessibility tree had the text already, so screen readers were not affected. Found by LAM ASM's AI Review, which
  stopped using Markdown partly for this.

### Added

- A tape replay can match request bodies (opt-in): `Replay::match_request_bodies(true)`, or `"match_request_bodies": true`
  at the top of a tape a headless run replays (`--net-replay`). An exchange that names a `request` body then answers only
  a request that sends an equal body (JSON compared as values, so key order does not matter; text exactly), one that
  names none answers any, and a request no exchange answers is a miss that says the body it sent. Without it a tape
  replays as before, by method and address. Two requests to one address with different payloads take their own
  answers, so a test can prove what a request carried.

## [0.5.2] - 2026-12-11

Built on: the GPUI fork (`lukasgeciauskas/zed`) at `c9317676bc37ce620ad33d90202b9423ae4d8d53` on Zed `c486b4e`; Rust 1.100.0; upstream Astryx `5d3a652`. Apps take GPUI through `rustryx::gpui` (one that names it pins this revision), copy `rust-toolchain.toml` and repeat README's `[patch.crates-io]` block.

### Fixed

- Global shortcuts ([`hotkeys`]) no longer fire while typing into a text field (TextInput, TextArea, NumberInput and the other
  fields on the editing engine). A field's key context was `AstryxTextInput` only, while the hotkeys (and
  `modality::is_typing_target_focused`) skip `AstryxTypingTarget`, so a "g" then "h" typed into a field fired those
  shortcuts (an app with "g h" for Home left the page). The field now carries both identifiers; the API is the same.
  Found by LAM ASM's Rustryx UI, which has guarded its own shortcuts since.

## [0.5.1] - 2026-12-10

Built on: the GPUI fork (`lukasgeciauskas/zed`) at `c9317676bc37ce620ad33d90202b9423ae4d8d53` on Zed `c486b4e`; Rust 1.100.0; upstream Astryx `5d3a652`. Apps take GPUI through `rustryx::gpui` (one that names it pins this revision), copy `rust-toolchain.toml` and repeat README's `[patch.crates-io]` block.

### Changed

- `Tokens::get` finds the name in the sorted `Tokens::NAMES` by a binary search and reads the field by its index, as `Tokens::set` has since 0.5.0, in
  place of one `match` on every name (5,258 instructions of string comparisons in a browser build). The API is the same.

## [0.5.0] - 2026-12-08

Built on: the GPUI fork (`lukasgeciauskas/zed`) at `c9317676bc37ce620ad33d90202b9423ae4d8d53` on Zed `c486b4e`; Rust 1.100.0; upstream Astryx `5d3a652`. Apps take GPUI through `rustryx::gpui` (one that names it pins this revision), copy `rust-toolchain.toml` and repeat README's `[patch.crates-io]` block.

### Migrating from 0.4

- Take `tag = "v0.5.0"` and seed `Cargo.lock` again from Rustryx's (a new GPUI revision; nothing
  else to change: the same toolchain, `[patch.crates-io]` block and API).
- A browser build made with `rustryx web build` gets the new page, which reloads onto WebGL2
  after a lost WebGPU device. An app with a page of its own listens for `gpui:graphics-lost`
  (cancel it, remember the failure, reload) and sets `window.gpuiBackend = 'webgl'` before its
  module starts on the next load (`tools/web-template/index.html` shows how).
- Optional: one variable font file in the browser in place of a file a weight
  (`tools/fetch-fonts.mjs --variable`); natively keep the static files.

### Fixed

- **A browser that loses its WebGPU device after the app has drawn recovers** (fork patch R72).
  Before, GPUI logged the loss and drew nothing more (headless Chrome on SwiftShader's Vulkan
  loses it after the first frame). Now GPUI dispatches a cancelable `gpui:graphics-lost` event,
  its `detail` the lost backend, and the web template remembers the failure for the version and
  reloads onto WebGL2: onto the module with the fallback where an app has two, and in a
  single-module app (the starter) by telling it to start on WebGL2 (`window.gpuiBackend =
  'webgl'`, which GPUI reads when an app leaves the backend to it). A page that handles nothing
  gets a line saying drawing stopped. Apps on the web template need nothing more. Shown on CI's
  Linux runners with a real loss: the starter loses WebGPU after its first frame, reloads once
  and draws again on WebGL2 (`cargo xtask outside-app --graphics-lost`), so the known issue is
  gone.

### Changed (browser builds)

- **Smaller first download: 1267 → 1198 KB** for the LAM ASM example (the main module 1121 →
  1109 KB of wasm), from three of the four planned cuts:
  - **A variable font draws its weight range** in the browser's text (fork patch R73): the
    example ships Inter as one file for 400 to 700, 58 KB with brotli, where the first screen's
    three static weights were 116 KB (and Inter 700's 39 KB later is gone too). An app can do
    the same with `node tools/fetch-fonts.mjs --variable 400..700`; natively keep static files.
  - **Unicode properties from the page's `RegExp`** (fork patch R74): gpui_web's emoji and
    script classification no longer links unicode-properties' and unicode-script's tables in a
    browser build: 74 KB raw, 10 KB with brotli.
  - **`Tokens::set` by a binary search** of the sorted names instead of one `match` on every
    name (the generator, `xtask/src/codegen/tokens.rs`): 28 KB raw, 1.3 KB with brotli.
  - Measured and not kept: the account menu and the mobile navigation sheet as a lazy part,
    which could save 5.4 KB at most (selectable text's context menu and popovers reach the menu
    list and the bottom sheet from the home screen anyway).

### Added

- **The LAM ASM example reads LAM ASM's live frames:** one `/ws/view/<account>` socket an account
  `/api/data` lists (LAM ASM's `AccountActor`), whose `live` frames move each row's balance,
  equity, open trades and Algo Trading button about once a second between polls; polling stays
  for the status and the day's figures, and as the fallback. Its tape
  (`tests/tapes/live.json`, 58 KB) is LAM ASM's Worker recorded, replayed in a new test.
- `net::Socket::connect_with(url, headers)` and `net::listen_with(url, headers, cx, on_event)`:
  headers on a WebSocket's handshake natively (a session's `Cookie`, the `Origin` a server
  checks); a browser sends the page's own. A tape keeps no header.
- `tools/fetch-fonts.mjs --variable MIN..MAX`: one variable font cut to those weights,
  `<Family>-<MIN>-<MAX>.ttf`, from Google Fonts' WOFF2 (`tools/woff2.mjs`, a WOFF2 decoder with
  Node's built-ins), its axis cut with fontTools' instancer when Google sends a wider one.
- `tools/browser-check.mjs`'s `{"painted": N}` step: fails unless a screenshot holds at least N
  colours (a canvas that draws nothing leaves one or two). `tools/checks/first-frame.json` uses
  it, and waits 3 s past the first frame, so a page that reloads after a lost device is waited
  for. `tools/checks/graphics-lost.json` checks the reload, and
  `tools/checks/webgpu-lost-init.js` makes a browser with WebGPU lose the device a second after
  the first frame, for checking the recovery on a machine that keeps it.
- `cargo xtask outside-app --web --webgl` checks the page twice, as the browser is (WebGPU where it
  has it) and without WebGPU (before, `--webgl` replaced the first); `--graphics-lost` expects the
  loss and the reload. CI's web job runs WebGPU again, with both.

### Changed

- **serde 1.0.229 → 1.0.230:** 1.0.229 was yanked on 2026-12-08, which the weekly workflow's
  advisories job caught (cargo-deny fails a yanked crate). An app with a lock of its own runs
  `cargo update -p serde -p serde_core -p serde_derive`.
- **GPUI fork at `c931767`** (from `6d43bf6`, still on Zed `c486b4e`): fork patches R72, R73 and R74 (above),
  and the fork's browser crates (gpui, gpui_wgpu, gpui_web, gpui_platform) pass clippy `-D
  warnings` for wasm32, with and without the WebGL2 fallback and the browser's text (`5089d2c`),
  which the weekly workflow lints.
  Three redundant clones in our browser patches (R8's file dialog, R16's pickers) are gone; two
  in Zed's own code are allowed with a comment. No API change: apps pin the new revision through
  `rustryx::gpui` as before.

## [0.4.1] - 2026-12-08

Built on: the GPUI fork (`lukasgeciauskas/zed`) at `6d43bf68fa96fd1e071fd68f89f41141301e32e0` on Zed `c486b4e`; Rust 1.100.0; upstream Astryx `5d3a652`. Apps take GPUI through `rustryx::gpui` (one that names it pins this revision), copy `rust-toolchain.toml` and repeat README's `[patch.crates-io]` block.

### Security

- **serde_json 1.0.154 → 1.0.157** (RUSTSEC-2026-0649, "Deserializing RawValue from Map skips
  JSON validation"). An app that copies Rustryx's `Cargo.lock` takes the fix with this release;
  one that keeps its own runs `cargo update -p serde_json`.

### Fixed

- **A split web build is reproducible.** Two release builds of the same source wrote their lazy
  parts with the same code in a different order, so the service worker's version changed on
  every build and a returning visitor downloaded everything again. The splitter (wasm-split-cli
  0.7.10) is vendored (`crates/rustryx-web/vendor/wasm-split-cli`) with its maps and sets on a
  fixed-seed hasher and a part's data written in its symbols' order: three builds of the LAM
  ASM example, 21 files each, byte for byte the same.

## [0.4.0] - 2026-12-05

Built on: the GPUI fork (`lukasgeciauskas/zed`) at `6d43bf68fa96fd1e071fd68f89f41141301e32e0` on Zed `c486b4e`; Rust 1.100.0; upstream Astryx `5d3a652`. Apps take GPUI through `rustryx::gpui` (one that names it pins this revision), copy `rust-toolchain.toml` and repeat README's `[patch.crates-io]` block.

### Changed

- **GPUI is rebased onto Zed `c486b4e` (2026-12-05), 137 commits newer.** The fork is at
  `6d43bf6` (the rebase is `7efa6b7`; R70 and two browser-build cuts follow); apps pin it through `rustryx::gpui` (nothing to change if they do), copy the same
  `rust-toolchain.toml` (still Rust 1.100.0) and repeat README's `[patch.crates-io]` block
  (unchanged).
- **Breaking: windows open asynchronously** (Zed #66285). `cx.open_window(options, build)`
  returns a `Task<Result<WindowHandle<V>>>` instead of the handle. Detach it,
  `cx.open_window(..).detach_and_log_err(cx)`, or await it inside `cx.spawn` to use the handle;
  dropping the task before it has run cancels the window, and the build closure is `'static`
  (it moves what it captures). Code that did something right after opening (activate the app,
  mark the start) does it when the task finishes.
- From Zed: right-to-left text in DirectWrite glyph runs in the right order (#67281), toasts
  posted outside the caller's app update (#67738), the sprite atlas's memory leaks fixed
  (#67659), wgpu at `40f4aac`, and `chrono` no longer in GPUI's graph.

### Fixed

- **A screen reader's press reaches a control scrolled out of sight** (fork patch R70, web and
  native). It scrolls the control into view first, then presses it; accesskit's
  ScrollIntoView scrolls alone. Before, a control below the fold, even by 2 px, got nothing.

### Changed (browser builds)

- **Smaller first download:** a browser build links no Unicode normalization tables
  (`rustryx_intl::normalize`: ICU4X natively, the page's `String.prototype.normalize` in a
  browser; used by sorting, typed numbers and dates, typeahead and Markdown's heading slugs),
  and GPUI's no date library or URL parser of its own (fork `6d43bf6`). The LAM ASM example's
  first download is 1265 KB (1281 KB before these, 1268 KB at v0.3.0), interactive in 2.50 s
  on "Fast 4G" with a 4x slower CPU; its Review, Settings and Scheduler parts are 57 to 181 KB
  smaller raw.

### Changed (dev server)

- **`rustryx web serve`'s proxy keeps the page's `Host`** (a change of behaviour), as Vite's and
  webpack's do: LAM ASM's
  Worker refused every sign-in through it (403, "Bad origin."), since it checks `Origin` against
  `Host`. `"change_host": true` in `dev_proxy` (or `--proxy-change-host`) sends the target's
  `Host` as before. Checked against LAM ASM's real Worker run locally: sign-in, `/api/data` and
  `/ws/browser` through the proxy.

### Added

- `net::get_json_with(client, url, headers)`: a GET with headers of the app's own (a native
  session cookie, a signed request's signature).
- The LAM ASM example reads LAM ASM's real fleet API, `GET /api/data` (rows of strings, as the
  connector reports them), and its tape is that Worker's answer, recorded.
- `rustryx new --split`: the starter app with a second page in a lazy browser part
  (`src/details.rs`, `wasm_split::lazy_loader!`, wasm-splitter 0.7.10, `"split": true`).
  `cargo xtask outside-app --web --split` builds it from outside the repository with `rustryx
  web build --release` and checks in headless Chrome that the part is fetched only when the page
  opens and that the page draws from it; CI's web job runs it. A part holds what only its page
  reaches (the starter's page draws components the home screen reaches too, so its part is a
  few hundred bytes).
- Headless scripts and tests press like a screen reader: `{"type": "press", "target": NAME}`
  and `reveal` (scroll into view), `Headless::press` and `Headless::reveal`.

## [0.3.0] - 2026-12-05

Built on: the GPUI fork (`lukasgeciauskas/zed`) at `ceb7972ffba77eb0638f5834c0add0a718eb58b7` on Zed `06e8349`; Rust 1.100.0; upstream Astryx `5d3a652`. Apps take GPUI through `rustryx::gpui` (one that names it pins this revision), copy `rust-toolchain.toml` and repeat README's `[patch.crates-io]` block.

### Added

- `deny.toml`, cargo-deny's policy: vulnerable and yanked versions fail, and so do unmaintained
  or unsound crates anywhere in the graph (the six of GPUI's that are today are listed in
  `ignore`, each with where it comes from and what would let it go); a `*` requirement
  fails; licenses outside an allowed list fail (the policy `cargo xtask licenses` lacks); only
  crates.io and the twelve git repositories of our lock, each named, are allowed, at a commit.
  CI's Linux job runs `cargo deny --locked check`.
- `cargo xtask lock-check [<app's Cargo.lock>] [--warn]`. Without a path it checks our lock:
  accesskit, image, the objc2 and windows crates and wasm-bindgen each at one version for our
  crates and GPUI's, ICU's crates at one version, wasm-bindgen the version CI installs
  wasm-bindgen-cli at, nothing from a local path but our crates (CI runs it). With an app's lock
  it fails on any package at a version or source ours lacks, GPUI's graph first, with the
  `cargo update --precise` that moves each crates.io one back; `outside-app` prints the same
  comparison.
- A weekly workflow (Mondays, 03:17 UTC): the workspace and the starter app built and tested on
  the newest compatible versions of every dependency (what moved is in the summary), cargo-deny's
  advisories on our lock, and the GPUI fork's own tests at the pinned revision on Linux and
  Windows.
- README, "Your lockfile": seeding an app's lock from Rustryx's at its tag, and checking it with
  `lock-check`, from a checkout or in the app's CI.
- `rustryx web build|serve|deploy`: an app's browser build in its own repository, as `cargo xtask
  web --app` builds the examples here. Cargo for wasm32 (the `wasm-release` profile with
  `--release`; Rustryx's settings through `--config` for a workspace without one), wasm-bindgen
  (checked before the build against the version the app's `Cargo.lock` has), the splitter
  (`"split"`), `wasm-opt` when installed, then the web template's page: `index.html`, `sw.js`,
  `diag.js`, the manifest and icons, GPUI's WebGL prewarm (from the app's own `cargo
  metadata`) and fonts, in `<target>/web/<package>`. `serve` adds the dev server with
  `dev_proxy`; `deploy` the Vercel site (`--no-deploy` only assembles it). The template is
  compiled into the CLI, which needs no checkout. The code is a new crate, `rustryx-web`, which
  xtask's `web --app` and `deploy --app` run too.
- `rustryx new` writes `web/app.json`, and the starter's window tells the page when its first
  frame is drawn (`web_start::announce_first_frame`).
- `cargo xtask outside-app --web`: the starter's release web build through the CLI's code, opened
  in headless Chrome (`tools/browser-check.mjs --host`); it fails on a panic, an exception, a
  console error or no first frame, and leaves `target/headless/outside-app-web.png`. CI's web job
  runs it.
- `tools/browser-check.mjs --no-console-errors`, and the kept check `tools/checks/first-frame.json`
  (with `first-frame-init.js`): the app drew its first frame and the page took its shell away.
- docs/guide/desktop.md: `rustryx web`, the fields of `web/app.json`, and the Node tools from an
  app's own repository.

### Changed

- xtask's web template and splitter moved to `rustryx-web`. The LAM ASM example's release web
  build is byte for byte what it was, but for its lazy parts, which wasm-split-cli 0.7.10 writes
  in another order on every run (its hash sets), and so the version the page and the service
  worker carry.
- `tools/push-check.mjs` runs the `push-test.mjs` beside it (it took `tools/push-test.mjs` from
  the directory it ran in), and takes `--path`, the page that has the push test.
- wasm-bindgen is pinned exactly, `=0.2.130`, the version of the wasm-bindgen CLI and test
  runner. An app resolves that version (a lock seeded from ours already has it) and installs
  `wasm-bindgen-cli` 0.2.130.

### Fixed

- pin-project-lite 0.2.18, yanked, is 0.2.19 in our lock (an app seeded from v0.2.0's lock:
  `cargo update -p pin-project-lite`).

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

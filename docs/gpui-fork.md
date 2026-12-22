# Our GPUI fork

Astryx needs a few CSS effects that GPUI's renderer cannot draw, so it uses
a fork of Zed with renderer patches:

- Repository: https://github.com/lukasgeciauskas/zed (public, so the patches
  can also go upstream as pull requests).
- Branch: `astryx`. It is Zed main plus our patches. Most patches are one commit; some span
  several commits and some commits hold several patches (a map of the two is stage 6 of the
  stability plan, PLAN M24).
- Base: Zed `c486b4e`, 2026-12-05 (rebased from `06e8349` on 2026-12-05, from `2b248e6` in M18). Each rebase first tags the
  old tip (`astryx-<date>`), so revisions apps pinned stay fetchable.

Every app that uses Astryx pins the same fork revision as this workspace
(see the README). Effects that need no renderer change (multi-stop and
radial gradients, fades, slides, icon rotation, shapes, image blur) live in
Astryx itself; see `docs/guide/effects.md`.

## Working on a patch

1. **Edit and build locally.** Edit `../zed-astryx`, a clone of the `astryx` branch.
   `cargo xtask gpui-local on` builds this workspace against the clone (`gpui`,
   `gpui_platform` and `gpui_web`).
2. **Prove it:**
   - add an example to the fork (`crates/gpui/examples/astryx_<feature>.rs`);
   - add a gallery page here;
   - capture it natively on Windows (`tools/capture-window.ps1`) and in the browser
     (`cargo xtask web`);
   - lint the browser crates in the fork, on its stable toolchain (without gpui_web's
     `multithreaded` default, whose `wasm_thread` asks for a nightly feature):
     `cargo clippy -p gpui -p gpui_wgpu -p gpui_web -p gpui_platform --target
     wasm32-unknown-unknown --no-default-features --features
     gpui_platform/webgl,gpui_platform/browser-text -- -D warnings`, and once more with no
     `--features` (the WebGPU-only build with canvas text). Zed's own code is never linted
     for wasm: where it trips a lint, allow it with a comment rather than change Zed's code
     (two `redundant_clone`s in `gpui_web`, 2026-12-08). The weekly workflow runs both;
   - check the browser build through this workspace (`cargo xtask gpui-local on`, then
     `cargo build -p rustryx-gallery --target wasm32-unknown-unknown` and
     `node tools/wasm-guard.mjs --package rustryx-lam-asm-example`);
   - Linux CI builds it.
3. **Pin it:**
   - commit and push the fork branch;
   - run `cargo xtask bump-gpui <new rev>` and `cargo xtask gpui-local off`;
   - run the full suite;
   - commit here.

To follow Zed: rebase the `astryx` branch onto a newer Zed main, re-run the
examples, push, then `bump-gpui`.

## Patches and their commits

Generated from the fork's history on 2026-12-05, after the rebase onto Zed `c486b4e` (75 commits).
Most patches are one commit, but some span several and some commits hold several patches; a
conflict in a rebase is traced through this table and `git range-diff`. "Lines" counts each
commit in full, so patches that share a commit share its lines. Commits that are no patch:
`109e06b` (a benchmark of what shaping a short line costs); `7efa6b7` (fixes after rebasing onto Zed c486b4e); `993b5bd` (the browser build bundles no time zone database, after Zed #67089); `af4f741` (the fork's Cargo.lock follows `6d43bf6`); `5089d2c` (the browser crates pass clippy for wasm: three redundant clones in R8 and R16 removed, Zed's two allowed). Regenerate the table after each rebase (stability plan, step 6).

| Patch | Commits | Shares a commit with | Lines |
|---|---|---|---|
| R1 | `4d71b5a` |  | 1192 |
| R2 | `99125d3`, `1487161`, `53f36c0` | R26 | 2608 |
| R3 | `195cee5`, `1725235` |  | 6012 |
| R5 | `b7c5739` |  | 627 |
| R6 | `290f3e2` |  | 107 |
| R7 | `2296dcb` |  | 338 |
| R8 | `5a97796` |  | 237 |
| R9 | `3b222e2` |  | 20 |
| R10 | `9d8fc09` |  | 36 |
| R11 | `3bbf18d` |  | 77 |
| R12 | `67ef4f7` |  | 148 |
| R13 | `45d11da` |  | 60 |
| R14 | `561e5a8` |  | 16 |
| R15 | `3a788ca`, `52667d6` |  | 785 |
| R16 | `aafdc7c`, `d31c15f`, `1b08346` |  | 4329 |
| R17 | `db17d0e` |  | 878 |
| R18 | `3f78ae4`, `3cecd2b`, `1d77c6e`, `c62b855` |  | 784 |
| R19 | `a40efb2` |  | 649 |
| R20 | `c026dcd` |  | 130 |
| R21 | `923df73` |  | 107 |
| R22 | `13228d1` |  | 51 |
| R23 | `f1d9333` |  | 125 |
| R24 | `1da47dd` |  | 11 |
| R25 | `654c6d8`, `602a946`, `a447799` |  | 1966 |
| R26 | `b4748fa`, `0690a5d`, `53f36c0` | R2 | 2585 |
| R27 | `d47df2c`, `83f3cd1` |  | 386 |
| R28 | `c91a37e` |  | 82 |
| R29 | `0fb410e` |  | 87 |
| R30 | `202eb48`, `b3b04dd` |  | 189 |
| R31 | `cde3e1a` |  | 183 |
| R32 | `1fe21d6` |  | 109 |
| R33 | `c7dd4b6` |  | 95 |
| R34 | `0f95c7f` |  | 108 |
| R35 | `d19651c` |  | 1807 |
| R36 | `9dc7f20` |  | 70 |
| R37 | `e7f4fdb` |  | 167 |
| R38 | `a4ff14e` |  | 646 |
| R39 | `60d603c`, `bf4464a` | R40 | 785 |
| R40 | `60d603c` | R39 | 756 |
| R41 | `f827648` |  | 1445 |
| R42 | `f3cca74` | R43 | 4789 |
| R43 | `f3cca74` | R42 | 4789 |
| R44 | `5013db5` | R45, R46 | 11644 |
| R45 | `5013db5` | R44, R46 | 11644 |
| R46 | `5013db5` | R44, R45 | 11644 |
| R47 | `cfe66b4` | R48 | 4358 |
| R48 | `cfe66b4` | R47 | 4358 |
| R49 | `7d3cff5` |  | 90 |
| R50 | `4a968e1` |  | 84 |
| R51 | `f742270` |  | 690 |
| R52 | `208ec98` |  | 85 |
| R53 | `063bbea` |  | 180 |
| R54 | `4c5ad69` |  | 1288 |
| R55 | `099cebc` |  | 124 |
| R56 | `d30cd1d` |  | 103 |
| R57 | `88e4193` |  | 59 |
| R58 | `a6d3461` |  | 3160 |
| R59 | `3acec9f` |  | 2232 |
| R60 | `ef0aa00` |  | 213 |
| R61 | `80baddc` | R62, R63, R64, R65 | 1989 |
| R62 | `80baddc` | R61, R63, R64, R65 | 1989 |
| R63 | `80baddc` | R61, R62, R64, R65 | 1989 |
| R64 | `80baddc` | R61, R62, R63, R65 | 1989 |
| R65 | `80baddc` | R61, R62, R63, R64 | 1989 |
| R66 | `f2d45a8` |  | 104 |
| R67 | `96561c7` |  | 342 |
| R68 | `a89a922` | R69 | 1441 |
| R69 | `a89a922` | R68 | 1441 |
| R70 | `4b47947` |  | 361 |
| R72 | `a7d9e20` |  | 252 |
| R73 | `5244988` |  | 199 |
| R74 | `c931767` |  | 284 |
| R75 | `36a8112`, `6a3c8fa`, `c3e96a4`, `9ff11a2`, `b197e19` |  | 837, 655+ |
| R76 | `60c82c3` |  | 76 |
| R77 | `5429f71` |  | 75 |
| R78 | `991460f` |  | 223 |
| R79 | `aa6b3ac`, `b357b0d`, `08a8345`, `1208986`, `f4a7679`, `cc60303` |  | 603, 28, 84, 67, 75, 146 |
| R80 | `5a765b4` |  | 30 |
| R81 | `d4d4b14`, `cfd08ff` |  | 83, 6 |
| R82 | `8ed7e1e`, `8447479` |  | 365, 14 |
| R83 | `edbfc77`, `9f0ddb9` |  | 92, 158 |
| R84 | `0f17298`, `162e930` |  | 386, 138 |
| R85 | `1117a6a`, `74afd0a` |  | 563, 42 |
| R86 | `6f05274` |  | 126 |
| R88 | `a5a8288` |  | 1213 |

**Candidates to offer Zed** (the owner approves each pull request): the smallest patches that
are one commit of their own, so each could go upstream as it is, if Zed wants it. Their size is
no promise that Zed takes them, and some build on earlier patches:

- R24 (`1da47dd`, 11 lines): gpui: simulate window insets in tests.
- R14 (`561e5a8`, 16 lines): gpui: aria-sort.
- R9 (`3b222e2`, 20 lines): gpui: aria-current.
- R10 (`9d8fc09`, 36 lines): gpui: reach the view inside a ViewElement.
- R22 (`13228d1`, 51 lines): gpui_web: the browser's context menu when the app takes no right press.
- R57 (`88e4193`, 59 lines): gpui: emoji presentation from a range table, not a regex.
- R13 (`45d11da`, 60 lines): gpui: active descendants across layers.
- R36 (`9dc7f20`, 70 lines): gpui: hover that a key press need not hide, as in browsers.
- R11 (`3bbf18d`, 77 lines): gpui: input modes and spellcheck for text input.
- R28 (`c91a37e`, 82 lines): gpui: a font stack with no available family resolves to a family there is.
- R50 (`4a968e1`, 84 lines): gpui_wgpu, gpui_web: the browser's WebGL2 fallback is a feature, webgl.
- R52 (`208ec98`, 85 lines): gpui: a parent can call a cached view stale.

## Patch roadmap

Each patch lands before the components that need it.

| # | Patch | What it adds | Needed by |
|---|---|---|---|
| R1 | Element transforms (**landed**, `4d4a306`) | Translate, scale and mirror any subtree around an origin, including text. Mouse hit testing follows the transform. | Button press scale (M3); dialog and popover entrances (M5); Carousel, Swipe (M9, M11) |
| R2 | Backdrop blur (**landed**, `e47f953`, `5b9d8ad`, `554f9bd`) | `backdrop_blur(radius)` on any element, CSS `backdrop-filter: blur()`: a blurred copy of what is already drawn behind it, clipped to its rounded rectangle and faded by its own mask and opacity; DirectX, Metal and wgpu | Lightbox's backdrop, ChatLayout's frosted dock, the lab TabBar's capsule, VideoPlayer's frosted controls (M16) |
| R3 | Offscreen layers (**landed**, `598e0ca`; Metal `ee135b6`) | A subtree drawn to a texture, then composited with group opacity, rotation, filters (blur, brightness, grayscale) or an alpha mask, and kept as a snapshot; DirectX, wgpu (Linux, the web) and Metal | Dialog, Drawer and MobileNav backdrops; PowerSearch, Swipe, Table (M5+) |
| R4 | Blend modes | Multiply and screen in fixed-function blending; the rest through R3 layers | Not used by upstream today; lowest priority |
| R5 | Inline layout (**landed**, `7ce1c61`) | Inline-level boxes (`inline-flex`, `inline-block`, `inline-grid`) that flow in line boxes inside block containers; `min-content`, `max-content` and `fit-content` sizes; text baselines | Every `inline-flex` component (M2, M3); inline text flow (Link in Text, Markdown, Chat) |
| R6 | ARIA states (**landed**, `de7e405`) | `aria_disabled`, `aria_read_only`, `aria_required`, `aria_invalid`, `aria_busy`, `aria_modal` and `aria_multiselectable` on any stateful element, setting the matching AccessKit flags | Every form control (M4 onward): disabled, read-only, required and invalid fields; busy controls; modal dialogs and multi-select lists (M5) |
| R7 | Display contents and grid tracks (**landed**, `7633ed6`) | `display: contents` (an element whose children lay out as its parent's), explicit grid track lists (`auto`, `min-content`, `max-content`, lengths, `fr`, `minmax`, `fit-content`), `grid-auto-flow`, `grid-auto-columns` and `grid-auto-rows` | FormLayout's `horizontal-labels` grid (M4); any upstream layout built on `display: contents` or track lists |
| R8 | Browser files (**landed**, `cc84f94`) | On the web: `prompt_for_paths` opens the browser's file dialog, files dragged from the system drop as `ExternalPaths`, and `gpui_web::web_files` gives each browser file a virtual path with its name, size, type and bytes | FileInput on the web (M4); any app that opens or receives files in the browser |
| R9 | `aria-current` (**landed**, `69dc0ba`) | `aria_current(AriaCurrent)` on any stateful element, setting AccessKit's aria-current; `AriaCurrent` is re-exported next to `Role` | The current page of Breadcrumbs and Pagination and the current step of a Stepper (M4); nav items (M9) |
| R10 | The view inside a `ViewElement` (**landed**, `2e391af`) | `ViewElement::view_mut` and `take_view`: a parent reaches the component inside an `AnyElement` | The inline text flow (M4): a Text or Link inside a paragraph joins its lines |
| R11 | Input modes and spellcheck (**landed**, `d8be0c9`) | `TextInputConfiguration::input_mode` (the HTML `inputmode` set) and `spellcheck`; the web's IME mirror applies both | `inputMode`, `enterKeyHint`, `autoCapitalize`, `hasAutoCorrect` and `hasSpellCheck` on text fields (M4) |
| R12 | Focus traps and `aria-haspopup` (**landed**, `93e506e`) | `tab_trap()`: Tab and Shift-Tab from inside an element cycle among its tab stops; `Window::with_tab_scope`; `aria_has_popup(HasPopup)` | Every M5 layer: Popover's focus region, dialogs, drawers and menus; popup triggers |
| R13 | Active descendants across layers (**landed**, `01da1ad`) | `aria_active_descendant_of(&FocusHandle)`: an element is the active descendant of the element tracking that handle while it is focused, wherever it sits in the tree | Selector's listbox options (M6), and every combobox popup after it |
| R14 | `aria-sort` (**landed**, `d436e06`) | `aria_sort(SortDirection)` on any stateful element, setting AccessKit's sort direction; `SortDirection` is re-exported | A sortable Table column's header (M7) |
| R15 | Named nodes and `aria-controls` (**landed**, `52f7859`; cached views keep their nodes: `ee002bc`, pinned after `2d9e49c`) | `aria_id(name)` names an element's node as an HTML `id` does; `aria_controls(names)` points at named nodes. Both are collected per frame and resolved when the tree is finished, so a relation may name a node that comes later; unknown names are skipped. A cached view whose prepaint and paint a frame reuses keeps its part of the tree as if it had drawn again: its nodes, their names and relations (R31), names from contents and text nodes (R41), focus, active descendants and action listeners | A tree table's expanders and row expansion's toggles (M7); any cached view while a screen reader is attached |
| R16 | Native pickers (**landed**, `b39b0e1`; macOS `769561f`; Linux `a6792c9`) | `Window::show_native_picker(NativePickerRequest)` opens the platform's date, time or date-and-time picker below an anchor (Windows, macOS, the web; Linux with GTK 4 behind the `gtk-pickers` feature, below the anchor on X11 and a dialog the compositor places on Wayland) and answers `Picked` (an ISO value), `Cleared` or `Dismissed` through a channel; `native_picker_supported(kind)` says whether one exists | The native surfaces of DateInput, TimeInput and DateTimeInput (M8) |
| R17 | Scroll chaining, overscroll containment and scrollbars (**landed**, `1aea36f`) | A scroll moves the innermost element that can take it and chains to its ancestor at an edge; `overscroll_contain` keeps it there; every scrolling `div` draws scrollbars (drag the thumb, press the track to page), auto-hiding where the platform does; `scrollbar_thin`, `scrollbar_none` and `scrollbar_color` follow CSS | ScrollableArea and the scrolling parts of Layout, the navs and AppShell (M9, AST-025 FR14 and FR15); every scroll region already ported |
| R18 | Sticky positioning (**landed**, `5bf80b6`; containment `769fb8b`; a scroller's own box as the scrollport `06fdada`, `1e46b5a`) | `sticky_top`, `sticky_bottom`, `sticky_left` and `sticky_right` follow CSS `position: sticky`: an element stays at its offset from its scrollport's edge while scrolling would carry it past, never leaving its parent; a sticky element draws and takes the pointer above its siblings. `sticky_containment(StickyContainment::WhenScrollable)` makes a clip its sticky descendants' scrollport only while its content overflows: while it fits it still clips, as `overflow: clip`, and they stick to the scroller outside it | AppShell's `auto` header and side region (M9, AppShell FR6); later sticky table headers and columns; ScrollableArea's `stickyContainment` (`whenScrollable` by default, FR6) |
| R19 | Layout glides (**landed**, `3112acc`) | `layout_glide(LayoutGlide)` makes a `div` an area: when a change is reported through its `armed` flag, every `div` inside it whose place relative to its parent changed (and that is visible before or after) glides from where it was drawn to its new place on the area's duration and curve; a child that keeps its place rides its parent, a change mid-glide adds to the glide, absolute and stuck sticky elements jump, hit testing follows; an optional cross-fade replaces the travel | `useAnimatedLayout` and every adopter (M11, AST-105 FR3) |
| R20 | Inert subtrees (**landed**, `c82ed93`) | `inert(bool)` on any interactive element, as HTML's `inert`: the subtree leaves the tab order, is never the pointer's target (the pointer reaches what is beneath) and leaves the accessibility tree | Content an animated layout holds while it conceals; a collapsing or collapsed LayoutPanel (AR2); MobileNav's slide-out (M11) |
| R21 | Touchscreens on Windows (**landed**, `8239090`) | A finger on a Windows touchscreen arrives as a `TouchEvent` (as on the web) instead of made-up mouse messages, so GPUI's touch recognizer makes taps clicks and pans scrolls, and touch drags and long presses can be claimed; pens, touchpads and mice keep the default handling | The gesture layer (M11 stage 3) on native Windows |
| R22 | The browser's context menu (**landed**, `05754b3`) | On the web, a right click, the context menu key or Shift-F10 opens the browser's own menu (with Inspect) unless the app took the press or key; a touchscreen long press never opens it | The web gallery; every app whose right clicks are not its own |
| R23 | Raw touch listeners (**landed**, `5115fb5`) | `Window::on_touch_event` sees every `TouchEvent` of every finger, topmost listener first, before GPUI's touch recognizer; returning `true` claims the touch, which the recognizer then no longer sees (it is told the touch was cancelled if it had seen it start) | The gesture host's multi-touch: two-finger pan, pinch and tap (M11 stage 3) |
| R24 | Window insets in tests (**landed**, `d1d2962`) | `TestAppContext::simulate_window_insets_change` and `VisualTestContext::simulate_insets_change` report new insets (system UI and the keyboard) through the test window | Tests of the keyboard module's native path (M11 stage 6) |
| R25 | Forced colors (**landed**, `3bb8192`; canvas fix `f4ff59c`; offscreen windows `50dc966`) | A window-level forced palette (`App::set_forced_colors`, `Window::set_forced_colors`) and paint-time recoloring as Chromium's forced colors mode does it: text, backgrounds (keeping their alpha), borders, SVG fills, paths and text decorations take the system colors of the element's `forced_color_role` (Chromium's `forced_colors.css`); shadows and gradients drop; `forced_color_adjust`, and an element's own forced-colors rule colors (`forced_bg`, `forced_border_color`, `forced_text_color`). With it, the inherited `text_direction` puts a scroller's vertical bar on the left right to left (R17) | Windows high contrast and the browser's forced colors in every component (M15) |
| R26 | Headless rendering on Windows, headless input and the painted element tree (**landed**, `75b85c6`, `4ffae0f`, `554f9bd`) | `DirectXHeadlessRenderer` draws scenes into an offscreen texture with no window (the Windows counterpart of Metal's and wgpu's headless renderers), and `HeadlessAppContext` takes input as the platform delivers it (`simulate_event`, `simulate_keystrokes`, `simulate_input`), delivers scheduled frames, resizes, connects a screen reader (`activate_accessibility`, `accessibility_tree`, `simulate_accessibility_action`) and reads debug selectors' bounds; `Window::painted_elements` lists what each element of a frame painted | `rustryx-headless`: agent tooling, headless pictures and scripted runs (M17) |
| R27 | Layout direction (**landed**, `8ee9a29`, `6dae1af`) | Right to left, a flex column or a block lays out with taffy's `direction: rtl`: its inline axis starts on the right, so a child narrower than the box, `items_start` and `self_start` sit at the right edge as in a browser; rows, grids and boxes that scroll sideways stay left to right. `TextOverflow::Truncate` cuts a right-to-left single line's start, so the ellipsis takes the left edge as Chrome's does | Right to left in every column of every component without hand flips (M16) |
| R28 | A font family that is never missing (**landed**, `3104b91`) | A font stack with no family the text system has, its fallback stack included, resolves to a family it does have (in name order) instead of panicking | Every app in a browser or on a system without the usual faces |
| R29 | The accessibility tree in tests (**landed**, `9dbcfbe`) | `TestAppContext`/`VisualTestContext`: `activate_accessibility`, `accessibility_tree`, `simulate_accessibility_action` | Component tests that assert roles, names, descriptions and relations (M21) |
| R30 | Bounds by focus handle (**landed**, `c84aa59`) | `FocusHandle::bounds(window)` and `Window::focused_element_bounds()`: where the element tracking a handle painted in the last frame, kept for cached views | The keyboard hint, MobileNav's `side: auto`, the Tour (M21) |
| R31 | Naming relations and live regions (**landed**, `e63dd27`) | `aria_labelled_by(names)`, `aria_described_by(names)` through R15's named nodes; `aria_live(Live)` and `aria_atomic` on any element | TreeList and List headers, dialogs, the chat log, RichTextEditor (M21) |
| R32 | A click from code (**landed**, `4bd0862`) | `Window::click(&FocusHandle)`: the element's click listeners run with a keyboard click, as `HTMLElement.click()`; kept for cached views | MultiSelector's action cells (M21) |
| R33 | Cubic-Bézier easing (**landed**, `24014c2`) | `Easing::CubicBezier(x1, y1, x2, y2)` for scene animations, solved as browsers solve `cubic-bezier()` | StatusDot's pulse and every CSS timing function a scene animation copies |
| R34 | Logical text alignment (**landed**, `a82a478`) | `TextAlign::Start` and `End` (`text_align_start()`, `text_align_end()`), resolved by the direction the text lays out in, in paint and in inline line boxes | An app root that aligns text to its start as CSS's default `text-align: start` does |
| R35 | Backdrop filters as Chromium draws them (**landed**, `3922124`) | A backdrop blur mirrors the region's pixels beyond its edges, as Chromium's `SkTileMode::kMirror` does; a blur above 4 device pixels halves its copy until its standard deviation is at most 4, blurs that and draws it back with linear filtering, as Skia does; `backdrop_brightness`, `backdrop_contrast` and `backdrop_saturate` (CSS `brightness()`, `contrast()`, `saturate()`) recolor the blurred backdrop, with or without a blur; DirectX, Metal and wgpu | The lab TabBar's `blur(16px) saturate(180%)` and theme-edit's `blur(14px) saturate(1.4)`; large frosted surfaces on software renderers (M16) |
| R36 | Hover a key press keeps (**landed**, `0a4a06e`) | `App::set_keyboard_hides_hover(false)`: an element stays hovered while the pointer stays on it after a key press, as browsers keep `:hover` while someone types (GPUI hides it by default for keyboard navigation) | Every hover style and tooltip under a resting pointer while typing; the chart tooltip card (M21) |
| R37 | Scroll latching (**landed**, `b4cd7ec`) | A scroll gesture stays with the scroller that took its first movement (`Window`'s `scroll_gesture`): under the pointer or not, it chains no further at that scroller's edge, and no other scroller takes it while it lasts. A trackpad's gesture runs from `Started` to `Ended` and on through momentum while events keep coming within 100 ms; a wheel without phases keeps one gesture while its turns come within 500 ms (Chromium's `kDefaultMouseWheelLatchingTransaction`) | Nested scrollers everywhere: a fling that reaches a list's end no longer scrolls the page |
| R38 | Letter spacing (**landed**, `c0bf675`) | `letter_spacing(length)` and `letter_spacing_em(em)` on any element, CSS `letter-spacing`: an `em` resolves against the font size where it is declared, and children keep the pixels. After shaping, as Chromium's `ShapeResult::ApplySpacing`, each grapheme cluster's advance grows by the spacing, the last one's too, except a default-ignorable character's or a cursive script's letter; a spaced run shapes without `liga`, `clig` and `calt`. Measurement, wrapping, truncation, hit testing and decorations follow the spaced glyphs | Layer's text reset (`normal`), LogStream's level labels (`0.08em`), Sankey's grid and labels |
| R39 | A hidden pointer (**landed**, `5945275`, one commit with R40) | `CursorStyle::None` and `cursor_none()`, CSS `cursor: none`: the pointer hides while it is over the element and shows again when it leaves or another style applies, a redraw with the pointer at rest included. Windows sets no cursor (`SetCursor(NULL)`), macOS a transparent cursor in the view's cursor rect (as WebKit does), X11 the invisible cursor that hiding while typing uses, Wayland a null cursor surface and the web the page's `cursor: none`; the test platform records it (`TestAppContext::cursor_style`) | VideoPlayer's idle surface: upstream's MediaPlayer sets `cursor: none` after two idle seconds of play (M22) |
| R40 | A clipboard write that reports (**landed**, `5945275`, one commit with R39) | `App::write_to_clipboard_async(item)`, a `Task<Result<(), ClipboardWriteError>>` beside Zed's `read_from_clipboard_async`: `Unavailable`, `Denied`, `UnsupportedContent` or `Failed`, from each platform's own outcome (Windows' `OpenClipboard`, `EmptyClipboard` and `SetClipboardData`; macOS's `setData:forType:`; X11's selection owner read back; Wayland's data device, focus and serial; the browser's `writeText` promise). `write_to_clipboard` is unchanged; `TestAppContext::set_clipboard_write_error` makes writes fail | CodeBlock's failed copy state and `onCopyError`; the failed states of Markdown's copy-link and Timestamp's copy buttons (M22) |
| R41 | Text content (**landed**, `2d9e49c`) | Each frame records the text each text element paints (its whole text, before wrapping or truncation) under the elements it paints inside. `Window::text_content(&GlobalElementId)`, `Window::text_content_by_aria_id(name)` and `FocusHandle::text_content(window)` read an element's text from the last frame as `innerText` joins it; `Window::record_text_content` reports text an element paints itself. In the accessibility tree a node with no label whose role takes its name from its contents (WAI-ARIA's list: button, link, heading, cell, row, tab, option, menu item, tree item, tooltip and others) is named by that text, a node labelled or described by others (R31) takes their text, a `Label` with no value takes its text as its value, and each text element painted where no node holds its text becomes a `Label` text node, in paint order. `aria_hidden(bool)` keeps a subtree out of all of it except `text_content`. A label, value or description set explicitly never changes | TableSelectionToolbar's count label, Selector's and MultiSelector's empty texts, LineClamp's tooltip, DialogHeroHeader's, CommentPin's and TabBar's names from element children, TreeList's and List's headers, the chat log and LogStream announcing text, static text for screen readers (M21) |
| R42 | CSS scroll snap (**landed**, `9cae299`, one commit with R43) | `snap_x()`, `snap_y()` or `snap_both()` with `snap_mandatory()` or `snap_proximity()` on a scroller (`scroll-snap-type`); `snap_start()`, `snap_center()`, `snap_end()` or `snap_align(block, inline)` on any descendant (`scroll-snap-align`, its nearest scroller the container); `snap_always()` (`scroll-snap-stop`); `scroll_padding*` and `scroll_margin`. Chromium's snap selection (`cc/input/scroll_snap_data.cc`, `snap_selection_strategy.cc`) ported step for step. It snaps when a trackpad or touch gesture ends (R37's pause; a finger still down holds it), when a scrollbar drag ends, on a wheel's notch (the next snap position), on keys (`ScrollHandle::scroll_by_keyboard`), on scripts (`set_offset`, `scroll_to_offset`, `scroll_by`, `scroll_to_item*`) and after a resize or a content change (back to the same areas); momentum aims at the snap position it predicts (`SnapFlingController`); proximity snaps within a third of the snapport | Carousel (M9, KNOWN_ISSUES' "Carousel snapping settles after the gesture"), DateInput's Wheel and MonthScroller pager (M8), TouchDateField and TouchDateTimeField |
| R43 | Smooth scrolling (**landed**, `9cae299`, one commit with R42) | `ScrollBehavior` (`Auto`, `Instant`, `Smooth`) on `ScrollHandle::scroll_to_offset`, `scroll_by`, `scroll_to_item_with`, `scroll_to_top_of_item_with`, `ScrollAnchor::scroll_to_with` and `UniformListScrollHandle::scroll_to_item_with`/`scroll_to_item_strict_with`; `scroll_smooth()` is CSS `scroll-behavior: smooth` for `Auto`. Desktop Chromium's programmatic curve, `cubic-bezier(0.4, 0, 0, 1)` for `sqrt(distance) / 60` s (at most 1.5 s), starting on the next frame; a user's wheel, trackpad, touch or thumb press stops it; reduced motion makes it instant. `is_scroll_animating`, `target_offset`, `stop_scroll_animation` | TabList's arrows (KNOWN_ISSUES' motion entry), Carousel's buttons, Outline's scroll spy, TabBar's panels, Tour, the keyboard target's scroll into view |
| R44 | Screen readers on the web (**landed**, `66deab3`, one commit with R44-R46) | gpui_web mirrors GPUI's AccessKit tree into a hidden DOM subtree laid over the canvas (`#gpui-a11y`): an element per node with its ARIA role, name, description, states (expanded, selected, checked or pressed, disabled, current, invalid, required, read-only, busy, modal, popup, sort, level, set and table places), value (`aria-valuenow` and its range, a field's text, never a password's), relations (`aria-controls`, `-labelledby`, `-describedby`, `-activedescendant`, `-owns`, `-errormessage`), live region (`aria-live`, `aria-atomic`) and text, at the node's bounds, rewritten only where a node changed. The browser's focus follows GPUI's: the mirrored element of the focused node (the container of an active descendant keeps it, pointing with `aria-activedescendant`), or, in a text field, the IME textarea described as that field and placed over it. A screen reader's focus and clicks come back as AccessKit's `Focus` and `Click`; keys pressed on a mirrored element reach GPUI as from the textarea. GPUI now builds its tree on the web, and the focused node names its active descendant | LAM ASM's hosted web app (its DESIGN.md requires WCAG 2.2 AA; M25 stage 3) |
| R45 | Password autofill on the web (**landed**, `66deab3`, one commit with R44-R46) | `CredentialField` (`CredentialPurpose`: `Username`, `EmailUsername`, `Email`, `CurrentPassword`, `NewPassword`, `OneTimeCode`), reported each frame with `Window::paint_credential_field`: on the web a real `<input>` with `type`, `autocomplete` and `name` in a `<form>` per form name, transparent over the GPUI field, so browsers and password managers fill it, offer to save it and generate passwords. The GPUI field stays the editor: keys typed in the input reach its text input, its text and selection are written to the input, and what the input changes on its own (autofill, a paste, a soft keyboard, an IME) comes back through `on_input`; focus goes both ways; a form leaves the page with its last field. Natively it does nothing | LAM ASM's sign-in, sign-up and password change (M25 stage 3) |
| R46 | A DOM element at an element's bounds (**landed**, `66deab3`, one commit with R44-R46) | `dom_host(name)`, a styled box without children: on the web the DOM element registered with `gpui_web::dom_host::register(name, element)` shows at its bounds, moved and clipped with it, cut away (`clip-path`) wherever the frame paints over it after it (a popover, a dialog's backdrop), hidden but kept in the page while the box isn't painted; focus both ways (`track_focus`), Tab and Shift-Tab in it to GPUI, the wheel over it to GPUI's scrollers, and in the accessibility tree under the box's node (`aria-owns`). `Window::supports_dom_overlays` says where it works; elsewhere the box draws only its style | Cloudflare Turnstile on LAM ASM's sign-in, the browser's colour picker (M25 stage 3) |
| R47 | A system tray icon (**landed**, `b2f0ad8`, one commit with R48) | `App::set_tray_icon(TrayIcon)`: a picture (`TrayIconImage`, straight RGBA or a decoded PNG, ICO or other image file), a tooltip and a menu of `TrayMenuItem`s (actions with an id, enabled or greyed, with or without a check mark; separators; submenus); setting it again changes only what changed (the status colour, say), as does `update_tray_icon`; `remove_tray_icon`, `tray_icon_supported`. `App::on_tray_event` hears `TrayEvent::Click`, `DoubleClick` and `MenuItem(id)` on the main thread. Windows: `Shell_NotifyIconW` (version 4) from a hidden window of its own, the menu a `TrackPopupMenuEx` on right click or the menu key, re-added after Explorer restarts and retried while the taskbar isn't up yet at sign-in. macOS: an `NSStatusItem` (right click or Control-click opens its menu). Linux: a StatusNotifierItem with a `com.canonical.dbusmenu` menu over zbus, registered with the desktop's watcher (nothing without a session bus; it waits for a watcher). The web has none. While an icon shows, `QuitMode::Default` keeps the app running with no window (hide to tray); quitting removes the icon | LAM ASM's Windows app: its green, amber or red tray icon and tooltip, the menu (Open LAM ASM, Open dashboard, Close the window), a click that opens the window, the window closing to the tray (M25) |
| R48 | Desktop notifications (**landed**, `b2f0ad8`, one commit with R47) | On Zed's system notifications (Windows toasts, macOS `UNUserNotificationCenter`, Linux's `org.freedesktop.Notifications` through notify-rust's zbus): `App::show_notification(title, body, actions, on_response)` gives each notification a tag of its own and calls its callback once with the click (`None` for the body, else the action's id); other responses reach `on_system_notification_response`. `App::request_notification_permission()` resolves to `NotificationPermission` (`Granted`, `Denied`, `Unsupported`): macOS asks once; the browser asks with `Notification.requestPermission`; Windows reads the app's toast setting; Linux looks for a notification server. Windows: a toast carries its tag in its launch and action arguments, and `gpui_windows::register_notification_activation` (re-exported by `gpui_platform`) registers an unpackaged app's COM activator as the Windows App SDK does, so a toast clicked in the notification center or after the app quit reaches it (Windows starts the app with `--gpui-notification-activated`). Linux replaces and dismisses a tag's notification by its server id. The web: the Notification API (no action buttons on a page's notifications) | LAM ASM's alerts: an account that stopped reporting, the connector down or offline, a licence running out, an update; a click opens the window (M25) |
| R49 | Image formats as a feature (**landed**, `129225e`) | gpui's `image-formats` feature (one of its defaults, and on in the Zed app): every raster format beyond PNG that `img` and the clipboard decode (JPEG, GIF, WebP, BMP, TIFF, ICO, PNM and the rest of Zed's `image` features), and raster images inside SVGs (resvg's `raster-images`). Without it PNG still decodes everywhere, GIF and WebP say the feature is off, and the decoders are not built: 216 KB of the LAM ASM example's compressed browser module | An app that shows no photos (`rustryx`'s `image-formats`, on by default; LAM ASM's builds leave it out: M23 stage 5) |
| R50 | The browser's WebGL2 fallback as a feature (**landed**, `f8139a4`) | `webgl` on gpui_wgpu, gpui_web and gpui_platform (a default of the last two): wgpu's WebGL2 backend, which brings wgpu-core, wgpu-hal's GLES backend and naga (WGSL in, GLSL out, at run time). Without it a browser build draws with WebGPU only (`gpui_wgpu::WEBGL2_IN_THIS_BUILD` is false, the WebGL2 shader sources are dropped, `WebBackendPreference::WebGl` is refused): 468 KB less of the example's compressed module. When no backend can start, gpui_web dispatches a cancelable `gpui:graphics-unavailable` event on the window before its message, so a page with another build loads that | A WebGPU-only module beside the fallback one, the page loading the one the browser can run (`cargo xtask web`'s `webgpu_module`, `tools/web-template`; M23 stage 5) |
| R51 | Frames on demand on Windows (**landed**, `727bf79`) | gpui_windows implements `frame_waker` and `schedule_frame`, as macOS and the web do: a window asks for a frame (`FrameDemand`), the vsync thread invalidates only the windows that asked, and once a vertical blank passes with none asking it sleeps until one does and serves that frame at once. Upstream invalidates every window at every vertical blank, so an idle app woke its UI thread and the vsync thread at the display's rate. What the per-frame loop did besides is kept: a removed Direct3D device signals an event, a cloaked window is reported by a WinEvent hook, and Direct Manipulation keeps frames coming while a touchpad gesture runs | An app with nothing to draw runs no thread of its own (LAM ASM's idle budget; M20 stage 2) |
| R52 | A cached view its parent calls stale (**landed**, `b6d93e9`) | `ViewElement::stale(bool)`, on what `Entity::cached` and `AnyView::cached` return: the view is drawn again in the frame being rendered although nothing notified it, and is cached again from that frame. A notify from inside a draw comes too late for that frame, whose dirty views are settled when it starts, and asks for no other | Table rows kept as views that are drawn again when the table hands one a new record (`Table::keep_rows`; M22 stage 4) |
| R53 | A text laid out as a box (**landed**, `f25a116`) | `StyledText::in_box()`: one line in a box as wide as its parent allows and one line high, shaped when layout is requested and placed in the box by the inherited text alignment when painted. An ordinary text is a measured layout node keyed by its string, so a new string invalidates the node and every ancestor up to the window; this one's string reaches no node. It does not wrap and is not truncated | A number that changes in place without its row being laid out again (`rustryx::primitives::value_text`; M20 stage 2) |
| R54 | Text selection (**landed**, `96f0d80`) | The frame's text record (R41) keeps, for each text a text element paints, an id that lasts across frames, its layout, alignment and clip, and whether selections hold it: a control's text is left out (the roles of buttons, tabs, menu items, options, checkboxes, switches, sliders and text fields), and `user_select(bool)` on any element is CSS's `user-select`. `Window::text_position_at`, `closest_text_position`, `select_text`, `text_selection`, `clear_text_selection`, `text_range`, `compare_text_positions`, `painted_text` and `is_unselectable_at` are what a gesture is built from; each text element paints the selection's color behind its selected part; `Window::selected_text` is what a copy holds (a line break between texts, a tab between a row's cells, a space between two texts of one cell, all of a truncated text whose end is reached) | Selecting and copying an app's text, which a canvas does not give (`rustryx::primitives::selection_area`, `SelectableText`; M22 stage 5) |
| R55 | Ctrl+wheel is the browser's zoom (**landed**, `d1eec04`) | `Window::ctrl_wheel_zooms()` (true on the web; `set_ctrl_wheel_zooms` for an app or a test): where it holds, the scrollers of `div` and `list` leave a wheel with Ctrl alone. gpui_web prevents a plain wheel's default as before and a Ctrl+wheel's only when the app took it (stopped it or prevented its default) | Browser zoom by Ctrl+wheel and by a trackpad's pinch over a GPUI canvas, while an element that zooms its own content (a lightbox, a pinch recognizer) still can (M22 stage 5) |
| R56 | What a touchscreen's pinch does (**landed**, `669f60b`) | `gpui_web::set_touch_zoom(TouchZoom::Page)`, called before the window opens: the canvas gets `touch-action: pinch-zoom` and the page's viewport tag loses `user-scalable`, `maximum-scale` and `minimum-scale`, so two fingers zoom the page as on any site; the app's touches are cancelled when a pinch begins. `TouchZoom::App`, the default, is the behavior so far (`touch-action: none`) | A phone's user zooming a dense dashboard (`web_start::zoom_page_on_pinch`; the owner's choice for LAM ASM, M22 stage 5) |
| R57 | Emoji presentation without a regex (**landed**, `7cc2305`) | `svg_renderer`'s `is_emoji_presentation` reads a range table of `\p{Emoji_Presentation}` (Unicode 16.0, regex-syntax 0.8's) instead of compiling that property as a regex; a test checks the table against the regex for every code point. That one pattern linked the regex crate and its Unicode tables into every app that draws an SVG; `regex` is a dev-dependency of gpui now | A browser build with no regex engine of its own (`rustryx-regex` on the page's `RegExp`; M23 stage 5) |
| R58 | The browser's SVG and image engines (**landed**, `f3de4d1`) | In a browser build (`target_family = "wasm"`) the page draws SVG and decodes images: `svg_renderer` is a native half (usvg and resvg, unchanged) and a browser half that decodes each distinct document once with an `<img>` (`decode()`) and draws it on an `OffscreenCanvas` at every size asked for; raster images go through `createImageBitmap` (`web_image`). An icon still decoding paints nothing and its view is drawn again when the decode settles, so nothing idles in a loop. usvg, resvg, tiny-skia, their parsers and `image`'s PNG codec are native-only dependencies | A first download nearer React's (the owner's direction of 2026-12-02, step 2: about 300 KB of the example's compressed module, M23 stage 5) |
| R59 | Text shaped and drawn by the browser (**landed**, `36c280e`) | gpui_web's `browser-text` feature (and gpui_platform's, forwarding to it; off by default): a second web `PlatformTextSystem` in which the page's own text engine shapes and draws. `layout_line` splits a line into unicode-bidi runs and font runs and gives one pseudo-glyph per grapheme cluster with its byte index and x position (`TextMetrics.getTextClusters` where the browser has it, else prefixes measured word by word); `rasterize_glyph` draws the cluster with `fillText` on an OffscreenCanvas and reads the alpha back (words in joining scripts drawn whole; emoji in colour); fonts are `FontFace`s under aliases, one per OpenType feature set (`tnum`), with line metrics read from the font's tables. Missing glyphs fall back to the system's fonts | A first download nearer React's (the owner's direction of 2026-12-02, step 4: 322 KB of the LAM ASM example's compressed main module; M23 stage 5) |
| R60 | Browser text without canvas readback (**landed**, `ff20a41`) | Where canvas readback is randomized (Firefox's `privacy.resistFingerprinting`: Tor Browser, Mullvad Browser, LibreWolf), R59's text canvas notices (two known pixels) and stages each glyph as an `ImageBitmap` snapshot, which gpui_wgpu's atlas copies into the tile on the GPU (`enable_staged_atlas_uploads`, `stage_atlas_upload`, `copy_external_image_to_texture`; atlas textures are render attachments in that mode only). Elsewhere nothing changes | Browser text in a privacy-hardened browser (M23 stage 5) |
| R61 | A bounded glyph table for browser text (**landed**, `50f1f1a`, one commit with R62-R65) | One-character clusters are their own ids; longer texts get never-reused ids in a table of at most 8192, whose least recently used entries (never the last frame's) are forgotten at a frame's start, after which GPUI drops them from its raster bounds and the window's atlas and lays text out again (`PlatformTextSystem::forget_unused_glyphs`; nothing natively) | Browser text in a long-running dashboard of changing numbers (LAM ASM) |
| R62 | Batched glyph drawing (**landed**, `50f1f1a`) | A frame's new glyph masks are drawn on one canvas and read back once, when the atlas uploads the frame's tiles (gpui's `atlas_staging`): glyph drawing 34 to 15 ms opening the example's stats page on a 4x slower CPU | A text-heavy page's first draw on a phone |
| R63 | Browser text without the prototype's switches (**landed**, `50f1f1a`) | No `gpui-text` address switches; the counters (`window.__gpuiTextStats()`) only with gpui_web's `browser-text-stats` feature | Shipping R59 |
| R64 | Code ligatures in browser text (**landed**, `50f1f1a`) | In a monospaced font with no letter spacing, a run of two or more code symbols is drawn as one image, so JetBrains Mono's ligatures show | Code in LAM ASM's console and Strategy Lab |
| R65 | Icons and images without canvas readback where it is randomized (**landed**, `50f1f1a`) | R58's pictures under Firefox's `resistFingerprinting`: one shared readback probe; icon masks staged as canvas snapshots, images copied from the browser's bitmap into the atlas | Privacy-hardened browsers (Tor Browser, Mullvad Browser, LibreWolf) |
| R66 | DirectX devices made while the Windows platform starts (**landed**, `b4f963a`) | The Windows platform creates its DirectX devices on a thread of their own from the moment it is made; GPUI waits for them (or makes them on the main thread if that thread failed) when it needs them; a headless platform makes none. Device creation is about 130 ms a process in NVIDIA's driver; the drag-and-drop helper now starts beside it | The native window within 200 ms (LAM ASM's budget; M23 stage 4) |
| R67 | GPUI's WebGL2 programs compiled ahead (**landed**, `f5de5be`) | gpui_wgpu ships `web/webgl_programs.json` (the exact GLSL naga writes for wgpu's ten programs; a test keeps it current, `GPUI_UPDATE_WEBGL_PROGRAMS=1` regenerates it) and `web/webgl_prewarm.js`, which a page runs while its module downloads: the programs compiled in parallel (`KHR_parallel_shader_compile`) on a throwaway context with glow's extension set, so wgpu's links later hit the browser's program cache. No Rust changes outside tests | A browser without WebGPU starting about 1 s sooner on a slow phone (M23 stage 5) |
| R68 | A kept view sized by its content (**landed**, `ceb7972`, one commit with R69) | `Entity::kept()` and `AnyView::kept()`: a view cached like `cached(style)` but laid out by its content. A frame that draws it puts its content in its parent's layout as an uncached view's; a frame that reuses it hands its parent the layout subtree of its last draw, kept without being requested again (its nodes, measure functions, baselines and Taffy's cached sizes), so the parent sizes and places it as before. Moved or given other bounds, it is drawn again on the layout its parent has just computed; `stale` (R52) works with it | The shell's sidebar and top bar kept while a live page draws again (LAM ASM's tick; M20 stage 2) |
| R69 | Numbers composed from glyphs shaped once (**landed**, `ceb7972`) | gpui_windows: a line made only of digits, `.`, `,`, `%` and a sign is put together from a table of the font's glyphs and their advances before each other character, built once a font and size has shaped 32 such lines; the table is only used when lines holding every pair of those characters, in two orders and after each leading sign, come out of DirectWrite exactly as the table puts them together. A character the font substitutes in context (Inter's figure-height signs) is composed only at a line's start | A changing number costs its line's shaping, 12 to 15 µs in `IDWriteTextLayout`; LAM ASM's fleet changes about ninety a second (M20 stage 2) |
| R71 | Cached nested views drawn whole once a row changes (**dropped**, 2026-12-08: the branch `astryx-r71` stays unmerged; it saved 0.3 ms of a 4.75 ms tick) | `window.refreshing` scoped so a kept row's unchanged cells replay | LAM ASM's native live tick (M20 stage 2) |
| R72 | A lost browser graphics device tells the page (**landed**, `a7d9e20`) | gpui_wgpu: `DeviceErrorState::on_lost` (`WgpuContext::on_device_lost`), a hook run once when the device is lost, not destroyed. gpui_web: from that hook a cancelable `gpui:graphics-lost` `CustomEvent` on the window, its `detail` the backend (`"webgpu"` or `"webgl"`); unhandled, an error and a line on the page that drawing stopped. An app that leaves the backend to GPUI (`Auto`) starts on the one the page names in `window.gpuiBackend` (`"webgl"` or `"webgpu"`) | A page that loses WebGPU after its first frame (headless Chrome on SwiftShader's Vulkan does) reloads onto WebGL2 and draws again, a single-module app included (the web template; v0.5.0) |
| R73 | A variable font draws its weight range in browser text (**landed**, `5244988`) | R59's `sfnt` reads `fvar`'s `wght` axis; a variable face is matched as near as its range comes, draws the weight asked for within it, and its `FontFace` gets the range as its `weight` descriptor | Inter as one 58 KB file for 400 to 700 in LAM ASM's browser build, where three static weights were 116 KB (v0.5.0) |
| R74 | Unicode properties from the page's `RegExp` in a browser (**landed**, `c931767`) | gpui_web's `unicode_props`: the emoji properties, Han ideographs and joining scripts its text asks about, one `\p{…}` `RegExp` each in a browser (asked once a character), unicode-properties' and unicode-script's tables natively (tests); those two crates are native-only dependencies now | 74 KB raw, 10 KB with brotli, out of the browser build's main module (v0.5.0) |
| R75 | A kept view moved by a scroll replays its last frame moved (**prototype, off by default**, `36a8112`, `6a3c8fa`, `c3e96a4`, `9ff11a2` and `b197e19`; `Window::set_moved_view_reuse(true)` turns it on) | A kept view (R68) its scroll container clips is drawn, from the first frame a scroll moves it (it shows elsewhere with nothing in it changed) until 2 s after the last (`MOVED_REPLAY_HOLD`), over all of itself and its container's size again around what shows, clipped where it shows; one that stands still is drawn as it shows, with nothing out of view painted or kept: each primitive is recorded once as painted, shared between frames with how far it moved since (`PaintOperation::Reuse(Rc<Primitive>, offset)` under `PushReuseClip`), and only those that land where the view shows are copied, moved and drawn clipped, each hitbox hit where it shows and kept as inserted. A later frame where only its place and what shows changed replays its prepaint and paint moved: primitives (a path's tiles and curves moved where they are drawn, `PaintedPath::append_to`), hitboxes, focus bounds, programmatic clicks, the text record, debug bounds, accessibility nodes and the scroll containers inside it, its mouse listeners seeing events moved back by the way it moved (wrapped once when drawn). Drawn again when what shows passes what it painted, or when its draw holds what cannot move (layers, animated or transformed sprites, surfaces, tooltips, deferred draws, input handlers, platform elements, a sticky element, which sticks where the view shows); `Window::moved_view_counts` counts replays and names the last refusal; gpui_web's accessibility mirror leaves a node that moved with its parent as it is | A scroll step on a page drawn as a kept view costs a replay, not a build (LAM ASM's 100× run, attempt 15; Rustryx's scroll bench, `docs/perf/100x`) |
| R76 | A request from the page's main thread reaches `fetch()` before the next frame (**landed**, `60c82c3`) | gpui_web's `FetchHttpClient::send`, polled on the page's main thread, spawns the request with `spawn_local` at once instead of through the foreground executor's queue; on a worker it goes as before | A request made in a frame goes out in that task's microtasks (LAM ASM's 100× run, F2) |
| R77 | A scene's paint operations hold no primitive in place (**landed**, `5429f71`) | The primitives painted are a list of their own (`Scene::painted`), which `PaintOperation::Primitive` names by index; an animated sprite painted into a layer is boxed. An operation is 24 bytes (it had room for the largest primitive, a layer's start and end and R75's shared primitive included) | A frame records thousands of operations in two scenes; a long page drawn for moved replays grew a browser's memory by megabytes it never gives back (LAM ASM's matrix of 2026-12-17) |
| R78 | A browser's lost WebGPU device is reported whatever its reason, and a glyph copy into it never panics (**landed**, `991460f`) | `DeviceErrorState` counts a loss the browser's WebGPU device reports as destroyed (GPUI never destroys that one: wgpu's drop of it is a no-op), so R72 tells the page, which reloads onto WebGL2; `WgpuAtlas::copy_snapshot` (R60) calls the browser's `copyExternalImageToTexture` through the raw `GPUQueue` with its exception returned, copies nothing once the device is lost, and counts a refused copy as a loss | Headless Chrome on GitHub's ubuntu image of 2026-12-07 says "destroyed" for the SwiftShader device it takes away, where it said "unknown": the page never reloaded, and the next staged glyph copy panicked in wgpu's `unwrap` (CI's `web` job, run 50186068437) |
| R79 | A mouse wheel's notch glides in a scroller instead of jumping (**landed**, `aa6b3ac`, `b357b0d`, `08a8345`, `1208986`, `f4a7679`, `cc60303`) | `ScrollSource::Wheel`, set by `gpui_windows` for whole notches and by `gpui_web` for a wheel event in lines or pages or (in Chromium off macOS) Chromium's pixel notch (its legacy `wheelDelta` a whole number of ticks against the movement, 16 px a tick or more); `ScrollMotion` glides a notch outside a snap container to where it would have jumped (`cubic-bezier(0.4, 0.8, 0.6, 1)` over 150 ms, extended by the next notch with its velocity kept, clamped to the range, latched at the end), a quarter of a notch at most in one frame (a long frame's rest carried to the frames after); a notch a nested scroller cannot use (no range, or at its end) goes on to its parent at once, glide or not (`cc60303`: without it LAM ASM's Settings › Customize kept the notches); reduced motion, precise input, a key and `set_offset` as before | The `scroll-smooth` goal (LAM ASM, 2026-12-18): a wheel moved the page once per notch, a whole notch in one frame, so a page drawn at 400 fps scrolled like 30 |
| R80 | The readback probe draws on a canvas made to be read back (**landed**, `5a765b4`, Agent D's `0c3a4f8` cherry-picked) | gpui's probe of whether the page's 2D canvas reads back what it drew (R60, R61) asks for `willReadFrequently`, as the glyph canvas does, so its `getImageData` copies memory instead of reading a GPU canvas back; a fingerprinting protection randomizes either kind, so the answer is the same | The probe ran before the app's first frame and took 131-151 ms of the main thread in a fresh browser (LAM ASM's start, headless Chrome on the GPU); with it 0-64 ms, and the app started 70-180 ms sooner (LAM ASM's `open-desktop`, 2026-12-18) |
| R81 | The canvas's size under Chrome's device emulation (**landed**, `d4d4b14`, `cfd08ff`) | Chrome's device emulation (DevTools' device mode, the DevTools protocol's `Emulation.setDeviceMetricsOverride`) sets `devicePixelRatio` to the emulated scale but reports the canvas's `devicePixelContentBoxSize` in CSS pixels; gpui_web divided that box by the ratio, so an emulated 390 x 844 phone at 3x was laid out a third as wide and drawn three times too large. `canvas_size::device_pixel_size` takes the content rect times the ratio when the device-pixel box is the CSS box although the ratio says it cannot be, as on a browser without the device-pixel box; a browser that reports device pixels keeps them, to the pixel | LAM ASM's phone measurements under emulation (`ui/perf/perf.mjs --device phone`, its golden phone pictures, which are taken again after it); zed PR #4, 2026-12-19 |
| R82 | The accessibility mirror reads the DOM only where a node may move (**landed**, `8ed7e1e`, `8447479`; their commits say R81, numbered here at the merge, R81 being the canvas's size) | gpui_web's mirror hashes `NodeId`s with FxHash; a node kept in order asks nothing of the DOM (its element, its parent's and its text are read only where a child may have to move); children and owned ids are borrowed and copied only when they change; what the root reaches is worked out only when the tree's shape may have changed (`a11y_map::merge` and `reachable`, held by a property test over random trees natively), and the focus's owner is looked for among the nodes that name an active descendant. The DOM written is the same. `A11yDebug::capture` keeps its per-frame copy of the tree for `Window::debug_a11y_tree_json` in debug builds only; a release build's dump says no tree was kept | LAM ASM's `scroll-desktop` (the dropped frames): the mirror's share of a scroll's busy time 7.1% → 2.0% (the LAM ASM example's MT5 Stats, one take each; the DOM it writes byte-identical to the pinned fork's); zed PR #5, 2026-12-19 |
| R83 | Keys and gpui's `list` element glide with the wheel (**landed**, `edbfc77`, `9f0ddb9`; their commits say R79, as its follow-up) | `ScrollHandle::scroll_by_keyboard` (an arrow, a page key, Space, Home and End, outside a snap container) drives R79's glide (`MotionKind::Glide`, `cubic-bezier(0.4, 0.8, 0.6, 1)` over 150 ms) instead of its own nine-frame ease in and out: a key or a notch during either goes on from its target with the velocity kept and ends where the jumps would; in a snap container a key animates as a script's smooth scroll, and `Instant` and reduced motion jump. gpui's `list` element (`ListState`) glides a notch too, a step a frame in prepaint through its own scroll (its follow-tail and scroll handler as before); anything that sets its scroll top stops the glide | LAM ASM's `scroll-smooth`: the keys, and the pages that scroll a `list`; zed PR #6, 2026-12-19 |
| R84 | A kept view inside a kept view drawn again replays when nothing it reads changed (**landed**, `0f17298`, `162e930`) | A kept view (R68) drawn again marked everything under it as refreshing, so every kept view inside it was drawn again too (upstream's rule for cached views). `Window::refreshing_kept_only` (set by `Window::refresh_under_kept`) says that `refreshing` is set only because kept views above are drawn again: a kept view under them is then kept, its last frame replayed, when it was not notified or called stale, its text style, direction and rem size are the same (its layout) and its bounds, clip and opacity are the same (its prepaint's key, as before), and only when it was drawn or replayed by itself in the frame before (`KeptLayout::drawn_in`, `Window::drawn_frames`): a kept view above it replayed whole carries its ranges without moving them, so after such a frame its next draw draws it again. A cached view drawn again, `Window::refresh` and the inspector still draw everything under them again; what a kept view reads from its ancestors stays its parent's to report (`stale`). Held by `view::astryx_tests` on the virtual clock, with an equivalence test (each step's quads, glyphs and hitboxes against the same page drawn whole in a second window) that fails the planted bugs (the stale call, the notify, the bounds or the frame stamp ignored) | LAM ASM's Overview as kept sections (`idle`, `actions-phone`): a push draws the page and only the section whose figures moved; Rustryx's push bench (`app_shell::scroll_bench::push_bench_sections`); zed PR #7, 2026-12-19 |
| R85 | Firefox's mouse notches glide (**landed**, `1117a6a`, `74afd0a`; their commits say R79, as its follow-up) | Firefox gives a mouse notch in lines to a page that asks `deltaMode` first, as gpui_web does, and in pixels (lines x the line's height, 102 px on Windows) to one whose script read `deltaX`/`deltaY` first (the first reader decides for every listener after it; Firefox bug 1392460): gpui_web took those pixels for a trackpad's, so the notch jumped. `wheel_notch::PixelNotches` replaces the bool: `None` (Safari, macOS), `Chromium` (R79's rule, held by an equivalence test against it over the recorded reads and a grid) and `Firefox` (off macOS, `window.mozInnerScreenX`): a pixel event is a notch when its legacy `wheelDelta` is whole ticks (120 a tick) against the movement, a line or more a tick, that its pixels do not explain (a trackpad's pan counts none, three units a pixel). A notch in lines reaches the app in CSS pixels at Firefox's line, 17 px (a notch 102 px, as in Firefox's own pages; 6 lines of the app's line height made it 120 px on LAM ASM's pages), on Chromium's path (`ScrollDelta::Pixels` with `ScrollSource::Wheel`) in every element; pixels and pages as before. Held by tests on recorded reads (the wheel driver's Firefox notches, 102 px and coalesced 204/816/-408, read either way; a Firefox trackpad, 40 and 80 px included; Chrome's notches and trackpad) and div's `firefoxs_recorded_notches_glide_and_rest_where_they_jump` (on a 5 ms clock: moves on 90% of the frames or more, a quarter notch at most, rests where the jumps rest) | LAM ASM's `scroll-smooth` in Firefox (the wheel driver, 2026-12-19); zed PR #8, 2026-12-19 |
| R86 | A scroll lifts an inactive window's frame limit (**landed**, `6f05274`; its commit says R79) | A mouse wheel scrolls the window under the pointer whether it has the focus or not (Windows; a browser page whose document lacks it, as the wheel driver's Firefox did), at a person's pace: a notch every 50-80 ms, under the input rate tracker's high rate (6 in 100 ms). Such a window was held to the inactive limit (`inactive_frame_interval`, 33.3 ms), so a glide moved once in about 6.5 frames on a 200 Hz display, a quarter notch at a time. A scroll that invalidated the window now lifts the inactive limit for a second (`InputRateTracker::record_scroll`, `recently_scrolled`); it asks for no frame itself, and other demand in an inactive window keeps the limit. Held by `test_a_scroll_lifts_the_inactive_frame_limit` (an inactive window, its limit an hour, glides a notch on every 5 ms frame to where it would have jumped; one nobody scrolled still defers its frame; fails without the fix) | LAM ASM's `scroll-smooth` in Firefox and in a window without the focus (the lead's Firefox run, 2026-12-19: the page moved on 10-15% of the frames, 30 px every 30-35 ms); zed PR #8, 2026-12-19 |
| R88 | Material: gradients of up to five stops, on borders too, a still glow and a bevel (**landed**, `a5a8288`) | `linear_gradient_stops(angle, stops)` makes a `Background` of two to five stops, for fills, paths and `Styled::border_gradient`; two stops with `linear_gradient` draw as they did, through the code they had. The five stops are packed into the `Background` that two had (72 bytes; `Quad` stays at 160): each stop is two floats holding whole numbers under 2^24, its color at 8 bits a channel, its opacity and place at 12 bits, so no renderer has a new buffer, pipeline or instance field. The colors are mixed premultiplied along CSS's gradient line and dithered by half a step of 255. A square border is painted as its strips, each cut from the gradient over the whole box; a rounded or dashed one in the quad's own shader. `Styled::glow(radius, gradient)` is one quad around a line, its light falling off with the distance squared, drawn once like any other quad: nothing runs at rest. `Styled::bevel(light, dark)` is two inset shadows. `Background::grain(strength)` adds a fixed per-pixel noise. Forced colors drop the gradient and the glow and keep the border's color. WGSL (native, WebGPU, WebGL2), HLSL and Metal; held by the pixel tests `gradient_headless_tests` and the unit tests of `color.rs` | The Obsidian look (Rustryx's `material` module): a metal edge is a white gradient of five opacities along a 1-2 px border |
| R70 | A screen reader's press scrolls what it presses into view (**landed**, `4b47947`) | Each frame keeps the scroll containers it prepaints (`Window::register_scroll_region`, from div's `clamp_scroll_position`; reused with a cached prepaint, dropped by `transact`). The built-in answer to accesskit's Click first scrolls a node outside its containers' views into view, innermost first, as Chromium's `scrollIntoView` with `nearest` does (`Window::reveal_bounds`), then presses it on the frame after the scroll; `ScrollIntoView` scrolls alone. A node in view is pressed at once, as before | A control below the fold pressed by VoiceOver, NVDA or the browser's ARIA mirror (found by `tools/push-check.mjs`, 2026-12-04) |

### How each patch works

- **R1 (transforms), as built:**
  - Upstream rotates only icons (SVGs, which already take any matrix). Elements need
    translate, scale and mirroring, which map rectangles to rectangles.
  - So the window maps each primitive's geometry on the CPU before it reaches the scene:
    quad bounds, radii and borders; shadow offsets and blur; underlines; image boxes;
    path curves.
  - Glyph and SVG sprites compose the transform into their existing matrix. A pure
    translation moves glyph origins instead, so text stays sharp.
  - No shader changes: DirectX, wgpu (Linux, web) and Metal draw it unchanged.
  - Styles: `scale`, `translate` and `transform_origin`, separate fields like CSS's
    individual transform properties, so states compose. `Styled::scale`, `scale_xy`,
    `translate`, `translate_x`, `translate_y`, `transform_origin`.
  - `Window::with_element_transform` keeps a stack in prepaint and paint. Content masks
    are stored in window coordinates; `content_mask()` maps back to element coordinates.
  - Hitboxes cover the transformed area; deferred draws are anchored where the transform
    put them; cached views key on the transform.
  - Known limits:
    - Images are not mirrored by a negative scale.
    - Mouse positions in event handlers stay in window coordinates, as in the browser.
    - `:hover`/`:active` transforms are not applied to the hitbox, which avoids hover
      flicker at the edges.
  - Tests: `element_transform` in the fork (unit, paint geometry, clipping, hit testing).
    Example: `cargo run -p gpui --example astryx_transforms`. Gallery: the Effects page.
- **R5 (inline layout), as built:**
  - Taffy (0.15) lays out boxes but leaves inline formatting contexts to its host, and
    GPUI only knew block, flex and grid, so an `inline-flex` root stretched across a
    block parent.
  - `Display::InlineBlock`, `InlineFlex` and `InlineGrid` lay their children out as
    block, flex and grid. When a block container's node is built, each run of
    consecutive in-flow inline-level children goes into an anonymous line box: a
    wrapping flex row aligned on baselines and justified by the container's `text_align`.
    Line boxes live in a scope derived from their container's, so Taffy's cache keeps
    them between frames like any node.
  - `Length::MinContent`, `MaxContent` and `FitContent` map to Taffy's sizing keywords
    (and to `auto` for margins and insets).
  - Text nodes report their first baseline through `Window::set_layout_baseline`, which
    reaches Taffy with the node's measurement; flex containers carry their first item's
    baseline up, so boxes of different sizes line their text up.
  - Still to come: text that flows around inline elements in the same lines (a Link or
    Code inside a wrapping paragraph). That is a GPUI element, not a Taffy change, and
    lands before Markdown.
  - Example: `cargo run -p gpui --example astryx_inline`.
- **R6 (ARIA states), as built:**
  - GPUI's elements could carry a role, label, value and the like, but no states, so a
    disabled, required or invalid control looked enabled and valid to a screen reader.
  - Seven setters on `StatefulInteractiveElement` set AccessKit flags in the element's
    `write_a11y_info`: disabled, read-only, required, invalid (`Invalid::True`), busy,
    modal and multiselectable. Unset states stay absent.
  - `aria_disabled` is only the flag: a focus-tracking element keeps its tab stop, matching
    upstream's `aria-disabled` controls.
- **R7 (display contents and grid tracks), as built:**
  - Taffy 0.15 has no `display: contents`. A contents node is acquired like any other
    but never attached: when its parent requests layout, each contents child is
    replaced by its children (already expanded, since children are requested first),
    and the contents node's bounds are the union of its children's.
  - GPUI's grids only took `repeat(n, minmax(_, 1fr))`. `grid_template_columns` and
    `grid_template_rows` now take a `GridTrack` list, and `grid_auto_flow`,
    `grid_auto_columns` and `grid_auto_rows` reach Taffy.
- **R8 (browser files), as built:**
  - Browsers expose files only as `File` objects. `gpui_web::web_files` keeps each one
    under a virtual path (`/web-files/<n>/<name>`) with `info` (name, size, MIME type)
    and an async `read`, so path-based APIs work unchanged.
  - `prompt_for_paths` opens the dialog through a hidden `<input type="file">`; browsers
    allow it only during a user gesture.
  - Dragging files over the canvas starts an `ExternalPaths` drag with no paths (the
    browser holds the files back), so `drag_over` styles apply; at the drop the files
    get virtual paths and replace the empty list before the drop lands.
- **R9 (`aria-current`), as built:** one more ARIA property next to R6's states, kept
  unset unless a component sets it. The R6 test covers it.
- **R10 (the view inside a `ViewElement`), as built:** `#[derive(IntoElement)]` wraps a
  component in a `ViewElement`, so `AnyElement::downcast_mut::<ViewElement<Text>>()`
  finds a Text among a paragraph's children and `take_view` hands it over. The element
  must not be laid out after.
- **R11 (input modes and spellcheck), as built:** two fields on
  `TextInputConfiguration`, which an input handler returns every frame. The web mirror
  remembers the mode, so the keyboard it brings up after an editable tap is the field's;
  native platforms ignore both (they have no touch keyboard, and Astryx checks spelling
  itself).
- **R12 (focus traps and `aria-haspopup`), as built:**
  - GPUI's tab groups only reorder stops, and a group is known only by its tab index, so
    a trap is recorded as a range of the tab-stop map's insertion history (the stops
    painted inside the element). `next` and `prev` from a stop inside the innermost
    trap holding it search only that range, wrapping; from outside, they ignore traps.
  - The trap markers are tab-stop operations, so a cached view replays them.
  - Focusing a trap's container (a focusable element that is not a tab stop) and then
    calling `focus_next` lands on its first stop: how a layer moves focus in.

- **R13 (active descendants across layers), as built:**
  - GPUI's `aria_active_descendant()` is honored only under the focused node, and a
    deferred layer (a popup) paints at the accessibility root, so a combobox's
    options could never be its active descendant.
  - `aria_active_descendant_of(&FocusHandle)` keeps the handle on the element; in
    prepaint, while that handle is focused, the element's node becomes the reported
    focus (`A11y::set_active_descendant_of_focused`), provided a focused node exists.
    Deferred layers prepaint after the main tree, so the focused trigger's node is
    already known.

- **R16 (native pickers), as built:**
  - `NativePickerRequest` carries the kind, the value, `min` and `max` as ISO text,
    whether seconds show, and the anchor in window coordinates. `PlatformWindow` gains
    `native_picker_supported` and `show_native_picker` (defaults: false and `None`).
  - Windows (`gpui_windows/src/native_picker.rs`): an owned `WS_POPUP` tool window
    below the anchor hosts `SysMonthCal32` for dates or `SysDateTimePick32` for times
    (`DTS_TIMEFORMAT`) and date-times (`DTS_UPDOWN`, the locale's short date and time
    formats). A month-calendar pick answers at once; Enter answers with the control's
    value; Escape or a deactivation without a change dismisses, and one after a change
    answers with it.
  - Web (`gpui_web/src/window.rs`): a transparent `<input>` of the kind (`step=1` with
    seconds) placed over the anchor, focused, then `showPicker()`; `change` answers,
    `cancel`, `blur` and Escape dismiss, and the IME mirror takes focus back.
  - macOS (`gpui_macos/src/native_picker.rs`): an `NSDatePicker` in a transient
    `NSPopover` below the anchor, in the user's locale: the graphical calendar for a
    date, the text field with a stepper for a time or a date and time (as Windows'
    date-time picker). It works in the Gregorian calendar at GMT, so ISO values map to
    its dates exactly. A click on another day of the month shown answers at once (the
    calendar's arrows, which move the value by a month, keep it open); Return answers
    with the value; Escape dismisses; any other close (a click outside, the window
    going) answers with the value after a change and dismisses without one. It opens
    from the window's executor, outside GPUI's update, since the popover takes key
    status from the window. The picker has no clear, so `Cleared` never comes.
  - Linux (`gpui_linux/src/linux/native_picker.rs`, the GTK side in
    `native_picker/toolkit.rs`), behind `gpui_linux`'s and `gpui_platform`'s
    `gtk-pickers` feature (GTK 4 through gtk4-rs 0.11, on glib 0.22 as gstreamer 0.25 is;
    building it needs `libgtk-4-dev`, a build without the feature needs nothing):
    - Widgets: a `GtkCalendar` for a date; vertical spin buttons for the hour, the minute
      and, with `seconds`, the second, on the locale's clock (12-hour when `LC_TIME`'s
      `T_FMT` has `%I`, `%l`, `%r` or `%p`, with an AM/PM spin button in the locale's
      words), for a time; both for a date and time. `min` and `max` bound the value: the
      opening value is clamped, a click on a day outside them is refused, and the
      calendar's arrows and the spin buttons stop at them.
    - Answers, as on Windows and macOS: a click on another day answers a date at once
      (the month and year arrows and the keyboard move it without answering; a date and
      time stays open for its time); Enter answers with the value (typed spin-button text
      counts); Escape dismisses; any other close (focus leaving the picker, the window
      manager's close, the GPUI window closing) answers with the value after a change and
      dismisses without one. No clear, so `Cleared` never comes.
    - Thread: GPUI's loop is calloop, so GTK runs on a thread of its own (`gpui-gtk-pickers`)
      that owns and runs GLib's default main context. It starts once, at the first
      `native_picker_supported` (the first window that asks waits up to 5 s for it); the
      thread then opens the window's display by name (GTK's default display when it is the
      same) and the answer is cached per display. Requests go to it over a channel and
      answers come back through each request's oneshot; a window's closing ends its open
      pickers. Without a display, or with GLib's default context owned by another thread,
      GTK doesn't start: `native_picker_supported` stays false and nothing panics. GTK
      doesn't set the process's locale (`gtk_disable_setlocale`); the picker thread alone
      takes the user's (`uselocale`), for the calendar's month names and first weekday.
    - X11: the picker is an undecorated GTK window, framed, made a
      `_NET_WM_WINDOW_TYPE_DIALOG` transient for the GPUI window (`WM_TRANSIENT_FOR` on its
      XID) through the picker thread's own x11rb connection, and placed below the anchor in
      root-window pixels (the GPUI window's `TranslateCoordinates` of the anchor), or
      above it when the monitor has no room below, kept on the monitor's width. GDK can't
      place a toplevel and writes `WM_NORMAL_HINTS` without a position, so the picker
      moves there as it is realized and again when the window manager maps it.
    - Wayland: a client can't place a toplevel, so the picker is a titled dialog the
      compositor places (usually centered on its parent). The GPUI window exports its
      toplevel with xdg-foreign (`zxdg_exporter_v2`, bound when the compositor has it,
      exported at the first `native_picker_supported` so the handle is in before a
      picker opens), and GDK makes the dialog its child
      (`gdk_wayland_toplevel_set_transient_for_exported`). Without the exporter, or
      the importer on GTK's side, it is a plain dialog: the platform's limit.
    - Tests (`native_picker::tests`, run in WSL 1 with no display): ISO values both ways
      and the ones refused, the clamp to `min` and `max`, the hour cycle of locale
      formats (en_US, ko_KR, de_DE, ja_JP, C) and the C locale's clock, the 12/24-hour
      conversion, the answer state machine on a fake picker (a day click, the arrows,
      refused days, Enter, Escape, a close with and without a change, a time's bounds,
      seconds, a date and time, one answer only, a dropped picker), the placement below or
      above the field, the display names, the thread with fake toolkits (requests out and
      answers back, a display asked once, a toolkit that can't start, a picker closed by
      its window), and the real GTK without a display (unsupported, no panic).
    - Only a desktop session can show: the GTK windows themselves, X11 window managers
      honoring the position (and whether the move after mapping shows), the picker taking
      focus as it opens (focus-stealing prevention), the close on a click outside, and on
      Wayland the compositor's xdg-foreign parenting and placement.
  - `ASTRYX_NATIVE_PICKER_OPEN=date` (`time`, `datetime`) opens one in the example
    once it has drawn, for screenshots.
  - The test platform is off by default; `set_native_pickers_supported`,
    `native_picker_request` and `simulate_native_picker` drive it.
  - Example: `crates/gpui/examples/astryx_native_picker.rs` (on Linux,
    `cargo run -p gpui --example astryx_native_picker --features gpui_platform/gtk-pickers`).

- **R17 (scroll chaining, overscroll containment and scrollbars), as built:**
  - `clamp_scroll_position` keeps each element's scroll range in a shared cell, so the
    wheel listener clamps there: when the offset moves, the element stops the event; when
    it cannot (an edge, or nothing to scroll), the event goes on to the ancestors, unless
    `Style::overscroll_contain` holds that axis and the element can scroll on it.
  - `elements/scrollbars.rs`: a bar per overflowing axis along the element's end and
    bottom edges (12 px, or 8 px thin), a thumb in proportion to the viewport (20 px at
    least), painted after the children. The bar's hitbox sits above the children and lets
    the wheel through. A press on the thumb drags it (window-wide until release); a press
    on the track pages by 87.5% of the viewport.
  - Presentation: `App::should_auto_hide_scrollbars`, read once. Auto-hiding bars show
    for a second after a scroll or pointer movement over the element and fade over
    300 ms, with animation frames only while they fade; otherwise they always show.
  - Default colors: a mid-gray thumb (more opaque while hovered or dragged) on a
    transparent track; `scrollbar_color` replaces both.
  - Example: `crates/gpui/examples/astryx_scrolling.rs`.
- **R18 (sticky positioning), as built:**
  - `Style::sticky` holds an optional offset per edge. In `Div::prepaint`, a sticky
    element's delta is computed against the current content mask (its scrollport, the
    nearest clip) and clamped to its parent's box, which every `Div` pushes onto
    `Window::sticky_containers` while its children prepaint. A top (left) offset wins over
    a bottom (right) one, as in CSS. The element's bounds and its children's offset move
    by the delta, and `paint` applies the same delta.
  - Paint order: each child reports during `request_layout` whether it is sticky; the
    parent prepaints and paints sticky children after the rest, so they draw and take the
    pointer above content scrolling under them.
  - Example: `crates/gpui/examples/astryx_sticky.rs`; unit test `div::sticky_tests`.

- **R2 (backdrop blur), as built:**
  - Scene: the `BackdropBlur` primitive (bounds, content mask, corner radii, `sigma` in device
    pixels, opacity, and a linear mask as a layer's). Its kind orders first, so what was
    painted behind it draws before it and the element's own background, painted after it,
    shares its draw order and draws on it; each blur is a `SceneBatch::BackdropBlurs` of its
    own (`batches()` leaves it out for renderers without the effect).
  - Style: `backdrop_blur(radius)`; `Style::paint` paints it before the background. An
    element with an offscreen layer of its own (a mask, a layer opacity, a filter) paints it
    just before the layer, with the layer's linear mask and opacity, so the blur reads what is
    behind the layer.
  - DirectX: at the batch, copies the blur's bounds from the target it is drawing into (the
    window's, or a layer's), blurs the copy with R3's two-pass Gaussian reading the edge's
    pixels beyond the region (R35 mirrors them instead), and draws it back through the layer
    composite with a rounded-rectangle coverage (`layer_corner_radii`), the content mask,
    the mask and the opacity. A pass that holds a blur skips the opaque pre-pass, so nothing
    in front of the blur is in it.
  - Metal and wgpu (`554f9bd`): at the batch the pass ends; a horizontal pass reads the region
    straight from the target (edge pixels repeated; mirrored since R35) into a pooled texture, a vertical pass
    finishes the blur, and a new pass loads the target and composites it through the layer
    composite with rounded-rectangle coverage, the mask and the opacity. A window frame whose
    drawable can't be read (Metal's framebuffer-only drawable, a wgpu surface or WebGL2
    canvas without copy usage) draws into a pooled texture first and is composited onto it.
    A scene with a blur skips the opaque pre-pass there too. A blur whose bounds miss its
    content mask, or whose opacity is zero, is skipped. The web's Canvas2D fallback draws
    none.
  - Coverage rounds by the element's own bounds (`layer_rounded_bounds` on DirectX), so a
    blur cut by its target keeps the cut edge square.
  - Tests: `scene::tests::a_backdrop_blur_draws_between_what_is_behind_and_what_is_in_front`;
    `gpui_platform::windows_headless_tests` (`blurs_what_is_behind_an_element`,
    `a_masked_backdrop_blur_fades_with_its_mask`,
    `a_blur_cut_by_the_window_rounds_only_its_own_corners`) and
    `backdrop_blur_headless_tests` (macOS, Linux); `gpui_apple`'s and `gpui_wgpu`'s
    layer tests (a rounded panel, a masked fade, a blur inside a layer).
- **R3 (offscreen layers), as built:**
  - Scene: `push_offscreen`/`pop_offscreen` build a layer's content as a scene of its
    own (nested layers live in their parent's content), composited through a
    `LayerComposite` primitive in the draw order. A layer's texture covers its painted
    area plus a 2 px border and room for the blur, within the viewport;
    `push_offscreen_mask` paints an element mask; `insert_layer_snapshot` composites
    kept content again. `batches_with_layers()` gives the composites among the batches.
  - Window: `with_offscreen_layer`, `with_layer_mask`, `paint_layer_snapshot`,
    `supports_offscreen_layers`; styles `rotate`, `layer_opacity`, `filter_blur`,
    `filter_brightness`, `filter_grayscale`, `mask_linear`, `mask`, `retain_layer`. Hit
    testing maps through rotated and scaled layers; text in a layer has no subpixel
    antialiasing. Without `supports_offscreen_layers` (or with
    `GPUI_DISABLE_OFFSCREEN_LAYERS`), the subtree is painted directly.
  - Renderers: each layer is drawn into a pooled texture with its own depth buffer
    before the pass that composites it, through a target origin every shader subtracts
    from positions and adds back to fragment coordinates; a composite pipeline samples
    it with the filters, mask, clip and transform, blending premultiplied colors; blur is
    a two-pass separable Gaussian through a scratch texture. Textures are pooled by size
    (multiples of 64 px) and dropped after 120 unused frames.
    - DirectX and wgpu (`598e0ca`): a submission per layer pass.
    - Metal (`ee135b6`, `gpui_apple`): every pass is an encoder on the frame's one
      command buffer, run in encoding order; the origin is a new global slot
      (`GlobalInputIndex::Origin`, the primitives' slots one up), the uniforms are
      `LayerUniforms` (exported to the shader header with cbindgen), the depth buffers
      are memoryless on Apple GPUs. `MacWindow::supports_offscreen_layers` is true.
  - Tests: `scene` unit tests; the same pixel cases on each renderer's headless path
    (`wgpu_renderer::layer_tests` on Linux and Windows, `metal_renderer::layer_tests`
    on macOS, run by this repo's macOS CI job), plus a layer away from the corner.
  - Example: `cargo run -p gpui --example astryx_layers` (`GPUI_DISABLE_OFFSCREEN_LAYERS=1`
    shows the fallback).
- **R35 (backdrop filters as Chromium draws them), as built:**
  - Scene: `BackdropBlur` gains `brightness`, `contrast` and `saturation` (1 for none) and
    `is_identity()`; one with no blur but a color change draws too (a copy, recolored).
    `BackdropBlurPlan::new(sigma)`, which every renderer follows: up to
    `BACKDROP_BLUR_MAX_SIGMA` (4 device pixels, Skia's `kMaxSigma`) the blur is exact; above
    it the copy is halved (`halvings`, at most 8) until the reduced `sigma` is at most 4,
    and the first halving adds a border of `padding` = (⌈3σ'⌉ + 4) · 2^halvings
    full-resolution pixels on each side, read mirrored, so the reduced copy already holds
    what the blur reads beyond the region (mirrored once at full resolution, as Skia applies
    the tile mode before it rescales, rather than at each reduced edge, which misplaces the
    mirror by up to a pixel).
  - Style: `backdrop_brightness`, `backdrop_contrast` and `backdrop_saturate` next to
    `backdrop_blur`; `Style::backdrop_filter()` gathers the four into a `BackdropFilter`
    (blur, then brightness, contrast and saturate, Tailwind's order; upstream uses only
    `blur() saturate()`), painted by `Window::paint_backdrop_filter` (`paint_backdrop_blur`
    is the blur alone). Negative amounts become 0. An element with a layer of its own paints
    the whole filter before the layer, masked and faded as before.
  - Shaders, alike in `shaders.hlsl`, `shaders.wgsl` and `shaders.metal`: the blur pass's
    backdrop mode `blur_mirror` (it replaces `blur_clamp`) folds a position into the region
    with period twice its size (`layer_mirror`) and keeps it half a pixel inside, so pixel
    centers and the edges between pixels land exactly on their mirror images and the paired
    bilinear taps stay exact. R3's layer blur still reads transparency outside. A pass reads
    its source at `position * blur_scale - padding`: scale 2 halves (one bilinear read is a
    2 by 2 block's average), `padding` is the first halving's border, and a standard
    deviation of 0 is a copy or a halving. The composite reads its texture at
    `(position - region + padding) / texture_size` (a reduced copy passes its texture's size
    times the scale, so the sampler's linear filtering upsamples it), applies `contrast()`
    about middle gray on premultiplied colors after brightness, and the Filter Effects
    saturate matrix (`mix(luminance, color, s)`, weights 0.213, 0.715, 0.072) after
    grayscale, each clamped to [0, alpha] and skipped at 1, so layers composite as before.
  - DirectX: `blur_backdrop` halves the copied region through pooled textures (a
    `BlurPass` describes each pass), then blurs the reduced copy in place;
    `composite_backdrop` draws it back.
  - wgpu and Metal: the first pass reads the target's region directly (a halving, the
    horizontal blur, or with no blur a copy); later halvings and the blur's passes go through
    pooled textures, all encoded in order. Metal's `blur_pass` takes the destination's size,
    which a halving's differs from its source's.
  - Cost: a 16 px blur over a 400 by 64 px region reads about 0.2 million texels before the
    composite instead of 2.5 million (49 taps a pass become 13, on a sixteenth of the padded
    area); 32 device px at scale 2, about 67 times fewer. Detail finer than a halved pixel at
    the mirrored edge is the worst case (1 px stripes: up to 12 levels at σ 4.5, 4 at σ 16);
    steps, lines and wider stripes stayed within about 2 levels of the exact Gaussian in a
    simulation of the passes.
  - Tests: `scene::tests::a_large_backdrop_blur_halves_its_copy` (the plan);
    `gpui_platform::backdrop_filter_headless_tests` through elements' styles (DirectX on
    Windows, Metal's and wgpu's headless renderers on macOS and Linux) and the same cases as
    scenes in `wgpu_renderer::layer_tests` and `metal_renderer::layer_tests`:
    `a_backdrop_blur_mirrors_the_pixels_at_its_edges` (a 1 px black line at the region's
    left edge, white after it, red outside: every pixel within 3 levels of the mirrored
    Gaussian, about 205 at the edge where repeating the edge pixel gives 115, and no red),
    `a_large_backdrop_blur_stays_close_to_the_exact_gaussian` (σ 16, halved twice: three
    rows within 4 levels of the exact mirrored Gaussian, with a white band at the mirrored
    edge) and the color case (rgb(160, 120, 100): `saturate(0)` gives its luminance, 127
    gray; `saturate(1.8)` gives (186, 114, 78), also after a 16 px blur and under a mask's
    layer; `brightness(0.5)`, `contrast(0.5)`). The R2 pixel tests pass unchanged (only
    comments now say mirrored); no tolerance was loosened. `cargo test -p gpui_wgpu --lib`
    needs `--features test-support`: with only `bench-support`, `gpui`'s test platform
    doesn't compile. The Metal shader compiled and `metal_renderer::layer_tests` (33, with
    R35's) passed in CI's macOS job, run 46322725125 (2026-11-29).
  - Not run here: Metal's shader is compiled and its tests run only on a Mac (CI's macOS
    job); on Windows `cargo check` and `cargo clippy -p gpui_apple --target
    aarch64-apple-darwin` pass with a placeholder `shaders.metallib`.
- **R25 (forced colors), as built:**
  - `crates/gpui/src/forced_colors.rs`: `SystemColor` (CSS's 19 system colors), `ForcedColors`
    (a palette), `ForcedColorRole` (a native element's UA forced colors: Canvas, Button,
    Field, Select, Link, Highlight, Mark, Placeholder, FocusVisible and their hovered and
    disabled forms), `ForcedColorAdjust` (auto, none, preserve-parent-color) and the
    resolution, after Chromium's `StyleAdjuster::AdjustForForcedColorsMode`,
    `ComputedStyle::ShouldForceColor` and the `-internal-forced-*` longhands.
  - Window: the palette (the window's own or the app's), a per-element scope pushed in
    prepaint and paint (captured by deferred draws), and the remap in `paint_quad`,
    `paint_path`, `paint_glyph`, `paint_svg` and text decorations; shadows drop. Custom
    painting reads `Window::forced_color(property, color)`. A cached view's key includes the
    scope and direction it inherits.
  - Scrollbars draw Chromium's Fluent forced-colors bars (a ButtonText thumb on a
    ButtonFace track), and run on the left under `text_direction(Rtl)`.
  - GPUI has no cascade: a glyph run in another color than the one inherited counts as
    authored; a `canvas` paints as part of its nearest styled element; one border color
    per element; emoji keep their color glyphs.
  - `WindowOptions::offscreen` (Windows, `50dc966`): the window opens off every display as a
    tool window that is never activated, so it can be drawn and captured with PrintWindow
    without appearing on screen or taking focus; the gallery's `GALLERY_HEADLESS` uses it.
  - Tests: `forced_colors::tests` (resolution and through a window). Example:
    `cargo run -p gpui --example astryx_forced_colors` (`ASTRYX_FORCED_COLORS=off|night-sky|desert`,
    `ASTRYX_RTL=1`).
- **R26 (headless rendering and input), as built:**
  - `gpui_windows`: `DirectXResources` keeps an optional swap chain; without one it draws into a
    `RENDER_TARGET_FORMAT` texture (`create_offscreen_render_target`), `present` does nothing,
    and resizing and device-loss recovery rebuild that texture. `DirectXRenderer::new_headless`
    and `DirectXHeadlessRenderer` (`PlatformHeadlessRenderer`) behind `test-support`, with
    `headless_text_system()` (DirectWrite on its own).
  - `gpui_platform`: `current_headless_renderer()` returns it on Windows;
    `headless_text_system()` gives each platform's text system for a headless context.
  - `TestWindow` keeps the accessibility adapter's callbacks and last tree
    (`simulate_a11y_activation`, `simulate_a11y_action`, `last_a11y_update`).
  - `HeadlessAppContext`: `simulate_scheduled_frame`, `simulate_event`, `simulate_keystrokes`,
    `simulate_input`, `simulate_window_resize`, `activate_accessibility`,
    `accessibility_tree`, `simulate_accessibility_action`, `debug_bounds`,
    `all_debug_bounds`.
  - Tests: `gpui_platform::windows_headless_tests` (a scene rendered with no window, pixel
    checked; an element found by its accessible name and debug selector, clicked through the
    platform's input path, and the next frame read back).
  - On macOS, `headless_text_system()` makes Core Text's text system on its own
    (`gpui_macos::headless_text_system`), so a headless context opens off the main thread, as
    `cargo test` runs it.
  - The painted element tree (`painted.rs`, `test-support`): with
    `Window::set_record_painted_elements(true)`, each frame records, in paint order, every
    styled element at the point it paints its children (`Interactivity::paint`), with
    `TextLayout::paint`'s text and images' and SVGs' sources, into `Frame::painted_elements`;
    `Window::painted_elements` reads the last frame's. A `PaintedElement` carries its parent,
    kind, id path, debug selector, declared role and `aria_label`, bounds and visible bounds,
    opacity (with its ancestors') and its own, fill and border as painted (forced colors
    applied), border widths, radii, shadows, blurs, text, text color and style, and hover,
    press and focus. Views reused from a cached frame record only when redrawn, so a tool
    refreshes before the frame it reads. Test: `painted::tests`.
- **R27 (layout direction), as built:**
  - `Window::request_layout` resolves each node's direction: its own `text_direction`, else
    the nearest one an ancestor set while layout is requested (`Interactivity::request_layout`
    pushes it for its children), else, for an element laid out while it prepaints (a list's
    item, a deferred draw, a cached view's content), the direction it inherits there (R25).
  - `taffy.rs`: the direction is part of the layout style (so a change converts again) and
    becomes taffy's `direction` for `Block`, `InlineBlock` and column `Flex`/`InlineFlex`
    nodes only. Rows stay left to right because Rustryx reverses them itself
    (`flex_row_logical`), and grids because Rustryx places their columns itself. A box
    that scrolls sideways (`overflow_x_scroll`) stays left to right too: a browser
    scrolls to content overflowing on the left, but GPUI scrolls only towards content
    past the right edge (`6dae1af`).
    Margins and insets stay physical, as in CSS; an absolutely positioned child without
    horizontal insets takes its static position from the right.
  - `elements/text.rs`: a text measure records whether it lays out right to left;
    `Truncate` then cuts a single line from the start (`TruncateFrom::Start`); a paragraph
    clamped to more lines keeps its first lines, as Chrome does.
  - Tests: `elements::direction_tests` (columns, blocks, inheritance, padding, `items_end`,
    centered and stretched children, physical margins, rows, absolute insets, truncation).

- **R28 to R34, as built (M20):**
  - R28 (`text_system.rs`): `resolve_font_uncached` tries the requested family, then the
    fallback stack, then every family `all_font_names` lists, sorted, with the request's
    weight and style; the result is cached as a fallback. Test:
    `font_resolution_tests::a_stack_with_no_available_family_resolves_to_any_family_there_is`.
  - R29 (`app/test_context.rs`): the test window's accessibility adapter callbacks (R26) are
    reachable from `TestAppContext` and `VisualTestContext`. Test:
    `accessibility_tests::a_test_window_reports_its_accessibility_tree`.
  - R30 (`window.rs`, `elements/div.rs`): each frame records, in paint order, the bounds of
    every element that tracks a focus handle (`Frame::focus_bounds`); `reuse_paint` copies a
    cached view's records. Test: `focus_bounds_tests`.
  - R31 (`window/a11y.rs`, `elements/div.rs`): R15's pending `aria-controls` relations
    became relations of three kinds, resolved by name when the frame's tree is finished
    (unknown names skipped); `aria_live` and `aria_atomic` write AccessKit's live
    properties. Test: `accessibility_tests::relations_by_name_and_live_regions_reach_the_tree`.
  - R32 (`window.rs`, `elements/div.rs`): an element with a focus handle and click
    listeners records them with its bounds each frame (`Frame::programmatic_clicks`, copied
    for cached views); `Window::click` runs the last frame's listeners with a keyboard
    click. Test: `programmatic_click_tests`.
  - R33 (`elements/svg.rs`): `cubic_bezier` solves the curve's parameter for the progress by
    Newton's method with a bisection fallback, then reads its y. `Easing` keeps `Eq` by
    comparing the control points' bits. Test: `cubic_bezier_tests` (against an independent
    bisection, to 1e-4).
  - R34 (`style.rs`, `styled.rs`, `elements/text.rs`, `taffy.rs`, `text_system/line.rs`; Zed's
    `editor` and `markdown` crates match the new variants): `TextAlign::resolve(rtl)` maps
    `Start`/`End` to `Left`/`Right`; text resolves it by its layout direction at paint and
    inline line boxes by their container's `text_direction`. Test: `text_align_tests`.
  - R36 (`app.rs`, `window.rs`, `elements/div.rs`): the app's `keyboard_hides_hover` cell is
    shared with each window it opens; `HitboxId::is_hovered` and the tooltip hover check
    hide hover after a key press only while it is set. Test: `keyboard_hover_tests`.
  - R37 (`window.rs`, `elements/div.rs`, `elements/scrollbars.rs`): `Window::dispatch_event`
    keeps the gesture a scroll event belongs to (`track_scroll_gesture`: a new one on
    `Started` or after a pause), and a scroller's listener takes it only while no other
    scroller holds it; the first that moves latches it by its offset cell, then keeps it
    under the pointer or not and stops it at its edge. R17's chaining applies between
    gestures. Tests: `a_gesture_stays_with_the_box_it_started_in`,
    `the_latched_box_follows_its_gesture_off_it`, `a_gesture_ends_after_a_pause` (R17's
    tests send each turn as a gesture of its own).
  - R30 addition (`window.rs`): `Window::focus_handles_within(bounds, cx)`, the focus
    handles of the elements painted inside a box last frame, in document order, for a
    grid cell that presses its first focusable control as upstream's `querySelector`
    does. Test: `focus_handles_within_tests`.
  - R38 (`style.rs`, `styled.rs`, `window.rs`, `text_system.rs`, `text_system/line_layout.rs`,
    `text_system/line_wrapper.rs`, `elements/text.rs`; every `TextRun` literal in Zed's
    `editor`, `terminal_view`, `vim` and `call_hierarchy`, `gpui_platform`'s bench and two
    examples takes the field): `TextStyle::letter_spacing` is a `DefiniteLength`, a fraction
    being an `em`; `Window::text_style` resolves it to pixels at the refinement that declares
    it, as CSS computes the property, and `TextRun::letter_spacing` carries the pixels.
    `WindowTextSystem` turns the runs into `LetterSpacingRun`s, part of the line layout
    cache key (none when every run is zero, so unspaced text keeps its key and its path), and
    `apply_letter_spacing` moves each glyph right by the spacing of the clusters visually
    before it and widens the line by all of it; a cluster with no glyph of its own (inside a
    ligature) spaces after the glyph before it. A spaced run resolves its font through
    `Font::without_optional_ligatures` (Chromium's `font_features.cc`), and
    `LineWrapper::set_letter_spacing` adds the spacing to each character's width, so
    `text_ellipsis` truncates by the spaced width. Test: `letter_spacing_tests` (positions
    and widths, clusters, invisible and cursive characters, right to left, ligatures,
    wrapping, hit testing, the cache, the ligature features, `em` resolution and measurement
    in a window, underlines, truncation).
  - R18 addition (`style.rs`, `styled.rs`, `window.rs`, `elements/div.rs`):
    `Style::sticky_containment` is `StickyContainment::Always`, the default, or
    `WhenScrollable`. A `WhenScrollable` element that clips, and whose content fits this
    frame (`Interactivity::overflows`, from the layout's content size and padding, read
    before its mask is pushed), still pushes its mask, as ScrollableArea's FR6 asks
    (`overflow: clip` while fitting), but records the scrollport outside it in
    `Window::sticky_ports` with the content mask stack's depth. `Window::sticky_scrollport`,
    which `sticky_delta` now reads, returns that port until another clip is pushed. The first
    frame whose content overflows bounds its sticky descendants again, and no frame draws
    unclipped. Test: `sticky_containment_tests`.

- **R39 and R40, as built (M22; one commit, `5945275`, as their hunks share the test platform and the Linux clients):**
  - R39 (`platform.rs`, `platform/test/platform.rs`, `app/test_context.rs`,
    `gpui_macros/src/styles.rs`; `gpui_windows/src/util.rs`, `gpui_macos/src/window.rs`,
    `gpui_linux`'s `platform.rs`, `wayland.rs`, `wayland/client.rs` and `x11/client.rs`,
    `gpui_web/src/platform.rs`): `CursorStyle::None`, the last style, goes through GPUI's
    usual cursor requests, so the window resolves it by hitbox on each mouse event and each
    frame (`reset_cursor_style`): a descendant's own cursor wins over it, the pointer shows
    again off it, and a frame drawn while the pointer rests applies it. Windows'
    `load_cursor` returns no handle, which the window's `current_cursor` already sets as
    `SetCursor(NULL)`. macOS's `native_cursor` gives the view's cursor rect a transparent
    1 by 1 `NSCursor`, made once on the main thread (`[NSCursor hide]` would hide the
    pointer over other apps too). X11's `get_cursor_icon` returns the invisible cursor that
    `hide_cursor_until_mouse_moves` makes. Wayland sends `wl_pointer.set_cursor` with no
    surface from `set_cursor_style` and on pointer enter, and the restore after typing's hide
    leaves it hidden. The web maps it to `none`. `is_cursor_visible` still reports only
    typing's hide. Tests: `hidden_pointer_tests` (over the element, over a child with its
    own cursor, off it, and redraws with the pointer at rest), `gpui_windows`'s
    `a_hidden_pointer_loads_no_cursor`, `gpui_linux`'s
    `only_a_hidden_pointer_has_no_cursor_icon`.
  - R40 (`platform.rs`, `app.rs`, `platform/test/platform.rs`, `app/test_context.rs`;
    `gpui_windows`'s `clipboard.rs` and `platform.rs`, `gpui_macos`'s `pasteboard.rs` and
    `platform.rs`, `gpui_linux`'s `platform.rs`, `display_connection.rs`, `x11/client.rs`
    and `wayland/client.rs`, `gpui_web/src/platform.rs`): `Platform::write_to_clipboard_async`
    is named after Zed's `read_from_clipboard_async`, async because the browser's write is a
    promise; native platforms return a ready task, and the default writes and reports
    success. `ClipboardWriteError` is `Unavailable`, `Denied(String)`, `UnsupportedContent`
    or `Failed(String)`. Windows' `try_write_to_clipboard` returns `OpenClipboard`'s,
    `EmptyClipboard`'s, `GlobalAlloc`'s and `SetClipboardData`'s errors, which
    `write_to_clipboard` logs as before. macOS's `Pasteboard::try_write` reports a `NO` from
    `setData:forType:` (this pasteboard writes through it, not `writeObjects:`), file paths
    as `UnsupportedContent` and a missing pasteboard as `Unavailable`. X11 reports the
    write's error, then reads the CLIPBOARD owner back with `GetSelectionOwner`, since
    `SetSelectionOwner` has no reply (ICCCM 2.1); the plain write skips that round trip.
    Wayland: no data device is `Unavailable`, no focused window or no input serial is
    `Denied`, and a selection request sent is a write, since the compositor does not answer;
    headless Linux is `Unavailable`. The web: no text is `UnsupportedContent`, no
    `navigator.clipboard` is `Unavailable`, and `writeText`'s rejection is `Denied` for
    `NotAllowedError` and `SecurityError`, otherwise `Failed`.
    `TestAppContext::set_clipboard_write_error` makes every write fail until it is cleared,
    leaving the clipboard as it was. Tests: `clipboard_write_tests` (a write, a refusal that
    changes nothing, recovery), `gpui_windows`'s `a_reported_clipboard_write_succeeds` and
    `a_reported_clipboard_write_fails_while_another_thread_holds_the_clipboard` (a
    message-only window holds it open), `gpui_macos`'s
    `a_reported_write_says_what_the_pasteboard_took` (type-checked on Windows; it runs on a
    Mac), `gpui_linux`'s `a_headless_clipboard_write_reports_that_there_is_no_clipboard`.
  - R18 addition (`elements/div.rs`, `06fdada`, narrowed in `1e46b5a`): a scroller (overflow
    scroll on an axis) pushes its own box, in window coordinates and not cut down by the
    clips around it, as its sticky descendants' scrollport, as a CSS scroll container's
    padding box is; a sticky element in a scroller scrolled partly out of the page stays in
    that scroller. A clip that does not scroll (`overflow_hidden`, which stands for CSS's
    `clip` as often as `hidden`) passes the clip around it on, as before. Test:
    `a_scroller_contains_its_sticky_header_by_default`.
  - R39 addition (`platform/test/window.rs`, `db64d21`): a simulated pointer move hovers a
    test window and a simulated exit unhovers it, through the window's hover callback as
    the platforms report it, so a test reads the cursor a real window would show.
- **R41 (text content), as built (`2d9e49c`, on the fork's `1e46b5a`):**
  - Recording (`text_content.rs`, `window.rs`, `element.rs`, `elements/div.rs`,
    `elements/text.rs`): `TextLayout::paint` (every `&str`, `SharedString`, `Text`, `StyledText`
    and `InteractiveText`) and `TextLayout::paint_foreground` record the element's whole source
    text, a `SharedString` clone, with its bounds in `Frame::text`. `Drawable::paint` opens a
    span for each element with an id over the runs painted while it paints, keyed by its global
    id's hash (also its AccessKit node id); `Interactivity::paint` lets the span be found by the
    element's `aria_id` name and tracked focus handle, and gives a focus-tracking element without
    an id a span of its own. `reuse_paint` copies a cached view's runs, spans and names with their
    indices moved. It is always on: a vector push of a few dozen bytes per text element and per
    element with an id, into vectors cleared and reused every frame.
  - Joins, as `innerText` as far as GPUI's model allows: GPUI has no anonymous inline text, so
    each text element is a box (a block, or a flex or grid item, which CSS blockifies) and two
    text elements' text is separated by a line break; one element's text keeps its own hard line
    breaks and spaces, and soft wraps, truncation and line clamps don't change it. The paragraph
    role sets its text apart by two line breaks (`<p>`); in a row (`Row`, `LayoutTableRow`) each
    cell after the first (`Cell`, `GridCell`, `ColumnHeader`, `RowHeader`, `LayoutTableCell`)
    starts with a tab. Where breaks meet the strongest applies (a tab, two line breaks, one) and
    none lead or trail. What isn't painted (`hidden()`, `invisible()`, a list's rows out of view)
    is absent; clipped, scrolled-away and transparent text is there, as in a browser. A deferred
    draw paints after the tree, so a popover's text is not its trigger's, as with a portal.
  - Reading: `Window::text_content(&GlobalElementId)` (a custom element has its id in `paint`),
    `Window::text_content_by_aria_id(name)` (`getElementById(name).innerText`) and
    `FocusHandle::text_content(window)` return the last frame's text, `None` when nothing by that
    key painted and an empty string when it painted no text. `Window::record_text_content(text,
    bounds)` is for an element that paints shaped lines itself; Rustryx's inline flow
    (`text/inline.rs`, a link's words from inside its stand-in) and the rich-text paragraph
    call it (M21; a text field holds its text as its own node's value).
  - `aria_hidden(bool)` (`InteractiveElement`; `Element::is_aria_hidden`, forwarded by `Div` and
    `Stateful`): `aria-hidden="true"`. The subtree leaves the accessibility tree (a depth counter
    beside R20's `inert_depth`) and its text, and inert text, is marked hidden: no name or text
    node reads it, while `text_content` keeps it, as `innerText` does. It keeps its pointer and
    tab stops.
  - Accessibility (`window/a11y/text.rs`, run by `A11y::end_frame` after R15's and R31's
    relations resolve, only while a screen reader is attached), on the tree as built, then set:
    a node with no label that others label takes their text, each target read by its own label,
    else its contents, else its value, joined by spaces (accname 2B; AccessKit's consumer reads
    only a target's label, or a `Label` target's value); a node with no description that others
    describe takes theirs the same way (AccessKit doesn't follow `described_by` at all); a node
    with no label whose role takes its name from its contents takes the text inside it,
    whitespace collapsed, a descendant node's own label standing in for that node's text and
    hidden text skipped (accname 2C, 2F); a `Label` with neither label nor value takes its text
    as its value. The roles named from contents: `Button`, `DefaultButton`, `CheckBox`,
    `RadioButton`, `Switch`, `Link`, `MenuItem`, `MenuItemCheckBox`, `MenuItemRadio`,
    `ListBoxOption`, `MenuListOption`, `Tab`, `TreeItem`, `Tooltip`, `Cell`, `GridCell`,
    `ColumnHeader`, `RowHeader`, `Row`, `Heading`, `DisclosureTriangle`, `Comment` and DPUB's
    link roles.
  - Text nodes: each text element painted where no node holds its text becomes a `Label` node
    with the text as its value and its bounds, a child of the nearest node it painted inside
    (else the window's), placed among that node's children in paint order. Nodes whose children
    are presentational (buttons, checkboxes, radios, switches, tabs, options, checkable menu
    items, images, meters, progress bars, scrollbars, separators, sliders, spin buttons, math)
    and nodes that hold their text (a `Label` with a value, text fields, terminals) take none,
    nor do anything inside them, blank text or hidden text. A text node's id hashes the nearest
    element with an id it painted inside and its place among that element's text, so it keeps
    its id while that element's text keeps its order. Why nodes rather than names alone:
    AccessKit's adapters announce live regions per node (UIA's `LiveRegionChanged` for a named
    node added or renamed, macOS for a node with a value, AT-SPI by name), so a log's text
    reaches a screen reader only as nodes, and a browser exposes every text node. One node per
    text element, as a browser has one static text per text node; merging a block's texts would
    read them as one object. Cost, measured on a page of 50 groups, each with a button and 20
    lines: 1,101 nodes, 1,000 of them text nodes, where there were 101; in a debug build a frame
    took 61.2 ms with a screen reader attached and 57.6 ms without (the whole tree, R41's pass
    included).
  - Limits: R5's inline-level boxes are boxes too, so their texts are separated by a line break
    where a browser joins inline boxes on one line (names collapse breaks into spaces, so names
    read the same). Accname reads `aria-labelledby` before `aria-label`; AccessKit and this pass
    keep an explicit label first, as explicit names never change. An embedded control's value
    (accname 2E) is not read into a name. A deferred draw doesn't inherit inert or
    `aria_hidden` from where it was deferred (as R20). Until R15's addition (below), a cached
    view whose prepaint a frame reused added no accessibility nodes that frame (GPUI's:
    `prepaint_view` replays `reuse_prepaint`, which built no nodes), so its text attached to the
    nearest node outside it.
  - Tests: `text_content::tests`: `text_content_joins_an_elements_text_as_inner_text` (line
    breaks, a paragraph, a table's tabs, truncation, hidden content, a deferred draw, by name, by
    focus handle and by global id with `record_text_content`), `a_reused_view_keeps_its_text`,
    `names_come_from_contents` (explicit names untouched, a descendant's label, hidden text, no
    text nodes in a button), `relations_read_their_targets_text` (labelled-by and described-by
    text, explicit label and description untouched), `static_text_becomes_text_nodes` (order
    among children, the window's text, inert and blank text, stable ids). R31's
    `relations_by_name_and_live_regions_reach_the_tree` now finds its nodes by role too, since
    its dialog is named by its title.
- **R15 addition: cached views keep their accessibility nodes, as built (`ee002bc`, on
  the fork's `2d9e49c`):**
  - The bug: GPUI builds the tree in prepaint (`Drawable::prepaint` pushes each node,
    `Interactivity::prepaint` registers focus handles, names and relations) and registers action
    listeners in paint, but a cached view (`AnyView::cached`) whose cache key holds copies the
    last frame's prepaint and paint (`reuse_prepaint`, `reuse_paint`) and runs neither. On every
    frame where something else in the window redrew, the view's nodes, R15's and R31's relations
    into and out of it, its focus and its action listeners left the tree, and R41's pass hung its
    text nodes on the nearest node outside it: a screen reader lost part of the window.
  - Recording (`window/a11y.rs`): while a screen reader is attached, the builder records each
    call prepaint makes, in order (`A11yRecord`): a node opened; a node closed, as it was
    finished (its children and a synthetic children callback's changes included); a synthetic
    leaf; the bounds the `Click` action uses; the focus handle a node tracks; active descendant
    claims (R13's `aria_active_descendant_of` now records its owner's handle whether or not it
    is focused, so the claim can be worked out again); names; relations. The records and the
    action listeners are double-buffered as the frame is (`previous_records`,
    `previous_action_listeners`, swapped in `begin_frame` and released in `end_frame`), and
    `PrepaintStateIndex` and `PaintIndex` hold where they stand, as for R30's and R32's records.
  - Reuse (`window.rs`, `view.rs`): `reuse_prepaint` replays the view's range of the last
    frame's records under the node that is current now. Each node is pushed as a stand-in, so
    its parent outside the view lists it in paint order, and replaced by its finished copy when
    it closes; focus and active descendants are set again from the window's focus; the replay is
    recorded for the next frame. Relations, names from contents and text nodes are resolved when
    the tree is finished, as for any node, so a relation from outside into the view resolves and
    one out of it reads the text as it is now. `reuse_paint` moves the view's action listeners
    over. A node whose id another node took this frame is skipped with its subtree, as a fresh
    prepaint skips it, and a range that ends inside a node closes it. A view drawn while no
    screen reader was attached recorded nothing, so its cache key holds whether one was
    (`a11y_active`) and the first frame with one draws it again (attaching one refreshes the
    window anyway).
  - Action listeners are kept in paint order rather than in a map; `handle_a11y_action` runs
    each one registered for the node and action, as before. `Window::on_a11y_action` ignores a
    listener while no screen reader is attached: nothing can request an action then, and before
    this they piled up frame after frame until one was.
  - Cost, while a screen reader is attached: one more copy of each node per frame (the record)
    and a few small records per element with a node; nothing without one.
  - Tests: `accessibility_tests::a_reused_view_keeps_its_accessibility_nodes` (a cached panel
    after siblings that redraw: the tree on the frame that reuses the panel equals the frame
    that painted it, `text_content` too; a toggle outside controls the panel and is labelled by
    its heading; the panel is described by a hint outside, which then changes; the panel's text
    node, a popup it defers, focus inside it, an option inside it that is the active descendant
    of a combobox outside, and an `Increment` listener, each on reusing frames),
    `window::a11y::tests::a_replayed_range_rebuilds_its_nodes_under_the_current_node` (a range
    replayed under another parent, twice: the nodes as built, focus by handle, bounds).
- **R42 (scroll snap) and R43 (smooth scrolling), as built (M20; `9cae299`):**
  - Style (`style.rs`, `styled.rs`): `scroll_snap_axis` (`ScrollSnapAxis::{None, X, Y,
    Both}`), `scroll_snap_strictness` (`Proximity` by default, `Mandatory`),
    `scroll_snap_align` (`ScrollSnapAlign { block, inline }` of `SnapAlign::{None, Start,
    Center, End}`), `scroll_snap_stop` (`Normal`, `Always`), `scroll_padding` (percentages of
    the scrollport), `scroll_margin` and `scroll_behavior` (`ScrollBehavior::{Auto, Instant,
    Smooth}`), with Tailwind-style methods (`snap_x`, `snap_mandatory`, `snap_start`,
    `snap_always`, `scroll_padding_x`, `scroll_smooth`, …).
  - Selection (`elements/scroll_snap.rs`): a port of `SnapContainerData::FindSnapPosition` and
    its helpers (closest valid area, areas larger than the snapport covering it and dodging
    the areas that intrude, the `scroll-snap-stop: always` search, the mandatory search
    without direction when nothing lies ahead, mutual visibility on both axes, an aligned
    descendant over its ancestor, alternatives aligned on both axes, the last targets first
    after layout) with the strategies `EndPosition`, `Direction`, `Displacement`, `PageScroll`
    and `TargetElement`; Blink's proximity of a third of the snapport; `ScrollUtils`' page
    steps (87.5%, at most 40 px of overlap on macOS). Left out: `scroll-snap-type: pair`, the
    logical `block`/`inline` axis values, the browser controls' snapport adjustment, `:target`
    and the snap events.
  - Collection (`elements/div.rs`, `window.rs`): `Interactivity::prepaint` pushes a
    `SnapFrame` for each element with an `overflow_*_scroll` offset, so the nearest scroller
    owns the snap areas inside it, as CSS's nearest scroll container does (one that doesn't
    snap still keeps them from the scrollers around it; `overflow_hidden` is not one, as R18
    reads it as `clip`). An element with `scroll_snap_align` records its box, grown by
    `scroll_margin`, in its scroller's content coordinates (snapped to device pixels as
    children's offsets are), its global id's hash as its identity (else its place in tree
    order), its nearest snap area ancestor, and whether a focused element prepainted inside
    it. After the children, the container (snapport: the padding box less `scroll_padding`;
    its largest scroll position) replaces the last frame's, keeping the areas it was snapped
    to. In a right-to-left scroller `start` and `end` trade places on the horizontal axis, as
    Chromium resolves them physically; R27 still keeps such a scroller's offsets starting at
    its left.
  - When it snaps:
    - A gesture's end: each precise scroll event the scroller takes re-arms a 100 ms task
      (R37's pause; `ScrollGesture` gained a serial); when it runs with no finger down,
      `SnapAtScrollEnd`: `EndPosition` on the axes the gesture moved, animated as cc animates
      it (`MouseWheelScrollAnimationCreate`: `ease-in-out`, 12 frames at 60 Hz up to 120 px,
      down to 6 from 480 px).
    - Momentum: events after the gesture's `Ended` (macOS's momentum, GPUI's touch fling) are
      inertial; from the second, the decay between deltas predicts where it would rest
      (`kSnapFlingDecayPrediction`) and a `Displacement` search picks the snap position. A
      fast fling toward the first or last one, or one inside an area larger than the snapport,
      runs on held inside its range (`kConstrainedNativeFling`); otherwise `SnapFlingCurve` (a
      0.92 decay each 16 ms frame) takes over and the rest of the momentum, its `Ended` too,
      is dropped.
    - A wheel's notch (`ScrollDelta::Lines`) on a snapping axis: `Direction` from where the
      notch lands (the running notch animation's target plus this notch), animated with the
      same `ease-in-out` and retargeted by the next notch keeping its velocity
      (`UpdateTarget`). Chromium animates the notch and then the snap; here one animation
      reaches the same end.
    - The scrollbar: releasing a dragged thumb snaps on its axis (`EndPosition`); a press on
      the track pages to the `PageScroll` snap position, at once as R17 pages.
    - Keys: `ScrollHandle::scroll_by_keyboard(ScrollGranularity::{Line, Page, Document},
      ScrollDirection, ScrollBehavior) -> bool` follows `ScrollManager::LogicalScroll`:
      `SnapForDirection` (a 40 px step), `SnapForPageScroll` or `SnapForDocumentScroll`,
      animated as a script's smooth scroll; with no snap position, the 40 px, page or
      whole-way step, animated as `kKeyboard` (`ease-in-out`, 150 ms), a key during it going
      on from its target. It returns `false` when it cannot move, so the key can go on to an
      ancestor. GPUI has no keyboard scrolling of its own: Rustryx's ScrollableArea calls
      `set_offset`, which in a mandatory container snaps an arrow's 40 px back; it should call
      this instead.
    - Scripts: `set_offset` and `scroll_to_offset` snap as `scrollTo` (`EndPosition` on both
      axes), `scroll_by` as `scrollBy` (`Displacement`), `scroll_to_item*`,
      `ScrollAnchor::scroll_to*` and the uniform list's `scroll_to_item*` as `scrollIntoView`
      (`EndPosition`).
    - Layout: when a container's data changes while nothing moves it (no animation, gesture or
      thumb drag), `SnapAfterLayout` (`TargetElement`) goes back to the same areas at once.
      The frame's children are placed by then, so the next frame shows it, one frame late. The
      first frame snaps too, as Chromium's first layout does.
  - Smooth scrolling (`elements/smooth_scroll.rs`): a `ScrollMotion` per scroller, in
    `ScrollHandleState` or the element's state, ticked in `clamp_scroll_position` on the
    executor's clock with animation frames while it runs. An animation starts at its first
    frame, as `ProgrammaticScrollAnimator`'s does (cc's own snap animations start one frame
    in). Ports of `ScrollOffsetAnimationCurve` (`kDeltaBased`, `kConstant` and `kInverseDelta`
    durations, `UpdateTarget` with its initial slope and velocity bound), `gfx::CubicBezier`
    (value and slope) and `SnapFlingCurve`. A second smooth scroll to the same target carries
    on; to another it starts again from where the scroller is (Chromium's programmatic
    animator doesn't retarget). A wheel, trackpad or touch scroll that moves the scroller, a
    press on its thumb, `set_offset` and instant scrolls stop it. `App::reduce_motion` makes
    smooth scrolls and snaps instant (Chromium's `ScrollAnimatorEnabled`), but not a snap
    fling, which stands in for momentum.
  - Limits: Windows precision touchpads (DirectManipulation) send their inertia before
    `Ended`, so it isn't predicted and the snap follows 100 ms after it stops. A precise
    gesture's snap waits for R37's 100 ms pause, where Chromium snaps at a touch's lift. Areas
    inside a cached view whose prepaint is reused, or in a deferred draw, are missing from
    that frame's data; a uniform list has its visible rows' areas only.
  - Tests: `scroll_snap::tests` (Chromium's `scroll_snap_data_unittest.cc` expectations:
    alignment, clamping, independent axes, tree order and descendants, visibility, proximity,
    mandatory going back, snap-stop, the target after layout, covering and dodging; page
    steps), `smooth_scroll::tests` (the Bézier against R33's solver, durations, curve values,
    a retarget keeping its velocity, the snap fling, the decay prediction),
    `scroll_snap_tests` (in a window, on the executor's clock):
    `a_released_swipe_rests_on_the_nearest_snap_position` (nothing before the 100 ms pause,
    then 120 to 200 in 200 ms, half way at half time),
    `proximity_snaps_only_near_a_snap_position`, `a_held_finger_does_not_snap`,
    `a_wheel_notch_goes_to_the_next_snap_position`,
    `momentum_aims_at_the_snap_position_it_predicts`, `keys_go_to_snap_positions`,
    `keys_scroll_lines_and_pages_without_snapping`, `scripts_snap`,
    `a_scrollbar_drag_snaps_when_released`, `a_resize_keeps_the_snapped_item`,
    `inserted_content_keeps_the_snapped_item`, `a_smooth_scroll_eases_as_chromium_does`
    (against R33's solver at 100 ms, there at sqrt(400) / 60 s),
    `user_input_interrupts_a_smooth_scroll`,
    `instant_scrolls_and_reduced_motion_do_not_animate`, `scrolling_to_an_item_can_be_smooth`,
    `an_anchor_scrolls_into_view_smoothly`, `a_uniform_list_scrolls_to_an_item_smoothly`.
- **R44 to R46, as built (M25 stage 3; `66deab3`):**
  - GPUI (`crates/gpui`):
    - The accessibility adapter is set up on the web too: `Window::new` no longer skips it
      there (its channels use `try_send`, which the web has; they are unbounded, so it fails
      only when closed, as `send_blocking` did). The web adapter activates at once (a page
      can't tell whether a screen reader runs), so every frame builds the tree;
      `Application::new_inaccessible` still leaves it out.
    - `A11yNodeBuilder::finalize` sets the focused node's `active_descendant` when an active
      descendant takes the tree's focus (R13's and `aria_active_descendant`'s), as
      `aria-activedescendant` names it: an adapter that keeps the platform's focus on the
      element taking the keys finds both. AccessKit's consumers read it the same way, with
      the tree's focus still on the descendant.
    - `window/dom_overlay.rs`: `Window::paint_credential_field(bounds, CredentialField)` and
      `Window::paint_dom_host(bounds, name, focus, a11y_node)` record a `DomOverlay` in the
      frame (with the scene's length then; cached views replay theirs with the scene's new
      offset). After painting, the window works out what covers each one: every primitive
      painted after it (`Scene::primitives_from`), clipped, except a transparent quad
      without a border or a transparent shadow (`Primitive::covering_bounds`), merged into
      at most 16 rectangles. The list goes to `PlatformWindow::update_dom_overlays` only when
      it changed; `DomOverlayEvent::Focus` focuses the element's handle and
      `DomOverlayEvent::Input` runs the field's `on_input`. A credential field's
      `a11y_node` is the node tracking its focus handle. Platforms without overlays
      (`supports_dom_overlays`, false by default) record nothing.
    - `elements/dom_host.rs`: `dom_host(name)` wraps a `Stateful<Div>` named `name` (styles,
      focus, ARIA) with a generic-container node unless it is given a role, and reports
      itself after its own background, so only what paints later covers it.
    - The test platform records overlays (`VisualTestContext::dom_overlays`,
      `dom_overlay_updates`, `simulate_dom_overlay_event`).
  - The web (`crates/gpui_web`, which now depends on `accesskit`, a workspace dependency
    already in the lockfile):
    - `a11y_map.rs` (no DOM, tested natively): AccessKit role to ARIA role (Chromium's map in
      reverse: `Splitter` is `separator`, `SearchInput` `searchbox`, `NumberInput`
      `spinbutton`, the DPUB and graphics roles, a `Section` a region only when named; text
      runs and R41's label text nodes are `span`s holding their text; `GenericContainer`,
      `Pane` and the layout table roles are plain `div`s), states, values (`aria-valuenow`
      and its range on range roles, a field's value as its text, a password as bullets),
      AccessKit's 0-based row and column indices as ARIA's 1-based ones, relations as the
      mirrored elements' ids (`gpui-a11y-<node id>`), `tabindex="-1"` on nodes with the
      `Focus` action, places in CSS pixels relative to the parent's element.
    - `a11y.rs`: AccessKit's update semantics (a node in an update replaces its id's; what
      the root no longer reaches goes), then a walk from the root that rewrites a node's
      attributes, text and place only when the node, its parent's place or its owned
      elements changed, and moves elements only when their order changed. A node without
      bounds sits at its parent's origin. Its root (`#gpui-a11y`, at the canvas's client
      rectangle, `overflow: clip`, `pointer-events: none`, transparent text) takes no
      pointer events, so mouse input still reaches the canvas, while assistive technology
      sees every element where the canvas draws it. `focusin` on a mirrored element sends
      `Focus`, `click` (a double tap, Enter in browse mode) sends `Click`.
    - Focus (`WebWindowInner::sync_focus`, after each update and focus change, in a
      microtask): a DOM host GPUI focused; else a credential field's input; else, in a text
      field (GPUI's text input state or a text-field role), the IME textarea, given the
      field's ARIA (`a11y_map::field_attributes`) and, without a touchscreen, placed over the
      field; else the mirrored element of the focused node; else the textarea. It never
      takes the focus from elsewhere in the page. A press on the canvas leaves the focus on a
      mirrored element or credential input for the sync to move; the keyboard-hiding
      refocus on touchscreens leaves it there too. Keys pressed on the mirror reach GPUI
      through the textarea's `keydown` and `keyup` code (`KeySource::Mirror`).
    - `dom_overlays.rs` and `overlay_map.rs`: the layer `#gpui-overlays` (over the mirror,
      `pointer-events: none` but for its elements). Each overlay's visible part is its clip
      minus what covers it, as rectangles that don't overlap, written as
      `clip-path: path(...)` (none when whole; `visibility: hidden` when nothing shows).
      Credential inputs carry `data-gpui-credential`, `tabindex="-1"` (GPUI orders the
      focus) and the purpose's `type`, `autocomplete`, `name` and `inputmode`; a style sheet
      makes their text, caret, selection, placeholder and Edge's reveal button transparent
      and holds an autofilled field's forced background off with a transition that never
      ends. Keys typed in one reach GPUI (`KeySource::Overlay`): GPUI's bindings first, then
      the character into GPUI's text input with the input's own default prevented; a field
      without a text input of its own, a touchscreen's soft keyboard and a field GPUI hasn't
      yet drawn focused (typed into at once after a click) type into the input. On a
      touchscreen the textarea's keyboard isn't summoned for a credential field, whose input
      has its own up. The `input` event, `selectionchange` and a paste into an unfocused field report
      the input's whole value and selection (UTF-16; an email input has no selection) as
      `DomOverlayEvent::Input`; a paste into the focused field goes to its text input.
      Writes from GPUI set the value and, while focused, the selection only when they
      differ, so neither side echoes the other. Forms never navigate (`submit` is
      prevented); a form is removed with its last field, which is how a single-page app's
      sign-in tells password managers it was submitted. A field named by its node takes the
      node's name, description and states, and its node in the mirror owns the input
      (`aria-owns`) instead of repeating it.
    - DOM hosts: a wrapper per name (`data-gpui-host`) holding the registered element,
      appended once (moving an iframe reloads it, so register it before it loads);
      `dom_host::unregister` takes it out. Tab and Shift-Tab pressed in it go to GPUI
      (others stay with the element), `focusin` focuses the box's handle, the wheel over it
      scrolls GPUI's scrollers unless the element took it, and its box's mirrored node owns
      it.
  - Limits:
    - A browser can't say whether a screen reader runs, so the tree is built and mirrored
      every frame; an animation rebuilds and compares it each frame (only changed nodes are
      written). Measured on the gallery (a debug build against the local fork in a scratch
      copy of this workspace, `tools/browser-check.mjs`, SwiftShader): all 31 pages load
      with no panic or exception; pages at rest draw at 5 ms either way; animated pages cost
      about 0 to 15 % more than with `Application::new_inaccessible` (mean frame interval:
      Buttons 35.9 against 33.3 ms, Content 95 against 84, Charts 37 against 32, Templates
      15.3 against 13.5, Effects and Chat the same within noise).
    - Transforms (R1) and offscreen layers' rotation don't move overlays or mirrored
      elements; bounds are layout bounds.
    - On touchscreens the textarea stays in its corner while a text field has the focus (a
      software keyboard would push the page about to reveal it there), so a screen reader's
      cursor for that field is the textarea's, not over the field; the field's mirrored
      element is where touch exploration finds it.
    - Pointer moves over a DOM host or a credential input are the element's: GPUI sees the
      pointer leave (hover ends). A password manager's save prompt relies on the form
      leaving the page or a navigation, as for any single-page app; no `PasswordCredential`
      is stored.
  - Tests: `a11y::tests::the_focused_node_names_its_active_descendant`;
    `dom_overlay::tests` (purposes to HTML, merging covers, ids);
    `dom_overlay_tests` (`a_credential_field_reaches_the_platform`,
    `autofill_and_focus_reach_the_field`, `overlays_are_given_only_when_they_change`,
    `a_dom_host_is_clipped_and_covered`); gpui_web natively: `a11y_map::tests` (every role
    to a valid ARIA role or none, names, states and relations, values and ranges, text and
    live regions, owned elements and stand-ins, attribute changes, rects and ids, the focus
    owner of an active descendant) and `overlay_map::tests` (clips and covers, the style
    sheet, credential inputs). In headless Chrome, `crates/gpui_web/examples/browser_check`
    (its own workspace, the fork's lockfile with wasm-bindgen at 0.2.130 for the CLI):
    `node check.mjs --build` builds the page, binds it and runs 15 checks over the
    DevTools protocol, reading Chrome's accessibility tree (`Accessibility.getFullAXTree`,
    `getAXNodeAndAncestors`): roles, names, descriptions, states, `aria-controls` and the
    live region; places against the canvas; a click and a live region's update; only the
    changed text written (a `MutationObserver`); focus both ways and keys from a mirrored
    element; a combobox's focus on the described textarea with its active descendant;
    credential inputs in the form over the fields, named once; typing, autofill and focus;
    the form leaving and coming back; the colour picker at its box, scrolled, clipped,
    covered and uncovered, focused both ways, hidden and kept, under its node.
- **R47 (the system tray) and R48 (desktop notifications), as built (M25; `b2f0ad8`):**
  - GPUI (`crates/gpui`):
    - `tray.rs` (new): `TrayIcon`, `TrayIconImage` (`from_rgba`, `from_bytes` through the
      `image` crate, `resized` with premultiplied alpha so edges keep no dark fringe, `to_png`),
      `TrayMenuItem` (`action`, `separator`, `submenu`, `enabled`, `checked`) and `TrayEvent`.
    - `Platform` gains `tray_icon_supported`, `set_tray_icon(Option<&TrayIcon>)`,
      `on_tray_event` and `request_notification_permission`, with defaults for platforms without
      them (no tray: showing an icon fails; permission `Unsupported`).
    - `App`: `set_tray_icon` (an unchanged icon reaches no platform), `update_tray_icon`,
      `remove_tray_icon`, `tray_icon`, `tray_icon_supported`, `on_tray_event` (called inside
      `App::update`, so effects flush). `QuitMode::Default` no longer quits on the last window's
      close while a tray icon shows; `shutdown` removes the icon. For R48 a
      `SystemNotificationRouter` owns the platform's response callback (installed once): a
      response goes to its notification's `show_notification` callback (the last 100 are kept,
      a dismissal drops one) or else to `on_system_notification_response`'s handler, which
      replaces the previous one as before. Tags are `gpui-notification-<uuid>`, so a toast left
      from an earlier run is never replaced by a new one.
    - The test platform records the tray (`TestAppContext::tray_icon`, `tray_icon_history`,
      `simulate_tray_event`, `set_tray_supported`), quit requests (`quit_requests`) and
      permission requests (`set_notification_permission`, `notification_permission_requests`).
    - Example: `astryx_tray` (LAM ASM's icon drawn in code, its three states from the menu,
      Notifications as a check item, a notification whose click opens the window, close to the
      tray, Quit).
  - Windows (`gpui_windows`; the `windows` crate's `Win32_UI_Notifications` feature):
    - `tray.rs` (new): a hidden top-level window (`WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`, never
      shown; top-level, as only those hear Explorer's `TaskbarCreated` broadcast, let through for
      an elevated app with `ChangeWindowMessageFilterEx`) owns the icon: `NIM_ADD` then
      `NIM_SETVERSION` 4, `NIM_MODIFY` for changes, `NIM_DELETE` when removed and after the
      message loop ends. While the taskbar takes no icon (an app started at sign-in) it retries
      every 2 s for a minute, then on `TaskbarCreated`. The picture becomes an `HICON`
      (`CreateIcon`, 32-bit BGRA with a 1-bit transparency mask) at the taskbar's small icon
      size for the system DPI (`GetSystemMetricsForDpi(SM_CXSMICON)`). Version 4's messages:
      `NIN_SELECT` and `NIN_KEYSELECT` are clicks, `WM_LBUTTONDBLCLK` a double click (the
      `NIN_SELECT` its second press ends with is dropped), `WM_CONTEXTMENU` opens the menu
      (`CreatePopupMenu` from the description, ampersands doubled, `SetForegroundWindow`, then
      `TrackPopupMenuEx` with `TPM_RETURNCMD` at the icon's anchor, then `WM_NULL` as KB135788
      asks). The window procedure only queues events; a foreground task calls the app.
    - `system_notifications.rs`: each toast's `launch` and each action's `arguments` hold
      `gpui-tag=<tag>&gpui-action=<id>` (percent-encoded). `register_notification_activation`
      (with `unregister_notification_activation`, `notification_activator_clsid` and
      `NOTIFICATION_ACTIVATED_ARGUMENT`, exported and re-exported by `gpui_platform`) writes,
      for the current user, `Software\Classes\AppUserModelId\<identifier>` (`DisplayName`,
      `IconUri`, `CustomActivator`) and `Software\Classes\CLSID\{clsid}\LocalServer32`
      (`"<exe>" --gpui-notification-activated`), as the Windows App SDK registers unpackaged apps;
      the CLSID is the UUID (version 5) of the identifier. When the app's identity names that
      activator, `App::set_app_identity` registers its class object
      (`CoRegisterClassObject`, `INotificationActivationCallback`), and clicks come only through
      it (the toast's `Activated` event would report popup clicks twice); otherwise through
      `Activated`, as before. Permission: the notifier's `Setting()`; an unpackaged app has no
      setting before its first toast (`Setting()` fails with `0x80070490`, found here), and then
      Settings' switches decide (`PushNotifications\ToastEnabled` and
      `Notifications\Settings\<identifier>\Enabled`, off when 0).
    - What an unpackaged Windows app must do: call `App::set_app_identity` early (it registers the
      name and the process's AppUserModelID; without it Windows shows no toast); for clicks in the
      notification center or after it quit, call `register_notification_activation` (an
      installer can, or the app at each start) and register its response handler at start-up, and
      expect to be started with `--gpui-notification-activated` (COM adds `-Embedding`). A
      packaged (MSIX) app declares its activator in its manifest instead.
  - macOS (`gpui_macos`; `objc2-app-kit`'s `NSStatusBar`, `NSStatusBarButton` and
    `NSStatusItem` features): `tray.rs` (new) keeps an `NSStatusItem` with a `TrayTarget`
    (`define_class!`, main thread only) as its button's target, acting on left and right mouse up:
    a click, its second click a double click (`clickCount`), a right click or Control-click
    attaches the menu, `performClick:`s the button and detaches it, so later clicks reach the
    button. The picture goes in as a PNG (`NSImage initWithData:`) 18 points high; the menu has
    `autoenablesItems` off and tags its actions. `request_permission` asks
    `requestAuthorizationWithOptions:` off the main thread and returns `Unsupported` outside a
    bundle (where UserNotifications aborts).
  - Linux (`gpui_linux`, which now depends on `zbus` 5 directly, `async-io`, already in the tree
    through notify-rust, ashpd and accesskit_unix; the lockfile gains no package): `linux/tray.rs`
    (new) serves `org.kde.StatusNotifierItem` at `/StatusNotifierItem` (`IconPixmap` as ARGB32
    in network order, `ToolTip` with the app's name and the tooltip, `Menu` at `/MenuBar`,
    `Activate` a click) and `com.canonical.dbusmenu` version 3 at `/MenuBar` (ids in a
    depth-first order, `label` with underscores doubled, `enabled`, `toggle-type` and
    `toggle-state`, `type` `separator`, `children-display`; `clicked` events on enabled items
    are choices) under `org.kde.StatusNotifierItem-<pid>-<n>`, registers it with
    `org.kde.StatusNotifierWatcher` and again whenever a watcher takes that name, and announces
    changes (`NewIcon`, `NewToolTip`, `NewTitle`, `LayoutUpdated`). Removing it drops the
    connection and its name. Notifications keep each tag's server id: a notification with the
    same tag replaces it (`replaces_id`), and dismissing calls `CloseNotification`;
    permission is whether `GetServerInformation` answers. StatusNotifierItem has no double
    click.
  - The web (`gpui_web`; `web-sys`'s `Notification`, `NotificationOptions` and
    `NotificationPermission` features; separate functions in `platform.rs`): `notifications.rs`
    shows a page notification with the tag as its `tag` (the browser replaces it), asking
    permission first when it was never given, and a click focuses the page, closes it and reports
    a body click; a page's notifications carry no action buttons. `notification_map.rs` (tested
    natively) maps the permission answers and keeps one notification a tag, by key, so a replaced
    one's late `close` leaves its successor. No tray.
  - Limits:
    - No test added an icon to the real notification area or menu bar, showed a toast or used a
      session bus's watcher: they would show on the owner's screen. The pieces were tested apart
      (below); the example is for a desktop session.
    - Linux shows the icon only where a StatusNotifierItem host runs (GNOME needs its
      AppIndicator extension); XEmbed trays are not supported.
    - macOS: an app that lives in the menu bar may want `ActivationPolicy::Accessory` (no Dock
      icon); `QuitMode::Default` is already explicit there.
    - The browser's `multithreaded` build was not checked (it needs nightly for `wasm_thread`);
      the single-threaded one was, and the code is the same in both. Not run in a browser.
  - Tests: `tray::tests` (pixel checks, PNG round trip, scaling without fringes, menu builders);
    `tray_tests` (`a_tray_icon_is_shown_changed_and_removed`,
    `clicks_and_menu_choices_reach_the_handler`, `an_app_in_the_tray_keeps_running_without_windows`,
    `quitting_removes_the_tray_icon`, `without_a_tray_no_icon_is_kept`); `notification_tests`
    (`a_notification_reports_its_click_to_its_own_callback`,
    `dismissed_and_old_notifications_lose_their_callbacks`,
    `permission_is_asked_of_the_platform`), with Zed's notification tests still passing;
    `gpui_windows`: `tray::tests` (the icon's size, 32-bit colour and mask; the menu's labels,
    commands, states and submenu; the shell's messages to clicks and the menu; the tooltip cut at a
    character in 128 units; the hidden window hearing the shell's messages) and
    `system_notifications::tests` (arguments round trip, the toast's XML, the activator COM
    creates reporting a click and refusing aggregation, the registration's keys and values in a
    scratch registry key, the settings' switches, an unpackaged app's permission);
    `gpui_macos`: `tray::tests` (clicks, the menu on the main thread; type-checked on Windows,
    not run here: they run on a Mac); `gpui_linux`: `tray::tests` (ARGB order, the layout and properties, clicks,
    and both objects over a peer-to-peer D-Bus connection on loopback TCP: `GetLayout`'s
    `u(ia{sv}av)`, `IconPixmap`'s `a(iiay)`, `Event` and `Activate`), and
    `system_notifications::tests::notification_ids_follow_their_tags`; `gpui_web`:
    `notification_map::tests`.
- **What shaping costs on Windows (a benchmark, not a patch):**
  `direct_write::tests::shaping_cost` (`cargo test -p gpui_windows --features test-support
  --release -- --ignored shaping_cost --nocapture`; `SHAPING_FONT_FILE` and
  `SHAPING_FONT_FAMILY` add a face from a file) shapes four thousand different numbers and
  times the steps: 11 µs a line in Segoe UI, 10 in Consolas, 14 in Inter; making the text
  format and the layout object is 0.9 µs of it. It was written to justify a faster shaping
  path and ended the idea (HANDOFF, "Lessons from the live updates"). A test only
  (`b90f977`).
- **R68 (a kept view sized by its content), as built (M20 stage 2; `ceb7972`):**
  - Why: `AnyView::cached` lays its view out from a style its parent gives, so a view whose
    size comes from its content (AppShell's sidebar, whose width it animates, and the top bar)
    could not be kept, and the shell was drawn again on every frame of every page (1.7 ms of
    the live fleet's tick).
  - `ViewElement` has a `kept` mode. `request_layout_kept`: when nothing it depends on
    changed (not dirty, not stale, no refresh, the same inherited text style, direction and rem
    size) it calls `TaffyLayoutEngine::keep_subtree` on the root its last draw requested,
    which marks every node under it kept for this frame (re-stamping baselines and `display:
    contents` children), and returns that root as its layout id; it carries forward the
    element states and line layouts its last render used while layout was requested
    (`Window::reuse_layout_records`, kept in an `Option<KeptLayout>` element state). Else
    it renders and requests its content's layout in place. `prepaint_kept` reuses its
    prepaint when the cache key (bounds, clip, opacity and the rest) matches; when it does
    not, it renders again: the request reuses the kept nodes by ordinal and, if the root is the
    same and not dirty, the layout its parent just computed holds. A view whose content
    changed with nothing notifying it is laid out in the box it was given and drawn again in
    the next frame (`request_animation_frame`).
  - Eviction keeps a node kept in the frame (`CachedNode::kept`) after the requested ones of
    its scope; a kept node's children are kept with it, so the invariant that freed nodes have
    no live parent holds.
  - Tests (`view::astryx_tests`): a kept view is sized by its content, kept while its parent
    draws again and drawn again when notified, its parent laid out around its new size; moved,
    it is drawn again in place with no extra frame; stale draws it again; its element state
    lives through kept frames; the layout node count is stable over kept frames; a content
    change without a notify is corrected in the next frame. gpui's 691 tests pass.
- **R69 (numbers composed from glyphs shaped once), as built (M20 stage 2; `ceb7972`):**
  - Why: a sampled profile of the fleet's tick (40 rows at 20 Hz) put 24 % of the main
    thread's busy time in `DirectWriteState::layout_line`, 80 % of it in the lazy layout
    `GetLineMetrics` triggers: the shaping of ninety changed numbers.
  - `ComposedGlyphs::shape` shapes each of 16 characters alone, then a de Bruijn line holding
    every ordered pair and its reverse (with the renderer's raw advances: `RawGlyph`); a
    character whose glyph or offsets change anywhere is not free; each such character is
    shaped before every free one at a line's start (Inter: `+`, `-`, `−` take a
    figure-height glyph beside a figure); then every pair of free characters in two orders and
    each leading character before each free one must compose bit for bit as DirectWrite shapes
    them, or the table is refused. Composing adds the same f32 advances in the same order as the
    renderer callback, and reports the font id GPUI keeps for the face at that moment.
  - The table is built once a font and size has shaped 32 composable lines, so a window's first
    frames pay nothing for it (about 60 platform layouts, once).
  - Tests: `composed_numbers_are_the_lines_directwrite_shapes` (600 numbers, Consolas, Segoe
    UI and Arial at three sizes, with and without `tnum`; `SHAPING_FONT_FILE` adds a face:
    Inter 400, 600 and 700 compose all 600, signs included) and
    `numbers_are_composed_once_a_font_has_shaped_enough_of_them`.
- **R70 (a screen reader's press scrolls what it presses into view), as built (`4b47947`):**
  - Why: GPUI answered an accessibility Click no element handles by pressing the mouse at
    the node's centre from the last frame. A node its scroll container had moved out of view
    was pressed outside the container, on nothing or on whatever was drawn there.
  - `Frame::scroll_regions` (`ScrollRegion`: the container's bounds, the `Rc` of its
    offset, how far it scrolls on the axes it clips) is filled during prepaint, outermost
    first, and carried by `reuse_prepaint`'s index like the hitboxes.
  - `Window::reveal_bounds(bounds)` walks the last frame's containers innermost first; a
    container whose scrolled-through extent holds the box moves its offset by Chromium's
    "nearest" rule (start aligned if the box is above or larger than the view, end aligned if
    below), clamped to its range, and the box moves with it for the containers outside. It
    refreshes the window when anything moved.
  - Click: when `reveal_bounds` moved something, the press waits two frame callbacks (they
    run before their frame draws), so it lands on the scrolled frame's hitboxes at the node's
    new bounds; otherwise it presses at once.
  - Tests (`window::reveal_tests`): presses in view, below the fold and above it, and
    ScrollIntoView; Rustryx's headless harness test presses and reveals a button below the
    fold, and the gallery's Inputs page, pressed by script (`"type": "press"`), scrolls
    660 px and steps Quantity from 2 to 3.
- **R73 (a variable font draws its weight range in browser text), as built (`5244988`):**
  - Why: R59 knew a browser face by one weight (`OS/2`'s), so a variable font drew every weight
    from its default instance, and an app shipped a file a weight.
  - `sfnt::read_face` reads `fvar`'s `wght` axis (16.16, rounded, clamped to CSS's 1 to 1000; an
    axis that runs backwards is none) into `FaceInfo::weights`, else the face's own weight twice.
  - `FaceInfo::weight_distance` (0 inside the range) replaces the weight difference in
    `best_face`; `drawn_weight` is the weight asked for, clamped to the range, for a variable
    face and the face's own for a static one, so the page still synthesizes nothing;
    `weight_descriptor` is `"400 700"` for the `FontFace` and its feature aliases.
  - Test: a synthetic `fvar` (a width axis, then `wght`) added to IBM Plex Sans.
  - Rustryx: `tools/fetch-fonts.mjs --variable 400..700` asks Google Fonts as a browser (it
    serves variable fonts only as WOFF2), decodes the WOFF2 (`tools/woff2.mjs`, checked against
    fontTools on all 840 glyphs) and cuts a wider axis with fontTools' instancer.
- **R74 (Unicode properties from the page's `RegExp`), as built (`c931767`):**
  - Why: gpui_web's emoji and CJK classification (`canvas_fallback`) and browser text's units
    (emoji, joining scripts) read unicode-properties' and unicode-script's tables, which the page's
    `RegExp` already holds.
  - `unicode_props::CharProps`: seven flags (`Emoji`, `Emoji_Presentation`,
    `Emoji_Modifier_Base`, `Emoji_Modifier`, `Emoji_Component`, a Han ideograph as
    `Script=Han` and `Lo`, Chromium's cursive scripts). In a browser one `RegExp` a flag with the
    `u` flag, tested on the character, the answer kept in a thread-local map; ASCII answered
    without asking. Natively the crates' tables, so gpui_web's tests run the same logic.
    Regional indicators are a range.
  - Checked: on every code point the classes (Node 24, Unicode 17) agree with the crates' tables
    (Unicode 16) but for what Unicode 17 added (7 emoji, CJK Extension J, 39 Arabic Extended-C
    code points); emoji, CJK, Hangul, Arabic and Hebrew typed into the LAM ASM example's palette
    draw pixel for pixel as with the tables.
- **R72 (a lost browser graphics device tells the page), as built (`a7d9e20`):**
  - Why: a browser that lost its WebGPU device after the app had drawn left GPUI logging the
    loss and drawing nothing more. A browser device cannot be rebuilt in place (`recover` is
    native only), and an idle window asks for no frame, so a draw would not even notice. CI's
    headless Chrome on Linux (WebGPU on SwiftShader's Vulkan) loses it after the first frame:
    "A valid external Instance reference no longer exists".
  - gpui_wgpu: `DeviceErrorState` keeps one `FnOnce` hook (`on_lost`); the device-lost
    callback marks the loss (not for `Destroyed`) and runs it once; a hook left after the loss
    runs at once. In a browser the loss logs a warning, since the page handles it.
  - gpui_web (`page_backend.rs`, `platform.rs`): once graphics start, the platform leaves a
    hook that dispatches `GRAPHICS_LOST_EVENT` (`gpui:graphics-lost`), a cancelable
    `CustomEvent` whose `detail` is `"webgpu"` or `"webgl"`. A page that cancels it takes
    over; otherwise GPUI logs an error and appends a line to the page saying drawing stopped.
  - `WebPlatform::new_with_backend_and_font_fallback`: with `WebBackendPreference::Auto`, the
    page's `window.gpuiBackend` (`BACKEND_PREFERENCE_PROPERTY`) names the backend to start on;
    an app's explicit preference wins.
  - The web template (Rustryx) listens for the event: a lost WebGPU device is remembered for the
    version (`rustryx:webgpu-failed`) and the page reloads, onto the module with the WebGL2
    fallback where there are two, with `window.gpuiBackend = 'webgl'` either way.
  - Tests: the hook runs once and a late hook at once (gpui_wgpu); the page's names parse, and
    the event and property names stay as pages use them (gpui_web). In headless Chrome on an RTX
    3060 with a simulated loss (`tools/checks/webgpu-lost-init.js`): the WebGPU-only module and
    the module with the fallback (started on WebGPU) both reload onto WebGL2 and draw again, with
    no console error; CI's Linux runners show it with a real loss (`cargo xtask outside-app
    --graphics-lost`).
- **R58 (the browser's SVG and image engines), as built (M23 stage 5; `f3de4d1`):**
  - Why: SVG and image decoding were the next engine a page already has: usvg, resvg,
    tiny-skia and their parsers (roxmltree, svgtypes, simplecss) about 250 KB of the LAM ASM
    example's compressed module, and PNG decoding (png, fdeflate, crc32fast, flate2) about
    45 KB more.
  - `svg_renderer.rs` keeps the shared API (`SvgSize`, `RenderSvgParams`, `SvgTextFont`,
    `SMOOTH_SVG_SCALE_FACTOR`); `svg_renderer/native.rs` is the old file unchanged but for
    imports and `SvgError` (= `usvg::Error`, so `ImageCacheError::Usvg` keeps its shape);
    `svg_renderer/web.rs` is the browser's. Its documents live in a thread-local table keyed
    by a hash of their bytes: pending (with the views waiting), ready (the `<img>` and its
    size) or failed (remembered, never retried). `render_alpha_mask` answers `Ok(None)`
    while one is pending, and `Window::paint_animated_svg` then registers the current view
    once (`wait_for_decode`) and notifies it when the decode settles: no polling frames,
    so the example's idle budget (zero animation frames) holds.
  - Sizes follow usvg, not the page: an `<img>` gives a document with no `width` or
    `height` 300 by 150 and rounds its natural size to whole pixels, so
    `svg_renderer/root.rs` reads the root's `width`, `height` and `viewBox` as usvg does
    (svgtypes' grammar, its units, the one-sided aspect rule) and writes the size on the
    root when it was missing or a percentage; `raster_size` is `rasterize_tree`'s rule.
    Native tests check both against usvg and resvg for eighteen documents and six sizes.
    `em` and `ex` sizes are left to the page.
  - The asset loaders (`ImageAssetLoader`, `ImageDecoder`) await the page on its main
    thread (`web_image::on_main_thread`: a `SendForegroundExecutor` hop and
    `spawn_local`, as gpui_web's fetch does), so their futures stay `Send`.
    `Image::to_image_data`, `render_parsed` and `render_single_frame` are synchronous: in
    a browser they answer from a finished decode or an error (`SvgError::Decoding`), and
    `TrayIconImage::from_bytes` and `to_png` are errors (no tray, no codec).
  - Cargo: `image` is named without codecs and again, natively only, with `png`;
    `resvg`, `usvg` and `ttf-parser` moved to the native table; the browser table gained
    js-sys, wasm-bindgen, wasm-bindgen-futures and web-sys's canvas, image and Blob types.
    `image-formats` is unchanged: in a browser it still builds `image`'s codecs, which
    nothing calls. Rustryx's `rustryx-icons` names resvg natively only and has no `tray`
    in a browser. The example's wasm tree (`cargo tree --target wasm32-unknown-unknown
    -e normal`, with and without default features) has no resvg, usvg, tiny-skia, svgtypes,
    simplecss, roxmltree, png, fdeflate, crc32fast or flate2; fontdb and ttf-parser stay
    (cosmic-text's), as does tiny-skia-path (`path_builder`).
  - Checked: native snapshots of the gallery's Icon, Content, Media and Buttons scenes are
    identical before and after; in headless Chrome the gallery's icons, a PNG, a JPEG with
    its EXIF rotation and SVGs through both loaders draw as natively, with the browser's
    antialiasing.
  - Differences in a browser are in KNOWN_ISSUES ("SVG and pictures in a browser").
- **R61 to R65 (browser text for production; pictures without readback), as built (`50f1f1a`):**
  - R61's protocol: a forgotten id never comes back for other text, and no layout keeps one,
    because GPUI lays text out again when ids are forgotten, as it does when fonts are
    added. A simulation of 600 frames of ticking prices, new accented and Arabic words and
    code through GPUI's caches checks every line's images against its own text, and fails
    ("rasterize_glyph asked for an id whose text is gone") with the invalidation removed.
  - R62: emoji and masks larger than the batch canvas still go one at a time. Pictures are
    pixel-identical to R59's in Chrome and Firefox.
  - R64's limit: a wrap inside a run of code symbols draws the whole run on its first line,
    as joined Arabic words already do.
  - R65: the PNG and JPEG path through `createImageBitmap` is not checked under
    `resistFingerprinting` (nothing local shows one without a network); it is the SVG image
    path's mechanism.
  - Measured on the example (Fast 4G, 4x slower CPU): load unchanged (2.60 s, 1344 KB), the
    main module 5 KB larger, idle zero frames.
- **R60 (browser text without canvas readback), as built (M23 stage 5; `ff20a41`):**
  - Found by the Firefox check (`tools/firefox-check.mjs --pref privacy.resistFingerprinting=true`):
    every glyph was noise, since `getImageData` and WebGL's `readPixels` are randomized
    there and R59 read each glyph back. An image uploaded to a texture is not touched.
  - A snapshot, not the live canvas: WebGL2 runs `copy_external_image_to_texture` when the
    queue is submitted, after the canvas has drawn the frame's other glyphs, so copying
    the canvas itself showed every glyph as the frame's last.
  - Chrome 158 and Firefox 161 (default settings) are pixel-identical before and after on
    nine of the example's pages. Icons and images (R58's `web_image` readback) are still
    noise under `resistFingerprinting`; the same staging would fix them.
- **R59 (text shaped and drawn by the browser), as built (M23 stage 5; `36c280e`):**
  - Why: text shaping and rasterizing (cosmic-text, harfrust, swash, skrifa, read-fonts,
    fontdb, yazi, zeno and gpui_wgpu's cosmic system) were 379 KB of the example's
    compressed main module after steps 1 to 3, and no browser API gives glyph ids, so the
    platform's layout is per grapheme cluster: GPUI's wrapping, selection (R54), boxed
    values (R53) and letter spacing (R38) need nothing finer. A cluster's x is its prefix's
    end less its own width, which keeps kerning ("AV") exact.
  - Weight: the browser thickens white text and GPUI's shader adds contrast of its own, so
    masks are drawn in black (46 % less thickening); the result matches the cosmic-text
    build's weight. Antialiasing is grayscale (the cosmic-text build drew LCD subpixel).
  - The font crates stay in the dependency tree (gpui_wgpu depends on cosmic-text) but are
    not linked; dropping them from the tree would need a default-on feature every app
    names, as `webgl` is.
  - The prototype's switches (`gpui-text=word`, `gpui-text=prefix` in the address) and
    counters (`window.__gpuiTextStats()`) are still in; a production version removes them,
    bounds the glyph table, batches glyph readback, and handles TTC collections and
    variable-font weight ranges.
  - Tested in Chrome 158 (both position paths) and Firefox 161 (headless, the WebGL2
    module: its `navigator.gpu` gives no adapter there; the prefix path): layout matches
    on nine pages, fonts built from bytes are ready at once, selection copies the same
    text; Firefox's text carries 2 to 5 % more ink. Safari 27.2 (CI's macOS job,
    `tools/safari-check.mjs`, the release build) draws the same pages, mixed scripts in
    bidi order and copies the same selection.
- **R57 (emoji presentation without a regex), as built (M23 stage 5; `7cc2305`):**
  - Why: `is_emoji_presentation` compiled `\p{Emoji_Presentation}` with the regex crate,
    and that one pattern brought regex's matching engines and Unicode tables (about 230 KB
    of brotli, with fancy-regex's share) into every build that draws an SVG, the browser's
    included. Rustryx runs its own patterns on the page's `RegExp` there (`rustryx-regex`),
    so GPUI's was the last one.
  - The table is regex-syntax 0.8's own ranges for the property (80 of them, Unicode 16.0)
    searched by bisection. `emoji_presentation_table_matches_the_unicode_property` checks
    every code point against the regex, so a regex-syntax with a newer Unicode fails the
    test until the table is copied again.
- **R55 (Ctrl+wheel is the browser's zoom), as built (M22 stage 5; `d1eec04`):**
  - Why: gpui_web called `preventDefault` on every wheel, so Ctrl+wheel never zoomed the
    page, and a browser delivers a trackpad's pinch as a Ctrl+wheel too. GPUI's scrollers
    also scrolled on it, which no page does. Ctrl with plus, minus and zero already
    worked: keys GPUI does not take keep their browser defaults, and the canvas follows
    the device pixel ratio.
  - Rustryx's gesture host already reads a Ctrl+wheel as a pinch (as upstream does) and
    stops it only when a recognizer takes it, so "the app took it" is exactly
    `!propagate || default_prevented` of the dispatch.
  - Checked in Chrome by `tools/browser-check.mjs --wheel`: a listener on the window sees
    whether the canvas prevented each wheel's default.
  - A touchscreen's pinch is R56's.
- **R56 (what a touchscreen's pinch does), as built (M22 stage 5; `669f60b`):**
  - A browser reads `touch-action` from the element under the first finger when the
    touch begins, so one canvas cannot give some places to the page and others to the
    app: it is a choice for the whole app, made before the canvas exists.
  - Checked in Chrome as a phone (`tools/browser-check.mjs --pinch page|app`: 390x844,
    touch emulation, two real touch points moving apart): the page's
    `visualViewport.scale` rises for LAM ASM and stays 1 for the gallery.
    `Input.synthesizePinchGesture` zooms nothing in headless Chrome, not even a plain
    page; touch events do, with `--enable-pinch`.
  - Not done: the canvas is drawn at the screen's resolution, so it is soft while zoomed
    (the backing store would follow `visualViewport.scale`); and none of it has been on
    a real phone yet (M23 stage 6).
- **R54 (text selection), as built (M22 stage 5; `96f0d80`):**
  - Why here and not in Rustryx: the highlight has to be painted behind each text's
    glyphs, in that text's place in the paint order (a pinned header paints over the rows
    under it, and a highlight painted afterwards would cover the header), and the frame's
    text record already had every text in order with `innerText`'s breaks.
  - A text's id is `(scope, ordinal)`: the key of the innermost open span with one (the
    nearest element with an id that is painting) and how many runs the frame had recorded
    since that span opened. It survives scrolling and reordering of the elements around
    that scope; a text directly under a big scope shifts when text before it in the same
    scope comes or goes. Give rows and cells ids (tables do).
  - A selection is `(area, anchor, focus)` with the two ordered when it is set, from
    their places in the last frame. While the area's span is open, `record_text_run`
    walks `Before → Inside → After` as the start's and the end's runs paint. The state the
    area starts in comes from the last frame: before, when the start was painted in it;
    inside, when only the end was (the start is further up); as it was, when neither was
    (`covering`). A frame that meets an end where its state did not expect it has painted
    earlier texts wrongly, and asks for the next frame, which starts right.
  - Cached views: a change of selection refreshes the window, so every view paints with
    it; a view reused later holds its highlights in its reused paint, and `reuse_text`
    only walks the selection past its runs.
  - Hit testing follows what painting does: `TextLayout::rows` gives each row (a line, or
    a part between soft wraps) the origin `aligned_origin_x` gives it when painted, so a
    right-aligned number in a wide box is found where it is.
  - Unselectable regions: an element that turns selection off (a control's role, or
    `user_select(false)`) records its visible box, so a press can be told to be a
    control's (`is_unselectable_at`).
  - Not done: a selection by touch (a long press and handles); extending by keyboard
    (Shift+arrows); auto-scroll while dragging past a scroller's edge; text an element
    paints itself (`record_text_content` without a layout) is in `text_content` but not
    selectable; right-to-left runs are highlighted as one box from their first to their
    last character.
- **R53 (a text laid out as a box), as built (M20 stage 2; `f25a116`):**
  - Why: a table whose rows each show a changed number laid every row's grid out again,
    since a text node whose string changed is dirty with all its ancestors. Shaping was not
    the cost (R51's benchmark note); the invalidation was.
  - `TextLayout::layout_in_box` builds the same `TextMeasure` an ordinary text does and
    measures it at once, unconstrained and as a final measurement (so the lines are kept
    for painting), then requests an ordinary node, `width: 100%` and the line height
    high, and sets its baseline. Painting is unchanged: `paint_lines` already aligns each
    line in the element's bounds.
  - The layout engine's four `mark_dirty` calls go through `invalidate`, which counts
    them in tests (`Window::layout_invalidations`). The test
    (`text_in_a_box_changes_without_invalidating_layout`) draws an ordinary text and a
    boxed one with changing strings in a cached and an uncached window: same bounds in
    both, an invalidation when the ordinary text changes and none when the boxed one does.
  - Not done: truncation and wrapping in a box (it would need the box's width, which is
    only known after layout); `index_for_position` and `position_for_index` do not
    account for the alignment (true of ordinary text narrower than its bounds too).
- **R52 (a cached view its parent calls stale), as built (M22 stage 4; `b6d93e9`):**
  - Why: GPUI reuses a cached view's frame unless the view was notified before the frame
    began (`Window::draw` moves the invalidator's dirty views into the frame's set once, at
    its start). A parent that decides while it renders that a child view must be drawn
    again has no way in: `cx.notify()` on the child then only reaches the invalidator's
    next set, and inside a draw it neither marks the window dirty nor wakes the platform,
    so the child shows its old frame until something else draws the window.
  - `ViewElement` has a `stale` flag, `prepaint_view` takes it, and the reuse condition
    adds `&& !stale`. The element state is written as for any cached view, so the next
    frame reuses this one. One test (`a_cached_view_its_parent_calls_stale_draws_again_once`).
- **R51 (frames on demand on Windows), as built (M20 stage 2; `727bf79`):**
  - Why: the LAM ASM example idled at 3 to 4.5 % of a core on a 144 Hz display, and only two
    threads ran: `VSyncProvider`, which waited for every vertical blank (`DwmFlush`) and
    invalidated every window (`RedrawWindow`), and `main`, which took the `WM_PAINT` and
    found nothing to draw. GPUI already says when a window wants a frame (the invalidator's
    platform waker, `schedule_frame`): macOS and the web stop their frame sources on it, and
    `test_frame_waker_fires_on_frame_demand` holds GPUI to it. Windows ignored it.
  - `frame_demand.rs`: `FrameDemand` is one flag a window, shared with the vsync thread;
    `request` sets it and, on the change, signals `VsyncWake`, an auto-reset event. The
    window's `frame_waker` and `schedule_frame` call `request`.
  - The loop (`platform.rs`, `begin_vsync_thread`): wait for a vertical blank; if no window
    wants a frame, wait on the event, and take the frame that ended the wait at once; then
    invalidate the windows that asked. A sleep only starts after an idle vertical blank, so
    frames are never closer than one apart, and a busy window draws as before, once a vertical
    blank. The first `DwmFlush` after a sleep starts anywhere within a frame, so
    `wait_for_vsync(resumed)` takes a short one for what it is (upstream reads a wait under
    1 ms as a display that is asleep and sleeps a whole interval more).
  - What else rode on the per-frame loop, and what carries it now:
    - Device loss: the thread looked at the device every frame. `DeviceRemovedEvent` registers
      an event with `ID3D11Device4` and the sleep waits on it too (without that interface the
      sleep ends once a second for a look). A failed resize sets `invalidate_devices` and asks
      for a frame, which wakes the thread.
    - Visibility: minimizing and hiding arrive as messages, cloaking (a virtual desktop
      switch) as none, and the thread compared `is_window_presentable` every frame. A WinEvent
      hook (`EVENT_OBJECT_CLOAKED` to `UNCLOAKED`, out of context, this process only) posts
      `WM_GPUI_PRESENTABILITY_CHANGED` to a window of ours; the thread still compares when it
      runs. A window that becomes presentable, or is restored from minimized, asks for a frame.
    - Direct Manipulation (touchpad pan and pinch) is in manual-update mode: `draw_window`
      calls `update` and drains its events once a frame. `wants_frames` keeps frames coming
      for 1 s after a touchpad contact (`DM_POINTERHITTEST`), while the viewport's status is
      running or inertia, and for 250 ms after any status change (the reset after a gesture is
      a second short run); a status change asks for a frame itself.
    - A draw deferred because another was in progress relied on the next vertical blank's
      invalidation. The platform's coordinator (`draw_window`) and GPUI's own check
      (`on_request_frame`, where a request arrives during a draw GPUI started) both ask
      again.
  - Not a demand source, on purpose: GPUI keeps presenting for a second after rapid input so
    a display doesn't lower its rate; with no frame requested that stops when the input does,
    as it does on the web.
  - Tests: `frame_demand` (a request is taken once and wakes once; a request from another
    thread ends the wait; the fallback look at the device), `vsync` (a short wait after a
    sleep is a vertical blank), and `platform::cloak_tests`, which cloaks a real window (off
    every display, never activated) and waits for the report. Measured in Rustryx
    (`tools/measure-native.ps1`; HANDOFF, "Performance").
  - Not checked on hardware: a precision touchpad's gestures (the dev machine has none). The
    path follows Chromium's (`DirectManipulationHelper`: poll from the contact until the
    viewport is ready again); KNOWN_ISSUES has the entry.
- **R49 (image formats) and R50 (the WebGL2 fallback), as built (M23 stage 5; `129225e`, `f8139a4`):**
  - Why: the LAM ASM example's browser module was 3.58 MB with brotli against a budget of 2.5 MB,
    and `tools/wasm-size.mjs` named two parts an app can do without: decoders for formats it
    never shows (zune-jpeg alone was 267 KB of code, most of it through resvg), and the WebGL2
    path's shader compiler (naga 570 KB of code, wgpu-core 318 KB, wgpu-hal 131 KB).
  - R49: gpui names `image` itself with `png` only, where it inherited the workspace's list,
    and `image-formats` adds the list back with resvg's `raster-images` (the workspace's
    `resvg` loses that feature; the Zed app enables `image-formats`). `decode_gif_image` and
    `decode_webp_image` have a second body without the feature, an error that names it; the
    static formats go to `image`, which reports an unsupported format. gpui_windows keeps
    `bmp` and gpui_macos `tiff`, what their clipboards hand over, so pasting a picture works
    in every build.
  - R50: gpui_wgpu's wasm dependency on wgpu no longer names `webgl`; the feature does. wgpu
    then builds without wgpu-core, wgpu-hal and naga (its `gles` and `wgsl` features only
    reach them when another feature brought them in). `WEBGL2_IN_THIS_BUILD` is a constant:
    the renderer's shader choice tests it first, so a WebGPU-only build keeps two of the four
    shader sources, and `requires_texture_instance_data` is false without asking the adapter.
    `new_web` refuses `WebGl` outright and asks only for `BROWSER_WEBGPU` under `Auto`;
    gpui_web's `Auto` does not make a second canvas.
  - The event: `gpui_web::GRAPHICS_UNAVAILABLE_EVENT`, dispatched from `WebPlatform::run` when
    `initialize_graphics` fails; a listener that calls `preventDefault` keeps the
    "graphics unavailable" message away. Rustryx's page cancels it for its WebGPU-only module,
    remembers the failure for that version and reloads onto the other module.
  - Limits: `cargo test -p gpui_wgpu` does not build in the fork as it stands (its
    dev-dependency turns on gpui's `bench-support` without `test-support`, and the test
    platform's prompts and native pickers of earlier patches need the second): run it with
    `--features test-support`. Found here, not caused here.
  - Tests: gpui's `image_tests::test_png_decodes_with_or_without_image_formats`, run with the
    feature (with the JPEG and animated WebP tests) and without (`--no-default-features
    --features windows-manifest`: GIF, WebP and JPEG are errors); gpui_wgpu's four shader
    validation tests. In Rustryx: the example's browser build checked with `webgl` and
    without, where `cargo tree` shows no naga, wgpu-core or wgpu-hal; and both modules run in
    headless Chrome (`tools/web-load.mjs`, with `--simulate no-webgpu` and `webgpu-fails`
    for the page's two other paths).

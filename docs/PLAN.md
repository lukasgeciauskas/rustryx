# Astryx → Rust/GPUI: full-parity port plan

## Context
Astryx (`../Astryx`) is Meta's design system: React 19 + StyleX, MIT, synced at upstream commit
`40ccf520`, `@astryxdesign/core` 0.7.18. The user is a Rust developer who wants it as native
Cargo crates on GPUI, to use in their other GPUI apps without React.

There is no time pressure. The goal is **everything ported**: all of core plus the optional
areas. After that the user adopts it in their projects.

Scale measured in the upstream repo:
- core has ~211K lines of real TS code (320K with comments).
- 111 categorized components plus ~200 sub-components.
- 103 hooks and ~518 runtime exports.
- Shared infrastructure is 105K lines: hooks, utils, Layer, motion, gestures, theme, i18n.
- lab 58K, charts 6.5K, richtext 12.5K, themes 15.5K.
- 219 component behavior specs with numbered FR (behavior) and AR (accessibility) items.

Core has one runtime dependency (`intl-messageformat`), so everything else is in-house and
gets ported or replaced. Estimated Rust size: 80–120K lines. This is a long roadmap, tracked
by a parity manifest.

## Decisions
| Topic | Decision |
|---|---|
| GPUI | Zed git main pinned at `2b248e607288f229695be89ca2e73face27e5c54` (2026-11-24), declared once in `[workspace.dependencies]`. Library crates depend on `gpui` only. Apps (gallery, user apps) add `gpui_platform`. Consumers must pin the same rev; the README documents a `[patch]` recipe. |
| Toolchain | `rust-toolchain.toml` uses channel `1.100.0`, matching Zed main, with target `wasm32-unknown-unknown`. The user has 1.91, and rustup auto-installs the pinned channel. |
| Foundation | Our own headless primitives on raw GPUI. No gpui-base or gpui-component. |
| Platforms | Windows (primary dev and test), macOS and Linux (CI: tests, and on macOS gallery and example screenshots), Web (`gpui_web`, single canvas window). |
| Scope | All of core, the 7 themes with fonts, i18n (30 locales), Markdown/CodeBlock, Chat, the mobile/touch layer, charts, all 31 lab components, richtext, the 58 page templates, RTL, and high contrast. |
| Out | `vega` (wraps the Vega JS runtime; charts covers the use case), the CLI/build/docsite/storybook/sandbox tooling (replaced by gallery + xtask + rustdoc), React/StyleX/Tailwind/Next.js-specific APIs (swizzle is "copy the source"), and the Swift native package. |

## GPUI capabilities confirmed on Zed main
Checked via the GitHub API against `crates/gpui`:
- AccessKit accessibility (`src/_accessibility.rs`, `examples/a11y.rs`).
- `focus_visible` and tab stops (`examples/focus_visible.rs`, `tab_stop.rs`).
- `anchored` and `deferred` (`examples/anchor.rs`, `popover.rs`).
- `container_query` element, `spring.rs`, `gestures.rs`.
- `uniform_list` and `list`, `examples/input.rs` (IME via `EntityInputHandler`), `data_table.rs`, `tree.rs`.
- Web uses `web-time`.
- App bootstrap: `gpui_platform::application().run(..)`; on web, `gpui_platform::web_init()`.

## Workspace layout (`Astryx Rust/`, run `git init` first)
```
Cargo.toml  rust-toolchain.toml  LICENSE (MIT: Meta + ours)  THIRD_PARTY_NOTICES.md  UPSTREAM.md (synced commit, re-sync steps)
spec/                     committed JSON snapshots exported from ../Astryx (tokens, themes, overrides, locales, icons, manifest.json)
tools/export/             Node ESM scripts run against ../Astryx; only needed to re-sync
xtask/                    cargo xtask: codegen [--check] | parity [<Name>] | web | bump-gpui
crates/
  rustryx/                facade: prelude, rustryx::init(cx), feature flags (theme-*, i18n-all, markdown, chat, touch, charts, lab, richtext)
  rustryx-theme/           Tokens (generated), Theme, Appearance, registry, cx.theme(), scopes, color math, overrides, theme builder
  rustryx-primitives/      headless behavior (list below)
  rustryx-icons/           core fallback SVGs + Lucide subset, IconName registry, embedded AssetSource
  rustryx-components/      every core component under one path, and the registry of their docs
  rustryx-components-core/ the components, one module per upstream directory (but the four below)
  rustryx-table/  rustryx-chat/   the Table and Power Search; Chat and Markdown (above the core)
  rustryx-themes/          7 generated themes + TTF fonts, one cargo feature per theme
  rustryx-charts/  rustryx-lab/  astryx-richtext/
apps/gallery/             Storybook equivalent: sidebar, per-component Default + Theme Sheet pages, Tokens page, Templates
                          section, switchers for theme/mode/size/locale/direction; native + wasm
examples/consumer/        tiny app using `rustryx` via path, to keep the public API and rev alignment honest
```

## Theme pipeline (machine-generated, never hand-copied)
1. `tools/export/export-themes.mjs` runs after `pnpm -F @astryxdesign/core build` in `../Astryx`.
   - It reuses `packages/native/scripts/swift-ios-theme.mjs` (`resolveTheme`, `generatedThemes`,
     `publishedThemePackages`) and `css-values.mjs` (`toColor`, `toPoints`, `toShadow`,
     `toLeading`, `toWeight`, `valueForMode`). These call core's `resolveThemeTokens(theme,{mode})`.
   - It extends the Swift G5 surface to **every** group: color 98, spacing 15, size 3, border,
     focus 4, radius 7, shadow 8, duration 10, ease 4, families 3, font sizes 12, weights 4,
     type scale 42, data viz 56, syntax 24 plus 12 presets.
   - Output: `spec/themes/<theme>.json`, with light and dark modes and typed values: sRGB RGBA,
     px plus source unit, ms, bezier, shadow layers, family stacks.
   - It also writes each theme's `components` override rules, icon mappings, and font list.
2. `export-assets.mjs` writes:
   - core fallback icon paths (`Icon/defaultIcons.tsx`) and the Lucide SVGs themes map to;
   - locale catalogs (`packages/core/locales/*.json`);
   - `spec/manifest.json` from all 272 `*.doc.mjs`: name, category, props, types, defaults,
     theming targets and vars, and examples;
   - fonts: prefer the original TTFs from the upstream Google Fonts projects, else
     woff2→ttf (fontTools). OFL texts go into `THIRD_PARTY_NOTICES.md`.
3. `cargo xtask codegen` generates Rust from the JSON:
   - `rustryx-theme/src/generated/tokens.rs`: a typed `Tokens` struct grouped as
     `color/space/radius/size/border/focus/shadow/duration/ease/font/text/data/syntax`,
     named by the Swift G6 rule in snake_case;
   - `rustryx-themes/src/generated/<theme>.rs`: light and dark `Tokens`, plus
     `ComponentOverrides`;
   - the locale tables.
   `--check` is the drift test. The Rust build never needs Node.
4. Component overrides become a data model, mirroring `.astryx-<part>[data-<prop>=<v>]`:
   - `target -> Vec<Rule{conditions:[(prop,value)], patch: StylePatch{style: StyleRefinement, tokens: scoped token overrides}}>`.
   - Components call `theme.apply("button", &[("variant", ..), ("size", ..)], el)` after their
     defaults.
   - Codegen converts supported CSS properties: background, color, border, radius, padding,
     sizes, gap, font, opacity, shadow, and token re-definitions.
   - Unsupported selectors (`:where(.x *)`, `:nth-child`) go to
     `spec/themes/<t>.unsupported.json` for hand-porting.

## Component model (one set of rules for all ~300 parts)
- **Presentational:** `#[derive(IntoElement)]` + `RenderOnce`, with builder methods named
  after Astryx props in snake_case.
  - The `is`/`has` prefixes are dropped: `isDisabled` → `.disabled(true)`,
    `hasCloseButton` → `.close_button(true)`.
  - The required `label` and the `ElementId` are constructor arguments.
  - `impl Styled` forwards to the root as the `xstyle`/`className` equivalent.
  - `impl ParentElement` is added where Astryx takes children.
- **State:** controlled-first like Astryx: `.value(v).on_change(|v, window, cx| ..)`.
  - Where Astryx allows uncontrolled use (Popover, `isDefaultOpen`), internal state lives in
    `window.use_keyed_state(id, ..)`.
  - Text fields (TextInput, TextArea, NumberInput) stay controlled by `value`; their editing
    state lives in a keyed `TextEditState` (decided in M4).
  - Heavy editors (Table, Calendar, Typeahead, Tokenizer, CodeEditor, RichText) use an
    app-owned `Entity<XState>` + `X::new(&state)`, with `EventEmitter` events.
- **Async actions:** `clickAction` and `changeAction` become closures returning
  `Task<anyhow::Result<()>>`; pending/loading state is tracked automatically.
- **Slots and render props:** typed slot builders (`.start_icon(IconName)`,
  `.end_content(impl IntoElement)`) and `Fn(&Item, &mut Window, &mut App) -> AnyElement`.
- **Context** (size cascade, interactive role, icon default size, avatar size, theme
  scope/MediaTheme, locale, direction):
  - a `Provide<T>` element pushes the value while its children run `request_layout`, where
    `RenderOnce::render` executes, and pops it after;
  - resolution follows the documented order: explicit prop > nearest provider > component
    default.
- **Web feature mapping:**
  - `light-dark()` → per-Appearance tokens. `system` follows `window.appearance()`.
  - Hover/press overlay gradients → `Hsla` alpha compositing.
  - `color-mix` → Rust srgb/oklab mix.
  - `:hover`/`:active`/`:focus-visible` → GPUI states, plus our InteractionModality.
  - `:has()` and ancestor markers → state passed from parent to child at render.
  - Container queries → `container_query`. Media queries → platform settings and width
    `Adaptations`.
  - Transitions, `@starting-style` and WAAPI → `with_animation`, springs, and an
    `Animated<T>` keyed tween that honors reduced motion.
  - ARIA → AccessKit roles, labels and actions on element ids.
  - Intl/Temporal → icu4x + jiff. `intl-messageformat` → a small ICU MessageFormat
    interpreter over icu4x plurals and decimals.
  - Logical start/end helpers are used from day one, so RTL is a toggle later.

## Primitives (`rustryx-primitives`), each mapped to its upstream source and spec
| Primitive | Upstream source | Specs |
|---|---|---|
| context + size cascade | `SizeContext/`, `InteractiveRoleContext/` | `architecture/component-size-cascade.md` |
| interaction modality, focus ring | `utils/focusOutline.stylex.ts` | `architecture/interaction-modality.md` |
| press feedback | `hooks/usePressFeedback` | `architecture/press-feedback.md` |
| list / grid / tree roving focus, typeahead | `hooks/useListFocus`, `useGridFocus`, `useTreeFocus`, `useTypeahead` | — |
| combobox active-descendant | `Selector/hooks.ts` `useCombobox` | — |
| hotkeys | `hooks/useHotkeys` | — |
| focus trap | `hooks/useFocusTrap` | — |
| layer runtime | `Layer/useLayer.tsx`, `layerStack.ts`, `toastHost.tsx` | `architecture/layer-runtime.md`, `families/overlay-dismissal.md`, AST-003/027/090/116 |

The layer runtime covers:
- the `AstryxRoot` host: modal outlet, toast host, drawers;
- the Escape stack;
- outside press;
- the positioner: side/align/offset/flip/shift, viewport gutter, max-size caps;
- focus return, scroll lock, enter/exit motion, hover intent, the submenu safe triangle.

The remaining primitives:
- **Text editing engine:** built on GPUI's `examples/input.rs`. It covers IME,
  graphemes/words via `unicode-segmentation`, selection, clipboard, undo/redo, multiline/soft
  wrap, and a segment/mask hook. Follows `IME_GUARD_DESIGN.md`, AST-109/117/118.
- **Virtualization:** `virtualization/`, `architecture/list-windowing.md`.
- **Reorderable:** AST-103.
- **Announcements:** AST-086.
- **i18n runtime:** `i18n/`, `architecture/internationalization.md`.
- **Motion and gestures:** `motion/`, `gestures/`, `dragToSnapPoints/`, `animator/`,
  `keyboard/`. Ported in M11.

## Per-component porting recipe (repeat ~300×)
1. `cargo xtask parity <Name>` prints the manifest entry: props, defaults, theming targets,
   examples.
2. Read the upstream material:
   - `packages/core/src/<Name>/*.tsx`;
   - `docs/specs/components/<Name>/<Name>.spec.md` (FR/AR tables);
   - the family contract in `docs/families/`;
   - Playwright a11y and interaction specs in `__tests__/`.
3. Implement `rustryx-components/src/<name>/`:
   - every prop, or a waiver with a reason in `parity.toml`;
   - token styles and theming targets;
   - keyboard behavior via actions, `key_context` and default keybindings;
   - AccessKit roles from the AR items.
4. Write `#[gpui::test]` tests per FR, with simulated keystrokes and clicks and state asserts.
5. Build the gallery page from `packages/cli/assets/templates` blocks: Default plus a Theme
   Sheet of variants × sizes × states.
6. Compare against Astryx Storybook (`pnpm storybook` in `../Astryx`) in light and dark,
   neutral plus one other theme.
7. Mark the component done in the parity tracker. Page templates are ported as soon as their
   components exist.

## Milestones (dependency-ordered; each ends green on Windows, Linux and macOS CI + wasm build)
- **M0 Bootstrap & spikes**
  - `git init`; workspace, toolchain, pinned GPUI; gallery opens on Windows, runs in the
    browser, builds on Linux CI (GitHub Actions).
  - Spikes:
    - (a) `Provide<T>` context reaches `RenderOnce` children;
    - (b) `use_keyed_state` uncontrolled state;
    - (c) a deferred+anchored popover with flip;
    - (d) an AccessKit role visible in Accessibility Insights / Narrator;
    - (e) TTF and variable-font weights on Windows and web;
    - (f) keystroke simulation in `#[gpui::test]`;
    - (g) `examples/consumer` with rev alignment and the `[patch]` recipe.
  - Fallbacks get decided if any spike fails.
- **M1 Theme pipeline:** export scripts, codegen and drift check; `rustryx-theme` runtime
  (Appearance, registry, scopes, MediaTheme, color math, adaptations, overrides);
  `rustryx::init`; fonts and icons registered.
  - Exit: the gallery Tokens page renders every theme in both modes and matches Storybook.
- **M2 Primitives I + foundations (done, 2026-11-24):** context, direction, modality and
  focus ring, press, overlays, hotkeys, a11y helpers, i18n runtime + catalogs, link handler.
  - Carried into later milestones, recorded as `RustApi::Pending` in each doc: tooltips and
    the Timestamp hover card (M5). Banner's and Thumbnail's controls became IconButtons in M3.
  - Components: Text (truncation), Heading, Stack/HStack/VStack/Center/Grid/Divider/AspectRatio,
    VisuallyHidden, Icon, Spinner, Skeleton, Badge, StatusDot, Kbd, Code, Blockquote,
    Citation, Avatar(+Group), Card, Section, EmptyState, Thumbnail, Timestamp, Timer,
    ProgressBar, Banner.
- **M3 Actions & simple controls (done, 2026-11-24):** list focus and typeahead.
  - Primitives: Tab/Shift+Tab traversal (`rustryx::init`), `control_focus`, `ListKeys` and
    `ListFocus` (roving tab stop, `on_move`), `RovingScope` (one tab stop among arbitrary
    controls), `Typeahead` (ICU4X folding).
  - Components: Button (all variants, loading, icon-only, href, clickAction), IconButton,
    ToggleButton(+Group), ButtonGroup, Link, SegmentedControl, CheckboxInput/List, RadioList,
    Switch, Slider, Indicator, Token, ClickableCard, SelectableCard, Collapsible(+Group),
    Toolbar, Breadcrumbs, Pagination, Stepper/Step, TabList.
  - Pulled forward because M3 components need them: Field and FieldStatus (from M4), and
    Item's core (from M6; swipe actions wait for M11).
  - Carried into later milestones, recorded in each doc: TabMenu and BreadcrumbItem
    menus (finished in M5 with DropdownMenu), Pagination's page-size selector (finished
    in M6 with Selector); the SegmentedControl lens (landed in M11 stage 2) and Item swipe actions (M11 stage 5). Tooltips, InfoTips, disabled messages and Stepper's on-track and compact
    modes were finished with M4.
  - A gallery test renders every page, so an example that panics fails `cargo test`.
- **M4 Editing engine & fields (done):**
  - GPUI fork patch R6 (ARIA states: disabled, read-only, required, invalid, busy, modal,
    multiselectable), adopted by every control.
  - Primitives: `editing` (EditBuffer: graphemes, words, selection, IME composition,
    undo; TextEditState: the IME client, editing actions and key bindings, mouse
    selection, masking, insert filters, paste/focus/blur/key callbacks; the editor
    element: wrapping, selection, caret blink, scrolling).
  - i18n: locale number parsing (`parse_number`, `editable_number`, `number_symbols`) and
    `conjunction` lists.
  - Components: TextInput, TextArea, NumberInput, InputGroup(+Text), FormLayout, FileInput,
    Field (attached, detached and tooltip status), Pagination's input box.
  - GPUI fork patches R7 (display contents, grid tracks: FormLayout's horizontal-labels
    grid), R8 (browser files: FileInput on the web) and R9 (`aria-current`).
  - Pulled forward from M5 to finish every M3 and M4 prop: the anchored-layer runtime
    (`position_layer`: flip, slide, RTL; `anchored_layer`), Tooltip (hover delay and
    bridge, focus and touch triggers, controlled and pinned modes) and InfoTip, wired into
    every `tooltip`, `labelTooltip`, `disabledMessage` and tooltip-status prop, Slider's
    value tooltips, ProgressBar marks, Thumbnail labels and Text/Heading truncation.
  - Also finished: Stepper's on-track indicators, compact horizontal mode and fill
    sweep; CheckboxList/RadioList container and control styles.
  - Inline text flow (fork patch R10): a Text's text, inline Texts and Links share
    its lines, breaking at UAX #14 opportunities; a Link wraps inside itself and hovers,
    presses and takes focus as one; any other element is an inline box on the baseline.
    Text `display`, Center `isInline`.
  - Text `hasCapsize`: the box trimmed to cap height and baseline from font metrics.
  - Spell checking (`rustryx_primitives::spell`): the Windows system checker, Hunspell
    dictionaries elsewhere; misspellings get a wavy underline once a field has had focus.
    Suggestions and "Add to dictionary" came with ContextMenu (M5).
  - Touch keyboards (fork patch R11): `inputMode`, `enterKeyHint`, `autoCapitalize`,
    `hasAutoCorrect` and `hasSpellCheck` reach the web's IME mirror; NumberInput asks for
    the number pad.
  - Carried into M8 and done there: FormLayout's `defaultEntryErrorBehavior` readers.
- **M5 Layer runtime & overlays (done, 2026-11-25):** Popover (done: focus region through fork patch R12,
  focus entry and return, light and Escape dismissal, the disclosure contract with its
  trigger; its sheet presentations wait for BottomSheet), HoverCard (done: Tooltip's
  engine with a card surface; Timestamp's copyable hover card), Overlay (done), Dialog
  (+Header, imperative; done: modal layers drawn above earlier ones, purpose-based
  dismissal, focus entry and return), AlertDialog (done), BottomSheet (+Switcher; done:
  snap points, drag and swipe-to-dismiss from the grab handle), Drawer (+Header; done),
  Popover's sheet presentations (done), Toast (+viewport/queue; done).
  - Lightbox and `use_lightbox` (done): galleries that page by button, key or drag (40px
    apart); drag down to close; zoom by key, double click, Ctrl+wheel or trackpad pinch
    (with UIKit's overshoot and release), pan with rubber-band edges; the caption band
    with "more"; touch taps that hide the controls, and the touch exit. The zoom math
    (`zoom_stage.rs`) ports upstream's with its tests. Video waits for MediaPlayer's
    decoder (M13); until then a video item opens in the system player.
  - CommandPalette and its parts (done) on `search::SearchSource`, which M6's Typeahead
    and Tokenizer will share: async answers with stale ones dropped, partial lists, a
    failed answer as an empty one, groups, the result keys kept in the query field, picker
    mode, announcements.
  - Menus (done): DropdownMenu with every part (items, checkbox and radio rows, sections,
    dividers, submenus), MoreMenu, ContextMenu, TabList's TabMenu and BreadcrumbItem
    menus, all on one menu list.
    - Keys: arrows wrap, Home/End, PageUp/PageDown by the visible rows, typeahead;
      disabled rows are reached and stay inert; Tab leaves the menu.
    - Pointer: rows take focus under the pointer; submenus open on hover with the safe
      triangle and the 150/200 ms delays.
    - The press model: the trigger opens on press-down and the release picks the row
      under it once settled; a right press does the same for a ContextMenu.
    - Drill-in submenus behind a Back row; the sheet presentations as touch rows.
    - Header and footer regions make the menu, or a submenu's flyout, a modal dialog.
  - Text fields gain the browser's context menu, which GPUI lacks: spelling suggestions
    for the word under the pointer, "Add to dictionary", Cut, Copy, Paste and Select all.
- **M6 Collections (done):** combobox, virtualization, tree/grid focus, reorderable.
  - Components: List, Item, Selector, MultiSelector, Typeahead, Tokenizer, ComplexSelector,
    TreeList, OverflowList, MetadataList, PowerSearch.
  - Selector and SelectorOption (done): the input, secondary and ghost triggers; options,
    sections and dividers; the combobox keys (`selector::combobox`, FR8 opening
    highlight); closed-trigger typeahead that picks and announces; search with counted
    announcements (FR9); the highlight that follows its option (FR10); the selected
    option over the trigger, clamped to the window (FR2, through
    `AnchoredLayer::position_with`); the press model (FR7); read-only (FR6), loading
    (FR5), clear, changeAction, the bottom-sheet presentations (FR4), focus return
    (AR2) and the keyboard ring (AR5).
  - GPUI fork patch R13 (active descendants across layers): a popup's option is its
    combobox's active descendant.
  - Pagination's page-size selector (done), which closes the M3 item; `page_href` now
    receives the page size, as upstream's `getPageHref(page, pageSize)`.
  - List and ListItem (done): density, dividers, markers (disc, circle, numbers in one
    shared column, task boxes for Markdown), the four edge treatments against the host's
    padding and corners (FR1-FR8), the inline clip (FR9), the touch hit band (FR10) and
    press fade (FR11), and row menus with a "More actions" path (FR13). Hosts (Card,
    Section, Dialog, BottomSheet) now publish their corners and each child's place
    (`ContainerCorners`, `ContainerChild`) besides their padding.
  - Item's remaining props: `interactiveRef` (`Item::interactive`, a delegate control),
    `aria-current` on a selected interactive row; swipe actions wait for M11.
  - MetadataList and MetadataListItem (done) on R7 grid tracks; OverflowList (done) with
    upstream's `computeOverflow` fit over a hidden measuring copy.
  - Carried: List's and TreeList's `animatedLayout` (with TreeList's expand glide, FR8-FR9), like Collapsible's; landed in M11 stage 2.
  - Typeahead, BaseTypeahead and TypeaheadItem (done) on `search::SearchSource`: the
    threshold and debounce (FR2), stale answers dropped and answers kept through a
    dismissal (FR3), partial lists that keep their rows and highlight (FR10), grouped
    results and the announced empty message (FR4), wrapping keys (FR5), the listbox and
    dialog menus with `TypeaheadController` (FR13-FR16), the selected Token with edit
    mode and Backspace (Typeahead FR8, FR12), focusable-disabled fields (FR9).
  - Tokenizer, inline presentation (done): tokens with remove and Backspace, chosen items
    never offered (FR13), the focus list kept open across picks (FR14), the create row,
    `max_entries` with the field kept mounted (FR1, FR15), Clear all, the folded
    `UnfocusedInline` and `UnfocusedLayer` overflow (FR3), announcements, and
    `TokenizerController` (focus, blur, open, close).
  - Tokenizer, bottom-sheet presentation (done): the trigger field with display-only
    tokens (FR17), one tall sheet with its bordered search, checkbox rows over a draft
    in stable order, the Create row, 50-row batches, the pinned footer, Clear all and
    discard confirmations, and Save reporting the last edit that holds (FR18-FR27).
  - MultiSelector (done): count, labels and badge triggers (input, secondary, ghost),
    a caller's trigger (`render_trigger`) and `MultiSelectorController`, checkbox rows
    with select-all, sections and dividers, search with the Create row, the selection
    order fixed at open, the grid popup for options with actions (arrow keys reach an
    action cell; Enter presses its control), announcements, busy and read-only states,
    and the shared sheet presentation (FR1-FR18). Selector and MultiSelector share the
    panel's search row (`selector::search_row`).
  - ComplexSelector (done): the combobox trigger (input, secondary, ghost) or a caller's
    control, and a dialog popover (the ported Popover) around the caller's content, which
    gets the value, a commit helper (`on_change`, then `change_action` with the value shown
    while it runs), a close helper and the shell's state; ArrowDown opens, the content or
    `ComplexSelectorController` closes, every route reports through `on_open_change`, and
    focus returns to the trigger only when it would be lost (FR1-FR13).
  - PowerSearch, stage A (done): the model (`power_search::model`), the config builder
    with `apply_filters` (upstream `usePowerSearchConfig`), value and token text, and the
    main field's rows: fields, field-and-operator and field-prefixed value rows, the
    content search, and FR27's value-only rows with FR29's order, per-field cap and
    "More" rows. Stage B (done): the value editors (the date and time ones since
    M8), `PowerSearchFilterEditor`
    (field, operator and value; Delete, Cancel, Apply; Enter and Escape; focus starting in
    the value; nested filters on a TreeList), and the field: filter tokens named by their
    text with their editor (FR24), the editor popover 400-720 px wide at the nearer edge of
    its opening control when capped (FR1-FR9), read-only fields and filters (FR22), Clear
    all keeping read-only filters (FR23), the result count (FR19), FR28's held source rows,
    `components` overrides and `PowerSearchController`. Next: the sheet flow (stage C), which
    starts with BottomSheet's stack (done: covered sheets recede a step and leave the
    stack's one dim to the top sheet, BottomSheet FR5-FR6; Escape reaches the top sheet
    and focus returns into the revealed one, FR7, FR9). Stage C so far: the adaptive
    resolution and its hold while the flow is open (FR10), the trigger field (FR11), the
    Filters sheet over a draft with rows, remove actions, the empty state, Clear all and
    discard confirmations and Done's replay (FR12, FR15b, FR15c), Add filter's grouped
    and searchable fields (FR13) and the value step with its Operator group and choice
    lists (FR14, FR17), Add filter's content search with its inline suggestions and
    FR30's value-only rows and "More" rows (FR13, FR30), nested groups in the value step
    (FR14), numbers staged as they are typed (FR17), FR16's focus rules (through the new
    `rustryx_primitives::request_focus`), and the result count's announcement in both
    presentations (FR19), and "More" rows carrying the typed text into the editor they
    open (a text field's value, or a search editor's opening query: BaseTypeahead FR18,
    Tokenizer FR31, built here though upstream lists FR31 as an implementation gap),
    with a people field's "More" row opening its Tokenizer sheet directly (FR29, FR30).
    PowerSearch is done; its date and time values came with M8 (stage 8).
  - TreeList (done): data-driven rows with chevrons, guides, start and end content,
    density and variants; row actions (FR7); the WAI-ARIA tree keys as the
    `rustryx_primitives::tree_focus` primitive (upstream `useTreeFocus`) with one tab stop
    and typeahead (AR1); focus kept when a branch collapses around it (AR2); and the
    theme's `tree-disclosure` mark (FR10). Theme indicators (`indicator::set_theme_indicator`,
    Indicator FR7) also give Spinner a theme's `spinner` picture.
  - Long-list windowing (done): `rustryx_primitives::list_window`, upstream's one private
    windowing module (`virtualization/`, `architecture:list-windowing`). The fixed-pitch
    window with four rows of overscan, the range over items of varying size, first-visible-key
    anchoring and the focus island are ported with upstream's tests. The record's FR1-FR4,
    where upstream has gaps, are built too: the end (follow) and given-item anchors,
    measured rows of varying size, and container and page scroll (`WindowedList` reads its
    place under every clip above it and moves the scroller it sits in, its own or the
    page's `ScrollHost`, which the gallery provides). Both axes, with the inline insets and
    right-to-left. Table's row and column virtualization (M7) are its consumers; Selector
    renders every option, as upstream's does. INV5's byte budget measures a JavaScript
    bundle and has no Rust counterpart.
  - Reordering (`reorderable::create_reorderable`, AST-103), List its first adopter: the
    handle (a toggle named "Reorder" and the row's label) ends each keyed row the object
    accepts (FR1, FR2, FR5); a drag from it with the source dimmed in place, the row
    riding the pointer, upstream's drop-position rule and accent line, edge autoscroll on
    UIKit's measured steps, one report at the drop, and its announcements (FR3); reorder
    mode by click, Enter or Space, the arrows moving a place with each move reported and
    announced with its neighbours, refusals past rows that stay at the ends, the mode's
    line and its hint of buttons, Escape or Done (FR4); `start(key)` (FR4a); and
    `labels` (FR1, an upstream gap). Also built though upstream has not: `feedbackBehavior`'s
    shift (FR9: the midpoint rule, the passed items taking the next slots, the insertion
    line again under Reduce Motion; the slide itself waits for the motion layer, M11),
    `positions` (FR1: the nearest given slot, or FR9's rule over them; another length is
    ignored) and `attach` (FR4b: `ReorderAttachment` wraps an app's own container, items
    and handles, with the layout read from the items' boxes, so a row moves by Left and
    Right and a wrapping grid by all four arrows with its row and column announced, and a
    move the app does not apply is refused). A tree's `{parent, index}` moves wait for a
    tree collection that adopts the object; none does upstream, TreeList included.
  - `useKeyboardHint` (`keyboard_hint::use_keyboard_hint`), which no earlier milestone had
    ported: the arrow-key hint on keyboard entry into TabList, Toolbar and SegmentedControl,
    gone at the first arrow, Escape or focus leaving, not shown again, in the anchored hint
    layer reorder mode shares. GPUI tells no element's bounds by its focus, so it anchors
    to the focused control's focus ring, which records where it draws. Carried from People:
    AvatarGroup's one tab stop across its interactive members with wrapping arrows, Home
    and End (FR4) and its spoken hint (FR5), interactive Avatars taking focus, and
    AvatarGroupOverflow's `onClick` and `children`.
- **M7 Table (done, 2026-11-25):** BaseTable/Table parts plus 14 plugins as a trait-based pipeline:
  columnResize, columnSettings, filtering, groupedRows, infiniteScroll, pagination, rowExpansion,
  rowIndex, rowStatus, selection, sortable, stickyColumns, tree, virtualization.
  - Table and its parts (done): `table::Table<T>` over any `TableRecord` (a typed row, or the
    `Record` map), columns with `proportional`/`pixel` widths and their floors (FR13), row
    identity (FR16), the default cell text with missing values empty (FR25) and generated
    columns; the `TablePlugin<T>` trait with every transform, the header cell's slots and
    FR9's ordering, row and render contexts (FR17), a loading source (FR22) and context-menu
    actions gathered into one menu per header cell and per body cell; density, dividers, stripes,
    hover, vertical alignment, wrapping or truncating text with the default cell's tooltip,
    the named scroll region that becomes a tab stop and scrolls by keys (FR1), container
    bleed, row indexes and the empty state (FR8). A data-driven table lays out as one fixed
    grid template per row; children mode (`Table::composed` with TableHeader, TableBody,
    TableFooter, TableRow, TableHeaderCell and TableCell) as one shared grid whose columns
    fit their content (FR24). Themes' even-row stripe (`:nth-child(even)`) now maps to the
    row's `parity`, in codegen and at run time.
  - Sorting (done): `TableSortable` (upstream `useTableSortable`, FR5) wraps each sortable
    column's label in a sort control with its indicator, the multi-sort priority (its
    description too) and the header's sort actions; a press cycles ascending, descending,
    unsorted, and Shift adds a key. The header's `aria-sort` needed fork patch R14.
    `use_table_sortable_state` owns the state (or follows the caller's) and sorts rows
    stably, missing values last, numbers by value, the rest by the locale's numeric
    collation (`I18n::compare`, on `icu_collator`). A theme's `componentIcons` slots now have
    a registry (`icon::set_component_icon`; `table-sort-indicator` its first slot). Under
    truncation a cut heading shows in full while keyboard focus is in its header.
  - Selection, activation, row status and row numbers (done): `TableSelection`
    (`useTableSelection`) adds the 36 px checkbox column with select-all and publishes each
    row's selected state; `use_table_selection_state` keeps the keys (its own, or the
    caller's), with select-all keeping frozen rows; `TableSelectionToolbar` shows the count
    and clears the whole selection. One resolver now paints a row from every plugin's state
    (FR21): selection's wash, then the active fill, hover and the stripe.
    `TableActivation` (`useTableActivation`, built from its accepted contract, FR1-FR12)
    makes flat product rows with a canonical `id_key` tab stops whose primary click or
    non-repeated Enter or Space asks for activation; the active row carries
    `aria-current`, a fill and an inline-start marker, and a second whole-row owner, an
    invalid key or a press on a nested control leaves it inert. `use_table_row_status` and
    `TableRowIndex` (`useTableRowIndex`) add the status gutter and row numbers. Cells and
    body transforms receive rows as `TableItem` handles a callback can keep.
  - Pagination, filtering and infinite scroll (done): `TablePagination`
    (`useTablePagination`, with `paginate_data`) places the Pagination controls above,
    below or around the table and hides them for a single page. `TableFiltering`
    (`useTableFiltering`) resolves each column's `filter` against a PowerSearch config and
    renders the operator's control, in a popover behind a funnel button (Apply and Reset
    over a draft) or inline below the label; `use_table_filter_state` keeps the filters and
    `to_search_filters` turns them into PowerSearch filters for `apply_filters`.
    `use_table_infinite_scroll` adds the sentinel and Load more button after the table: a
    request latch, completion after the caller's loading flag clears, rearming while the
    sentinel stays in view, a failure pausing automatic loading, and focus handed to the
    table's region when the last batch removes a focused button. A table counts a plugin's
    loading only for flat product rows (FR22).
  - Tree, grouped rows and row expansion (done): `use_table_tree_state` flattens nested
    rows to the visible ones (cycles skipped, siblings sortable, its own expanded set or
    the caller's); `TableTreeData` puts the indent and expander on the tree column, an
    expand-all toggle in its header, and names each expanded row's children with
    `aria-controls` (fork patch R15, named nodes). `use_table_grouped_rows` heads each
    group with a synthetic row through a new row plan (`TablePlugin::row_plan`): product
    rows by index with a plugin's synthetic rows among them. `TableRowExpansion` adds the
    chevron column, the detail panel that takes its row's divider (FR5) and the toggle in
    every cell's menu; each body cell now has its own right-click menu, as upstream's
    TableCell does (FR4). The glide (FR15) landed in M11 stage 2.
  - Column settings, sticky columns and column resize (done): `TableColumnSettings` and
    `use_table_column_settings_state` choose and order the columns (always-visible ones
    stay). `TableStickyColumns` pins contiguous runs to either edge: with no `position:
    sticky` in GPUI, a pinned cell follows the region's sideways scroll, paints over the
    cells under it with an opaque base and its row's fill, and casts a shadow while
    content is under it. `use_table_column_resize` puts a boundary at each resizable
    column's edge, drawn deferred through the body rows (FR2): hinted while the pointer is
    in the header row, accent under the pointer, on focus or in a drag, quiet while the
    region scrolls (FR10); a drag or the arrow keys resize, a proportional column trading
    width with its neighbor; it announces a splitter with the rendered width (AR7, AR8).
  - Virtualization (done): `use_table_rows_virtualization` windows flat rows with valid
    keys and default or fixed-height cells (selection, row numbers from 1) on
    `list_window`'s `WindowedList`, inside the table's own block viewport sized by its
    parent: overscan, a focused row kept as an island, the first visible row anchored,
    truthful row indices and count (FR2-FR8, FR10); taller equal rows become the pitch
    (FR17), and anything else (wrapping, custom cells, invalid keys, non-flat rows)
    renders every row (FR14, FR6). `use_table_columns_virtualization` mounts only the
    columns near the inline viewport, plus pinned columns and a focused cell's; an
    unmounted column keeps its grid track. Product rows are built by one `RowBuilder` that
    the full and windowed bodies share.
- **M8 Dates (done, 2026-11-25):** calendar systems (jiff + icu4x, AST-111), Calendar, DateInput (segmented),
  DateRangeInput, DateTimeInput, TimeInput.
  - Stage 1 (done): calendar systems and Calendar. `rustryx_i18n::date` ports
    `plainDate`, `calendarSystem`, `calendarDateParser`, `dateParser`, `timeParser` and
    `timeFormat`: ICU4X's `icu_calendar` does Temporal's arithmetic (month codes,
    constrain and reject) and `icu_datetime` writes Intl's text, read as parts. The typed
    date parser learns each locale and calendar from that output and passes upstream's
    round-trip matrix (every calendar, native locales, English and Swedish, 1900-2100,
    FR9-FR14). A locale's `-u-ca-` keyword never picks a calendar, Timestamp included
    (FR2). `tools/export/export-cldr.mjs` exports upstream's weekday-header and
    month-capital tables and Intl's calendar and week-field names into `spec/cldr.json`.
    Calendar: one or two APG month grids, a roving tab stop per month, the keyboard model
    resolving its target day by date (arrows skip disabled days and cross months, Page
    keys step calendar months, Shift+Page calendar years), single and range selection
    with spans and announcements, week numbers, bounds, constraints, the handle, theme
    targets (`calendar`, `calendar-nav`, `calendar-day`, `calendar-range`,
    `calendar-range-preview`), and the public `use_calendar_days`,
    `use_calendar_navigation` and `use_calendar_constraints`.
  - Stage 2 (done): DateInput's pointer field. Typed entry in the field's calendar
    (`date_input/typed.rs`, upstream `useTypedDate`): a complete date reports once per
    typing session, two-digit and omitted years wait for Enter or blur, Gregorian text only
    `parseDateInput` reads commits at Enter or blur, rejected text stays with its own message
    (unreadable, nonexistent, out of range, unavailable) and `on_entry_error_change`
    (AST-111 FR9-FR14, AST-117, AST-118). `field/entry_report.rs` is upstream's
    `useEntryErrorReport` and `useValueReplacesEntry`, shared with TimeInput and
    DateTimeInput, and FormLayout's `defaultEntryErrorBehavior` now has its reader. The
    calendar popover opens from the toggle, a press in the input, ArrowDown or Alt+ArrowDown
    (keeping the caret), closes on a pick, Escape, an outside press, or focus leaving the
    field and calendar (FR8, FR9). Clear, `changeAction` with the busy state, disabled with
    its reason, the format hint and calendar description (AR9), InputGroup membership, and
    AST-043's presentation vocabulary (`date_input/presentation.rs`); the sheet and native
    surfaces are stages 6b and 7.
  - Stage 3 (done): TimeInput's typed field (`time_input/`): a draft that commits as soon
    as it parses to an in-range time, in the locale's digits, separators and day periods
    (FR3), ArrowUp and ArrowDown stepping by `increment` from the value or now with a
    polite announcement (FR4), the locale's hour cycle or `hour_format` with the format
    hint (FR5), Enter and blur commits that keep a rejected draft (`time_input/typed.rs`,
    upstream `useTypedTime`, FR13-FR15), clear, `changeAction`, disabled with its reason,
    and InputGroup membership with its status announced through the shared channel (FR10).
  - Stage 4 (done): DateTimeInput's pointer field (`date_time_input/`): a date segment on
    DateInput's typing session (now `date_input/segment.rs`, shared) and a time segment on
    TimeInput's, one combined value (a time before any date emits nothing, a new date keeps
    the time clamped into a bound on that day, FR2, FR6), the calendar popover, the optional
    preset-time listbox limited to the day's bounds with its keyboard (FR7), the time arrows,
    the date segment's message first with the time rejection through its own alert (FR16),
    clear, `changeAction`, disabled and the wrapping two-segment row (FR5).
  - Stage 5 (done): DateRangeInput (`date_range_input/`): the trigger button named by its
    label and range, with each end written in the calendar and the year only when needed
    (FR6), the range Calendar popover, presets as a labeled group of buttons whose applied
    preset is current and whose out-of-bounds or out-of-span preset is disabled but focusable
    (FR2, FR3, AR1-AR3, ORD1, ORD2), the presets beside the calendar or stacked above it in a
    wrapping row whose divider shows only between the parts (FR5), clear, `changeAction`
    and disabled. Escape drops a range in progress and leaves the popover open.
  - Stage 6a (done): the picker wheels and TimeInput's bottom sheet.
    - Pulled forward from M11 into `rustryx_primitives`: `motion` (closed-form springs,
      UIScrollView's decay, projection, rubber band and the UIKit tables the wheels read)
      and `gestures::VelocityTracker`.
    - `wheel/`: the shared rules (`wheelOptions`), the release physics (`wheelPhysics`) and
      one `Wheel` element: UIPickerView's column under a finger (a claimed touch drag or a
      mouse pan, UIKit's coast, snap and rubber band, spring turns, loops, a notch per row,
      a trackpad's pan) and the snapping scroll column under a fine pointer (wheel and
      trackpad scrolling, mouse drags, the quiet-period settle, the tipped rows). Rests on
      a disabled row travel on (DateInput FR13), outside changes turn (FR14), keys step
      in time order and across the loop's seam (FR17), no row is marked while the touch
      column moves (FR18).
    - TimeInput's sheet (`time_input/sheet.rs`, `wheels.rs`, `wheel_rules.rs`): the
      read-only combobox, the BottomSheet of wheels with Save, UIDatePicker's TimeWheels
      under a finger (the AM/PM wheel follows the hour across 11 and 12, the minutes loop
      and keep the hour) and one-column-at-a-time wheels under a mouse (FR7).
    - `coarse_primary_pointer` (`rustryx_primitives::modality`): upstream's
      `(pointer: coarse)` remembers the last pointer through key presses, so typing never
      flips a field's surface.
  - Stage 6b (done): DateInput's bottom sheet (`date_input/sheet.rs`): the read-only
    combobox (opened by ArrowDown, Enter or Space, FR8), the month model of any calendar
    (`month_model.rs`, FR21), the month pager (`month_scroller.rs`: six-row month grids drawn
    around the shown month, swipes and trackpads settling onto a month, the day grid's keys
    moving by date across months), the month and year wheels (`month_year_wheels.rs`, leap
    months by name, era labels by the kept day), the header (the month-and-year toggle, arrows
    that hide at the range's ends and hand their focus on, FR22, Reset) and the weekday row
    (FR19). A tapped day commits and the sheet stays open (FR9); under a finger the wheels move
    a chosen date, keeping its day (FR23).
  - Stage 6c (done): DateTimeInput's bottom sheet (`date_time_input/sheet.rs`): two read-only
    segments opening one sheet with a Date and a Time panel (a SegmentedControl switches
    them; "Save date" moves on to the time and its segment takes focus). The Date panel is
    DateInput's touch calendar, the Time panel TimeInput's wheels. A day keeps the time,
    clamped into a bound on that day; a time chosen before any date waits as a draft (FR2,
    FR6). Only disabled and loading lock the sheet; a pending Action still edits (FR9).
    Under a finger the month wheel moves a chosen date, keeping its day and time (FR14).
    SegmentedControl's segments now honour `request_focus` and carry debug selectors.
  - Stage 8 (done, ahead of stage 7): the carried items.
    - PowerSearch's date and time values: TimeInput for `time`; a calendar day as its day
      in `timezoneID`, else UTC, stored as that day's midnight (FR25), or an instant's
      wall-clock date and time in `timezoneID`, else the viewer's zone (FR26); a date range
      as a DateRangeInput, or an inline range Calendar in the sheet (FR17), each part a
      day. Tokens, rows and labels write the value in the provider's calendar and zone.
      `timezone_id` reaches the editor, the sheet and its trigger.
    - Table filtering's `date_absolute` and `time` controls: DateInput and TimeInput
      keeping ISO values.
    - FormLayout's `defaultEntryErrorBehavior`: read by DateInput, TimeInput and
      DateTimeInput since stages 2 to 4.
    - `rustryx_i18n::datetime`: `day_of_instant`, `midnight_in_zone`,
      `wall_clock_in_zone`, `instant_in_zone`.
  - Stage 7 (done): the platform's pickers, through fork patch R16 (`b39b0e1`).
    - `Window::show_native_picker` and `native_picker_supported`: the Common Controls
      month calendar or date-time picker in a popup below the field on Windows, the
      browser's `<input type=date|time|datetime-local>` picker on the web, and none
      elsewhere, where `Native` resolves to the pointer's Astryx surface (KNOWN_ISSUES).
    - `date_input/native.rs`: the shared native segment (a press, Space, ArrowDown or F4
      opens the picker over the box; Enter and blur commit) and `NativeDateRejection`
      (upstream `useNativeDateRejection`): a refused date is held until Enter or blur, a
      new value ends it, and a caller's error message repeats once through the alert.
      DateInput's native field commits through `min`, `max` and `dateConstraints`,
      clears without taking focus back, and keeps its picker through a pending Action
      while refusing its commits (FR5, FR11, FR12).
    - TimeInput's native field keeps the field's own status: it steps whole minutes
      (upstream's `step=60`), and a pick outside the bounds is a surface rejection, shown
      at once under `Complete` and otherwise at Enter or blur. The adaptive and
      deprecated policies keep the typed field with seconds or an increment (FR2).
    - DateTimeInput's native segments: a date picker and a time picker. The adaptive
      policies keep the Astryx time with seconds, an increment or preset times, and a
      time picked before any date waits for the date (FR2).
    - The web gallery reads its start state from the query (`?page=dates`), and
      `cargo xtask gpui-local` now patches `gpui_web` too.
- **M9 Shell & navigation:** AppShell, Layout, SideNav, TopNav, NavMenu/NavHeadingMenu,
  NavItem, NavIcon, MobileNav, Outline, Resizable, ScrollableArea (AST-025), Carousel,
  SnapPaging.
  - Stage 1 (done): fork patch R17 (`1aea36f`), the scrolling AST-025 needs from the
    platform. A scroll moves the innermost element that can take it and chains to its
    ancestor at the edge (FR14); `overscroll_contain` keeps it there; every scrolling
    `div` draws scrollbars with a draggable thumb and a paging track, auto-hiding where
    the platform does (FR15), styled by `scrollbar_thin`, `scrollbar_none` and
    `scrollbar_color` (CSS `scrollbar-width` and `scrollbar-color`). Every scroll region
    already ported gains them; TabList's strip hides its bar, as upstream's does.
  - Stage 2 (done): ScrollableArea and `useScrollableArea` (AST-025).
    `rustryx_primitives::scroll_area` is the hook: the requested logical axes, the
    effective-axis and edge state measured after each layout and published at most once
    a frame when it changes (FR4-FR9, PR1), a named tab stop only while a requested axis
    scrolls that keeps focus when the overflow goes (FR12-FR13, AR1-AR2), the scrolling
    keys (arrows, Page, Home, End, and Space from the viewport) passing on at an edge
    (FR14), and `overscroll: contain` on the effective axes. ScrollableArea composes it
    with a real content box (FR2), padding that the box publishes as container inset and
    `full_bleed` for the viewport (FR5), the neutral thumb under a fine pointer (FR3) and
    the `scrollable-area` theme target.
    - Carried in: Table's scroll region gets the shared edge fade under a coarse pointer,
      off on the edges its pinned columns mark (FR22, FR19), and contains sideways
      scrolling. Tokenizer in an InputGroup now scrolls its tokens in one track, with a
      hidden scrollbar, faded edges and keyboard focus revealing its token, as upstream's
      `TokenTrack`.
    - The gallery has a Shell page for M9.
  - Stage 3 (done): Resizable (`resizable/`). `use_resizable` (and
    `use_resizable_regions` for named regions) ports `createResizable`'s model: pixel,
    exact-percentage and one-bound percentage sizes resolved against a container
    (`ResizableBasis` and its probe) or the window (FR5, AST-010), the maximum winning
    a conflict (FR6), a default that resolves once, snaps, collapse below the threshold on
    a lift (with the release velocity's projection) or a key step, controlled and
    uncontrolled collapse, `collapse`, `expand` and `resize`, and `autoSaveId`
    persistence written once a person resizes and once per gesture
    (`rustryx_primitives::storage`: localStorage in a browser, a JSON file natively).
    `ResizeHandle` is the APG window splitter: the separator's value, bounds and
    "Collapsed" text, the grab zone, the grip pill and its placement, inline or overlay,
    the divider, a pointer drag inverted under right-to-left (FR3), the arrow keys with
    snap steps, Home, End, Enter and a double-click collapse, disabled with its tab stop,
    a lost release cancelling the drag, and the `resize-handle` and `resize-handle-pill`
    targets (FR1-FR4, FR7, FR9, AR1).
    - Carried to M11: the pane slide and the rubber-band overshoot (FR8, AST-105 FR9).
  - Stage 4 (done): Layout, LayoutHeader, LayoutContent, LayoutFooter and LayoutPanel
    (`layout/regions.rs`). The Layout escapes its parent's published padding, publishes
    none inside, and arranges the slots; each region insets per edge by the Layout-edge
    inset (`padding`, else the nearest padding container's, else step 4) or the inner
    inset, collapses beside a header or footer without a divider, and publishes what it
    applies. The divider default stops at a layer, as do the container kind and the
    padding container (`rustryx_primitives::provide_in_layer` and `use_layer_context`,
    upstream's layer-scoped contexts). Content and panels scroll on `scroll_area`,
    named only while they scroll; a panel takes a `resizable` region's size, draws its
    divider on its content-facing edge or overlaps the content by the inner inset, and
    sends focus to its handle when it collapses around it (AR2). Header, content and
    footer reflect the container (`card`, `dialog`, `bottom-sheet`).
    - Carried in: Dialog, Drawer and BottomSheet are padding containers, and
      DialogHeader is a LayoutHeader, so a dialog composes a Layout as upstream's does.
  - Stage 5 (done): NavIcon and NavHeadingMenu (`nav/`). NavIcon is the accent circle at
    a control's size, with no role, name or stop. NavHeadingMenu is one `menu` (none
    inside a heading's own menu) whose NavHeadingMenuItem rows register with it each
    frame: the arrows wrap through every row, disabled ones included, Home, End and
    typeahead move, Enter and Space choose, Escape closes the heading's popover; an
    enabled choice runs `on_click`, follows its `href` through the link provider, then
    closes; a press that lands on a row slides across the rows and acts on the one it
    lifts on, and a mouse released elsewhere dismisses (FR1-FR8). The heading contexts
    (close, dismiss, host) wait for SideNavHeading and TopNavHeading.
  - Stage 6 (done): SideNav (`side_nav/`). The nav landmark with a sticky top (header,
    top content), a scrolling list, and a sticky bottom (footer, then the collapse button
    and footer icons at the small size); `collapsible` (plain or controlled) and
    `resizable` (plain, configured, or a `use_resizable` region that owns the width and
    the collapse, FR7) both run on one region, with the overlay ResizeHandle at its end
    edge; render modes for AppShell's top bar and drawer. SideNavItem: icon and selected
    icon, `aria-current="page"`, end content and actions, nested items indented one
    `spacing-6` per level inside the row (FR3, FR4), collapsible groups with a chevron or
    an independent toggle; in the rail only items with icons show, a leaf with a tooltip
    and a parent opening a flyout of its children (FR2). SideNavSection, SideNavHeading
    (links, the menu popover from the heading or its own trigger, NavHeadingMenu's close
    or dismiss by state) and SideNavCollapseButton (in the nav or controlled outside).
    - Carried to M11: the rail's reveal motion (FR6, AST-105).
  - Stage 7 (done): TopNav (`top_nav/`). The bar: heading and start content, end content
    at the inline end, or three regions around center content, wrapping when it runs out
    of room (FR3, FR4); start content wins over children (FR2); the phone's bar (heading
    and end content, FR5) and the drawer's content (FR6) for AppShell. One hover
    recognizer (`top_nav/hover.rs`, upstream `useMenuHover` with INV11's intent) drives
    every menu: an entry delay, an exit guard with the safe triangle, a 500 ms click
    guard, a reopen suppression, and the nav as a group, so moving from an open menu
    opens the next at once and opening one closes the others. TopNavItem (selected,
    disabled with its tab stop, icon-only, the drawer row that closes the drawer except
    after a modified link click); TopNavMenu (NavHeadingMenu rows with the 40 px icon box,
    per-item `close_on_select`, a mouse pick leaving it open); TopNavMegaMenu (a panel
    below the nav, aligned to the trigger's slot, two item columns and the featured
    content, light dismiss, the hidden close button, focus to its first link on a
    click-open, its fade and 4 px slide); TopNavMegaMenuItem and FeaturedCard (the
    decorative image, the "label →" link mirrored in RTL); TopNavHeading (its six
    configurations, the chevron named with the heading, the menu overlapping the block,
    headed by a button that closes it). NavHeadingMenu now keeps one roving tab stop.
    - Carried to M11: the drawer groups' height animation (TopNavMenu FR7, TopNavMegaMenu
      FR9).
  - Stage 8 (done): MobileNav and MobileNavToggle (`mobile_nav/`), with
    `app_shell::AppShellMobile` (upstream `AppShellMobileContext`, `useAppShellMobile`) that
    AppShell will provide. A modal layer on the shared modal pieces: the drawer slides in
    from its inline edge over the theme's overlay dim (FR7, FR13), at most 85% of the
    window wide (FR9), with a header (a string as a level-2 heading that names it, FR10)
    and close button above a scrolling navigation landmark (FR14). Controlled, or AppShell's
    state (FR2); Escape, the backdrop and the close button close it (FR4); the dialog closes
    by 250 ms while the drawer slides out inert (FR5); `side: auto` follows the opener's
    half of the window (FR8). The toggle shows only in AppShell's mobile layout (FR11).
    TopNav's drawer is now a MobileNav headed by its heading, and its phone bar carries the
    toggle (TopNav FR5, FR6); every drawer row closes the drawer through the context.
  - Stage 9 (done): AppShell and `useAppShellMobile` (`app_shell/`), with fork patch R18
    (`position: sticky`). The skip link, then a Layout of the header region (banner above
    the top nav, `role="banner"`), the side region and the main region (`role="main"`,
    `content_padding`, a scroll region in `fill` whose tab stop exists only while it
    overflows), then the drawer (FR1-FR5). `fill` fills its parent (the window, for the
    outermost frame); `auto` grows and its header sticks at the top of the page with the
    side region sticky below it (FR6). Variant backgrounds and the elevated content's page
    corner (FR7, FR16). Below the theme's width point (`widthBreakpoints`, now on
    `Theme`): the side nav leaves the inline region, the top nav becomes the phone's bar
    carrying the side nav into its drawer, or a side-nav-only bar with its toggle; the
    auto drawer, a node, or the config's content; `false` (FR8-FR12). It provides
    `AppShellMobile` (FR13) and resets the Layout contexts at its root (FR18). Slots are
    builders, since a nav draws more than once. SideNav's drawer is now a MobileNav, and
    its rows close the drawer. `defaultIsMobile` (an SSR hint) has no native form: the
    first frame reads the window.
    - Carried to M11: the content area's swap as the side nav collapses (FR17).
  - Stage 10 (done): Outline and `useOutlineFromDOM` (`outline/`), on in-page anchors
    (`rustryx_primitives::anchor`: a Heading with an id records its box and the scroll root
    it sits in, which AppShell's main region and ScrollableArea provide). Links indented by
    level, each in the Tab order, `aria-current="location"` on the current one, over a 2px
    track whose indicator slides to it (FR1-FR3, FR6, FR7). A link scrolls its heading
    smoothly to the scroll root's top below `offset` (at once under reduced motion);
    `on_navigate_start` and `on_navigate_end`, once, when it settles or the reader's scroll
    interrupts it; a second navigation ends the first; `scroll_on_click(false)` (FR4).
    Uncontrolled, the current heading follows the scroll on the activation line (FR5).
    `use_outline_from_container` lists the headings with ids inside a container.
    - Carried to M10: `useOutlineFromMarkdown`, which shares Markdown's parser and slugs
      (done in M10 stage 4).
  - Stage 11 (done): Carousel and `useSnapPaging` (`carousel/`). A row that scrolls sideways
    (Shift with the wheel too), with edge fades and previous and next buttons that hide,
    leaving no tab stop, when their direction runs out, a keyboard-pressed one handing
    focus to the row (FR1-FR4); wrap-around; the handle's `scroll_next`, `scroll_prev`,
    `scroll_to` and `can_scroll_*`. GPUI has no CSS scroll snap: the stops are computed
    as upstream's (`carousel/stops.rs`: item starts less the padding, clamped, merged, the
    end-page rule), and the row glides onto the nearest one once a gesture ends (a
    trackpad's release, or a wheel at rest) (FR5, FR6). Snap paging moves at most one page
    per flick (a view or an item) from the page the drag began on (FR7); an edge button
    steps about a view onto a stop.
- **M9 done.** Every M9 component is ported; its carried items are in HANDOFF's table.
- **M10 Content:**
  - Markdown: upstream's own parser ported (`rustryx-markdown`) onto its canonical AST;
    upstream plugins; streaming parse; URL safety.
  - CodeBlock: port of the in-house grammar tokenizer with `fancy-regex`, 30 languages, 12
    syntax presets.
  - Chat suite: layout, message list with stream scroll, composer with tokens and trigger
    menu, tool calls, dictation behind a pluggable speech provider.
  - Stages, each closed with tests, a gallery check, docs, the gate, a commit and CI:
    1. The syntax engine: the grammar tokenizer on `fancy-regex`, the built-in languages
       and the nine importable ones, the syntax theme tokens, `defineSyntaxTheme`, the
       presets and SyntaxTheme (with `useSyntaxTheme`).
    2. CodeBlock: header, language label, line numbers and highlighted lines, diff, copy,
       collapsing, wrapping, height, size, width, container, highlight mode.
    3. Markdown's core: CommonMark and GFM onto upstream's AST, block and inline
       rendering with the content components, density, heading levels, content width,
       URL safety and `onLinkClick`, autolinks.
    4. Markdown's extensions: plugins (syntax, AST transforms, renderers), inline plugins,
       citations and sources, math through `components`, code languages, streaming with
       its fade-in, heading links, and `useOutlineFromMarkdown` (carried from M9).
    5. Chat's layout and messages: ChatLayout and its scroll button, ChatMessageList with
       stream scroll and new messages, ChatMessage, its bubble and metadata,
       ChatSystemMessage.
    6. The composer: ChatComposer, its input (tokens, trigger menus, history, paste as
       token), drawer, token element, ChatTokenizedText, ChatSendButton.
    7. ChatToolCalls, dictation (`useSpeechRecognition` behind a pluggable provider,
       `useChatDictation`, ChatDictationButton), and the Chat family's doc.
    - The typing indicator, unread divider, virtualizer, emoji picker and reaction bar are
      `@astryxdesign/lab` components, so they land with the lab in M13.
  - Stage 1 (done): the syntax engine, the new `rustryx-syntax` crate. `tools/export/export-code.mjs`
    exports upstream's grammars (17 built-in grammars under 42 identifiers, and the 9
    language modules), the 12 syntax presets, and fixtures of upstream's own tokenizer over
    one sample in every language; codegen translates each JS regex into `fancy-regex`
    (flags inline, JS's ASCII `\w` and `\d`). The tokenizer scans as upstream's (rules in
    order at each position, the first non-empty match wins, lines on their own, the default
    type left out) and matches the fixtures token for token. Custom languages
    (`create_code_language`), the fence and diff helpers, `define_syntax_theme` and the
    presets; SyntaxTheme and `use_syntax_theme` in `syntax_theme/`, with upstream's
    defaults for unset diff slots.
  - Stage 2 (done): CodeBlock (`code_block/`). The header (title, language label, the
    `tsx diff` label, the disclosure control) or, headerless, the corner cluster beside the
    first line (FR3, FR11); line numbers in file coordinates with a gutter measured in the
    code font's `ch`, highlighted lines (FR4, FR14); the diff layer with its marker column
    and row paint from the syntax slots, a highlight replacing it (FR9); copy with its
    feedback and the `code-block-copy` icon slot (FR2, FR15); `end_content` before Copy
    (FR10); collapsing at the threshold (FR5); wrapping, max height, size, width
    (fit-content: at least 400px or the space there is), container; the viewport scrolls on
    both axes with a tab stop only while it overflows (FR8). Long code tokenizes in the
    background and shows plain until then.
    - Carried to M11: the collapse's height animation.
  - Stage 3 (done): Markdown's core. The parser is upstream's own, ported rather than a
    CommonMark library, because upstream's dialect is its own (FR23) and its plugins hook into
    its scanner: the new `rustryx-markdown` crate (`parser.ts`, `ast.ts`,
    `characterReferences.ts`, `url.ts`), onto the canonical mdast-aligned tree with UTF-8
    offsets. `tools/export/export-markdown.mjs` exports the HTML character references
    (codegen'd into a sorted table) and fixtures of upstream's own parser: every string its
    parser tests feed it plus a corpus of samples, under the default options, math, GFM
    autolinks and citations; the port matches all 775. The component (`markdown/`): block
    and inline display (FR1), headings (Heading, with root headings' unique slugs as their
    anchor ids, so Outline finds them), paragraphs, lists with the nested marker cycle and
    task items, task lists as read-only CheckboxLists (FR23), fenced code through CodeBlock
    with the fence's diff layer (FR29), blockquotes, tables through Table with grid
    dividers, wrapping headers and each column's content-derived floor in the body font's
    `ch` (FR26-FR28), rules and images; each part with its theme target and `density`
    (FR2, FR4, FR5); upstream's collapsed block margins per density; `heading_level_start`;
    `content_width` and `content_align`; per-block direction from the first strong character;
    unsafe destinations as text, `on_link_click` (`false` keeps a link from opening),
    external links in a new tab; `autolink`; and the `components` renderers for code, inline
    code, links, headings, paragraphs, images, quotes and rules (FR3). Math reads as
    written without a math renderer (FR6). Along the way: CodeBlock now
    sizes to its content as upstream's `fit-content` (it had stretched across its column),
    CheckboxListItem takes a rich label (`new_element`, upstream's `ReactNode`), and
    `rustryx_i18n::first_strong_direction` ports upstream's classifier.
  - Stage 4 (done): Markdown's extensions. The parser crate gained upstream's whole plugin
    system (`rustryx_markdown::plugins`: `create_markdown_plugin`, syntax contributions in the
    block and inline scanners, ordered transforms with their validation, extension text, the
    diagnostic channel), the first-party plugins (text transforms, semantic fences, source
    decorations, frontmatter, soft breaks, source lines, heading links), the heading
    projection, `parse_outline_from_markdown`, the Remark adapter's meaning over
    `serde_json`, incremental parsing with `trim_streaming_artifacts`, and the released
    `parse_markdown`/`parse_inline` shapes. Each is checked against exported fixtures of
    upstream's own output (plugin sets, every streamed prefix, the legacy shapes) and the
    parser-side cases of upstream's tests. The component: `plugins` and
    `on_plugin_diagnostic`, extension nodes and semantic-fence proposals through a plugin's
    render closure (`markdown_extension_render`; an `Err` shows the node's text and reports
    `render-failed`), `MarkdownPluginNodeRenderer`, heading ids from the projection with the
    heading-links copy control, source lines for supplied renderers, citations and sources,
    `components.math` and `components.citation`, `code_languages` (FR30), inline plugins,
    and streaming: `use_streaming_text` reveals the source, the incremental parse reuses
    settled blocks and never shows partial syntax, and each new span fades in over the
    medium duration. Also `useContainerReveal` (`container_reveal/`, which heading links
    use) and `useOutlineFromMarkdown` (carried from M9) in `outline/`.
  - Stage 5 (done): Chat's layout and messages (`chat/`). ChatLayout scrolls its messages
    with the composer docked at the bottom (sticky, fork patch R18), or follows an
    ancestor's scroller (`scroll_handle`, upstream `scrollRef`); `useChatStreamScroll`
    follows new content on upstream's spring while locked, lets go when the reader scrolls
    up and locks again at the bottom, reading the scroller once a frame after layout;
    `useChatNewMessages` notices a new last message while unlocked, and the default
    ChatLayoutScrollButton fades in and widens to "New messages". ChatMessageList (the log,
    density spacing, `gap`, `align`, the empty state, older messages loading as its top
    comes into view), ChatMessage (sender alignment, avatar, name, metadata, the density
    chain and context), ChatMessageBubble (sender paint, ghost, grouped corners, the
    `max(80%, 280px)` cap from the measured column, name and metadata rows),
    ChatMessageMetadata (timestamp, footer and status with its pulse) and
    ChatSystemMessage (notice or labelled divider). Messages register with their layout,
    as upstream finds them in the DOM.
    - Carried to M11: `useChatKeyboard`'s virtual-keyboard lift (the touch layer's keyboard
      clearance).
  - Stage 6 (done): the composer. The editing engine (`rustryx_primitives::editing`) gained
    inline objects: each token is one U+FFFC in the buffer with its id beside the text,
    atomic to the caret, deletion, IME and undo, drawn as an inline box of its measured
    width (lines holding one wrap with a UAX #14 wrapper), and copied as its value. On it:
    ChatComposer (slots, status, density, elevation, the shell's context for custom inputs),
    ChatComposerInput (inline tokens, trigger menus over sync or async sources, history,
    paste-as-token with ChatPastedTextToken, files, Enter to send), ChatComposerTokenElement,
    ChatComposerDrawer, ChatTokenizedText and ChatSendButton. Buttons inside the composer
    follow its corner (`ButtonRadius`).
    - Carried to M11: the drawer's collapse height and fade, and the pasted token's touch
      tap-stop.
  - Stage 7 (done): ChatToolCalls (a row, or a group disclosure of the calls with the
    latest one and the count, each call a disclosure of its result detail), and dictation:
    `useSpeechRecognition` over a pluggable `SpeechRecognitionProvider` (the session's
    events, the transcript rules and upstream's volume analyser over the provider's
    frequency frames), with the browser's own Web Speech API and Web Audio as the provider
    on the web build; `useChatDictation` writing into the composer through
    `DictationTarget` (interim words in place, loud speech upper-cased, start and stop sounds
    synthesized as upstream's plops); ChatDictationButton with its voice bars. The Chat
    family's doc.
    - Carried to M11: the tool-call group's height animation.
  - M10 done: Markdown, CodeBlock and SyntaxTheme, and the Chat family (less its lab parts,
    which M13 builds).
- **M11 Motion & touch:** springs, decay, rubber-band, gesture recognizers on GPUI pointer and
  touch events, keyboard clearance, dragToSnapPoints.
  - Components: BottomSheet(+Switcher), Swipe, coarse-pointer variants (sheet-backed
    Popover/Selector).
  - Table row expansion's `animatedLayout`: opening or closing a panel glides the rows
    after it, with the chevron on the glide's spring (Table FR15; Pending in
    `USE_TABLE_ROW_EXPANSION_DOC`).
  - Upstream: `motion/` (the animator, roles, timing, reduced-motion plans, animated
    layout), `animator/`, `gestures/`, `dragToSnapPoints/`, `keyboard/`, `Swipe/`,
    `BottomSheet/`'s gestures and stack, and the hooks over them; the motion math
    (`rustryx_primitives::motion`), the velocity tracker and a first BottomSheet came earlier.
  - Stages, each closed with tests, a gallery check, docs, the gate, a commit and CI:
    1. The motion engine: motion roles and theme timing, reduced-motion plans, curves
       (bezier, linear easing, coast, paging, progress), the animator that drives an
       element's x, y, scale, rotate and opacity frame by frame with velocity carried
       between curves (`createAnimator`, `useAnimator`), and `useEntryAnimation`. Its
       `rotate` channel (no upstream component animates rotation) draws through stage 5's
       offscreen layers.
    2. Animated layout (`useAnimatedLayout`) and every glide earlier milestones carried:
       Collapsible, List, TreeList and Table row expansion, CodeBlock's collapse, the Chat
       drawer and tool-call group, TopNav's drawer groups, SideNav's rail, AppShell's
       content swap, Resizable's pane slide, reordering's shift slide, SegmentedControl's
       lens, and Lightbox's springs.
    3. Gestures: the arena and host, the pan, tap, long-press, swipe, pinch and
       screen-edge recognizers, the press tracker, finger scrolling, wheel segmenting,
       haptics, and the hooks over them (`createPanGesture`, `usePanGesture`,
       `useLongPress`, `useMenuPress`, `usePressFeedback`).
    4. Drag to snap points (`createDragToSnapPoints`, `useDragToSnapPoints`) and
       BottomSheet's full sheet gestures, stack, panel and switcher on it.
    5. Fork patch R3 (offscreen layers: a subtree drawn to a texture and composited with
       group opacity, a mask or a rotation), Swipe (`createSwipe`, `useSwipeAction`, the
       actions layer), Item and List swipe actions, and the animator's `rotate`.
    6. The keyboard: the mobile keyboard's model, height and layout guide, layers'
       keyboard clearance, `useChatKeyboard`'s lift, the pasted token's touch tap-stop.
    7. Coarse-pointer variants (sheet-backed overlays and selectors) and the close.
  - Stage 1 (done): the motion engine in `rustryx_primitives::motion`, pure Rust on an
    injectable clock: roles and their values, theme timing and tempo, reduced-motion
    plans, bezier and linear easings, coast, paging, progress, snap-point resolution, the
    UIKit tables the roles read, and the animator engine (springs carrying velocity
    between curves, interruption and rebasing, set, stop, decay, settle thresholds, calls
    from rest starting on the next frame), checked against upstream's own motion tests
    with their numbers (344 tests). `createAnimator`'s contract (`Animator`), and in GPUI
    `use_animator` (an `AnimatorHandle` that springs, coasts, sets and stops x, y, scale
    and opacity, drawn through fork patch R1 with frames requested while it moves, its
    calls awaitable) and `use_entry_animation` (elements that appear after the window's
    first paint enter on one of upstream's four presets). A Motion gallery page.
    - Carried to M12: the theme's motion tempo (every shipped theme plays at 1; theme
      authoring sets it).
  - Stage 2 (done): animated layout (AST-105).
    - Fork patch R19 (`3112acc`), layout glides: a `div` with `layout_glide` is an area,
      and when a change is reported, every `div` inside it whose place relative to its
      parent changed glides from where it was drawn, summed with a running glide; absolute
      and stuck sticky elements jump, hit testing follows, an optional cross-fade replaces
      the travel. Fork patch R20 (`c82ed93`), `inert(bool)`: a subtree out of the tab
      order, the pointer's targets and the accessibility tree.
    - `use_animated_layout` and the opaque `AnimatedLayout` (`container` is upstream's
      `containerRef`), the shared motion (`--ease-move` over `--duration-medium`; a
      cross-fade under Reduce Motion with a coarse pointer, a jump with a fine one), the
      block-end edge reveal with reversal from what shows, the inline two-state edge, the
      indicator turn and the grid-row height transition.
    - Adopters: Collapsible (FR10), TreeList (FR8, FR9; its own coarse-pointer motion
      without a handle), Table row expansion (FR15), List (FR12: rows enter, exit held and
      inert, glide, crossing rows on top), CodeBlock's collapse (FR5), ChatComposerDrawer
      and ChatToolCalls, TopNav's drawer groups (TopNavMenu FR7, TopNavMegaMenu FR9),
      SideNav's rail (FR6), AppShell's content glide (FR17), Resizable and LayoutPanel's
      pane slide on every path (FR8, FR7, AR2: a lift settles on `springs.settle` from its
      release velocity, a catch holds the slide under the pointer, the rubber band
      resists and springs back, LayoutContent moves at its final width with no gap beside
      the edge), the reorder shift slide (AST-103 FR9, the drop from its release
      velocity), SegmentedControl's lens (FR9, FR10) and Lightbox's springs.
    - Carried to stage 5 (fork patch R3's snapshots): the transient copies (SideNav's two
      rail layers, AppShell's held content, AST-105 FR8's swap copy, a List exit's and a
      dragged row's slot content). Carried to stage 3: SegmentedControl FR11-FR14.
  - Stage 3 (done): gestures.
    - Fork patches R21 (`8239090`, Windows touchscreens deliver `TouchEvent`s), R22
      (`05754b3`, the browser's own context menu opens on the web when the app takes no
      right press) and R23 (`5115fb5`, raw touch listeners: `Window::on_touch_event` sees
      every finger and may claim it from GPUI's recognizer).
    - `rustryx_primitives::gestures`: upstream's arena, Tap, LongPress, Pan, Pinch, Swipe and
      ScreenEdgePan recognizers, PressTracker, the velocity tracker, wheel segmenter,
      finger scroll, page hold, selection lock, touch-action rules, context requests and
      haptics (`navigator.vibrate` on the web), checked against upstream's gesture tests;
      the GPUI `GestureHost` binds them to mouse, wheel, trackpad pinch and every finger.
      `coarse_primary_pointer` follows the pointer the host sees.
    - The public hooks: `create_pan_gesture`/`use_pan_gesture`, `use_long_press`,
      `use_press_feedback`, `use_menu_press`, `create_context_menu`/`use_context_menu`
      (AST-107 FR1, FR4, FR6, FR8), with a playing-cards example (FR5). Core uses them as
      upstream does (FR7): every menu and its triggers, Selector's listbox and
      NavHeadingMenu on the menu press model; ContextMenu's long press; press feedback on
      Button, controls, rows, cards, tabs, nav items and the date inputs; real scrollers
      register with the host. SegmentedControl's finger drag, hysteresis and lift
      (FR11-FR14).
  - Stage 4 (done): `create_drag_to_snap_points`/`use_drag_to_snap_points` (AST-107 FR2)
    and BottomSheet's full gestures (detents, rubber band, UIKit projection and flick
    rules, release on the sheet springs, swipe to dismiss, the body's scroll handoff
    through nested scrollers, resize during a settle), stack (one scrim, recede, Escape on
    the top sheet, replace handoff), panel, switcher and edge tint.
    - Its keyboard ride came with stage 6.
  - Stage 5 (done): offscreen layers.
    - Fork patch R3 (`598e0ca`): a subtree drawn to a pooled texture and composited with
      rotation, scale, translation, group opacity, blur, brightness, grayscale and a linear
      or painted mask, with hit testing through the transform, and kept snapshots of an
      element's last look; DirectX and wgpu (Linux and the web), checked natively and by
      headless pixel tests. Metal came with the macOS work after M11 (below).
    - Swipe (`create_swipe`, the actions layer, UIKit's release rule) and Item and List
      swipe actions; the animator's rotate channel and group opacity; the transient copies
      as snapshots (SideNav's two rail layers, AppShell's held content, a List exit, a
      dragged row's copy); real edge-fade masks (CodeBlock, Carousel, Table, Tokenizer,
      the touch wheel, ChatLayout).
  - Stage 6 (done): the on-screen keyboard (AST-099): `rustryx_primitives::keyboard` (height
    from the visual viewport or the platform's inset, the keyboard model and layout guide,
    the ride, the reveal band, Android's timing), every text field kept clear of it with no
    prop, anchored layers capped above it, BottomSheet's tall sheet riding it, ChatLayout's
    lift, and ChatPastedTextToken's touch tap stop. Fork patch R24 (`d1d2962`) simulates
    insets in tests.
  - Stage 7 (done): coarse-pointer variants. Upstream's presentation rule (a sheet on a
    coarse pointer in a compact window) for Popover, DropdownMenu, MoreMenu, ContextMenu,
    Selector, MultiSelector, Tokenizer and PowerSearch, each keeping the surface it opened
    with; the touch press model by default; theme pointer adaptations now applied;
    entrance input holds for Dialog, Drawer, MobileNav, AlertDialog and menus; AlertDialog's
    touch motion and the group press tracker (AlertDialog actions, ButtonGroup,
    ToggleButtonGroup); Popover's grow-in from its trigger; 44 px hit areas that stop
    halfway to registered neighbours, with press paint; the remaining coarse rules
    (Slider, ProgressBar, Toast safe area, column resize, heading links); `any_pointer_coarse`.
  - M11 done (2026-11-27).
- **macOS support (done, 2026-11-27, between M11 and M12):** macOS is a first-class target,
  checked by a `macos-latest` CI job (fmt, clippy, the full test suite, then the gallery
  and the fork's `astryx_*` examples run and captured with `screencapture`, uploaded as
  the `macos-screenshots` artifact, and the fork's Metal tests).
  - Fork patch R3 on Metal (`ee135b6`): offscreen layers drawn into pooled textures as
    encoders of the frame's command buffer, through a target origin every shader takes;
    composites with rotation, group opacity, blur, brightness, grayscale, linear and
    painted masks; snapshots; `supports_offscreen_layers` on; the DirectX and wgpu pixel
    tests ported to the headless Metal renderer.
  - Fork patch R16 on macOS (`769561f`): an `NSDatePicker` in a popover; DateInput,
    TimeInput and DateTimeInput's `Native` surface opens it.
  - The platform audit: upstream's `isApplePlatform` and `isPrimaryClick` read the
    platform GPUI reports at run time (`rustryx_primitives::platform`), so `mod`
    shortcuts, Kbd's symbols and the control-click context click follow macOS natively
    and in a Mac browser, and Slider ignores a control-click as upstream does; haptics on
    a Force Touch trackpad; `NSSpellChecker`; `-apple-system` and `system-ui` stacks
    draw in the system font through Core Text; the gallery and the consumer example
    enable `gpui_platform`'s `font-kit` (macOS draws no text without it); the editing
    tests type each platform's keys, and the macOS bindings are tested on any host.
    Storage (`~/Library/Application Support/rustryx`), the coarse-pointer reading (no
    touchscreens) and the keyboard module (no on-screen keyboard) needed no change.
- **M12 Theme authoring parity:** a Rust `defineTheme` builder with type/radius/motion scale
  expansion (with the motion tempo the animator plays at, carried from M11), OKLCH palette
  engine (`palette/`), HCT generator (`theme/hct.ts`), status-role derivation, contrast,
  `onDark`/`onLight`, adaptations, per-theme icons. In `rustryx_theme::authoring`.
  - Stages, each closed with tests, a gallery check, docs, the gate, a commit and CI:
    1. Color science and scales: `utils/color.ts` and `palette/color.ts` (OKLab, OKLCH,
       gamut), `theme/contrast.ts`, `theme/hct.ts`, `theme/statusColor.ts`;
       `expandTypeScale`, `expandRadiusScale`, `expandMotionScale`, the motion knobs
       (tempo, character) and `themeMotion`, `tokenReferences`, the UIKit type table;
       upstream's unit tests with their numbers.
    2. The palette engine (`palette/`: the tonal generator and its recipes, mapping, the
       derived and editor looks, `themePalette`) and `expandColorScale`; checked by
       regenerating each shipped theme's `*Palettes.generated.ts` from its recipe.
    3. `defineTheme`: token defaults and references, `resolveThemeValues`, status-role
       defaults and derivation, local tokens, `extends`, component merging and the theme
       rules (`generateThemeRules` to `ComponentRule`s), and resolving the flat CSS token
       map into typed `Tokens` (upstream `resolveThemeTokens` and the CSS value
       readers); checked by defining the seven shipped themes from their exported
       definitions and comparing with their resolved exports.
    4. `onDark`/`onLight`, adaptations (`themeAdaptations`), Dynamic Type, per-theme
       icons and icon variants, the theme registry, the motion tempo reaching the
       animator, MediaTheme's `auto` mode, the Theme and MediaTheme docs, a theme
       authoring gallery page, and the close.
  - Stage 1 (done): `rustryx_theme::authoring`: `color` (`utils/color.ts` and
    `palette/color.ts`: parsing, sRGB, OKLab, OKLCH, gamut clamping), `contrast`, `hct`
    (upstream's HCT is CIELAB hue and chroma with L* tone, not CAM16), `status_color`,
    `type_scale`, `radius_scale`, `motion_scale`, `motion_knobs`, `theme_motion`,
    `token_references` and `uikit_typography`, with JavaScript's number rules in one
    place (`js`: `Math.round`, `toFixed`, `String(n)` and the rest) so every value is the
    string upstream writes. Upstream's unit tests with their numbers (185), and each module
    compared with upstream's TypeScript under Node on thousands of inputs. The theme
    export also writes each shipped theme's `defineTheme` input
    (`spec/theme-definitions`) and each generated palette's request and output
    (`spec/palettes`), for stages 2 and 3.
  - Stage 2 (done): the palette engine (`authoring::palette`: `types`, `generator` with
    both recipes, `mapping`, `derive_look`, `editor_look`, `theme_palette`), which
    regenerates all six shipped palettes exactly from their receipts' requests;
    `color_scale` (`expandColorScale`); `token_values` (one value per mode, `color-mix`,
    `resolveDefaultTokens`) on a generated `TOKEN_DEFAULTS` table (`spec/token-defaults.json`,
    upstream's `tokenDefaults`); and `css_values`, the CSS readers that turn a resolved
    value into a typed token (every color syntax, `calc`, lengths, weights, line heights,
    shadows), which read all 286 default tokens to exactly the generated defaults in both
    modes.
  - Stage 3 (done): `define_theme` (`authoring::define`, with `extends`, motion
    inheritance and upstream's refusals), `resolve_values`, `merge_components`,
    `local_tokens`, `status_roles` (status-role derivation and the scoped defaults, with
    the declaration boundary they read), `on_media`, `theme_tokens`
    (`resolveThemeTokens`) and `to_theme`, which makes a defined theme this crate's typed
    `Theme` the way the export reads upstream's. `DefineThemeInput::from_json` reads a
    definition (behind `json`, whose reader keeps key order, since a later rule wins).
    `rustryx-themes/tests/define_theme.rs` defines all seven shipped themes from their
    exported definitions and gets their compiled twins exactly: every token in both
    modes, every component rule in order, both surfaces; a name alone gives core's
    defaults. 462 authoring tests.
  - Stage 4 (done): `adaptations` (`themeAdaptations`: width points, the compact
    definition, normalizing and resolving rules against the theme's effective axes), so
    the parity test also matches every theme's adaptations and width points;
    `dynamic_type` (the reader's text size categories and UIKit curves, applied to the
    font sizes at an app-set category, Windows following `UISettings::TextScaleFactor`);
    the theme `registry` (`define_theme_in` defines and registers); theme icons,
    icon variants and component icons (`theming::apply_component_icons`); the motion
    tempo as `Theme::motion_tempo`, exported, generated and read by the animator, the
    animated layout, snap points, sheets, resizable, the lightbox and reorder slides;
    `ThemeProvider` and `MediaTheme` (`theming`, `auto` reading the surface color it
    is given), and the docs of InternationalizationProvider, Layer and LinkProvider, so
    all 110 core components are ported; a Theme gallery page with a theme defined at run
    time from one accent seed. 554 authoring tests.
    - Carried to M15 (it reads the system's settings): adaptation rules conditioned on
      contrast or reduced motion, which apply nowhere until then.
  - M12 done (2026-11-27).
- **M13 Charts & lab:**
  - `rustryx-charts`: d3-scale and d3-shape essentials; bar, line, area, dot, band,
    candlestick, errorBar, referenceLine, heatmap and stream marks.
  - `rustryx-lab`: all 31 lab components. CodeEditor and DiffViewer are built on the engine
    plus the tokenizer; MediaPlayer and ThreeD carry risk.
  - Stages, each closed with tests, a gallery check, docs, the gate, a commit and CI:
    1. `rustryx-charts`: the scales and shapes the marks need, Chart and its context,
       ChartAxis, ChartGrid, ChartLegend, ChartSwatch, ChartTooltip, the colors and
       formatters, and every mark (the GL marks drawn with GPUI paths and quads).
    2. `rustryx-lab` and its small components: Stat, InfoTip, LineClamp,
       CircleCheckIndicator, CircularProgress, DialogHeroHeader, SelectableCardGroup,
       ChatReasoning, LogStream, CommentPin, Tour, PageControl, TabBarMoreList.
    3. The navigation and input components: TabBar, NavigationStack, RefreshControl,
       TransferList, ListInput, Radial, Sankey.
    4. Chat's lab parts (ChatTypingIndicator, ChatUnreadDivider, ChatVirtualizer,
       ChatEmojiPicker, ChatReactionBar, carried from M10), EmojiPicker, Comments and
       Schedule.
    5. The lab Chart, DiffViewer and CodeEditor, SVGIcon, ThreeD, MediaPlayer (and the
       Lightbox video playback carried from M10), and the close.
  - Stage 1 (done): `rustryx-charts`. The d3 subset (linear and band scales, d3-array's
    ticks, d3-format for tick labels, line and area generators with their curves,
    stacking) checked bit for bit against d3 under Node; `Chart` (one layout pass for
    every series, the measured plot, the pointer layer and its context), ChartAxis
    (thinned labels that slide as the scale moves), ChartGrid, ChartLegend, ChartSwatch,
    ChartTooltip, every mark, the chart colors (checked against upstream on every
    palette) and the formatters (checked against Node's `Intl`); the CLI counts parity
    per package, and the gallery has a Charts page.
  - Stage 2 (done): the lab's small components, Stat, InfoTip (Core's, deprecated),
    LineClamp, CircleCheckIndicator, CircularProgress, SelectableCardGroup, PageControl,
    DialogHeroHeader, ChatReasoning, LogStream, CommentPin and Tour, with the Core
    parity they needed (SelectableCard's input context, the indicator registry's check,
    radio and checkbox entries, a public touch hit area, InlineFlow's truncation report,
    a dialog name from a title that takes no focus). TabBarMoreList moved to stage 3
    with TabBar, which it belongs to.
  - Stage 3 (done): TabBar and TabBarMoreList, NavigationStack, RefreshControl
    (`use_refresh_control`), TransferList and TransferListSelector, ListInput,
    RadialChart and SankeyChart, their model and geometry checked against upstream
    under Node (V8's sine and cosine ported for the radial geometry's last digit).
  - Stage 4 (done): Chat's lab parts (ChatTypingIndicator, ChatUnreadDivider,
    ChatVirtualizer, ChatEmojiPicker, ChatReactionBar), EmojiPicker (its emoji set
    generated from upstream), the Comments family (Comments, CommentThread,
    CommentComposer) and Schedule (monthly, weekly, day and list views, plugins), with
    the Core and primitives parity they needed: live containers, any element opening a
    Popover, scrollable areas always named, Reorderable sharing its sessions, and
    watching gestures that keep a finger the window scrolls.
  - Stage 5, part one (done): the lab Chart family (the composition API: Chart, its marks
    and GL marks, axis, grid, legend, tooltip, brush, select, zoom, m4 and
    useChartRange), CodeEditor (the editing engine with syntax highlights and unwrapped
    lines), DiffViewer, SVGIcon and WeightedSVGIcon (their icons generated from
    upstream), a fix for rustryx-i18n's Portuguese month-year panic (an ICU4X data defect),
    ChatMessageList's label and in-flow layer dismissal for Comments.
  - Stage 5, part two (done): ThreeD (ThreeDChart, ThreeDBar, ThreeDScatter,
    ThreeDScatterGL, ThreeDSurface, with V8's fdlibm trig and sort so the projection
    matches upstream bit for bit), and MediaPlayer (VideoPlayer, AudioPlayer, the root and
    every control part) on a media engine in `rustryx_primitives::media`: Media Foundation
    on Windows, AVFoundation on macOS, the browser's media elements on the web, none yet
    on Linux. Lightbox plays video in place, `hasAutoPlay` included (carried from M10).
  - M13 done (2026-11-27): core 110/110, charts 6/6, lab 47/47.
- **M14 Rich text:** a document model + editor on the engine, toolbar, lossless Markdown round
  trip (AST-062/064/106), in `rustryx-richtext` (the facade's `richtext` feature).
  - Stages, each closed with tests, a gallery check, docs, the gate, a commit and CI:
    1. The headless layers: the document engine (`lexical`, the parts of Lexical 0.52
       upstream uses), the Markdown layer (`markdown`: @lexical/markdown and upstream's
       lossless source layer, plugins, serializers) and the drawing layer (`surface`: the
       display tree drawn as core Markdown draws it, the rich paragraph with its geometry,
       the editor theme, block direction, code tokens) with the link rules.
    2. RichTextEditor and RichTextView on those layers, with every internal plugin, and a
       Rich text gallery page.
    3. RichTextEditorToolbar with its link popover, RichTextEditorAutoLinkPlugin, and the
       close.
  - Stage 1 (done): `rustryx-richtext`'s headless layers. `lexical`: the model, the exact
    editor-state JSON, the update cycle (transforms to a fixpoint, text normalization,
    listeners, NodeState), selection and its editing operations, commands with priorities,
    history, clipboard, HTML export and import (a small HTML parser), and the rich-text,
    list, link, code, table and horizontal-rule packages, each compared with Lexical under
    Node step by step (1,200 random editing sessions, about 20,000 steps, the JSON, HTML
    export, copy and paste sets). `markdown`: @lexical/markdown 0.52 (import, export,
    shortcuts, transformer types and the standard set), every upstream Markdown module
    (character references on rustryx-markdown's decoder, code fences, lists, quotes,
    tables, task lists, thematic breaks, space runs, the lossless source layer of AST-062)
    and Markdown plugins (AST-064 on rustryx-markdown's plugin protocol), identical to
    upstream under Node on 1,928 documents with 10 scripted edits each and 298 typing
    sequences; every upstream Markdown test ported. `surface`: the display tree and
    `DocumentSurface`, whose block tops, heights and line counts equal core Markdown's at
    phone and desktop widths, in both densities and right to left (AST-061 FR2-FR9); the
    rich paragraph and its geometry for the editor; `editorTheme`, the direction rules,
    code line tokens and text semantics; `link_utils` (sanitizeUrl, validateUrl, the
    matchers, toLinkHref) checked under Node on thousands of inputs. `rustryx parity` counts
    the richtext package.
  - Stage 2 (done): RichTextEditor (every prop, the imperative handle, the toolbar slot's
    context, the `plugins` extension point of AST-106 FR10 as the `RichTextPlugin` trait,
    TextArea's field chrome) and RichTextView, on an editing surface that reconciles the
    engine's state to the display tree every frame and draws the caret and the selection
    across blocks; pointer selection through the paragraph registry, the engine's keydown
    mapping with each platform's bindings, IME, the clipboard (text plus the engine's Lexical
    JSON and HTML between editors), the text field context menu, spell checking and the
    on-screen keyboard rules; every internal plugin (block direction, code backspace, paste,
    syntax and Tab, the Tab focus escape, select-all scope, image source caret, list item
    shortcuts, Markdown extensions, table paste and column floor, task checkboxes, disabled
    links, char count, on-change) and the DOM-driven parts of Lexical's table handlers. The
    engine gained a custom-node importDOM hook, an artificial node, node versions and a
    decorate hook. Upstream's CodeTab and ListItemShortcuts plugins were replayed under Node
    (700 random cases). A Rich text gallery page.
    - Carried to stage 3: drawing block indent and alignment, the table cell selection ring
      on the cell box, PageUp and PageDown, drag granularity after a double or triple click,
      sideways caret scrolling in a wide table, core Table's tab stop inside the editor,
      toggles in lists mixing task and plain items, per-column table widths, FR11's
      counter column for an item reading against its list, the canonical Markdown cache,
      and the history's clock in tests.
  - Stage 3 (done): RichTextEditorToolbar (every control, its icons through the theme's
    `richtext:*` keys and the component-icon slots, undo and redo mirrored right to left)
    with its link popover and LinkForm; RichTextEditorAutoLinkPlugin on a port of Lexical's
    auto-link registration, identical to Lexical under Node in 612 sessions (31,055 steps);
    and everything stage 2 carried: block indent and alignment drawn, the cell selection
    ring on the cell box, PageUp and PageDown, word and paragraph drag granularity,
    sideways caret scrolling in a wide table, core Table's `scroll_tab_stop`,
    `column_widths` and `scroll_handle`, core List's task toggles and counter groups
    (FR11), the canonical Markdown cache, and history on the executor's clock. Stage 2's
    macOS CI failure (four editor tests typed Windows keys) is fixed, each such test with a
    macOS twin run on every host.
    - AST-106's document affordances (table sizing, typed menus, the caret-opened link
      popover of DEC-4, images, math, collapsible headings and the rest) are admitted by the
      spec but none ships upstream; the port has the same `plugins` extension point
      (FR10) and, like upstream, ships none.
  - M14 done (2026-11-28): core 110/110, charts 6/6, lab 47/47, richtext 4/4.
- **M15 RTL, high contrast, polish:** RTL mirroring, Windows high contrast and macOS's
  Increase Contrast, reduced-motion audit (reading the system's Reduce Motion setting
  natively: Windows' client-area animation setting, macOS's
  `accessibilityDisplayShouldReduceMotion`), theme adaptation rules conditioned on
  contrast or reduced motion (carried from M12), remaining page templates, theme-showcase,
  rustdoc on every public item, README.
  - Stages, each closed with tests, a gallery check, docs, the gate, a commit and CI:
    1. Page templates, part one: 47 of upstream's 58 page templates in the gallery's
       Templates page, the template icons through `tools/export` and codegen, and
       `rustryx template`.
    2. The system's settings: reduced motion, contrast and forced colors read natively on
       each platform, theme adaptation rules on contrast and motion, upstream's
       `prefers-contrast` rules, and gallery controls for each setting.
    3. Page templates, part two: the last 11 (theme-showcase among them) and the gaps in
       components the templates exposed.
    4. The component audit: `forced-colors` rules, reduced motion and right-to-left
       mirroring in every component, with the right-to-left items earlier milestones
       carried.
    5. Polish and the close: rustdoc on every public item, the README, what KNOWN_ISSUES
       and HANDOFF carry, and backdrop blur (fork patch R2) if it is within reach.
  - Stage 1 (done): 47 page templates in `apps/gallery/src/templates` (ai-chat-landing,
    ai-chat, blank, centered-hero, checkout-wizard, classic-gallery, contact-form,
    course-detail, the dashboards (dashboard, -cohort-funnel, -comparison, -composition,
    -progress, -scorecard), detail-page, the documentation pages, editor, file-explorer,
    form-two-column, the form wizards (form-wizard, -dialog, -inline), gallery-hero, ide,
    incident-console, kanban-board, library, the login pages, messaging-shell,
    mixed-gallery, payment-form, the product pages, the settings pages (settings,
    settings-sidebar), the shells, side-gallery, table, table-page and work-item-detail),
    each in a viewport-sized frame with upstream's media queries, its content, state and
    interactions; their computations (recharts' ticks, `Intl` compact numbers, the form
    patterns, totals) checked against upstream under Node. `@astryxdesign/template-icons`
    (Heroicons and Lucide) is generated by `tools/export/export-template-icons.mjs` and
    `cargo xtask codegen`, and the gallery serves it. `rustryx template [--list] <name>`
    prints a template's doc and source; `rustryx parity` counts the templates.
    - Carried to stage 3, gaps in components the templates exposed: nav items (SideNavItem,
      TopNavItem, NavIcon, TopNavMegaMenuItem) take only built-in icon names; ToggleButton
      makes an icon button without children icon-only; text fields expose no focus handle
      to a page; LayoutContent and Section don't let a child fill their height, and Section
      doesn't bleed past its container's padding; Timestamp rejects date-only strings;
      CheckboxListItem takes only text descriptions and can't stand alone;
      SelectorOptionData has no element icons; NumberInput has no natural width; HoverCard
      can't target a table row; rustryx-charts has no dashed line series. And the AI Chat
      Conversation template redraws on every frame while idle.
  - Stage 2 (done): `rustryx_primitives::system`: reduced motion, contrast (more, less,
    custom), forced colors with the CSS system color palette, and reduced transparency, read
    natively (Windows' `SPI_GETCLIENTAREAANIMATION`, `SPI_GETHIGHCONTRAST` and `GetSysColor`
    mapped as Chromium maps them, with a hidden window hearing `WM_SETTINGCHANGE`; macOS's
    NSWorkspace accessibility flags and their change notification; the browser's
    `matchMedia` and computed system colors; Linux's portal, gsettings, GTK and KDE
    settings), re-read on window activation, with app overrides and test setters; GPUI's
    reduce-motion flag follows it. Theme adaptations gain contrast and motion conditions,
    resolved against the environment wherever adaptations apply, generated, and checked
    against upstream's `defineTheme` under Node (400 random themes, 68,336 environment
    checks). Skeleton's and VideoPlayer's `prefers-contrast` rules. The gallery's Contrast,
    Motion and Forced colors controls (`GALLERY_CONTRAST`, `GALLERY_MOTION`,
    `GALLERY_FORCED_COLORS`), kept across `cargo xtask dev` relaunches.
    - Carried to stage 4: each component's `forced-colors` rules (until then forced colors
      change only the gallery's shell) and the reduced-motion audit, on `forced_colors(cx)`
      and `prefers_reduced_motion(cx)`.
  - Stages 3 to 5 (done together, since the template gaps, the audit and the rustdoc pass
    touched the same components):
    - Stage 3: the last 11 page templates (table-grouped, theme-showcase, form-wizard-vertical,
      table-comparison, table-collapsible, dashboard-alert-rail, table-tree, settings-dialog,
      table-inbox, canvas-editor, table-filter; 58/58), checked against upstream under Node
      (Intl number formats, recharts' ticks, the inbox and filter data, PowerSearch results),
      and every gap in components the templates exposed: ToggleButton's icon-only rule, field
      focus handles and focus callbacks, LayoutContent and Section filling and bleeding,
      CheckboxListItem on its own, NumberInput's natural width, Field's group label, menu
      and nav item element icons, Selector option icons, Timestamp's date-only strings,
      HoverCard on any element (`use_hover_card`), ContainerReveal on any element with its
      hover delay, Stack focus callbacks, and rustryx-charts' dashed lines, area styling and
      `sync_id`. The idle redraws the AI Chat template exposed are gone: Spinner and the
      pulsing StatusDot animate in the scene (no full redraw), and a motion engine whose
      settle check read the clock twice no longer asks for frames at rest.
    - Stage 4: fork patch R25 (`3bb8192`, `f4ff59c`): forced colors as Chromium applies them,
      by property at paint time, with forced-color roles and `forced-color-adjust`, and
      scrollbars on the start edge right to left; every component's `forced-colors` rules
      and roles, the reduced-motion audit (every upstream rule mapped to a motion primitive
      that snaps), and right-to-left mirroring across core, lab, charts and rich text
      (Carousel, Layout's regions, Grid placement, Table columns and pinning, CodeBlock's
      per-line direction, core Markdown's list direction, DiffViewer, overlays, every row of
      every component), with single-line fields right-aligned right to left. The gallery
      gained a Direction control (`GALLERY_DIR`), and right to left its whole shell
      mirrors: the toolbar, the section picker and the page list on the right.
    - Stage 5: rustdoc on every public item of every library crate, each under
      `#![deny(missing_docs)]` (checked on the host, wasm, macOS and Linux); the README;
      KNOWN_ISSUES and HANDOFF brought up to date; headless captures
      (`WindowOptions::offscreen`, fork `50dc966`, and `GALLERY_HEADLESS`): the capture
      script never shows a window or takes focus.
    - Not built: backdrop blur (fork patch R2) stays recorded with no milestone; it needs
      every renderer to blur what is already drawn behind an element.
  - M15 done (2026-11-29): core 110/110, charts 6/6, lab 47/47, richtext 4/4, page templates
    58/58.
- **M16 Finish: backdrop blur and the last right-to-left gaps (2026-11-29).**
  - Stage 1, right to left:
    - Fork patch R27: a flex column or a block whose inherited text direction is right to
      left lays out with taffy's `direction: rtl`, so its inline axis starts on the right
      (a fixed-width child, `items_start`, `self_start`) as in a browser; rows stay
      mirrored by each component (`flex_row_reverse`), and the components that flipped a
      column's alignment by hand stop doing it.
    - Multiline fields (TextArea, the rich text editor's surface) align their lines to the
      start right to left; truncation's side follows what Chrome does right to left.
    - A Table's row focus handle reaches plugins and row hooks.
    - Done (2026-11-29): R27 (`8ee9a29`, `6dae1af`: columns and blocks right to left; a
      box that scrolls sideways and a multiline clamp keep left-to-right behavior), and
      the components that flipped a column by hand now set the direction
      (`LogicalStyled::with_direction`, `self_start_logical`) and pack logical rows with
      `justify_row_start`/`justify_row_end` (Stack's horizontal alignment, comment pins,
      three templates). Multiline fields align their lines to the start right to left
      (caret, selection, hit testing, IME, up/down); CodeEditor and Code stay left to
      right. The Schedule mirrors in every view (month, week, day, list, header). A
      Table's `TableRowContext::focus` (`is_focus_within`, `is_focused`) replaces the
      inbox template's own row handle. SelectableCardGroup's row reads right to left.
      Checked with 153 right-to-left captures before and after, every difference
      reviewed.
  - Stage 2, fork patch R2: backdrop blur as a scene primitive in the DirectX, Metal and wgpu
    renderers (copy what is drawn behind, blur it with R3's layer blur, draw it clipped to
    the element's corners), `backdrop_blur(radius)` on any element, and the components
    upstream blurs behind: Lightbox's backdrop (2 px), ChatLayout's dock (12 px, faded in
    by its mask), the lab TabBar's capsule (16 px) and VideoPlayer's frosted controls
    (12 px, none under reduced transparency). Dialog, Drawer and MobileNav have no
    backdrop filter upstream ("a full-viewport blur is costly to repaint"), and
    SegmentedControl only copies a segment's, which no theme sets.
    - Done (2026-11-29): R2 (`e47f953`, `5b9d8ad`, `554f9bd`: the `BackdropBlur` primitive,
      ordered between what is behind an element and its background; an element with a layer
      of its own blurs just before it, with the layer's mask and opacity; DirectX, Metal and
      wgpu blur the region behind with R3's Gaussian, its edge pixels repeated, and
      composite it with the element's rounded corners), the four components above, pixel
      tests for each renderer, and headless captures of each. CSS's `saturate()` has no
      counterpart, and the edges repeat where Chromium mirrors them (KNOWN_ISSUES).
  - M16 done (2026-11-29).
- **M17 Headless agent tooling (2026-11-29).** What rune
  (github.com/anomalyco/rune, MIT) gives agents, on GPUI: an app runs with no window on the
  real renderer and a virtual clock, takes scripted input, and writes pictures, element
  trees and accessibility trees.
  - Stage 1: a Windows headless renderer (fork patch R26: DirectX into an offscreen target,
    as macOS's Metal and Linux's wgpu headless renderers already do); the
    `rustryx-headless` crate on `gpui::HeadlessAppContext` with the platform's real text
    system, a virtual clock, and `--snap out.png [--at T] [--settle] [--size WxH]
    [--scale S]` with the theme, mode, contrast, motion, forced-colors and direction
    presets.
    - Done (2026-11-29), ahead of M16 stage 2 so the blur can be checked headless: R26
      (`75b85c6`, `4ffae0f`: `DirectXHeadlessRenderer`, headless input, frames,
      resizing, accessibility and debug selectors in `HeadlessAppContext`, auto-hiding
      scrollbars); `rustryx-headless` (`Headless`, `Args`/`flags`, `run`/`HeadlessApp`,
      `Script`, `Tree`, `Presets`) behind the facade's `headless` feature, with
      `--snap`, `--tree`, `--script`, `--out`, `--strip`, `--crop`, `--video` (ffmpeg on
      `PATH`), marks, `--settle`, `--scroll-bars`, `--list-scenes` already in; the
      gallery takes them (`apps/gallery/src/headless.rs`) and its toolbar chips are
      named buttons; `rustryx docs headless`. The gallery opens headless in about 0.7 s.
  - Stage 2: scripts (JSON: move, down, up, tap, double-click, drag, wheel, key, type,
    resize, mark, by point or by element id), `--frames N --out dir/`, `--every`,
    `--strip` with `--crop`, `--video` through ffmpeg when it is on `PATH`, `--at
    mark:NAME+T`, and the keycaps and pointer overlays (`--keys`, `--pointer`).
  - Stage 3: `--tree` (each element's id path, bounds, opacity, colors, text and text
    style), `--a11y` (the AccessKit tree), `headless_run()` for the app, and a test API
    for `cargo test` (`Headless::new`, `find`, `click`, `key`, `type_text`,
    `frame`, `elements`, `snapshot`).
  - Stage 4: the gallery and any Rustryx app take the flags (`rustryx::headless::main`);
    `rustryx docs headless`; CLAUDE.md, HANDOFF and the capture workflow move to it; CI
    snaps the gallery headless on Windows, Linux and macOS.
  - Done (2026-11-29), stages 2 to 4: the keycaps and press ripples (`--keys [CORNER]`,
    `--keys-theme`, `--pointer`; rune's timing, glyphs and colors, drawn by the harness
    over the app's root and its popovers, on the virtual clock); `--tree` as the element
    tree (fork patch R26's `Window::painted_elements`, `Headless::elements`: each element's
    path, role, name, text, bounds, opacity, colors, radii, shadows, blurs, text style and
    state) and `--a11y` as the accessibility tree; targets found by text when they have no
    accessible name; rune's `"cmd"` is GPUI's `secondary`. Apps take the flags with
    `rustryx::headless::run` and `HeadlessApp` (the gallery's `headless.rs`). CI runs
    `tools/ci-headless.sh` on Windows, Linux (wgpu on Mesa's software Vulkan) and macOS:
    pictures, both trees and a scripted click, uploaded as `headless-<os>`. A headless
    context opens off the main thread on macOS.
  - M17 done (2026-11-29).

- **M18 Sync and hygiene.**
  - Stage 1, hygiene: the stray `tree-ltr5-crop` and `tree-rtl5-crop` PNGs (from `336248f`)
    and anything else at the root that doesn't belong leave the repository; stale facts in
    the docs (the fork's branch name, UPSTREAM's GPUI rev, MAINTENANCE's patch list) are
    corrected; a permanent `tools/browser-check.mjs` (headless Chrome over the DevTools
    protocol with Node's built-ins only: console messages, exceptions and `panicked at`,
    `requestAnimationFrame` frame timing, a screenshot; SwiftShader by default and the real
    GPU with `--gpu`, `--use-angle=d3d11`) documented in CLAUDE.md.
  - Stage 2, the fork on current Zed: `docs/MAINTENANCE.md` step 1. Tag the old tip
    (`astryx-2026-11-29`) so pinned revisions stay fetchable, rebase R1 to R27 on Zed main,
    fix each conflicting patch in place, run the fork's GPUI tests and examples, push with
    `--force-with-lease`, `cargo xtask bump-gpui`, the gate.
  - Stage 3, upstream Astryx: pull `../Astryx` (184 commits since `40ccf520`), build core,
    `node tools/export/export-all.mjs ../Astryx`, `cargo xtask codegen`, and port what
    changed: new components and props (parity stays 100%), every changed spec FR/AR item
    (Button, DropdownMenu, List, MultiSelector, Popover, PowerSearch, Resizable, Schedule,
    ScrollableArea, Section, SegmentedControl, SelectableCard, Selector, Slider, StatusDot,
    Table, TableSelectionToolbar, Thumbnail, Tooltip, Tour, Theme and the AST records),
    tokens, themes, locales (vi-VN), icons; UPSTREAM.md records the new commit.
    - Items (upstream `40ccf520`..`5d3a6526`): the Tour redesign and the reorder `handle`
      option with the `drag` icon and mouse-drop glides (helpers); and SelectableCard's
      disabled theming state; the Text size adaptation in later blocks and media surfaces and a
      theme's own size; CodeBlock's syntax colors in a nested Theme; the keyboard hint dismissed
      when disabled and out of the accessibility tree; a nested Theme's own Core color values
      and focus ring accent; Section's painted container filling `minHeight` and its padding
      order; ClickableCard's ARIA on its control; Popover and HoverCard surfaces painting the
      theme's text color; SegmentedControl's caller focus handlers and description order; an
      empty Selector and MultiSelector popup as a named group; a scroll area that overflows at
      mount a tab stop from its first frame; focus return showing contenteditable and media
      stops and openers scrolled out of view; a tooltip that repeats its trigger's name (or a
      built-in name that contains it) adding no description; PowerSearch's date range token
      showing its days; Token's end content shrinking with its label; TableSelectionToolbar
      announcing its count; transform transitions landing at once under reduced motion;
      DateInput's formatted date in the locale's direction; RichTextEditorToolbar's divider
      before extra controls; DropdownMenu's sheet sub-menus re-rendering from current items,
      chevrons by the menu's own direction, a custom trigger's name, and end-content checkboxes
      and switches; no press scale on a control an open popover is anchored to; ButtonGroup's
      forced-colors edge with a hidden last child; EmptyState inside a live region;
      `createResizable`'s `collapsedLabel`; lab Table Infinity windowing both axes; the
      vi-VN catalog.
    - Done (2026-11-29): stage 1 (`2b81b20`: the stray PNGs gone, `tools/browser-check.mjs`,
      the docs' stale facts); stage 2 (the fork rebased on Zed `06e8349` with no conflicts,
      the old tip tagged `astryx-2026-11-29`, GPUI pinned at `2537b1d`; 584 GPUI tests and
      the DirectX headless pixel tests pass); stage 3 (the re-export, with the manifest
      exporter reading default-exported docs, which had left the new
      `useTableInfinityVirtualization` out; every item above ported, with Intl's date range
      forms exported for 80 locales and matched exactly in all of them; the Tour on layer
      presence and depth; component icon slots taking a theme's size and variant, with
      `code-block-copy` and `timestamp-copy`). Upstream's `createResizable` exists in
      the port as `use_resizable`'s options (no separate factory), so `collapsedLabel`
      waits on that factory (M21).
- **M19 Linux parity.**
  - Stage 1, the GStreamer media engine (`rustryx-primitives/src/media/linux.rs`):
    `playbin` with an `appsink` video sink (BGRA frames into GPUI images) and the default
    audio sink; method for method with the Windows and macOS engines (load, play, pause,
    seek, buffered ranges, volume, mute, rate, errors, the video's size) and every
    `MediaEventKind` at the DOM's moments. MediaPlayer, AudioPlayer and Lightbox video play on
    Linux; tests with real clips (made with ffmpeg) in WSL and in CI.
  - Stage 2, native pickers on Linux: fork patch R16's Linux half with GTK 4 (date: a
    `GtkCalendar`; time: spin buttons; date and time: both) on X11 and Wayland, answering
    `Picked`, `Cleared` and `Dismissed` as the Windows, macOS and web pickers do; the test
    platform path; `native_picker_supported` true on Linux.
  - Stage 3, the rest of Linux: system settings, Hunspell spell checking and the headless
    tooling (`--snap`, `--tree`, `--a11y`, `--script`, `--video`) verified in WSL;
    hot-patching (`cargo xtask dev --hot-patch`) tried on Linux and documented.
- **M20 Rendering and layout fidelity (the fork).** Every GPUI-level KNOWN_ISSUES entry.
  - Stage 1, backdrop filters: a mirrored edge for backdrop blur as Chromium's, a downsampled
    blur for large radii, and the CSS backdrop filter functions upstream uses (`saturate()`
    for the lab TabBar), on DirectX, Metal and wgpu.
  - Stage 2, redraw cost: an animating element no longer redraws the whole window (an
    animation frame re-renders only the views that asked), with a measurement on the gallery's
    pages. For LAM ASM (the performance program in M23), whose dashboard changes every 1 to
    2 s: a value tick repaints only its region (damage regions or kept layers), and an app
    with nothing to draw runs nothing: no `requestAnimationFrame` loop on the web, no timer
    or vsync wake-ups natively. Budgets: idle at most 0.2 % of one core natively and no
    animation-frame callbacks on the web; 40 account rows updating every second at most 3 %
    of the main thread on desktop web (the React dashboard's own figure) and 2 ms a tick
    natively; battery checked on an Android phone and an iPhone with the PWA installed.
    Found (2026-12-01): natively the idle cost is the fork's Windows vsync thread, which
    invalidates every window at every display refresh (3 to 4.5 % of a core at 144 Hz; HANDOFF,
    "Performance").
  - Stage 2, idle: done (2026-12-01; fork patch R51, `727bf79`; [gpui-fork.md](gpui-fork.md)).
    Windows draws on demand as macOS and the web do: gpui_windows implements `frame_waker`
    and `schedule_frame`, the vsync thread invalidates only the windows that asked and
    sleeps when none does. Device loss, cloaking and touchpad gestures, which rode on the
    per-frame loop, have their own triggers. Measured on the LAM ASM example
    (`tools/measure-native.ps1`, which now reads the cycle counter and counts wakeups by
    thread): 0.34 % to 0.025 % of a core with the compositor at 62 Hz, and the app's two
    threads from 135 wakeups a second to none; the driver's own threads are what is left.
    The browser build runs no animation-frame callback while idle (`tools/web-load.mjs
    --idle`, five pages). Both budgets are met. Left in stage 2: what 40 rows updating every
    second cost, then partial redraw as far as that asks; the battery on phones (M23 stage
    6's devices); a look at touchpad gestures on a laptop (KNOWN_ISSUES).
  - Stage 2, live updates measured (2026-12-01): the example's fleet page with forty accounts
    changing every second cost 12.7 ms of CPU a tick natively (budget 2 ms) and 2.8 % of
    the main thread in a browser (budget 3 %; the React dashboard's own 3 % is one poll
    every 2 s for 23 accounts). `rustryx::primitives::frame_times` (the `profiler` feature,
    from GPUI's profiler) splits a frame: 11.5 ms of drawing, 6.2 ms of it layout. The cause
    is that a changed number is a measured layout node: GPUI keeps the layout tree between
    frames, and a text whose string changed dirties its row, which lays its grid out again
    (about 180 µs a row). It is not shaping, which was the first guess: a benchmark in the
    fork puts a short line at 11 to 14 µs. With the numbers painted in boxes sized by their
    style the layout fell to 1.25 ms (an experiment: such text is in no accessibility or
    element tree, so it is not shipped).
  - Stage 2, the fleet's rows windowed (2026-12-01): `TableColumn::fixed_height()` is
    public, so a column with its own renderer can keep a table windowing, and the example's
    fleet builds the rows in view: 9.7 ms a tick natively, 2.0 % in a browser. Left for the
    native budget, largest first: a text sized by its box in the fork's text element; the
    shell as views GPUI keeps; a row's own cost; rows as kept views for feeds where few
    change. That points at 3 to 4 ms a tick, not 2. Damage regions are not on the list: the
    GPU's part of a frame is the smallest (present 0.15 ms).
  - Stage 2, values in boxes (2026-12-01; fork patch R53, `f25a116`): a text is a layout
    node sized by its string, so a number that changed laid its row out again.
    `StyledText::in_box()` in the fork and `rustryx::primitives::value_text` here draw a
    value in a box as wide as its parent and one line high, placed by the text alignment;
    a new string invalidates no layout node (a test in the fork counts them). On the
    example's fleet (the four money columns): layout 4.1 to 1.5 ms, the frame 8.8 to
    7.6 ms (the shaping moved, it did not go), CPU a tick 10.3 to 9.4 ms, 5.2 ms when four
    of forty rows move; the browser's tick is 2 % either way. The 2 ms budget is not met:
    HANDOFF's "Performance" has what a tick is made of now (the shell 1.7 ms, shaping
    1.4 ms, building the rows 1.9 ms, the page's layout and paint 2.3 ms) and what each
    further cut needs (a kept view sized by its content, in the fork, comes first). The
    owner's decision (2026-12-01): the budget is recorded as missed, the tick stays where
    it is and items 5 to 7 come next; those cuts stay planned here.
  - Stage 3, scrolling: scrollbar gutters where the platform reserves them, wheel-gesture
    latching, a scroll container's content size from its descendants' overflow, sticky
    containment (a viewport that clips only while it scrolls), CSS scroll snap (Carousel),
    `position: fixed` (TabBar, docked bars riding the keyboard), smooth programmatic scrolls
    (TabList's arrows), a right-to-left box that scrolls from the right.
  - Stage 4, text: subpixel antialiasing in kept layers, gradient-clipped text (ChatReasoning's
    shimmer), letter spacing (LogStream), a `start` text alignment that follows the direction,
    paragraph-level bidirectional reordering, CSS's cubic-Bézier easing in scene animations.
  - Stage 5, accessibility and the rest: live regions (`aria-live`), `aria-labelledby` and
    `aria-describedby` and `aria-controls` through AccessKit for every component that names
    or points at another node, element bounds by focus handle (the keyboard hint, MobileNav's
    side), a click on an element from code, GPUI's `with_animation` on the headless virtual
    clock, no panic for a font stack with no available family, per-side border colors under
    forced colors; a tab stop decided from the frame's own layout (a ScrollableArea or the
    Schedule time grid that overflows at mount is a tab stop from its first frame); the
    accessibility tree in `TestAppContext`/`VisualTestContext` (roles, names, descriptions,
    relations), so component tests assert what a screen reader gets.
  - Progress (2026-11-29): R28 (font fallback), R29 (the accessibility tree in tests), R30
    (bounds by focus handle), R31 (`aria-labelledby`, `aria-describedby`, live regions), R32
    (a click from code), R33 (cubic-Bézier easing) and R34 (start and end alignment) are in
    the fork; GPUI's `with_animation` already runs on the virtual clock after the Zed
    rebase (a headless test proves it). Gradient-clipped text needs no patch: R3's linear
    mask over a second copy of the text in the highlight color draws ChatReasoning's
    shimmer (M21).
  - M19 stage 3 (2026-11-30): the patched dx is installed in WSL (built from
    dioxus-cli 0.7.10's source, fetched without building the stock CLI). The hot-patch
    loop itself needs a display that WSL 1 lacks (KNOWN_ISSUES, Tooling).
  - Progress (2026-11-30): R35 (backdrop brightness, contrast and saturate; Chromium's
    mirrored edge; Skia's halved copies above 4 px) and R36 (hover that a key press keeps,
    as browsers keep `:hover`) are in the fork, pinned at `a6792c9` with R16's GTK
    pickers. In use: the lab TabBar's `saturate(180%)`, StatusDot's CSS `ease-in-out`
    (R33), the keyboard hint and MobileNav's `side: auto` at the focused element (R30),
    and the chart tooltip, which keeps to the pointer through Escape and key presses
    (R36). Next here: the scrolling bundle, letter spacing, paragraph bidi, partial
    redraw, per-side forced-colors borders.
  - R37 (scroll latching) is in, pinned at `b4cd7ec`: a gesture stays with the scroller it
    moved first, as Chromium latches it.
  - Progress (2026-11-30, pinned at `db64d21`): R38 letter spacing (LogStream's level
    labels, Sankey's labels and grid), R18's sticky containment (ScrollableArea's
    `when_scrollable`, and a clip's own box as the scrollport), R39's hidden pointer (an
    idle, playing MediaPlayer), R40's reported clipboard writes (CodeBlock, Timestamp,
    Markdown's heading links, Comments' copy link, each as upstream's useClipboardCopy).
  - Letter spacing (R38, planned): upstream sets it in Layer's text reset (`normal`),
    LogStream's level labels and Sankey's grid and labels; no theme does. A
    `letter_spacing` on `TextStyle` and `TextRun` (Zed builds `TextRun` by struct
    literal in 54 places across 9 crates, each to take the new field), carried into the
    line layout cache key, and applied after shaping: each glyph moves right by the
    spacing times the graphemes before it in its run, and the run grows by the spacing
    per grapheme, as Chromium adds it after every character.
  - Text content (R41, landed `2d9e49c`): `Window::text_content` (by id, `aria_id` or focus
    handle) reads an element's painted text as `innerText`; nodes whose role takes its
    name from content are named by their text; labelled-by targets give their text; static
    text becomes `Label` nodes in the accessibility tree; `aria_hidden` drops decoration.
    Next in Rustryx: `aria_hidden` where upstream has `aria-hidden` (837 places), the
    inline flow and rich-text paragraphs reporting their text (`record_text_content`), and
    the entries it closes (below).
  - Text content (R41, as planned): several entries come down to "GPUI cannot read an
    element's text": TableSelectionToolbar's count label, Selector's empty texts,
    LineClamp's tooltip text, DialogHeroHeader's and others' names from element
    children, the chat log announcing names, `aria-labelledby` targets read for their
    text. The frame records the text each element paints (as R26's painted tree does for
    headless runs); `Window::text_content(id)` reads an element's, as `innerText`
    does; and AccessKit nodes whose role takes its name from its contents, and the
    targets of labelled-by relations, get that text, as browsers compute names.
  - Sticky containment (R18 addition, built `769fb8b`): R18 takes the clip (`content_mask`) as a
    sticky element's scrollport, so a ScrollableArea's viewport always is one. Upstream's
    `when_scrollable` makes a fitting viewport `overflow: visible`. In the fork a
    `clip_only_when_scrollable` style keeps the scroll container's layout but pushes no
    content mask while its content fits; `Interactivity::prepaint` pushes
    `style.overflow_mask` (div.rs about 2873 and 3134) before it computes this frame's
    `scroll_max` (about 2991), so the fit must come from the layout's content size first,
    or the first frame that overflows draws unclipped.
  - Partial redraw: on a software renderer a page with one animation (Status's spinner,
    ChatReasoning's shimmer, a chart) draws at about 50 to 60 ms a frame in headless
    Chrome (tools/browser-check.mjs), where a page at rest draws at 5 ms; GPUI repaints
    the whole window for any animation frame.
- **M25 LAM ASM readiness (first; decided and done 2026-11-30; the details and what needs a real machine are in [LAM_ASM.md](LAM_ASM.md)).** Rustryx is the UI layer of LAM ASM's
  Rust rewrite (`../../LAM ASM`), the desktop app and the hosted web/PWA both in Rust (the
  owner's choice). Its React UI (about 40,600 lines, 22 apps) uses a small kit Rustryx covers
  (Button, Card, Badge, Dialog, Sheet, Menu, Popover, Tooltip, Switch, Checkbox, Segmented,
  Tabs, Skeleton, Toast with Undo, sortable tables, text/number/password/date/time/file
  fields, Selector, Typeahead, CommandPalette, AppShell, SideNav, TopNav, charts with
  candlesticks and a brush, LogStream, Markdown). What it needs beyond that, in order:
  - Stage 1, Rustryx: a ColorPicker (LAM ASM's two colour fields; not in Astryx, so a
    documented extension in Astryx's style); `save_file` (a save dialog natively, a download
    on the web: AI Review's export); URL routing on the web (the address and the back button
    follow the app's route, as `?page=` does for the gallery); a LAM ASM-like example app
    (`examples/`: the shell, MT5 Account Stats with its balance and candlestick charts and
    profit calendar, a scheduler's week grid, the console's log stream, settings forms,
    dialogs with the safety tiers, toasts with Undo, the command palette), native and web,
    with headless snapshot tests in CI, proving every part LAM ASM needs.
  - Stage 2, native desktop (fork): a system tray icon with a menu and a state colour (LAM
    ASM's tray), Windows first; desktop notifications (Windows toasts, macOS
    UNUserNotificationCenter, Linux's org.freedesktop.Notifications). Done: R47 and R48
    (`b2f0ad8`); in Rustryx, tray pictures (`rustryx::icons::tray`), `notify` (a desktop
    notification or a Toast), the example's desktop module and `rustryx docs desktop`.
  - Stage 3, web (fork's gpui_web): screen readers (the AccessKit tree mirrored to a hidden
    ARIA DOM, with focus and actions back to GPUI; DESIGN.md requires WCAG 2.2 AA);
    password autofill (credential fields as real DOM inputs with `autocomplete`, their values
    synced); a host for a real DOM element at an element's bounds (Turnstile's widget);
    the PWA's host page (manifest, service worker) and Web Push subscription from Rust; a
    release wasm build that is small enough for phones (size settings, wasm-opt; measured).
    Done in the fork: R44 to R46 (`66deab3`).
  - Stage 3 in Rustryx (2026-11-30), on R44 to R46: TextInput's credential fields
    (`credential`, `credential_form`, upstream's `autoComplete` as `auto_complete`;
    `rustryx_primitives::editing::credential` reports them and applies autofill as the user's
    edit); DomHost and Turnstile (extensions; natively nothing); HoldButton (an extension, the
    T3 hold, from the example); a press on a Field's label or description focuses and clicks
    its control (KNOWN_ISSUES' entry closed); `rustryx_primitives::web_push` (permission and a
    PushManager subscription with a VAPID key; web-sys features only); the web template
    (`tools/web-template`: page, manifest, icons, service worker) and `cargo xtask web --app
    lam-asm`; the `wasm-release` profile with `--release` running `wasm-opt` when it is
    installed (sizes in [LAM_ASM.md](LAM_ASM.md)). The example has a sign-in screen (credential
    fields and Turnstile on the web, the device flow natively) and uses HoldButton.
  - Not Rustryx's: start at sign-in, a single instance, WebSockets, Stripe (server-side and
    links out), which LAM ASM's Rust code does with ordinary crates.
  - Everything else left in M19 to M24 (the Storybook comparison, the scrolling bundle's
    remaining parts, letter-spacing uses beyond LogStream and Sankey, partial redraw,
    paragraph bidi, M22's media and dictation features, M23's profiling, M24's renames and
    1.0 release) stays planned and documented; it follows M25.
- **M21 Component fidelity.**
  - Stage 1, every Components entry in KNOWN_ISSUES fixed to upstream's behaviour or proven a
    platform limit: Table, selectors, lists, dates and pickers, AppShell, Markdown, Chat, the
    composer, Carousel, gestures, charts, lab components, Schedule, Comments, rich text,
    templates; every `docs/theme-overrides-todo.md` rule hand-ported. Found in M18: Popover's
    and Tooltip's `anchorRef` through named anchors (with Button FR19's press scale);
    DropdownMenu's sheet rows whose end-content checkbox or switch keeps its own press; every
    date style written in `Intl`'s form for its option bag (ICU4X's medium date is
    numeric in German, `09.03.2024`, where `Intl` writes `9. März 2024`), with the
    forms exported from Node as the date ranges are; DateInput's formatted date in its
    locale's direction.
  - Stage 2, side-by-side with upstream's Storybook: `pnpm storybook:build` in `../Astryx`,
    every story captured headless in light and dark and in two themes, the gallery's matching
    examples captured with `--snap`, and every difference fixed.
  - Stage 3, accessibility audit: every component's `--a11y` tree against upstream's ARIA
    (roles, names, states, relations, keyboard paths), and on Windows the UI Automation tree of
    a real window through .NET's `System.Windows.Automation`. Found so far: upstream sets
    `aria-controls` in about 50 components (popup triggers, Collapsible, SideNav, TabList,
    Typeahead, CommandPalette...), the port in six; each trigger names its surface's
    `aria_id` (fork patch R15).
  - Progress (2026-11-30), stage 3: `aria-controls` ported in about 35 upstream cases
    (popup triggers, date inputs, selectors, Typeahead, CommandPalette, Collapsible, Banner,
    MetadataList, CodeBlock, SideNav, Tab, TopNav, AppShell, MobileNav, lab Comments,
    DiffViewer, Schedule), List's and TreeList's headers through `aria-labelledby`,
    ChatMessageList as a polite live region with each message labelled by its name row,
    LogStream's `aria-live`; each relation has a test that reads the accessibility tree
    (R29). OverflowList's measuring copy is inert, as upstream's is (its duplicate node ids
    panicked once a screen reader attached). MultiSelector's action cell clicks its first
    focusable element, as upstream's `querySelector` does (R30's `focus_handles_within`
    and R32). RichTextEditor is labelled by its field's label and described by its
    description, status message, placeholder (while empty), counter and Tab hint, in
    upstream's order; Field's label, description and status message are named nodes
    when the field has a `label_id`.
  - Done (2026-11-30): upstream's `layerTextReset` at every layer's content boundary
    (`rustryx_primitives::set_layer_text_reset`, set by `rustryx_theme::init`; `Measured`
    lays out, prepaints and paints a layer's content inside it). Found then: upstream's
    `layerTextReset` (font family, size, weight and
    leading from the body tokens; normal style, start alignment, no transform, normal
    letter and word spacing, normal white space) at every layer's content boundary
    (`useLayer`, Dialog, Drawer, BottomSheet, Lightbox, MobileNav, ToastViewport) has no
    counterpart: a layer's content inherits its trigger's text. Plan: `rustryx_primitives`
    takes a reset from the components crate (`set_layer_text_reset`, theme tokens) and
    prepaints each layer's deferred content inside `Window::with_text_style` (a deferred
    draw keeps the text style stack it was prepainted with). Left: a HoverCard trigger
    that is plain text (no node to carry the relation); TreeList rows are now labelled by
    their label element (below).
  - Done (2026-11-30), fork patch R41 (text content) put to use. Decoration upstream marks
    `aria-hidden` is `.aria_hidden(true)` where the port renders it (group and section
    headings in menus, selectors, Typeahead, CommandPalette and the trigger menu; Kbd's
    keys; breadcrumb separators; Field's dot; pagination's ellipsis and noun; slider marks
    and track; Stepper's indicators and summary; the sort rank; TabList's scroll arrows and
    menu chevron; wheel copies; the date sheets' weekday rows; Banner, Citation, EmptyState
    and status-dot icons; a nameless Avatar; Skeleton; Button's loading content; decorative
    spinners; the chat composer's placeholder, drawer summary and dictation bars;
    collapsed TopNav groups, LayoutPanel and swipe panels; Lightbox's neighbour pages;
    OverflowList's measuring copy; the reorder copy; CodeEditor's gutter; Comments' rails
    and dots; DiffViewer's markers and counts; ListInput's column labels; NavigationStack's
    covered bar title, dims and bar background; the large play control; Schedule's header,
    hour labels, time zone label and chips; TabBar's lens, badges and icons;
    TabBarMoreList's label and badge; CommentPin's rail and count). The inline flow
    (`text/inline.rs`) and the rich-text paragraph report the text they paint with
    `Window::record_text_content` (a link's words from inside its stand-in; a paragraph's
    hidden from assistive technology where its runs' stand-ins expose it). Upstream's
    `useAnnounceRenderedText` is `rustryx_primitives::AnnounceRenderedText`:
    TableSelectionToolbar's `render_selection_label` and Selector's and MultiSelector's
    `empty_text` and `empty_search_text` take content and announce the text it renders.
    List's and TreeList's headers name them through `aria-labelledby` alone (List's
    `label` became `aria_label`, for a list without a header; TreeList gained
    `aria_labelled_by`); a TreeList row is labelled by its label element and typeahead
    matches the text it renders; a ChatMessage is read by its name row and its text, the
    sender fallback only when the name paints no text; LogStream's rows are text nodes of
    its live log (its `announce` workaround is gone); LineClamp's tooltip is its text
    content; DialogHeroHeader's element title names the dialog
    (`FocusScope::title_labelled_by`) and its text title is a level-2 heading node;
    TabBar takes `aria_labelled_by`; a Heading is named by its contents. Each has a test
    that reads `text_content`, an announcement or the accessibility tree.
  - Progress (2026-11-30): every Gregorian date style is written in `Intl`'s form:
    `spec/cldr.json` holds Node's `formatToParts` forms of 28 option bags in 108 locales,
    and each field takes the ICU4X symbol whose text is the sample's; 2,991 of 3,024 forms
    match `Intl` exactly, and the other 33 differ only in CLDR 49's newer names. A region takes its
    language's form where ICU4X picks the same pattern for both. Charts' `monthYear` uses
    it (its own heuristic is gone).
- **M22 Features not built yet.**
  - Stage 1, media: system media controls (Windows SMTC, macOS `MPNowPlayingInfoCenter` and
    remote commands, Linux MPRIS over D-Bus) for MediaPlayer and AudioPlayer, VideoPlayer's
    idle cursor hide, captions from http(s) URLs.
  - Stage 2, dictation: native recognizers behind `SpeechRecognitionProvider`
    (Windows.Media.SpeechRecognition, macOS's Speech framework; Linux has no system
    recognizer).
  - Stage 3, the rest: Dynamic Type on macOS and Linux, ThreeD touch rotation, CodeBlock copy
    failure reporting, a Markdown plugin error boundary, and every other "not supported",
    "isn't drawn" or "has no" item KNOWN_ISSUES lists.
  - Stage 4, live data (the performance program in M23, item 4): a live-data layer in
    `rustryx-primitives`, so no app hand-builds one, porting the behaviour of LAM ASM's
    polling store (`../../LAM ASM/frontend/src/info/store.ts`). Each resource is polled at
    the fastest interval any reader asks for, on timers aligned to a shared grid; requests in
    flight are shared, and a tick is skipped when a fetch happened within half an interval;
    answers share structure with the last one, so unchanged rows don't render again; an
    entry goes 10 minutes after its last reader; WebSocket frames patch the same store; one
    fetch and WebSocket abstraction serves native and web. Its users: Table (keyed row
    updates without a rebuild, and virtualization that stays smooth over thousands of trade
    rows) and the charts (points appended to a series, long equity series downsampled
    inside the chart, LTTB or similar).
  - Stage 4, the cache: done (2026-12-01). `rustryx::primitives::live` (`rustryx docs live`)
    ports `store.ts` and `hooks.ts`: `Resource::new(key, fetch)`, readers through
    `subscribe`, `subscribe_selected` (a view redrawn only when the part it selects changes)
    and `use_resource` (inside a render), `Poll` for the interval, pausing and whether a
    request's start and end redraw, `fetch_now`, `peek`, `listen`, `invalidate(prefix)`,
    `set_data` (a WebSocket frame's way in) and `share_rows`, which keeps the `Rc` of every
    row an answer did not change. One timer an interval serves every resource on that
    cadence. An answer equal to the data it replaces notifies nobody, so it draws no frame.
    Fourteen tests on GPUI's test clock hold each rule. The LAM ASM example reads its fleet
    through it from a simulated backend (`LAM_ASM_LIVE=40`, `?live=40`), which is how an
    update's cost is measured (M20 stage 2). Left in this stage: the fetch and WebSocket
    transport for native and web (GPUI's `http_client` is the fetch on the web; natively an
    app installs a client, and which one Rustryx brings is the owner's choice), Table's
    keyed rows and its windowing over thousands of rows, and the charts' appending and
    downsampling.
  - Stage 4, the charts: done (2026-12-01). `rustryx::charts::downsample` thins a long
    series by Largest-Triangle-Three-Buckets (`lttb`), which keeps the peaks and troughs an
    average loses; gaps stay gaps, several series keep the rows any of them needs, rows
    are shared and not copied. `Chart::max_points(n)` does it inside the chart, once for
    each change of the data, and keeps the result so the layout made from it is kept too.
    `SeriesBuffer` is a series that grows (`push`, `replace_last` for a bucket still
    filling, a capacity that drops the oldest) and hands the chart the same `Rc` until it
    changes. Measured: fifty thousand rows cost 3.9 ms to lay out every time the chart is
    drawn; thinned to nine hundred, 1.7 ms once and 65 µs after. The gallery's Charts page
    ends with twenty thousand points drawn that way.
  - Stage 4, decided by the owner (2026-12-01): the native transport is Zed's stack, the
    fork's `reqwest_client` (reqwest on rustls) for HTTP and async-tungstenite for
    WebSocket, behind an optional feature; a browser uses its own fetch and WebSocket. And
    the order: the rest of this stage (the transport, then the Table's pinned header and
    keyed rows) comes before more cuts to the native tick (M20 stage 2).
  - Stage 4, the transport: done (2026-12-01). `rustryx::primitives::net`: `get_json` and
    `send_json` over GPUI's `cx.http_client()` (a status outside 200 to 299 is an
    `HttpError` with the status and the body), `install_http_client` (the browser's fetch on
    the web; natively reqwest on rustls, the fork's `reqwest_client`), `Socket` (the
    browser's WebSocket; natively async-tungstenite on the same threads and the same TLS
    configuration) and `listen`, which keeps a socket open and connects again after a
    loss, 1 s to 30 s apart. The native clients are the `net` feature of rustryx-primitives
    and rustryx, off by default. Tested against servers on the machine (JSON both ways, an
    error's status and body, a socket's echo, its close reason, a refusal, a drop) and the
    reconnecting on GPUI's test clock. Measured on the example with `--features net`: the
    executable 32.6 to 36.0 MB, working set 60.8 to 61.7 MB, idle unchanged, and the window
    as soon as before when the client is made after the first frame (15 ms later when it is
    made before). `cargo xtask licenses` now lists the crates of every feature. Left in
    this stage: the Table's pinned header and keyed rows.
  - Stage 4, the Table over thousands of rows: done but for kept rows (2026-12-01).
    `Table::pin_header` and `pin_header_on(surface)` keep the header at the top of a
    windowed table's own viewport (the fork's `sticky_top`; not upstream, whose header
    scrolls away, so it is opt-in). `TableColumn::fixed_height()` lets columns with their
    own cells window. And the rows' identities are kept between frames for data that is
    the same `Rc`: the table keyed every row again on every frame it drew, which grew
    with the data and not with what is shown. The example's account page has a History
    tab, five thousand closed trades in a windowed table with a pinned header, and a
    headless test holds that a screenful is built, the last row is reached and the header
    stays. Measured natively in release, a wheel notch sixty times a second: 7.4 ms a
    frame before the identities were kept, 5.7 ms after (render 4.45 to 3.05 ms), worst
    10 ms. Left of item 4: rows as kept views, redrawn when their record's pointer changes
    (for feeds where few rows change; the design is in HANDOFF's "Performance").
  - Stage 4, kept rows: done (2026-12-01; fork patch R52, `b6d93e9`), which completes item 4.
    `Table::keep_rows(KeptRows::by_eq())` makes each row of a windowed table a view GPUI
    keeps: it is drawn again when its record changes (by the comparison given), when its
    place or the number of rows changes, when the table's columns, style or pitch or a
    plugin's row state change (`TablePlugin::rows_revision`; sorting and activation report
    one, a plugin that does not turns keeping off), or when the app's own
    `KeptRows::revision` changes. The fork gained `ViewElement::stale` for it: a parent
    cannot otherwise have a cached child drawn again in the frame it is rendering. Seven
    tests hold each rule. Measured on the example's fleet (`LAM_ASM_LIVE_MOVING=4`: four
    of forty accounts move with an answer): a tick's frame 7.2 ms without kept rows and
    4.5 ms with them; when all forty move there is nothing to keep, and it is 8.5 ms either
    way. Next, by the owner's order: back to the native tick (M20 stage 2), then what a
    canvas loses on the web (stage 5 here), phones and record and replay (M23).
  - Stage 5, what a canvas loses on the web (item 5), which traders need: selecting and
    copying text (table cells, numbers and labels, with Ctrl/Cmd+C and a right-click Copy);
    browser zoom (Ctrl +/-, Ctrl+wheel) and pinch zoom honoured; find in the app where
    Ctrl+F can't work; touch scrolling with momentum and the soft keyboard with TextInput on
    Android and iOS; safe-area insets and orientation changes in the installed PWA. What
    can't be done is documented with its reason.
    - Selecting and copying: done for the mouse and the keyboard's copy (2026-12-01; fork
      patch R54, `96f0d80`). `SelectableText` (a Rustryx extension, on
      `rustryx::primitives::selection_area`) around a window's content: press on text and
      drag, double and triple click, Shift+click, Ctrl/Cmd+C, Ctrl/Cmd+A and a right
      click's Copy. A copy reads as a browser's: a row is a line with a tab between its
      cells. The gallery's pages and the LAM ASM example have it. Left, in KNOWN_ISSUES:
      touch selection, Shift+arrows, auto-scroll while dragging, layers' own areas.
    - Browser zoom: done for the desktop (2026-12-01; fork patch R55, `d1eec04`). Ctrl with
      plus, minus and zero always worked (the canvas follows the device pixel ratio);
      Ctrl+wheel and a trackpad's pinch were swallowed and are now the browser's unless an
      element zooms its own content with them. `tools/browser-check.mjs --wheel` checks it
      in Chrome. A touchscreen's pinch is still the app's alone (`touch-action: none`,
      `user-scalable=0`). **The owner's decision (2026-12-01): a phone's pinch zooms the
      page**, as a per-app setting: on for LAM ASM, while the gallery keeps its in-app
      pinch. Built (fork patch R56, `669f60b`):
      `rustryx::primitives::web_start::zoom_page_on_pinch()`, which the example calls;
      `tools/browser-check.mjs --pinch page|app` checks it in Chrome as a phone. The canvas
      is soft while zoomed, and a real phone has not seen it (M23 stage 6).
    - Safe areas: AppShell's header region, its sidenav-only phone bar and main now take
      the device's insets (upstream FR3 and FR4; `window.insets().safe_area`, which the web
      reads from `env(safe-area-inset-*)` under `viewport-fit=cover`). Left: a fullscreen
      Dialog's padding and a BottomSheet's reserve (KNOWN_ISSUES).
    - Ctrl+F: nothing to find in a canvas; an app searches its own data (KNOWN_ISSUES).
    - Stage 5 is done as far as this machine can take it: what needs a phone (momentum,
      the soft keyboard, orientation, the zoom on a real device, a sharper canvas while
      zoomed, touch selection) is M23 stage 6's.
- **M23 Verification and performance.**
  - Stage 1, real media on every platform: Windows and Linux headless and in a real window,
    macOS through CI's macOS job and its screenshots, the web in headless Chrome on the GPU.
  - Stage 2, headless against real windows: every gallery page captured both ways on Windows
    (`--snap` and `tools/capture-window.ps1 -Visible`), every difference fixed in the headless
    path.
  - Stage 3, Metal's blur and every renderer-specific feature in CI's macOS screenshots.
  - Stage 4, profiling in release builds (native and web): frame times per gallery page,
    startup, memory, wasm and binary size; what is slow is fixed and the numbers go in HANDOFF.
  - **The LAM ASM performance program (2026-12-01).** A study of LAM ASM
    (`../lamasm-perf-study`: its `PLAN.md` and `results/`) measured Rustryx against today's
    React frontend and set budgets. Real users run at most about 40 MT5 accounts, trade
    history runs to thousands of rows, and the dashboard updates every 1 to 2 s; there is no
    native mobile app and no offline mode. The baseline to beat: a 291 KB cold load painting
    in 616 ms; a 23-account dashboard painting in 304 ms with a 13.4 MB heap, 3 % of the main
    thread busy while polling. Its seven items live where they belong: (1) release builds on
    Windows, stage 4 here; (2) the PWA's download and first load, stage 5; (3) partial redraw
    and no CPU at idle, M20 stage 2; (4) a live-data layer, M22 stage 4; (5) what a canvas
    loses on the web, M22 stage 5; (6) phones, stage 6; (7) record and replay for headless
    scripts, stage 7. Each lands as its own stage through the gate, measured before and
    after, with the numbers in HANDOFF's "Performance" section.
  - Stage 4, done for the native example (2026-12-01): `cargo build --release` works.
    rustc died (`rustc-LLVM ERROR: out of memory`, exit 0xc0000409) compiling
    `rustryx-theme`, alone and with few jobs, so not for lack of memory: at `opt-level = 3`
    LLVM's inliner followed a recursion it could not see
    (`authoring/merge_components.rs`: `without_undefined` passes itself to `read_map` as a
    `&dyn Fn`), 2,461 frames deep past 14 GB when a watchdog stopped it. `#[inline(never)]`
    on that function ends it (19 s, 0.5 GB). The generated theme and token tables were not
    the cause: they are `const` data. A release build of the example and the gallery is a
    CI job (`release`, Windows, each binary drawing a frame headless) and the example's is
    in the gate. `tools/measure-native.ps1` measures a native app off-screen
    (`LAM_ASM_HEADLESS=1`): the window in 216 ms (debug 597), 57 to 60 MB, a 36.8 MB
    executable, and 3 to 4.5 % of a core at idle, which is the fork's vsync thread (M20
    stage 2). Left in this stage: what the 216 ms are spent on, and frame times per page.
  - Stage 5, the browser build's download and first load, mainly for phones. Budgets for the
    LAM ASM example: at most 2.5 MB of brotli to start; the shell painted within 300 ms;
    interactive within 3 s on Chrome's "Fast 4G" with a 4x slower CPU, and 1.5 s on desktop
    broadband; a repeat visit interactive within 1 s. First measure what the module holds
    (done, below), then cut: assets as data, not code (fonts as separate cached woff2 files,
    subset to what an app uses; icons on demand; locale data for the locales shipped; themes
    as data); feature gates, so an app links only the components it uses; `Box` or `dyn` at
    the generic boundaries where monomorphization dominates; heavy features (charts, lab,
    rich text, the code editor) in separately loaded modules if the toolchain allows it, and
    what is possible written down if it does not. The startup path: a plain HTML and CSS
    shell (the app frame and a skeleton) that paints before the module arrives;
    `WebAssembly.compileStreaming` with the right MIME type, and preload hints; the service
    worker's versioned cache checked on Android Chrome and iOS Safari.
  - Stage 5, measured (2026-12-01): the example's first download is 3.96 MB with brotli
    against 2.5 MB. `tools/wasm-size.mjs` (no installs: twiggy and cargo-bloat name functions
    but not data) reads cargo's module and the linker's map, which `cargo xtask web
    --release` now writes: code by crate from the v0 symbols, data by crate from which
    functions load each constant, each group's size on the wire. The table is in HANDOFF.
    What it says for the cuts: the weight is the platform under every screen (the renderer
    with naga's shader compiler, text shaping, the SVG renderer, image decoders, GPUI: 42 %),
    locale data (ICU's collation and date tables, CLDR, the catalogs, time zones: 19 %) and
    the components (14 %); fonts are 4 % (one theme's two families), icons 15 KB, and charts,
    lab, Markdown and syntax 4 % together, so splitting those out moves little; generic
    instances are 47 % of the code, most of them GPUI's per-view and per-element functions.
    Its first step: a load-time harness (first paint, interactive, throttled network and
    CPU, a server that sends brotli), since only the size is measured so far. The page today
    downloads the whole module before compiling it and has no preload hints.
  - Stage 5, the page and the first cuts (2026-12-01). `tools/web-load.mjs` measures a
    load in headless Chrome (a static host's brotli and caching, cold profiles, Chrome's
    "Fast 4G" and CPU throttle, the repeat visit from the service worker): first paint,
    bytes, and interactive, which is the app's own first frame
    (`rustryx_primitives::web_start::announce_first_frame`, an event the page marks). The
    template's page (`tools/web-template`) preloads the module and its script, hands the
    response straight to `instantiateStreaming`, registers the service worker after the app
    runs, and shows a shell until the first frame: the app's `web/shell.html` (LAM ASM's
    frame as HTML and CSS) or the template's. `rustryx-i18n` has a `collation` feature
    (default on; `rustryx`'s `collation`): without it text sorts by
    `plain_compare` (letters with accents and case set aside, digits by value when asked;
    it agrees with ICU's English order in the tests), and ICU's megabyte of tables is not
    linked. The example builds as LAM ASM will: one theme, no `locales`, no `collation`.
    Measured: the download 3.96 to 3.60 MB; "Fast 4G" with a 4x slower CPU about 5.9 to
    5.24 s; a 50 Mbit/s connection 1.31 s; a repeat visit 0.15 s (HANDOFF has the table).
    Learned: compiling is not the cost (V8 compiles a function when it is first called), so
    on a slow link the bytes are nearly everything, and 3 s there needs a module near 2 MB.
  - Stage 5, image formats and the WebGL2 fallback as features (2026-12-01; fork patches R49
    and R50, pinned at `f8139a4`; [gpui-fork.md](gpui-fork.md)). `rustryx`'s `image-formats`
    (on by default) is gpui's: without it only PNG decodes. gpui_platform's `webgl` is each
    app's to turn on (the gallery and `examples/consumer` do; the README's lines do); the
    LAM ASM example has it as a default feature of its own, and `cargo xtask web --release`
    builds an app whose `web/app.json` sets `webgpu_module` twice, with it and without. The
    page starts on the WebGPU-only module where the browser has `navigator.gpu`, confirms an
    adapter beside the download, and falls back to the other module where there is none or
    where WebGPU then fails to start (GPUI's cancelable `gpui:graphics-unavailable` event).
    The service worker keeps the module the page loaded. `cargo xtask web --page-only`
    assembles the page again without building. Measured: the module a browser with WebGPU
    loads is 2.91 MB with brotli (2.93 MB to download, from 3.60), interactive in 4.41 s on
    "Fast 4G" with a 4x slower CPU (from 5.24) and 1.09 s on a 50 Mbit/s connection; the
    fallback module is 3.37 MB. Found: the WebGL2 path starts slowly, 2.5 s on that CPU after
    the last byte and 0.9 s from the cache, because naga translates the shaders and the
    browser compiles them at every start (KNOWN_ISSUES).
  - Stage 5, fonts as files (2026-12-01). `rustryx`'s `bundled-fonts` (on by default) is
    `rustryx-theme`'s fallback faces and `rustryx-themes`' `fonts` (each theme's own files;
    the generated `FONTS` is empty without it). An app without it registers its fonts
    (`fonts::add_fonts`, at any time: text is laid out again), names the families every
    stack ends in (`fonts::set_fallback_families`), and can draw a shipped theme in its own
    typefaces (`fonts::map_stacks`). `tools/fetch-fonts.mjs` fetches a family from Google
    Fonts with Latin, Greek and Cyrillic and nothing else, one file a weight. The page
    fetches an app's `fonts` beside the module and its `fonts_later` when asked
    (`web_start::page_fonts`, `later_fonts`; `cargo xtask web` copies them). The example
    draws in Inter and JetBrains Mono: in the binary natively, fetched in a browser. The
    module is 2.77 MB and the first download 2.90 MB (2.93 before): the gain is small,
    because Inter with three scripts is twice Figtree's size; the reasons are the
    typefaces, the scripts, and caching.
  - Stage 5, what is left (2026-12-01): 2.90 MB against 2.5 MB, and 4.35 s on "Fast 4G"
    against 3 s. By `tools/wasm-size.mjs` on the WebGPU module, each part compressed alone:
    the components 680 KB, GPUI 487 KB, text shaping 456 KB, ICU 257 KB (its date tables are
    675 KB raw, for every calendar), the SVG renderer 252 KB, regex 234 KB (332 KB of
    Unicode tables, which GPUI's SVG renderer turns on for everyone), primitives 162 KB,
    i18n 140 KB. Candidates, none tried yet: regex without the tables it does not use (a
    fork patch for GPUI's own use, and the Markdown parser's needs checked); a `calendars`
    feature in rustryx-i18n so only the Gregorian tables are linked; usvg without text
    (icons have none); GPUI's per-view and per-element generic functions with their common
    parts moved out (47 % of the code is generic instances). Together they could reach
    2.5 MB; 3 s on "Fast 4G" needs about 2 MB and would take splitting the module.
  - Stage 5, decided by the owner (2026-12-01) for LAM ASM's web build, which
    `examples/lam-asm` mirrors. Rustryx's own defaults stay complete; each of these is
    something an app turns off or picks. (1) English text with regional formats: the 30
    translated catalogs and the collation tailorings go, dates and numbers still follow the
    user's region. (2) Fonts cover Latin, Greek and Cyrillic (Inter and JetBrains Mono), as
    separately cached files, not bytes in the module; a canvas draws only the characters
    its own fonts hold, and only emoji fall back to the browser. (3) PNG is the only image
    decoder (LAM ASM's one image is a backtest's graph). (4) Two modules, one WebGPU-only
    and one with the WebGL2 fallback, and the page loads the one the browser can run;
    `gpui_wgpu` turns wgpu's `webgl` on for every wasm build today, so the fork makes it a
    feature. Estimates until built: about 0.8 MB off the WebGPU module (0.3 locale data,
    0.2 decoders, 0.3 the fallback's shader compiler), and the fonts leave it (0.19 MB out,
    about 0.4 MB of font files beside it). That is not the whole 1.46 MB: the rest has to
    come from feature gates on the components, the regex Unicode tables, the generic
    instances and the shader variants.
  - Stage 6, phones (KNOWN_ISSUES lists frame rate and memory there as unchecked): on a real
    mid-range Android and an iPhone, the renderer chosen (WebGPU, WebGL2 or the Canvas2D
    fallback), frame time while a long table scrolls, memory after 10 minutes of live
    updates, and the time from launching the installed app to interactive; what misses a
    budget is fixed.
  - Stage 7, test support for apps: record and replay of HTTP and WebSocket traffic in the
    headless `--script` runner, so a screen is tested against recorded API responses with no
    backend (LAM ASM's frontend has no unit tests, and its plan writes one scripted test per
    app before porting it).
    - Done (2026-12-01): `rustryx::primitives::net::tape`. `tape::record` wraps the app's
      HTTP client and every `net::Socket` and writes a readable JSON tape as traffic
      happens; `tape::replay` answers from one (HTTP in recorded order, the last answer
      held; sockets on the app's clock, the virtual one in a headless run), and its handle
      lists what was asked, missed and sent. The headless runner takes `--net-replay
      tape.json` and fails a run that asks for what the tape lacks. Tests: replay and
      record through a stand-in backend, and with `--features net` real HTTP and WebSocket
      traffic against servers on this machine, recorded and then replayed with the servers
      gone. The LAM ASM example can take its fleet from a backend (`LAM_ASM_API`), records
      and replays behind `LAM_ASM_NET_RECORD` and `LAM_ASM_NET_REPLAY`, and has a test that
      drives its fleet page from `tests/tapes/fleet.json`. Left: recording in a browser has
      no file to write to (the tape is in memory); request bodies and headers are not
      matched. The browser build after items 4, 5 and 7: 3014 KB on the wire (it was 2994 KB
      before text selection and tapes, 2.90 MB before the live-data layer and the network)
      and interactive in 4.46 s on "Fast 4G" with a 4x slower CPU (4.35 s before): the
      budgets of item 2 (2.5 MB, 3 s) are further off by that much.
  - **The web's first load, the owner's direction (2026-12-02).** Asked why React's cold
    load is 291 KB and ours 3 MB, and whether wasm can be loaded lazily as React's chunks
    are, the owner chose: bring the web's first download toward React's, "even just 1 MB",
    with web-only work accepted and the desktop left as it is.
    - Why it is ten times: a React app borrows the browser's engine (layout, text shaping,
      drawing, SVG, images, date, number and time-zone data, regular expressions), and its
      291 KB is the sign-in page alone. A canvas app ships its own. Measured on the wire
      (the module with the WebGL fallback, 3.89 MB of parts): the renderer 520 KB, GPUI
      505 KB, text shaping and fonts 457 KB, SVG 251 KB, ICU's data and code 258 KB, regex
      234 KB, time zones 76 KB, image decoding 46 KB: about two thirds is engine. The UI
      itself is a third: components 686 KB, primitives 172 KB, i18n 140 KB, the app 135 KB,
      Markdown, charts and lab about 190 KB.
    - Step 1, the sign-in as plain HTML first: **done** (2026-12-02). A shell that is a
      form holds the page (`rustryxShell.hold/ready/done` in the web template;
      `web_start::shell_holds`, `shell_value`, `when_shell_done`): the example's sign-in is
      usable at 0.35 to 0.45 s on throttled "Fast 4G" with a 4x slower CPU, a few kilobytes
      in, while the app arrives underneath at 4.3 s and opens the page that was asked for
      when the form is sent. A visitor who is signed in gets the app's frame as before.
    - Step 2, the browser's own engines on the web, where upstream used them too (each an
      estimate until built): regular expressions through `RegExp` (about 230 KB; upstream's
      patterns are JavaScript's to begin with); dates, numbers, plurals, collation,
      segmentation and time zones through `Intl` (about 330 KB); SVG rasterized by the
      browser (about 250 KB); images through `createImageBitmap` (about 45 KB). Together
      near 0.85 MB, for a first download around 2.1 MB.
    - Step 2, regular expressions: **done** (2026-12-02; fork patch R57, pinned at
      `7cc2305`). Measured on the example (throttled "Fast 4G", a 4x slower CPU, medians of
      three, the build before and after in one session): 3016 to 2821 KB transferred
      (the WebGPU module 2875 to 2681 KB with brotli, the WebGL2 one 3342 to 3147 KB),
      interactive 4.42 to 4.18 s; the module 11.27 to 10.40 MB raw (MiB). The survey's 230 KB
      was close: 195 KB, the rest being the bindings and the translation that replace it.
      - `rustryx-regex` (new): `Pattern` in JavaScript's syntax and flags (`new
        RegExp(source, flags)`), `Match`, `Captures` (groups by number and name, `expand`
        for `$1`, `$&`, `$<name>`), `find_at`/`captures_at` from a position with the
        text before it in view, iterators that step past an empty match as `matchAll`
        does, `replace_all`/`replace_all_with`, `escape` (upstream's `escapeRegExp`),
        and `Text`, a text prepared for many searches. Natively the source is translated
        into fancy-regex's dialect with JavaScript's meanings (ASCII `\w`, `\d`, `\b`;
        `\s` and `.` with JavaScript's sets; `\u` escapes and surrogate pairs; literal
        `{`, `]` and `[` where JavaScript reads them so; `[]` and `[^]`). On the web each
        pattern is a number and its `RegExp`s (`g` to find, `dg` for groups) live in a
        thread-local table, so a `Pattern` stays `Send + Sync` for statics; positions
        map between UTF-16 units and UTF-8 bytes (nothing to map for ASCII), once per
        `Text`. One test suite runs on both engines, natively and in Node
        (`wasm-bindgen-test` pinned at 0.3.80, which keeps wasm-bindgen at 0.2.130), and
        CI's web job runs it, with the grammars' upstream fixture, in Node too.
      - The grammars keep upstream's source and flags as written (`xtask/src/codegen/code.rs`
        no longer translates; `GrammarDef::patterns` is `(type, source, flags)`), and the
        tokenizer prepares each code block once. Markdown's patterns are upstream's own
        again (`LINK_DEFINITION_RE`, `INLINE_DESTINATION_WITH_TITLE`, the autolink and
        emphasis classes, `NON_SLUG_CHARACTERS`, soft breaks), with no hand-written
        whitespace class.
      - Public APIs that changed: Markdown's text transforms (`TextTransformOptions::pattern`
        and the callbacks' `Captures`) and the components' `MarkdownInlinePlugin` take
        `rustryx::regex::Pattern` and `Captures`. `ignore_case` is the `i` flag now
        (it was read from `(?i)` groups), and the upstream test of declined zero-width
        matches is ported whole (`/(?=😀)/gu`, which `regex` could not write).
      - Fork patch R57: GPUI's `is_emoji_presentation` bisects a table of
        `\p{Emoji_Presentation}` (regex-syntax's ranges, checked against the regex for every
        code point) instead of compiling it, so nothing in the browser build links a regex
        engine (CI checks the example's tree). What is left is `regex-automata`'s DFA
        search under `icu_list`, 2 KB, which goes with the `Intl` part.
      - `rustryx-richtext` still uses fancy-regex and regex directly (32 patterns through
        its own JavaScript translation); it is not in LAM ASM's build, and moving it to
        `rustryx-regex` is left for when it is.
    - Step 2, `Intl`, surveyed (2026-12-02): who links ICU4X and jiff into the web build is
      `rustryx-i18n` (everything: numbers, plurals, lists, units, dates in 16 calendars,
      ranges, times, instants, relative time, display names, zones), `rustryx-charts` and
      `rustryx-lab` directly; `icu_normalizer` and `icu_properties` stay (URL parsing,
      typeahead and heading slugs need them, and `Intl` has no NFKC or Unicode
      properties), as do `icu_calendar` (calendar arithmetic: upstream needs `Temporal`
      for it, which Safari lacks) and `icu_segmenter` (GPUI's). Of `rustryx-i18n`'s
      generated CLDR tables, 99.7 % (`DATE_FORMS`, `DATE_RANGE_MEDIUM`, `CALENDAR_NAMES`,
      `WEEK_OF_YEAR`: Node's `Intl` output, exported) are what `formatToParts`,
      `formatRange` and `DisplayNames` answer in a browser. The design: a crate
      `rustryx-intl` (no GPUI, so it tests in Node as cheaply as `rustryx-regex`) with one
      API and two halves, ICU4X and jiff natively and `Intl` on the web, under
      `rustryx-i18n`, charts and lab, whose public APIs stay. Stages, largest first: zones
      (jiff's database), then dates, times, ranges, relative time and display names
      (`icu_datetime`'s data and the four tables, about 225 KB, all or nothing since
      `icu_datetime` leaves only with its last caller), then numbers, plurals, lists and
      units (about 25 KB), then `Intl.Locale`; `Intl.Collator` for apps that keep
      `collation`. About 300 to 350 KB in all.
    - Step 2, time zones: **done** (2026-12-02). `rustryx_intl::Zone` (the system's zone,
      a zone by IANA name, the offset at an instant, a wall clock read back as `Date`'s
      "compatible" reads it): jiff and its bundled database natively, exactly as before;
      on the web one cached `Intl.DateTimeFormat` per zone (en-US, `h23`, the era) and
      the reading back by offsets a day either side, upstream's `getTimeZoneParts`
      algorithm. Every zone lookup in `rustryx-i18n`, charts and lab goes through it; the
      workspace's jiff has no zone features, which `rustryx-intl` turns on natively only.
      Charts' unused `icu_calendar` and `icu_datetime` went. Measured (the build before and
      after in one session): the WebGPU module 2681 to 2617 KB with brotli (10.40 to
      10.14 MB raw), 2821 to 2758 KB transferred; interactive on "Fast 4G" 4.41 to 4.33 s
      (the machine was busier than for the regex measurement, whose "after" read 4.18 s).
      - Found on the way: **the browser build read every "local" time as UTC.** jiff was
        built without its `js` feature, so `TimeZone::system()` found no zone in a
        browser and fell back to UTC: today's date, the clock, `TimeZoneChoice::Local`,
        charts' `Date` and the schedule's browser zone. The zone is the browser's now; a
        test in Node with `TZ=America/Sao_Paulo` (CI's web job runs it so) checks the
        system zone is the process's and agrees with `Date.getTimezoneOffset`.
    - Step 2, dates and times: **done** (2026-12-03). Every date, time, range, instant, zone
      name, relative time and display name in a browser is the page's `Intl`'s
      (`formatToParts`, `formatRange`, `RelativeTimeFormat`, `DisplayNames`), asked with
      upstream's own option bags; natively it is ICU4X's, moved into `rustryx-intl`'s
      native half unchanged. `rustryx-intl` gained `format_date_to_parts`,
      `format_date_range`, `weekday_names`, `format_time_to_parts`, `format_hour`,
      `format_instant`, `format_zone_name`, `format_relative_time`,
      `calendar_display_name` and `week_field_name`; `rustryx-i18n` keeps its public
      functions (`DateStyle`, `Width`, `PartKind` and `DatePart` are re-exported from
      `rustryx-intl`), its post-processing, and in a browser upstream's `withTemporalDay`
      (the browser's names, ICU4X's calendar arithmetic) and `formatRange` in every
      calendar as upstream. Codegen writes the four Intl-form tables into
      `rustryx-intl/src/generated/cldr.rs`, compiled natively only; `icu_datetime` and
      `icu_time` are native-only dependencies (CI checks the example's wasm tree). The
      shared suite (9 locales, 8 calendars, ranges, times, instants in 5 zones, zone names,
      relative times, display names) checks native answers exactly and, in Node, the web
      half against Node's own `Intl` with upstream's options. Measured beside the zones
      build: the WebGPU module 2617 to 2401 KB with brotli (10.14 to 9.11 MB raw), 2758 to
      2542 KB transferred, interactive on "Fast 4G" 4.28 to 3.98 s; the gallery's Dates,
      Time and Inputs pages draw in headless Chrome with no errors. Where the builds differ
      is in KNOWN_ISSUES (field sets, CLDR versions, U+202F). Left: Schedule's ranges
      still collapse two labels the port's way in both builds; `rustryx-i18n`'s
      browser-only code is exercised by the gallery, not by a Node test (the crate needs
      GPUI).
    - Step 2, numbers, plurals, lists and units through `Intl`: **measured and held**
      (2026-12-03). What ICU4X still links for them (`icu_decimal`, `icu_plurals`,
      `icu_list`, `icu_experimental` with `icu_casemap` and `icu_pattern`, and
      `regex-automata` under `icu_list`) is 17 KB of the compressed module (0.7 %), for a
      port through `rustryx-i18n`'s number formatting, charts' and lab's. The owner chose
      "later" (2026-12-03). What stays of ICU4X in the web build otherwise: normalization and properties
      (37 KB; URL parsing, typeahead, heading slugs), locale and provider (12 KB), calendar
      arithmetic (10 KB) and GPUI's segmenter (9 KB).
    - Step 2, SVG and images through the browser: **done** (2026-12-03; fork patch R58,
      pinned at `f3de4d1`; gpui-fork.md has it as built). In a browser build GPUI hands
      pictures to the page: an `<img>` decodes each SVG document once and a canvas draws it
      at every size asked for (the alpha channel for icons, BGRA for images);
      `createImageBitmap` decodes raster images for `img()` and the clipboard. A pending
      decode paints nothing and notifies its view once when it settles, so idle stays at
      zero frames (measured: 0 animation frames in 10 s on the console page). usvg, resvg,
      tiny-skia, their parsers and the PNG codec are native-only (CI checks the example's
      wasm tree); `rustryx-icons`' tray is native-only. Native pictures are pixel-
      identical. Measured: the WebGPU module 2401 to 2092 KB with brotli (9.11 to 7.75 MB
      raw), 2542 to 2233 KB transferred; interactive on "Fast 4G" 3.62 s, against 4.25 s
      for the zones build beside it (the dates build read 0.3 s under the zones build in
      its own session). What differs in a browser is in KNOWN_ISSUES (an icon a frame
      late the first time, the browser's antialiasing, SVG text in system fonts, first
      frames of animations). The images part was planned apart (about 45 KB); it came
      with the SVG part, since both are GPUI's one loader.
    - Binaryen's `wasm-opt` (2026-12-03; the owner had it installed: version 133, outside the
      repository, named by the user's `WASM_OPT`; HANDOFF has the path). It barely moves the
      download: rustc's `opt-level = "z"` with whole-program LTO already did what brotli
      sees. On the example's WebGPU module: none 2092 KB with brotli, `-Oz` 2103 KB
      (0.7 MB smaller raw), `-Os` 2099, `-O2` 2095, `-O1` 2084 (the WebGL2 module: none
      2561, `-O1` 2552, `-Oz` 2580). `cargo xtask web` runs `-O1` now (it ran `-Oz` when
      installed): 2233 to 2226 KB transferred, interactive unchanged (3.64 s against
      3.65 s). It stays for step 3, whose splitter (Dioxus's) runs it after splitting.
    - The owner's decisions (2026-12-03): numbers, plurals, lists and units through `Intl`
      wait ("later": 17 KB); step 3 starts with a prototype: Dioxus's `wasm-split` on two
      or three of the example's pages, measured, before splitting more.
    - Step 3, the prototype: **built** (2026-12-03). `cargo xtask web --app lam-asm --release
      --split` turns on the example's `split` feature: Scheduler, Settings and AI Review are
      each a module of their own (Dioxus's `wasm-split`, 0.7.10: `lazy_loader!` in
      `examples/lam-asm/src/split.rs`, the splitter in `xtask/src/web_split.rs`), fetched
      the first time the page opens; the page draws the app's loading state meanwhile and
      a "could not load" state if the module never arrives. The build links with
      `--emit-relocs` (and without string merging, below), runs wasm-bindgen with
      `--keep-lld-exports --no-demangle`, the splitter, and `wasm-opt -O1` on each module;
      the page preloads the chunk loader and the service worker keeps the chunks. Without
      `--split` the build is as before. Measured against an unsplit build of the same
      source (Fast 4G, 4x slower CPU, medians of three): the WebGPU main module 2085 to
      1713 KB with brotli (7.49 to 6.00 MB raw; the WebGL2 one 2553 to 2187 KB), the first
      download 2226 to 1856 KB, interactive 3.50 to 3.14 s; a repeat visit is unchanged.
      The chunks: Scheduler 98 KB, Settings 218 KB, AI Review 294 KB; on "Fast 4G" a
      page's module is in 0.55 to 0.76 s after its loading state first draws (0.26 s of it
      waits behind that frame's work). Idle stays at zero frames.
      - What moved: components 673 to 400 KB in the main module (363 KB in the chunks),
        Markdown 66 to 3 KB, URL parsing 27 to 1 KB, i18n 65 to 29 KB, and GPUI's generic
        instances for those pages. What stayed: GPUI's core (484 to 473 KB), charts (the
        stats page), and lab's week view, which `scheduler::State::new()` builds at start.
      - Found in the tools: wasm-bindgen 0.2.130 demangles names, so the splitter matched
        60 of 23,000 functions (`--no-demangle`); the splitter wants a `main` (an empty
        export); and it zeroes strings the linker merged between the main module and a
        chunk, which broke naga's shaders in the WebGL2 module: string merging is off in
        split builds (about 2 KB raw). Its shared chunk is never filled, so chunks repeat
        shared code (Scheduler and Settings carry the same 156 KB raw).
      - Further, estimated: split points for stats, console, accounts and the sign-in,
        building the scheduler's view only when its page opens, prefetching chunks after
        the first frame: another 150 to 250 KB, a first download near 1.6 to 1.7 MB. Below
        that is GPUI, text shaping and primitives (about 1 MB): step 4.
    - Step 3: **done** (2026-12-03, the owner's choice after the prototype: finish it). Every
      page of the example but home is a lazy part: stats (with its account and history
      routes), scheduler, settings, AI Review, and console, accounts and the app's sign-in
      page together (alone they were 39, 13 and 18 KB, less than a round trip on "Fast 4G"
      costs). The sign-in's part is not fetched while the HTML shell holds the page. The
      scheduler builds its week view when its page first draws, which took lab's week grid
      out of the main module. After the first frame and the later fonts, the app prefetches
      the parts at low priority, one at a time in idle moments, never while offline or
      when the browser asks to save data; it draws nothing (idle stays at zero frames), and
      a page whose part is in draws with no loading frame. The split build is the example's
      default (`web/app.json`'s `split`; `--no-split` builds the whole module); the gallery
      stays whole. CI's web job checks both modules with `--features split`. Fixed on the
      way: the page's observer that caches parts fetched before the service worker takes
      over re-fetched them endlessly (its own cache writes looked like new fetches).
      Measured against `--no-split` from the same source (Fast 4G, 4x slower CPU, medians
      of three): the WebGPU main module 2085 to 1506 KB with brotli (7.49 to 5.18 MB raw;
      the WebGL2 one 2552 to 1981 KB), the first download 2227 to 1649 KB, interactive
      3.59 to 2.90 s, so the 3 s budget is met; a repeat visit 369 to 351 ms; signed out,
      the app is ready under the shell in 2.70 s against 3.45 s. The parts: stats 160 KB,
      the small three 62, scheduler 155, settings 256, AI Review 331 (2469 KB in all with
      the main module, 384 more than the whole module: shared code repeated in parts, all
      off the first load).
      - What stays in the main module: GPUI (472 KB) and text shaping (379 KB), the engine
        every screen needs; components 673 to 347 KB, the shell and what it draws on every
        route (the mobile nav sheet, menus, the command palette, tooltips, toasts, dialogs
        with the safety confirmation's HoldButton, AppShell, the navs, home's tiles); the
        app 130 to 63 KB; primitives 167 to 152 KB; ICU 69 to 44 KB.
      - Left: the command palette, shortcuts dialog and safety dialogs could load when they
        open (about 60 to 80 KB raw); the splitter's shared chunk, filled, would remove
        about 444 KB raw repeated across parts (whole sessions, not the first load); a part
        that fails to load stays failed until a reload.
    - Step 4, research: **done** (2026-12-03; a read-only survey, no code). What GPUI's web
      text is: upstream's cosmic-text system (harfrust shaping, swash rasterizing with
      hinting, no system fonts) plus gpui_web's canvas fallback for emoji, which already
      draws clusters with `measureText`, `fillText` and `getImageData`. What the platform
      text system must give GPUI is per-glyph positions with string indices; wrapping is
      GPUI's own, and selection (R54), `value_text` (R53) and letter spacing (R38) need only
      one glyph per cluster carrying its index. What the 379 KB group is (each part alone):
      harfrust 134 KB, skrifa 89 (hinting 51), swash 51, cosmic-text 48, read-fonts 37 (and
      two versions each of skrifa and read-fonts), Unicode tables about 48.
      - Browsers (late 2026): no API gives glyph ids. Chrome's extended `TextMetrics`
        (`getTextClusters`, `fillTextCluster`, `getIndexFromOffset`) is proposed for 160
        (stable 2027-01-05) and behind a flag in 158; Firefox has no position, WebKit is
        neutral. HTML-in-canvas is on by default in Chrome 158, supported in principle by
        WebKit. Everyone has `measureText` bounds, `letterSpacing`, OffscreenCanvas text,
        `Intl.Segmenter` (no line breaks); OpenType features only through `@font-face`'s
        `font-feature-settings`. Measured in Chrome 158: `measureText` 5 µs a label,
        prefix measurement 50 µs a label (quadratic), `fillText` plus readback 45 µs a
        glyph or run. Flutter's WebParagraph (experimental, 2026-11) rebuilt its paragraph
        layout on text clusters and took CanvasKit from 5.46 to 3.75 MB: the precedent.
      - The designs and their floors (first download, from 1649 KB): (a) the browser
        rasterizes, Rust shapes: about 1.51 MB, and loses context between clusters; (b) the
        browser shapes and draws, measured from Rust, one pseudo-glyph per grapheme cluster
        (clusters from `getTextClusters` where it exists, prefix measurement elsewhere;
        `fillTextCluster` or `fillText` into GPUI's atlas; bidi runs kept in Rust): about
        1.25 to 1.3 MB, and system fallback fonts for CJK, Arabic and emoji come free;
        (c) DOM text over the canvas: about (b)'s size, but it breaks compositing
        (popovers, backdrops, blur, opacity, layers), which is why Flutter removed it;
        (d) Rust shaping slimmed (no hinting, one version of each font crate, no swash):
        1.48 to 1.58 MB with no visible change. Beyond text, GPUI's generic instances behind
        `dyn` (an estimated 100 to 150 KB) and the shell's components and primitives: with
        (b) and those, about 1.07 to 1.14 MB.
      - The survey recommends (b) first, as a measured prototype beside today's text system
        (a feature of gpui_web, as WebGL2 was in R50), falling back to (d)'s low-risk part
        where a browser does it poorly. The decision is the owner's: text would look like
        the browser's, not the native build's, and Firefox and Safari would get the
        prefix-measured path.
    - Step 4, the prototype of design (b): **built and kept** (2026-12-03; the owner chose the
      prototype, then to keep it on in the example's web build and to test Firefox here and
      Safari in CI next). Fork patch R59 (gpui-fork.md): gpui_web's `browser-text`, off by
      default, on in the example through `web/app.json`'s new `features` (`cargo xtask web
      --without browser-text` builds the cosmic-text way; `--features` adds others, e.g.
      `gpui_platform/browser-text` for a gallery build). Measured, both builds split as the
      default (Fast 4G, 4x slower CPU, medians of three): the WebGPU main module 1506 to
      1192 KB with brotli (5.18 to 4.05 MB raw; harfrust 135, skrifa 90, swash 51,
      cosmic-text 39, gpui_wgpu's text 36, read-fonts 35 KB left; gpui_web grew 23), the
      first download 1649 to 1336 KB, interactive 2.89 to 2.62 s; idle stays at zero
      frames. In Chrome 158 the pictures match the cosmic-text build in layout, truncation,
      wrapping, kerning and `tnum` columns; selection copies the same text and carets sit
      in the same places; Hebrew, Arabic and Chinese draw with the system's fonts where the
      canvas build drew boxes. Costs: the first draw of a text-heavy page is slower on the
      4x slower CPU (the stats page: 57 ms of layout and 51 ms of glyph drawing in the
      first frame; a navigation's frame 272 ms against 246), most of it reading glyph
      images back; antialiasing is grayscale; per-cluster drawing loses contextual forms
      (JetBrains Mono's code ligatures).
      - Left: Firefox and Safari (font readiness, the prefix path); the production cuts in
        gpui-fork.md's R59 entry; GPUI's generic instances behind `dyn` and the shell's
        components, which are what stand between 1.34 MB and 1 MB.
    - Step 4, other browsers (2026-12-03; the owner had Firefox installed here, portable, and
      Safari checked in CI). `tools/firefox-check.mjs` drives Firefox over WebDriver BiDi
      (Firefox dropped Chrome's protocol): pages, console and errors, scripted input, prefs,
      screenshots. Firefox 161 draws the example's text as Chrome does (it runs the WebGL2
      module and the prefix path); under `privacy.resistFingerprinting` every glyph was
      noise, fixed by fork patch R60 (glyphs staged to the atlas as snapshots instead of
      read back). `tools/safari-check.mjs` drives safaridriver; CI's macOS job runs it on
      the example (`tools/ci-macos.sh safari`, artifact `safari-screenshots`): Safari 27.2
      draws the release build's pages as Chrome and Firefox do (its first run, on a debug
      build, never drew, and the check then failed nothing: it fails such a page now).
      A timing test in rustryx-richtext (`exports_3000_paragraphs_with_double_spaces`)
      missed its bound by 0.05 ms once on the shared macOS runner and passed on a rerun. The shared host and page checks are `tools/static-host.mjs` and
      `tools/page-check.mjs`.
    - Step 3, pages as lazy chunks: wasm code splitting (the split points and build step
      Leptos 0.8.5 and Dioxus 0.7 ship; `wasm_split_cli_support` is the standalone tool).
      Only the UI third can be split; perhaps 0.5 MB leaves the first download.
    - Step 4, research: text shaping and glyph rasterization by the browser (gpui_web has
      a canvas fallback for missing glyphs already). Without it 1 MB is out of reach: the
      renderer, GPUI and text are 1.4 MB by themselves.
    - The native app is untouched by all of it: each step is `cfg(target_family = "wasm")`
      behind the API the desktop build keeps.
  - **LAM ASM's bridges, Rustryx's side (2026-12-04; the owner's list: items 1 to 6 first,
    then the budget misses and optional items, device testing later).** From LAM ASM's
    `docs/RUSTRYX_BRIDGES.md` and `UI_CONTRACT.md` (read only), what Rustryx itself owed:
    - The service worker's never-cache list (bridge B-10): `web/app.json`'s
      `network_only` (paths under the app's base) are left to the network, navigations
      included (no offline fallback to the page), and no answer marked `no-store` or
      `private` is kept on any path; the example carries LAM ASM's list. Before, the
      template's worker kept every same-origin GET, which would have served LAM ASM's
      `/api` answers stale. Checked in headless Chrome (`tools/checks/sw-network-only.json`).
    - The dev server's proxy (bridge B-08): `web/app.json`'s `dev_proxy` (or `--proxy`,
      `--proxy-paths`, `--no-proxy`) forwards paths to `wrangler dev`, every method with
      its body, answers streamed, WebSocket upgrades pumped both ways; std-only.
    - Lazy pages that fail to load: the loader retries with backoff and on `online`, so
      the app's one-shot load only sees success; a page waiting says so after 1.5 s and
      offers a reload; the prefetch goes past a failing part and comes back for it.
      Checked offline and with a part blocked (`tools/checks/split-*.json`).
    - `tools/wasm-guard.mjs`: an app's wasm dependency tree checked against what the web
      build leaves out (regex engines, jiff's zone database, `icu_datetime`, the SVG
      renderer and PNG decoder; naga and wgpu-core for a WebGPU-only module), with who
      pulls each in; CI's web job runs it on both modules. For LAM ASM linking
      `lamasm-core` into its web app.
    - The release web build after these: 1340 KB transferred (1336 before), interactive
      2.61 s, idle zero frames.
    - Browser text for production and pictures under fingerprinting protection: fork
      patches R61 to R65 (gpui-fork.md): a bounded glyph table, batched glyph drawing
      (34 to 15 ms of glyph drawing opening the stats page on a 4x slower CPU), the
      prototype's switches gone, code ligatures, and icons and images staged to the atlas
      where canvas readback is randomized. Load unchanged (2.60 s), 5 KB more module.
    - `docs/LAM_ASM.md` brought up to date, with each of LAM ASM's bridges mapped to the
      Rustryx API that replaces it.
    - The native window within budget: 226 to 164 ms (fork patch R66, DirectX devices made
      while the platform starts; the release example a GUI program, not a console one);
      HANDOFF has the breakdown.
    - Single instance (bridge B-01): `rustryx::primitives::single_instance::claim(app_id)`
      gives `Primary` (whose `listen` hears later launches on the main thread, with their
      arguments and working directory) or `Secondary` (the running instance was told). A
      named pipe per user and session on Windows (owner checked, `AllowSetForegroundWindow`),
      a lock file and a Unix socket on macOS and Linux, nothing on the web. The example's
      second launch brings its window forward or reopens it from the tray. Tested with two
      processes on Windows and Linux (WSL).
    - Toward 1 MB, the app's side (2026-12-04): the shell's closed overlays (the command
      palette, the shortcuts dialog, the safety confirmations with HoldButton) are one lazy
      part (`overlays`), fetched when one opens or by the prefetch after the pages; a
      confirmation acts only from its own dialog's buttons, which live in the part. And
      numbers, plurals, lists and durations come from the browser's `Intl` on the web
      (`rustryx_intl::NumberFormat`, `PluralRules`, `ListFormat`; native answers unchanged
      over 24,618 cases), so `icu_decimal`, `icu_plurals`, `icu_list`, `icu_experimental`
      and `regex-automata` left the web build (on wasm-guard's deny list). Measured: 1345 to
      1268 KB transferred (the WebGPU main module 1199 to 1123 KB; 63 KB the overlays, 14 KB
      `Intl`), interactive 2.74 to 2.62 s, idle zero; parts grew 147 KB in all (shared code
      repeated: the splitter's shared chunk is still unfilled). Where native and web
      numbers differ: grouping in durations of 1000 hours or more (the web follows
      upstream's `useGrouping: false`), and CLDR versions (Arabic percent marks, French
      spaces, a few plurals). Fixed fraction digits round half-to-even on the web to match
      native (`roundingMode`, Chrome 106, Safari 15.4, Firefox 116).
    - GPUI's generic instances: **measured, not landed** (2026-12-04). Each family's cost
      on the wire in the main module, if every copy vanished: 124 KB of 1123 in all
      (render_view 46, Drawable's methods 24, spawn 16, on_mouse_event 12,
      update_window_id 11, update_entity 10, use_keyed_state 8). But Zed already splits
      the shared bodies of update_entity, update_window_id, spawn and the views' layout
      and paint; render_view is one line, its size the components' own render code
      inlined; what is left to share is Drawable's bookkeeping and use_keyed_state's.
      Drawable rebuilt on a non-generic frame (a 690-line change to a file the fork
      already patches) took 6.7 KB with brotli off the main module (67 KB raw; 3 % off the
      native executable), native frame times unchanged; the ceiling of the whole idea is
      about 9 KB. Not worth carrying through Zed's monthly rebases; offering the Drawable
      change upstream would give the native 3 % without the fork carrying it. What is
      left of the main module beyond GPUI and text is the components the shell draws.
    - The WebGL2 module's slow start (2026-12-04; fork patch R67): of a 4.8 s start on
      "Fast 4G" with a 4x slower CPU, 1.6 s was the browser compiling and linking GPUI's
      ten programs one after another (naga's translation was 0.2 s, and wgpu's GLSL
      passthrough skips the bindings WebGL2 needs, so translating at build time could not
      replace it). The page now compiles the exact programs in parallel on a throwaway
      context while the module downloads, so wgpu's links hit Chrome's program cache:
      4.82 to 3.83 s interactive, the repeat visit unchanged (0.9 s), the WebGPU module
      unchanged. `cargo xtask web` copies the prewarm and the programs from gpui_wgpu.
    - The native live tick (2026-12-04; fork patches R68 and R69): the example's sidebar
      and top bar kept as views sized by their content, and numbers on Windows composed
      from glyphs shaped once: CPU a tick 8.62 to 6.17 ms with forty accounts moving, 4.85
      to 3.82 ms with four. The 2 ms budget is still missed: what remains (a changed row's
      unchanged cells drawn again, the page laid out again for the tiles' numbers, the
      table, the rest of the shell) needs a large fork patch each and would reach about
      3 ms together (HANDOFF). Stopped there.
- **M24 1.0 as a library.**
  - Stage 0, a dependency other repositories can rely on (2026-12-04; the stability plan,
    https://claude.ai/artifact/VFvgbPfPpDRYJnVSwfaEvR, holds the reasoning and the facts). Eight
    steps: (1) the docs' stale facts and CI guards; (2) Zed's `[patch.crates-io]` entries in our
    graph mirrored (khronos-egl, async-process, windows-capture) with a `patch-check`;
    (3) a versioning policy, CHANGELOG, `cargo xtask release` and the first tag;
    (4) an app outside the workspace built in CI as README says, GPUI re-exported from the
    facade if the owner agrees, a starter template; (5) lockfile guidance, `lock-check`, exact
    pins where a tool must match, a weekly latest-dependencies build, cargo-deny if agreed;
    (6) a patch-to-commit map for the fork, the monthly rebase, weekly fork tests in CI, a
    reachability check of every pinned revision, patches to offer Zed; (7) the web pipeline in
    the `rustryx` CLI for apps in other repositories; (8) the stages below.
    - Step 1 done (2026-12-04): `cargo xtask check-pins` fails when Cargo.toml, Cargo.lock,
      README's snippet and UPSTREAM's table name different fork revisions, when the lock
      takes a fork crate from a local path, or when a `gpui-local` block is in Cargo.toml;
      `bump-gpui` now rewrites UPSTREAM's row too (it matched only lines with the fork's URL
      and `rev = "`, so the row had stayed at `669f60b`, R56); CI checks the lockfile is
      current (`cargo metadata --locked`, exit 101 on a stale lock) before anything builds,
      and runs `check-pins`; MAINTENANCE.md has the patch range, the range-diff review, the
      tag pushed before the force-push, and the full gate.
    - Step 2 done (2026-12-04): Zed's patches of khronos-egl (a panic on a failed EGL call
      that reports success, in wgpu's GL backend on Linux), async-process (smol and zbus in
      GPUI's Linux platform) and windows-capture (zed-scap's, optional) are repeated in
      Cargo.toml and README's snippet. windows-capture shows the drift a library's lock
      cannot stop: our lock had resolved crates.io's 1.5.0, newer than Zed's patched 1.4.3,
      so Cargo left the patch unused until `cargo update -p windows-capture@1.5.0`.
      `cargo xtask patch-check` compares our block with the fork's at the pinned revision
      and README's with ours, and fails on a missing, differing, stale or unused patch; CI
      runs it on Linux.
    - Step 3 (2026-12-04): the owner chose 0.MINOR.PATCH until 1.0 and v0.1.0 now.
      CHANGELOG.md (Keep a Changelog; each release says what it is built on), `cargo xtask
      release X.Y.Z` (refuses a dirty tree, an existing tag, a HEAD without a green CI run,
      disagreeing pins; sets the version, moves the Unreleased notes, points README at the
      tag, commits and tags), `check-pins` failing on a README tag other than the workspace's
      version, the policy in MAINTENANCE.md and README. The owner's other answers: GPUI
      re-exported from the facade (step 4), cargo-deny installed (step 5), weekly scheduled
      jobs (steps 5 and 6). v0.1.0 is tagged and pushed (5e0a484). Its first CI run failed on
      macOS in rich text's export timing test (2x + 5 ms on a shared runner), which now
      takes eight alternating rounds under 4x + 25 ms (54dd39d).
    - Step 4 (2026-12-04): GPUI re-exported (`rustryx::gpui`, `rustryx::gpui_platform`; the
      facade sets what each platform needs and forwards `webgl`, now a default,
      `browser-text`, `gtk-pickers` and `runtime-shaders`); README's snippet names rustryx
      and the patches only, and `check-pins` lets README name no fork revision;
      `examples/consumer` uses only the facade; `rustryx new <dir> [--path]` writes a starter
      app from README's snippet, our toolchain, our lock (embedded, so the CLI needs no
      checkout), a window with a headless test and `--snap`, and a CI workflow for three
      platforms and wasm32; `cargo xtask outside-app` builds that app outside the repository
      on this target directory (120 s cold, 16 s warm here; natively with its test and a
      picture on Linux CI, for wasm32 in the web job) and reports its lock against ours: 0
      packages at a version or source ours lacks. The gallery and lam-asm still name GPUI
      themselves, which works (the same crate). v0.1.0 predates the re-export; v0.2.0
      (e4ba6d2, the owner's yes) carries it.
    - Step 5 (2026-12-04): `deny.toml` (cargo-deny 0.22.3, installed at the owner's word):
      vulnerabilities and yanked versions fail, unmaintained and unsound checked through the
      whole graph with six of GPUI's unmaintained crates ignored by name and reason
      (rustls-pemfile, ttf-parser, zvariant, zbus_names, zvariant_derive, chrono), duplicates
      warn (55), wildcards fail, only crates.io and the twelve named git repositories
      allowed, and a licence allow list (`xtask licenses` collects texts but rejects none).
      The yanked pin-project-lite 0.2.18 moved to 0.2.19, nothing else. `wasm-bindgen =
      "=0.2.130"`, the CLI's version. `cargo xtask lock-check` checks our lock (ten crates
      shared with GPUI at one version, ICU's too, wasm-bindgen at CI's CLI version, no stray
      path packages) and compares an app's (the outside app's: nothing ours lacks). CI's
      Linux check job runs both; a weekly workflow (Mondays) builds and tests against the
      newest crates, checks advisories and runs the fork's GPUI tests on Ubuntu and Windows.
    - Step 6, the parts that need no rebase (2026-12-05): `gpui-fork.md` maps each patch to
      its commits (74 commits on Zed `06e8349`; R2, R15, R16, R18, R25, R26, R27, R39 span
      several, five commits hold several patches, `b90f977` is a benchmark) and lists the
      twelve smallest one-commit patches as candidates for Zed; `cargo xtask fork-reach`
      checks every fork revision Rustryx has pinned is still held by a branch or tag (45 of
      45; `bump-gpui` runs it). Left for the monthly rebase around 2026-12-29: the rebase
      itself, and squashing to one commit per patch if the owner agrees.
    - Step 6's rebase (2026-12-05, overnight, without the owner): the fork moved from Zed
      `06e8349` to `c486b4e` (137 commits, 150 files in GPUI's crates); the old tip is tagged
      `astryx-2026-12-05`. 17 conflicting commits resolved patch by patch; the fixes the new
      base needed are one commit (`7efa6b7`). Upstream changes that reached the patches: window
      creation asynchronous (#66285), the `collections` crate gone from gpui (#67636), test
      windows with accessibility, ShapedGlyphs (ordered glyph buffers) and right-to-left
      DirectWrite runs (#67281), toasts on a task of their own (#67738), keyed atlas uploads
      (#67659), wgpu `40f4aac`. Fork tests: gpui 721, gpui_platform 8, gpui_windows 50 of 51
      (`test_clipboard`, the real clipboard, as before), gpui_wgpu 66; Rustryx's whole suite
      passes on it; Arabic and Hebrew typed into a field render in order. The squash per patch
      was not done (missed questions).
    - The same night, toward v0.4.0: fork patch R70 (a screen reader's press scrolls what it
      presses into view; push-check runs without its scroll workaround); `rustryx new --split`
      and `cargo xtask outside-app --web --split` in CI (lazy pages from another repository);
      the dev proxy keeps the page's `Host` (LAM ASM's Worker refused sign-ins through it); the
      example reads LAM ASM's real `/api/data` and its tape is that Worker's answer; the
      browser build's first download 1281 to 1265 KB (jiff and `url` out of GPUI's browser
      build, normalization from the page). The native tick is unchanged at 6.0 ms; R71 is
      designed (HANDOFF, "Performance").
    - Step 7 (2026-12-05): the web pipeline for an app in any repository, in a new crate
      `crates/rustryx-web` that xtask and the CLI share: `rustryx web build|serve|deploy`
      reads the app's `web/app.json` and its own `cargo metadata` (package, binary, target
      directory, the fork's WebGL prewarm files), checks the installed wasm-bindgen against
      the app's lock, gives an app without a `wasm-release` profile Rustryx's, runs on the
      app's toolchain, and embeds the template, so the CLI needs no checkout. xtask's builds
      go through it (the LAM ASM example's main modules and scripts byte-identical; the lazy
      parts differ in order only, from run to run: the splitter, KNOWN_ISSUES). The starter
      gains `web/app.json` and announces its first frame; `cargo xtask outside-app --web`
      builds it through the CLI's code and checks it in headless Chrome (first frame 0.9 s,
      no console errors); CI's web job runs it. The Node tools work from an app's directory
      (`push-check` takes `--path`).
    - v0.4.1 and toward v0.5.0 (2026-12-08; the owner's answers to the overnight questions):
      v0.4.1 released (serde_json's RUSTSEC-2026-0649, caught by the weekly advisories job, and
      the reproducible split build). The fork's browser crates pass clippy for wasm (`5089d2c`:
      three redundant clones in R8 and R16 removed, Zed's two allowed), and the weekly workflow
      lints them on the fork's stable toolchain. Fork patch R72 (`a7d9e20`): a WebGPU device
      lost after start tells the page (`gpui:graphics-lost`), which reloads onto WebGL2, a
      single-module app through `window.gpuiBackend`; CI's web check runs WebGPU again.
      The four planned download cuts, each measured (HANDOFF, "The browser build"): 1267 to
      1198 KB, not the 1 MB the owner aimed at. Kept: Inter as one variable file (R73, −58
      KB), Unicode properties from the page's `RegExp` (R74, −10 KB), `Tokens::set` as a
      table (−1.3 KB); not kept: the account menu and mobile sheet as a lazy part (5.4 KB at
      most: selectable text's context menu reaches the menu list and the sheet anyway).
      The example reads LAM ASM's live frames (`/ws/view/<account>`, one socket an account,
      the owner's choice; `/ws/browser` carries no account data): `net::listen_with` for
      native handshake headers, a tape of the local Worker and its replay test. v0.5.0
      released (`e0aa3a9`, 2026-12-09) after the weekly run caught serde 1.0.229's yank;
      checked as an app takes it (built from the tag, its test, `--snap`, 0 packages at a
      version ours lacks), and the gallery deployed to https://rustryx-gallery.vercel.app.
  - Stage 1, API review across every crate: consistent names and builders, `#[must_use]`
    where it helps, no `todo!`, `unimplemented!`, `dbg!`, TODO or FIXME left,
    `#![deny(missing_docs)]` everywhere, rustdoc examples that compile (`ignore` blocks
    become doctests wherever possible). State (2026-11-30): no `todo!`, `dbg!`, TODO or
    FIXME (the Markdown tests' TODOs are upstream `todoPlugin` data); every library crate
    denies missing docs. Done (2026-11-30): 981 `#[must_use]` (every component type and
    hand-written element, element-returning functions, the `self -> Self` builders
    clippy's `return_self_not_must_use` names); every doc example compiles (148 doctests,
    two `no_run` that need the platform), several corrected to the real API. Naming drift
    found, not yet changed: kept `is_`/`has_` prefixes, integer setters that reject a bare
    literal (`impl Into<usize>`), `with_*` builders, renames away from upstream's props,
    interactive parts with no `ElementId`, roots that are not `Styled`, `SVGIcon` casing.
  - Stage 2, docs: a getting-started guide (per-OS requirements with Linux's GStreamer and GTK
    packages, init, themes, components, customization, headless testing and automation),
    feature flags, the CLI docs; rustdoc published with the gallery.
  - Stage 3, examples: `examples/consumer` and realistic apps built from the page templates,
    each built in CI with a headless snapshot test; a starter template for new apps.
  - Stage 4, licensing: LICENSE and THIRD_PARTY_NOTICES.md audited (fonts under OFL, icons,
    GPUI's Apache-2.0 attributions, spellbook's MPL-2.0, GStreamer's LGPL dynamic linking).
    Found (2026-11-30, `cargo metadata`): no GPL-only crate (`self_cell` and `r-efi` offer
    Apache or MIT beside GPL/LGPL); MPL-2.0 in `spellbook`, `dwrote`, `option-ext` and
    the build tool `cbindgen`; Unicode-3.0 in ICU4X's data crates; BSD-2/3-Clause,
    Zlib, ISC, CC0 and NCSA in a few. An `xtask licenses` command writes one generated
    THIRD_PARTY_LICENSES file from each package's own license text in the registry, so the
    list follows the lockfile; GStreamer and GTK are system libraries, linked dynamically.
  - Stage 5, release: crate metadata, CHANGELOG.md, version 1.0.0, the `v1.0.0` tag and a
    GitHub release; the final deploy and clean; HANDOFF rewritten for a maintained 1.0.

## Verification
- On every milestone, on Windows:
  - `cargo fmt --check`;
  - `cargo clippy --workspace -- -D warnings`;
  - `cargo test --workspace` (gpui `test-support`);
  - `cargo xtask codegen --check`;
  - `cargo xtask parity`, which reports manifest coverage and fails on undocumented gaps.
- Web: `cargo xtask web` builds the gallery for `wasm32-unknown-unknown` and serves it. Check
  it in Chrome, screenshotting via Claude in Chrome.
- Linux: the GitHub Actions ubuntu job runs build + tests.
- macOS: the `macos-latest` job runs fmt, clippy and the tests, then captures the gallery
  and the fork's examples (`tools/ci-macos.sh`); read the `macos-screenshots` artifact
  (`gh run download <id> -n macos-screenshots`).
- Visual: gallery vs Astryx Storybook side by side per component, light and dark, two themes.
- Accessibility: Accessibility Insights for Windows / Narrator pass at the end of M3, M4, M5
  and M6.
- `examples/consumer` must build against the facade, so the public API stays ergonomic.

## Risks
- **GPUI main churn.** The rev is pinned and bumped only via `cargo xtask bump-gpui` plus a
  full test run. Consumers must match the rev.
- **The context-propagation assumption.** M0 spike (a). Fallback: explicit propagation.
- **Text engine size.** It is the largest primitive, so it gets its own milestone.
- **Fonts.** Variable fonts and woff2 in GPUI (spike e). Sarina and UnifrakturMaguntia carry
  OFL Reserved Font Names; fetch originals rather than modify them.
- **Web backend gaps.** Single window; input issues were reported in March 2026. Test the web
  build every milestone.
- **Theme override selectors with no GPUI analog.** Handled as hand-ports via the unsupported
  report.
- **Accessibility parity** is bounded by GPUI's AccessKit surface.
- **The name.** "Astryx" is Meta's name. MIT covers the code, not the name. Keep attribution;
  rename before any public publish.

## Decision log

- **Own primitives on Zed-git GPUI, not Longbridge's gpui-component (2026-11-24).**
  gpui-kit, gpui-base and gpui-component depend on crates.io `gpui-pre =0.3.14`. That is a
  different crate from the Zed-git `gpui` the user's apps use, so its types cannot mix with
  theirs, and adopting it would move every app off Zed git.
  gpui-component (Apache-2.0) stays useful as reading material for the hardest pieces: the
  text editing engine and the virtual table. Adapted code keeps attribution.
- **Our own GPUI fork for renderer-level effects (2026-11-24, replaces "no fork").**
  - Backdrop blur, element transforms, filters, masks and blend modes need new shader code
    inside GPUI.
  - They live on the `astryx` branch of github.com/lukasgeciauskas/zed, and all the user's
    apps pin that fork. See `docs/gpui-fork.md`.
  - Everything that needs no renderer change stays in this layer.
  - R1 (element transforms) landed without shader changes: elements only need
    rectangle-preserving transforms, which the window applies to primitive geometry.
- **ICU4X for everything upstream does with `Intl` (M2, 2026-11-24).** Plural rules,
  numbers, percentages, unit and list formats, dates and times in every CLDR calendar, and
  relative times come from ICU4X's compiled CLDR data, the data behind `Intl`. Its
  experimental crate (percent, units, relative time) is pinned with the stable 2.x crates
  GPUI already uses. Time zones (IANA rules, the system zone) come from jiff, with the tz
  database bundled on Windows and wasm. Translations ship as generated static tables
  (`cargo xtask codegen`), 30 locales behind the facade's default `locales` feature.
- **Agent tooling is part of the port (M1.5).**
  - `CLAUDE.md`;
  - the `rustryx` CLI (`apps/cli`), with upstream docs, the Rust API, tokens and parity;
  - `cargo xtask gpui-src`;
  - hot reload through `cargo xtask dev`.
  The goal is fast, accurate agentic iteration.

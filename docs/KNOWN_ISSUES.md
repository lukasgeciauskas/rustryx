# Known issues

## GPUI

- **A font stack with no available family panics.** GPUI's text system panics when a
  font family and every fallback are missing (for example `"SF Mono", Monaco, Consolas`
  in a browser).
  - Astryx avoids it: every theme passes through `rustryx_theme::prepare`, which keeps
    only families the text system has and appends a bundled face (Figtree or
    JetBrains Mono).
  - Code that sets `font_family` directly on GPUI elements must use a registered family.
  - On the web a panic aborts the wasm instance with the app's `RefCell` still borrowed,
    so every later event logs `RefCell already borrowed` and the page stops responding.
    Those log lines are a symptom of an earlier panic, not a separate bug; look for the
    first `panicked at` line.
  - The standard clock (`std::time::Instant::now`, `SystemTime::now`) panics in the
    browser the same way. Code that can run there reads `web_time`; the
    `web_clock` test in `rustryx-primitives` fails on any other use.

- **One animating element redraws the whole window.** `window.request_animation_frame()`
  marks the view dirty, and the next frame rebuilds every element under it (CSS animates
  one element without touching the rest).
  - A page of many live examples costs the sum of all of them on every frame. The gallery
    shows the Lab and 3D pages one section at a time for this reason (`Page::sections`).
  - A hidden element that keeps animating still costs a full redraw on every frame.
    Pause it when it is hidden; `Spinner::paused` does this for Schedule's loading
    spinner, which upstream keeps at opacity 0 between loads.
  - Work done during render runs on every frame of an animation, so it has to be
    cheap. Profiling found two examples. A 3D surface formatted thousands of numbers
    as JavaScript strings to key its grid on every frame; it now keys by the numbers.
    `js_number_to_string` settled rounding ties by writing the number out to 1100
    digits; it now uses exact integer arithmetic.

- **Touchpad gestures on Windows are not checked on hardware since frames come on demand
  (fork patch R51).** GPUI's Windows platform invalidated every window at every display
  refresh, and an idle app woke two threads at that rate. Since R51 a window draws when it
  asks, and the vsync thread sleeps otherwise (measured: HANDOFF, "Performance").
  - Direct Manipulation, which reports a precision touchpad's pan and pinch, is updated by
    hand once a frame, so R51 keeps frames coming from the contact until the gesture and its
    inertia end, as Chromium does. The dev machine has no touchpad: two-finger scrolling and
    pinching want one look on a laptop (the gallery's Motion and Tables pages) before LAM ASM
    ships. A gesture that starts and never moves the page is what a miss would look like.
  - Mouse, wheel, keyboard, timers, animations and a cloaked window are checked
    (`docs/gpui-fork.md`, R51).
  - The graphics driver's own threads still wake: 61 times a second in the example on this
    machine (NVIDIA's `nvwgf2umx.dll`, two threads, 0.025 % of a core together). No app code
    runs in them.

- **A windowed table's header scrolls away unless the app pins it.** With
  `use_table_rows_virtualization` the table scrolls inside its own viewport, and its header
  row is part of what scrolls, as upstream's is. `Table::pin_header(true)` (or
  `pin_header_on(surface)` for a table that does not sit on a card) keeps it at the top;
  it is not the default because upstream has no such thing.

- **Tapes (`net::tape`): what a replay does not check.** A request is matched by its
  method and address only: its body and headers are kept for the reader and not compared,
  so a wrong payload replays as a right one (assert on `Replay::requests` and on what the
  screen shows). What the app sends over a replayed socket is kept, not answered: the
  session plays as recorded whatever is sent. A recording buffers each body, so a
  streamed answer arrives whole; bodies that are not JSON are kept as text, which loses
  binary ones. In a browser a recording has no file (`Recording::tape` has it in memory).

- **Zoom on the web.** Ctrl with plus, minus and zero, Ctrl+wheel and a trackpad's pinch
  zoom the page as in any site (fork patch R55), unless the pointer is over something
  that zooms itself (a lightbox). On a touchscreen an app has one of two (a browser
  cannot give one canvas both): by default two fingers go to the app's own pinch
  recognizers and never zoom the page; after
  `rustryx::primitives::web_start::zoom_page_on_pinch()` (fork patch R56; the LAM ASM
  example calls it) they zoom the page and in-app pinch gestures get nothing. The canvas
  is drawn at the screen's resolution, so it is soft while zoomed in. Checked in Chrome's
  phone emulation only.
- **Safe areas: AppShell only.** Its header, phone bar and main keep clear of a phone's
  status bar, cutouts and home indicator (upstream FR3, FR4). A fullscreen Dialog's
  padding and a BottomSheet's reserve do not add the insets yet, and as upstream says,
  the content's sides and an inline side nav are not inset in landscape.

- **Text selection: what it does not do.** `SelectableText`
  (`rustryx::primitives::selection_area`, fork patch R54) selects with the mouse and
  copies with Ctrl/Cmd+C or a right click. Not there yet:
  - **Touch.** A long press does not start a selection and there are no handles; a finger
    pans. On a phone, text is copied from where the app offers a Copy action.
  - **The keyboard.** Shift+arrows does not extend a selection; Ctrl/Cmd+A and
    Ctrl/Cmd+C work.
  - **Beyond what is drawn.** A selection holds the texts that are built: in a windowed
    table, the rows in view (and those kept around them). Dragging past a scroller's
    edge does not scroll it. Copying a whole long table is an export's job.
  - **A press must begin on text.** A browser also selects from the blank space beside a
    line; here a drag from blank space is left to whatever is there (a scroller, a
    slider, a chart), since a canvas cannot tell blank space from a place something else
    wants to drag.
  - **Layers.** A popover or a dialog paints above the tree, outside the area around the
    page: its text is selectable only where its content has a `SelectableText` of its
    own. An area inside another is part of the outer one.
  - **Controls.** A control's text is left out by its role; text in an element that acts
    as one without a role needs `user_select(false)`, and upstream's forty explicit
    `userSelect: 'none'` are not ported one by one (most are on controls).
  - **The I-beam** is set by a redraw when the pointer crosses onto or off text.
  - **Find in the page** (Ctrl+F) finds nothing in a canvas: an app that needs it builds
    a search of its own data.

- **A value in a box is one line that must fit.** `rustryx::primitives::value_text` (fork
  patch R53) sizes a text by its parent, not by its string, so a changed number lays
  nothing out again. The price: it does not wrap, is not truncated with an ellipsis (what
  is longer than the box runs past it), and gives a parent that takes its width from its
  content no width. The headless element tree reports the box as the text's bounds. The
  Table's default cells are ordinary text, as upstream's truncate; a column opts in with
  its own `render_cell`.

- **Kept rows work with sorting and activation only.** `Table::keep_rows` needs every
  plugin of the table to say what its rows' drawing depends on
  (`TablePlugin::rows_revision`). `TableSortable` and `TableActivation` do; selection, row
  expansion, row status, pinned columns, the tree and the rest return nothing yet, and a
  table with one of them draws every row each time, as a table without kept rows does.
  Pinned columns need more than a number: their cells follow the sideways scroll.

- **Scrollbars overlay the content (fork patch R17).** Where the platform keeps scrollbars
  (Windows with "Always show scrollbars", for example) a browser gives a scroll container a
  gutter; here the bar always draws over the content's end edge, so a layout never
  changes when content starts to overflow. Right to left, a scroller whose element sets
  `text_direction(Rtl)` (fork patch R25) draws its vertical bar on the left, as browsers
  do; Rustryx's own scrollers set it, and the gallery sets it on its root.
- **A scroll container measures its direct children.** GPUI sizes the scrollable content
  from the children's boxes, not from their own overflow, so a child that should scroll
  sideways keeps its content width (`flex_none`, or a fixed width).

- **Right to left: what GPUI leaves to the app (M15, M16).** GPUI's styles are physical
  (left, right), so Rustryx reverses its rows itself (`flex_row_logical`); columns and
  blocks follow the inherited `text_direction` (fork patch R27): their children start on
  the right, as in a browser, and Rustryx's components set the direction on the columns
  they lay out (`with_direction`), so they mirror even where the root does not. What is
  left to the app:
  - Text has no `start` alignment: an app whose root reads right to left sets
    `.text_direction(TextDirection::Rtl)` (R25: scrollbars on the left; R27: columns and
    blocks from the right) and `.text_right()` there, as the gallery does, so text starts
    on the right as CSS's default `text-align: start` does.
  - Margins and insets stay physical, as in CSS: `ml_auto()` pushes right in either
    direction; use `LogicalStyled`'s `margin_start`, `inset_start` and the like for
    logical ones. A grid places its columns as Rustryx's Grid does (R27 leaves grids left
    to right).
  - Text fields right-align their lines right to left (TextArea and the chat composer
    included); code (CodeEditor, Code) keeps its own left-to-right direction, as upstream's
    `dir="ltr"` does. No text is reordered for bidirectional runs (see "Inline text
    flow"), so spaces typed before a line break push a right-aligned line left, where
    Chrome leaves the text flush; an IME composition's underline that crosses a soft wrap
    starts its second row at the field's left edge.
  - Truncation right to left puts a single line's ellipsis on the left and keeps a
    left-to-right run's end, as Chrome does (R27); a right-to-left run would keep its start
    in Chrome, which without bidirectional reordering GPUI cannot show. A paragraph clamped
    to several lines keeps its first lines as Chrome does, but its ellipsis ends the last
    line on the right, where Chrome puts it on the left.
  - A box that scrolls sideways lays out left to right (R27): its content starts at the
    left and scrolls towards the right, where a browser starts it at the right and scrolls
    left. Rustryx's scrolling rows order their own content logically.

- **Forced colors are Chromium's rules at paint time (fork patch R25, M15).** GPUI has no
  CSS cascade, so: a text run whose color equals the inherited one counts as inherited and
  any other run takes the inherited forced color; a `canvas` paints as part of its nearest
  styled element; an element has one border color, not one per side; focus rings take the
  `FocusVisible` role (Highlight), since GPUI has no outline; emoji keep their color glyphs.
  Gradients drop, as Chromium drops non-`url()` background images. SVG paint takes the text
  color, so the Spinner draws as a solid CanvasText ring and a completed Stepper step as a
  disc that hides its check.
- **Motion details (M15).** Spinner and a pulsing StatusDot without an icon animate in the
  scene, without redrawing the window; under Reduce Motion GPUI holds scene animations, so the
  Spinner turns (3 s a turn) by re-rendering. The StatusDot pulse eases with CSS's own
  `ease-in-out` curve (fork patch R33). Skeleton's shimmer still redraws every frame; TabList's arrows scroll their strip at once, where upstream scrolls smoothly.

- **SVG and pictures in a browser are the page's (fork patch R58).** A browser build links no
  SVG renderer or image decoder: an `<img>` decodes each SVG document once and a canvas draws
  it at each size; raster images go through `createImageBitmap`. What differs from native:
  - An icon appears a frame or so after the first frame that paints it (the decode is
    asynchronous; its view is drawn again when it settles). An app with nothing decoding
    draws nothing.
  - Edges are antialiased by the browser (Skia in Chrome), not tiny-skia: an icon's mask can
    differ by a few levels at its edges (the gallery's Icon page: under 0.4 % of its pixels,
    at most 35 of 255).
  - Text in an SVG is set in the system's fonts: an `<img>` loads no web fonts, nor GPUI's
    bundled IBM Plex Sans and Lilex. Nothing outside the document loads (`data:` URLs do).
    A root `width` or `height` in `em` or `ex` takes the browser's 16 px font, not usvg's 12.
  - An animated GIF or WebP shows its first frame. Formats are the browser's (TIFF in Safari
    only; no PNM, QOI, TGA, DDS, EXR, HDR or farbfeld), whatever `image-formats` says, and a
    partly transparent pixel can come back a unit or two off (the canvas premultiplies).
  - `Image::to_image_data`, `SvgRenderer::render_parsed` and `render_single_frame` are
    synchronous, so in a browser they answer only once the page has decoded the document
    (`SvgError::Decoding` before); `img()` awaits it. A tray icon's `from_bytes` and
    `to_png` are errors there (a browser has no tray).

## Components

- **A press on a field's label reaches the first tab stop in its control (M25 stage 3).**
  A browser's `<label for>` names one element by id; GPUI has no ids, so a Field's label (and
  its description, as upstream forwards its clicks) focuses the first tab stop painted inside
  the field's control box last frame, then clicks it as a label's simulated click does (a
  Selector or a FileInput opens, a text field only takes the focus). A custom Field wrapping
  several controls activates the first; a RichTextEditor's label focuses the editor, where a
  browser's label for a `contenteditable` does nothing. A disabled field's label presses
  nothing, also with a `disabledMessage` (upstream's `aria-disabled` input would take the
  focus).

- **A screen reader's press misses a control outside the visible part of a scrolled page (web
  and native).** GPUI answers an accessibility Click that no element handles by pressing the
  mouse at the node's centre, and does not scroll the node into view first (nor handle
  ScrollIntoView). A control below the fold, even by 2 px, gets nothing: found by
  `tools/push-check.mjs` (2026-12-04), which scrolls the page before pressing. The fix is a
  fork patch: scroll the node's scrolling ancestors to show it, then press, and answer
  ScrollIntoView the same way. The device test plan's screen-reader checks should include a
  control below the fold.

- **Credential fields, DOM hosts and Turnstile (M25 stage 3, fork patches R45 and R46).** Only
  TextInput takes `autoComplete` (as `credential` and `auto_complete`): NumberInput and
  TextArea waive it, since a browser fills only credential fields here. A read-only credential
  field takes no autofill; a disabled one is a disabled input. Turnstile's widget is rendered
  for the app's light or dark appearance, so a mode change renders a new widget and its token
  is lost (`on_token(None)`). Tab gives the host the focus, which its container hands to the
  widget's frame; keys pressed inside that cross-origin frame are the frame's own, so GPUI's
  Tab order resumes only once the focus leaves it. The browser check
  (`tools/browser-check.mjs`) sees the hosted element and the credential inputs; whether the
  widget passes depends on the network (Cloudflare's test key always passes).

- **HoldButton under forced colors (M25 stage 3).** The sweep that shows a hold's progress is a
  background, which forced colors drop as a browser does; the label ("Keep holding…") still
  says the button is held, and screen readers hear when the hold is cancelled or done.

- **A `Layout` of `LayoutHeight::Fill` in a fill-height AppShell grows with its content
  (found in M25).** AppShell's main is the page's scroller, and its children sit in a
  column of automatic height, so a nested Layout's `h_full` resolves to its content's
  height: its LayoutContent never scrolls on its own and a LayoutFooter scrolls away with
  the page instead of staying at the bottom, where upstream's `height: 100%` fills main's
  box. The LAM ASM example floats its save bar over the window instead.

- **Table: what GPUI's layout and AccessKit change.** An unknown row total (ARIA's `aria-rowcount=-1`, while more rows may load) has no
  AccessKit form, so no count is exposed then. A composed table's columns fit their
  content as a grid's `auto` tracks, which share leftover width equally rather than by
  content as HTML's automatic table layout does. A plugin transform cannot throw, so
  FR10's failure isolation has nothing to catch.

- **Table plugins: what Rust's ownership changes.** Upstream passes a row's object to
  cells and plugins, and compares rows by reference. Here a cell or plugin gets a
  `TableItem`, a handle into the table's data that a callback can keep, and a row-number
  column given `data` without a key function matches a row in that same data by position,
  else the last equal row (`PartialEq`); rows the caller copied, such as
  `use_table_sortable_state`'s sorted rows, need `data_keyed`. Activation's `data-active`
  attribute has no GPUI form (the row's `aria-current` and marker carry the state). A
  cell's text is selectable inside a `SelectableText`, and a drag that selects it is kept
  from the row (FR6's text-selection gate); a double click on an activating row opens the
  row with its first click, as in a browser.
  Upstream's development warnings print once to stderr in debug builds.

- **Tree and grouped tables take their structure in Rust's terms.** A tree's
  `childrenKey` is a function returning a row's children (`TreeStateConfig::new`).
  Grouped rows cannot put header objects into the caller's data as upstream does: the
  hook returns the visible product rows as `data` and the plugin plans the headers among
  them, so other plugins' row and cell transforms never see a header. Row-click expansion
  (tree and row expansion) leaves a press to a nested control that stops its click
  (buttons, checkboxes, links); a drag that selects a cell's text is kept from the row by
  the selection area.

- **Sticky columns and column resize in GPUI.** A pinned cell follows the table region's
  sideways scroll and paints over the cells that scroll under it, as `position: sticky`
  does; each data cell is placed in its grid explicitly for that. A resize boundary is drawn deferred, over the body rows and inside
  the scroll region; touch input stands in for a coarse pointer, which takes the boundary
  out of pointer reach but leaves its keyboard resize. An unbounded column's announced
  maximum is the window's width (upstream's window extent).

- **A Table's row focus is a focus handle.** Plugins and row hooks read the row's focus
  through `TableRowContext::focus` (`is_focus_within` for upstream's `:focus-within`,
  `is_focused` for `:focus`), so every body row tracks a handle: a row that takes no focus
  still offers a Focus action to assistive technology (as header cells do), and a press on
  it focuses the table's region, as a click on a browser's non-focusable `<tr>` leaves
  focus outside it.

- **Table virtualization in GPUI.** Windowed rows scroll in the table's own region, which
  takes its height from the table's parent (give the table a sized parent); a plugin that
  wraps the region (pagination's controls) leaves it unsized, so the rows then scroll with
  the page. Column windowing keeps a focused cell's column mounted by noting the column a
  key or a press last reached, as GPUI reports no focus moving into a cell; it forgets it
  when focus leaves the table.

- **Infinite scroll has no IntersectionObserver.** The sentinel checks, as it paints,
  whether it shows inside every clip above it, which is what the observer reports with
  its default root. `on_load_more` returns a `Task` of a `Result`, so FR4's non-Promise
  case cannot happen. The Load more button stays in view while the table scrolls sideways
  by following the region's scroll offset (upstream's sticky button).

- **A windowed list needs its scroller to hold its anchor.** `WindowedList` windows from
  the clips above it wherever it sits. To keep its first visible row (or its end, or a
  given item) in place as rows change, it must move the scroller, so it needs a
  `ScrollHandle`: its `.scroll(..)`, or the nearest `ScrollHost` a page provides. Without
  one, rows still window but the scroll position does not follow the changes, and a scroll
  mounts its new rows one frame late. Rows the List does not hold directly get no
  dividers, so a windowed List draws none.

- **Butter's status fields show no status border, as upstream's do.** Butter's
  `text-input` base rule sets `borderColor` in the theme layer, which outranks the status
  border in upstream's CSS too; only the status icon and message show the status. The port
  matches upstream.

- **Inline text flow is close to CSS, not identical.** A Text with children lays them out
  with `InlineFlow` (`text/inline.rs`):
  - Whitespace is kept as written: runs of spaces do not collapse, and a newline breaks
    the line (GPUI text behaves the same way).
  - An inline box (anything other than text, an inline Text or a Link) sits at its
    max-content size, its bottom the paragraph's descent below the baseline; CSS would
    use the box's own last baseline.
  - Bidirectional text is laid out left to right, and text in a paragraph cannot be
    selected.
  - The flow reports its text to GPUI (fork patch R41's `record_text_content`): each run of
    text between inline boxes, and each link's words from inside the link's stand-in, so
    `text_content` reads them as one paragraph's `innerText`, but with a line break around
    each inline box and link where a browser keeps them on one line (R41's own limit for
    inline-level boxes; names and announcements collapse the breaks into spaces). Text
    inside an inline box that a line clamp cuts off entirely is never painted, so it is
    absent.
- **Spell checking depends on the platform's dictionaries.** Windows and macOS use the
  system checker (`ISpellChecker`, `NSSpellChecker`, the one Safari and Chrome use on a
  Mac). Linux reads Hunspell dictionaries from `/usr/share/hunspell` and similar folders
  (packages such as `hunspell-en-us`); with none installed, nothing is marked. Browsers do
  not expose their checker, so on the web an app installs one with
  `rustryx_primitives::spell::set_spell_checker(DictionaryChecker::new(aff, dic))`.
  `spellbook`, which reads the dictionaries, is MPL-2.0.

- **Toasts need a ToastViewport in the window.** Upstream mounts a fallback viewport on
  the first toast when no LayerProvider exists; GPUI cannot add to a window's tree from
  outside it, so an app renders `ToastViewport::new()` once in its root view.
- **`aria-controls` needs a node at both ends (fork patches R15 and R31).** A trigger
  names the surface it controls by the surface's `aria_id`, as upstream names an id, and a
  GPUI element is an accessibility node only with a role and an element id. Where upstream
  names a role-less `<div>` (a Collapsible's, Banner's or drawer menu's content, a
  CodeBlock region, a ChatToolCalls group) the port gives it the `group` role. The same
  holds for `aria-labelledby`, whose targets' text names the owner (fork patch R41): List's
  and TreeList's headers, a ChatMessage's name row and DialogHeroHeader's element title are
  `group` nodes and a TreeList row's label a `label` node for it, and an app that passes
  `aria_labelled_by` (TabBar, TreeList) names an element with an id and a role.
  ComplexSelector names its dialog, not the role-less content `<div>` inside it.
  HoverCard's text trigger is a role-less span and so names nothing. A surface that is not
  drawn or is inert this frame (a closed popup, a collapsed CodeBlock, PowerSearch's sheet
  results while nothing matches) is skipped, where upstream's reference to a hidden
  element still resolves.
- **A text field's context menu takes focus from the field.** Browsers keep focus in a
  field while their native menu is open. Here the menu is an Astryx menu, so the field
  blurs as it opens (its `onBlur` runs) and focus comes back when it closes. Its strings
  ("Cut", "Add to dictionary"...) are the port's own, not upstream's, and ship in
  English: an app translates the `@astryx.textField.*` keys with its catalogs.
- **Backdrop filters (fork patches R2 and R35, M16 and M20).** `backdrop_blur`,
  `backdrop_brightness`, `backdrop_contrast` and `backdrop_saturate` filter what is drawn
  behind an element inside its rounded rectangle, in that order (the lab TabBar's
  `blur(16px) saturate(180%)`). The blur reads only inside the box, with its pixels mirrored
  beyond the edges as Chromium does; above 4 device pixels it halves its copy first, as
  Skia does; an element's own mask fades it. CSS's other backdrop functions (`grayscale`,
  `hue-rotate`, `invert`, `opacity`, `sepia`) have no counterpart, and upstream uses none
  of them. On the web, GPUI's Canvas2D fallback (no WebGPU or WebGL2) draws no backdrop
  filter. Metal's filters have run only in CI's macOS job. A pass that holds a backdrop
  filter draws its opaque rectangles in order rather than ahead of everything else, so it
  costs a little more than one without.
- **A CommandPalette source has no identity across renders.** React compares the
  `searchSource` object; a Rust value built in `render` is new every frame. A source kept
  in an `Rc` (`CommandPalette::from_rc`) or named with `source_key` re-runs the open
  palette's query when it changes (FR9); a plain `new(source)` never does.
- **Announced rendered text keeps its `aria_hidden` parts.** Upstream's
  `useAnnounceRenderedText` (TableSelectionToolbar's count, Selector's and MultiSelector's
  empty texts) reads what an element renders and leaves out its `aria-hidden` parts. Here
  `AnnounceRenderedText` reads the element's text from the frame that painted it (fork
  patch R41's `text_content`, the DOM's `innerText`), which keeps text inside
  `aria_hidden` elements as `innerText` does, so such parts are announced too.
- **A Selector trigger whose search makes it a button is always described as required
  when it is,** since its name is the bare label (upstream's name can carry the label's
  marker).
- **A ComplexSelector's trigger has no separate value.** `trigger_label` and
  `placeholder` are elements, as upstream's nodes are, so the combobox carries the shown
  value as the text inside it rather than as an accessible value.
- **A Selector's (or MultiSelector's) `on_focus` misses focus coming back from its clear button.** GPUI's
  focus-in listener does not fire when focus moves between an element and its
  descendants, and the clear button sits inside the trigger's box. A press on the clear
  button also focuses the trigger first, where upstream leaves focus as it was.
- **A TreeList row takes no container props.** Upstream spreads any props on a row (the
  Canvas Editor template makes each row a reveal container that way); here a row's
  content goes through `label_content`, `start_content` and `end_content`, so that template
  puts the lock button inside `label_content`, and the row, named by its label's text
  (fork patches R31 and R41), reads "Photo Unlock Photo" where upstream's reads "Photo".
- **A bleeding List's corners follow its host's direct child.** Hosts tell each direct
  child whether it is first or last; a List nested deeper (in a Stack inside a Card)
  reads its ancestor's place, where CSS's `:first-child` reads the List's own.
- **A delegate row cannot mark its control current.** Upstream writes `aria-current`
  on a selected row's `interactiveRef` control; GPUI cannot set another element's
  accessibility state, so the control reports it itself if it should.
- **The touch hit band knows only its List.** Between rows it reaches half the list's
  gap, and past the first and last rows as far as it needs; upstream also measures
  other neighbouring controls.
- **OverflowList cannot see a flex-row parent.** Upstream gives a single row its unfolded
  width in a flex row and lets it shrink first; GPUI cannot read the parent's display,
  so in a flex row give the list `flex_1()` or a width.
- **A Typeahead's source needs a name to count as replaced.** As with CommandPalette,
  a source built in `render` is new every frame; `from_rc` or `source_key` gives it the
  identity FR3's replaced-source rule needs.
- **The Menu key's name depends on the platform.** ContextMenu opens on Shift+F10 and on
  a key GPUI names `menu`, `contextmenu` or `apps`; a platform that names the Menu key
  otherwise opens it only with Shift+F10.
- **Dates: ICU4X stands in for `Intl` and `Temporal` (M8).** Every calendar always works
  (ICU4X compiles its data in), so upstream's Gregorian fallback for a runtime without
  `Temporal` (AST-111 FR5) and the lunisolar server/browser caveat (FR19) never apply.
  ICU4X's CLDR data differs from V8's in places, and the date code follows ICU4X's own
  output so a field always reads back what it writes (FR13):
  - Amharic writes Ethiopic dates month first (`2/23/2019 AM`), where V8 writes them day
    first; typed Amharic Ethiopic dates read month first.
  - ICU4X writes some locales' lunisolar days in Han numerals and Hebrew dates in Hebrew
    letters; the shared formatter writes them in the locale's digits, as `Intl` does.
    Numeric Hebrew months are their position in the year (FR9), not ICU4X's `06a`/`06b`.
  - Some locales' numeric formats order fields differently from format to format
    (Finnish Chinese dates are `1905 5 17` and `17.5.1905`; Arabic Coptic's weekday format
    is month first); the parser learns each numeric format's separators and order.
  - Calendar display names and the week-of-year field name come from Node's `Intl` at
    export time (`spec/cldr.json`); a locale outside its list uses English.
  - A browser build (M23 stage 5) asks the page's `Intl` instead (rustryx-intl): dates in
    every calendar, ranges (`formatRange` in every calendar, as upstream; natively only
    Gregorian dates have range forms), times, instants, zone names, relative times and
    display names, with upstream's option bags; the calendar arithmetic stays ICU4X's, and
    upstream's `withTemporalDay` mends a label whose month or day disagrees with it. So
    the two builds differ where ICU4X's field sets differ from those bags (natively a
    German medium instant is `21.03.2025`, in a browser `21. März 2025`; natively a
    Hebrew-calendar instant in Hebrew is written in Hebrew letters), where the CLDR
    versions differ, and in the space before a day period: V8's `format` and
    `formatToParts` write U+0020 where CLDR and the native build write U+202F
    (`formatRange` keeps U+202F).
- **The Gregorian fallback parser approximates `new Date(text)` (M8).** `parse_date_input`'s
  last step reads the date forms V8's lenient parser accepts (English month and weekday
  names anywhere, M/D/Y and Y/M/D numbers, a time of day); stranger text V8 reads is not
  read.
- **TimeInput commits a typed prefix (M8).** As upstream (its FR3 implementation gap),
  typing "2.30pm" in English commits 02:00 as soon as "2" parses, and keeps it at blur.
- **No server render, so today is always known (M8).** Calendar FR12's hydration rules
  (an empty month until today is known) and DateRangeInput's year-while-today-is-unknown
  trigger text have nothing to apply to.
- **Haptics play where the platform has them (M8, M11).** Upstream vibrates only through
  `navigator.vibrate` (Android browsers), as the web build does. A native macOS build
  also plays them on a Force Touch trackpad (`NSHapticFeedbackManager`): the wheels'
  selection ticks as level changes and a sheet settling onto a detent as an alignment,
  felt while a finger is on the trackpad. Windows and Linux have no system haptics; an app
  installs a player there with `set_haptic_player`.
- **A trackpad without lift phases lifts on a pause (M8).** Under a finger the touch wheel
  follows a trackpad's two-finger scroll (DateInput FR15). Where the platform reports the
  lift (macOS), the wheel coasts from it; elsewhere a 50 ms pause counts as the lift, so
  momentum the platform keeps sending before that pause moves the wheel too.
- **The scrolling column's tip is projected flat (M8).** Upstream tips each row with
  `rotateX` under a perspective; here a row scales by the same angle's cosine vertically and
  by 0.86 at the edges, without the perspective's trapezoid.
- **The touch calendar's pager settles after its momentum (M8).** Upstream's month pager is
  a native scroll-snapping scroller, whose momentum picks a month as the finger lifts. Here a
  swipe coasts on GPUI's touch momentum (or the platform's, on a trackpad) and then glides
  onto the nearest month.
- **Only the shown month's day is a tab stop (M8).** Upstream's pager keeps one tab stop in
  every mounted month pane, so Tab can reach months scrolled out of view. Here only the shown
  pane has one; the arrow keys still cross months.
- **TimeInput's sheet opens from the keyboard (M8).** Upstream's FR7 notes an
  implementation gap: Enter, Space and ArrowDown do not open its sheet. Here they do, as
  DateInput's sheet field does, so the wheels are reachable by keyboard as FR7 requires.
- **DateRangeInput's applied preset in dark mode is 3.88:1 (M8).** As upstream (its spec's
  implementation gap): the label in `text-accent` on the `accent-muted` fill, on the
  popover surface, is under 4.5:1. The tokens are upstream's.
- **Native pickers are each platform's own (M8, M19).** Fork patch R16 opens the Common
  Controls month calendar or date-time picker on Windows, an `NSDatePicker` in a popover
  on macOS (the graphical calendar for a date, the text field with a stepper for a time or
  a date and time), GTK 4's calendar and spin buttons on Linux (`gpui_platform`'s
  `gtk-pickers` feature), and the browser's `<input type=date|time|datetime-local>`
  picker on the web. On X11 the GTK picker is an undecorated window below the field; on
  Wayland, where a client cannot place its own windows (xdg-shell gives a toplevel no
  position), it is a dialog the compositor places, the field's window's child through
  xdg-foreign where the compositor has it. GTK's calendar cannot grey out days outside
  `min` and `max`: a press on one is ignored and its month arrows stop at the bounds.
  Without `gtk-pickers`, Linux reports `native_picker_supported` false and `Native` (or
  `AdaptiveNative` under a finger) resolves to the pointer's Astryx surface: the sheet
  under a finger, otherwise the popover (DateInput, DateTimeInput) or the typed field
  (TimeInput). The macOS and Linux pickers have no clear, as the Windows one has none.
  The GTK picker's tests ran without a display (WSL 1 opens no windows); no desktop
  session has shown it yet.
- **The native field paints its own text (M8).** Upstream lays its text over the browser's
  control and lets a press reach it. Here the value is Astryx text in the field's box, and
  a press, Space, ArrowDown or F4 opens the platform's picker below the box (Enter
  commits, as in upstream's control). The Windows popup and the macOS popover are drawn
  by the system, in the system's style rather than the theme's.
- **The browser's picker popup is not in captures (M8).** It is drawn outside the page,
  so a headless capture shows the native field but not the popup. The Windows popups
  were captured from the gallery and the fork's `astryx_native_picker` example, the
  macOS popovers from that example in the macOS CI job.

- **A named scroll viewport keeps its own tab stop (M9).** Upstream's
  `contentOrViewport` hands forward Tab entry to a lone leading native button or link
  inside; GPUI's focus handles carry no element kind, so the viewport stays a stop.
- **No safe-area insets or main-region id in AppShell (M9).** GPUI reports no display
  cutouts, so AppShell's `env(safe-area-inset-*)` padding is zero; and the skip link
  moves focus to the main region directly rather than through its id. (The drawer's
  `mobileNavId` is its `aria_id`, which the toggle's `aria-controls` names.)
- **A right-to-left CodeBlock line keeps its runs left to right (M10).** Copying reports
  a refused write (fork patch R40): CodeBlock's cross and `on_copy_error` (FR2) and
  Timestamp's failure, as upstream's `useClipboardCopy` shows them. Each line takes its direction
  from its first strong character (FR16's `dir="auto"`): a right-to-left line aligns right
  and every other line left, whatever the page's direction, but GPUI has no paragraph base
  direction, so the runs of a right-to-left line still sit left to right. The highlight
  modes look alike: GPUI paints every token as a span of styled text.
- **Markdown's inline code and images are atomic boxes (M10).** A paragraph lays text out
  around them, but a code span never breaks across lines (upstream breaks a long one
  outside table cells), and an image keeps its intrinsic size up to the column's width.
  Remote images need the app's HTTP client, as any GPUI image does.
- **Markdown's `content_width` takes a `Length` (M10).** Upstream accepts any CSS width
  (`60ch`, `min(...)`); here pixels, rems or a fraction, and `Length::Auto` or zero drops the
  cap as upstream's `0` does.
- **Markdown plugin renderers' error boundary (M10, M22).** A render closure that returns
  `Err` or panics shows the node's readable text and reports `render-failed`, as
  upstream's boundary does; a browser build aborts on a panic instead, since
  `wasm32-unknown-unknown` has no unwinding to catch. There is no Suspense fallback (GPUI
  renders synchronously). Source lines reach supplied renderers only: GPUI elements have no
  `data-source-line` attributes.
- **Markdown's plugin protocol where upstream's code and spec part (M10).** FR17's content
  categories are not in upstream's code (extension nodes have no children), so not here
  either; a transform may not remove another plugin's nodes, as upstream's code and tests
  require though FR18 allows it. The diagnostic codes and `depends_on` exist only in the
  spec, so their names are the port's; diagnostics are deduplicated per parse rather than
  per process. The Remark adapter runs a Rust function over the mdast subset as
  `serde_json` values. Offsets, spans and decoration ranges are UTF-8 bytes.
- **Chat's name row (M10).** A bubble's name row lowers the avatar a frame after it first
  renders. A named ChatMessage is read by its name row's text (`aria-labelledby`, fork
  patches R31 and R41) and its text is text nodes the live log delivers; the sender
  fallback (`aria-label`) names it only when the name row painted no text in the last
  frame, since an explicit label here would win over the relation where accname reads the
  relation first.
- **The composer's edges (M10).** Lines holding tokens wrap with the port's own greedy
  wrapper, which assumes left-to-right glyph order, so right-to-left text beside a token may
  wrap wrongly. A caller cancels a built-in key with `window.prevent_default()` and must
  also `cx.stop_propagation()` to keep the key from the field. Only clipboard file paths
  reach `on_files` (a pasted bitmap has no file). The trigger menu is placed where the
  trigger was a frame earlier. ChatTokenizedText inside a Text paragraph is one inline box.
  The drawer's custom summary still takes clicks, its focus ring draws inside the toggle
  row, and hover colors apply on every pointer. The `chat-composer` theme target sits on the
  painted body (the spec's FR7 fix; upstream as shipped puts it on the frame, OQ1).
- **Dictation needs a recognizer on native platforms (M10).** The web build uses the
  browser's speech recognition and Web Audio, as upstream does; GPUI offers neither
  natively, so a native app installs a `SpeechRecognitionProvider` (and plays the
  start and stop sounds through its `play_samples`). Without one, the dictation button
  hides.
- **Carousel snapping settles after the gesture (M9).** GPUI has no CSS scroll snap or
  platform momentum to rest on a stop, so the row scrolls freely and glides onto the
  nearest stop when a gesture ends (a trackpad's release, or 150 ms after the last wheel
  event); a release projects its velocity a quarter second ahead to pick the stop or the
  page. Upstream's evidence gap applies too: the one-page-per-flick feel is not measured
  against UIKit.
- **Outline navigation has no history or focus move (M9).** A native window has no URL,
  so choosing a link pushes no `#id`; GPUI has no sequential focus starting point, so the
  next Tab does not continue from the heading (WCAG 2.4.3 in the browser); and the
  heading scrolls within its scroll root only, where upstream's `offset: 0` path also
  scrolls every scrolling ancestor.
- **Kept layers draw text without subpixel antialiasing.** A snapshot (fork patch R3) keeps
  an element's look as a texture, so its text is grayscale-antialiased. A List given an
  animated layout keeps each keyed row's last look for its exit copy, so its rows draw
  that way. Outside AppShell, or in an `auto`-height AppShell, the SideNav rail's own
  width follows its edge and its neighbours reflow.
- **App-owned docked bars don't ride the on-screen keyboard (AST-099 FR9).** GPUI has no
  `position: fixed`, so an app's own bottom bar cannot be told apart from other layout;
  Astryx's own docks (ChatLayout, BottomSheet) ride it.
- **Animated layout keys elements without ids by where they were built (fork patch R19).**
  Upstream's glide follows DOM nodes. GPUI elements do not outlive a frame, so a `div`
  without an id is known from frame to frame by the source place that built it and how
  many siblings that place built before it. Content inserted among siblings built by the
  same place (rows from one loop) therefore jumps unless the rows have element ids, as
  Astryx's own List and TreeList rows do. Elements inside a cached view are not followed.
- **The edge reveal measures the content it reveals.** Upstream's block-end reveal slides
  the content under a clip with transforms alone; here the clip's height follows the
  shared motion (the content keeps its own height and slides under it), so the content
  after it follows by layout, frame by frame, rather than by a transform.
- **Gestures: what GPUI's input reports.** GPUI has no pen pointer type, so a pen
  drives gestures as a mouse does (the recognizers' pen rules are tested but never
  reached). GPUI delivers input in order, so upstream's windows for late presses are not
  needed and not ported. It has no `scrollend`, so a finger's scroll counts as ended after 150 ms
  without movement. A finger that no gesture takes scrolls the window on UIKit's
  deceleration, since GPUI's own scroll physics is private. Scrollers inside a cached
  view are not followed.
- **Remembered sizes live in a file natively (M9).** `autoSaveId` writes to
  `localStorage` in a browser, as upstream does; a native app keeps the entries in
  `<data dir>/rustryx/<executable>.json` (`rustryx_primitives::storage`, which an app can
  replace with `set_storage`).

- **A one-panel Layout with a content width keeps its whole middle to that width (M9).**
  Upstream keeps the panel aligned to the content width while LayoutContent extends
  through the open side, so its scrollbar sits at the window's edge; here the middle row
  (panel and content) is centered at the content width. Without panels the content keeps
  its own box and aligns its children through its padding, as upstream does.

- **Theme authoring makes typed themes, not CSS (M12).** `define_theme` and `to_theme`
  give the same tokens, rules, surfaces and adaptations upstream's runtime resolves
  (checked against all seven shipped themes), but upstream's stylesheet compiler
  (`generateThemeRules`, `generateThemeCSS`) has no counterpart: GPUI reads typed values.
  `define_theme` registers nothing without an `App`; `define_theme_in` defines and
  registers, as upstream's `defineTheme` does.
- **MediaTheme's `auto` reads the surface it is given (M12).** Upstream measures the
  painted surface; GPUI cannot read a parent's paint, so `MediaTheme::surface(color)`
  names it (usually the token the parent paints), and without one `auto` takes its
  fallback.
- **Component icons are the app's (M12).** Upstream scopes a theme's `componentIcons` to
  its `Theme`; here the slots are an app-wide table (`set_component_icon`), and
  `theming::apply_component_icons` copies a defined theme's into it.
- **Dynamic Type follows the system on Windows and Linux, not macOS (M12, M22).** The
  reader's text size category is the app's to set (`set_text_size_category`); Windows
  also follows the system's text size (`UISettings::TextScaleFactor`), and Linux GNOME's
  `text-scaling-factor` (`rustryx_primitives::system::text_scale_factor`, read off the
  main thread from the desktop portal, else `gsettings`; the theme redraws when it
  changes; not yet seen on a real Linux desktop, as WSL 1 has none). macOS has
  no text size setting apps can read: Apple's Human Interface Guidelines say "macOS
  doesn't support Dynamic Type", and its Accessibility > Display > Text size (macOS 14)
  sizes Apple's own apps with no public API. Upstream reads it only in iOS Safari and
  through `env(preferred-text-scale)`, which GPUI's platforms do not expose.

- **Charts draw through GPUI, not SVG or WebGL (M13).** Marks paint paths and quads in
  the plot; the WebGL marks (`dot_gl`, `heatmap_gl`, `stream_gl`, `dot_gl_interactive`)
  draw through GPUI's GPU renderer the same way, above the chart as upstream's canvas
  sits, and `dot_gl_interactive` finds the hovered point on the CPU with the result
  upstream's GPU pick buffer gives.
- **A start or end legend gives the plot the room beside it (M13).** Upstream sizes the
  plot from the whole chart's width, so a legend beside the plot clips its far side;
  here the plot fits next to the legend.
- **The chart's first frame is drawn (M13).** Upstream draws an empty box until a
  ResizeObserver reports the width; GPUI knows the width at layout, so the plot draws
  at once.
- **Chart number text follows ICU4X's newer CLDR (M13).** Compact, percent, currency
  and list text match the browser's `Intl` in the main locales; ICU4X 2.4's CLDR 49
  writes some differently from Node 24's CLDR 48 (`1.2k` in en-GB, Indian digit grouping
  for percents in bn, ml, mr, or, te), as a browser on a newer ICU will. Dates (M21) take
  `Intl`'s own forms, exported from Node into `spec/cldr.json` for 108 locales, with
  CLDR 49's names where they changed (Azerbaijani's era and capitalized weekdays,
  Bengali's and Burmese's era, Pashto's and Urdu's narrow names).
- **`dot_gl_interactive` hovers (M13).** Upstream's chart lays its transparent pointer
  rectangle over the mark's canvas, so in a browser the mark's hover never fires; here
  GPUI's hitboxes let both hear the pointer, so the hover and its card work as the mark
  intends.

- **Lab components, where GPUI differs (M13).**
  - LineClamp's tooltip is the root's text content as the last frame painted it (fork
    patch R41), any element child's included; text inside an element child that the clamp
    cuts off entirely is never painted, so it is missing from the tooltip, where upstream's
    `textContent` has it.
  - LogStream's scrollbar is GPUI's (its level labels take upstream's 0.08em letter
    spacing, fork patch R38; Sankey's labels and grid take theirs too).
  - A tooltip's surface stays in the accessibility tree when its text repeats its
    trigger's name: upstream hides it then (`aria-hidden` unless it describes the trigger
    or is pinned), but here the trigger decides whether it is described after the surface
    is built.
  - Tour: Tab from a callout wraps to the page's first tab stop (the callout is drawn
    above the page, so its stops come last); it still leaves the callout.
  - TabBar sits at the bottom of its nearest
    positioned ancestor (upstream `position: fixed`).
  - NavigationStack's back swipe starts anywhere on the screen (no separate edge
    recognizer), and its scroll-edge veil is a band and one gradient.
  - An interrupted PageControl window slide restarts from where it is drawn without its
    velocity; CircleCheckIndicator fades its colors only when given an `id`.

- **Tour, where GPUI differs (M18).** Layers stack by depth, not by the order they open:
  with a step's anchor inside a modal dialog, another dialog opened later from the page
  draws below the step (one opened from inside that dialog draws above it). The empty tab
  stop that hands focus to the callout sits before the member a step points at, not before
  a toolbar's or tab list's single tab stop; focus follows a show action into a layer it
  opened when the anchor appeared during the action; scrolling an anchor into view covers
  its nearest scroll region only; titles are text.
- **Table Infinity (M18).** The Rust Table counts the header in `aria-rowcount`, so the
  hook passes the row count where upstream passes the count plus one (both expose
  1,000,000,001); the hook keeps its own cells on one line with an ellipsis, since the
  Table's truncate mode cuts only its default text cells; a touch pan does not scroll the
  cells, as upstream listens to the wheel only.
- **Reorder handles (M18).** A mouse drop the app does not apply glides back where
  upstream puts the rows back at once; under Reduce Motion a drop lands at once (upstream
  cross-fades it from the release).

- **Schedule right to left (M16).** The month table and the time grid scroll sideways
  left to right (R27), so they open pinned at their right edge and keep their distance
  from it as their width changes (`rtl_scroll_pin`, a copy of the TabList's); the arrow
  keys there stay physical, as in a browser, and sideways Home and End in
  `ScrollableArea` go to the physical left and right.

- **Comments and Schedule, where GPUI differs (M13).**
  - Comments: an outside press dismisses a thread on mouse-down, not pointer-up; with
    `on_dismiss` a thread draws as a layer above the page, so a scroller does not clip
    it; a selection from the host opens the thread without scrolling it into view;
    Copy link writes `#comment-{id}` (GPUI has no page URL); ChatMessageList takes no
    accessible label, so the list's "Comments: {label}" name is not set.
  - Schedule: natively, date text comes from ICU4X, which has no interval patterns (en-GB
    writes "5 – 11 August" where `Intl` writes "5–11 August") and other locale data (the
    French hour gutter reads "07" where `Intl` reads "07 h"); in a browser the labels,
    the hour gutter, the zone names and the event times are the page's `Intl`'s, and the
    ranges keep the port's collapse of two labels; jiff's bundled zone
    database differs from Node's for America/Havana after November 2026; a failed
    loader leaves the view empty where upstream throws to an error boundary.

- **The lab Chart, editors and icons, where GPUI differs (M13).**
  - Lab Chart: touch taps and pinch-zoom are not handled (mouse and wheel are), and
    `interactive` is accepted but does nothing (it only blocks touch scrolling).
  - DiffViewer: GPUI has no sticky positioning, so unwrapped code shifts inside its cell
    by one shared sideways offset (wheel and trackpad only) to keep the gutters still;
    tabs draw as two spaces; no screen-reader column headers. Right to left, the code area
    stays left to right (as upstream's `dir="ltr"` code does) while the header mirrors.
  - CodeEditor's escape hint is its accessible description, not a hidden element.
  - SVGIcon resolves upstream's `var()`/`calc()` knockout widths to the values the
    code intends (a 0.75 gap for fills, stroke width plus twice the gap for strokes),
    which a browser may not resolve in SVG attributes.

- **Media playback (M13, M19).** Windows plays through Media Foundation, macOS through
  AVFoundation, Linux through GStreamer (`playbin` with an `appsink`; the system's
  GStreamer 1.14 or later with its base, good and libav plugins, linked dynamically under
  the LGPL), and the web through the browser's media element. The macOS (AVFoundation) and
  web backends have only run in CI's build and tests, not with real media on screen. The
  pointer hides over a playing, idle player (upstream's `cursor: none`, fork patch R39);
  GPUI's cursors belong to hitboxes rather than inheriting, so the VideoPlayer's click
  surface, which covers the player, takes it too. No system media controls for
  AudioPlayer (M22). A caption track from an http(s) URL loads through the app's
  HTTP client (`App::set_http_client`); until the app installs one, GPUI's own fails every
  request, as for remote images. Container queries apply a frame after a resize.
- **ThreeD (M13).** A finger turns the camera as upstream's touch handlers do, but a
  touch the system cancels ends the drag (upstream has no `touchcancel` handler), and an
  interactive chart claims its finger from GPUI only once it moves, so a tap stays a tap;
  the GL scatter is GPUI circles over the other marks; auto-rotation steps on a 50 ms
  timer, at upstream's rate and angle. The 3D examples have their own gallery page, since debug
  builds draw their thousands of shapes slowly.

- **Rich text's engine is Lexical's logic without a DOM (M14).** `rustryx_richtext::lexical`
  matches Lexical 0.52 step by step under Node, with these differences:
  - Offsets are UTF-8 bytes (converters to UTF-16 exist). Lexical can split a surrogate pair
    (Delete beside a tab); a Rust string cannot hold half of one.
  - An update commits at the end of the outermost editor call, or once per
    `Editor::batch`, where Lexical commits on a microtask. Mutation listeners are worked out
    from the dirty sets.
  - Moving the selection by character and word follows graphemes and Unicode word bounds
    (a browser's `Selection.modify`); moves by line ask the view's layout.
  - Pasted HTML is read by a small HTML parser: `<style>` rules are not turned into inline
    styles, the select, frameset and foreign-content modes are not parsed, and only the
    common named entities are known. CSS values are normalized for the common cases.
- **Rich text's Markdown layer (M14).** It matches upstream byte for byte on the conformance
  corpus and on generated documents. A custom transformer's match offsets are UTF-8 bytes;
  a shortcut tag ending in a non-ASCII character is not supported; a character reference
  past U+10FFFF stays as written, where JavaScript throws.
  The crate links GPUI even though its `lexical` and `markdown` modules never touch it:
  they run headless, without a window, but a build without GPUI is not offered.
- **Rich text's drawing (M14).** The surface draws a document as core Markdown does, block
  for block, with these differences:
  - GPUI has no paragraph-level bidirectional reordering: a paragraph's pieces sit left to
    right in logical order, and the platform shaper reorders a right-to-left run only inside
    its own piece, so carets and hit testing inside such a run are approximate. Alignment
    and insets follow each block's direction (AST-061 FR6).
  - Deletion, emphasis and strong cannot nest for assistive technology (GPUI's synthetic
    text children are leaves); AccessKit has no role for subscript or superscript, which go
    in the description. A paragraph reports its text to GPUI (fork patch R41), hidden from
    assistive technology where the runs' stand-ins expose it, so `text_content` reads it
    and a screen reader reads it once; a code block's text, which no stand-in exposes, is
    text nodes, as core CodeBlock's is.
  - Struck text keeps the primary color (upstream's editor theme); a highlight uses the
    browser's default yellow on black and sub- and superscript the browser's default size
    and shift, since no token exists; underline and strikethrough together draw both.
  - Justified text (Lexical's `justify` alignment) is drawn start-aligned: the paragraph
    layout has no justified lines.
  - The link rules parse with the `url` crate, which applies IDNA's bidi rule as the WHATWG
    standard says: a host label of Arabic-Indic digits alone (`١٢٣.com`) is refused, where
    Node accepts it.

- **RichTextEditor in GPUI (M14).**
  - The clipboard carries plain text plus the engine's Lexical JSON and HTML as GPUI
    clipboard metadata, so copy and paste between editors keep their structure; HTML that
    another app put on the clipboard cannot be read, so a paste from a browser or a word
    processor lands as plain text.
  - The input method sees the paragraph that holds the selection, not the whole document.
  - On macOS, PageUp and PageDown scroll without moving the caret and Option+PageUp and
    Option+PageDown move it, as the platform's text views do; elsewhere they move the
    caret by a page as Chromium's editable regions do.
- **RichTextEditorToolbar in GPUI (M14).** The link field offers no URL autocomplete (a
  browser's `type=url` suggestions), the heading glyphs draw without tabular figures, and the
  numbered-list glyph's digits are text over the icon rather than part of its path.

- **Page templates in the gallery (M15).** Each template draws in a 760 px frame that
  stands in for the browser window upstream's previews run in, and its media queries read
  the frame's width; the gallery's page column is about 1016 px wide, so templates with
  rules at 1024 px show their narrow layouts there.
  - Upstream's template photos (about 120 MB of PNGs on its docs site) are not bundled:
    `TemplateImage` draws `template-assets/<name>` when an app serves it and otherwise a
    muted box naming what the photo shows.
  - GPUI has no sticky positioning, so rails upstream keeps in view (the product and
    course details' side columns, the documentation outlines, the checkout summaries)
    scroll with the page.
  - The dashboards draw recharts' charts with rustryx-charts: recharts' tick and domain
    rules are ported and checked, but horizontal bars (the funnel, a Gantt row) and the
    donut are drawn directly, and tooltip content sits in the chart's own tooltip box.

- **The system's settings (M15).** `rustryx_primitives::system` reads reduced motion,
  contrast, forced colors and reduced transparency from each platform, again whenever a
  window becomes active and on the platform's change notifications.
  - Linux reads the desktop portal's contrast through `gdbus`, gsettings, GTK's
    `settings.ini` and KDE's animation factor: it reports no forced colors, contrast is
    `more` or no preference, and changes apply when a window becomes active.
  - Forced colors map the platform's palette to CSS's system colors as Chromium does;
    `SelectedItem` and `AccentColor` take `Highlight`, and `Mark` is Chromium's fixed yellow.
  - GPUI's own reduce-motion flag follows the system, so GPUI's animated GIF and SVG
    elements hold still under Reduce Motion, where browsers keep GIFs playing.

## Tooling

- **Headless Chrome on CI's Linux runners loses GPUI's WebGPU device (2026-12-05).** There
  Chrome offers WebGPU on SwiftShader's Vulkan; the starter app draws its first frame, then
  wgpu reports "device lost: A valid external Instance reference no longer exists", GPUI logs
  that the browser's graphics context was lost, and nothing more is drawn. GPUI neither
  recreates the device nor falls back to WebGL2 when that happens after start. On Windows
  SwiftShader offers no WebGPU (the page takes WebGL2), real GPUs draw with WebGPU (`--gpu`
  runs, Safari in CI), so CI checks the WebGL2 path (`cargo xtask outside-app --webgl`). To
  find out: whether only SwiftShader loses the device, and whether GPUI should recover from a
  lost device (recreate it, or reload into the WebGL2 module as the template does when the
  WebGPU module cannot start).

- **A split web build is not byte-for-byte reproducible (2026-12-05).** Dioxus's splitter
  (wasm-split-cli 0.7.10) walks hash sets, so the lazy parts of two builds of the same source
  hold the same code in a different order. The service worker's version is a hash of the
  files, so every release build looks new to a returning visitor, even when nothing changed.
  The main modules and scripts are identical. Fixing it means patching or forking the
  splitter, or sorting its output.
- **Installing the `rustryx` CLI builds GPUI natively** (`cargo install`), which is slow
  and needs GPUI's system libraries on Linux, though `rustryx web` needs none of that. A
  small binary with only the web pipeline (`rustryx-web`) would install quickly
  (stability plan, step 7, 2026-12-05).

- **A release build can run rustc out of memory where a debug build takes seconds.** LLVM's
  inliner follows a recursion it cannot see: a function that hands itself to a helper as a
  callback (`&dyn Fn`), which calls it back. No call graph edge marks it recursive, so each
  inlining of the helper turns the callback into a direct call that is inlined again.
  - It happened in `rustryx-theme` (`authoring/merge_components.rs`, found 2026-12-01):
    at `opt-level = 3` for x86-64 a single rustc grew past 14 GB and died with `rustc-LLVM
    ERROR: out of memory`, exit 0xc0000409 on Windows. `#[inline(never)]` on
    `without_undefined` ends the chain; the crate builds in 19 s.
  - Debug builds and the browser's size build (`opt-level = "z"`) never showed it, and
    nothing else built at level 3. CI's `release` job and the gate's release build of
    `examples/lam-asm` do now.
  - If rustc dies this way again, read HANDOFF's "Lessons from the release build" for how
    to find the function. Don't raise `RUST_MIN_STACK`: it isn't the stack.

- **Mesa's software Vulkan crashes on WSL 1.** Mesa 25.2's lavapipe segfaults while
  creating a device under WSL 1 (which lacks `memfd_create` and other calls it uses), so
  headless pictures (`--snap`, `--video`) can't be drawn there; `--tree`, `--a11y` and
  `--script` start no renderer and work (`Headless::without_pictures`). CI's Linux
  runner draws headless pictures on the same Mesa build without trouble.

- **Headless runs (M17, fork patch R26) are close to a window, not identical.**
  `rustryx-gallery --snap` and `rustryx::headless` run on GPUI's test platform with the
  platform's real renderer and text system:
  - "System" mode is light: the test platform reports a light appearance (`--mode dark`
    for dark). The system's contrast, motion and forced-colors settings aren't read; the
    flags set them.
  - Everything on the executor's clock runs on the virtual clock (Rustryx's motion engine,
    its timers and GPUI's own `with_animation`), so a run's pictures repeat exactly.
  - A Linux machine with no GPU adapter can't start wgpu's renderer: the run still takes
    input and builds its tree, and `--snap` says why there is no picture.
  - Only elements with an id and a role are in `--a11y` and have an accessible name; any
    other element is found by its debug selector, its text or its id in `--tree`, or by
    point.
  - `--tree`'s rectangles are layout bounds before transforms (a scaled or rotated element
    lists the box it was laid out in), its colors are an element's own (a parent's
    `opacity` shows in `opacity`, not in `fill`), and `canvas` elements list only their
    box. Reading it draws the frame again on the same clock.
  - A text field's text is drawn by its editor element, so `--tree` lists the field's box
    but not its text; `--a11y` gives the text as the field's value (found in M25).
  - Keycaps (`--keys`) show `⌘` for GPUI's `cmd` (the Windows key off macOS); scripts'
    `"cmd": true` is `secondary` (Control off macOS) and shows `⌃`. Redrawing every frame
    while caps move roughly doubles a run's CPU per frame.

- **True hot-patching needs our patched dx.** `cargo xtask dev --hot-patch` patches
  edits into the running gallery in about 0.6 s, keeping all state. That covers the
  gallery and every workspace crate under it. Stock dx 0.7.10 fails on Windows: the
  capture fails, and once that is fixed the gallery overflows its stack right after
  the first patch.
  - `cargo xtask install-dx` builds dx 0.7.10 with five fixes, listed in
    `xtask/src/install_dx.rs`. The stack overflow was dx's Windows x64 jump stub
    (`movabs rax, addr; jmp rax`): it clobbered RAX, which `__chkstk` takes as the frame
    size to probe. The first patched function with a large stack frame then probed an
    address-sized frame.
  - Diagnosis tool: hot-reload builds of the gallery on Windows install
    `apps/gallery/src/overflow_probe.rs`, which writes the symbolized frames of a stack
    overflow to `%TEMP%/astryx-stack-overflow.txt`.
  - Subsecond limits still apply: changing a struct's layout, adding a dependency, or
    editing `main` needs a restart, as does a change to GPUI itself. The default
    `cargo xtask dev` (hot restart, about 4 s, plus live theme reload) handles those.
  - The `rust-lld` linker setting breaks dx's link interception, so the repo keeps the
    default linker.
  - Linux: the patched dx builds and installs there (WSL's Ubuntu, 2026-11-30; the five
    fixes compile on Linux, the jump-stub one is Windows-only in effect). Running
    `cargo xtask dev --hot-patch` opens the gallery in a window, which this machine's
    WSL 1 cannot do: it has no display, and its Mesa lavapipe crashes as a device is
    created (see Mesa's entry below). A Linux desktop, or WSL 2 with WSLg, has to try
    the loop.

- **Chrome screenshots of a background tab hang.** Chrome pauses
  `requestAnimationFrame` in a tab whose window is not in the foreground. GPUI's web
  backend draws from that loop, so a DevTools screenshot (`Page.captureScreenshot`,
  used by browser automation) of such a tab waits for a frame that never comes.
  - The page itself is fine.
  - Bring the window to the foreground first. With Claude in Chrome, a `resize_window`
    call does it. Screenshots then work, and theme switching was verified this way.

## Performance budgets (LAM ASM)

What misses a budget of the LAM ASM performance program (PLAN, M23), with the reason. The
measurements are in HANDOFF's "Performance" section.

- **Native, forty rows updating every second: 6.2 ms of CPU a tick, against 2 ms** (12.7 ms
  at first; 8.6 ms before fork patches R68 and R69, 2026-12-04). Under 1 % of one core at
  one tick a second; 3.8 ms when four of forty change; the browser's tick is 1.7 % of its
  main thread against 3 %. What is left and what it would take is in HANDOFF ("The shell
  kept, numbers composed"): each remaining cut is a large fork patch, and all of them
  together would reach about 3 ms.
- **Native, one unexplained crash of the example's headless tests (2026-12-04).** In one
  `cargo test --workspace` run, just after fork patch R66 (DirectX devices made on a thread
  while the Windows platform starts), `rustryx-lam-asm-example`'s `headless` test binary
  died with an access violation; four runs of that binary alone and the next full run
  passed. Not reproduced; if it comes back, look at R66 first (the headless platform is
  meant to make no devices there).
- **Web, the first download: 1.24 MB with brotli (1268 KB): the 2.5 MB budget is met, the
  owner's direction is not** (3.96 MB at the start; since 2026-12-02 the direction is
  toward React's 291 KB, "even just 1 MB"). Measured on the LAM ASM example in a browser
  with WebGPU (`tools/wasm-size.mjs`, `tools/web-load.mjs`; the tables are in HANDOFF); a
  browser without it downloads a 1.93 MB main module. The owner's four choices are in,
  regular expressions, zones, dates and times are the browser's, it draws SVG and decodes
  images, every page but home is a lazy part, and it shapes and draws the text. What the
  main module still holds is mostly GPUI (472 KB compressed alone), the components the
  shell draws on every route (347 KB) and primitives (152 KB), plus 113 KB of fonts. PLAN (M23 stage 5, "The web's first load") has the steps.
- **Web, text drawn by the browser (fork patches R59 to R65; M23 stage 5).** The LAM ASM
  example's web build lets the page shape and draw text (`browser-text`). Checked in
  Chrome 158, Firefox 161 and Safari 27.2 (CI's macOS job, on the release build: a debug
  build never drew there, its page's process ending under naga's DEBUG logging). What
  differs from the cosmic-text build: grayscale antialiasing (Firefox's text carries 2 to
  5 % more ink than Chrome's); a wrap inside a run of code symbols or a joined Arabic word
  draws the whole run on its first line; a text-heavy page's first draw still costs a
  little more on a slow CPU (a navigation's frame 249 ms against 246). Under a browser's
  device-pixel-ratio emulation the canvas's backing store does not follow the ratio (both
  text systems; unchecked on a real high-density screen).
- **Web, lazy parts (M23 stage 5).** The example's pages but home load as wasm parts of
  their own, prefetched after the first frame. Dioxus's splitter 0.7.10 zeroes strings
  the linker merged across a part boundary (split builds link without string merging)
  and never fills its shared chunk, so parts repeat shared code (384 KB in all, none of it
  on the first load). A page opened by its address before the prefetch waits for its part
  (0.55 to 0.76 s on "Fast 4G"); one whose part cannot arrive is retried until the
  network is back. Parts' file names carry no version: a page left open across a deploy
  can fetch the newer build's part (a missing or broken one fails cleanly with a reload).
- **Web, a browser without WebGPU starts more slowly.** The WebGL2 module is interactive in
  3.83 s on "Fast 4G" with a 4x slower CPU (4.82 s before fork patch R67, which compiles
  GPUI's programs in parallel while the module downloads so wgpu's links hit the
  browser's cache), against 2.6 s for the WebGPU module; 0.9 s on a repeat visit. What is
  left: the first frame (0.55 s), the cached links (about 0.4 s: wgpu checks each program
  before linking the next) and naga's translation (about 0.2 s).
- **Web, first paint: 380 to 480 ms, against 300 ms.** The shell paints with the page; a
  cold navigation in headless Chrome takes about 350 ms to paint even an empty page
  (`web-load --floor`), so the budget can't be judged there. It needs a real device.
- **Web, a repeat visit within a second of the first load is slow** (about 0.7 s before the
  page is parsed): Chrome is caching the compiled module on the main thread. A later visit
  is interactive in 0.15 s.
- **Web, a font's first screen waits for whole weights.** The example's Inter holds Latin,
  Greek and Cyrillic in one file a weight (39 KB compressed each, three before the first
  frame). A Latin core first and the rest later would save about 50 KB there, but GPUI
  takes two files of one family, weight and style for one font and draws the wrong glyphs;
  the second part would need a family name of its own. Text in a face that arrives after
  the first frame (bold, the code font) draws in the nearest face for a moment.

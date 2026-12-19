# Headless runs: pictures, trees and scripted input with no window

A Rustryx app can run with no window at all: GPUI's headless context, the platform's own
renderer (DirectX on Windows, Metal on macOS, wgpu on Linux) drawing into an offscreen
texture, the platform's text system, and a **virtual clock** that only moves when the run
says so. Nothing appears on screen, nothing takes focus, and the same run gives the same
pixels every time. It is what [rune](https://github.com/anomalyco/rune)'s headless tooling
gives its apps, built on GPUI (`rustryx-headless`, fork patch R26).

Use it to look at a change, to check a page in every theme, mode and direction, to drive
the app with clicks and keys, and in `cargo test`.

## The gallery from the command line

The gallery takes the flags; any app can (`rustryx::headless::run`, below).

```sh
G=target/debug/rustryx-gallery.exe            # cargo build -p rustryx-gallery
$G --snap shot.png --scene Buttons            # a picture of a page (1280x860 at scale 1)
$G --snap shot.png --scene Lab/Schedule --dir rtl --mode dark --scale 2
$G --snap shot.png --scene Inputs --scroll 800 --size 1000x700
$G --snap shot.png --scene Buttons --forced-colors night-sky --contrast more --motion reduce
$G --tree tree.json --scene Buttons           # every painted element: bounds, colors, text style
$G --a11y a11y.json --scene Buttons           # the accessibility tree and debug selectors
$G --tree - --scene Buttons                   # ... to standard output
$G --list-scenes                              # every page and Page/Section
$G --help-headless                            # every flag
```

Scenes are page titles (`Buttons`, `Rich text`) or `Page/Section` (`Templates/Theme
Showcase`, `Lab/Schedule`), case-insensitive. `--theme` takes a theme's name.

### Scripts: input on the virtual clock

```json
[
  {"t": 0.10, "type": "click", "target": "Night sky"},
  {"t": 0.40, "type": "type", "text": "hello"},
  {"t": 0.60, "type": "key", "keys": "secondary-a backspace"},
  {"t": 0.80, "type": "wheel", "x": 600, "y": 400, "dy": 300},
  {"t": 1.00, "type": "drag", "target": "Volume", "dx": 80, "dur": 0.3},
  {"t": 1.20, "type": "press", "target": "Increment Quantity"},
  {"t": 1.50, "type": "mark", "name": "end"}
]
```

`press` is a screen reader's press, by accessible name: the accessibility tree's Click, not the
mouse. A control out of sight is scrolled into view first and pressed on the frame after (fork
patch R70). `reveal` is its "scroll into view" alone. `Headless::press` and `Headless::reveal`
do the same from a test.

```sh
$G --scene Buttons --script s.json --snap after.png --at mark:end
$G --scene Motion --script s.json --out frames/ --every 3      # frames/frame_0000.png, ...
$G --scene Motion --script s.json --strip strip.png --cols 6 --crop 230,150,600,120
$G --scene Motion --script s.json --video run.mp4              # needs ffmpeg on PATH
$G --scene Inputs --script s.json --video keys.mp4 --keys --pointer
$G --scene Inputs --script s.json --snap keys.png --at 2.4 --keys top-right --keys-theme dark
```

- **Targets.** A pointer event lands at `x`, `y` (logical pixels) or at the center of
  `target`: an element's **debug selector**, its **accessible name** (what a screen reader
  announces; the gallery's toolbar chips are named by their labels), else its **text** or the
  last id of its path in the element tree. `"Save@10,0"` is 10 px right of Save's center.
  The first match wins; `--a11y` and `--tree` show the names.
- **Events.** `move`, `down`, `up`, `click` (`tap`; `hold` seconds between press and
  release), `double-click` (`gap`), `right-click`, `drag` (`dx`/`dy`, or `to`/`to_x`/
  `to_y`, over `dur`), `wheel` (`dx`, `dy`; positive `dy` scrolls towards the content's end),
  `notch` (`n` notches of a mouse wheel that clicks, 1 by default, negative up: Windows'
  `WM_MOUSEWHEEL`, three lines a notch, which a scroller glides over on the virtual clock),
  `key` (`keys` in GPUI's notation, where `secondary` is Command on macOS and Control
  elsewhere, or rune's `name` with `cmd`/`ctrl`/`alt`/`shift`, where `cmd` is
  `secondary`),
  `type` (`text`), `hold` (`keys`: modifiers for the pointer events after it), `resize`
  (`w`/`h` or `dw`/`dh`) and `mark` (`name`).
- **Time.** Frames run at `--fps` (60). `--at` and `--start` take seconds or
  `mark:NAME`, `mark:NAME+0.5`, `mark:NAME-0.2`. `--frames N` or `--duration S` say how
  long `--out`/`--strip`/`--video` run; without them they run to the `end` mark, or one
  second past the last event. Each mark prints `rustryx-mark NAME T`.
- **Settling.** Opening draws until layout settles (up to three passes); `--settle` draws
  again (up to ten) before `--snap` and `--tree`.
- **Every run** prints how long it took to open and the CPU time per frame.

### A recorded backend: `--net-replay`

`--net-replay tape.json` answers the app's HTTP requests and WebSocket connections from a
tape (`rustryx::primitives::net::tape`; `rustryx docs live`, "Tapes"), so a script runs
against recorded answers with no backend. The run prints how many requests the tape
answered and fails, naming them, if the app asked for something the tape lacks. Sockets
play on the run's virtual clock.

```sh
LAM_ASM_API=https://lam.test target/debug/lam-asm-example.exe --scene stats \
  --net-replay examples/lam-asm/tests/tapes/fleet.json --script s.json --snap fleet.png
```

A tape is recorded in the real app (the example: `LAM_ASM_NET_RECORD=tape.json` in a build
with `--features net`), or written by hand. In Rust, `tape::replay(tape, cx)` in
`Headless::update` does the same and returns what was asked and missed.

A replay matches a request by its method and address, not its body. A tape with
`"match_request_bodies": true` at its top (`Replay::match_request_bodies` in Rust) also
compares bodies: an exchange that names a `request` body answers only a request that sends
that body (JSON compared as values), one that names none answers any, and a request whose
body no exchange names is a miss that says what it sent. Two requests to one address with
different payloads then take their own answers, and a lost field fails the run.

### Keycaps and press ripples: `--keys` and `--pointer`

`--keys [CORNER]` draws the script's keys over the frames, screencast style, as rune does:

- **Caps.** Typing within a second of the last key joins one cap (`type` steps, and plain
  keys such as `a` or `space`); a repeated chord counts (`↓ ×3`). A long burst shows its
  last 24 characters (`…ck brown fox jumps over`), spaces alone show as `␣`.
- **Glyphs.** Modifiers show as `⌃⌥⇧⌘`, in Apple's order (Control, Option/Alt, Shift,
  Command), with the same glyphs on every platform so a run draws the same caps
  everywhere: `⌘` is GPUI's `cmd` (platform) modifier, Command on macOS and the Windows key
  elsewhere, and `fn` comes first. Named keys show as `↩ ⎋ ⇥ ⌫ ⌦ ␣ ← → ↑ ↓ ↖ ↘ ⇞ ⇟`;
  letters and function keys as capitals (`⌃A`, `⌥F12`). A `hold` step shows the
  modifiers it holds (`⇧`).
- **Motion.** Caps spring in, stay 1.5 s after their last key and fade out; three show at
  most, and a fourth sends the oldest out early, the rest sliding into its place.
- **Corners.** `bottom-left` (the default), `bottom`, `bottom-right`, `top-left`, `top`
  or `top-right`, 24 px from the edges.
- **Style.** One fixed screencast style, independent of the app's theme, fonts and forced
  colors: rune's near-black or near-white face, hairline and shadow, 18 px semibold text in
  Figtree (the face `rustryx::init` registers; an app that doesn't register it gets
  GPUI's system UI font). `--keys-theme auto|light|dark` picks the light or dark colors;
  `auto` (the default) reads the frame where the caps go when the first of them appears in
  an empty corner: dark caps over a dark frame, light over a light one, and dark where it
  can't read the frame (no renderer, a transparent frame).

`--pointer` adds a ripple at each press (`down`, `click`, the start of a `drag`): a grey
disc with a white rim grows in, then expands and fades out, gone half a second later.

Both are drawn in the window above the app, its menus and popovers included (only a GPUI
tooltip draws over them), so they appear in `--snap`, `--out`, `--strip` and `--video`; they are inert
and have no ids, roles or debug selectors, so they never appear in `--tree` or `--a11y`, and input
passes through them to the app. Their motion runs on the virtual clock, so a run's frames
repeat exactly. While something moves they ask for frames, which a run otherwise wouldn't
draw.

### The element tree: `--tree`

`--tree` writes `{"elements": [...]}`, every element the frame painted, parents before their
children (fork patch R26 records them while asked). Each has its `index`, `parent`, `kind`
(`div` for any styled element, `text`, `img`, `svg`), `path` (the ids from the window's root,
`/`-joined; views show as `view-N`), `selector`, `role` and `label` (what it declares),
`text`, `source` (an SVG's path, an image's URI), `rect` (`[x, y, w, h]`, logical pixels,
before transforms) and `visible` (the part not clipped, `null` when none is), `opacity` (with
its ancestors') and `layerOpacity` (its own), `fill`, `gradient`, `borderColor` and
`borderWidths`, `radius`, `shadows`, `blur` and `backdropBlur`, and for text and SVGs the
`color` painted, and `textStyle` (`family`, `size`, `weight`, `lineHeight`, `italic`);
`hovered`, `pressed` and `focused` when true. Fields left at their defaults are left out.
Colors are `#rrggbbaa` as painted, forced colors applied.

```json
{"index": 141, "parent": 140, "kind": "text", "path": "…/rustryx_components::button::Button/primary",
 "text": "primary", "rect": [244, 163, 49, 20], "color": "#ffffffff",
 "textStyle": {"family": "Figtree", "size": 14, "weight": 500, "lineHeight": 20, "italic": false}}
```

### The accessibility tree: `--a11y`

`--a11y` writes `{"focus", "nodes": [...], "selectors": [...]}`: each node's `id`, `role`,
`name`, `value`, `description`, `placeholder`, `numericValue`, `bounds` (`[x, y, w, h]`,
logical pixels), `depth`, and `focused`, `disabled`, `selected`, `expanded`, `toggled` when
set, the relations `controls`, `labelledBy` and `describedBy` (node ids) and `live`
(`polite`, `assertive`) when it has them; then every debug selector with its bounds. An element is in the tree when it has an id
and a role, as for a screen reader; give your own interactive elements both.

## In Rust: `Headless`

`rustryx = { features = ["headless"] }` (native targets) gives `rustryx::headless`:

```rust
use rustryx::headless::Headless;

let mut h = Headless::new(rustryx::Assets::default());
h.update(|cx| rustryx::init(cx));
h.open(size(px(800.), px(600.)), 1.0, |_, cx| cx.new(|_| MyView::default()))?;
h.click("Save")?;                      // by accessible name or debug selector
h.keys("secondary-s");                 // GPUI keystrokes (Ctrl, or Cmd on macOS)
h.type_text("hello");
h.wheel((400.0, 300.0), 0.0, 200.0)?;  // a trackpad's pixels, at once
h.notch((400.0, 300.0), 1.0)?;         // a mouse wheel's notch: it glides
h.frame(1.0 / 60.0);                   // move the clock on a frame and draw
h.advance(0.5, 60.0);                  // half a second of frames
let tree = h.tree();                   // accessibility tree + selectors
assert!(tree.find("Saved").is_some());
let elements = h.elements();           // every painted element, as --tree
assert_eq!(elements.find("Saved").unwrap().text_style.weight, 500.0);
h.snapshot()?.save("after.png")?;      // RgbaImage, device pixels
```

- `find(name)` and `locate(target)` give an element's bounds and center (by debug
  selector, accessible name, else the element tree's text or last id); `move_to`,
  `mouse_down`/`mouse_up`, `right_click`, `double_click`, `drag`, `hold`, `resize`,
  `settle`, `redraw`, `always_show_scrollbars`, and `context()` for GPUI's
  `HeadlessAppContext` itself.
- `set_overlay(Overlay { keys: Some(Corner::BottomLeft), keys_theme: KeysTheme::Auto,
  pointer: true })` turns the keycaps and ripples on, before or after `open`;
  `keys`, `type_text`, `hold` and the presses then show, and `keycaps()` gives the
  caps showing now (`["↓ ×3"]`). The window's root view is the harness's: it lays the
  app's root view out as the window's root and draws the overlay over it.
- `can_draw()` is false where the platform's renderer doesn't start (a Linux machine
  with no GPU adapter): the app still runs, takes input and builds its tree, and
  `snapshot()` says why there is no picture. Tests check pixels only when it is true.
- An app takes the flags with `rustryx::headless::run(&Args::from_env()?, assets, &mut app)`,
  where `app` implements `HeadlessApp` (`setup`, `open`, `scenes`, `default_size`);
  `Args::is_headless()` says whether the command line asked for a headless run.
  `apps/gallery/src/headless.rs` is the example. `headless_run()` tells the app, while a
  run lasts, what it is (script steps, marks, fps, size).

## What it doesn't do (yet)

- GPUI's own `with_animation` reads the wall clock, not the virtual one; Rustryx's motion
  engine and timers run on the virtual clock.
- "System" mode is light (the test platform reports a light appearance); pass
  `--mode dark` for dark.

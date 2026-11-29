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
$G --tree tree.json --scene Buttons           # the accessibility tree and debug selectors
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
  {"t": 0.60, "type": "key", "keys": "cmd-a backspace"},
  {"t": 0.80, "type": "wheel", "x": 600, "y": 400, "dy": 300},
  {"t": 1.00, "type": "drag", "target": "Volume", "dx": 80, "dur": 0.3},
  {"t": 1.50, "type": "mark", "name": "end"}
]
```

```sh
$G --scene Buttons --script s.json --snap after.png --at mark:end
$G --scene Motion --script s.json --out frames/ --every 3      # frames/frame_0000.png, ...
$G --scene Motion --script s.json --strip strip.png --cols 6 --crop 230,150,600,120
$G --scene Motion --script s.json --video run.mp4              # needs ffmpeg on PATH
```

- **Targets.** A pointer event lands at `x`, `y` (logical pixels) or at the center of
  `target`: an element's **accessible name** (what a screen reader announces; the gallery's
  toolbar chips are named by their labels) or its **debug selector**. `"Save@10,0"` is 10 px
  right of Save's center. The first match in tree order wins; `--tree` shows the names.
- **Events.** `move`, `down`, `up`, `click` (`tap`; `hold` seconds between press and
  release), `double-click` (`gap`), `right-click`, `drag` (`dx`/`dy`, or `to`/`to_x`/
  `to_y`, over `dur`), `wheel` (`dx`, `dy`; positive `dy` scrolls towards the content's end),
  `key` (`keys` in GPUI's notation, or rune's `name` with `cmd`/`ctrl`/`alt`/`shift`),
  `type` (`text`), `hold` (`keys`: modifiers for the pointer events after it), `resize`
  (`w`/`h` or `dw`/`dh`) and `mark` (`name`).
- **Time.** Frames run at `--fps` (60). `--at` and `--start` take seconds or
  `mark:NAME`, `mark:NAME+0.5`, `mark:NAME-0.2`. `--frames N` or `--duration S` say how
  long `--out`/`--strip`/`--video` run; without them they run to the `end` mark, or one
  second past the last event. Each mark prints `rustryx-mark NAME T`.
- **Settling.** Opening draws until layout settles (up to three passes); `--settle` draws
  again (up to ten) before `--snap` and `--tree`.
- **Every run** prints how long it took to open and the CPU time per frame.

### The tree

`--tree` writes `{"focus", "nodes": [...], "selectors": [...]}`: each node's `id`, `role`,
`name`, `value`, `description`, `placeholder`, `numericValue`, `bounds` (`[x, y, w, h]`,
logical pixels), `depth`, and `focused`, `disabled`, `selected`, `expanded`, `toggled` when
set; then every debug selector with its bounds. An element is in the tree when it has an id
and a role, as for a screen reader; give your own interactive elements both.

## In Rust: `Headless`

`rustryx = { features = ["headless"] }` (native targets) gives `rustryx::headless`:

```rust
use rustryx::headless::Headless;

let mut h = Headless::new(rustryx::Assets::default());
h.update(|cx| rustryx::init(cx));
h.open(size(px(800.), px(600.)), 1.0, |_, cx| cx.new(|_| MyView::default()))?;
h.click("Save")?;                      // by accessible name or debug selector
h.keys("cmd-s");                       // GPUI keystrokes
h.type_text("hello");
h.wheel((400.0, 300.0), 0.0, 200.0)?;
h.frame(1.0 / 60.0);                   // move the clock on a frame and draw
h.advance(0.5, 60.0);                  // half a second of frames
let tree = h.tree();                   // accessibility tree + selectors
assert!(tree.find("Saved").is_some());
h.snapshot()?.save("after.png")?;      // RgbaImage, device pixels
```

- `find(name)` and `locate(target)` give an element's bounds and center; `move_to`,
  `mouse_down`/`mouse_up`, `right_click`, `double_click`, `drag`, `hold`, `resize`,
  `settle`, `redraw`, `always_show_scrollbars`, and `context()` for GPUI's
  `HeadlessAppContext` itself.
- `can_draw()` is false where the platform's renderer doesn't start (a Linux machine
  with no GPU adapter): the app still runs, takes input and builds its tree, and
  `snapshot()` says why there is no picture. Tests check pixels only when it is true.
- An app takes the flags with `rustryx::headless::run(&Args::from_env()?, assets, &mut app)`,
  where `app` implements `HeadlessApp` (`setup`, `open`, `scenes`, `default_size`);
  `Args::is_headless()` says whether the command line asked for a headless run.
  `apps/gallery/src/headless.rs` is the example. `headless_run()` tells the app, while a
  run lasts, what it is (script steps, marks, fps, size).

## What it doesn't do (yet)

- `--keys` and `--pointer` (keycaps and press ripples drawn over the frames) are M17
  stage 2.
- GPUI's own `with_animation` reads the wall clock, not the virtual one; Rustryx's motion
  engine and timers run on the virtual clock.
- "System" mode is light (the test platform reports a light appearance); pass
  `--mode dark` for dark.

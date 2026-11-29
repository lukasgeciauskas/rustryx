//! The overlay end to end: keycaps and press ripples drawn over a headless window's frames,
//! in the pictures but never in the tree, taking no input, on the virtual clock.

use gpui::{
    AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Role, StatefulInteractiveElement as _, Styled as _, Window, div, px, rgb, size,
};
use image::RgbaImage;
use rustryx_headless::{Corner, Headless, KeysTheme, Overlay};

/// A window-filling button on a plain background, counting its clicks.
struct Pad {
    clicks: usize,
    background: u32,
}

impl Render for Pad {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(rgb(self.background)).child(
            div()
                .id("pad")
                .role(Role::Button)
                .aria_label(format!("Pad {}", self.clicks))
                .size_full()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.clicks += 1;
                    cx.notify();
                })),
        )
    }
}

/// Tests that open a headless app take turns: each makes its own GPU device and text
/// system, and two made at once on parallel threads can collide in the driver.
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn turn() -> std::sync::MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

const W: f32 = 320.;
const H: f32 = 200.;

fn open(background: u32, overlay: Overlay) -> Headless {
    let mut headless = Headless::new(());
    headless.set_overlay(overlay);
    headless
        .open(size(px(W), px(H)), 1.0, move |_, cx| {
            cx.new(|_| Pad {
                clicks: 0,
                background,
            })
        })
        .unwrap();
    headless
}

/// How many pixels of \`image\` in the rectangle differ from \`background\` by more than a
/// little, and how many of those are dark.
fn marks(image: &RgbaImage, background: u32, x: (u32, u32), y: (u32, u32)) -> (usize, usize) {
    let [_, br, bg, bb] = background.to_be_bytes();
    let (mut differ, mut dark) = (0, 0);
    for py in y.0..y.1 {
        for px in x.0..x.1 {
            let [r, g, b, _] = image.get_pixel(px, py).0;
            let distance = (r as i32 - br as i32).abs()
                + (g as i32 - bg as i32).abs()
                + (b as i32 - bb as i32).abs();
            if distance > 24 {
                differ += 1;
                if (r as u32 + g as u32 + b as u32) < 150 {
                    dark += 1;
                }
            }
        }
    }
    (differ, dark)
}

const WHITE: u32 = 0xffffff;
/// Where the first cap goes in the bottom-left corner: 24 px in, 38 px tall.
const BOTTOM_LEFT: ((u32, u32), (u32, u32)) = ((24, 90), (200 - 24 - 38, 200 - 24));
/// The same at the top right.
const TOP_RIGHT: ((u32, u32), (u32, u32)) = ((320 - 90, 320 - 24), (24, 24 + 38));

#[test]
fn keys_show_in_their_corner_and_leave_the_tree_alone() {
    let _turn = turn();
    let keys = Overlay {
        keys: Some(Corner::BottomLeft),
        keys_theme: KeysTheme::Dark,
        pointer: false,
    };
    let mut h = open(WHITE, keys);
    let before = h.tree().to_json();
    h.keys("down down down");
    h.advance(0.4, 60.0);
    assert_eq!(h.keycaps(), ["↓ ×3"]);
    // The caps are in no tree: no nodes, no debug selectors.
    assert_eq!(h.tree().to_json(), before);
    if h.can_draw() {
        let frame = h.snapshot().unwrap();
        let (x, y) = BOTTOM_LEFT;
        let (differ, dark) = marks(&frame, WHITE, x, y);
        assert!(
            dark > 800,
            "a dark cap at the bottom left: {differ} marked, {dark} dark"
        );
        let (x, y) = TOP_RIGHT;
        assert_eq!(
            marks(&frame, WHITE, x, y).0,
            0,
            "and nothing at the top right"
        );
    } else {
        eprintln!("no renderer on this machine: skipping the pixels");
    }
    // 1.5 s after the last key the cap fades out, and leaves the frame as it was.
    h.advance(1.6, 60.0);
    assert!(h.keycaps().is_empty());
    if h.can_draw() {
        let (x, y) = BOTTOM_LEFT;
        assert_eq!(marks(&h.snapshot().unwrap(), WHITE, x, y).0, 0);
    }
    assert_eq!(h.tree().to_json(), before);
}

#[test]
fn auto_caps_are_light_over_a_light_frame_and_dark_over_a_dark_one() {
    let _turn = turn();
    let keys = Overlay {
        keys: Some(Corner::TopRight),
        keys_theme: KeysTheme::Auto,
        pointer: false,
    };
    let mut light = open(WHITE, keys);
    if !light.can_draw() {
        eprintln!("no renderer on this machine: skipping the pixels");
        return;
    }
    light.type_text("hi");
    light.advance(0.4, 60.0);
    assert_eq!(light.keycaps(), ["hi"]);
    let (x, y) = TOP_RIGHT;
    let frame = light.snapshot().unwrap();
    let (differ, dark) = marks(&frame, WHITE, x, y);
    // A light cap: its dark text, and a face that stays near white.
    assert!(dark > 20 && dark < 600, "{differ} marked, {dark} dark");
    drop(light);

    let black = 0x101010;
    let mut dark_frame = open(black, keys);
    dark_frame.type_text("hi");
    dark_frame.advance(0.4, 60.0);
    let frame = dark_frame.snapshot().unwrap();
    // A dark cap over a dark frame: its white text and its hairline show, and no light
    // face.
    let bright = (x.0..x.1)
        .flat_map(|px| (y.0..y.1).map(move |py| (px, py)))
        .filter(|(px, py)| frame.get_pixel(*px, *py).0[0] > 200)
        .count();
    assert!(bright > 20 && bright < 600, "{bright} bright pixels");
}

#[test]
fn ripples_show_at_presses_and_input_passes_through() {
    let _turn = turn();
    let pointer = Overlay {
        keys: Some(Corner::BottomLeft),
        keys_theme: KeysTheme::Dark,
        pointer: true,
    };
    let mut h = open(WHITE, pointer);
    h.click((160.0, 100.0)).unwrap();
    h.advance(0.1, 60.0);
    assert!(h.tree().find("Pad 1").is_some());
    if h.can_draw() {
        let frame = h.snapshot().unwrap();
        let (differ, _) = marks(&frame, WHITE, (140, 180), (80, 120));
        assert!(differ > 100, "a ripple at the press: {differ}");
        assert_eq!(
            marks(&frame, WHITE, (0, 100), (0, 60)).0,
            0,
            "and nowhere else"
        );
    }
    // A press lands on the app through a ripple, and through a cap.
    h.click((160.0, 100.0)).unwrap();
    h.keys("escape");
    h.advance(0.3, 60.0);
    h.click((40.0, 200.0 - 24.0 - 19.0)).unwrap();
    h.frame(1.0 / 60.0);
    assert!(h.tree().find("Pad 3").is_some(), "{:#?}", h.tree().nodes);
    // A ripple is gone half a second after its press.
    h.advance(0.6, 60.0);
    if h.can_draw() {
        assert_eq!(
            marks(&h.snapshot().unwrap(), WHITE, (140, 180), (80, 120)).0,
            0
        );
    }
}

#[test]
fn a_run_with_the_overlay_draws_the_same_frames_every_time() {
    let _turn = turn();
    let overlay = Overlay {
        keys: Some(Corner::Bottom),
        keys_theme: KeysTheme::Auto,
        pointer: true,
    };
    let run = || {
        let mut h = open(WHITE, overlay);
        if !h.can_draw() {
            return Vec::new();
        }
        let mut frames = Vec::new();
        h.type_text("hello");
        h.advance(0.2, 60.0);
        frames.push(h.snapshot().unwrap());
        h.click((100.0, 50.0)).unwrap();
        h.keys("cmd-k");
        h.advance(0.15, 60.0);
        frames.push(h.snapshot().unwrap());
        frames
    };
    let first = run();
    let second = run();
    assert_eq!(first.len(), second.len());
    for (a, b) in first.iter().zip(&second) {
        assert!(a == b, "a frame differs between two runs");
    }
}

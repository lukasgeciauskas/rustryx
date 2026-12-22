//! The harness end to end: a view opened with no window, found and clicked by its
//! accessible name, its tree read and, where this machine's renderer starts, its pixels.

use gpui::{
    AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Role, StatefulInteractiveElement as _, Styled as _, Window, div, px, rgb, size,
};
use rustryx_headless::{Args, Headless, Script};

/// A card with a fill, a border, rounded corners, half opacity and a line of text.
struct Card;

impl Render for Card {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(rgb(0xffffff)).child(
            div()
                .id("card")
                .w(px(80.))
                .h(px(30.))
                .rounded(px(6.))
                .border_1()
                .border_color(rgb(0xff0000))
                .bg(rgb(0x00ff00))
                .opacity(0.5)
                .text_size(px(12.))
                .text_color(rgb(0x0000ff))
                .child("Hello"),
        )
    }
}

struct Counter {
    count: usize,
}

impl Render for Counter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(rgb(0xffffff))
            .child(
                div()
                    .id("plus")
                    .debug_selector(|| "plus".into())
                    .role(Role::Button)
                    .aria_label("Add one")
                    .w(px(40.))
                    .h(px(20.))
                    .bg(if self.count > 0 {
                        rgb(0x00ff00)
                    } else {
                        rgb(0x0000ff)
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.count += 1;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("count")
                    .role(Role::Label)
                    .aria_label(format!("Count {}", self.count))
                    .w(px(40.))
                    .h(px(20.)),
            )
    }
}

/// Tests that open a headless app take turns: each makes its own GPU device and text
/// system, and two made at once on parallel threads can collide in the driver.
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn turn() -> std::sync::MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn open() -> Headless {
    let mut headless = Headless::new(());
    headless
        .open(size(px(100.), px(50.)), 1.0, |_, cx| {
            cx.new(|_| Counter { count: 0 })
        })
        .unwrap();
    headless
}

#[test]
fn clicks_an_element_by_its_accessible_name_and_reads_the_tree() {
    let _turn = turn();
    let mut h = open();
    assert!(h.tree().find("Count 0").is_some());
    h.click("Add one").unwrap();
    h.frame(1.0 / 60.0);
    let tree = h.tree();
    assert!(tree.find("Count 1").is_some(), "{:#?}", tree.nodes);
    let button = tree.find("Add one").unwrap();
    assert_eq!(button.role, "Button");
    assert_eq!(f32::from(button.bounds.size.width), 40.);
    assert!(
        tree.selectors
            .iter()
            .any(|(selector, _)| selector == "plus")
    );
    // An element that isn't there is an error, not a silent miss.
    assert!(h.click("Nothing by this name").is_err());
}

/// A list taller than its scroll container, with a button below the fold.
struct LongList {
    presses: usize,
}

impl Render for LongList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(rgb(0xffffff)).child(
            div()
                .id("list")
                .flex()
                .flex_col()
                .size_full()
                .overflow_y_scroll()
                .child(div().flex_shrink_0().h(px(300.)))
                .child(
                    div()
                        .id("far")
                        .flex_shrink_0()
                        .role(Role::Button)
                        .aria_label(format!("Far away, pressed {}", self.presses))
                        .w(px(40.))
                        .h(px(20.))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.presses += 1;
                            cx.notify();
                        })),
                )
                .child(div().flex_shrink_0().h(px(100.))),
        )
    }
}

// A screen reader's press reaches a control scrolled out of sight: it scrolls into view and
// is pressed (fork patch R70); "scroll into view" scrolls and presses nothing.
#[test]
fn a_screen_readers_press_reaches_a_control_below_the_fold() {
    let _turn = turn();
    let mut h = Headless::new(());
    h.open(size(px(100.), px(50.)), 1.0, |_, cx| {
        cx.new(|_| LongList { presses: 0 })
    })
    .unwrap();
    let below = h.tree().find("Far away, pressed 0").unwrap().bounds;
    assert!(
        f32::from(below.top()) >= 50.,
        "starts below the fold: {below:?}"
    );

    h.reveal("Far away, pressed 0").unwrap();
    h.advance(0.1, 60.);
    let shown = h.tree().find("Far away, pressed 0").unwrap().bounds;
    assert_eq!(
        f32::from(shown.bottom()),
        50.,
        "scrolled just into view: {shown:?}"
    );

    // A press from the top: it scrolls too, and lands.
    let mut h = Headless::new(());
    h.open(size(px(100.), px(50.)), 1.0, |_, cx| {
        cx.new(|_| LongList { presses: 0 })
    })
    .unwrap();
    h.press("Far away, pressed 0").unwrap();
    h.advance(0.1, 60.);
    assert!(
        h.tree().find("Far away, pressed 1").is_some(),
        "{:#?}",
        h.tree().nodes
    );
    assert!(h.press("Nothing by this name").is_err());
}

// A script's wheel scrolls the scroller under the pointer, as a mouse's does: the content
// moves up by the wheel's pixels (LAM ASM's scene tests, 2026-12-11).
#[test]
fn a_wheel_scrolls_the_scroller_under_the_pointer() {
    let _turn = turn();
    let mut h = Headless::new(());
    h.open(size(px(100.), px(50.)), 1.0, |_, cx| {
        cx.new(|_| LongList { presses: 0 })
    })
    .unwrap();
    let before = h.tree().find("Far away, pressed 0").unwrap().bounds;
    assert_eq!(f32::from(before.top()), 300., "{before:?}");
    h.wheel(gpui::point(px(50.), px(25.)), 0., 240.).unwrap();
    h.advance(0.1, 60.);
    let after = h.tree().find("Far away, pressed 0").unwrap().bounds;
    assert_eq!(
        f32::from(after.top()),
        60.,
        "the content moved up by the wheel's 240 px: {after:?}"
    );
    // A second wheel in the same gesture goes on from there, clamped at the end.
    h.wheel(gpui::point(px(50.), px(25.)), 0., 240.).unwrap();
    h.advance(0.1, 60.);
    let end = h.tree().find("Far away, pressed 0").unwrap().bounds;
    assert_eq!(
        f32::from(end.bottom()),
        -50.,
        "at the end of the list: {end:?}"
    );
}

/// A scroller far taller than its window, its offset read through a handle.
struct Tall {
    handle: gpui::ScrollHandle,
}

impl Render for Tall {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(rgb(0xffffff)).child(
            div()
                .id("tall")
                .flex()
                .flex_col()
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.handle)
                .child(div().flex_shrink_0().w_full().h(px(20_000.))),
        )
    }
}

/// The tall scroller in a 400 by 300 window, with reduced motion on or off.
fn tall(reduce_motion: bool) -> (Headless, gpui::ScrollHandle) {
    let handle = gpui::ScrollHandle::new();
    let mut h = Headless::new(());
    h.update(|cx| cx.set_reduce_motion(reduce_motion));
    let view = handle.clone();
    h.open(size(px(400.), px(300.)), 1.0, move |_, cx| {
        cx.new(|_| Tall { handle: view })
    })
    .unwrap();
    h.frame(0.);
    (h, handle)
}

/// How far the tall scroller has scrolled, in pixels.
fn scrolled(handle: &gpui::ScrollHandle) -> f32 {
    -f32::from(handle.offset().y)
}

/// One notch's distance: under reduced motion a notch jumps at once.
fn notch_distance() -> f32 {
    let (mut h, handle) = tall(true);
    h.notch(gpui::point(px(200.), px(150.)), 1.).unwrap();
    h.frame(0.005);
    let jump = scrolled(&handle);
    h.advance(0.2, 200.);
    assert_eq!(scrolled(&handle), jump, "a jump does not move on");
    jump
}

// Fork patch R79 natively (LAM ASM's scroll-smooth goal, 2026-12-19): a mouse wheel's notch
// (Windows' WM_MOUSEWHEEL, three lines a notch) glides on the virtual clock, frames at 200 Hz,
// over about 150 ms, eased out, never more than a quarter of a notch in one frame, and ends
// exactly where reduced motion's jump lands.
#[test]
fn a_notch_glides_to_where_its_jump_lands() {
    let _turn = turn();
    let jump = notch_distance();
    assert!(jump > 30., "three lines a notch: {jump}");
    let (mut h, handle) = tall(false);
    h.notch(gpui::point(px(200.), px(150.)), 1.).unwrap();
    let mut path = vec![0.];
    for _ in 0..80 {
        h.frame(0.005);
        path.push(scrolled(&handle));
    }
    assert_eq!(*path.last().unwrap(), jump, "{path:?}");
    let steps: Vec<f32> = path.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(
        steps
            .iter()
            .all(|&step| (0. ..=jump / 4. + 0.001).contains(&step)),
        "a quarter of a notch a frame at most: {steps:?}"
    );
    let arrived = path.iter().position(|&p| p == jump).unwrap();
    let ms = arrived as f32 * 5.;
    eprintln!(
        "a notch natively: {jump} px, arrived after {ms} ms, half the time {}",
        path[arrived / 2]
    );
    assert!(
        (120. ..=200.).contains(&ms),
        "it glides about 150 ms: {ms} ms, {path:?}"
    );
    // Eased out: the first half of the time covers more than half of the way.
    assert!(path[arrived / 2] > jump * 0.6, "{path:?}");
    // It moves on every frame until it arrives.
    assert!(steps[..arrived].iter().all(|&step| step > 0.), "{steps:?}");
}

// A person's wheel natively: a notch every 60 ms (twelve frames at 200 Hz), ten down then ten
// up. The page moves on at least nine frames in ten while the wheel turns (the scroll-smooth
// goal), never more than a quarter of a notch in a frame, never past where the jumps would
// have taken it, and ends where it started.
#[test]
fn a_persons_wheel_moves_the_page_on_nine_frames_in_ten() {
    let _turn = turn();
    let notch = notch_distance();
    let (mut h, handle) = tall(false);
    let at = gpui::point(px(200.), px(150.));
    let mut path = vec![0.];
    for i in 0..20 {
        h.notch(at, if i < 10 { 1. } else { -1. }).unwrap();
        for _ in 0..12 {
            h.frame(0.005);
            path.push(scrolled(&handle));
        }
    }
    h.advance(0.5, 200.);
    assert_eq!(
        scrolled(&handle),
        0.,
        "ten down and ten up end where it started"
    );
    // While the wheel turns: from the first notch to the last.
    let turning: Vec<f32> = path[..=19 * 12].windows(2).map(|w| w[1] - w[0]).collect();
    let moved = turning.iter().filter(|step| step.abs() >= 0.5).count();
    assert!(
        moved * 10 >= turning.len() * 9,
        "moved on {moved} of {} frames: {path:?}",
        turning.len()
    );
    let largest = turning.iter().fold(0f32, |m, step| m.max(step.abs()));
    assert!(
        largest <= notch / 4. + 0.001,
        "largest step {largest} of a notch of {notch}"
    );
    eprintln!(
        "a person's wheel natively: moved on {moved} of {} frames, largest step {largest} px of a notch of {notch} px",
        turning.len()
    );
    let peak = path.iter().fold(0f32, |m, &p| m.max(p));
    assert!(
        peak <= notch * 10. + 0.001,
        "never past the jumps: {peak} against {}",
        notch * 10.
    );
}

/// Markdown's paragraphs paint their text themselves (an inline flow of runs and links), not
/// through GPUI's text element, yet the element tree reads it as it reads any text.
struct MarkdownView;

impl Render for MarkdownView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(rustryx_components::markdown::Markdown::new(
                "md",
                "# Title\n\nSome **bold** text",
            ))
    }
}

#[test]
fn the_tree_reads_the_text_markdown_paints() {
    let _turn = turn();
    let mut h = Headless::new(());
    h.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
    });
    h.open(size(px(400.), px(200.)), 1.0, |_, cx| {
        cx.new(|_| MarkdownView)
    })
    .unwrap();
    h.advance(0.5, 60.);
    let elements = h.elements();
    let texts: Vec<&str> = elements
        .elements
        .iter()
        .filter_map(|element| element.text.as_deref())
        .collect();
    assert!(
        texts.contains(&"Title"),
        "{texts:?} in {:#?}",
        elements
            .elements
            .iter()
            .map(|e| (e.kind, e.path.clone(), e.role.clone(), e.label.clone()))
            .collect::<Vec<_>>()
    );
    let body = elements
        .with_text("Some bold text")
        .next()
        .unwrap_or_else(|| panic!("the paragraph's text: {texts:?}"));
    assert_eq!(body.kind, "text");
    assert!(f32::from(body.bounds.size.width) > 0.0, "{body:?}");
    assert!(
        body.parent.is_some(),
        "inside the paragraph that painted it"
    );
    // A screen reader has had it all along (fork patch R41's text nodes).
    let tree = h.tree();
    assert!(
        tree.nodes
            .iter()
            .any(|node| format!("{node:?}").contains("Some bold text")),
        "{:#?}",
        tree.nodes
    );
}

/// A PC picked from a menu, then the button under where its list was (LAM ASM's System
/// Functions): the button waits for a pick.
struct PickThenPress {
    picked: Option<&'static str>,
    pressed: usize,
    in_region: bool,
}

impl Render for PickThenPress {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use rustryx_components::button::Button;
        use rustryx_components::layout::{Layout, LayoutContent};
        use rustryx_components::overlay::{DropdownMenu, MenuItem};
        let entity = cx.entity();
        let mut menu = DropdownMenu::new("pc").button_label(self.picked.unwrap_or("Choose a PC"));
        for name in ["Home", "Office"] {
            let entity = entity.clone();
            menu = menu.entry(MenuItem::new(name, name).on_click(move |_, cx| {
                entity.update(cx, |this, cx| {
                    this.picked = Some(name);
                    cx.notify();
                })
            }));
        }
        let body = div().flex().flex_col().gap(px(8.)).child(menu).child(
            Button::new("run", format!("Run, pressed {}", self.pressed))
                .disabled(self.picked.is_none())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.pressed += 1;
                    cx.notify();
                })),
        );
        if self.in_region {
            div()
                .size_full()
                .child(Layout::new().content(LayoutContent::new("page").child(body)))
        } else {
            div().size_full().child(body)
        }
    }
}

/// Opens the menu with a click, picks by keys (Down, Enter) or by the pointer, then
/// presses the button by a click or by Tab and Enter: whether a PC was picked, and
/// whether the button was pressed.
fn pick_then_press(in_region: bool, pick_by_keys: bool, press_by_keys: bool) -> (bool, bool) {
    let mut h = Headless::new(());
    h.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
    });
    h.open(size(px(600.), px(400.)), 1.0, |_, cx| {
        cx.new(|_| PickThenPress {
            picked: None,
            pressed: 0,
            in_region,
        })
    })
    .unwrap();
    h.advance(0.3, 60.);
    if press_by_keys {
        // Tab to the trigger, Down opens the menu on its first row.
        h.keys("tab");
        h.advance(0.1, 60.);
    } else {
        h.click("Choose a PC").unwrap();
    }
    h.advance(0.3, 60.);
    if pick_by_keys {
        h.keys("down");
        h.advance(0.2, 60.);
        h.keys("enter");
    } else {
        let office = h
            .elements()
            .with_text("Office")
            .next()
            .unwrap()
            .bounds
            .center();
        h.click(office).unwrap();
    }
    h.advance(0.5, 60.);
    let picked = h.elements().with_text("Choose a PC").next().is_none();
    if press_by_keys {
        // Opened by the keyboard, the menu gives focus back to its trigger: Tab moves on.
        h.keys("tab");
        h.advance(0.1, 60.);
        h.keys("enter");
    } else {
        h.click("Run, pressed 0").unwrap();
    }
    h.advance(0.3, 60.);
    let pressed = h.elements().with_text("Run, pressed 1").next().is_some();
    (picked, pressed)
}

// A script's keys are pressed and released, as a keyboard's are: GPUI clicks a focused
// control on Enter's release, so Enter picks a menu's row and presses a button. With key
// presses alone a script's Enter picked nothing, the menu stayed open, and the next click
// landed on its list (LAM ASM's System Functions, 2026-12-11).
#[test]
fn a_scripts_enter_picks_from_a_menu_and_the_page_takes_the_next_press() {
    let _turn = turn();
    for in_region in [false, true] {
        assert_eq!(
            pick_then_press(in_region, true, false),
            (true, true),
            "picked by keys, then a click (in a region: {in_region})"
        );
    }
    assert_eq!(
        pick_then_press(false, true, true),
        (true, true),
        "opened and picked by keys, then Tab and Enter"
    );
    assert_eq!(
        pick_then_press(false, false, false),
        (true, true),
        "picked by the pointer, then a click"
    );
}

/// A disclosure whose button controls a region named by a heading.
struct Disclosure;

impl Render for Disclosure {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(
                div()
                    .id("toggle")
                    .role(Role::Button)
                    .aria_label("Details")
                    .aria_controls(["details"])
                    .size(px(20.)),
            )
            .child(
                div()
                    .id("title")
                    .role(Role::Heading)
                    .aria_label("Shipping")
                    .aria_id("title")
                    .size(px(20.)),
            )
            .child(
                div()
                    .id("region")
                    .role(Role::Region)
                    .aria_id("details")
                    .aria_labelled_by(["title"])
                    .aria_live(gpui::accesskit::Live::Polite)
                    .size(px(20.)),
            )
    }
}

// The tree tells relations and live regions, for an audit against upstream's ARIA.
#[test]
fn the_tree_tells_relations_and_live_regions() {
    let _turn = turn();
    let mut h = Headless::without_pictures(());
    h.open(size(px(100.), px(50.)), 1.0, |_, cx| cx.new(|_| Disclosure))
        .unwrap();
    let tree = h.tree();
    let region = tree
        .nodes
        .iter()
        .find(|node| node.role == "Region")
        .expect("the region");
    let title = tree.find("Shipping").expect("the heading");
    assert_eq!(region.labelled_by, vec![title.id]);
    assert_eq!(region.live.as_deref(), Some("polite"));
    let toggle = tree.find("Details").expect("the button");
    assert_eq!(toggle.controls, vec![region.id]);
    let json = tree.to_json();
    assert!(json.to_string().contains("\"controls\""), "{json}");
}

#[test]
fn draws_the_frame_where_the_renderer_starts() {
    let _turn = turn();
    let mut h = open();
    if !h.can_draw() {
        eprintln!("no renderer on this machine: skipping the pixels");
        return;
    }
    let before = h.snapshot().unwrap();
    assert_eq!(before.dimensions(), (100, 50));
    assert_eq!(before.get_pixel(5, 5).0, [0, 0, 255, 255]);
    h.click((20.0, 10.0)).unwrap();
    h.frame(1.0 / 60.0);
    assert_eq!(h.snapshot().unwrap().get_pixel(5, 5).0, [0, 255, 0, 255]);
}

#[test]
fn a_script_and_the_command_line_parse() {
    let script = Script::parse(r#"[{"t": 0.1, "type": "click", "target": "Add one"}]"#).unwrap();
    assert_eq!(script.steps.len(), 2);
    let args = Args::parse(["--snap".to_string(), "out.png".to_string()]).unwrap();
    assert!(args.is_headless());
}

#[test]
fn lists_what_each_element_paints() {
    let _turn = turn();
    let mut h = Headless::new(());
    h.open(size(px(100.), px(50.)), 1.0, |_, cx| cx.new(|_| Card))
        .unwrap();
    let elements = h.elements();
    let card = elements.find("card").unwrap();
    assert_eq!(card.kind, "div");
    assert_eq!(card.fill, Some(rgb(0x00ff00).into()));
    assert_eq!(card.border_color, Some(rgb(0xff0000).into()));
    assert_eq!(card.border_widths, [1.0; 4]);
    assert_eq!(card.radius, [6.0; 4]);
    assert_eq!(card.layer_opacity, Some(0.5));
    let text = elements.find("Hello").unwrap();
    assert_eq!(text.kind, "text");
    assert_eq!(text.parent, Some(card.index));
    assert_eq!(text.opacity, 0.5);
    assert_eq!(text.color, rgb(0x0000ff).into());
    assert_eq!(text.text_style.size, 12.0);
    // An element with no accessible name is found by its text.
    assert_eq!(h.find("Hello"), text.visible);

    let json = elements.to_json();
    let card = json["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|element| {
            element["path"]
                .as_str()
                .is_some_and(|p| p.ends_with("card"))
        })
        .unwrap();
    assert_eq!(card["fill"], "#00ff00ff");
    assert_eq!(card["rect"], serde_json::json!([0.0, 0.0, 80.0, 30.0]));
}

/// A box fading in over one second through GPUI's own `with_animation`.
struct Fading;

impl Render for Fading {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        use gpui::{Animation, AnimationExt as _};
        div().size_full().child(
            div()
                .id("fading")
                .size(px(20.))
                .bg(rgb(0x000000))
                .with_animation(
                    "fade",
                    Animation::new(std::time::Duration::from_secs(1)),
                    |el, delta| el.opacity(delta),
                ),
        )
    }
}

// GPUI's `with_animation` runs on the run's virtual clock, so its frames repeat exactly.
#[test]
fn gpuis_own_animations_follow_the_virtual_clock() {
    let _turn = turn();
    let mut h = Headless::without_pictures(());
    h.open(size(px(100.), px(50.)), 1.0, |_, cx| cx.new(|_| Fading))
        .unwrap();
    let opacity = |h: &mut Headless| {
        h.redraw();
        h.elements()
            .find("fading")
            .and_then(|e| e.layer_opacity)
            .unwrap_or(1.0)
    };
    let start = opacity(&mut h);
    assert!(start < 0.1, "at the start: {start}");
    h.advance(0.5, 60.0);
    let half = opacity(&mut h);
    assert!(
        (half - 0.5).abs() < 0.06,
        "half way on the virtual clock: {half}"
    );
    h.advance(0.6, 60.0);
    assert_eq!(opacity(&mut h), 1.0);
}

/// A row that opens on a press, and in it a cell named by the button that starts it.
struct NamedCell {
    pressed: Presses,
}

type Presses = std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>;

impl Render for NamedCell {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (row, button) = (self.pressed.clone(), self.pressed.clone());
        div()
            .id("row")
            .role(Role::Row)
            .size_full()
            .on_click(move |_, _, _| row.borrow_mut().push("row"))
            .child(
                div()
                    .id("cell")
                    .role(Role::Cell)
                    .aria_label("More")
                    .w(px(48.))
                    .h(px(40.))
                    .child(
                        div()
                            .id("more")
                            .role(Role::Button)
                            .aria_label("More")
                            .size(px(24.))
                            .on_click(move |_, _, cx| {
                                cx.stop_propagation();
                                button.borrow_mut().push("button");
                            }),
                    ),
            )
    }
}

// The middle of a 48 px cell is the edge of the 24 px button in it: a click by name went to
// the row.
#[test]
fn a_name_a_cell_takes_from_its_button_is_the_button() {
    let _turn = turn();
    let mut h = Headless::new(());
    let pressed = Presses::default();
    let seen = pressed.clone();
    h.open(size(px(100.), px(50.)), 1.0, |_, cx| {
        cx.new(|_| NamedCell { pressed })
    })
    .unwrap();
    assert_eq!(h.tree().find("More").unwrap().role, "Button");
    h.click("More").unwrap();
    assert_eq!(*seen.borrow(), ["button"]);
}

//! The harness end to end: a view opened with no window, found and clicked by its
//! accessible name, its tree read and, where this machine's renderer starts, its pixels.

use gpui::{
    AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Role, StatefulInteractiveElement as _, Styled as _, Window, div, px, rgb, size,
};
use rustryx_headless::{Args, Headless, Script};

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

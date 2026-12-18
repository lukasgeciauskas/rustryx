//! The shared test host (a window that renders what a closure builds, the theme and focus
//! set up) and a key press, for the tests of the core's components (`segmented::tests`
//! re-exports them) and, through the `test-support` feature, of the crates above the core.

use std::rc::Rc;

use gpui::{
    AnyElement, Context, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div, px,
};

pub struct Host(pub Rc<dyn Fn() -> AnyElement>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().flex().items_start().p(px(20.)).child((self.0)())
    }
}

pub fn host(
    cx: &mut TestAppContext,
    build: impl Fn() -> AnyElement + 'static,
) -> &mut VisualTestContext {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
    });
    let (_, cx) = cx.add_window_view(move |_, _| Host(Rc::new(build)));
    cx.run_until_parked();
    cx
}

pub fn press(cx: &mut VisualTestContext, key: &'static str) {
    // `secondary-` is Cmd on a Mac and Ctrl elsewhere.
    let os = cx.read(|cx| cx.platform_info().os);
    let Ok(keystroke) = gpui::Keystroke::parse_with_os(key, os) else {
        panic!("not a keystroke: {key}")
    };
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui::KeyUpEvent { keystroke });
}

//! Surface tests: the document surface draws a document as core Markdown
//! draws it (spec AST-061 FR2-FR5, FR9's check: every block's top and height
//! within 2px, every paragraph's line count), in both densities and at a phone
//! and a desktop width; and the surface's own rules.

mod from_markdown;
mod parity;
mod surface;

use std::rc::Rc;

use gpui::{
    AnyElement, IntoElement, ParentElement, Render, Styled, TestAppContext, VisualTestContext, div,
};

struct Host(Rc<dyn Fn() -> AnyElement>);

impl Render for Host {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div().size_full().child((self.0)())
    }
}

/// A window drawing `build`'s element, with the theme and focus set up.
pub(crate) fn host(
    cx: &mut TestAppContext,
    build: impl Fn() -> AnyElement + 'static,
) -> &mut VisualTestContext {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
    });
    let (_, cx) = cx.add_window_view(move |_, _| Host(Rc::new(build)));
    settle(cx);
    cx
}

/// A few frames, so probes that measure in one frame apply in the next.
pub(crate) fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
    }
    cx.run_until_parked();
}

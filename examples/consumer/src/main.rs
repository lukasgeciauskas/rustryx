//! A minimal app that uses Rustryx the way a downstream project does: through
//! the `rustryx` facade only, GPUI included (`rustryx::gpui`). It keeps the public API
//! and the GPUI revision alignment honest.

use rustryx::gpui::{
    App, Bounds, Context, Window, WindowBounds, WindowOptions, div, prelude::*, px, size,
};
use rustryx::prelude::*;

struct Consumer;

impl Render for Consumer {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(provide(
            ElementSize::Sm,
            div().child("Hello from a Rustryx consumer"),
        ))
    }
}

fn main() {
    rustryx::gpui_platform::application()
        .with_assets(rustryx::Assets::new())
        .run(|cx: &mut App| {
            rustryx::init(cx);
            rustryx::theme::set_theme(rustryx::themes::neutral::theme(), cx);
            let bounds = Bounds::centered(None, size(px(480.), px(320.)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                |_, cx| cx.new(|_| Consumer),
            )
            .expect("failed to open a window");
        });
}

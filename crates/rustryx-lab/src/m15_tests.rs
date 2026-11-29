//! M15 tests for the lab: forced colors (fork patch R25) and right to left, after the
//! upstream rules they port.

use std::rc::Rc;

use gpui::{
    AnyElement, Context, Hsla, IntoElement, ParentElement as _, Render, Styled as _,
    TestAppContext, VisualTestContext, Window, div, px,
};
use rustryx_components::indicator::IndicatorState;
use rustryx_primitives::system::{self, SystemColors};

use crate::circle_check_indicator::CircleCheckIndicator;
use crate::comment_pin::{CommentPin, CommentPinParticipant};
use crate::diff_viewer::{DiffViewer, DiffViewerChangeIndicator, parse_unified_diff};

type Build = Rc<dyn Fn() -> AnyElement>;

struct Host(Build);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(900.)).p(px(20.)).child((self.0)())
    }
}

fn host(
    cx: &mut TestAppContext,
    forced: bool,
    build: impl Fn() -> AnyElement + 'static,
) -> &mut VisualTestContext {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
        system::init(cx);
        if forced {
            system::set_forced_colors(Some(SystemColors::night_sky()), cx);
        }
    });
    let (_, cx) = cx.add_window_view(move |_, _| Host(Rc::new(build)));
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
    }
    cx
}

fn palette() -> SystemColors {
    SystemColors::night_sky()
}

fn fills(cx: &mut VisualTestContext) -> Vec<Hsla> {
    cx.update(|window, _| window.painted_quads())
        .iter()
        .filter_map(|q| q.background.as_solid())
        .filter(|c| c.a > 0.)
        .collect()
}

fn borders(cx: &mut VisualTestContext) -> Vec<Hsla> {
    cx.update(|window, _| window.painted_quads())
        .iter()
        .filter(|q| q.border_widths.top.0 > 0. || q.border_widths.left.0 > 0.)
        .map(|q| q.border_color)
        .collect()
}

// Upstream CircleCheckIndicator: forced colors drop the inset ring, so a 1px CanvasText
// border draws it; the partial bar keeps CanvasText.
#[gpui::test]
fn forced_colors_a_circle_check_keeps_its_ring_and_bar(cx: &mut TestAppContext) {
    let cx = host(cx, true, || {
        div()
            .flex()
            .child(CircleCheckIndicator::new(IndicatorState::Unchecked))
            .child(CircleCheckIndicator::new(IndicatorState::Indeterminate))
            .into_any_element()
    });
    assert!(borders(cx).contains(&palette().canvas_text));
    assert!(fills(cx).contains(&palette().canvas_text), "the bar");
}

// Upstream CommentPin `selected`: Highlight and HighlightText, opted out of the button's
// colors.
#[gpui::test]
fn forced_colors_a_selected_comment_pin_is_highlight(cx: &mut TestAppContext) {
    let cx = host(cx, true, || {
        CommentPin::new(
            "pin",
            "Open thread",
            [CommentPinParticipant::new("ada", "Ada")],
        )
        .selected(true)
        .into_any_element()
    });
    assert!(fills(cx).contains(&palette().highlight));
}

const PATCH: &str = "--- a/a.txt\n+++ b/a.txt\n@@ -1,2 +1,2 @@\n same\n-old\n+new\n";

// Upstream DiffViewer `bar` and `barWhenForced`: forced colors draw the change bars in
// CanvasText, even with no indicator.
#[gpui::test]
fn forced_colors_diff_bars_draw_in_canvas_text(cx: &mut TestAppContext) {
    let cx = host(cx, true, || {
        DiffViewer::new("dv", parse_unified_diff(PATCH).remove(0))
            .change_indicator(DiffViewerChangeIndicator::None)
            .into_any_element()
    });
    assert!(fills(cx).contains(&palette().canvas_text));
}

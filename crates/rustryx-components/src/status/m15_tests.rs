//! M15 tests for the second audit group: forced colors (fork patch R25), reduced motion
//! and scene animations, right to left, and the gaps the page templates found. Named
//! after upstream's tests and spec items where they exist.

use std::rc::Rc;

use gpui::{
    AnyElement, Context, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SpriteAnimationId, Styled as _, TestAppContext, VisualTestContext, Window, div, px,
};
use rustryx_i18n::{I18n, provider};
use rustryx_primitives::system::{self, SystemColors};

use super::{Badge, BadgeVariant, Skeleton, Spinner, StatusDot, StatusDotVariant};
use crate::metadata::{MetadataList, MetadataListItem};
use crate::segmented::{SegmentedControl, SegmentedControlItem};
use crate::side_nav::{SideNav, SideNavItem};
use crate::stepper::{Step, Stepper};
use crate::tabs::{Tab, TabList};
use crate::toolbar::Toolbar;

/// A window rendering whatever the closure builds.
struct Host(Rc<dyn Fn() -> AnyElement>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .items_start()
            .p(px(20.))
            .child((self.0)())
    }
}

/// Opens a window: with forced colors on (Night sky) when `forced`, with reduced
/// motion when `reduced`.
fn host_with(
    cx: &mut TestAppContext,
    forced: bool,
    reduced: bool,
    build: impl Fn() -> AnyElement + 'static,
) -> &mut VisualTestContext {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
        system::init(cx);
        if forced {
            system::set_forced_colors(Some(SystemColors::night_sky()), cx);
        }
        system::set_reduced_motion(reduced, cx);
    });
    let (_, cx) = cx.add_window_view(move |_, _| Host(Rc::new(build)));
    cx.run_until_parked();
    cx
}

fn host(
    cx: &mut TestAppContext,
    forced: bool,
    build: impl Fn() -> AnyElement + 'static,
) -> &mut VisualTestContext {
    host_with(cx, forced, false, build)
}

fn palette() -> SystemColors {
    SystemColors::night_sky()
}

/// The solid fills the last frame painted.
fn fills(cx: &mut VisualTestContext) -> Vec<Hsla> {
    cx.update(|window, _| window.painted_quads())
        .iter()
        .filter_map(|q| q.background.as_solid())
        .filter(|c| c.a > 0.)
        .collect()
}

/// The border colors the last frame painted (quads with a border).
fn borders(cx: &mut VisualTestContext) -> Vec<Hsla> {
    cx.update(|window, _| window.painted_quads())
        .iter()
        .filter(|q| q.border_widths.top.0 > 0. || q.border_widths.left.0 > 0.)
        .map(|q| q.border_color)
        .collect()
}

/// The quads painted with a fill of `color` and the opacity they carry.
fn opacities_of(cx: &mut VisualTestContext, color: Hsla) -> Vec<f32> {
    cx.update(|window, _| window.painted_quads())
        .iter()
        .filter_map(|q| q.background.as_solid())
        .filter(|c| Hsla { a: 1., ..*c } == Hsla { a: 1., ..color })
        .map(|c| c.a)
        .collect()
}

// ---- Forced colors ---------------------------------------------------------

// Upstream SideNav.test: the selected row takes Highlight and HighlightText
// (navItemStyles.selected).
#[gpui::test]
fn forced_colors_the_selected_side_nav_item_is_highlight(cx: &mut TestAppContext) {
    let cx = host(cx, true, || {
        div()
            .w(px(240.))
            .child(
                SideNav::new("nav")
                    .child(SideNavItem::new("home", "Home").selected(true))
                    .child(SideNavItem::new("files", "Files")),
            )
            .into_any_element()
    });
    assert!(fills(cx).contains(&palette().highlight));
}

#[gpui::test]
fn without_forced_colors_the_selected_side_nav_item_keeps_its_token(cx: &mut TestAppContext) {
    let cx = host(cx, false, || {
        SideNav::new("nav")
            .child(SideNavItem::new("home", "Home").selected(true))
            .into_any_element()
    });
    assert!(!fills(cx).contains(&palette().highlight));
}

// Upstream Badge.test and StatusDot.test: the status variants keep a CanvasText outline
// (architecture:theme-tokens INV11).
#[gpui::test]
fn forced_colors_a_status_badge_keeps_a_canvas_text_edge(cx: &mut TestAppContext) {
    let cx = host(cx, true, || {
        Badge::new("Failed")
            .variant(BadgeVariant::Error)
            .into_any_element()
    });
    assert!(borders(cx).contains(&palette().canvas_text));
}

#[gpui::test]
fn forced_colors_a_status_dot_keeps_a_canvas_text_edge(cx: &mut TestAppContext) {
    let cx = host(cx, true, || {
        StatusDot::new("dot", StatusDotVariant::Success, "Online").into_any_element()
    });
    assert!(borders(cx).contains(&palette().canvas_text));
}

#[gpui::test]
fn forced_colors_a_neutral_badge_gets_no_edge(cx: &mut TestAppContext) {
    let cx = host(cx, true, || Badge::new("Draft").into_any_element());
    assert!(!borders(cx).contains(&palette().canvas_text));
}

// Upstream Skeleton.test: GrayText, which survives forcing, at full opacity.
#[gpui::test]
fn forced_colors_a_skeleton_is_gray_text_at_full_opacity(cx: &mut TestAppContext) {
    let cx = host_with(cx, true, true, || {
        Skeleton::new().w(px(80.)).h(px(16.)).into_any_element()
    });
    let opacities = opacities_of(cx, palette().gray_text);
    assert!(!opacities.is_empty(), "a GrayText fill");
    assert!(opacities.iter().all(|a| *a == 1.), "{opacities:?}");
}

// Upstream SegmentedControl.test: the selected segment opts out of forcing and paints
// Highlight (and HighlightText).
#[gpui::test]
fn forced_colors_the_selected_segment_is_highlight(cx: &mut TestAppContext) {
    let cx = host(cx, true, || {
        SegmentedControl::new("s", "View", "a")
            .item(SegmentedControlItem::new("a", "Alpha"))
            .item(SegmentedControlItem::new("b", "Beta"))
            .into_any_element()
    });
    assert!(fills(cx).contains(&palette().highlight));
}

// Upstream Stepper.test: a number badge keeps a CanvasText edge.
#[gpui::test]
fn forced_colors_a_step_number_keeps_its_edge(cx: &mut TestAppContext) {
    let cx = host(cx, true, || {
        div()
            .w(px(400.))
            .child(
                Stepper::new("s", 0)
                    .step(Step::new("Cart"))
                    .step(Step::new("Shipping")),
            )
            .into_any_element()
    });
    assert!(borders(cx).contains(&palette().canvas_text));
}

// ---- Scene animations and reduced motion -----------------------------------

/// The animated sprites the last frame painted.
fn animated_sprites(cx: &mut VisualTestContext) -> usize {
    cx.update(|window, _| window.painted_monochrome_sprites())
        .iter()
        .filter(|s| s.animation != SpriteAnimationId::NONE)
        .count()
}

// Upstream `spinnerRotor`: the arc turns on the compositor. Here the window turns it as
// a scene animation, so the view is not rendered again for each frame.
#[gpui::test]
fn a_spinner_turns_as_a_scene_animation(cx: &mut TestAppContext) {
    let cx = host(cx, false, || Spinner::new("busy").into_any_element());
    assert_eq!(animated_sprites(cx), 1, "the arc turns in the scene");
    let frames = cx.update(|window, cx| window.simulate_next_frame(cx));
    assert_eq!(frames, 0, "no frame was requested to turn it");
}

// Upstream: reduced motion slows the turn to 3 s but never stops it.
#[gpui::test]
fn under_reduced_motion_a_spinner_still_turns_slowly(cx: &mut TestAppContext) {
    let cx = host_with(cx, false, true, || Spinner::new("busy").into_any_element());
    assert_eq!(animated_sprites(cx), 0);
    let frames = cx.update(|window, cx| window.simulate_next_frame(cx));
    assert!(frames > 0, "it re-renders to turn");
}

#[gpui::test]
fn a_paused_spinner_requests_no_frames(cx: &mut TestAppContext) {
    let cx = host(cx, false, || {
        Spinner::new("busy").paused(true).into_any_element()
    });
    assert_eq!(animated_sprites(cx), 0);
    assert_eq!(cx.update(|window, cx| window.simulate_next_frame(cx)), 0);
}

// Upstream StatusDot `isPulsing`: the pulse runs on the scene; reduced motion stops it.
#[gpui::test]
fn a_pulsing_status_dot_pulses_as_a_scene_animation(cx: &mut TestAppContext) {
    let cx = host(cx, false, || {
        StatusDot::new("live", StatusDotVariant::Success, "Live")
            .pulsing(true)
            .into_any_element()
    });
    assert_eq!(animated_sprites(cx), 1);
    assert_eq!(cx.update(|window, cx| window.simulate_next_frame(cx)), 0);
}

#[gpui::test]
fn under_reduced_motion_a_status_dot_does_not_pulse(cx: &mut TestAppContext) {
    let cx = host_with(cx, false, true, || {
        StatusDot::new("live", StatusDotVariant::Success, "Live")
            .pulsing(true)
            .into_any_element()
    });
    assert_eq!(animated_sprites(cx), 0);
    assert_eq!(cx.update(|window, cx| window.simulate_next_frame(cx)), 0);
}

// ---- Right to left ---------------------------------------------------------

fn rtl(build: impl IntoElement + 'static) -> AnyElement {
    provider(I18n::new("ar"), build).into_any_element()
}

// CSS's flex rows run right to left: the first segment sits on the right.
#[gpui::test]
fn right_to_left_segments_run_from_the_right(cx: &mut TestAppContext) {
    let cx = host(cx, false, || {
        rtl(SegmentedControl::new("s", "View", "a")
            .item(SegmentedControlItem::new("a", "Alpha"))
            .item(SegmentedControlItem::new("b", "Beta")))
    });
    let a = cx.debug_bounds("s-a").expect("the first segment");
    let b = cx.debug_bounds("s-b").expect("the second segment");
    assert!(a.origin.x > b.origin.x);
}

#[gpui::test]
fn right_to_left_tabs_run_from_the_right(cx: &mut TestAppContext) {
    let cx = host(cx, false, || {
        rtl(div().w(px(600.)).child(
            TabList::new("t", "a")
                .tab(Tab::new("a", "Alpha"))
                .tab(Tab::new("b", "Beta")),
        ))
    });
    let a = cx.debug_bounds("t-tab-a").expect("the first tab");
    let b = cx.debug_bounds("t-tab-b").expect("the second tab");
    assert!(a.origin.x > b.origin.x);
}

// Toolbar: the start lane at the right edge, the end lane at the left.
#[gpui::test]
fn right_to_left_a_toolbar_starts_on_the_right(cx: &mut TestAppContext) {
    let cx = host(cx, false, || {
        rtl(div().w(px(500.)).child(
            Toolbar::new("bar", "Tools")
                .start_content(
                    div()
                        .w(px(40.))
                        .h(px(20.))
                        .debug_selector(|| "start".into()),
                )
                .end_content(div().w(px(40.)).h(px(20.)).debug_selector(|| "end".into())),
        ))
    });
    let start = cx.debug_bounds("start").expect("the start lane");
    let end = cx.debug_bounds("end").expect("the end lane");
    assert!(start.origin.x > end.origin.x);
}

// MetadataList: a term beside its value, the term on the right.
#[gpui::test]
fn right_to_left_a_metadata_term_sits_right_of_its_value(cx: &mut TestAppContext) {
    let cx = host(cx, false, || {
        rtl(div()
            .w(px(500.))
            .child(MetadataList::new("m").child(MetadataListItem::new(
                "Owner",
                div().debug_selector(|| "value".into()).child("Lukas"),
            ))))
    });
    let value = cx.debug_bounds("value").expect("the value");
    let term = cx.debug_bounds("metadata-term-Owner").expect("the term");
    assert!(term.origin.x > value.origin.x);
}

// ---- Gaps ------------------------------------------------------------------

// Upstream SideNavItem `icon: ReactNode | IconType`: any element as the icon.
#[gpui::test]
fn a_side_nav_item_takes_any_element_as_its_icon(cx: &mut TestAppContext) {
    let cx = host(cx, false, || {
        SideNav::new("nav")
            .child(
                SideNavItem::new("home", "Home").icon(crate::nav::NavItemIcon::element(
                    div().size(px(12.)).debug_selector(|| "custom-icon".into()),
                )),
            )
            .into_any_element()
    });
    assert!(cx.debug_bounds("custom-icon").is_some());
}

// Upstream SelectorOptionData `icon` as a node: drawn in the trigger for the selected
// option.
#[gpui::test]
fn a_selector_option_takes_any_element_as_its_icon(cx: &mut TestAppContext) {
    use crate::selector::{Selector, SelectorOptionData};
    let cx = host(cx, false, || {
        Selector::new(
            "s",
            "Fruit",
            [SelectorOptionData::new("apple").icon_element(|_, _| {
                div()
                    .size(px(12.))
                    .debug_selector(|| "apple-icon".into())
                    .into_any_element()
            })],
        )
        .value(gpui::SharedString::from("apple"))
        .into_any_element()
    });
    assert!(cx.debug_bounds("apple-icon").is_some());
}

// An app's value for a token reaches the neutral theme's rules generated from it
// (upstream's `var(--color-background-purple)`): a purple Badge paints the app's purple,
// as LAM ASM's LIVE pill needs (2026-12-11).
#[gpui::test]
fn an_apps_purple_reaches_the_neutral_themes_purple_badge(cx: &mut TestAppContext) {
    let violet = Hsla::from(gpui::rgb(0xc084fc));
    let cx = host(cx, false, || {
        Badge::new("LIVE")
            .variant(BadgeVariant::Purple)
            .into_any_element()
    });
    let theme = rustryx_themes::neutral::theme()
        .with_token_values(
            Some(rustryx_theme::Appearance::Dark),
            [
                (
                    "--color-background-purple",
                    rustryx_theme::TokenValue::Color(violet),
                ),
                (
                    "--color-text-purple",
                    rustryx_theme::TokenValue::Color(gpui::rgb(0x12081f).into()),
                ),
            ],
        )
        .unwrap();
    cx.update(|window, cx| {
        rustryx_theme::set_theme(theme, cx);
        rustryx_theme::set_mode(rustryx_theme::ThemeMode::Dark, cx);
        window.refresh();
    });
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(
        fills(cx).contains(&violet),
        "the badge's fill is the app's purple: {:?}",
        fills(cx)
    );
}

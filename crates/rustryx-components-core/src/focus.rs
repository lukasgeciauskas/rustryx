//! The focus ring, upstream `focusOutlineStyles`: a CSS outline drawn
//! `--focus-outline-offset` outside the element, `--focus-outline-width`
//! wide, following the element's corner radius.
//!
//! GPUI has no outline, so the ring is an absolutely positioned bordered box
//! as the element's last child; the element must be `relative`. Show it when
//! [`rustryx_primitives::is_focus_visible`] holds.
//!
//! In forced colors the browser draws a `:focus-visible` element's outline in
//! `Highlight` (its forced-colors style sheet's `-internal-forced-outline-color`), so
//! [`focus_ring`] and [`focus_ring_inset`] take `ForcedColorRole::FocusVisible`. A ring an
//! ancestor draws for a focused descendant (upstream `focusWithin`, `:has(:focus-visible)`)
//! is that ancestor's outline, forced to its text color: [`focus_ring_within`].

#[cfg(any(test, feature = "test-support"))]
use std::collections::VecDeque;

use gpui::{App, Div, ForcedColorRole, Pixels, Styled, div, prelude::*};
#[cfg(any(test, feature = "test-support"))]
use gpui::{Bounds, Global, canvas, point, size};
use rustryx_theme::Tokens;

/// Where the last focus rings were drawn, for tests to tell whether a ring showed.
#[cfg(any(test, feature = "test-support"))]
#[derive(Default)]
struct FocusRings {
    seq: u64,
    rings: VecDeque<(u64, Bounds<Pixels>)>,
}

#[cfg(any(test, feature = "test-support"))]
impl Global for FocusRings {}

/// Records a ring's control in tests: the ring's box less what it grows by.
#[cfg(any(test, feature = "test-support"))]
fn probe(grow: Pixels) -> impl IntoElement {
    canvas(
        move |b, _, cx| {
            let control = Bounds::new(
                point(b.origin.x + grow, b.origin.y + grow),
                size(b.size.width - grow * 2., b.size.height - grow * 2.),
            );
            let rings = cx.default_global::<FocusRings>();
            rings.seq += 1;
            let seq = rings.seq;
            rings.rings.push_back((seq, control));
            while rings.rings.len() > 16 {
                rings.rings.pop_front();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Nothing outside tests.
#[cfg(not(any(test, feature = "test-support")))]
fn probe(_grow: Pixels) -> impl IntoElement {
    gpui::Empty
}

/// The controls whose rings were drawn after `seq`, and the latest seq.
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub fn rings_since(seq: u64, cx: &App) -> (u64, Vec<Bounds<Pixels>>) {
    match cx.try_global::<FocusRings>() {
        Some(r) => (
            r.seq,
            r.rings
                .iter()
                .filter(|(s, _)| *s > seq)
                .map(|(_, b)| *b)
                .collect(),
        ),
        None => (seq, Vec::new()),
    }
}

/// The ring for an element whose corner radius is `radius`.
#[must_use]
pub fn focus_ring(t: &Tokens, radius: Pixels, rem: Pixels) -> Div {
    let width = t.focus.outline_width.to_pixels(rem);
    let offset = t.focus.outline_offset.to_pixels(rem);
    let grow = width + offset;
    let ring = div()
        .absolute()
        .top(-grow)
        .left(-grow)
        .right(-grow)
        .bottom(-grow)
        .border(width)
        .border_color(t.focus.outline_color)
        .rounded(radius + grow)
        .forced_color_role(ForcedColorRole::FocusVisible)
        .child(probe(grow));
    if t.focus.outline_style.0 == "dashed" {
        ring.border_dashed()
    } else {
        ring
    }
}

/// The ring drawn inside an element by its own width, for rows a menu or
/// list paints edge to edge (upstream's negative outline offset).
#[must_use]
pub fn focus_ring_inset(t: &Tokens, radius: Pixels, rem: Pixels) -> Div {
    let width = t.focus.outline_width.to_pixels(rem);
    let ring = div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bottom_0()
        .border(width)
        .border_color(t.focus.outline_color)
        .rounded(radius)
        .forced_color_role(ForcedColorRole::FocusVisible)
        .child(probe(gpui::px(0.)));
    if t.focus.outline_style.0 == "dashed" {
        ring.border_dashed()
    } else {
        ring
    }
}

/// The ring an element draws while a descendant has visible focus (upstream
/// `focusOutlineStyles.focusWithin`): [`focus_ring`], except that forced colors draw it in
/// the element's text color rather than `Highlight`, as they force the outline of an
/// element that is not itself `:focus-visible`.
#[must_use]
pub fn focus_ring_within(t: &Tokens, radius: Pixels, rem: Pixels) -> Div {
    let mut ring = focus_ring(t, radius, rem);
    ring.style().forced_color_role = None;
    ring
}

/// [`focus_ring_inset`] for a ring drawn while a descendant has visible focus (see
/// [`focus_ring_within`]).
#[must_use]
pub fn focus_ring_within_inset(t: &Tokens, radius: Pixels, rem: Pixels) -> Div {
    let mut ring = focus_ring_inset(t, radius, rem);
    ring.style().forced_color_role = None;
    ring
}

/// The 1px edge forced colors give a surface whose fill they drop: upstream's
/// `outline: 1px solid CanvasText` with `outline-offset: -1px` under
/// `@media (forced-colors: active)` (status fills, the progress fill, floating surfaces;
/// architecture:theme-tokens INV11). Drawn just inside the element's edge, so its layout
/// is unchanged, and only while forced colors are on; the element must be `relative`.
/// The caller rounds it as the element.
pub fn forced_edge(cx: &App) -> Option<Div> {
    rustryx_primitives::forced_colors(cx)?;
    Some(
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .border_1()
            .border_color(gpui::transparent_black())
            .forced_border_color(gpui::SystemColor::CanvasText),
    )
}

/// A floating surface's forced-colors edge as its own 1px `CanvasText` border, only while
/// forced colors are on: a Dialog's `border` rule, and the outline upstream gives a
/// popover or menu surface (`surfaceEdgeStyles`), drawn as a border here so a scrolling
/// surface keeps it in place (its content sits 1px further in under forced colors).
pub fn with_forced_border<E: Styled>(el: E, cx: &App) -> E {
    if rustryx_primitives::forced_colors(cx).is_some() {
        el.border_1()
            .border_color(gpui::transparent_black())
            .forced_border_color(gpui::SystemColor::CanvasText)
    } else {
        el
    }
}

/// A focus callback (upstream `onFocus`, `onBlur`).
pub(crate) type FocusCallback = std::rc::Rc<dyn Fn(&mut gpui::Window, &mut App)>;

/// Upstream `onFocus` and `onBlur` for a control whose focus handle is `focus` (focus in
/// the control or inside it). GPUI raises no focus events on an element, so the control
/// compares its focus with the last frame's as it renders (a focus change redraws the
/// window) and runs the callback after that frame.
pub(crate) fn focus_events(
    key: &gpui::ElementId,
    focus: &gpui::FocusHandle,
    on_focus: Option<FocusCallback>,
    on_blur: Option<FocusCallback>,
    window: &mut gpui::Window,
    cx: &mut App,
) {
    if on_focus.is_none() && on_blur.is_none() {
        return;
    }
    let now = focus.contains_focused(window, cx);
    let state = window.use_keyed_state(
        gpui::ElementId::Name(format!("{key:?}-focus-events").into()),
        cx,
        |_, _| now,
    );
    if *state.read(cx) == now {
        return;
    }
    state.update(cx, |was, _| *was = now);
    let callback = if now { on_focus } else { on_blur };
    if let Some(callback) = callback {
        window.defer(cx, move |window, cx| callback(window, cx));
    }
}

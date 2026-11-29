//! The scrollbar of a clipped Table Infinity viewport (upstream lab
//! `TableInfinity/InfinityScrollbar.tsx`): a track and a thumb that reach the whole
//! logical range of one axis by a track press, a thumb drag and the keys. The thumb is
//! the `scrollbar` for assistive technology; its value is the logical position in items.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    App, Bounds, CursorStyle, ElementId, Entity, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Orientation, Pixels, RenderOnce, Role,
    SharedString, SystemColor, Window, canvas, div, px,
};
use rustryx_components::focus::focus_ring;
use rustryx_primitives::{control_focus, is_focus_visible};
use rustryx_theme::current;

use super::scroll_window::{
    INITIAL_POSITION, ScrollGeometry, end_position, logical_position, position_at_fraction,
    scroll_fraction,
};
use super::{Axis, Controller, ThumbPaint, navigate};

/// A drag in flight (upstream `drag.current`).
#[derive(Clone, Copy)]
struct Drag {
    /// The pointer's coordinate along the axis when the drag began.
    start: f32,
    /// The scroll fraction when the drag began.
    fraction: f64,
    /// -1 for a right-to-left inline drag.
    sign: f64,
}

#[derive(Default)]
struct ScrollbarState {
    drag: Option<Drag>,
    /// The track's bounds as it last painted, for a press's place on it.
    track: Cell<Bounds<Pixels>>,
}

/// Upstream `InfinityScrollbar`.
#[derive(IntoElement)]
pub(crate) struct InfinityScrollbar {
    pub(crate) id: ElementId,
    pub(crate) axis: Axis,
    pub(crate) geometry: ScrollGeometry,
    /// Upstream `controls`: the viewport's accessible id.
    pub(crate) controls: SharedString,
    pub(crate) label: SharedString,
    pub(crate) thumb: ThumbPaint,
    /// Upstream `readInlineSign`, as of this frame.
    pub(crate) inline_sign: f64,
    pub(crate) controller: Entity<Controller>,
    /// The frame's grid cell: column and row lines.
    pub(crate) place: (i16, i16),
}

impl RenderOnce for InfinityScrollbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = current(window, cx);
        let t = theme.tokens();
        let rem = window.rem_size();
        let vertical = self.axis == Axis::Row;
        let geometry = self.geometry;
        let extent = geometry.viewport_height;
        let pitch = geometry.item_height;
        let size = self.thumb.size;
        let travel = extent - size;
        // Upstream `axisSign`: inline input runs against the axis right to left.
        let axis_sign = if vertical { 1. } else { self.inline_sign };
        let rtl = self.inline_sign < 0.;
        let state = window
            .use_keyed_state(
                ElementId::Name(format!("{}-state", self.id).into()),
                cx,
                |_, _| Rc::new(RefCell::new(ScrollbarState::default())),
            )
            .read(cx)
            .clone();
        let thumb_id = ElementId::Name(format!("{}-thumb", self.id).into());
        let focus = control_focus(&thumb_id, window, cx);
        let (col, row) = self.place;
        let bar = t.spacing.s3.to_pixels(rem);

        // The track.
        let mut track = div()
            .id(self.id.clone())
            .debug_selector({
                let selector = format!("{}", self.id);
                move || selector.clone()
            })
            .col_start(col)
            .col_end(col + 1)
            .row_start(row)
            .row_end(row + 1)
            .relative()
            .bg(t.color.background_surface);
        track = if vertical {
            // Beside the body, under the header.
            track.w(bar).h(px(extent as f32)).self_end()
        } else {
            track.h(bar).w_full()
        };
        let probe_state = state.clone();
        track = track.child(
            canvas(
                move |bounds, _, _| probe_state.borrow().track.set(bounds),
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        );
        let (press_state, press_controller, axis) =
            (state.clone(), self.controller.clone(), self.axis);
        track = track.on_mouse_down(
            MouseButton::Left,
            move |event: &MouseDownEvent, window, cx| {
                // A press on the thumb stops before it reaches the track.
                let rect = press_state.borrow().track.get();
                let local = if vertical {
                    event.position.y - rect.top()
                } else if axis_sign == 1. {
                    event.position.x - rect.left()
                } else {
                    rect.right() - event.position.x
                };
                let next = position_at_fraction(&geometry, f64::from(f32::from(local)) / extent);
                navigate(&press_controller, window, cx, |c| {
                    c.navigate_axis(axis, next)
                });
            },
        );

        // The thumb.
        let radius = t.radius.element.to_pixels(rem);
        let offset = px(self.thumb.offset as f32);
        let end = end_position(&geometry);
        let mut thumb = div()
            .id(thumb_id.clone())
            .debug_selector({
                let selector = format!("{thumb_id}");
                move || selector.clone()
            })
            .track_focus(&focus)
            .absolute()
            .rounded(radius)
            .bg(t.color.text_secondary)
            // Upstream's forced-colors rule: `forced-color-adjust: none`, `CanvasText`.
            .forced_bg(SystemColor::CanvasText)
            .forced_color_adjust_none()
            .cursor(CursorStyle::OpenHand)
            .role(Role::ScrollBar)
            .aria_orientation(if vertical {
                Orientation::Vertical
            } else {
                Orientation::Horizontal
            })
            .aria_label(self.label.clone())
            .aria_controls([self.controls.clone()])
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(logical_position(&geometry, end))
            .aria_numeric_value(self.thumb.value);
        thumb = if vertical {
            thumb.left_0().w_full().h(px(size as f32)).top(offset)
        } else if rtl {
            // The inline start is the right edge.
            thumb.top_0().h_full().w(px(size as f32)).right(offset)
        } else {
            thumb.top_0().h_full().w(px(size as f32)).left(offset)
        };
        let key_controller = self.controller.clone();
        thumb = thumb.on_key_down(move |event: &KeyDownEvent, window, cx| {
            let m = event.keystroke.modifiers;
            if m.alt || m.control || m.platform || m.shift {
                return;
            }
            let (forward, backward) = if vertical {
                ("down", "up")
            } else {
                ("right", "left")
            };
            let key = event.keystroke.key.as_str();
            let controller = &key_controller;
            match key {
                "home" => {
                    navigate(controller, window, cx, |c| {
                        c.navigate_axis(axis, INITIAL_POSITION)
                    });
                }
                "end" => {
                    navigate(controller, window, cx, |c| c.navigate_axis(axis, end));
                }
                "pagedown" => {
                    navigate(controller, window, cx, |c| c.move_axis(axis, extent));
                }
                "pageup" => {
                    navigate(controller, window, cx, |c| c.move_axis(axis, -extent));
                }
                k if k == forward => {
                    navigate(controller, window, cx, |c| {
                        c.move_axis(axis, pitch * axis_sign)
                    });
                }
                k if k == backward => {
                    navigate(controller, window, cx, |c| {
                        c.move_axis(axis, -pitch * axis_sign)
                    });
                }
                _ => return,
            }
            cx.stop_propagation();
        });
        let (down_state, down_focus, down_controller) =
            (state.clone(), focus.clone(), self.controller.clone());
        thumb = thumb.on_mouse_down(
            MouseButton::Left,
            move |event: &MouseDownEvent, window, cx| {
                // The press is the thumb's, not the track's.
                cx.stop_propagation();
                if travel <= 0. || down_state.borrow().drag.is_some() {
                    return;
                }
                window.prevent_default();
                window.focus(&down_focus, cx);
                let fraction = {
                    let c = down_controller.read(cx);
                    scroll_fraction(&geometry, c.position.get(axis))
                };
                let start = if vertical {
                    event.position.y
                } else {
                    event.position.x
                };
                down_state.borrow_mut().drag = Some(Drag {
                    start: f32::from(start),
                    fraction,
                    sign: axis_sign,
                });
                window.refresh();
            },
        );
        // A drag follows the pointer anywhere in the window until the button lifts
        // (upstream's pointer capture).
        if state.borrow().drag.is_some() {
            let (move_state, up_state, controller) =
                (state.clone(), state.clone(), self.controller.clone());
            thumb = thumb.child(
                canvas(
                    |_, _, _| {},
                    move |_, _, window, _| {
                        let (move_state, controller) = (move_state.clone(), controller.clone());
                        window.on_mouse_event(move |event: &MouseMoveEvent, _, window, cx| {
                            // A move without the button: the release was lost, as a lost
                            // capture.
                            if event.pressed_button != Some(MouseButton::Left) {
                                move_state.borrow_mut().drag = None;
                                window.refresh();
                                return;
                            }
                            let Some(drag) = move_state.borrow().drag else {
                                return;
                            };
                            let coordinate = if vertical {
                                event.position.y
                            } else {
                                event.position.x
                            };
                            let fraction = drag.fraction
                                + drag.sign * f64::from(f32::from(coordinate) - drag.start)
                                    / travel;
                            let next = position_at_fraction(&geometry, fraction);
                            navigate(&controller, window, cx, |c| c.navigate_axis(axis, next));
                        });
                        let up_state = up_state.clone();
                        window.on_mouse_event(move |event: &MouseUpEvent, _, window, _| {
                            if event.button == MouseButton::Left
                                && up_state.borrow_mut().drag.take().is_some()
                            {
                                window.refresh();
                            }
                        });
                    },
                )
                .absolute()
                .size_0(),
            );
        }
        if is_focus_visible(&focus, window) {
            thumb = thumb.child(focus_ring(t, radius, rem));
        }
        track.child(thumb)
    }
}

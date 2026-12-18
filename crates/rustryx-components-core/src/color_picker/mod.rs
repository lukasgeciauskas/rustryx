//! ColorPicker: a Rustryx extension (Astryx has no color picker), built in Astryx's
//! conventions: a swatch trigger that opens a Popover holding a saturation/brightness area
//! and a hue slider (both WAI-ARIA sliders, keyboard-operable), a hex TextInput that
//! validates as it is typed, and optional preset swatches in a WAI-ARIA grid. Controlled
//! (`value`) or uncontrolled (`default_value`); `inline` draws the panel without the
//! trigger, for a settings page.
//!
//! The area is saturation across and brightness up over the hue at full strength, drawn as
//! the hue's fill under a white-to-clear gradient across and a clear-to-black gradient
//! down: in sRGB that is exactly HSV's `v · (1 − s + s · hue)`. The hue slider's six
//! gradient segments meet at the primaries and secondaries, which sRGB interpolation also
//! makes exact. The picker keeps HSV between frames, so a grey or black keeps the hue and
//! saturation it was reached from.

mod color;
#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, DispatchPhase, ElementId, Hsla, IntoElement, Length, MouseButton,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, RenderOnce, Role, SharedString, StyleRefinement,
    Styled, Window, canvas, div, linear_color_stop, linear_gradient, prelude::*, px, relative,
};
use rustryx_i18n::{current as i18n, use_direction};
use rustryx_primitives::{
    ElementSize, ListFocus, ListKeys, Placement, control_focus, is_focus_visible,
};
use rustryx_theme::current;

pub use color::{Hsv, ParseColorError, RgbColor};
pub(crate) use color::{area_key, grid_key, hue_key};

use crate::button::{Button, ButtonVariant};
use crate::doc::{ComponentDoc, PropMapping, RustApi};
use crate::field::{Field, InputStatus, StatusPlacement};
use crate::focus::focus_ring;
use crate::input::TextInput;
use crate::overlay::Popover;

/// The panel's content width.
const PANEL_WIDTH: f32 = 232.;
/// The saturation/brightness area's height.
const AREA_HEIGHT: f32 = 152.;
/// The thumbs' diameter.
const THUMB: f32 = 18.;
/// The hue track's thickness.
const HUE_TRACK: f32 = 12.;
/// Swatches per grid row, and a swatch's side.
const SWATCH_COLUMNS: usize = 8;
const SWATCH: f32 = 22.;

/// A preset color in the picker's swatch grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColorSwatch {
    /// The color it picks.
    pub color: RgbColor,
    /// Its accessible name and tooltip ("Cyan"); the hex when empty.
    pub label: SharedString,
}

impl ColorSwatch {
    /// A swatch for `color`, named `label`.
    pub fn new(color: RgbColor, label: impl Into<SharedString>) -> Self {
        ColorSwatch {
            color,
            label: label.into(),
        }
    }

    fn name(&self) -> SharedString {
        if self.label.is_empty() {
            self.color.to_hex().into()
        } else {
            self.label.clone()
        }
    }
}

type ChangeFn = Rc<dyn Fn(RgbColor, &mut Window, &mut App)>;
type OpenFn = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// Which part a pointer drags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Area,
    Hue,
}

/// The picker's state between frames.
#[derive(Default)]
struct Shared {
    /// The color as the area and slider show it.
    hsv: Cell<Hsv>,
    /// The value `hsv` was last matched to: a value that differs came from outside.
    synced: Cell<Option<RgbColor>>,
    /// An uncontrolled picker's value.
    uncontrolled: Cell<Option<RgbColor>>,
    /// The hex field's text while it differs from the value (being typed, or invalid).
    hex_draft: RefCell<Option<SharedString>>,
    /// Where the area and the hue track's travel box were painted.
    area: Cell<Option<Bounds<Pixels>>>,
    hue: Cell<Option<Bounds<Pixels>>>,
    /// The part a pointer is dragging.
    dragging: Cell<Option<Part>>,
}

/// Everything a part's handlers share: the state, and how to report a change.
#[derive(Clone)]
struct Picker {
    shared: Rc<Shared>,
    controlled: bool,
    on_change: Option<ChangeFn>,
    on_change_end: Option<ChangeFn>,
    disabled: bool,
}

impl Picker {
    /// Shows `next`, reports its color if that changed, and on `end` reports the
    /// gesture's end.
    fn commit(&self, next: Hsv, end: bool, window: &mut Window, cx: &mut App) {
        let rgb = next.to_rgb();
        let before = self.shared.synced.get();
        self.shared.hsv.set(next);
        self.shared.synced.set(Some(rgb));
        if !self.controlled {
            self.shared.uncontrolled.set(Some(rgb));
        }
        if before != Some(rgb)
            && let Some(f) = &self.on_change
        {
            f(rgb, window, cx);
        }
        if end && let Some(f) = &self.on_change_end {
            f(rgb, window, cx);
        }
        window.refresh();
    }

    /// Picks `color`, keeping the hue (and saturation) a grey or black lacks.
    fn pick(&self, color: RgbColor, end: bool, window: &mut Window, cx: &mut App) {
        let next = Hsv::from_rgb(color, self.shared.hsv.get());
        self.commit(next, end, window, cx);
    }

    fn hsv(&self) -> Hsv {
        self.shared.hsv.get()
    }
}

/// The fraction (0 to 1) of `position` across and down `bounds`.
fn fractions(bounds: Bounds<Pixels>, position: Point<Pixels>) -> (f32, f32) {
    let w = bounds.size.width.as_f32().max(1.);
    let h = bounds.size.height.as_f32().max(1.);
    (
        ((position.x - bounds.left()).as_f32() / w).clamp(0., 1.),
        ((position.y - bounds.top()).as_f32() / h).clamp(0., 1.),
    )
}

/// The color at a pointer position over `part`.
fn pointed(part: Part, hsv: Hsv, bounds: Bounds<Pixels>, position: Point<Pixels>) -> Hsv {
    let (x, y) = fractions(bounds, position);
    match part {
        Part::Area => Hsv::new(hsv.h, x, 1. - y),
        // The track's right end is 360°, which is 0°: stop just short of it.
        Part::Hue => Hsv::new((x * 360.).min(359.), hsv.s, hsv.v),
    }
}

/// A color picked from a saturation/brightness area, a hue slider, a hex field and optional
/// preset swatches. A Rustryx extension: Astryx has no color picker.
///
/// ```
/// # use rustryx_components_core::color_picker::{ColorPicker, ColorSwatch, RgbColor};
/// # fn example(accent: RgbColor) -> impl gpui::IntoElement {
/// ColorPicker::new("accent", "Accent color")
///     .value(accent)
///     .swatches([ColorSwatch::new(RgbColor::from_u32(0x22d3ee), "Cyan")])
///     .on_change(|color, _, _| { /* store color.to_hex() */ })
/// # }
/// ```
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct ColorPicker {
    id: ElementId,
    label: SharedString,
    value: Option<RgbColor>,
    default_value: RgbColor,
    on_change: Option<ChangeFn>,
    on_change_end: Option<ChangeFn>,
    swatches: Vec<ColorSwatch>,
    swatches_label: Option<SharedString>,
    hex_field: bool,
    inline: bool,
    open: Option<bool>,
    on_open_change: Option<OpenFn>,
    placement: Placement,
    disabled: bool,
    label_hidden: bool,
    optional: bool,
    required: bool,
    description: Option<SharedString>,
    status: Option<InputStatus>,
    label_tooltip: Option<SharedString>,
    size: Option<ElementSize>,
    width: Option<Length>,
    style: StyleRefinement,
}

impl ColorPicker {
    /// A picker with this element id and label (its field's label and its dialog's name),
    /// uncontrolled, starting at black.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        ColorPicker {
            id: id.into(),
            label: label.into(),
            value: None,
            default_value: RgbColor::default(),
            on_change: None,
            on_change_end: None,
            swatches: Vec::new(),
            swatches_label: None,
            hex_field: true,
            inline: false,
            open: None,
            on_open_change: None,
            placement: Placement::Below,
            disabled: false,
            label_hidden: false,
            optional: false,
            required: false,
            description: None,
            status: None,
            label_tooltip: None,
            size: None,
            width: None,
            style: StyleRefinement::default(),
        }
    }

    rustryx_primitives::setters! {
        /// `value`: the controlled color. The picker shows it and reports changes through
        /// `on_change`; a change the owner doesn't store snaps back.
        ?value: RgbColor,
        /// `defaultValue`: an uncontrolled picker's first color.
        default_value: RgbColor,
        /// `swatchesLabel`: the swatch grid's accessible name ("Preset colors").
        ?swatches_label: SharedString,
        /// `hasHexField`: the hex field under the slider (on by default).
        hex_field: bool,
        /// `isInline`: the panel itself, with no trigger or popover.
        !inline,
        /// `placement`: where the popover opens; below by default.
        placement: Placement,
        /// `isDisabled`: focusable, never changes.
        !disabled,
        /// `isLabelHidden`: the label stays the accessible name.
        !label_hidden,
        /// `isOptional`.
        !optional,
        /// `isRequired`.
        !required,
        /// `description`: between the label and the control.
        ?description: SharedString,
        /// `status`: a message under the control (the owner's own check, such as a
        /// contrast warning).
        ?status: InputStatus,
        /// `labelTooltip`: help in an InfoTip after the label.
        ?label_tooltip: SharedString,
        /// `size`: the trigger's size; else the nearest size provider, else `md`.
        ?size: ElementSize,
        /// `width`: the whole field.
        ?width: Length,
    }

    /// `swatches`: preset colors, in a grid under the hex field.
    pub fn swatches(mut self, swatches: impl IntoIterator<Item = ColorSwatch>) -> Self {
        self.swatches = swatches.into_iter().collect();
        self
    }

    /// `onChange`: every change, as the area or slider is dragged and on each key.
    pub fn on_change(mut self, f: impl Fn(RgbColor, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// `onChangeEnd`: when a drag ends, after a key, a valid hex or a swatch.
    pub fn on_change_end(mut self, f: impl Fn(RgbColor, &mut Window, &mut App) + 'static) -> Self {
        self.on_change_end = Some(Rc::new(f));
        self
    }

    /// `isOpen`: a controlled popover shows while `open` is true.
    pub fn open(mut self, open: impl Into<Option<bool>>) -> Self {
        self.open = open.into();
        self
    }

    /// `onOpenChange`: the popover asks to open or close.
    pub fn on_open_change(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_open_change = Some(Rc::new(f));
        self
    }
}

impl Styled for ColorPicker {
    /// The field (or the inline panel).
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for ColorPicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = current(window, cx);
        let t = theme.tokens();
        let i18n = i18n(cx);
        let shared = window
            .use_keyed_state(
                ElementId::Name(format!("{}-color-picker", self.id).into()),
                cx,
                |_, _| Rc::new(Shared::default()),
            )
            .read(cx)
            .clone();
        let value = self
            .value
            .or_else(|| shared.uncontrolled.get())
            .unwrap_or(self.default_value);
        if self.value.is_none() && shared.uncontrolled.get().is_none() {
            shared.uncontrolled.set(Some(value));
        }
        // A value from outside (the owner's, or the first) moves the area and slider.
        if shared.synced.get() != Some(value) {
            shared.hsv.set(Hsv::from_rgb(value, shared.hsv.get()));
            shared.synced.set(Some(value));
            shared.hex_draft.borrow_mut().take();
        }
        let picker = Picker {
            shared,
            controlled: self.value.is_some(),
            on_change: self.on_change.clone(),
            on_change_end: self.on_change_end.clone(),
            disabled: self.disabled,
        };
        let parts = Parts {
            id: self.id.clone(),
            label: self.label.clone(),
            swatches: Rc::from(self.swatches.clone()),
            swatches_label: self
                .swatches_label
                .clone()
                .unwrap_or_else(|| i18n.t("@astryx.colorPicker.swatches")),
            hex_field: self.hex_field,
        };

        let control = if self.inline {
            panel(&parts, &picker, window, cx).into_any_element()
        } else {
            let hex: SharedString = value.to_hex().into();
            let swatch = div()
                .flex_none()
                .size(px(16.))
                .rounded(t.radius.inner)
                .border_1()
                .border_color(t.color.border_emphasized)
                .bg(value.to_hsla())
                .aria_hidden(true);
            let mut trigger = Button::new(
                ElementId::Name(format!("{}-trigger", self.id).into()),
                hex.clone(),
            )
            .variant(ButtonVariant::Secondary)
            .icon(swatch)
            .aria_label(i18n.format(
                "@astryx.colorPicker.trigger",
                &[
                    ("label", self.label.as_ref().into()),
                    ("value", hex.as_ref().into()),
                ],
            ))
            .disabled(self.disabled);
            if let Some(size) = self.size {
                trigger = trigger.size(size);
            }
            let content_parts = parts.clone();
            let content_picker = picker.clone();
            let mut popover = Popover::new(
                ElementId::Name(format!("{}-popover", self.id).into()),
                self.label.clone(),
            )
            .placement(self.placement)
            .enabled(!self.disabled)
            .content_fn(move |window, cx| {
                panel(&content_parts, &content_picker, window, cx).into_any_element()
            })
            .child(
                div()
                    .debug_selector({
                        let name = parts.selector("trigger");
                        move || name.to_string()
                    })
                    .child(trigger),
            );
            if let Some(open) = self.open {
                popover = popover.open(open);
            }
            if let Some(f) = self.on_open_change.clone() {
                popover = popover.on_open_change(move |open, window, cx| f(open, window, cx));
            }
            div().flex().child(popover).into_any_element()
        };

        let mut field = Field::new(
            ElementId::Name(format!("{}-field", self.id).into()),
            self.label,
        )
        .label_hidden(self.label_hidden)
        .optional(self.optional)
        .required(self.required)
        .disabled(self.disabled)
        .status_placement(StatusPlacement::Detached);
        if let Some(description) = self.description {
            field = field.description(description);
        }
        if let Some(status) = self.status {
            field = field.status(status);
        }
        if let Some(width) = self.width {
            field = field.width(width);
        }
        if let Some(tooltip) = self.label_tooltip {
            field = field.label_tooltip(tooltip);
        }
        let mut root = div().flex().flex_col();
        theme.refine(
            root.style(),
            "color-picker",
            &[("inline", if self.inline { "true" } else { "false" })],
            None,
        );
        root.style().refine(&self.style);
        root.child(field.child(control))
    }
}

/// What the panel's parts read.
#[derive(Clone)]
struct Parts {
    id: ElementId,
    label: SharedString,
    swatches: Rc<[ColorSwatch]>,
    swatches_label: SharedString,
    hex_field: bool,
}

impl Parts {
    fn key(&self, part: &str) -> ElementId {
        ElementId::Name(format!("{}-{part}", self.id).into())
    }

    fn selector(&self, part: &str) -> SharedString {
        format!("{}-{part}", self.id).into()
    }
}

/// The panel: the area, the hue slider, the preview and hex field, and the swatches.
fn panel(parts: &Parts, picker: &Picker, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let theme = current(window, cx);
    let t = theme.tokens();
    let hsv = picker.hsv();
    let color = hsv.to_rgb();
    let mut column = div()
        .id(parts.key("panel"))
        .debug_selector({
            let name = parts.selector("panel");
            move || name.to_string()
        })
        .flex()
        .flex_col()
        .gap(t.spacing.s3)
        .w(px(PANEL_WIDTH))
        .role(Role::Group)
        .aria_label(parts.label.clone())
        .when(picker.disabled, |el| el.opacity(0.5))
        .child(area(parts, picker, window, cx))
        .child(hue_slider(parts, picker, window, cx));
    if parts.hex_field {
        column = column.child(hex_row(parts, picker, color, window, cx));
    }
    if !parts.swatches.is_empty() {
        column = column.child(swatch_grid(parts, picker, color, window, cx));
    }
    column
}

/// Follows a drag of `part` anywhere in the window while it lasts, from a probe that
/// records where `part`'s box was painted.
fn drag_probe(part: Part, picker: &Picker) -> impl IntoElement {
    let picker = picker.clone();
    canvas(
        |bounds, _, _| bounds,
        move |bounds, _, window, _| {
            match part {
                Part::Area => picker.shared.area.set(Some(bounds)),
                Part::Hue => picker.shared.hue.set(Some(bounds)),
            }
            if picker.shared.dragging.get() != Some(part) {
                return;
            }
            let moving = picker.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || !e.dragging() {
                    return;
                }
                let next = pointed(part, moving.hsv(), bounds, e.position);
                moving.commit(next, false, window, cx);
            });
            let ending = picker.clone();
            window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || e.button != MouseButton::Left {
                    return;
                }
                ending.shared.dragging.set(None);
                let hsv = ending.hsv();
                ending.commit(hsv, true, window, cx);
            });
        },
    )
    .absolute()
    .size_full()
}

/// Starts a drag of `part` at a press.
fn press_listener(
    part: Part,
    picker: &Picker,
) -> impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static {
    let picker = picker.clone();
    move |e, window, cx| {
        if picker.disabled || !rustryx_primitives::is_primary_click(e.button, &e.modifiers, cx) {
            return;
        }
        let bounds = match part {
            Part::Area => picker.shared.area.get(),
            Part::Hue => picker.shared.hue.get(),
        };
        let Some(bounds) = bounds else {
            return;
        };
        picker.shared.dragging.set(Some(part));
        let next = pointed(part, picker.hsv(), bounds, e.position);
        picker.commit(next, false, window, cx);
    }
}

/// A thumb's ring: white inside a dark edge, so it shows on any color.
fn thumb(id: ElementId, fill: Hsla) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .absolute()
        .size(px(THUMB))
        .rounded_full()
        .border_2()
        .border_color(gpui::white())
        .bg(fill)
        .shadow(vec![gpui::BoxShadow {
            color: gpui::black().opacity(0.45),
            offset: gpui::point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(1.),
            inset: false,
        }])
}

/// The saturation/brightness area: a two-dimensional slider (one WAI-ARIA slider whose
/// value text names both).
fn area(parts: &Parts, picker: &Picker, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let theme = current(window, cx);
    let t = theme.tokens();
    let rem = window.rem_size();
    let i18n = i18n(cx);
    let hsv = picker.hsv();
    let radius = t.radius.inner;
    let thumb_id = parts.key("area-thumb");
    let focus = control_focus(&thumb_id, window, cx);
    let percent = |v: f32| i18n.percent(f64::from((v * 100.).round()));
    let value_text = i18n.format(
        "@astryx.colorPicker.areaValue",
        &[
            ("saturation", percent(hsv.s).into()),
            ("brightness", percent(hsv.v).into()),
        ],
    );
    let mut knob = thumb(thumb_id, hsv.to_rgb().to_hsla())
        .track_focus(&focus)
        .left(relative(hsv.s))
        .top(relative(1. - hsv.v))
        .ml(px(-THUMB / 2.))
        .mt(px(-THUMB / 2.))
        .debug_selector({
            let name = parts.selector("area-thumb");
            move || name.to_string()
        })
        .role(Role::Slider)
        .aria_label(i18n.t("@astryx.colorPicker.area"))
        .aria_disabled(picker.disabled)
        .aria_numeric_value(f64::from((hsv.s * 100.).round()))
        .aria_min_numeric_value(0.)
        .aria_max_numeric_value(100.)
        .aria_numeric_value_step(1.)
        .aria_value(value_text);
    if !picker.disabled {
        let keys = picker.clone();
        knob = knob.on_key_down(move |event, window, cx| {
            let m = &event.keystroke.modifiers;
            if m.control || m.alt || m.platform {
                return;
            }
            let hsv = keys.hsv();
            let Some((s, v)) = area_key(hsv.s, hsv.v, &event.keystroke.key, m.shift) else {
                return;
            };
            cx.stop_propagation();
            keys.commit(Hsv::new(hsv.h, s, v), true, window, cx);
        });
    }
    if is_focus_visible(&focus, window) {
        knob = knob.child(focus_ring(t, px(THUMB / 2.), rem));
    }
    let clear = |color: Hsla| color.opacity(0.);
    div()
        .id(parts.key("area"))
        .debug_selector({
            let name = parts.selector("area");
            move || name.to_string()
        })
        .relative()
        .w_full()
        .h(px(AREA_HEIGHT))
        .rounded(radius)
        .bg(hsv.pure_hue().to_hsla())
        .when(!picker.disabled, |el| el.cursor_crosshair())
        .on_mouse_down(MouseButton::Left, press_listener(Part::Area, picker))
        .child(
            div()
                .absolute()
                .size_full()
                .rounded(radius)
                .bg(linear_gradient(
                    90.,
                    linear_color_stop(gpui::white(), 0.),
                    linear_color_stop(clear(gpui::white()), 1.),
                ))
                .aria_hidden(true),
        )
        .child(
            div()
                .absolute()
                .size_full()
                .rounded(radius)
                .border_1()
                .border_color(t.color.border)
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(clear(gpui::black()), 0.),
                    linear_color_stop(gpui::black(), 1.),
                ))
                .aria_hidden(true),
        )
        .child(drag_probe(Part::Area, picker))
        .child(knob)
}

/// The hue slider: a WAI-ARIA slider from 0 to 359 degrees over a rainbow track.
fn hue_slider(
    parts: &Parts,
    picker: &Picker,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let theme = current(window, cx);
    let t = theme.tokens();
    let rem = window.rem_size();
    let i18n = i18n(cx);
    let hsv = picker.hsv();
    let thumb_id = parts.key("hue-thumb");
    let focus = control_focus(&thumb_id, window, cx);
    let degrees = hsv.h.round();
    let mut knob = thumb(thumb_id, hsv.pure_hue().to_hsla())
        .track_focus(&focus)
        .top_0()
        .left(relative(hsv.h / 360.))
        .ml(px(-THUMB / 2.))
        .debug_selector({
            let name = parts.selector("hue-thumb");
            move || name.to_string()
        })
        .role(Role::Slider)
        .aria_label(i18n.t("@astryx.colorPicker.hue"))
        .aria_disabled(picker.disabled)
        .aria_numeric_value(f64::from(degrees))
        .aria_min_numeric_value(0.)
        .aria_max_numeric_value(359.)
        .aria_numeric_value_step(1.)
        .aria_value(i18n.format(
            "@astryx.colorPicker.hueValue",
            &[("degrees", i18n.number(f64::from(degrees)).into())],
        ));
    if !picker.disabled {
        let keys = picker.clone();
        knob = knob.on_key_down(move |event, window, cx| {
            let m = &event.keystroke.modifiers;
            if m.control || m.alt || m.platform {
                return;
            }
            let hsv = keys.hsv();
            let Some(h) = hue_key(hsv.h, &event.keystroke.key, m.shift) else {
                return;
            };
            cx.stop_propagation();
            keys.commit(Hsv::new(h, hsv.s, hsv.v), true, window, cx);
        });
    }
    if is_focus_visible(&focus, window) {
        knob = knob.child(focus_ring(t, px(THUMB / 2.), rem));
    }
    // Red, yellow, green, cyan, blue, magenta and back to red.
    let stops = [
        0x_ff0000, 0x_ffff00, 0x_00ff00, 0x_00ffff, 0x_0000ff, 0x_ff00ff, 0x_ff0000,
    ]
    .map(|rgb| RgbColor::from_u32(rgb).to_hsla());
    let segments = stops.windows(2).enumerate().map(|(i, pair)| {
        let last = i == stops.len() - 2;
        div()
            .flex_1()
            .h_full()
            .when(i == 0, |el| el.rounded_l_full())
            .when(last, |el| el.rounded_r_full())
            .bg(linear_gradient(
                90.,
                linear_color_stop(pair[0], 0.),
                linear_color_stop(pair[1], 1.),
            ))
    });
    let half = px(THUMB / 2.);
    div()
        .id(parts.key("hue"))
        .debug_selector({
            let name = parts.selector("hue");
            move || name.to_string()
        })
        .relative()
        .w_full()
        .h(px(THUMB))
        .when(!picker.disabled, |el| el.cursor_pointer())
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px((THUMB - HUE_TRACK) / 2.))
                .h(px(HUE_TRACK))
                .flex()
                .rounded_full()
                .border_1()
                .border_color(t.color.border)
                .children(segments)
                .aria_hidden(true),
        )
        .child(
            div()
                .id(parts.key("hue-travel"))
                .absolute()
                .top_0()
                .bottom_0()
                .left(half)
                .right(half)
                .on_mouse_down(MouseButton::Left, press_listener(Part::Hue, picker))
                .child(drag_probe(Part::Hue, picker))
                .child(knob),
        )
}

/// The preview swatch and the hex field, which picks the color once its text reads as one.
fn hex_row(
    parts: &Parts,
    picker: &Picker,
    color: RgbColor,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let theme = current(window, cx);
    let t = theme.tokens();
    let i18n = i18n(cx);
    let draft = picker.shared.hex_draft.borrow().clone();
    let text: SharedString = draft.clone().unwrap_or_else(|| color.to_hex().into());
    let invalid = draft
        .as_ref()
        .is_some_and(|d| RgbColor::parse_hex(d).is_none());
    let typing = picker.clone();
    let blur = picker.clone();
    let enter = picker.clone();
    let mut field = TextInput::new(parts.key("hex"), i18n.t("@astryx.colorPicker.hex"), text)
        .label_hidden(true)
        .size(ElementSize::Sm)
        .placeholder("#rrggbb")
        .disabled(picker.disabled)
        .on_change(move |text, window, cx| {
            // Six digits pick at once; three wait for Enter or leaving the field, since
            // they may be the start of six.
            let digits = text.trim().trim_start_matches('#').len();
            match RgbColor::parse_hex(&text) {
                Some(rgb) if digits == 6 => {
                    typing.pick(rgb, true, window, cx);
                    *typing.shared.hex_draft.borrow_mut() = Some(text);
                }
                _ => *typing.shared.hex_draft.borrow_mut() = Some(text),
            }
            window.refresh();
        })
        .on_enter(move |window, cx| settle_hex(&enter, window, cx))
        .on_blur(move |window, cx| settle_hex(&blur, window, cx));
    if invalid {
        field = field.status(InputStatus::error(i18n.t("@astryx.colorPicker.hexInvalid")));
    }
    div()
        .flex()
        .items_start()
        .gap(t.spacing.s2)
        .child(
            div()
                .flex_none()
                .size(px(32.))
                .rounded(t.radius.inner)
                .border_1()
                .border_color(t.color.border_emphasized)
                .bg(color.to_hsla())
                .aria_hidden(true),
        )
        .child(
            div()
                .debug_selector({
                    let name = parts.selector("hex");
                    move || name.to_string()
                })
                .flex_1()
                .min_w_0()
                .child(field),
        )
}

/// Ends the hex field's edit: a color it reads as is picked and the text tidied; text that
/// isn't one stays, marked invalid.
fn settle_hex(picker: &Picker, window: &mut Window, cx: &mut App) {
    let draft = picker.shared.hex_draft.borrow().clone();
    let Some(draft) = draft else {
        return;
    };
    if let Some(rgb) = RgbColor::parse_hex(&draft) {
        picker.shared.hex_draft.borrow_mut().take();
        if picker.shared.synced.get() != Some(rgb) {
            picker.pick(rgb, true, window, cx);
        }
    }
    window.refresh();
}

/// The preset swatches: a WAI-ARIA grid with one tab stop; the arrows, Home and End move
/// between swatches and Enter, Space or a press picks one.
fn swatch_grid(
    parts: &Parts,
    picker: &Picker,
    color: RgbColor,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let theme = current(window, cx);
    let t = theme.tokens();
    let rem = window.rem_size();
    let rtl = use_direction(cx).is_rtl();
    let swatches = parts.swatches.clone();
    let count = swatches.len();
    let list = ListFocus::new(&parts.key("swatches"), count, ListKeys::both(), window, cx);
    let selected = swatches.iter().position(|s| s.color == color);
    let tab_stop = list.tab_stop(selected, window);
    let keys = list.clone();
    let rows = count.div_ceil(SWATCH_COLUMNS);
    let grid = div()
        .id(parts.key("swatches"))
        .debug_selector({
            let name = parts.selector("swatches");
            move || name.to_string()
        })
        .flex()
        .flex_col()
        .gap(px(8.))
        .role(Role::Grid)
        .aria_label(parts.swatches_label.clone())
        .aria_row_count(rows)
        .aria_column_count(SWATCH_COLUMNS.min(count))
        .on_key_down(move |event, window, cx| {
            let m = &event.keystroke.modifiers;
            if m.alt || m.platform || m.shift {
                return;
            }
            let Some(current) = keys.focused(window) else {
                return;
            };
            let Some(next) = grid_key(
                &event.keystroke.key,
                m.control,
                current,
                keys.len(),
                SWATCH_COLUMNS,
                rtl,
            ) else {
                return;
            };
            cx.stop_propagation();
            keys.focus(next, window, cx);
        });
    let cells: Vec<AnyElement> = swatches
        .iter()
        .enumerate()
        .map(|(i, swatch)| {
            let handle = list.item_handle(i, tab_stop);
            let on = selected == Some(i);
            let pick = picker.clone();
            let picked = swatch.color;
            let mut cell = div()
                .id(ElementId::Name(format!("{}-swatch-{i}", parts.id).into()))
                .debug_selector({
                    let name = format!("{}-swatch-{i}", parts.id);
                    move || name.clone()
                })
                .track_focus(&handle)
                .relative()
                .flex_none()
                .size(px(SWATCH))
                .rounded(t.radius.inner)
                .p(px(if on { 2. } else { 0. }))
                .when(on, |el| el.border_2().border_color(t.color.text_primary))
                .role(Role::GridCell)
                .aria_label(swatch.name())
                .aria_selected(on)
                .aria_disabled(picker.disabled)
                .aria_row_index(i / SWATCH_COLUMNS + 1)
                .aria_column_index(i % SWATCH_COLUMNS + 1)
                .child(
                    div()
                        .size_full()
                        .rounded(t.radius.inner)
                        .border_1()
                        .border_color(t.color.border)
                        .bg(swatch.color.to_hsla()),
                );
            if !picker.disabled {
                cell = cell
                    .cursor_pointer()
                    .on_click(move |_, window, cx| pick.pick(picked, true, window, cx));
            }
            if is_focus_visible(&handle, window) {
                cell = cell.child(focus_ring(t, t.radius.inner.to_pixels(rem), rem));
            }
            cell.into_any_element()
        })
        .collect();
    let mut rows_el = Vec::with_capacity(rows);
    let mut cells = cells.into_iter();
    for r in 0..rows {
        let row: Vec<AnyElement> = cells.by_ref().take(SWATCH_COLUMNS).collect();
        rows_el.push(
            div()
                .id(ElementId::Name(
                    format!("{}-swatch-row-{r}", parts.id).into(),
                ))
                .flex()
                .gap(px(8.))
                .when(rtl, |el| el.flex_row_reverse())
                .role(Role::Row)
                .aria_row_index(r + 1)
                .children(row),
        );
    }
    grid.children(rows_el)
}

// ----------------------------------------------------------------------------
// Docs

const fn p(prop: &'static str, rust: RustApi) -> PropMapping {
    PropMapping { prop, rust }
}

/// The docs entry of `ColorPicker`, a Rustryx extension with no upstream doc: its props,
/// named in Astryx's style, mapped to the Rust API, and its example.
pub const COLOR_PICKER_DOC: ComponentDoc = ComponentDoc {
    name: "ColorPicker",
    rust_type: "rustryx::components::color_picker::ColorPicker",
    props: &[
        p("label", RustApi::Argument("label")),
        p("value", RustApi::Method("value")),
        p("defaultValue", RustApi::Method("default_value")),
        p("onChange", RustApi::Method("on_change")),
        p("onChangeEnd", RustApi::Method("on_change_end")),
        p("swatches", RustApi::Method("swatches")),
        p("swatchesLabel", RustApi::Method("swatches_label")),
        p("hasHexField", RustApi::Method("hex_field")),
        p("isInline", RustApi::Method("inline")),
        p("isOpen", RustApi::Method("open")),
        p("onOpenChange", RustApi::Method("on_open_change")),
        p("placement", RustApi::Method("placement")),
        p("isDisabled", RustApi::Method("disabled")),
        p("isLabelHidden", RustApi::Method("label_hidden")),
        p("isOptional", RustApi::Method("optional")),
        p("isRequired", RustApi::Method("required")),
        p("description", RustApi::Method("description")),
        p("status", RustApi::Method("status")),
        p("labelTooltip", RustApi::Method("label_tooltip")),
        p("size", RustApi::Method("size")),
        p("width", RustApi::Method("width")),
        p("xstyle", RustApi::Trait("Styled")),
    ],
    example: include_str!("examples.rs"),
};

pub mod examples;

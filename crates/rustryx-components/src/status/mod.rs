//! Feedback and status: Spinner, Skeleton, Badge and StatusDot.
//! Upstream: `Spinner/`, `Skeleton/`, `Badge/`, `StatusDot/`.

pub mod examples;
#[cfg(test)]
mod m15_tests;

use std::f32::consts::TAU;
use std::time::Duration;

use gpui::{
    AnyElement, App, ElementId, Hsla, IntoElement, Length, ParentElement, Pixels, RenderOnce, Role,
    SharedString, StyleRefinement, Styled, Transformation, Window, div, prelude::*, px, relative,
};
use rustryx_i18n::{LogicalStyled, current as i18n};
use rustryx_primitives::system::{ContrastPreference, prefers_contrast};
use rustryx_primitives::{prefers_reduced_motion, provide};
use rustryx_theme::{ThemeStyled, Tokens, current};

use crate::doc::{ComponentDoc, PropMapping, RustApi};
use crate::icon::{IconDefaultSize, IconSize};
use crate::motion::elapsed;

// ----------------------------------------------------------------------------
// Spinner

/// Upstream `Spinner` `size`: ring diameters 10, 14, 18 and 28 px.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpinnerSize {
    /// A 10 px ring.
    Sm,
    /// A 14 px ring. The default.
    #[default]
    Md,
    /// An 18 px ring.
    Lg,
    /// A 28 px ring.
    Xl,
}

impl SpinnerSize {
    /// (diameter, stroke width) in pixels, upstream `SIZES`.
    pub fn geometry(self) -> (f32, f32) {
        match self {
            SpinnerSize::Sm => (10., 2.),
            SpinnerSize::Md => (14., 3.),
            SpinnerSize::Lg => (18., 3.),
            SpinnerSize::Xl => (28., 4.),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            SpinnerSize::Sm => "sm",
            SpinnerSize::Md => "md",
            SpinnerSize::Lg => "lg",
            SpinnerSize::Xl => "xl",
        }
    }
}

/// Upstream `shade`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpinnerShade {
    /// The accent arc on the track color. The default.
    #[default]
    Default,
    /// Light, for dark media.
    OnMedia,
    /// A quieter arc, for a spinner beside secondary content.
    Subtle,
    /// The surrounding text color.
    Inherit,
}

impl SpinnerShade {
    fn as_str(self) -> &'static str {
        match self {
            SpinnerShade::Default => "default",
            SpinnerShade::OnMedia => "onMedia",
            SpinnerShade::Subtle => "subtle",
            SpinnerShade::Inherit => "inherit",
        }
    }

    /// (arc color, track color, track opacity) for a shade. The track's opacity is
    /// upstream's `stroke-opacity` (`TRACK_OPACITY`), a property rather than part of
    /// the color, so forced colors keep it while they replace the color.
    fn colors(self, t: &Tokens, inherited: Hsla) -> (Hsla, Hsla, f32) {
        match self {
            SpinnerShade::Default => (t.color.accent, t.color.track, 1.),
            SpinnerShade::Subtle => (t.color.text_secondary, t.color.track, 1.),
            SpinnerShade::OnMedia => (t.color.on_dark, t.color.on_dark, 77. / 255.),
            SpinnerShade::Inherit => (inherited, inherited, 0.3),
        }
    }
}

/// The share of the ring the arc covers, upstream `ARC_FRACTION`.
const ARC_FRACTION: f32 = 0.375;

/// A loading indicator for work of unknown length, upstream `Spinner`.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct Spinner {
    size: SpinnerSize,
    shade: SpinnerShade,
    label: Option<SharedString>,
    aria_label: Option<SharedString>,
    /// Upstream `aria-hidden`: no accessibility node, for a spinner that only
    /// echoes a busy state its control already reports.
    decorative: bool,
    /// The ring holds still (see [`Spinner::paused`]).
    paused: bool,
    id: ElementId,
    style: StyleRefinement,
}

impl Spinner {
    /// A spinner; `id` names it in the accessibility tree.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Spinner {
            size: SpinnerSize::Md,
            shade: SpinnerShade::Default,
            label: None,
            aria_label: None,
            decorative: false,
            paused: false,
            id: id.into(),
            style: StyleRefinement::default(),
        }
    }

    rustryx_primitives::setters! {
        /// Upstream `size`.
        size: SpinnerSize,
        /// Upstream `shade`.
        shade: SpinnerShade,
        /// Upstream `label`: visible text below the ring, also its accessible name.
        ?label: SharedString,
        /// Upstream `aria-label`: the accessible name. Defaults to the label, else "Loading".
        ?aria_label: SharedString,
    }

    /// Upstream `aria-hidden`: no accessibility node, for a spinner that only echoes
    /// a busy state shown some other way.
    pub fn decorative(mut self) -> Self {
        self.decorative = true;
        self
    }

    /// Holds the ring still, for a spinner kept in the layout while hidden (Schedule keeps
    /// its loading spinner at opacity 0 between loads, as upstream does). A turning ring
    /// redraws the whole window on every frame, where CSS turns a hidden one for free.
    pub fn paused(mut self, paused: bool) -> Self {
        self.paused = paused;
        self
    }
}

impl Styled for Spinner {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// A number as SVG markup writes it.
fn svg_number(value: f32) -> String {
    format!("{:.4}", value)
}

/// The ring's two shapes as SVG documents `frame` pixels square: the full track, and
/// the arc from 12 o'clock clockwise over [`ARC_FRACTION`] of the ring with round caps
/// (upstream's two circles, the rotor's `strokeDasharray` drawn as a path).
pub(crate) fn ring_svgs(diameter: f32, stroke: f32) -> (Vec<u8>, Vec<u8>) {
    let frame = diameter + stroke * 2.;
    let (c, r) = (frame / 2., diameter / 2.);
    let open = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{f}" height="{f}" viewBox="0 0 {f} {f}">"#,
        f = svg_number(frame)
    );
    let track = format!(
        r##"{open}<circle cx="{c}" cy="{c}" r="{r}" fill="none" stroke="#000" stroke-width="{s}"/></svg>"##,
        c = svg_number(c),
        r = svg_number(r),
        s = svg_number(stroke),
    );
    let sweep = TAU * ARC_FRACTION;
    let arc = format!(
        r##"{open}<path d="M {c} {top} A {r} {r} 0 0 1 {x} {y}" fill="none" stroke="#000" stroke-width="{s}" stroke-linecap="round"/></svg>"##,
        c = svg_number(c),
        top = svg_number(c - r),
        r = svg_number(r),
        x = svg_number(c + r * sweep.sin()),
        y = svg_number(c - r * sweep.cos()),
        s = svg_number(stroke),
    );
    (track.into_bytes(), arc.into_bytes())
}

/// How the rotor turns this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Turn {
    /// One turn per period, on GPUI's scene animation: the window turns the arc before
    /// each present, phase-locked to the app's shared clock (as upstream pins every
    /// rotor to the document timeline), without rendering the view again.
    Scene(Duration),
    /// Held at an angle: paused, or turned by re-rendering (reduced motion, where GPUI's
    /// own animations hold still but upstream still turns the ring, slowly).
    At(f32),
}

impl RenderOnce for Spinner {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = current(window, cx);
        let t = theme.tokens();
        let (diameter, stroke) = self.size.geometry();
        let frame = diameter + stroke * 2.;
        let (arc, track, track_opacity) = self.shade.colors(t, window.text_style().color);
        // One turn per `--duration-slow-min`; 3 s under reduced motion, which slows the
        // ring but never stops it (a still ring reads as broken).
        let reduced = prefers_reduced_motion(cx);
        let period = if reduced {
            Duration::from_secs(3)
        } else {
            t.duration.slow_min
        };
        let angle_now = |cx: &mut App| {
            let turns = elapsed(cx).as_secs_f32() / period.as_secs_f32().max(0.001);
            turns.fract() * TAU
        };
        let turn = if self.paused {
            Turn::At(angle_now(cx))
        } else if reduced || cx.reduce_motion() {
            // GPUI holds its scene animations still under reduced motion.
            window.request_animation_frame();
            Turn::At(angle_now(cx))
        } else {
            Turn::Scene(period)
        };

        // A theme's `spinner` indicator replaces the ring (Indicator FR7).
        let ring = match crate::indicator::theme_indicator(crate::indicator::SPINNER, cx) {
            Some(draw) => div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(frame))
                .child(draw(
                    crate::indicator::IndicatorRequest {
                        state: "busy",
                        size: px(frame),
                        ..crate::indicator::IndicatorRequest::default()
                    },
                    window,
                    cx,
                ))
                .into_any_element(),
            None => {
                let (track_svg, arc_svg) = ring_svgs(diameter, stroke);
                let rotor = gpui::svg().data(&arc_svg).size_full().text_color(arc);
                let rotor = match turn {
                    Turn::Scene(period) => rotor.with_timed_transformation(
                        gpui::TimedTransformation::rotation(period, Transformation::default()),
                    ),
                    Turn::At(angle) => {
                        rotor.with_transformation(Transformation::rotate(gpui::radians(angle)))
                    }
                };
                div()
                    .relative()
                    .flex_none()
                    .size(px(frame))
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .opacity(track_opacity)
                            .child(gpui::svg().data(&track_svg).size_full().text_color(track)),
                    )
                    .child(div().absolute().inset_0().child(rotor))
                    .into_any_element()
            }
        };
        let name = self
            .aria_label
            .clone()
            .or_else(|| self.label.clone())
            .unwrap_or_else(|| i18n(cx).t("@astryx.spinner.loading"));
        let mut el = div().flex().flex_col().items_center().gap(t.spacing.s2);
        theme.refine(
            el.style(),
            "spinner",
            &[("size", self.size.as_str()), ("shade", self.shade.as_str())],
            None,
        );
        el.style().refine(&self.style);
        let el = el.id(self.id);
        // Upstream `aria-hidden`: no node, and its label's text reads nowhere either.
        let el = if self.decorative {
            el.aria_hidden(true)
        } else {
            el.role(Role::ProgressIndicator).aria_label(name)
        };
        el.child(ring).children(self.label.map(|label| {
            div()
                .text_style(&t.text.supporting)
                .text_color(t.color.text_secondary)
                .child(label)
        }))
    }
}

/// A forced-colors fill as an element's first child: an absolute layer `radius`-rounded
/// under the element's content, painting `color` while forced colors are on (`None`
/// otherwise; the element must be `relative`). Fork patch R25 paints an element's own
/// forced background (`forced_bg`) over its canvas children too, and pressables carry
/// canvas probes, so a fill a forced-colors rule writes on one goes in this layer.
pub(crate) fn forced_fill(
    color: gpui::SystemColor,
    radius: impl Into<gpui::AbsoluteLength>,
    cx: &App,
) -> Option<AnyElement> {
    rustryx_primitives::forced_colors(cx)?;
    let radius: gpui::AbsoluteLength = radius.into();
    Some(
        div()
            .absolute()
            .inset_0()
            .rounded(radius)
            .forced_color_adjust_none()
            .forced_bg(color)
            .into_any_element(),
    )
}

// ----------------------------------------------------------------------------
// Skeleton

/// Upstream `Skeleton` `radius`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkeletonRadius {
    /// Square corners.
    None,
    /// The `--radius-none` token.
    R0,
    /// The inner radius token.
    R1,
    /// The element radius token.
    R2,
    /// The container radius token.
    R3,
    /// The container radius token (the scale's largest step).
    R4,
    /// Fully rounded: a pill, or a circle when square.
    Rounded,
}

impl SkeletonRadius {
    fn token(self, t: &Tokens) -> gpui::AbsoluteLength {
        match self {
            SkeletonRadius::None => px(0.).into(),
            SkeletonRadius::R0 => t.radius.none,
            SkeletonRadius::R1 => t.radius.inner,
            SkeletonRadius::R2 => t.radius.element,
            SkeletonRadius::R3 | SkeletonRadius::R4 => t.radius.container,
            SkeletonRadius::Rounded => t.radius.full,
        }
    }
}

/// Upstream `DELAY_TIME` and `STAGGER_TIME`.
const SKELETON_DELAY: Duration = Duration::from_millis(1000);
const SKELETON_STAGGER: Duration = Duration::from_millis(100);

/// The skeleton's opacity `since` its animation began (after its delay):
/// ten steps from 0.25 to 0.925 and back, upstream `skeletonFade` run
/// `alternate`.
pub fn skeleton_opacity(since: Option<Duration>, period: Duration) -> f32 {
    let Some(since) = since else {
        return 0.25;
    };
    let cycle = since.as_secs_f32() / period.as_secs_f32().max(0.001);
    let forward = (cycle as u64).is_multiple_of(2);
    let progress = if forward {
        cycle.fract()
    } else {
        1. - cycle.fract()
    };
    let step = ((progress * 10.).floor() as u32).min(9);
    0.25 + 0.075 * step as f32
}

/// The placeholder's fill: `--color-skeleton`, mixed 30% toward the primary text color
/// under `prefers-contrast: more` so it stands out from the surface (upstream
/// `color-mix(in srgb, var(--color-skeleton), var(--color-text-primary) 30%)`).
fn skeleton_fill(t: &Tokens, contrast: ContrastPreference) -> Hsla {
    if contrast == ContrastPreference::More {
        rustryx_theme::color::mix_srgb(t.color.skeleton, t.color.text_primary, 0.3)
    } else {
        t.color.skeleton
    }
}

/// A pulsing placeholder in the shape of content that is loading, upstream
/// `Skeleton`.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct Skeleton {
    width: Length,
    height: Length,
    radius: SkeletonRadius,
    index: u32,
    style: StyleRefinement,
}

impl Skeleton {
    /// A skeleton that fills its container, with the default radius.
    pub fn new() -> Self {
        Skeleton {
            width: relative(1.).into(),
            height: relative(1.).into(),
            radius: SkeletonRadius::R3,
            index: 0,
            style: StyleRefinement::default(),
        }
    }

    rustryx_primitives::setters! {
        /// Upstream `width`. Defaults to the full width.
        width: Length,
        /// Upstream `height`. Defaults to the full height.
        height: Length,
        /// Upstream `radius`.
        radius: SkeletonRadius,
    }

    /// Upstream `index`: staggers its pulse after others.
    pub fn index(mut self, index: u32) -> Self {
        self.index = index;
        self
    }
}

impl Default for Skeleton {
    fn default() -> Self {
        Self::new()
    }
}

impl Styled for Skeleton {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Skeleton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = current(window, cx);
        let t = theme.tokens();
        // Forced colors strip the painted fill: GrayText survives forcing, at full opacity
        // so the static placeholder reads (the pulse still runs when motion is allowed,
        // its keyframes winning over the resting opacity as a CSS animation does).
        let forced = rustryx_primitives::forced_colors(cx).is_some();
        let rest = if forced { 1. } else { 0.25 };
        let opacity = if prefers_reduced_motion(cx) {
            rest
        } else {
            let delay = SKELETON_DELAY + SKELETON_STAGGER * self.index;
            let since = elapsed(cx).checked_sub(delay);
            window.request_animation_frame();
            since.map_or(rest, |since| {
                skeleton_opacity(Some(since), t.duration.medium_max)
            })
        };
        // Upstream's `aria-hidden` placeholder: the region conveys the busy state.
        let mut el = div()
            .aria_hidden(true)
            .w(self.width)
            .h(self.height)
            .bg(skeleton_fill(t, prefers_contrast(cx)))
            .forced_bg(gpui::SystemColor::GrayText)
            .rounded(self.radius.token(t))
            .opacity(opacity);
        theme.refine(el.style(), "skeleton", &[], None);
        el.style().refine(&self.style);
        el
    }
}

// ----------------------------------------------------------------------------
// Badge

/// Upstream `Badge` `variant`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BadgeVariant {
    /// The neutral fill. The default.
    #[default]
    Neutral,
    /// The info status colors.
    Info,
    /// The success status colors.
    Success,
    /// The warning status colors.
    Warning,
    /// The error status colors.
    Error,
    /// The blue hue.
    Blue,
    /// The cyan hue.
    Cyan,
    /// The green hue.
    Green,
    /// The orange hue.
    Orange,
    /// The pink hue.
    Pink,
    /// The purple hue.
    Purple,
    /// The red hue.
    Red,
    /// The teal hue.
    Teal,
    /// The yellow hue.
    Yellow,
}

impl BadgeVariant {
    /// (background, text) colors.
    pub fn colors(self, t: &Tokens) -> (Hsla, Hsla) {
        let c = &t.color;
        match self {
            BadgeVariant::Neutral => (c.neutral, c.text_primary),
            BadgeVariant::Info => (c.info, c.on_info),
            BadgeVariant::Success => (c.success, c.on_success),
            BadgeVariant::Warning => (c.warning, c.on_warning),
            BadgeVariant::Error => (c.error, c.on_error),
            BadgeVariant::Blue => (c.background_blue, c.text_blue),
            BadgeVariant::Cyan => (c.background_cyan, c.text_cyan),
            BadgeVariant::Green => (c.background_green, c.text_green),
            BadgeVariant::Orange => (c.background_orange, c.text_orange),
            BadgeVariant::Pink => (c.background_pink, c.text_pink),
            BadgeVariant::Purple => (c.background_purple, c.text_purple),
            BadgeVariant::Red => (c.background_red, c.text_red),
            BadgeVariant::Teal => (c.background_teal, c.text_teal),
            BadgeVariant::Yellow => (c.background_yellow, c.text_yellow),
        }
    }

    /// The upstream name of the variant, such as `neutral` or `info`.
    pub fn as_str(self) -> &'static str {
        match self {
            BadgeVariant::Neutral => "neutral",
            BadgeVariant::Info => "info",
            BadgeVariant::Success => "success",
            BadgeVariant::Warning => "warning",
            BadgeVariant::Error => "error",
            BadgeVariant::Blue => "blue",
            BadgeVariant::Cyan => "cyan",
            BadgeVariant::Green => "green",
            BadgeVariant::Orange => "orange",
            BadgeVariant::Pink => "pink",
            BadgeVariant::Purple => "purple",
            BadgeVariant::Red => "red",
            BadgeVariant::Teal => "teal",
            BadgeVariant::Yellow => "yellow",
        }
    }
}

/// A status or category tag, upstream `Badge`.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct Badge {
    label: SharedString,
    variant: BadgeVariant,
    icon: Option<AnyElement>,
    style: StyleRefinement,
}

impl Badge {
    /// Upstream `label`.
    pub fn new(label: impl Into<SharedString>) -> Self {
        Badge {
            label: label.into(),
            variant: BadgeVariant::Neutral,
            icon: None,
            style: StyleRefinement::default(),
        }
    }

    rustryx_primitives::setters! {
        /// Upstream `variant`.
        variant: BadgeVariant,
    }

    /// Upstream `icon`: a leading icon, sized for the badge.
    pub fn icon(mut self, icon: impl IntoElement) -> Self {
        self.icon = Some(icon.into_any_element());
        self
    }
}

impl Styled for Badge {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Badge {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let dir = rustryx_i18n::use_direction(cx);
        let theme = current(window, cx);
        let t = theme.tokens();
        let (mut bg, mut fg) = self.variant.colors(t);
        // Inside a solid Button a neutral badge inverts the button's pair, so
        // it keeps the fill's contrast (upstream Button FR2).
        if self.variant == BadgeVariant::Neutral
            && let Some(fill) = rustryx_primitives::use_context::<crate::button::ButtonFill>(cx)
        {
            (bg, fg) = (fill.on_fill, fill.fill);
        }
        let mut el = div()
            .flex_row_logical(dir)
            .inline_flex()
            .flex_none()
            .items_center()
            .gap(t.spacing.s1)
            .h(t.spacing.s5)
            .px(t.spacing.s2)
            .rounded(t.radius.full)
            .bg(bg)
            .text_color(fg)
            .text_style(&t.text.supporting)
            .font_weight(t.font.weight.medium)
            .max_w_full()
            .min_w_0();
        theme.refine(
            el.style(),
            "badge",
            &[("variant", self.variant.as_str())],
            None,
        );
        el.style().refine(&self.style);
        // Forced colors replace a status fill with Canvas; a CanvasText boundary keeps
        // its shape (upstream's status variants, architecture:theme-tokens INV11).
        let edge = matches!(
            self.variant,
            BadgeVariant::Info
                | BadgeVariant::Success
                | BadgeVariant::Warning
                | BadgeVariant::Error
        )
        .then(|| crate::focus::forced_edge(cx))
        .flatten()
        .map(|ring| {
            let mut ring = ring;
            ring.style().corner_radii = el.style().corner_radii.clone();
            ring
        });
        el.relative()
            .children(
                self.icon
                    .map(|icon| provide(IconDefaultSize(IconSize::Xsm), icon)),
            )
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(self.label),
            )
            .children(edge)
    }
}

// ----------------------------------------------------------------------------
// StatusDot

/// Upstream `StatusDot` `variant`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusDotVariant {
    /// The success color.
    Success,
    /// The warning color.
    Warning,
    /// The error color.
    Error,
    /// The accent color.
    Accent,
    /// The neutral color, for a state that carries no status.
    Neutral,
}

impl StatusDotVariant {
    fn colors(self, t: &Tokens) -> (Hsla, Hsla) {
        let c = &t.color;
        match self {
            StatusDotVariant::Success => (c.icon_success, c.background_surface),
            StatusDotVariant::Warning => (c.icon_warning, c.background_surface),
            StatusDotVariant::Error => (c.icon_error, c.background_surface),
            StatusDotVariant::Accent => (c.accent, c.on_accent),
            StatusDotVariant::Neutral => (c.icon_secondary, c.background_surface),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            StatusDotVariant::Success => "success",
            StatusDotVariant::Warning => "warning",
            StatusDotVariant::Error => "error",
            StatusDotVariant::Accent => "accent",
            StatusDotVariant::Neutral => "neutral",
        }
    }
}

/// Upstream `DOT_SIZE`.
const DOT_SIZE: Pixels = px(8.);

/// A small colored dot for a status, upstream `StatusDot`.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct StatusDot {
    variant: StatusDotVariant,
    label: SharedString,
    pulsing: bool,
    tooltip: Option<SharedString>,
    icon: Option<AnyElement>,
    id: ElementId,
    style: StyleRefinement,
}

impl StatusDot {
    /// Upstream `variant` and `label` (the accessible name).
    pub fn new(
        id: impl Into<ElementId>,
        variant: StatusDotVariant,
        label: impl Into<SharedString>,
    ) -> Self {
        StatusDot {
            variant,
            label: label.into(),
            pulsing: false,
            tooltip: None,
            icon: None,
            id: id.into(),
            style: StyleRefinement::default(),
        }
    }

    rustryx_primitives::setters! {
        /// Upstream `isPulsing`: a slow pulse, off under reduced motion.
        !pulsing,
        /// Upstream `tooltip`: shown on hover and keyboard focus.
        ?tooltip: SharedString,
    }

    /// Upstream `icon`: a mark drawn in the dot.
    pub fn icon(mut self, icon: impl IntoElement) -> Self {
        self.icon = Some(icon.into_any_element());
        self
    }
}

impl Styled for StatusDot {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// The dot's fill as an SVG document [`DOT_SIZE`] square.
const DOT_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8" viewBox="0 0 8 8"><circle cx="4" cy="4" r="4" fill="#000"/></svg>"##;

/// The forced-colors boundary as an SVG document: a 1px ring just inside the dot's edge
/// (upstream's `outline: 1px solid CanvasText` at `outline-offset: -1px`).
const DOT_EDGE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8" viewBox="0 0 8 8"><circle cx="4" cy="4" r="3.5" fill="none" stroke="#000" stroke-width="1"/></svg>"##;

/// CSS's `ease-in-out`, `cubic-bezier(0.42, 0, 0.58, 1)` (fork patch R33).
const CSS_EASE_IN_OUT: gpui::Easing = gpui::Easing::CubicBezier(0.42, 0., 0.58, 1.);

/// Upstream `pulseKeyframes`: opacity 1, 0.5 and back to 1 over 2 s, each half eased with
/// CSS's `ease-in-out`, as a scene animation.
fn dot_pulse() -> gpui::TimedTransformation {
    gpui::TimedTransformation::new(Duration::from_secs(2))
        .from(Transformation::alpha(1.))
        .to(Transformation::alpha(0.5))
        .alternate()
        .with_alpha_easing(CSS_EASE_IN_OUT)
}

/// The status variants whose fill forced colors replace with Canvas, which keep a
/// CanvasText boundary there (architecture:theme-tokens INV11).
fn dot_has_forced_edge(variant: StatusDotVariant) -> bool {
    matches!(
        variant,
        StatusDotVariant::Success | StatusDotVariant::Warning | StatusDotVariant::Error
    )
}

impl RenderOnce for StatusDot {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = current(window, cx);
        let t = theme.tokens();
        let (bg, ink) = self.variant.colors(t);
        let forced = rustryx_primitives::forced_colors(cx).cloned();
        let edge = dot_has_forced_edge(self.variant);
        let pulses = self.pulsing && !prefers_reduced_motion(cx) && !cx.reduce_motion();
        // A pulsing dot without an icon pulses as a scene animation, so the window is not
        // rendered again on every frame; with an icon the whole dot fades by re-rendering.
        let scene_pulse = pulses && self.icon.is_none();
        let opacity = if pulses && !scene_pulse {
            window.request_animation_frame();
            // 1 → 0.5 → 1 over 2 s.
            let phase = (elapsed(cx).as_secs_f32() / 2.).fract();
            1. - 0.5 * (1. - (phase * 2. - 1.).abs())
        } else {
            1.
        };
        let mut el = div()
            .relative()
            .inline_flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(DOT_SIZE)
            .rounded_full()
            .bg(bg)
            .text_color(ink)
            .opacity(opacity);
        theme.refine(
            el.style(),
            "status-dot",
            &[("variant", self.variant.as_str())],
            None,
        );
        el.style().refine(&self.style);
        let mut layers: Vec<AnyElement> = Vec::new();
        if scene_pulse {
            // The plate moves into an SVG the scene fades; forced colors paint it as they
            // paint the plate (Canvas with the fill's alpha) and keep the boundary in it.
            let fill = el
                .style()
                .background
                .take()
                .and_then(|fill| match fill {
                    gpui::Fill::Color(background) => background.as_solid(),
                })
                .unwrap_or(bg);
            let layer = |data: &'static [u8], color: Hsla| {
                div()
                    .absolute()
                    .inset_0()
                    .forced_color_adjust_none()
                    .child(
                        gpui::svg()
                            .data(data)
                            .size_full()
                            .text_color(color)
                            .with_timed_transformation(dot_pulse()),
                    )
                    .into_any_element()
            };
            match &forced {
                Some(colors) => {
                    layers.push(layer(DOT_SVG, colors.forced_background(fill)));
                    if edge {
                        layers.push(layer(DOT_EDGE_SVG, colors.canvas_text));
                    }
                }
                None => layers.push(layer(DOT_SVG, fill)),
            }
        } else if edge && let Some(ring) = crate::focus::forced_edge(cx) {
            layers.push(ring.rounded_full().into_any_element());
        }
        let id = self.id.clone();
        let el = el
            .id(self.id)
            .role(Role::Image)
            .aria_label(self.label)
            .children(layers)
            .children(
                self.icon
                    .map(|icon| provide(IconDefaultSize(IconSize::Xsm), icon)),
            );
        crate::overlay::with_tooltip(&id, self.tooltip, false, el)
    }
}

// ----------------------------------------------------------------------------
// Docs

const fn p(prop: &'static str, rust: RustApi) -> PropMapping {
    PropMapping { prop, rust }
}

/// The docs entry of `Spinner`: its upstream props mapped to the Rust API, and its example.
pub const SPINNER_DOC: ComponentDoc = ComponentDoc {
    name: "Spinner",
    rust_type: "rustryx::components::status::Spinner",
    props: &[
        p("size", RustApi::Method("size")),
        p("shade", RustApi::Method("shade")),
        p("label", RustApi::Method("label")),
        p("aria-label", RustApi::Method("aria_label")),
        p("xstyle", RustApi::Trait("Styled")),
    ],
    example: include_str!("examples.rs"),
};

/// The docs entry of `Skeleton`: its upstream props mapped to the Rust API, and its example.
pub const SKELETON_DOC: ComponentDoc = ComponentDoc {
    name: "Skeleton",
    rust_type: "rustryx::components::status::Skeleton",
    props: &[
        p("width", RustApi::Method("width")),
        p("height", RustApi::Method("height")),
        p("radius", RustApi::Method("radius")),
        p("index", RustApi::Method("index")),
    ],
    example: include_str!("examples.rs"),
};

/// The docs entry of `Badge`: its upstream props mapped to the Rust API, and its example.
pub const BADGE_DOC: ComponentDoc = ComponentDoc {
    name: "Badge",
    rust_type: "rustryx::components::status::Badge",
    props: &[
        p("variant", RustApi::Method("variant")),
        p("label", RustApi::Argument("label")),
        p("icon", RustApi::Method("icon")),
    ],
    example: include_str!("examples.rs"),
};

/// The docs entry of `StatusDot`: its upstream props mapped to the Rust API, and its example.
pub const STATUS_DOT_DOC: ComponentDoc = ComponentDoc {
    name: "StatusDot",
    rust_type: "rustryx::components::status::StatusDot",
    props: &[
        p("variant", RustApi::Argument("variant")),
        p("label", RustApi::Argument("label")),
        p("isPulsing", RustApi::Method("pulsing")),
        p("tooltip", RustApi::Method("tooltip")),
        p("icon", RustApi::Method("icon")),
        p("xstyle", RustApi::Trait("Styled")),
    ],
    example: include_str!("examples.rs"),
};

#[cfg(test)]
mod tests {
    use super::*;

    // Upstream's `animationTimingFunction: 'ease-in-out'` is CSS's cubic Bézier, not
    // GPUI's quadratic ease: a quarter of the way through a leg, CSS's curve has the
    // opacity 0.129 of the way down, GPUI's quadratic one 0.125.
    #[test]
    fn the_dot_pulse_eases_as_css_does() {
        assert_eq!(
            dot_pulse(),
            gpui::TimedTransformation::new(Duration::from_secs(2))
                .from(Transformation::alpha(1.))
                .to(Transformation::alpha(0.5))
                .alternate()
                .with_alpha_easing(gpui::Easing::CubicBezier(0.42, 0., 0.58, 1.))
        );
        let css = gpui::cubic_bezier(0.42, 0., 0.58, 1., 0.25);
        assert!((css - 0.1291).abs() < 1e-3, "{css}");
    }

    #[test]
    fn skeleton_steps_up_then_back_down() {
        let period = Duration::from_millis(1000);
        assert_eq!(skeleton_opacity(None, period), 0.25);
        let at = |ms: u64| skeleton_opacity(Some(Duration::from_millis(ms)), period);
        assert_eq!(at(0), 0.25);
        assert!((at(150) - 0.325).abs() < 1e-6);
        assert!((at(950) - 0.925).abs() < 1e-6);
        // `alternate`: the second cycle runs backward.
        assert!((at(1050) - 0.925).abs() < 1e-6);
        assert!((at(1950) - 0.25).abs() < 1e-6);
    }

    #[test]
    fn skeleton_mixes_toward_the_text_under_more_contrast() {
        let t = rustryx_theme::Theme::default().light;
        assert_eq!(
            skeleton_fill(&t, ContrastPreference::NoPreference),
            t.color.skeleton
        );
        // Less and custom contrast keep the plain fill; only `more` mixes.
        assert_eq!(
            skeleton_fill(&t, ContrastPreference::Less),
            t.color.skeleton
        );
        assert_eq!(
            skeleton_fill(&t, ContrastPreference::Custom),
            t.color.skeleton
        );
        let more = skeleton_fill(&t, ContrastPreference::More);
        assert_eq!(
            more,
            rustryx_theme::color::mix_srgb(t.color.skeleton, t.color.text_primary, 0.3)
        );
        assert_ne!(more, t.color.skeleton);
    }

    #[test]
    fn spinner_geometry_matches_upstream() {
        assert_eq!(SpinnerSize::Sm.geometry(), (10., 2.));
        assert_eq!(SpinnerSize::Xl.geometry(), (28., 4.));
    }
}

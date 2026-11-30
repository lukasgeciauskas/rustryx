//! `area`: an area series, stacked or not, filled flat or with a fading gradient and
//! edged with its line (upstream `marks/area.tsx`). A missing value, a gap in a
//! stacked baseline included, is a hole rather than a drop to zero.

use std::rc::Rc;

use gpui::{AnyElement, App, Hsla, SharedString, Window};
use rustryx_theme::Tokens;

use super::line::CurveType;
use super::paint::shapes_element;
use crate::mark_color::series_fill;
use crate::shape::{Area, Line};
use crate::types::{
    ColorAccessor, GroupInfo, MarkShape, ResolvedPoint, Series, SeriesContext, SeriesDef,
    SeriesInfo, SeriesLayout, StackOffset,
};
use crate::utils::x_pixel;

/// An area series' options (upstream `AreaOptions`).
#[derive(Clone, Debug, Default)]
pub struct AreaOptions {
    /// Upstream `color`; a palette color when unset.
    pub color: Option<Hsla>,
    /// The fill's opacity, 0.3 by default.
    pub opacity: Option<f64>,
    /// Upstream `curve`: how points are joined.
    pub curve: CurveType,
    /// Areas with the same stack accumulate.
    pub stack: Option<SharedString>,
    /// Fades the fill from `opacity` at the top to nothing at the bottom.
    pub gradient: bool,
    /// Draws the area's top line (on by default).
    pub stroke: Option<bool>,
    /// Upstream `label`: the series' name in the legend and tooltip.
    pub label: Option<SharedString>,
    /// The top line's width, 2 by default (recharts' `strokeWidth`).
    pub stroke_width: Option<f64>,
    /// The top line's dash pattern in pixels (recharts' `strokeDasharray`).
    pub stroke_dasharray: Vec<f64>,
    /// The gradient's opacity at its bottom stop, 0 by default (with `gradient`; its
    /// top stop takes `opacity`).
    pub gradient_end_opacity: Option<f64>,
    /// Where the gradient's two stops sit, as fractions from the top of the area's box
    /// (SVG's stop `offset`), `(0, 1)` by default.
    pub gradient_stops: Option<(f64, f64)>,
}

impl AreaOptions {
    /// The defaults, as upstream's.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets `color`.
    #[must_use]
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    /// Sets `opacity`, 0 to 1.
    #[must_use]
    pub fn opacity(mut self, opacity: f64) -> Self {
        self.opacity = Some(opacity);
        self
    }

    /// Sets `curve`: how points are joined.
    #[must_use]
    pub fn curve(mut self, curve: CurveType) -> Self {
        self.curve = curve;
        self
    }

    /// Sets `stack`: series with the same stack id stack on each other.
    #[must_use]
    pub fn stack(mut self, stack: impl Into<SharedString>) -> Self {
        self.stack = Some(stack.into());
        self
    }

    /// Sets `gradient`: whether the fill fades toward the baseline.
    #[must_use]
    pub fn gradient(mut self, gradient: bool) -> Self {
        self.gradient = gradient;
        self
    }

    /// Sets `stroke`: whether the area's top edge is drawn.
    #[must_use]
    pub fn stroke(mut self, stroke: bool) -> Self {
        self.stroke = Some(stroke);
        self
    }

    /// Sets `label`: the series' name in the legend and tooltip.
    #[must_use]
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The top line's width (recharts' `strokeWidth`).
    #[must_use]
    pub fn stroke_width(mut self, width: f64) -> Self {
        self.stroke_width = Some(width);
        self
    }

    /// Dashes the top line (recharts' `strokeDasharray`).
    #[must_use]
    pub fn stroke_dasharray(mut self, dash: impl Into<Vec<f64>>) -> Self {
        self.stroke_dasharray = dash.into();
        self
    }

    /// The gradient's opacities at its top and bottom stops, as an app's
    /// `<linearGradient>` writes them (`stopOpacity`).
    #[must_use]
    pub fn gradient_opacity(mut self, top: f64, bottom: f64) -> Self {
        self.opacity = Some(top);
        self.gradient_end_opacity = Some(bottom);
        self
    }

    /// Where the gradient's stops sit (`offset`, as fractions: `0.05, 0.95` for
    /// `5%` and `95%`).
    #[must_use]
    pub fn gradient_stops(mut self, top: f64, bottom: f64) -> Self {
        self.gradient_stops = Some((top, bottom));
        self
    }
}

struct AreaMark {
    key: SharedString,
    color: Option<Hsla>,
    opacity: f64,
    curve: CurveType,
    stack: Option<SharedString>,
    gradient: bool,
    stroke: bool,
    label: SharedString,
    stroke_width: f64,
    dash: Vec<f64>,
    end_opacity: f64,
    stops: (f64, f64),
}

/// An area series of `data_key` (upstream `area`).
pub fn area(data_key: impl Into<SharedString>, options: AreaOptions) -> SeriesDef {
    let key = data_key.into();
    Rc::new(AreaMark {
        label: options.label.unwrap_or_else(|| key.clone()),
        key,
        color: options.color,
        opacity: super::clamp_opacity(options.opacity, 0.3),
        curve: options.curve,
        stack: options.stack,
        gradient: options.gradient,
        stroke: options.stroke.unwrap_or(true),
        stroke_width: super::non_negative(options.stroke_width, 2.),
        dash: options.stroke_dasharray,
        end_opacity: super::clamp_opacity(options.gradient_end_opacity, 0.),
        stops: options
            .gradient_stops
            .filter(|(a, b)| a.is_finite() && b.is_finite())
            .map_or((0., 1.), |(a, b)| (a.clamp(0., 1.), b.clamp(0., 1.))),
    })
}

/// Both edges of the point are finite.
fn is_finite_point(p: &ResolvedPoint) -> bool {
    p.px.is_finite() && p.py.is_finite() && p.py0.is_finite()
}

impl Series for AreaMark {
    fn kind(&self) -> &'static str {
        "area"
    }

    fn key(&self) -> SharedString {
        self.key.clone()
    }

    fn data_keys(&self) -> Vec<SharedString> {
        vec![self.key.clone()]
    }

    fn color(&self) -> Option<Hsla> {
        self.color
    }

    fn label(&self) -> Option<SharedString> {
        Some(self.label.clone())
    }

    fn layout(&self) -> SeriesLayout {
        SeriesLayout {
            stack: self.stack.clone(),
            include_zero: true,
            ..SeriesLayout::default()
        }
    }

    fn resolve(
        &self,
        ctx: &SeriesContext,
        stack: Option<&[StackOffset]>,
        _: Option<GroupInfo>,
    ) -> Vec<ResolvedPoint> {
        ctx.data
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let (py, py0) = match stack {
                    Some(offsets) => match offsets.get(i) {
                        Some(o) => (ctx.y_scale.scale(o.y1), ctx.y_scale.scale(o.y0)),
                        None => (f64::NAN, f64::NAN),
                    },
                    None => (
                        ctx.y_scale.scale(d.number_or_nan(&self.key)),
                        ctx.y_scale.scale(0.),
                    ),
                };
                ResolvedPoint {
                    px: x_pixel(d, &ctx.x_key, &ctx.x_scale),
                    py,
                    py0,
                    data_index: i,
                }
            })
            .collect()
    }

    fn shapes(
        &self,
        resolved: &[ResolvedPoint],
        _: &SeriesContext,
        info: &SeriesInfo,
        tokens: &Tokens,
    ) -> Vec<MarkShape> {
        if resolved.is_empty() {
            return Vec::new();
        }
        let color = series_fill(
            info,
            self.color.map(ColorAccessor::Color).as_ref(),
            tokens.color.accent,
        );
        let curve = self.curve.curve();
        let path = Area::new()
            .defined(|p: &ResolvedPoint, _| is_finite_point(p))
            .x(|p: &ResolvedPoint, _| p.px)
            .y0(|p: &ResolvedPoint, _| p.py0)
            .y1(|p: &ResolvedPoint, _| p.py)
            .curve(curve)
            .generate(resolved);
        let mut shapes = vec![if self.gradient {
            MarkShape::GradientFill {
                path,
                color,
                opacity: self.opacity,
                end_opacity: self.end_opacity,
                stops: self.stops,
            }
        } else {
            MarkShape::Fill {
                path,
                color,
                opacity: self.opacity,
            }
        }];
        if self.stroke {
            let path = Line::new()
                .defined(|p: &ResolvedPoint, _| is_finite_point(p))
                .x(|p: &ResolvedPoint, _| p.px)
                .y(|p: &ResolvedPoint, _| p.py)
                .curve(curve)
                .generate(resolved);
            shapes.push(MarkShape::Stroke {
                path,
                color,
                width: self.stroke_width,
                dash: self.dash.clone(),
            });
        }
        shapes
    }

    fn render(
        &self,
        resolved: &[ResolvedPoint],
        ctx: &SeriesContext,
        info: &SeriesInfo,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        if resolved.is_empty() {
            return None;
        }
        let theme = rustryx_theme::current(window, cx);
        Some(shapes_element(self.shapes(
            resolved,
            ctx,
            info,
            theme.tokens(),
        )))
    }
}

//! `Sparkline`: a series as one bare line, the size of a word (not in upstream's charts).
//! No axes, no pointer and no state: a row of an account list, a figure's trend.

use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    App, Bounds, ElementId, Hsla, Pixels, Role, SharedString, StyleRefinement, Window, canvas, div,
    px,
};

use crate::downsample::lttb;
use crate::marks::{CurveType, paint_shapes};
use crate::shape::{Area, Line};
use crate::types::MarkShape;

/// A series drawn as one line, 24 px high and as wide as its container unless styled
/// otherwise. A value that is not finite breaks the line.
///
/// ```
/// use gpui::{Styled as _, px, white};
/// use rustryx_charts::Sparkline;
///
/// let trend = Sparkline::new([10_000., 10_120., 10_080., 10_310.])
///     .color(white())
///     .fill(0.16)
///     .end_dot(true)
///     .label("Balance over 30 days: up 3.1%")
///     .w(px(96.));
/// # let _ = trend;
/// ```
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct Sparkline {
    values: Rc<[f64]>,
    color: Option<Hsla>,
    stroke_width: f64,
    curve: CurveType,
    fill: f64,
    end_dot: bool,
    baseline: Option<f64>,
    domain: Option<[f64; 2]>,
    label: Option<SharedString>,
    style: StyleRefinement,
}

impl Sparkline {
    /// A line through `values`, evenly spaced.
    pub fn new(values: impl Into<Rc<[f64]>>) -> Self {
        Sparkline {
            values: values.into(),
            color: None,
            stroke_width: 1.5,
            curve: CurveType::Linear,
            fill: 0.,
            end_dot: false,
            baseline: None,
            domain: None,
            label: None,
            style: StyleRefinement::default(),
        }
    }

    /// The line's color; the accent by default.
    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// The line's width in pixels, 1.5 by default.
    pub fn stroke_width(mut self, width: f64) -> Self {
        self.stroke_width = width;
        self
    }

    /// How the line runs between two values, straight by default.
    pub fn curve(mut self, curve: CurveType) -> Self {
        self.curve = curve;
        self
    }

    /// Fills under the line with its color, at this opacity at the top and fading to
    /// nothing at the bottom. 0, the default, fills nothing.
    pub fn fill(mut self, opacity: f64) -> Self {
        self.fill = opacity;
        self
    }

    /// Marks the last value with a dot.
    pub fn end_dot(mut self, show: bool) -> Self {
        self.end_dot = show;
        self
    }

    /// A hairline at this value: the starting balance, zero. It always fits in the height.
    pub fn baseline(mut self, value: f64) -> Self {
        self.baseline = Some(value);
        self
    }

    /// The values at the bottom and the top, instead of the series' own lowest and highest:
    /// for rows that must be read against each other.
    pub fn domain(mut self, min: f64, max: f64) -> Self {
        self.domain = Some([min, max]);
        self
    }

    /// What the line says, for a reader that cannot see it. Without one it is decoration and
    /// hidden from assistive technology, so give the figure beside it. Two lines beside each
    /// other need labels of their own, which tell the elements apart.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// What it draws in a box of `width` by `height`.
    fn shapes(&self, width: f64, height: f64, color: Hsla, hairline: Hsla) -> Vec<MarkShape> {
        let finite = || self.values.iter().copied().filter(|v| v.is_finite());
        let [low, high] = self.domain.unwrap_or_else(|| {
            let ends = finite().chain(self.baseline);
            let low = ends.clone().fold(f64::INFINITY, f64::min);
            [low, ends.fold(f64::NEG_INFINITY, f64::max)]
        });
        if finite().next().is_none() || !low.is_finite() || !high.is_finite() || width <= 0. {
            return Vec::new();
        }
        // The stroke, and the dot when there is one, stay inside the box.
        let dot = if self.end_dot {
            self.stroke_width + 0.5
        } else {
            0.
        };
        let inset = dot.max(self.stroke_width / 2.);
        let (span_x, span_y) = ((width - dot).max(0.), (height - 2. * inset).max(0.));
        let y = |value: f64| {
            let share = if high > low {
                ((value - low) / (high - low)).clamp(0., 1.)
            } else {
                0.5
            };
            inset + (1. - share) * span_y
        };
        let last = (self.values.len() - 1).max(1) as f64;
        let mut points: Vec<(f64, f64)> = self
            .values
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let y = if v.is_finite() { y(*v) } else { f64::NAN };
                (i as f64 / last * span_x, y)
            })
            .collect();
        // Two points a pixel are all a line can show. A series with gaps stays whole: a gap
        // has no place among the picked points.
        let most = (width.ceil() as usize * 2).max(3);
        if points.len() > most && points.iter().all(|p| p.1.is_finite()) {
            points = lttb(&points, most).into_iter().map(|i| points[i]).collect();
        }

        let mut shapes = Vec::new();
        if let Some(at) = self.baseline.filter(|v| v.is_finite()) {
            let at = y(at).round() + 0.5;
            shapes.push(MarkShape::Segment {
                from: (0., at),
                to: (width, at),
                color: hairline,
                width: 1.,
                dash: Vec::new(),
            });
        }
        let defined = |p: &(f64, f64), _: usize| p.1.is_finite();
        if self.fill > 0. {
            shapes.push(MarkShape::GradientFill {
                path: Area::new()
                    .x(|p: &(f64, f64), _| p.0)
                    .y0(move |_, _| height)
                    .y1(|p: &(f64, f64), _| p.1)
                    .defined(defined)
                    .curve(self.curve.curve())
                    .generate(&points),
                color,
                opacity: self.fill.min(1.),
                end_opacity: 0.,
                stops: (0., 1.),
            });
        }
        shapes.push(MarkShape::Stroke {
            path: Line::new()
                .x(|p: &(f64, f64), _| p.0)
                .y(|p: &(f64, f64), _| p.1)
                .defined(defined)
                .curve(self.curve.curve())
                .generate(&points),
            color,
            width: self.stroke_width,
            dash: Vec::new(),
        });
        if self.end_dot
            && let Some(&(cx, cy)) = points.last()
            && cy.is_finite()
        {
            shapes.push(MarkShape::Circle {
                cx,
                cy,
                r: dot,
                color,
                opacity: 1.,
            });
        }
        shapes
    }
}

impl Styled for Sparkline {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Sparkline {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = rustryx_theme::current(window, cx);
        let t = theme.tokens();
        let color = self.color.unwrap_or(t.color.accent);
        let hairline = t.color.border;
        let style = std::mem::take(&mut self.style);
        let label = self.label.take();
        let mut el = div().w_full().h(px(24.)).flex_none().child(
            canvas(
                |_, _, _| {},
                move |bounds: Bounds<Pixels>, _, window, _| {
                    let (w, h) = (bounds.size.width, bounds.size.height);
                    let shapes = self.shapes(w.into(), h.into(), color, hairline);
                    paint_shapes(window, bounds.origin, &shapes);
                },
            )
            .size_full(),
        );
        el.style().refine(&style);
        match label {
            Some(label) => el
                .id(ElementId::Name(label.clone()))
                .role(Role::Image)
                .aria_label(label)
                .into_any_element(),
            None => el.aria_hidden(true).into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::PathCommand;
    use gpui::{black, white};

    fn stroke(line: &Sparkline, width: f64, height: f64) -> Vec<PathCommand> {
        line.shapes(width, height, white(), black())
            .into_iter()
            .find_map(|shape| match shape {
                MarkShape::Stroke { path, .. } => Some(path.commands().to_vec()),
                _ => None,
            })
            .unwrap_or_default()
    }

    #[test]
    fn the_line_runs_edge_to_edge_with_its_stroke_inside_the_box() {
        let line = Sparkline::new([0., 10., 5.]).stroke_width(2.);
        assert_eq!(
            stroke(&line, 100., 22.),
            [
                PathCommand::MoveTo { x: 0., y: 21. },
                PathCommand::LineTo { x: 50., y: 1. },
                PathCommand::LineTo { x: 100., y: 11. },
            ]
        );
    }

    #[test]
    fn equal_values_run_through_the_middle() {
        let line = Sparkline::new([7., 7.]);
        assert_eq!(
            stroke(&line, 10., 20.),
            [
                PathCommand::MoveTo { x: 0., y: 10. },
                PathCommand::LineTo { x: 10., y: 10. },
            ]
        );
    }

    #[test]
    fn nothing_to_draw_draws_nothing() {
        for values in [vec![], vec![f64::NAN]] {
            let line = Sparkline::new(values).fill(0.2).end_dot(true).baseline(0.);
            assert!(line.shapes(100., 20., white(), black()).is_empty());
        }
    }

    #[test]
    fn a_gap_breaks_the_line() {
        let line = Sparkline::new([1., 2., f64::NAN, 3., 4.]);
        let moves = stroke(&line, 100., 20.)
            .iter()
            .filter(|c| matches!(c, PathCommand::MoveTo { .. }))
            .count();
        assert_eq!(moves, 2);
    }

    #[test]
    fn a_long_series_is_thinned_and_keeps_its_peak() {
        let mut values = vec![1.; 10_000];
        values[4_321] = 9.;
        let commands = stroke(&Sparkline::new(values).stroke_width(2.), 60., 20.);
        assert_eq!(commands.len(), 120);
        assert!(
            commands
                .iter()
                .any(|c| matches!(c, PathCommand::LineTo { y, .. } if *y == 1.))
        );
    }

    #[test]
    fn a_baseline_outside_the_series_still_fits() {
        let line = Sparkline::new([10., 12.])
            .baseline(0.)
            .fill(0.1)
            .end_dot(true);
        let shapes = line.shapes(100., 20., white(), black());
        assert_eq!(shapes.len(), 4);
        let MarkShape::Segment { from, to, .. } = &shapes[0] else {
            panic!("the baseline is drawn first");
        };
        assert_eq!((from.1, to.1), (18.5, 18.5));
        let MarkShape::Circle { cx, cy, r, .. } = &shapes[3] else {
            panic!("the dot is drawn last");
        };
        assert!(cx + r <= 100. && cy - r >= 0.);
    }
}

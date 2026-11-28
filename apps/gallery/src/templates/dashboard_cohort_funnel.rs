//! Upstream template `dashboard-cohort-funnel` ("Funnel & Cohort Dashboard"): a growth
//! dashboard: a funnel window and platform segment that reshape the page, four KPI tiles,
//! the conversion funnel as horizontal stage bars with step-by-step drop-off, stage
//! conversion over 26 weeks as lines, and weekly retention cohorts as a table of
//! value-colored tokens with its legend.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, ElementId, Hsla, IntoElement, ParentElement, Pixels, Point, Render,
    Role, SharedString, Styled, Window, anchored, deferred, div, point, prelude::*, px,
};
use rustryx::charts::{
    AxisPosition, Chart, ChartTooltip, ChartValue, Datum, LineOptions, MarginOverride, line,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::Card;
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::layout::{
    Divider, Grid, GridColumns, GridRepeat, Layout, LayoutContent, LayoutHeader, LayoutHeight,
    SpacingStep, Stack, StackAlign, StackWrap,
};
use rustryx::components::segmented::{SegmentedControl, SegmentedControlItem};
use rustryx::components::selector::Selector;
use rustryx::components::table::{
    Table, TableColumn, TableDensity, TableDividers, TableRecord, TableValue, pixel,
};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType, TextWeight};
use rustryx::components::token::{Token, TokenColor};
use rustryx::prelude::{ElementSize, LogicalStyled};
use rustryx::theme::ThemeStyled;

use super::icons::{icon, outline};
use super::kit::{
    TipRow, grid_lines, legend_item, locale_int, nice_ticks, recharts_axis, selector_options,
    to_fixed, toast, tooltip_card,
};

/// Upstream `Segment`, in its `users` order.
const SEGMENTS: [&str; 4] = ["all", "web", "ios", "android"];

/// Upstream `WINDOW_FACTOR`.
fn window_factor(window: &str) -> f64 {
    match window {
        "7d" => 0.24,
        "90d" => 3.1,
        _ => 1.,
    }
}

/// Upstream `FUNNEL_STAGES`: key, label, and users per segment.
const FUNNEL_STAGES: [(&str, &str, [u32; 4]); 5] = [
    ("visit", "Visited site", [128400, 82600, 27300, 18500]),
    ("signup", "Signed up", [41200, 24800, 9600, 6800]),
    ("activate", "Activated", [22600, 12900, 5900, 3800]),
    ("subscribe", "Subscribed", [9100, 5100, 2600, 1400]),
    ("retain", "Retained 30d", [6300, 3600, 1850, 850]),
];

/// Upstream `TREND`: week label and the signup, activation and paid conversion rates.
const TREND: [(&str, f64, f64, f64); 26] = [
    ("W1", 30.1, 52.4, 38.2),
    ("W2", 31.4, 54.1, 36.9),
    ("W3", 29.2, 51.2, 39.8),
    ("W4", 32.6, 55.8, 37.1),
    ("W5", 28.4, 53.6, 40.4),
    ("W6", 31.8, 56.2, 38.3),
    ("W7", 33.5, 54.3, 44.6),
    ("W8", 30.2, 57.1, 42.1),
    ("W9", 34.1, 48.9, 37.4),
    ("W10", 29.6, 46.2, 35.2),
    ("W11", 32.9, 50.4, 38.9),
    ("W12", 35.4, 55.6, 41.3),
    ("W13", 31.1, 57.3, 39.2),
    ("W14", 33.8, 54.8, 42.8),
    ("W15", 41.2, 49.6, 40.1),
    ("W16", 38.6, 47.8, 36.4),
    ("W17", 30.4, 53.2, 39.7),
    ("W18", 26.8, 44.1, 34.2),
    ("W19", 31.9, 51.7, 38.1),
    ("W20", 34.7, 56.4, 41.9),
    ("W21", 32.2, 58.2, 44.2),
    ("W22", 36.1, 55.1, 40.6),
    ("W23", 33.4, 59.4, 43.8),
    ("W24", 37.2, 56.8, 46.1),
    ("W25", 34.9, 60.1, 42.7),
    ("W26", 38.4, 58.6, 45.3),
];

/// Upstream `TREND_TICK_STEP`.
const TREND_TICK_STEP: usize = 5;

/// Upstream `COHORTS`: label, size and retention by week.
const COHORTS: [(&str, u32, &[u32]); 8] = [
    ("Apr 6 – Apr 12", 4820, &[100, 62, 48, 41, 37, 34, 32, 31]),
    ("Apr 13 – Apr 19", 5140, &[100, 64, 50, 43, 39, 36, 34]),
    ("Apr 20 – Apr 26", 5390, &[100, 66, 52, 45, 41, 38]),
    ("Apr 27 – May 3", 5610, &[100, 63, 49, 42, 38]),
    ("May 4 – May 10", 5980, &[100, 67, 54, 47]),
    ("May 11 – May 17", 6240, &[100, 69, 56]),
    ("May 18 – May 24", 6510, &[100, 71]),
    ("May 25 – May 31", 6720, &[100]),
];

/// Upstream `MAX_WEEKS`.
const MAX_WEEKS: usize = 8;

/// Upstream `retentionColor`: green is sticky, red is leaky.
fn retention_color(pct: u32) -> TokenColor {
    match pct {
        70.. => TokenColor::Green,
        50.. => TokenColor::Teal,
        40.. => TokenColor::Yellow,
        32.. => TokenColor::Orange,
        _ => TokenColor::Red,
    }
}

/// Upstream `Kpi`.
struct Kpi {
    label: &'static str,
    value: &'static str,
    delta: f64,
    higher_is_better: bool,
}

/// Upstream `KPIS`, in `SEGMENTS` order.
const KPIS: [[Kpi; 4]; 4] = [
    [
        Kpi {
            label: "Visit → signup",
            value: "32.1%",
            delta: 1.8,
            higher_is_better: true,
        },
        Kpi {
            label: "Signup → activation",
            value: "54.9%",
            delta: 2.4,
            higher_is_better: true,
        },
        Kpi {
            label: "Activation → paid",
            value: "40.3%",
            delta: -1.1,
            higher_is_better: true,
        },
        Kpi {
            label: "Week-4 retention",
            value: "43.2%",
            delta: 3.6,
            higher_is_better: true,
        },
    ],
    [
        Kpi {
            label: "Visit → signup",
            value: "30.0%",
            delta: 1.2,
            higher_is_better: true,
        },
        Kpi {
            label: "Signup → activation",
            value: "52.0%",
            delta: 1.9,
            higher_is_better: true,
        },
        Kpi {
            label: "Activation → paid",
            value: "39.5%",
            delta: -0.6,
            higher_is_better: true,
        },
        Kpi {
            label: "Week-4 retention",
            value: "41.8%",
            delta: 2.9,
            higher_is_better: true,
        },
    ],
    [
        Kpi {
            label: "Visit → signup",
            value: "35.2%",
            delta: 2.6,
            higher_is_better: true,
        },
        Kpi {
            label: "Signup → activation",
            value: "61.5%",
            delta: 3.1,
            higher_is_better: true,
        },
        Kpi {
            label: "Activation → paid",
            value: "44.1%",
            delta: 0.8,
            higher_is_better: true,
        },
        Kpi {
            label: "Week-4 retention",
            value: "47.5%",
            delta: 4.2,
            higher_is_better: true,
        },
    ],
    [
        Kpi {
            label: "Visit → signup",
            value: "36.8%",
            delta: 2.1,
            higher_is_better: true,
        },
        Kpi {
            label: "Signup → activation",
            value: "55.9%",
            delta: 1.4,
            higher_is_better: true,
        },
        Kpi {
            label: "Activation → paid",
            value: "36.8%",
            delta: -2.3,
            higher_is_better: true,
        },
        Kpi {
            label: "Week-4 retention",
            value: "38.4%",
            delta: -0.9,
            higher_is_better: true,
        },
    ],
];

/// Upstream `SEGMENT_OPTIONS`.
const SEGMENT_OPTIONS: [(&str, &str); 4] = [
    ("all", "All platforms"),
    ("web", "Web"),
    ("ios", "iOS"),
    ("android", "Android"),
];

/// Upstream `FUNNEL_COLORS`: the categorical palette, top to bottom.
fn funnel_colors(t: &rustryx::theme::Tokens) -> [Hsla; 5] {
    [
        t.color.data_categorical_blue,
        t.color.data_categorical_teal,
        t.color.data_categorical_green,
        t.color.data_categorical_orange,
        t.color.data_categorical_purple,
    ]
}

/// Upstream `FunnelBar`.
#[derive(Clone)]
struct FunnelBar {
    label: &'static str,
    users: u32,
    pct_of_top: f64,
    step_pct: Option<f64>,
}

/// Upstream's `bars` for a segment.
fn funnel_bars(segment: usize) -> Vec<FunnelBar> {
    let top = f64::from(FUNNEL_STAGES[0].2[segment]);
    FUNNEL_STAGES
        .iter()
        .enumerate()
        .map(|(i, (_, label, users))| {
            let users = users[segment];
            FunnelBar {
                label,
                users,
                pct_of_top: f64::from(users) / top * 100.,
                step_pct: (i > 0)
                    .then(|| f64::from(users) / f64::from(FUNNEL_STAGES[i - 1].2[segment]) * 100.),
            }
        })
        .collect()
}

/// Upstream `KpiTile`.
fn kpi_tile(kpi: &Kpi) -> AnyElement {
    let favorable = if kpi.higher_is_better {
        kpi.delta >= 0.
    } else {
        kpi.delta <= 0.
    };
    Card::new()
        .padding(SpacingStep::S4)
        .child(
            Stack::vertical()
                .gap(SpacingStep::S1)
                .child(
                    Text::new(kpi.label)
                        .text_type(TextType::Label)
                        .color(TextColor::Secondary),
                )
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S3)
                        .child(
                            Heading::new(HeadingLevel::H1, kpi.value)
                                .accessibility_level(HeadingLevel::H2),
                        )
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S1)
                                .v_align(StackAlign::Center)
                                .child(
                                    icon(if kpi.delta >= 0. {
                                        outline::ARROW_UP
                                    } else {
                                        outline::ARROW_DOWN
                                    })
                                    .size(IconSize::Xsm)
                                    .color(if favorable {
                                        IconColor::Success
                                    } else {
                                        IconColor::Error
                                    }),
                                )
                                .child(
                                    Text::new(format!(
                                        "{}{} pts vs. prior",
                                        if kpi.delta >= 0. { "+" } else { "" },
                                        to_fixed(kpi.delta, 1)
                                    ))
                                    .text_type(TextType::Supporting)
                                    .color(TextColor::Secondary),
                                ),
                        ),
                ),
        )
        .into_any_element()
}

/// Upstream `SectionHeading`.
fn section_heading(title: &'static str, hint: impl Into<SharedString>) -> AnyElement {
    Stack::vertical()
        .child(Heading::new(HeadingLevel::H2, title))
        .child(
            Text::new(hint)
                .text_type(TextType::Supporting)
                .color(TextColor::Secondary),
        )
        .into_any_element()
}

/// Recharts' default x axis height, under the funnel's bars.
const X_AXIS_HEIGHT: f32 = 30.;
/// Upstream's funnel `YAxis width`.
const FUNNEL_LABEL_WIDTH: f32 = 110.;
/// Upstream's funnel chart height and `barCategoryGap`.
const FUNNEL_HEIGHT: f32 = 260.;
const FUNNEL_CATEGORY_GAP: f32 = 10.;

/// The page's state.
pub struct FunnelCohort {
    segment: SharedString,
    funnel_window: SharedString,
    /// The funnel row under the pointer, and the pointer (upstream's recharts tooltip).
    hovered: Option<(usize, Point<Pixels>)>,
    trend: Rc<[Datum]>,
    cohorts: Rc<[CohortRow]>,
}

/// Upstream `CohortRow`.
#[derive(Clone)]
struct CohortRow {
    id: SharedString,
    label: &'static str,
    size: u32,
    retention: &'static [u32],
}

impl TableRecord for CohortRow {
    fn value(&self, key: &str) -> TableValue {
        match key {
            "id" => self.id.clone().into(),
            "label" => self.label.into(),
            "size" => self.size.into(),
            _ => TableValue::Null,
        }
    }
}

/// Upstream `buildCohortColumns`.
fn cohort_columns() -> Vec<TableColumn<CohortRow>> {
    let mut cols = vec![
        TableColumn::new("label")
            .header("Cohort")
            .width(pixel(150.))
            .render_cell(|item: &CohortRow, _, _| {
                Text::new(item.label)
                    .text_type(TextType::Body)
                    .weight(TextWeight::Semibold)
                    .into_any_element()
            }),
        TableColumn::new("size")
            .header("Users")
            .width(pixel(90.))
            .render_cell(|item: &CohortRow, _, _| {
                Text::new(locale_int(i64::from(item.size)))
                    .text_type(TextType::Body)
                    .color(TextColor::Secondary)
                    .into_any_element()
            }),
    ];
    for week in 0..MAX_WEEKS {
        cols.push(
            TableColumn::new(format!("w{week}"))
                .header(format!("W{week}"))
                .width(pixel(72.))
                .render_cell(
                    move |item: &CohortRow, _, _| match item.retention.get(week) {
                        None => Text::new("\u{2014}")
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary)
                            .into_any_element(),
                        Some(pct) => Token::new(
                            ElementId::Name(format!("funnel-cohort-{}-w{week}", item.id).into()),
                            format!("{pct}%"),
                        )
                        .size(ElementSize::Sm)
                        .color(retention_color(*pct))
                        .into_any_element(),
                    },
                ),
        );
    }
    cols
}

impl FunnelCohort {
    fn new() -> Self {
        FunnelCohort {
            segment: "all".into(),
            funnel_window: "30d".into(),
            hovered: None,
            trend: TREND
                .iter()
                .enumerate()
                .map(|(i, (label, signup, activate, subscribe))| {
                    Datum::new()
                        .with("t", i)
                        .with("label", *label)
                        .with("signup", *signup)
                        .with("activate", *activate)
                        .with("subscribe", *subscribe)
                })
                .collect(),
            cohorts: COHORTS
                .iter()
                .enumerate()
                .map(|(i, (label, size, retention))| CohortRow {
                    id: format!("c{i}").into(),
                    label,
                    size: *size,
                    retention,
                })
                .collect(),
        }
    }

    fn segment_index(&self) -> usize {
        SEGMENTS
            .iter()
            .position(|s| *s == self.segment.as_ref())
            .unwrap_or(0)
    }

    /// Upstream `ConversionFunnel`: recharts' vertical-layout bar chart, the stages as
    /// rows of bars on a numeric x axis with vertical grid lines, and a tooltip.
    fn conversion_funnel(&self, t: &rustryx::theme::Tokens, cx: &mut Context<Self>) -> AnyElement {
        let bars = funnel_bars(self.segment_index());
        let colors = funnel_colors(t);
        let max = bars.iter().map(|b| f64::from(b.users)).fold(0., f64::max);
        let ticks = nice_ticks(0., max, 5, true);
        let hi = ticks.last().copied().unwrap_or(max).max(1.);
        let label_style = t.text.supporting;
        let this = cx.entity();
        let band = (FUNNEL_HEIGHT - X_AXIS_HEIGHT) / bars.len() as f32;
        let rows = bars.iter().enumerate().map(|(i, bar)| {
            let this = this.clone();
            let hovered = self.hovered.is_some_and(|(h, _)| h == i);
            div()
                .id(("funnel-cohort-band", i))
                .flex()
                .items_center()
                .h(px(band))
                .when(hovered, |el| el.bg(t.color.border))
                .on_mouse_move(move |e, _, cx| {
                    this.update(cx, |s, cx| {
                        s.hovered = Some((i, e.position));
                        cx.notify();
                    })
                })
                .child(
                    div()
                        .w(px(FUNNEL_LABEL_WIDTH))
                        .flex_none()
                        .pr(px(8.))
                        .flex()
                        .justify_end()
                        .text_style(&label_style)
                        .text_color(t.color.text_secondary)
                        .child(bar.label),
                )
                .child(
                    div().flex_1().h(px(band - 2. * FUNNEL_CATEGORY_GAP)).child(
                        div()
                            .h_full()
                            .w(gpui::relative((f64::from(bar.users) / hi) as f32))
                            .rounded(px(4.))
                            .bg(colors[i % colors.len()]),
                    ),
                )
        });
        let grid = div()
            .absolute()
            .top_0()
            .bottom(px(X_AXIS_HEIGHT))
            .left(px(FUNNEL_LABEL_WIDTH))
            .right_0()
            .children(ticks.iter().map(|tick| {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(gpui::relative((tick / hi) as f32))
                    .w(px(1.))
                    .bg(t.color.border)
            }));
        let axis = div()
            .relative()
            .h(px(X_AXIS_HEIGHT))
            .ml(px(FUNNEL_LABEL_WIDTH))
            .text_style(&label_style)
            .text_color(t.color.text_secondary)
            .children(ticks.iter().map(|tick| {
                div()
                    .absolute()
                    .top(px(8.))
                    .left(gpui::relative((tick / hi) as f32))
                    .child(
                        div()
                            .relative()
                            .left(px(-20.))
                            .w(px(40.))
                            .flex()
                            .justify_center()
                            .child(rustryx::charts::js_string(Some(&ChartValue::Number(*tick)))),
                    )
            }));
        let tip = self
            .hovered
            .and_then(|(i, at)| bars.get(i).cloned().map(|bar| (bar, at)))
            .map(|(bar, at)| {
                deferred(
                    anchored().position(at + point(px(12.), px(12.))).child(
                        Card::new()
                            .padding(SpacingStep::S3)
                            .shadow_token(&t.shadow.med)
                            .child(
                                Stack::vertical()
                                    .gap(SpacingStep::S1)
                                    .child(
                                        Text::new(bar.label)
                                            .text_type(TextType::Body)
                                            .weight(TextWeight::Semibold),
                                    )
                                    .child(
                                        Text::new(format!(
                                            "{} users \u{b7} {}% of top",
                                            locale_int(i64::from(bar.users)),
                                            to_fixed(bar.pct_of_top, 1)
                                        ))
                                        .text_type(TextType::Supporting)
                                        .color(TextColor::Secondary),
                                    )
                                    .children(bar.step_pct.map(|step| {
                                        Text::new(format!(
                                            "{}% from previous step",
                                            to_fixed(step, 1)
                                        ))
                                        .text_type(TextType::Supporting)
                                        .color(TextColor::Secondary)
                                    })),
                            ),
                    ),
                )
                .with_priority(1)
            });
        let leave = cx.entity();
        div()
            .id("funnel-cohort-funnel")
            .relative()
            .h(px(FUNNEL_HEIGHT))
            // Recharts' margin: 24 at the end, 8 at the start.
            .pl(px(8.))
            .pr(px(24.))
            .on_hover(move |inside, _, cx| {
                if !*inside {
                    leave.update(cx, |s, cx| {
                        s.hovered = None;
                        cx.notify();
                    })
                }
            })
            .child(
                div()
                    .relative()
                    .size_full()
                    .child(grid)
                    .child(div().flex().flex_col().children(rows))
                    .child(axis),
            )
            .children(tip)
            .into_any_element()
    }

    /// Upstream `FunnelSteps`: each step's conversion and drop-off, a rule between steps.
    fn funnel_steps(&self, t: &rustryx::theme::Tokens, cx: &App) -> AnyElement {
        let segment = self.segment_index();
        let dir = rustryx::i18n::use_direction(cx);
        let half_gap = t.spacing.s3.to_pixels(px(16.)) / 2.;
        Grid::new(GridColumns::Responsive {
            min_width: px(200.),
            max: None,
            repeat: GridRepeat::Fit,
        })
        .id("funnel-cohort-steps")
        .gap(SpacingStep::S3)
        // The rule before a row's first step falls outside the grid and is clipped.
        .overflow_hidden()
        .children(
            FUNNEL_STAGES[1..]
                .iter()
                .enumerate()
                .map(|(i, (key, label, users))| {
                    let prev = &FUNNEL_STAGES[i];
                    let conv = f64::from(users[segment]) / f64::from(prev.2[segment]) * 100.;
                    let drop = 100. - conv;
                    let leaky = drop >= 55.;
                    Stack::vertical()
                        .gap(SpacingStep::S1)
                        .border_start(dir, px(1.))
                        .border_color(t.color.border)
                        .margin_start(dir, -half_gap)
                        .padding_start(dir, half_gap)
                        .child(
                            Text::new(format!("{} \u{2192} {label}", prev.1))
                                .text_type(TextType::Label)
                                .color(TextColor::Secondary),
                        )
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S2)
                                .v_align(StackAlign::Center)
                                .child(
                                    Heading::new(
                                        HeadingLevel::H2,
                                        format!("{}%", to_fixed(conv, 1)),
                                    )
                                    .accessibility_level(HeadingLevel::H3),
                                )
                                .child(
                                    Token::new(
                                        ElementId::Name(format!("funnel-cohort-drop-{key}").into()),
                                        format!("-{}%", to_fixed(drop, 0)),
                                    )
                                    .size(ElementSize::Sm)
                                    .color(if leaky {
                                        TokenColor::Red
                                    } else {
                                        TokenColor::Green
                                    })
                                    .icon(
                                        icon(outline::TREND_DOWN)
                                            .size(IconSize::Xsm)
                                            .color(IconColor::Inherit),
                                    ),
                                ),
                        )
                }),
        )
        .into_any_element()
    }

    /// Upstream `ConversionTrend`.
    fn conversion_trend(&self, t: &rustryx::theme::Tokens) -> AnyElement {
        let series = [
            (
                "signup",
                "Visit \u{2192} signup",
                t.color.data_categorical_blue,
            ),
            (
                "activate",
                "Signup \u{2192} activation",
                t.color.data_categorical_green,
            ),
            (
                "subscribe",
                "Activation \u{2192} paid",
                t.color.data_categorical_orange,
            ),
        ];
        let max = TREND
            .iter()
            .flat_map(|(_, a, b, c)| [*a, *b, *c])
            .fold(0., f64::max);
        let y_ticks = nice_ticks(0., max, 5, true);
        let (lo, hi) = (y_ticks[0], y_ticks[y_ticks.len() - 1]);
        let last = (TREND.len() - 1) as f64;
        let x_ticks: Vec<f64> = (0..TREND.len().div_ceil(TREND_TICK_STEP))
            .map(|i| (i * TREND_TICK_STEP) as f64)
            .collect();
        let tooltip = ChartTooltip::new().render(|x, rows, _, _| {
            let week = x
                .and_then(ChartValue::finite)
                .and_then(|i| TREND.get(i as usize))
                .map_or("", |w| w.0);
            let rows: Vec<TipRow> = rows
                .iter()
                .map(|r| {
                    let v = r.value.as_ref().and_then(ChartValue::finite).unwrap_or(0.);
                    (
                        r.color,
                        r.label.clone(),
                        format!("{}%", to_fixed(v, 1)).into(),
                    )
                })
                .collect();
            Some(tooltip_card(week, rows))
        });
        Stack::vertical()
            .gap(SpacingStep::S3)
            .child(
                Chart::new("funnel-cohort-trend", self.trend.clone(), "t")
                    .height(260.)
                    // Recharts' margin with the 40 px y axis and the 30 px x axis inside it.
                    .margin(
                        MarginOverride::default()
                            .top(5.)
                            .right(12.)
                            .bottom(35.)
                            .left(40.),
                    )
                    .x_domain(0., last)
                    .y_domain(lo, hi)
                    .series(grid_lines(&y_ticks, t.color.border))
                    .series(series.map(|(key, name, color)| {
                        line(
                            key,
                            LineOptions::new()
                                .label(name)
                                .color(color)
                                .stroke_width(1.5),
                        )
                    }))
                    .axis(
                        recharts_axis(AxisPosition::Bottom, (0., last), &x_ticks, |v| {
                            TREND.get(v as usize).map_or("", |w| w.0).into()
                        })
                        .show_axis_line(false),
                    )
                    .axis(recharts_axis(AxisPosition::Left, (lo, hi), &y_ticks, |v| {
                        format!(
                            "{}%",
                            rustryx::charts::js_string(Some(&ChartValue::Number(v)))
                        )
                        .into()
                    }))
                    .tooltip_config(tooltip),
            )
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S5)
                    .v_align(StackAlign::Center)
                    .wrap(StackWrap::Wrap)
                    .children(series.map(|(_, name, color)| legend_item(color, name))),
            )
            .into_any_element()
    }
}

impl Render for FunnelCohort {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        let this = cx.entity();
        let segment = self.segment_index();
        let top = f64::from(FUNNEL_STAGES[0].2[segment]);
        let bottom = f64::from(FUNNEL_STAGES[FUNNEL_STAGES.len() - 1].2[segment]);
        let top_of_funnel =
            rustryx::theme::authoring::js::js_round(top * window_factor(&self.funnel_window));
        let overall = to_fixed(bottom / top * 100., 1);
        let segment_label = SEGMENT_OPTIONS[segment].1;
        let header = LayoutHeader::new().has_divider(true).child(
            Stack::horizontal()
                .gap(SpacingStep::S3)
                .v_align(StackAlign::Center)
                .h_align(StackAlign::Between)
                .wrap(StackWrap::Wrap)
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S0)
                        .child(Heading::new(HeadingLevel::H1, "Funnel & cohort analytics"))
                        .child(
                            Text::new(format!(
                                "{} visitors \u{b7} {overall}% end-to-end conversion",
                                locale_int(top_of_funnel as i64)
                            ))
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary),
                        ),
                )
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .wrap(StackWrap::Wrap)
                        .child(
                            SegmentedControl::new(
                                "funnel-cohort-window",
                                "Funnel window",
                                self.funnel_window.clone(),
                            )
                            .on_change({
                                let this = this.clone();
                                move |v, _, cx| {
                                    this.update(cx, |s, cx| {
                                        s.funnel_window = v;
                                        cx.notify();
                                    })
                                }
                            })
                            .item(SegmentedControlItem::new("7d", "7d"))
                            .item(SegmentedControlItem::new("30d", "30d"))
                            .item(SegmentedControlItem::new("90d", "90d")),
                        )
                        .child(
                            Selector::new(
                                "funnel-cohort-segment",
                                "Segment",
                                selector_options(&SEGMENT_OPTIONS),
                            )
                            .label_hidden(true)
                            .value(Some(self.segment.clone()))
                            .on_change({
                                let this = this.clone();
                                move |v, _, cx| {
                                    if let Some(v) = v {
                                        this.update(cx, |s, cx| {
                                            s.segment = v;
                                            cx.notify();
                                        })
                                    }
                                }
                            }),
                        )
                        .child(
                            Button::new("funnel-cohort-export", "Export")
                                .variant(ButtonVariant::Secondary)
                                .icon(icon(outline::DOWNLOAD).size(IconSize::Sm))
                                .on_click(|_, window, cx| {
                                    // Demo only: replace this toast with the call that performs the action.
                                    toast(
                                        "Demo: this funnel and cohort report would export here",
                                        "export-funnel",
                                        window,
                                        cx,
                                    )
                                }),
                        ),
                ),
        );
        let token = |id: &'static str, label: &'static str, color: TokenColor| {
            Token::new(id, label).size(ElementSize::Sm).color(color)
        };
        Layout::new()
            .height(LayoutHeight::Fill)
            .padding(SpacingStep::S4)
            .content_width(px(1440.))
            .header(header)
            .content(
                LayoutContent::new("funnel-cohort-content").role(Role::Main).child(
                    Stack::vertical()
                        .gap(SpacingStep::S10)
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S4)
                                .child(
                                    Grid::new(GridColumns::Responsive { min_width: px(240.), max: None, repeat: GridRepeat::Fit })
                                        .id("funnel-cohort-kpis")
                                        .gap(SpacingStep::S3)
                                        .children(KPIS[segment].iter().map(kpi_tile)),
                                )
                                .child(
                                    Card::new().padding(SpacingStep::S6).child(
                                        Stack::vertical()
                                            .gap(SpacingStep::S6)
                                            .child(section_heading("Conversion funnel", format!("{segment_label} \u{b7} {}", self.funnel_window)))
                                            .child(self.conversion_funnel(t, cx))
                                            .child(Divider::new())
                                            .child(self.funnel_steps(t, cx)),
                                    ),
                                )
                                .child(
                                    Card::new().padding(SpacingStep::S6).child(
                                        Stack::vertical()
                                            .gap(SpacingStep::S6)
                                            .child(section_heading(
                                                "Conversion over time",
                                                format!("Stage conversion rates \u{b7} trailing {} weeks", TREND.len()),
                                            ))
                                            .child(self.conversion_trend(t)),
                                    ),
                                ),
                        )
                        .child(Divider::new())
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S6)
                                .child(section_heading("Weekly retention cohorts", "Signup week \u{d7} weeks since signup"))
                                .child(
                                    Card::new()
                                        .padding(SpacingStep::S6)
                                        .child(
                                            Table::new("funnel-cohort-cohorts")
                                                .data(self.cohorts.clone())
                                                .columns(cohort_columns())
                                                .id_key("id")
                                                .density(TableDensity::Balanced)
                                                .dividers(TableDividers::Rows),
                                        )
                                        .child(
                                            Stack::horizontal()
                                                .gap(SpacingStep::S4)
                                                .v_align(StackAlign::Center)
                                                .wrap(StackWrap::Wrap)
                                                .padding_block_start(SpacingStep::S8)
                                                .child(Text::new("Retention:").text_type(TextType::Supporting).color(TextColor::Secondary))
                                                .child(
                                                    Stack::horizontal()
                                                        .gap(SpacingStep::S2)
                                                        .v_align(StackAlign::Center)
                                                        .child(token("funnel-cohort-legend-red", "< 32%", TokenColor::Red))
                                                        .child(token("funnel-cohort-legend-orange", "32\u{2013}40%", TokenColor::Orange))
                                                        .child(token("funnel-cohort-legend-yellow", "40\u{2013}50%", TokenColor::Yellow))
                                                        .child(token("funnel-cohort-legend-teal", "50\u{2013}70%", TokenColor::Teal))
                                                        .child(token("funnel-cohort-legend-green", "\u{2265} 70%", TokenColor::Green)),
                                                ),
                                        ),
                                ),
                        ),
                ),
            )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-dashboard-cohort-funnel", cx, |_, _| {
            FunnelCohort::new()
        })
        .into_any_element()
}

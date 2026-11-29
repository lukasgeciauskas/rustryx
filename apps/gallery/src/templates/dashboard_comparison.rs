//! Upstream template `dashboard-comparison` ("Data Dashboard"): a user-analytics
//! dashboard: a filter bar (date range, segment, device, export), twelve metric cards each
//! with a sparkline and day, week, month and year deltas, daily active users by device as
//! areas, the audience's age, gender and device shares as stacked bars, and the acquisition
//! channels as a table with inline bars and change badges. Every figure is a deterministic
//! fixture.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, Render, Role, SharedString, Styled,
    Window, div, px,
};
use rustryx::charts::{
    AreaOptions, AxisPosition, Chart, ChartTooltip, ChartValue, Datum, LineOptions, MarginOverride,
    area, line,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::Card;
use rustryx::components::feedback::ProgressBar;
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::layout::{
    Divider, Grid, GridColumns, GridRepeat, Layout, LayoutContent, LayoutHeader, LayoutHeight,
    SpacingStep, Stack, StackAlign, StackWrap,
};
use rustryx::components::selector::Selector;
use rustryx::components::status::{Badge, BadgeVariant};
use rustryx::components::table::{
    Table, TableColumn, TableDensity, TableDividers, TableRecord, TableValue, pixel, proportional,
};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType, TextWeight};

use super::icons::{icon, outline};
use super::kit::{
    DataColor, TipRow, auto_domain, grid_lines, legend_item, locale_int, nice_ticks, recharts_axis,
    selector_options, stacked_bar, to_fixed, toast, tooltip_card,
};
use super::max_width;

/// Upstream `TREND_DAYS`: a full quarter.
const TREND_DAYS: usize = 90;

/// Upstream `noise`: hash-based noise in [0, 1).
fn noise(i: f64, seed: f64) -> f64 {
    let x = (i * 127.1 + seed * 311.7).sin() * 43758.5453;
    x - x.floor()
}

/// Upstream `spark`: a trend, a weekly rhythm, a mean-reverting drift, jitter and the
/// occasional burst.
fn spark(seed: f64, trend: f64) -> Vec<f64> {
    let mut drift = 0.;
    (0..TREND_DAYS)
        .map(|i| {
            let i = i as f64;
            let base = 50. + (trend * i * 24.) / TREND_DAYS as f64;
            let weekly = ((i * std::f64::consts::PI * 2.) / 7. + seed).sin() * 2.5;
            drift = drift * 0.72 + (noise(i, seed) - 0.5) * 7.;
            let jitter = (noise(i, seed + 17.) - 0.5) * 8.;
            let burst = if noise(i, seed + 91.) > 0.9 {
                (noise(i, seed + 43.) - 0.4) * 20.
            } else {
                0.
            };
            js_round(base + weekly + drift + jitter + burst)
        })
        .collect()
}

/// Upstream `ACTIVE_TREND`: desktop, mobile and tablet users (thousands) a day.
fn active_trend() -> Vec<[f64; 3]> {
    (0..TREND_DAYS)
        .map(|i| {
            let weekend = i % 7 == 5 || i % 7 == 6;
            let i = i as f64;
            let spike = if noise(i, 61.) > 0.88 { 1. } else { 0. };
            let days = TREND_DAYS as f64;
            [
                js_round(
                    520. + (i * 90.) / days
                        + if weekend { -110. } else { 20. }
                        + (noise(i, 11.) - 0.5) * 80.,
                ),
                js_round(
                    680. + (i * 150.) / days
                        + if weekend { 85. } else { -15. }
                        + (noise(i, 23.) - 0.5) * 125.
                        + spike * 130.,
                ),
                js_round(
                    140. + if weekend { 24. } else { -5. }
                        + (noise(i, 37.) - 0.5) * 40.
                        + spike * 18.,
                ),
            ]
        })
        .collect()
}

use rustryx::theme::authoring::js::js_round;

/// Upstream `ACTIVE_TICKS`: four evenly spaced days.
fn active_ticks() -> Vec<f64> {
    const COUNT: usize = 4;
    (0..COUNT)
        .map(|i| js_round((i * (TREND_DAYS - 1)) as f64 / (COUNT - 1) as f64))
        .collect()
}

/// Upstream `Metric`: the four deltas are day, week, month and year.
struct Metric {
    #[cfg_attr(not(test), allow(dead_code))]
    key: &'static str,
    label: &'static str,
    value: &'static str,
    higher_is_better: bool,
    deltas: [f64; 4],
    /// The `spark(seed, trend)` call.
    spark: (f64, f64),
}

/// Upstream `OVERVIEW_METRICS`.
const OVERVIEW_METRICS: [Metric; 12] = [
    Metric {
        key: "active-users",
        label: "Active users",
        value: "1.28M",
        higher_is_better: true,
        deltas: [0.4, 2.1, 6.4, 18.2],
        spark: (1., 1.1),
    },
    Metric {
        key: "new-users",
        label: "New users",
        value: "184.2K",
        higher_is_better: true,
        deltas: [1.2, 3.8, 9.1, 24.6],
        spark: (2., 1.4),
    },
    Metric {
        key: "sessions",
        label: "Sessions",
        value: "4.62M",
        higher_is_better: true,
        deltas: [0.2, 1.4, 5.2, 15.9],
        spark: (3., 0.9),
    },
    Metric {
        key: "avg-session",
        label: "Avg. session",
        value: "6m 42s",
        higher_is_better: true,
        deltas: [-0.3, 0.8, 2.1, -4.3],
        spark: (4., 0.3),
    },
    Metric {
        key: "pages-session",
        label: "Pages / session",
        value: "5.3",
        higher_is_better: true,
        deltas: [0.1, -0.6, 1.2, 3.7],
        spark: (5., 0.4),
    },
    Metric {
        key: "bounce",
        label: "Bounce rate",
        value: "38.6%",
        higher_is_better: false,
        deltas: [-0.2, -1.1, -2.4, -6.8],
        spark: (6., -0.5),
    },
    Metric {
        key: "dau-mau",
        label: "DAU / MAU",
        value: "52.1%",
        higher_is_better: true,
        deltas: [0.3, 1., 3.2, 8.4],
        spark: (7., 0.7),
    },
    Metric {
        key: "conversion",
        label: "Conversion rate",
        value: "3.84%",
        higher_is_better: true,
        deltas: [-0.1, 0.9, 2.6, 11.2],
        spark: (8., 0.6),
    },
    Metric {
        key: "activation",
        label: "Activation rate",
        value: "61.4%",
        higher_is_better: true,
        deltas: [0.2, 1.3, 4.1, 12.7],
        spark: (9., 0.8),
    },
    Metric {
        key: "retention-30",
        label: "30-day retention",
        value: "27.4%",
        higher_is_better: true,
        deltas: [0.1, -0.4, 1.8, 5.3],
        spark: (10., -0.3),
    },
    Metric {
        key: "churn",
        label: "Churn rate",
        value: "4.7%",
        higher_is_better: false,
        deltas: [-0.1, -0.5, -1.3, -3.9],
        spark: (11., -0.6),
    },
    Metric {
        key: "load-time",
        label: "Avg. load time",
        value: "1.4s",
        higher_is_better: false,
        deltas: [0.2, 0.6, -2.2, -8.1],
        spark: (12., 0.35),
    },
];

/// A breakdown segment: label, share and color.
type BreakdownSegment = (&'static str, u32, DataColor);

/// Upstream `AGE_DATA`.
const AGE_DATA: [BreakdownSegment; 5] = [
    ("18–24", 26, DataColor::Blue),
    ("25–34", 34, DataColor::Teal),
    ("35–44", 21, DataColor::Green),
    ("45–54", 12, DataColor::Orange),
    ("55+", 7, DataColor::Neutral),
];

/// Upstream `GENDER_DATA`.
const GENDER_DATA: [BreakdownSegment; 3] = [
    ("Female", 48, DataColor::Purple),
    ("Male", 46, DataColor::Blue),
    ("Other / undisclosed", 6, DataColor::Neutral),
];

/// Upstream `DEVICE_DATA`.
const DEVICE_DATA: [BreakdownSegment; 3] = [
    ("Mobile", 58, DataColor::Blue),
    ("Desktop", 34, DataColor::Teal),
    ("Tablet", 8, DataColor::Orange),
];

/// Upstream `AcqRow`.
#[derive(Clone, Debug)]
struct AcqRow {
    id: &'static str,
    channel: &'static str,
    users: u32,
    share: u32,
    delta: f64,
}

impl TableRecord for AcqRow {
    fn value(&self, key: &str) -> TableValue {
        match key {
            "id" => self.id.into(),
            "channel" => self.channel.into(),
            "users" => self.users.into(),
            "share" => self.share.into(),
            "delta" => self.delta.into(),
            _ => TableValue::Null,
        }
    }
}

/// Upstream `ACQUISITION`.
const ACQUISITION: [AcqRow; 6] = [
    AcqRow {
        id: "a1",
        channel: "Organic search",
        users: 486200,
        share: 38,
        delta: 4.2,
    },
    AcqRow {
        id: "a2",
        channel: "Direct",
        users: 295400,
        share: 23,
        delta: 1.1,
    },
    AcqRow {
        id: "a3",
        channel: "Social",
        users: 217800,
        share: 17,
        delta: 8.6,
    },
    AcqRow {
        id: "a4",
        channel: "Referral",
        users: 141900,
        share: 11,
        delta: -2.3,
    },
    AcqRow {
        id: "a5",
        channel: "Email",
        users: 89200,
        share: 7,
        delta: 3.4,
    },
    AcqRow {
        id: "a6",
        channel: "Paid ads",
        users: 51300,
        share: 4,
        delta: -1.8,
    },
];

/// Upstream `RANGE_OPTIONS`.
const RANGE_OPTIONS: [(&str, &str); 3] = [
    ("7d", "Last 7 days"),
    ("30d", "Last 30 days"),
    ("90d", "Last 90 days"),
];
/// Upstream `SEGMENT_OPTIONS`.
const SEGMENT_OPTIONS: [(&str, &str); 3] = [
    ("all", "All users"),
    ("new", "New users"),
    ("returning", "Returning users"),
];
/// Upstream `DEVICE_OPTIONS`.
const DEVICE_OPTIONS: [(&str, &str); 4] = [
    ("all", "All devices"),
    ("mobile", "Mobile"),
    ("desktop", "Desktop"),
    ("tablet", "Tablet"),
];

/// Upstream `labelFor`.
fn label_for(options: &[(&'static str, &'static str)], value: &str) -> &'static str {
    options
        .iter()
        .find(|(v, _)| *v == value)
        .map_or("", |(_, l)| *l)
}

/// Upstream `DeltaValue`: a bold signed percent and its period, neutral in color.
fn delta_value(label: &'static str, value: f64) -> AnyElement {
    let text = if value == 0. {
        "\u{2014}".to_string()
    } else {
        format!(
            "{}{}%",
            if value > 0. { "+" } else { "" },
            to_fixed(value, 1)
        )
    };
    Text::new(format!("{text} "))
        .text_type(TextType::Body)
        .weight(TextWeight::Bold)
        .color(TextColor::Primary)
        .tabular_numbers(true)
        .child(
            Text::new(label)
                .text_type(TextType::Inherit)
                .weight(TextWeight::Normal)
                .color(TextColor::Secondary),
        )
        .into_any_element()
}

/// Upstream `MetricCard`.
fn metric_card(
    index: usize,
    data: Rc<[Datum]>,
    max: f64,
    t: &rustryx::theme::Tokens,
) -> AnyElement {
    let metric = &OVERVIEW_METRICS[index];
    let trend_up = metric.deltas[1] >= 0.;
    let favorable = if metric.higher_is_better {
        trend_up
    } else {
        !trend_up
    };
    let color = if favorable {
        t.color.data_categorical_green
    } else {
        t.color.data_categorical_orange
    };
    let (lo, hi) = auto_domain(max);
    // Decorative: the value and arrow already say where it went.
    let sparkline = Chart::new(("dashboard-comparison-spark", index), data, "i")
        .height(48.)
        .margin(
            MarginOverride::default()
                .top(4.)
                .right(0.)
                .bottom(0.)
                .left(0.),
        )
        .y_domain(lo, hi)
        .series([line(
            "v",
            LineOptions::new().color(color).stroke_width(1.25),
        )]);
    Card::new()
        .padding(SpacingStep::S4)
        .child(
            Stack::vertical()
                .gap(SpacingStep::S4)
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S1)
                        .child(
                            Text::new(metric.label)
                                .text_type(TextType::Label)
                                .color(TextColor::Secondary),
                        )
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S2)
                                .v_align(StackAlign::Center)
                                // Sized as the card's hero number, ranked under the section's h2.
                                .child(
                                    Heading::new(HeadingLevel::H1, metric.value)
                                        .accessibility_level(HeadingLevel::H3),
                                )
                                .child(
                                    icon(if trend_up {
                                        outline::ARROW_UP
                                    } else {
                                        outline::ARROW_DOWN
                                    })
                                    .size(IconSize::Sm)
                                    .color(if favorable {
                                        IconColor::Success
                                    } else {
                                        IconColor::Error
                                    }),
                                ),
                        ),
                )
                .child(sparkline)
                .child(
                    Grid::new(2)
                        .id(("dashboard-comparison-deltas", index))
                        .gap(SpacingStep::S2)
                        .child(delta_value("d/d", metric.deltas[0]))
                        .child(delta_value("w/w", metric.deltas[1]))
                        .child(delta_value("m/m", metric.deltas[2]))
                        .child(delta_value("y/y", metric.deltas[3])),
                ),
        )
        .into_any_element()
}

/// Upstream `BreakdownCard`.
fn breakdown_card(
    title: &'static str,
    data: &[BreakdownSegment],
    t: &rustryx::theme::Tokens,
) -> AnyElement {
    Card::new()
        .child(
            Stack::vertical()
                .gap(SpacingStep::S4)
                .child(Heading::new(HeadingLevel::H4, title).accessibility_level(HeadingLevel::H3))
                .child(stacked_bar(
                    &data
                        .iter()
                        .map(|(_, v, c)| (f64::from(*v), c.token(t)))
                        .collect::<Vec<_>>(),
                ))
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S2)
                        .children(data.iter().map(|(label, value, color)| {
                            Stack::horizontal()
                                .h_align(StackAlign::Between)
                                .v_align(StackAlign::Center)
                                .child(legend_item(color.token(t), *label))
                                .child(
                                    Text::new(format!("{value}%"))
                                        .text_type(TextType::Supporting)
                                        .weight(TextWeight::Semibold)
                                        .tabular_numbers(true),
                                )
                        })),
                ),
        )
        .into_any_element()
}

/// Upstream `DeltaBadge`.
fn delta_badge(value: f64) -> AnyElement {
    Badge::new(format!(
        "{}{}%",
        if value > 0. { "+" } else { "" },
        to_fixed(value, 1)
    ))
    .variant(if value == 0. {
        BadgeVariant::Neutral
    } else if value > 0. {
        BadgeVariant::Green
    } else {
        BadgeVariant::Red
    })
    .into_any_element()
}

/// Upstream `acquisitionColumns`.
fn acquisition_columns() -> Vec<TableColumn<AcqRow>> {
    let max = ACQUISITION.iter().map(|a| a.users).max().unwrap_or(0);
    vec![
        TableColumn::new("channel")
            .header("Channel")
            .width(pixel(160.))
            .render_cell(|item: &AcqRow, _, _| {
                Text::new(item.channel)
                    .text_type(TextType::Body)
                    .weight(TextWeight::Semibold)
                    .into_any_element()
            }),
        TableColumn::new("users")
            .header("Users")
            .width(proportional(1.))
            .render_cell(move |item: &AcqRow, _, _| {
                Stack::vertical()
                    .gap(SpacingStep::S1)
                    .w_full()
                    .child(
                        ProgressBar::new(
                            gpui::ElementId::Name(
                                format!("dashboard-comparison-users-{}", item.id).into(),
                            ),
                            format!("{} users", item.channel),
                        )
                        .value(f64::from(item.users))
                        .max(f64::from(max))
                        .label_hidden(true),
                    )
                    .child(
                        Text::new(locale_int(i64::from(item.users)))
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary)
                            .tabular_numbers(true),
                    )
                    .into_any_element()
            }),
        TableColumn::new("share")
            .header("Share")
            .width(pixel(90.))
            .render_cell(|item: &AcqRow, _, _| {
                Text::new(format!("{}%", item.share))
                    .text_type(TextType::Body)
                    .tabular_numbers(true)
                    .into_any_element()
            }),
        TableColumn::new("delta")
            .header("w/w")
            .width(pixel(100.))
            .render_cell(|item: &AcqRow, _, _| delta_badge(item.delta)),
    ]
}

/// Upstream `SectionHeading`: an optional 32 px icon tile, the title, and a hint.
fn section_heading(
    title: &'static str,
    hint: &'static str,
    glyph: Option<&'static str>,
    t: &rustryx::theme::Tokens,
) -> AnyElement {
    Stack::horizontal()
        .h_align(StackAlign::Between)
        .v_align(StackAlign::Center)
        .gap(SpacingStep::S3)
        .wrap(StackWrap::Wrap)
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S3)
                .v_align(StackAlign::Center)
                // Upstream's square AspectRatio tile, 32 px wide, its icon centered.
                .children(glyph.map(|glyph| {
                    div()
                        .size(t.spacing.s8)
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(t.color.background_muted)
                        .rounded(t.radius.element)
                        .child(icon(glyph).size(IconSize::Sm).color(IconColor::Secondary))
                }))
                .child(Heading::new(HeadingLevel::H2, title)),
        )
        .child(
            Text::new(hint)
                .text_type(TextType::Supporting)
                .color(TextColor::Secondary),
        )
        .into_any_element()
}

/// The dashboard's filters and its charts' data.
pub struct DataDashboard {
    range: SharedString,
    segment: SharedString,
    device: SharedString,
    sparks: Vec<(Rc<[Datum]>, f64)>,
    trend: Rc<[Datum]>,
    trend_max: f64,
    acquisition: Rc<[AcqRow]>,
}

impl DataDashboard {
    fn new() -> Self {
        let trend = active_trend();
        DataDashboard {
            range: "90d".into(),
            segment: "all".into(),
            device: "all".into(),
            sparks: OVERVIEW_METRICS
                .iter()
                .map(|m| {
                    let points = spark(m.spark.0, m.spark.1);
                    let max = points.iter().copied().fold(f64::MIN, f64::max);
                    let data = points
                        .into_iter()
                        .enumerate()
                        .map(|(i, v)| Datum::new().with("i", i).with("v", v))
                        .collect();
                    (data, max)
                })
                .collect(),
            trend_max: trend.iter().flatten().copied().fold(f64::MIN, f64::max),
            trend: trend
                .iter()
                .enumerate()
                .map(|(i, [desktop, mobile, tablet])| {
                    Datum::new()
                        .with("t", i)
                        .with("label", format!("Day {}", i + 1))
                        .with("desktop", *desktop)
                        .with("mobile", *mobile)
                        .with("tablet", *tablet)
                })
                .collect(),
            acquisition: ACQUISITION.to_vec().into(),
        }
    }

    /// Upstream `ActiveUsersTrend`: mobile and desktop as gradient areas, tablet as a
    /// line, on recharts' automatic `K` axis.
    fn active_users_trend(&self, t: &rustryx::theme::Tokens) -> AnyElement {
        let colors = [
            t.color.data_categorical_blue,
            t.color.data_categorical_teal,
            t.color.data_categorical_orange,
        ];
        let y_ticks = nice_ticks(0., self.trend_max, 5, true);
        let (lo, hi) = (y_ticks[0], y_ticks[y_ticks.len() - 1]);
        let x_ticks = active_ticks();
        let trend = self.trend.clone();
        let tooltip = ChartTooltip::new().render(move |x, rows, _, _| {
            let day = x
                .and_then(ChartValue::finite)
                .and_then(|i| trend.get(i as usize))
                .map_or_else(SharedString::default, |d| d.string("label"));
            let rows: Vec<TipRow> = rows
                .iter()
                .map(|r| {
                    let value = r.value.as_ref().and_then(ChartValue::finite).unwrap_or(0.);
                    (
                        r.color,
                        r.label.clone(),
                        format!("{}K", locale_int(value as i64)).into(),
                    )
                })
                .collect();
            Some(tooltip_card(day, rows))
        });
        let trend = self.trend.clone();
        Stack::vertical()
            .gap(SpacingStep::S3)
            .child(
                Chart::new("dashboard-comparison-trend", self.trend.clone(), "t")
                    .height(280.)
                    // Recharts' margin with the 56 px y axis and the 30 px x axis inside it.
                    .margin(
                        MarginOverride::default()
                            .top(5.)
                            .right(12.)
                            .bottom(35.)
                            .left(56.),
                    )
                    .x_domain(0., (TREND_DAYS - 1) as f64)
                    .y_domain(lo, hi)
                    .series(grid_lines(&y_ticks, t.color.border))
                    .series([
                        area(
                            "mobile",
                            AreaOptions::new()
                                .label("Mobile")
                                .color(colors[0])
                                .stroke_width(1.5)
                                .gradient(true)
                                .gradient_opacity(0.3, 0.04),
                        ),
                        area(
                            "desktop",
                            AreaOptions::new()
                                .label("Desktop")
                                .color(colors[1])
                                .stroke_width(1.5)
                                .gradient(true)
                                .gradient_opacity(0.3, 0.04),
                        ),
                        // Upstream's `fill="none"`: the tablet series is a bare line.
                        line(
                            "tablet",
                            LineOptions::new()
                                .label("Tablet")
                                .color(colors[2])
                                .stroke_width(1.5),
                        ),
                    ])
                    .axis(
                        recharts_axis(
                            AxisPosition::Bottom,
                            (0., (TREND_DAYS - 1) as f64),
                            &x_ticks,
                            move |v| {
                                trend
                                    .get(v as usize)
                                    .map_or_else(SharedString::default, |d| d.string("label"))
                            },
                        )
                        .show_axis_line(false),
                    )
                    .axis(recharts_axis(AxisPosition::Left, (lo, hi), &y_ticks, |v| {
                        format!(
                            "{}K",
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
                    .child(legend_item(colors[0], "Mobile"))
                    .child(legend_item(colors[1], "Desktop"))
                    .child(legend_item(colors[2], "Tablet")),
            )
            .into_any_element()
    }
}

/// A filter's selector.
fn filter(
    id: &'static str,
    label: &'static str,
    options: &'static [(&'static str, &'static str)],
    value: SharedString,
    set: impl Fn(SharedString, &mut App) + 'static,
) -> Selector {
    Selector::new(id, label, selector_options(options))
        .label_hidden(true)
        .value(Some(value))
        .on_change(move |v, _, cx| {
            if let Some(v) = v {
                set(v, cx)
            }
        })
}

impl Render for DataDashboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        let this = cx.entity();
        let summary = [
            label_for(&SEGMENT_OPTIONS, &self.segment),
            label_for(&DEVICE_OPTIONS, &self.device),
            label_for(&RANGE_OPTIONS, &self.range),
        ]
        .join(" \u{b7} ");
        let setter = |f: fn(&mut DataDashboard, SharedString)| {
            let this = this.clone();
            move |v: SharedString, cx: &mut App| {
                this.update(cx, |s, cx| {
                    f(s, v);
                    cx.notify();
                })
            }
        };
        // Upstream's xstyle override: from 900 px the cards' tracks are at least 320 px,
        // with no cap on their count.
        let metric_columns = if max_width(899., cx) {
            GridColumns::Responsive {
                min_width: px(240.),
                max: Some(4),
                repeat: GridRepeat::Fit,
            }
        } else {
            GridColumns::Responsive {
                min_width: px(320.),
                max: None,
                repeat: GridRepeat::Fit,
            }
        };
        let header = LayoutHeader::new().has_divider(true).child(
            Stack::horizontal()
                .gap(SpacingStep::S3)
                .v_align(StackAlign::Center)
                .h_align(StackAlign::Between)
                .wrap(StackWrap::Wrap)
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S0)
                        .child(Heading::new(HeadingLevel::H1, "Data Dashboard"))
                        .child(
                            Text::new(format!("User analytics overview \u{b7} {summary}"))
                                .text_type(TextType::Supporting)
                                .color(TextColor::Secondary),
                        ),
                )
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S1)
                        .wrap(StackWrap::Wrap)
                        .child(filter(
                            "dashboard-comparison-range",
                            "Date range",
                            &RANGE_OPTIONS,
                            self.range.clone(),
                            setter(|s, v| s.range = v),
                        ))
                        .child(filter(
                            "dashboard-comparison-segment",
                            "Segment",
                            &SEGMENT_OPTIONS,
                            self.segment.clone(),
                            setter(|s, v| s.segment = v),
                        ))
                        .child(filter(
                            "dashboard-comparison-device",
                            "Device",
                            &DEVICE_OPTIONS,
                            self.device.clone(),
                            setter(|s, v| s.device = v),
                        ))
                        .child(
                            Button::new("dashboard-comparison-export", "Export")
                                .variant(ButtonVariant::Secondary)
                                .icon(icon(outline::DOWNLOAD).size(IconSize::Sm))
                                .on_click(|_, window, cx| {
                                    // Demo only: replace this toast with the call that performs the action.
                                    toast(
                                        "Demo: this dashboard would export here",
                                        "export-dashboard",
                                        window,
                                        cx,
                                    )
                                }),
                        ),
                ),
        );
        let metrics = Grid::new(metric_columns)
            .id("dashboard-comparison-metrics")
            .gap(SpacingStep::S3)
            .children(
                self.sparks
                    .iter()
                    .enumerate()
                    .map(|(i, (data, max))| metric_card(i, data.clone(), *max, t)),
            );
        Layout::new()
            .height(LayoutHeight::Fill)
            .content_width(px(1440.))
            .header(header)
            .content(
                LayoutContent::new("dashboard-comparison-content")
                    .role(Role::Main)
                    .padding(SpacingStep::S6)
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S10)
                            .child(
                                Stack::vertical()
                                    .gap(SpacingStep::S6)
                                    .child(section_heading(
                                        "Key metrics",
                                        "Change vs. prior day, week, month, and year",
                                        Some(outline::USERS),
                                        t,
                                    ))
                                    .child(metrics),
                            )
                            .child(
                                Stack::vertical()
                                    .gap(SpacingStep::S6)
                                    .child(section_heading(
                                        "Devices",
                                        "Daily active users (thousands)",
                                        Some(outline::CLICK),
                                        t,
                                    ))
                                    .child(
                                        Card::new().padding(SpacingStep::S6).child(
                                            Stack::vertical()
                                                .gap(SpacingStep::S6)
                                                .child(
                                                    Text::new("Daily active users by device type")
                                                        .text_type(TextType::Label),
                                                )
                                                .child(self.active_users_trend(t)),
                                        ),
                                    ),
                            )
                            .child(Divider::new())
                            .child(
                                Stack::vertical()
                                    .gap(SpacingStep::S6)
                                    .child(section_heading(
                                        "Audience demographics",
                                        "Share of active users",
                                        Some(outline::USERS),
                                        t,
                                    ))
                                    .child(
                                        Grid::new(GridColumns::Responsive {
                                            min_width: px(320.),
                                            max: Some(3),
                                            repeat: GridRepeat::Fit,
                                        })
                                        .id("dashboard-comparison-demographics")
                                        .gap(SpacingStep::S4)
                                        .child(breakdown_card("Age", &AGE_DATA, t))
                                        .child(breakdown_card("Gender", &GENDER_DATA, t))
                                        .child(breakdown_card("Device", &DEVICE_DATA, t)),
                                    ),
                            )
                            .child(
                                Stack::vertical()
                                    .gap(SpacingStep::S6)
                                    .child(section_heading(
                                        "Acquisition channels",
                                        "How users find the product",
                                        None,
                                        t,
                                    ))
                                    .child(
                                        Card::new().child(
                                            Table::new("dashboard-comparison-acquisition")
                                                .data(self.acquisition.clone())
                                                .columns(acquisition_columns())
                                                .id_key("id")
                                                .density(TableDensity::Balanced)
                                                .dividers(TableDividers::Rows)
                                                .hover(true),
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
        .use_keyed_state("template-dashboard-comparison", cx, |_, _| {
            DataDashboard::new()
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixtures against upstream's own generators under Node
    /// (`fixtures/dashboard_comparison.rs`): every sparkline point and trend value.
    #[test]
    fn data_matches_upstreams_generators() {
        type Golden = (&'static [&'static [i64]], &'static [(i64, i64, i64)]);
        let (sparks, trend): Golden = include!("fixtures/dashboard_comparison.rs");
        for (metric, want) in OVERVIEW_METRICS.iter().zip(sparks.iter()) {
            let got: Vec<i64> = spark(metric.spark.0, metric.spark.1)
                .iter()
                .map(|v| *v as i64)
                .collect();
            assert_eq!(got, *want, "{}", metric.key);
        }
        let got: Vec<(i64, i64, i64)> = active_trend()
            .iter()
            .map(|[d, m, t]| (*d as i64, *m as i64, *t as i64))
            .collect();
        assert_eq!(got, trend);
        assert_eq!(active_ticks(), [0., 30., 59., 89.]);
    }
}

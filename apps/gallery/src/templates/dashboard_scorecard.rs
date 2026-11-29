//! Upstream template `dashboard-scorecard` ("Executive Summary Dashboard"): a weekly
//! business review: a comparison period (week, month or quarter over the prior one), six
//! KPI scorecards with red, amber or green change markers, goal attainment with progress
//! bars and owners, four current-against-prior trend charts, and an AI narrative of what
//! changed and why in an end rail (inline at 1024 px and below).

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, ElementId, Hsla, IntoElement, ParentElement, Render, Role,
    SharedString, Styled, Window, prelude::*, px,
};
use rustryx::charts::{
    AreaOptions, AxisPosition, Chart, ChartTooltip, ChartValue, Datum, LineOptions, MarginOverride,
    SeriesDef, area, line,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::Card;
use rustryx::components::feedback::{ProgressBar, ProgressVariant};
use rustryx::components::icon::{Icon, IconColor, IconSize};
use rustryx::components::layout::{
    Divider, Grid, GridColumns, GridRepeat, Layout, LayoutContent, LayoutHeader, LayoutHeight,
    LayoutPanel, SpacingStep, Stack, StackAlign, StackItem, StackItemSize, StackWrap,
};
use rustryx::components::people::{Avatar, AvatarSize};
use rustryx::components::segmented::{SegmentedControl, SegmentedControlItem};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType};
use rustryx::components::time::{Timestamp, TimestampFormat, TimestampValue};
use rustryx::theme::authoring::js::{js_number_to_string, js_round};

use super::icons::{icon, outline, solid24};
use super::kit::{
    TipRow, compact, grid_lines, legend_item, locale_int, nice_ticks, recharts_axis, to_fixed,
    toast, tooltip_card,
};
use super::{max_width, viewport_width};

/// Upstream `Period`, in the order of its `delta` and narrative entries.
const PERIODS: [&str; 3] = ["WoW", "MoM", "QoQ"];

/// Upstream `Rag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rag {
    Green,
    Amber,
    Red,
}

impl Rag {
    /// Upstream `RAG_ICON`.
    fn icon_color(self) -> IconColor {
        match self {
            Rag::Green => IconColor::Success,
            Rag::Amber => IconColor::Warning,
            Rag::Red => IconColor::Error,
        }
    }

    /// Upstream `RAG_PROGRESS`.
    fn progress(self) -> ProgressVariant {
        match self {
            Rag::Green => ProgressVariant::Success,
            Rag::Amber => ProgressVariant::Warning,
            Rag::Red => ProgressVariant::Error,
        }
    }
}

/// Upstream `ragFor`: a delta's status by its size and whether its direction is good.
fn rag_for(delta: f64, higher_is_better: bool) -> Rag {
    let favorable = if higher_is_better {
        delta >= 0.
    } else {
        delta <= 0.
    };
    let magnitude = delta.abs();
    if favorable {
        if magnitude >= 1. {
            Rag::Green
        } else {
            Rag::Amber
        }
    } else if magnitude >= 3. {
        Rag::Red
    } else {
        Rag::Amber
    }
}

/// Upstream `okrRag`.
fn okr_rag(pct: f64) -> Rag {
    if pct >= 90. {
        Rag::Green
    } else if pct >= 70. {
        Rag::Amber
    } else {
        Rag::Red
    }
}

/// Upstream `Kpi`: its deltas are week, month and quarter over the prior one.
struct Kpi {
    label: &'static str,
    value: &'static str,
    delta: [f64; 3],
    higher_is_better: bool,
}

/// Upstream `KPIS`.
const KPIS: [Kpi; 6] = [
    Kpi {
        label: "Net revenue",
        value: "$4.82M",
        delta: [2.4, 6.1, 14.3],
        higher_is_better: true,
    },
    Kpi {
        label: "ARR",
        value: "$58.1M",
        delta: [1.1, 3.8, 11.2],
        higher_is_better: true,
    },
    Kpi {
        label: "Net revenue retention",
        value: "112%",
        delta: [0.3, -0.8, 2.1],
        higher_is_better: true,
    },
    Kpi {
        label: "Gross churn",
        value: "1.9%",
        delta: [0.4, 1.6, -0.7],
        higher_is_better: false,
    },
    Kpi {
        label: "CAC payback",
        value: "14.2 mo",
        delta: [-0.2, -3.4, -8.1],
        higher_is_better: false,
    },
    Kpi {
        label: "NPS",
        value: "48",
        delta: [1., 4., 6.],
        higher_is_better: true,
    },
];

/// Upstream `Okr`.
struct Okr {
    objective: &'static str,
    owner: &'static str,
    actual: f64,
    target: f64,
    unit: &'static str,
}

/// Upstream `OKRS`.
const OKRS: [Okr; 4] = [
    Okr {
        objective: "Reach $60M ARR",
        owner: "Dana Whitfield · CRO",
        actual: 58.1,
        target: 60.,
        unit: "M",
    },
    Okr {
        objective: "Expand into 3 new enterprise verticals",
        owner: "Marcus Lin · VP Sales",
        actual: 2.,
        target: 3.,
        unit: "",
    },
    Okr {
        objective: "Ship AI copilot GA",
        owner: "Priya Raman · VP Product",
        actual: 82.,
        target: 100.,
        unit: "%",
    },
    Okr {
        objective: "Improve gross margin to 78%",
        owner: "Tom Okafor · CFO",
        actual: 75.4,
        target: 78.,
        unit: "%",
    },
];

/// Upstream `WEEK_LABELS`.
const WEEK_LABELS: [&str; 12] = [
    "W1", "W2", "W3", "W4", "W5", "W6", "W7", "W8", "W9", "W10", "W11", "W12",
];

/// A `makeTrend` call: base, growth, prior gap and wobble.
type TrendSeed = (f64, f64, f64, f64);

/// Upstream `makeTrend`: current and prior a week.
fn make_trend((base, growth, prior_gap, wobble): TrendSeed) -> Vec<(f64, f64)> {
    (0..WEEK_LABELS.len())
        .map(|i| {
            let i = i as f64;
            let drift = base * (1. + (growth * i) / 11.);
            let wob = (i * 1.3).sin() * base * wobble;
            (
                js_round(drift + wob),
                js_round((drift + wob) * (1. - prior_gap)),
            )
        })
        .collect()
}

/// Upstream `TrendSeries`: key, title, unit, whether it is an area, color, and its
/// `makeTrend` call.
struct TrendSeries {
    #[cfg_attr(not(test), allow(dead_code))]
    key: &'static str,
    title: &'static str,
    unit: &'static str,
    area: bool,
    color: fn(&rustryx::theme::Tokens) -> Hsla,
    seed: TrendSeed,
}

/// Upstream `TRENDS`.
const TRENDS: [TrendSeries; 4] = [
    TrendSeries {
        key: "revenue",
        title: "Net revenue",
        unit: "k",
        area: true,
        color: |t| t.color.data_categorical_blue,
        seed: (980., 0.24, 0.12, 0.03),
    },
    TrendSeries {
        key: "pipeline",
        title: "Qualified pipeline",
        unit: "k",
        area: true,
        color: |t| t.color.data_categorical_green,
        seed: (3200., 0.31, 0.18, 0.05),
    },
    TrendSeries {
        key: "activation",
        title: "Activation rate",
        unit: "%",
        area: false,
        color: |t| t.color.data_categorical_purple,
        seed: (42., 0.28, 0.09, 0.04),
    },
    TrendSeries {
        key: "support",
        title: "Support CSAT",
        unit: "%",
        area: false,
        color: |t| t.color.data_categorical_orange,
        seed: (88., 0.06, 0.03, 0.02),
    },
];

/// Upstream `Y_AXIS_WIDTH`.
const Y_AXIS_WIDTH: f64 = 52.;

/// Upstream `formatYTick`: a series in thousands or millions is scaled first.
fn format_y_tick(value: f64, unit: &str) -> SharedString {
    let scale = match unit {
        "k" => 1_000.,
        "M" => 1_000_000.,
        _ => 1.,
    };
    compact(value * scale).into()
}

/// Upstream `CalloutStatus`.
#[derive(Clone, Copy)]
enum CalloutStatus {
    Success,
    Warning,
    Info,
}

impl CalloutStatus {
    /// Upstream `CALLOUT_ICON`, `CALLOUT_ICON_COLOR` and `CALLOUT_LABEL`.
    fn icon(self) -> (&'static str, IconColor, &'static str) {
        match self {
            CalloutStatus::Success => ("success", IconColor::Success, "Positive"),
            CalloutStatus::Warning => ("warning", IconColor::Warning, "Needs attention"),
            CalloutStatus::Info => ("info", IconColor::Accent, "Context"),
        }
    }
}

/// Upstream `Callout`.
struct Callout {
    status: CalloutStatus,
    title: &'static str,
    detail: &'static str,
}

/// Upstream `NARRATIVE`, in `PERIODS` order.
const NARRATIVE: [[Callout; 3]; 3] = [
    [
        Callout {
            status: CalloutStatus::Success,
            title: "Net revenue up 2.4% week-over-week",
            detail: "Driven by three enterprise renewals closing early in the East region; expansion ARR contributed 60% of the lift.",
        },
        Callout {
            status: CalloutStatus::Warning,
            title: "Gross churn ticked up 0.4 points",
            detail: "Two mid-market logos churned on price; both flagged in QBRs last month. Save-play in motion for the remaining at-risk cohort.",
        },
        Callout {
            status: CalloutStatus::Info,
            title: "CAC payback holding at 14.2 months",
            detail: "Paid acquisition efficiency steady; the shift toward partner-sourced pipeline is starting to show in blended CAC.",
        },
    ],
    [
        Callout {
            status: CalloutStatus::Success,
            title: "Revenue accelerating: +6.1% month-over-month",
            detail: "Second consecutive month of accelerating growth. New-logo bookings and expansion both above plan; net-new pipeline covers 3.2x of next quarter target.",
        },
        Callout {
            status: CalloutStatus::Warning,
            title: "NRR dipped 0.8 points to 112%",
            detail: "A seasonal downgrade cycle in the SMB segment pulled retention down slightly. Enterprise NRR remains above 120%.",
        },
        Callout {
            status: CalloutStatus::Success,
            title: "CAC payback improved 3.4 points",
            detail: "Sales efficiency gains from the new SDR playbook are compounding; payback now inside the 15-month board target.",
        },
    ],
    [
        Callout {
            status: CalloutStatus::Success,
            title: "Strong quarter: revenue +14.3%, ARR +11.2%",
            detail: "Best quarter on record for net-new ARR. Two of three new verticals landed anchor customers; the AI copilot beta is converting at 2x the baseline trial rate.",
        },
        Callout {
            status: CalloutStatus::Success,
            title: "Churn down 0.7 points quarter-over-quarter",
            detail: "Retention initiatives launched in Q1 are paying off; gross churn at a two-year low and NRR up 2.1 points.",
        },
        Callout {
            status: CalloutStatus::Warning,
            title: "Gross margin at 75.4%, short of the 78% goal",
            detail: "Infrastructure cost from the AI copilot GA ramp is the primary drag. Finance projects margin recovery once usage-based pricing lands next quarter.",
        },
    ],
];

/// Upstream `PERIOD_SUBTITLE`, in `PERIODS` order.
const PERIOD_SUBTITLE: [&str; 3] = [
    "Week of Jun 23 – Jun 29, 2026 vs. prior week",
    "June 2026 vs. May 2026",
    "Q2 2026 vs. Q1 2026",
];

/// Upstream `DeltaIndicator`: the change and an up, down or flat arrow in its status color.
fn delta_indicator(delta: f64, rag: Rag) -> AnyElement {
    let glyph = if delta == 0. {
        solid24::ARROW_RIGHT
    } else if delta < 0. {
        solid24::ARROW_DOWN
    } else {
        solid24::ARROW_UP
    };
    Stack::horizontal()
        .gap(SpacingStep::S2)
        .v_align(StackAlign::Center)
        .child(
            Text::new(format!(
                "{}{}%",
                if delta > 0. { "+" } else { "" },
                to_fixed(delta, 1)
            ))
            .text_type(TextType::Body)
            .color(TextColor::Secondary),
        )
        .child(icon(glyph).size(IconSize::Xsm).color(rag.icon_color()))
        .into_any_element()
}

/// Upstream `ScorecardTile`; below 768 px the change wraps under the value.
fn scorecard_tile(kpi: &Kpi, period: usize, phone: bool) -> AnyElement {
    let delta = kpi.delta[period];
    let rag = rag_for(delta, kpi.higher_is_better);
    Card::new()
        .padding(SpacingStep::S5)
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
                        .gap(SpacingStep::S4)
                        .v_align(StackAlign::Center)
                        .when(phone, |el| el.wrap(StackWrap::Wrap))
                        .child(
                            Heading::new(HeadingLevel::H2, kpi.value)
                                .accessibility_level(HeadingLevel::H3),
                        )
                        .child(delta_indicator(delta, rag)),
                ),
        )
        .into_any_element()
}

/// Upstream `OkrRow`.
fn okr_row(index: usize, okr: &Okr) -> AnyElement {
    let pct = js_round(okr.actual / okr.target * 100.);
    let rag = okr_rag(pct);
    // The owner is "Name \u{b7} Title"; the avatar wants the person.
    let owner_name = okr.owner.split('\u{b7}').next().unwrap_or("").trim();
    Stack::vertical()
        .gap(SpacingStep::S2)
        .child(
            Stack::horizontal()
                .h_align(StackAlign::Between)
                .v_align(StackAlign::Center)
                .gap(SpacingStep::S3)
                .child(
                    StackItem::new().size(StackItemSize::Fill).child(
                        Heading::new(HeadingLevel::H4, okr.objective)
                            .accessibility_level(HeadingLevel::H3),
                    ),
                )
                .child(
                    Text::new(format!("{pct}%"))
                        .text_type(TextType::Supporting)
                        .color(TextColor::Secondary),
                ),
        )
        .child(
            ProgressBar::new(("scorecard-okr", index), okr.objective)
                .value(okr.actual)
                .max(okr.target)
                .variant(rag.progress())
                .label_hidden(true),
        )
        .child(
            Stack::horizontal()
                .h_align(StackAlign::Between)
                .v_align(StackAlign::Center)
                .gap(SpacingStep::S4)
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .v_align(StackAlign::Center)
                        .child(
                            Avatar::new(("scorecard-owner", index))
                                .size(AvatarSize::Sm)
                                .name(owner_name),
                        )
                        .child(
                            Text::new(okr.owner)
                                .text_type(TextType::Supporting)
                                .color(TextColor::Secondary),
                        ),
                )
                .child(
                    Text::new(format!(
                        "{}{} / {}{} target",
                        js_number_to_string(okr.actual),
                        okr.unit,
                        js_number_to_string(okr.target),
                        okr.unit
                    ))
                    .text_type(TextType::Supporting)
                    .color(TextColor::Secondary),
                ),
        )
        .into_any_element()
}

/// Upstream `NarrativeCard`.
fn narrative_card(callout: &Callout) -> AnyElement {
    let (glyph, color, label) = callout.status.icon();
    Card::new()
        .padding(SpacingStep::S5)
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S3)
                .v_align(StackAlign::Start)
                .child(
                    Icon::new(glyph)
                        .color(color)
                        .size(IconSize::Md)
                        .label(label)
                        .id(ElementId::Name(
                            format!("scorecard-callout-{}", callout.title).into(),
                        )),
                )
                .child(
                    StackItem::new().size(StackItemSize::Fill).child(
                        Stack::vertical()
                            .gap(SpacingStep::S1)
                            .child(
                                Heading::new(HeadingLevel::H4, callout.title)
                                    .accessibility_level(HeadingLevel::H3),
                            )
                            .child(
                                Text::new(callout.detail)
                                    .text_type(TextType::Body)
                                    .color(TextColor::Secondary),
                            ),
                    ),
                ),
        )
        .into_any_element()
}

/// Upstream `NarrativeBlock`.
fn narrative_block(period: usize) -> AnyElement {
    Stack::vertical()
        .gap(SpacingStep::S2)
        .children(NARRATIVE[period].iter().map(narrative_card))
        .into_any_element()
}

/// Upstream `SectionHeading`.
fn section_heading(title: &'static str, hint: impl Into<SharedString>) -> AnyElement {
    Stack::horizontal()
        .h_align(StackAlign::Between)
        .v_align(StackAlign::Center)
        .gap(SpacingStep::S3)
        .child(Heading::new(HeadingLevel::H2, title))
        .child(
            Text::new(hint)
                .text_type(TextType::Supporting)
                .color(TextColor::Secondary),
        )
        .into_any_element()
}

/// A trend's chart rows and its latest current and prior values.
type TrendData = (Rc<[Datum]>, (f64, f64));

/// The review's period and its charts' data.
pub struct ExecutiveReview {
    period: SharedString,
    trends: Vec<TrendData>,
}

impl ExecutiveReview {
    fn new() -> Self {
        ExecutiveReview {
            period: "WoW".into(),
            trends: TRENDS
                .iter()
                .map(|trend| {
                    let points = make_trend(trend.seed);
                    let latest = points[points.len() - 1];
                    let data = points
                        .iter()
                        .enumerate()
                        .map(|(i, (current, prior))| {
                            Datum::new()
                                .with("t", i)
                                .with("label", WEEK_LABELS[i])
                                .with("current", *current)
                                .with("prior", *prior)
                        })
                        .collect();
                    (data, latest)
                })
                .collect(),
        }
    }

    /// Upstream `TrendChart`: current (an area or a line) against the prior period.
    fn trend_chart(&self, index: usize, t: &rustryx::theme::Tokens) -> AnyElement {
        let trend = &TRENDS[index];
        let (data, (current, prior)) = self.trends[index].clone();
        let color = (trend.color)(t);
        let prior_color = t.color.text_secondary;
        let delta = js_round((current - prior) / prior * 100.);
        let max = data
            .iter()
            .map(|d| {
                d.finite("current")
                    .unwrap_or(0.)
                    .max(d.finite("prior").unwrap_or(0.))
            })
            .fold(0., f64::max);
        let y_ticks = nice_ticks(0., max, 5, true);
        let (lo, hi) = (y_ticks[0], y_ticks[y_ticks.len() - 1]);
        let unit = trend.unit;
        let tooltip = ChartTooltip::new().render(move |x, rows, _, _| {
            let week = x
                .and_then(ChartValue::finite)
                .and_then(|i| WEEK_LABELS.get(i as usize))
                .copied()
                .unwrap_or("");
            let rows: Vec<TipRow> = rows
                .iter()
                .map(|r| {
                    let v = r.value.as_ref().and_then(ChartValue::finite).unwrap_or(0.);
                    (
                        r.color,
                        r.label.clone(),
                        format!("{}{unit}", locale_int(v as i64)).into(),
                    )
                })
                .collect();
            Some(tooltip_card(week, rows))
        });
        let prior_series = line(
            "prior",
            LineOptions::new()
                .label("Prior")
                .color(prior_color)
                .stroke_width(1.)
                .stroke_dasharray(vec![4., 4.]),
        );
        let current_series: SeriesDef = if trend.area {
            area(
                "current",
                AreaOptions::new()
                    .label("Current")
                    .color(color)
                    .stroke_width(2.)
                    .gradient(true)
                    .gradient_opacity(0.3, 0.04),
            )
        } else {
            line(
                "current",
                LineOptions::new()
                    .label("Current")
                    .color(color)
                    .stroke_width(2.),
            )
        };
        Card::new()
            .padding(SpacingStep::S5)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S6)
                    .child(
                        Stack::horizontal()
                            .h_align(StackAlign::Between)
                            .v_align(StackAlign::Center)
                            .gap(SpacingStep::S2)
                            .wrap(StackWrap::Wrap)
                            .child(
                                Stack::horizontal()
                                    .gap(SpacingStep::S2)
                                    .child(Heading::new(HeadingLevel::H3, trend.title))
                                    .child(
                                        Heading::new(
                                            HeadingLevel::H3,
                                            format!("{}{}", locale_int(current as i64), trend.unit),
                                        )
                                        .color(TextColor::Secondary),
                                    ),
                            )
                            .child(
                                Text::new(format!(
                                    "{}{delta}% vs prior",
                                    if delta >= 0. { "+" } else { "" }
                                ))
                                .text_type(TextType::Supporting)
                                .color(TextColor::Secondary),
                            ),
                    )
                    .child(
                        Chart::new(("scorecard-trend", index), data, "t")
                            .height(200.)
                            // Recharts' margin with the y axis and the 30 px x axis inside it.
                            .margin(
                                MarginOverride::default()
                                    .top(5.)
                                    .right(8.)
                                    .bottom(30.)
                                    .left(Y_AXIS_WIDTH),
                            )
                            .x_domain(0., 11.)
                            .y_domain(lo, hi)
                            .series(grid_lines(&y_ticks, t.color.border))
                            .series([prior_series, current_series])
                            .axis(
                                recharts_axis(
                                    AxisPosition::Bottom,
                                    (0., 11.),
                                    &[0., 3., 7., 11.],
                                    |v| WEEK_LABELS.get(v as usize).copied().unwrap_or("").into(),
                                )
                                .show_axis_line(false),
                            )
                            .axis(recharts_axis(
                                AxisPosition::Left,
                                (lo, hi),
                                &y_ticks,
                                move |v| format_y_tick(v, unit),
                            ))
                            .tooltip_config(tooltip),
                    )
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S5)
                            .v_align(StackAlign::Center)
                            .child(legend_item(color, "Current"))
                            .child(legend_item(prior_color, "Prior")),
                    ),
            )
            .into_any_element()
    }
}

impl Render for ExecutiveReview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        let this = cx.entity();
        let period = PERIODS
            .iter()
            .position(|p| *p == self.period.as_ref())
            .unwrap_or(0);
        // The narrative rail needs about 400 px; at 1024 px and below it folds inline.
        let narrow = max_width(1024., cx);
        let width = viewport_width(cx);
        let phone = width < 768.;
        // Upstream's scorecard tracks: three from 1200 px, two from 768 px, and on a phone
        // two only when each holds five of the value's type size and the tile's inset.
        let rem = window.rem_size();
        let tile_min = f32::from(t.text.heading_2.size.to_pixels(rem)) * 5.
            + 2. * f32::from(t.spacing.s5.to_pixels(rem));
        let score_columns = if width >= 1200. {
            GridColumns::Count(3)
        } else if !phone {
            GridColumns::Count(2)
        } else {
            GridColumns::Responsive {
                min_width: px(tile_min),
                max: Some(2),
                repeat: GridRepeat::Fit,
            }
        };
        let on_track = OKRS
            .iter()
            .filter(|o| o.actual / o.target * 100. >= 90.)
            .count();
        let narrative = || {
            Stack::vertical()
                .gap(SpacingStep::S6)
                .child(section_heading("What changed & why", "AI summary"))
                .child(narrative_block(period))
        };
        let header = LayoutHeader::new()
            .padding(SpacingStep::S6)
            .has_divider(true)
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S3)
                    .v_align(StackAlign::Center)
                    .h_align(StackAlign::Between)
                    .wrap(StackWrap::Wrap)
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S1)
                            .child(Heading::new(HeadingLevel::H1, "Weekly Business Review"))
                            .child(
                                Stack::horizontal()
                                    .gap(SpacingStep::S2)
                                    .v_align(StackAlign::Center)
                                    .wrap(StackWrap::Wrap)
                                    .child(
                                        Text::new(PERIOD_SUBTITLE[period])
                                            .text_type(TextType::Body)
                                            .color(TextColor::Secondary),
                                    )
                                    .child(
                                        Stack::horizontal()
                                            .gap(SpacingStep::S2)
                                            .v_align(StackAlign::Center)
                                            .child(
                                                Text::new("\u{b7} Generated")
                                                    .text_type(TextType::Body)
                                                    .color(TextColor::Secondary),
                                            )
                                            .child(
                                                Timestamp::new(
                                                    "scorecard-generated",
                                                    TimestampValue::Iso(
                                                        "2026-06-30T08:00:00Z".into(),
                                                    ),
                                                )
                                                .format(TimestampFormat::Date)
                                                .text_type(TextType::Body)
                                                .color(TextColor::Secondary),
                                            ),
                                    ),
                            ),
                    )
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S3)
                            .wrap(StackWrap::Wrap)
                            .child(
                                SegmentedControl::new(
                                    "scorecard-period",
                                    "Comparison period",
                                    self.period.clone(),
                                )
                                .on_change({
                                    let this = this.clone();
                                    move |v, _, cx| {
                                        this.update(cx, |s, cx| {
                                            s.period = v;
                                            cx.notify();
                                        })
                                    }
                                })
                                .item(SegmentedControlItem::new("WoW", "WoW"))
                                .item(SegmentedControlItem::new("MoM", "MoM"))
                                .item(SegmentedControlItem::new("QoQ", "QoQ")),
                            )
                            .child(
                                Button::new("scorecard-export", "Export")
                                    .variant(ButtonVariant::Secondary)
                                    .icon(icon(outline::DOWNLOAD).size(IconSize::Sm))
                                    .on_click(|_, window, cx| {
                                        // Demo only: replace this toast with the call that performs the action.
                                        toast(
                                            "Demo: this review would export here",
                                            "export-review",
                                            window,
                                            cx,
                                        )
                                    }),
                            ),
                    ),
            );
        let content = LayoutContent::new("scorecard-content")
            .role(Role::Main)
            .padding(SpacingStep::S6)
            // A deeper bottom gutter so the last section clears the edge.
            .pb(t.spacing.s10)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S10)
                    .when(narrow, |el| el.child(narrative()))
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S6)
                            .child(section_heading("Scorecards", "Performance metrics"))
                            .child(
                                Grid::new(score_columns)
                                    .id("scorecard-tiles")
                                    .gap(SpacingStep::S2)
                                    .children(
                                        KPIS.iter().map(|k| scorecard_tile(k, period, phone)),
                                    ),
                            ),
                    )
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S6)
                            .child(section_heading(
                                "Goal attainment",
                                format!("{on_track} of {} on track", OKRS.len()),
                            ))
                            .child(Stack::vertical().gap(SpacingStep::S6).children(
                                OKRS.iter().enumerate().map(|(i, okr)| {
                                    Stack::vertical()
                                        .gap(SpacingStep::S6)
                                        .when(i > 0, |el| el.child(Divider::new()))
                                        .child(okr_row(i, okr))
                                }),
                            )),
                    )
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S6)
                            .child(section_heading(
                                "Trends",
                                "Current vs. prior period \u{b7} trailing 12 weeks",
                            ))
                            .child(
                                Grid::new(GridColumns::Responsive {
                                    min_width: px(330.),
                                    max: Some(TRENDS.len() as u16),
                                    repeat: GridRepeat::Fit,
                                })
                                .id("scorecard-trends")
                                .gap(SpacingStep::S3)
                                .children((0..TRENDS.len()).map(|i| self.trend_chart(i, t))),
                            ),
                    ),
            );
        let mut layout = Layout::new()
            .height(LayoutHeight::Fill)
            .content_width(px(1440.))
            .header(header)
            .content(content);
        if !narrow {
            layout = layout.end(
                LayoutPanel::new("scorecard-narrative")
                    .width(px(400.))
                    .padding(SpacingStep::S6)
                    .has_divider(true)
                    .role(Role::Complementary)
                    .label("What changed and why")
                    .child(narrative()),
            );
        }
        layout
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-dashboard-scorecard", cx, |_, _| {
            ExecutiveReview::new()
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The trends against upstream's own `makeTrend` under Node
    /// (`fixtures/dashboard_scorecard.rs`).
    #[test]
    fn trends_match_upstreams_generator() {
        let cases: &[(TrendSeed, &[(i64, i64)])] = include!("fixtures/dashboard_scorecard.rs");
        for (seed, want) in cases {
            let got: Vec<(i64, i64)> = make_trend(*seed)
                .iter()
                .map(|(c, p)| (*c as i64, *p as i64))
                .collect();
            assert_eq!(&got, want, "{seed:?}");
        }
        for (trend, (seed, _)) in TRENDS.iter().zip(cases.iter()) {
            assert_eq!(trend.seed, *seed, "{}", trend.key);
        }
    }

    /// Upstream `ragFor` and `okrRag`.
    #[test]
    fn statuses_follow_upstreams_thresholds() {
        assert_eq!(rag_for(2.4, true), Rag::Green);
        assert_eq!(rag_for(0.3, true), Rag::Amber);
        assert_eq!(rag_for(-0.8, true), Rag::Amber);
        assert_eq!(rag_for(1.6, false), Rag::Amber);
        assert_eq!(rag_for(-3.4, false), Rag::Green);
        assert_eq!(rag_for(3.0, false), Rag::Red);
        assert_eq!(okr_rag(97.), Rag::Green);
        assert_eq!(okr_rag(82.), Rag::Amber);
        assert_eq!(okr_rag(67.), Rag::Red);
    }
}

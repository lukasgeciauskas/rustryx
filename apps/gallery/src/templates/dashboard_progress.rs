//! Upstream template `dashboard-progress` ("Project Status Dashboard"): a program's status
//! page: a release phase filter and the overall status badge, the milestones as a Gantt
//! timeline with today's marker, the task backlog as a donut weighted by story points,
//! the scope burndown against the ideal, blockers and risks with detail on hover, and the
//! workstreams with owners, progress and due dates.

use std::cell::Cell;
use std::f64::consts::PI;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, ElementId, Hsla, IntoElement, ParentElement, PathBuilder,
    Pixels, Point, Render, Role, SharedString, Styled, Window, anchored, canvas, deferred, div,
    point, prelude::*, px, relative,
};
use rustryx::charts::{
    AxisPosition, Chart, ChartTooltip, ChartValue, Datum, LineOptions, MarginOverride, line,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::{Card, EmptyState, Section, SectionSide};
use rustryx::components::feedback::ProgressBar;
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::layout::{
    ContainerChild, Grid, GridColumns, GridRepeat, Layout, LayoutContent, LayoutHeader,
    LayoutHeight, SpacingStep, Stack, StackAlign, StackWrap,
};
use rustryx::components::list::{List, ListItem};
use rustryx::components::overlay::{
    FocusTrigger, HoverCardContentFn, HoverCardOptions, use_hover_card,
};
use rustryx::components::people::{Avatar, AvatarSize};
use rustryx::components::segmented::{SegmentedControl, SegmentedControlItem};
use rustryx::components::status::{Badge, BadgeVariant};
use rustryx::components::table::{
    Table, TableColumn, TableDensity, TableDividers, TableRecord, TableValue, proportional_min,
};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType, TextWeight};
use rustryx::components::time::{Timestamp, TimestampFormat, TimestampValue};
use rustryx::primitives::{LayerAlign, Placement, provide};
use rustryx::theme::ThemeStyled;
use rustryx::theme::authoring::js::js_round;

use super::icons::{icon, outline};
use super::kit::{
    DataColor, TipRow, grid_lines, legend_item, nice_ticks, recharts_axis, toast, tooltip_card,
};

/// Upstream `Rag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rag {
    OnTrack,
    AtRisk,
    Blocked,
}

impl Rag {
    /// Upstream `RAG_LABEL`.
    fn label(self) -> &'static str {
        match self {
            Rag::OnTrack => "On track",
            Rag::AtRisk => "At risk",
            Rag::Blocked => "Blocked",
        }
    }

    /// Upstream `RAG_BADGE`.
    fn badge(self) -> BadgeVariant {
        match self {
            Rag::OnTrack => BadgeVariant::Green,
            Rag::AtRisk => BadgeVariant::Yellow,
            Rag::Blocked => BadgeVariant::Red,
        }
    }

    /// Upstream `RAG_ICON`.
    fn icon(self) -> &'static str {
        match self {
            Rag::OnTrack => outline::SUCCESS,
            Rag::AtRisk | Rag::Blocked => outline::WARNING,
        }
    }

    /// Upstream `RAG_FILL`: the data palette's anchors, so a bar and a slice share a red.
    fn fill(self) -> DataColor {
        match self {
            Rag::OnTrack => DataColor::Green,
            Rag::AtRisk => DataColor::Orange,
            Rag::Blocked => DataColor::Red,
        }
    }
}

/// Upstream `ReleasePhase`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReleasePhase {
    Build,
    Beta,
    Ga,
}

impl ReleasePhase {
    /// Upstream `PHASE_LABEL`.
    fn label(self) -> &'static str {
        match self {
            ReleasePhase::Build => "Build",
            ReleasePhase::Beta => "Beta",
            ReleasePhase::Ga => "GA",
        }
    }

    fn key(self) -> &'static str {
        match self {
            ReleasePhase::Build => "build",
            ReleasePhase::Beta => "beta",
            ReleasePhase::Ga => "ga",
        }
    }
}

/// Upstream `Milestone`: days on the shared timeline.
struct Milestone {
    name: &'static str,
    phase: ReleasePhase,
    start: f64,
    end: f64,
    status: Rag,
    date_label: &'static str,
}

/// Upstream `Workstream`.
#[derive(Clone)]
struct Workstream {
    id: &'static str,
    name: &'static str,
    owner: &'static str,
    phase: ReleasePhase,
    percent: u32,
    due: &'static str,
    status: Rag,
}

impl TableRecord for Workstream {
    fn value(&self, key: &str) -> TableValue {
        match key {
            "id" => self.id.into(),
            "name" => self.name.into(),
            "owner" => self.owner.into(),
            "percent" => self.percent.into(),
            "due" => self.due.into(),
            "status" => self.status.label().into(),
            _ => TableValue::Null,
        }
    }
}

/// Upstream `Risk`.
struct Risk {
    title: &'static str,
    workstream: &'static str,
    phase: ReleasePhase,
    severity: Rag,
    owner: &'static str,
    detail: &'static str,
}

/// Upstream `TIMELINE_DAYS`, `TIMELINE_TICK_STEP` and `PROJECT_DAY` (today).
const TIMELINE_DAYS: f64 = 90.;
const TIMELINE_TICK_STEP: f64 = 15.;
const PROJECT_DAY: f64 = 58.;

/// Upstream `TODAY_LABEL_SIZE` and `TODAY_LABEL_GAP`.
const TODAY_LABEL_SIZE: f32 = 11.;
const TODAY_LABEL_GAP: f32 = 5.;

/// Upstream `TASK_STATUS`: label, tasks, points (what sizes the arc) and color.
const TASK_STATUS: [(&str, u32, u32, DataColor); 5] = [
    ("Closed", 86, 190, DataColor::Blue),
    ("In progress", 24, 58, DataColor::Green),
    ("In review", 12, 24, DataColor::Orange),
    ("Blocked", 5, 22, DataColor::Red),
    ("Planned", 21, 26, DataColor::Neutral),
];

/// Upstream `MILESTONES`.
const MILESTONES: [Milestone; 7] = [
    Milestone {
        name: "Kickoff & scoping",
        phase: ReleasePhase::Build,
        start: 0.,
        end: 8.,
        status: Rag::OnTrack,
        date_label: "Apr 1 – Apr 9",
    },
    Milestone {
        name: "Architecture sign-off",
        phase: ReleasePhase::Build,
        start: 8.,
        end: 20.,
        status: Rag::OnTrack,
        date_label: "Apr 9 – Apr 21",
    },
    Milestone {
        name: "Feature complete",
        phase: ReleasePhase::Build,
        start: 20.,
        end: 44.,
        status: Rag::AtRisk,
        date_label: "Apr 21 – May 15",
    },
    Milestone {
        name: "Private beta",
        phase: ReleasePhase::Beta,
        start: 44.,
        end: 62.,
        status: Rag::AtRisk,
        date_label: "May 15 – Jun 2",
    },
    Milestone {
        name: "Bug bash & hardening",
        phase: ReleasePhase::Beta,
        start: 58.,
        end: 72.,
        status: Rag::Blocked,
        date_label: "May 29 – Jun 12",
    },
    Milestone {
        name: "GA readiness review",
        phase: ReleasePhase::Ga,
        start: 72.,
        end: 82.,
        status: Rag::OnTrack,
        date_label: "Jun 12 – Jun 22",
    },
    Milestone {
        name: "Public launch",
        phase: ReleasePhase::Ga,
        start: 82.,
        end: 90.,
        status: Rag::OnTrack,
        date_label: "Jun 22 – Jun 30",
    },
];

/// Upstream `WORKSTREAMS`.
const WORKSTREAMS: [Workstream; 8] = [
    Workstream {
        id: "w1",
        name: "Core platform",
        owner: "Priya Raman",
        phase: ReleasePhase::Build,
        percent: 100,
        due: "2026-04-21",
        status: Rag::OnTrack,
    },
    Workstream {
        id: "w2",
        name: "Data pipeline",
        owner: "Marcus Webb",
        phase: ReleasePhase::Build,
        percent: 92,
        due: "2026-05-15",
        status: Rag::AtRisk,
    },
    Workstream {
        id: "w3",
        name: "Web client",
        owner: "Ana Duarte",
        phase: ReleasePhase::Build,
        percent: 88,
        due: "2026-05-15",
        status: Rag::OnTrack,
    },
    Workstream {
        id: "w4",
        name: "Beta onboarding",
        owner: "Tom Okafor",
        phase: ReleasePhase::Beta,
        percent: 64,
        due: "2026-06-02",
        status: Rag::AtRisk,
    },
    Workstream {
        id: "w5",
        name: "Load & reliability",
        owner: "Dana Whitfield",
        phase: ReleasePhase::Beta,
        percent: 38,
        due: "2026-06-12",
        status: Rag::Blocked,
    },
    Workstream {
        id: "w6",
        name: "Docs & enablement",
        owner: "Sofia Marín",
        phase: ReleasePhase::Ga,
        percent: 55,
        due: "2026-06-22",
        status: Rag::OnTrack,
    },
    Workstream {
        id: "w7",
        name: "Launch marketing",
        owner: "Kenji Watanabe",
        phase: ReleasePhase::Ga,
        percent: 41,
        due: "2026-06-22",
        status: Rag::OnTrack,
    },
    Workstream {
        id: "w8",
        name: "Go-to-market ops",
        owner: "Lena Fischer",
        phase: ReleasePhase::Ga,
        percent: 30,
        due: "2026-06-30",
        status: Rag::AtRisk,
    },
];

/// Upstream `RISKS`.
const RISKS: [Risk; 3] = [
    Risk {
        title: "Load tests failing at 3x target concurrency",
        workstream: "Load & reliability",
        phase: ReleasePhase::Beta,
        severity: Rag::Blocked,
        owner: "Dana Whitfield",
        detail: "p99 latency degrades past SLO above 12k concurrent sessions. Root cause traced to connection-pool saturation; fix depends on the data-pipeline retry change landing first.",
    },
    Risk {
        title: "Data pipeline backfill slower than planned",
        workstream: "Data pipeline",
        phase: ReleasePhase::Build,
        severity: Rag::AtRisk,
        owner: "Marcus Webb",
        detail: "Historical backfill is tracking two days behind. Mitigation: parallelizing the backfill workers; feature-complete date at risk if not recovered this week.",
    },
    Risk {
        title: "Beta onboarding email deliverability",
        workstream: "Beta onboarding",
        phase: ReleasePhase::Beta,
        severity: Rag::AtRisk,
        owner: "Tom Okafor",
        detail: "Invite emails landing in spam for two enterprise domains. Working with IT to allowlist sending IPs before the private beta opens.",
    },
];

/// Upstream's `actualRemaining` and its total.
const BURNDOWN_ACTUAL: [f64; 13] = [
    320., 300., 286., 262., 240., 226., 210., 182., 150., 132., 96., 54., 20.,
];
const BURNDOWN_TOTAL: f64 = 320.;
const BURNDOWN_TICKS: [f64; 5] = [0., 3., 6., 9., 12.];

/// Upstream `BURNDOWN`: ideal and actual remaining points a week.
fn burndown() -> Vec<(f64, f64)> {
    let step = BURNDOWN_TOTAL / (BURNDOWN_ACTUAL.len() - 1) as f64;
    BURNDOWN_ACTUAL
        .iter()
        .enumerate()
        .map(|(i, actual)| (js_round(BURNDOWN_TOTAL - step * i as f64).max(0.), *actual))
        .collect()
}

/// Upstream `PROGRAM_STATUS`: the worst workstream wins.
fn program_status() -> Rag {
    if WORKSTREAMS.iter().any(|w| w.status == Rag::Blocked) {
        Rag::Blocked
    } else if WORKSTREAMS.iter().any(|w| w.status == Rag::AtRisk) {
        Rag::AtRisk
    } else {
        Rag::OnTrack
    }
}

/// Upstream's donut geometry.
const DONUT_SIZE: f32 = 208.;
const DONUT_OUTER_RADIUS: f64 = 104.;
const DONUT_INNER_RADIUS: f64 = 70.;

/// Upstream `DONUT_GAP_ANGLE`: 2 px of arc at the ring's middle, in degrees.
fn donut_gap_angle() -> f64 {
    2. / ((DONUT_OUTER_RADIUS + DONUT_INNER_RADIUS) / 2.) * (180. / PI)
}

/// Recharts' `Pie` sectors from noon clockwise (`startAngle={90} endAngle={-270}`) with
/// `paddingAngle` between them: each slice's start and end angle, in degrees.
fn donut_sectors() -> Vec<(f64, f64)> {
    let total: f64 = TASK_STATUS.iter().map(|s| f64::from(s.2)).sum();
    let pad = donut_gap_angle();
    let count = TASK_STATUS.iter().filter(|s| s.2 != 0).count() as f64;
    let real_total = 360. - count * pad;
    let mut sectors: Vec<(f64, f64)> = Vec::new();
    for (i, s) in TASK_STATUS.iter().enumerate() {
        let value = f64::from(s.2);
        let start = if i == 0 {
            90.
        } else {
            sectors[i - 1].1 - pad * if value != 0. { 1. } else { 0. }
        };
        sectors.push((start, start - value / total * real_total));
    }
    sectors
}

/// The phase a filter keeps (upstream `byPhase`).
fn in_phase(filter: &str, phase: ReleasePhase) -> bool {
    filter == "all" || filter == phase.key()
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

/// Upstream `PanelHeading`.
fn panel_heading(title: &'static str, hint: impl Into<SharedString>) -> AnyElement {
    Stack::vertical()
        .child(Heading::new(HeadingLevel::H3, title).accessibility_level(HeadingLevel::H2))
        .child(
            Text::new(hint)
                .text_type(TextType::Supporting)
                .color(TextColor::Secondary),
        )
        .into_any_element()
}

/// Upstream `PhaseEmptyState`.
fn phase_empty_state(noun: &'static str) -> AnyElement {
    EmptyState::new(format!("No {noun} in this phase"))
        .description(format!("Switch phases to see other {noun}."))
        .icon(icon(outline::FLAG).size(IconSize::Lg))
        .compact(true)
        .into_any_element()
}

/// Upstream's content column: full width up to 1440 px, centered.
fn column<E: Styled>(el: E) -> E {
    el.w_full().max_w(px(1440.)).mx_auto()
}

/// Upstream `WORKSTREAM_COLUMNS`.
fn workstream_columns() -> Vec<TableColumn<Workstream>> {
    vec![
        TableColumn::new("name")
            .header("Workstream")
            .width(proportional_min(1., 160.))
            .render_cell(|item: &Workstream, _, _| {
                Stack::vertical()
                    .gap(SpacingStep::S0)
                    .child(
                        Text::new(item.name)
                            .text_type(TextType::Body)
                            .weight(TextWeight::Semibold),
                    )
                    .child(
                        Text::new(item.phase.label())
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary),
                    )
                    .into_any_element()
            }),
        TableColumn::new("owner")
            .header("Owner")
            .width(proportional_min(1., 160.))
            .render_cell(|item: &Workstream, _, _| {
                Stack::horizontal()
                    .gap(SpacingStep::S2)
                    .v_align(StackAlign::Center)
                    .child(
                        Avatar::new(ElementId::Name(
                            format!("progress-owner-{}", item.id).into(),
                        ))
                        .name(item.owner)
                        .size(AvatarSize::Sm),
                    )
                    .child(Text::new(item.owner).text_type(TextType::Body))
                    .into_any_element()
            }),
        TableColumn::new("percent")
            .header("% complete")
            .width(proportional_min(2., 200.))
            .render_cell(|item: &Workstream, _, _| {
                Stack::vertical()
                    .gap(SpacingStep::S1)
                    .w_full()
                    .child(
                        ProgressBar::new(
                            ElementId::Name(format!("progress-percent-{}", item.id).into()),
                            format!("{} progress", item.name),
                        )
                        .value(f64::from(item.percent))
                        .max(100.)
                        .label_hidden(true),
                    )
                    .child(
                        Text::new(format!("{}%", item.percent))
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary),
                    )
                    .into_any_element()
            }),
        TableColumn::new("due")
            .header("Due")
            .width(proportional_min(1., 120.))
            .render_cell(|item: &Workstream, _, _| {
                // JavaScript reads a date-only ISO string as that day's UTC midnight;
                // Timestamp here takes instants, so the midnight is spelled out.
                Timestamp::new(
                    ElementId::Name(format!("progress-due-{}", item.id).into()),
                    TimestampValue::Iso(format!("{}T00:00:00Z", item.due).into()),
                )
                .format(TimestampFormat::Date)
                .into_any_element()
            }),
        TableColumn::new("status")
            .header("Status")
            .width(proportional_min(1., 120.))
            .render_cell(|item: &Workstream, _, _| {
                Badge::new(item.status.label())
                    .variant(item.status.badge())
                    .into_any_element()
            }),
    ]
}

/// Upstream `GANTT_MIN_HEIGHT` and `GANTT_ROW_HEIGHT`.
const GANTT_MIN_HEIGHT: f32 = 160.;
const GANTT_ROW_HEIGHT: f32 = 44.;
/// Upstream's Gantt `YAxis width` and `barCategoryGap`, and recharts' x axis height.
const GANTT_LABEL_WIDTH: f32 = 148.;
const GANTT_CATEGORY_GAP: f32 = 12.;
const X_AXIS_HEIGHT: f32 = 30.;

/// What the pointer is over: a Gantt row or a donut slice, and where it is.
#[derive(Clone, Copy, PartialEq)]
enum Hover {
    Milestone(usize),
    Slice(usize),
}

/// The page's state.
pub struct ProjectStatus {
    phase: SharedString,
    hover: Option<(Hover, Point<Pixels>)>,
    donut_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    burndown: Rc<[Datum]>,
    workstreams_shown: SharedString,
}

impl ProjectStatus {
    fn new() -> Self {
        ProjectStatus {
            phase: "all".into(),
            hover: None,
            donut_bounds: Rc::default(),
            burndown: burndown()
                .iter()
                .enumerate()
                .map(|(i, (ideal, actual))| {
                    Datum::new()
                        .with("week", i)
                        .with("label", format!("W{}", i + 1))
                        .with("ideal", *ideal)
                        .with("actual", *actual)
                })
                .collect(),
            workstreams_shown: SharedString::default(),
        }
    }

    fn set_hover(&mut self, hover: Option<(Hover, Point<Pixels>)>, cx: &mut Context<Self>) {
        if self.hover != hover {
            self.hover = hover;
            cx.notify();
        }
    }

    /// Upstream `GanttChart`: recharts' floating bars (a transparent offset and a colored
    /// duration), the day axis, vertical grid lines and today's dashed marker.
    fn gantt(
        &self,
        milestones: &[&'static Milestone],
        t: &rustryx::theme::Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let height = GANTT_MIN_HEIGHT.max(milestones.len() as f32 * GANTT_ROW_HEIGHT);
        let top = TODAY_LABEL_SIZE + TODAY_LABEL_GAP;
        let plot_height = height - top - 4. - X_AXIS_HEIGHT;
        let band = plot_height / milestones.len().max(1) as f32;
        let ticks: Vec<f64> = (0..=(TIMELINE_DAYS / TIMELINE_TICK_STEP) as usize)
            .map(|i| i as f64 * TIMELINE_TICK_STEP)
            .collect();
        let at = |day: f64| relative((day / TIMELINE_DAYS) as f32);
        let label_style = t.text.supporting;
        let neutral = t.color.data_neutral;
        let this = cx.entity();
        let rows = milestones.iter().enumerate().map(|(i, m)| {
            let this = this.clone();
            let hovered = matches!(self.hover, Some((Hover::Milestone(h), _)) if h == i);
            div()
                .id(("progress-gantt-row", i))
                .flex()
                .items_center()
                .h(px(band))
                .when(hovered, |el| el.bg(t.color.border))
                .on_mouse_move(move |e, _, cx| {
                    this.update(cx, |s, cx| {
                        s.set_hover(Some((Hover::Milestone(i), e.position)), cx)
                    })
                })
                .child(
                    div()
                        .w(px(GANTT_LABEL_WIDTH))
                        .flex_none()
                        .pr(px(8.))
                        .flex()
                        .justify_end()
                        .text_style(&label_style)
                        .text_color(t.color.text_secondary)
                        .child(m.name),
                )
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .h(px((band - 2. * GANTT_CATEGORY_GAP).max(1.)))
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left(at(m.start))
                                .w(at(m.end - m.start))
                                .rounded(px(4.))
                                .bg(m.status.fill().token(t)),
                        ),
                )
        });
        let plot_overlay = div()
            .absolute()
            .top(px(top))
            .bottom(px(4. + X_AXIS_HEIGHT))
            .left(px(GANTT_LABEL_WIDTH))
            .right_0()
            .children(ticks.iter().map(|tick| {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(at(*tick))
                    .w(px(1.))
                    .bg(t.color.border)
            }))
            // Today: a dashed neutral line, its label above the plot.
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(at(PROJECT_DAY))
                    .w(px(1.))
                    .border_l_1()
                    .border_dashed()
                    .border_color(neutral),
            )
            .child(
                div()
                    .absolute()
                    .top(px(-(TODAY_LABEL_SIZE + TODAY_LABEL_GAP)))
                    .left(at(PROJECT_DAY))
                    .child(
                        div()
                            .relative()
                            .left(px(-30.))
                            .w(px(60.))
                            .flex()
                            .justify_center()
                            .text_size(px(TODAY_LABEL_SIZE))
                            .line_height(px(TODAY_LABEL_SIZE))
                            .text_color(neutral)
                            .child("Today"),
                    ),
            );
        let axis = div()
            .relative()
            .h(px(X_AXIS_HEIGHT))
            .ml(px(GANTT_LABEL_WIDTH))
            .text_style(&label_style)
            .text_color(t.color.text_secondary)
            .children(ticks.iter().map(|tick| {
                div().absolute().top(px(8.)).left(at(*tick)).child(
                    div()
                        .relative()
                        .left(px(-20.))
                        .w(px(40.))
                        .flex()
                        .justify_center()
                        .child(format!("D{tick}")),
                )
            }));
        let tip = match self.hover {
            Some((Hover::Milestone(i), at)) => milestones.get(i).map(|m| {
                tip_card(
                    at,
                    Stack::vertical()
                        .gap(SpacingStep::S1)
                        .child(
                            Text::new(m.name)
                                .text_type(TextType::Body)
                                .weight(TextWeight::Semibold),
                        )
                        .child(
                            Text::new(format!("{} \u{b7} {}", m.date_label, m.phase.label()))
                                .text_type(TextType::Supporting)
                                .color(TextColor::Secondary),
                        )
                        .into_any_element(),
                    t,
                )
            }),
            _ => None,
        };
        let leave = cx.entity();
        Stack::vertical()
            .gap(SpacingStep::S3)
            .child(
                // A chart keeps its axes in every reading direction.
                div()
                    .id("progress-gantt")
                    .relative()
                    .h(px(height))
                    .pt(px(top))
                    .pb(px(4.))
                    .pl(px(8.))
                    .pr(px(16.))
                    .on_hover(move |inside, _, cx| {
                        if !*inside {
                            leave.update(cx, |s, cx| s.set_hover(None, cx))
                        }
                    })
                    .child(
                        div()
                            .relative()
                            .size_full()
                            .child(div().flex().flex_col().children(rows))
                            .child(axis)
                            .child(plot_overlay),
                    )
                    .children(tip),
            )
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S4)
                    .v_align(StackAlign::Center)
                    .wrap(StackWrap::Wrap)
                    .child(legend_item(
                        Rag::OnTrack.fill().token(t),
                        Rag::OnTrack.label(),
                    ))
                    .child(legend_item(
                        Rag::AtRisk.fill().token(t),
                        Rag::AtRisk.label(),
                    ))
                    .child(legend_item(
                        Rag::Blocked.fill().token(t),
                        Rag::Blocked.label(),
                    )),
            )
            .into_any_element()
    }

    /// Upstream `TaskProgressDonut`: the ring at a fixed size and its key.
    fn donut(&self, t: &rustryx::theme::Tokens, cx: &mut Context<Self>) -> AnyElement {
        let sectors = donut_sectors();
        let colors: Vec<Hsla> = TASK_STATUS.iter().map(|s| s.3.token(t)).collect();
        let bounds_slot = self.donut_bounds.clone();
        let ring = canvas(move |bounds, _, _| bounds_slot.set(Some(bounds)), {
            let sectors = sectors.clone();
            move |bounds, _, window, _| {
                let c = bounds.center();
                let (cx0, cy0) = (f64::from(c.x), f64::from(c.y));
                let at = |r: f64, deg: f64| {
                    let a = deg.to_radians();
                    point(
                        px((cx0 + r * a.cos()) as f32),
                        px((cy0 - r * a.sin()) as f32),
                    )
                };
                for ((start, end), color) in sectors.iter().zip(colors.iter()) {
                    let steps = ((start - end).abs() / 2.).ceil().max(2.) as usize;
                    let mut path = PathBuilder::fill();
                    path.move_to(at(DONUT_OUTER_RADIUS, *start));
                    for k in 1..=steps {
                        path.line_to(at(
                            DONUT_OUTER_RADIUS,
                            start + (end - start) * k as f64 / steps as f64,
                        ));
                    }
                    for k in (0..=steps).rev() {
                        path.line_to(at(
                            DONUT_INNER_RADIUS,
                            start + (end - start) * k as f64 / steps as f64,
                        ));
                    }
                    path.close();
                    if let Ok(path) = path.build() {
                        window.paint_path(path, *color);
                    }
                }
            }
        })
        .size_full();
        let this = cx.entity();
        let leave = cx.entity();
        let bounds_slot = self.donut_bounds.clone();
        let frame = div()
            .id("progress-donut")
            .relative()
            .w(px(DONUT_SIZE))
            .h(px(DONUT_SIZE))
            .flex_none()
            .child(ring)
            .on_mouse_move(move |e, _, cx| {
                let slice = bounds_slot.get().and_then(|b| {
                    let c = b.center();
                    let (dx, dy) = (f64::from(e.position.x - c.x), f64::from(c.y - e.position.y));
                    let r = dx.hypot(dy);
                    if !(DONUT_INNER_RADIUS..=DONUT_OUTER_RADIUS).contains(&r) {
                        return None;
                    }
                    let mut deg = dy.atan2(dx).to_degrees();
                    // Sectors run from 90 down to -270.
                    if deg > 90. {
                        deg -= 360.;
                    }
                    sectors
                        .iter()
                        .position(|(start, end)| deg <= *start && deg >= *end)
                });
                this.update(cx, |s, cx| {
                    s.set_hover(slice.map(|i| (Hover::Slice(i), e.position)), cx)
                })
            })
            .on_hover(move |inside, _, cx| {
                if !*inside {
                    leave.update(cx, |s, cx| s.set_hover(None, cx))
                }
            });
        let total: u32 = TASK_STATUS.iter().map(|s| s.2).sum();
        let tip = match self.hover {
            Some((Hover::Slice(i), at)) => {
                TASK_STATUS.get(i).map(|(label, tasks, points, color)| {
                    tip_card(
                        at,
                        Stack::vertical()
                            .gap(SpacingStep::S1)
                            .child(legend_item(color.token(t), *label))
                            .child(
                                Text::new(format!(
                                    "{}% \u{b7} {points} pts \u{b7} {tasks} tasks",
                                    js_round(f64::from(*points) / f64::from(total) * 100.)
                                ))
                                .text_type(TextType::Supporting)
                                .color(TextColor::Secondary)
                                .tabular_numbers(true),
                            )
                            .into_any_element(),
                        t,
                    )
                })
            }
            _ => None,
        };
        Stack::horizontal()
            .gap(SpacingStep::S8)
            .v_align(StackAlign::Center)
            .wrap(StackWrap::Wrap)
            .child(frame)
            .children(tip)
            // A key, not a table: each slice's figures are in its tooltip.
            .child(
                Stack::vertical().gap(SpacingStep::S2).children(
                    TASK_STATUS
                        .iter()
                        .map(|(label, _, _, color)| legend_item(color.token(t), *label)),
                ),
            )
            .into_any_element()
    }

    /// Upstream `BurndownChart`.
    fn burndown_chart(&self, t: &rustryx::theme::Tokens) -> AnyElement {
        let ideal_color = t.color.data_neutral;
        let actual_color = t.color.data_categorical_blue;
        let y_ticks = nice_ticks(0., BURNDOWN_TOTAL, 5, true);
        let (lo, hi) = (y_ticks[0], y_ticks[y_ticks.len() - 1]);
        let last = (BURNDOWN_ACTUAL.len() - 1) as f64;
        let tooltip = ChartTooltip::new().render(|x, rows, _, _| {
            let week = x
                .and_then(ChartValue::finite)
                .map_or(String::new(), |i| format!("W{}", i as usize + 1));
            let rows: Vec<TipRow> = rows
                .iter()
                .map(|r| {
                    let v = r
                        .value
                        .as_ref()
                        .map_or_else(SharedString::default, ChartValue::to_js_string);
                    (r.color, r.label.clone(), format!("{v} pts").into())
                })
                .collect();
            Some(tooltip_card(week, rows))
        });
        Stack::vertical()
            .gap(SpacingStep::S3)
            .child(
                Chart::new("progress-burndown", self.burndown.clone(), "week")
                    .height(f64::from(DONUT_SIZE))
                    // Recharts' margin with the 64 px y axis and the 30 px x axis inside it.
                    .margin(
                        MarginOverride::default()
                            .top(16.)
                            .right(4.)
                            .bottom(34.)
                            .left(68.),
                    )
                    .x_domain(0., last)
                    .y_domain(lo, hi)
                    .series(grid_lines(&y_ticks, t.color.border))
                    .series([
                        line(
                            "ideal",
                            LineOptions::new()
                                .label("Ideal")
                                .color(ideal_color)
                                .stroke_width(1.)
                                .stroke_dasharray(vec![4., 4.]),
                        ),
                        line(
                            "actual",
                            LineOptions::new()
                                .label("Actual")
                                .color(actual_color)
                                .stroke_width(2.),
                        ),
                    ])
                    .axis(
                        recharts_axis(AxisPosition::Bottom, (0., last), &BURNDOWN_TICKS, |v| {
                            format!("W{}", v as usize + 1).into()
                        })
                        .show_axis_line(false),
                    )
                    .axis(recharts_axis(AxisPosition::Left, (lo, hi), &y_ticks, |v| {
                        format!(
                            "{} pts",
                            rustryx::charts::js_string(Some(&ChartValue::Number(v)))
                        )
                        .into()
                    }))
                    .tooltip_config(tooltip),
            )
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S4)
                    .v_align(StackAlign::Center)
                    .wrap(StackWrap::Wrap)
                    .child(legend_item(actual_color, "Actual remaining"))
                    .child(legend_item(ideal_color, "Ideal burndown")),
            )
            .into_any_element()
    }
}

/// A chart tooltip card beside the pointer (upstream's recharts `Card padding={3}`).
fn tip_card(at: Point<Pixels>, body: AnyElement, t: &rustryx::theme::Tokens) -> AnyElement {
    deferred(
        anchored()
            .position(at + point(px(12.), px(12.)))
            .snap_to_window()
            .child(
                Card::new()
                    .padding(SpacingStep::S3)
                    .shadow_token(&t.shadow.med)
                    .child(body),
            ),
    )
    .with_priority(1)
    .into_any_element()
}

/// Upstream `RiskRow`: the row, and its detail in a hover card below it (upstream
/// `useHoverCard` on the row itself, a tab stop so the detail is reachable by keyboard).
fn risk_row(index: usize, risk: &'static Risk, window: &mut Window, cx: &mut App) -> AnyElement {
    let card = use_hover_card(
        ("progress-risk", index),
        HoverCardOptions {
            placement: Placement::Below,
            alignment: LayerAlign::Start,
            focus_trigger: FocusTrigger::Always,
            ..HoverCardOptions::default()
        },
        window,
        cx,
    );
    let focus = window
        .use_keyed_state(("progress-risk-focus", index), cx, |_, cx| {
            cx.focus_handle().tab_stop(true)
        })
        .read(cx)
        .clone();
    let content: HoverCardContentFn = Rc::new(move |_, _| {
        Stack::vertical()
            .gap(SpacingStep::S2)
            .max_w(px(320.))
            .child(
                Text::new(risk.title)
                    .text_type(TextType::Body)
                    .weight(TextWeight::Semibold),
            )
            .child(
                Text::new(risk.detail)
                    .text_type(TextType::Supporting)
                    .color(TextColor::Secondary),
            )
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S2)
                    .v_align(StackAlign::Center)
                    .child(
                        Avatar::new(("progress-risk-owner", index))
                            .name(risk.owner)
                            .size(AvatarSize::Sm),
                    )
                    .child(
                        Text::new(risk.owner)
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary),
                    ),
            )
            .into_any_element()
    });
    let attach = card.attachment(Some(&focus), content, window, cx);
    attach
        .apply(
            div()
                .id(("progress-risk-trigger", index))
                .track_focus(&focus)
                .child(
                    ListItem::new(("progress-risk-row", index), risk.title)
                        .description(format!(
                            "{} \u{b7} {} \u{b7} {}",
                            risk.workstream,
                            risk.phase.label(),
                            risk.owner
                        ))
                        .end_content(
                            Badge::new(risk.severity.label()).variant(risk.severity.badge()),
                        ),
                ),
        )
        .into_any_element()
}

impl Render for ProjectStatus {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        let this = cx.entity();
        let phase = self.phase.clone();
        let milestones: Vec<&'static Milestone> = MILESTONES
            .iter()
            .filter(|m| in_phase(&phase, m.phase))
            .collect();
        let workstreams: Rc<[Workstream]> = WORKSTREAMS
            .iter()
            .filter(|w| in_phase(&phase, w.phase))
            .cloned()
            .collect();
        let risks: Vec<(usize, &'static Risk)> = RISKS
            .iter()
            .enumerate()
            .filter(|(_, r)| in_phase(&phase, r.phase))
            .collect();
        let status = program_status();
        let header = LayoutHeader::new()
            .padding(SpacingStep::S6)
            .has_divider(true)
            .child(column(
                Stack::horizontal()
                    .gap(SpacingStep::S3)
                    .v_align(StackAlign::Center)
                    .h_align(StackAlign::Between)
                    .wrap(StackWrap::Wrap)
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S1)
                            .child(Heading::new(HeadingLevel::H1, "Aurora Launch"))
                            .child(
                                Stack::horizontal()
                                    .gap(SpacingStep::S2)
                                    .v_align(StackAlign::Center)
                                    .child(
                                        Text::new("Target GA \u{b7}")
                                            .text_type(TextType::Body)
                                            .color(TextColor::Secondary),
                                    )
                                    .child(
                                        Timestamp::new(
                                            "progress-target",
                                            TimestampValue::Iso("2026-06-30T00:00:00Z".into()),
                                        )
                                        .format(TimestampFormat::Date)
                                        .text_type(TextType::Body)
                                        .color(TextColor::Secondary),
                                    )
                                    .child(
                                        Badge::new(status.label())
                                            .variant(status.badge())
                                            .icon(icon(status.icon()).size(IconSize::Sm)),
                                    ),
                            ),
                    )
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S2)
                            .wrap(StackWrap::Wrap)
                            .child(
                                SegmentedControl::new(
                                    "progress-phase",
                                    "Release phase",
                                    self.phase.clone(),
                                )
                                .on_change(move |v, _, cx| {
                                    this.update(cx, |s, cx| {
                                        s.phase = v;
                                        s.hover = None;
                                        cx.notify();
                                    })
                                })
                                .item(SegmentedControlItem::new("all", "All"))
                                .item(SegmentedControlItem::new("build", "Build"))
                                .item(SegmentedControlItem::new("beta", "Beta"))
                                .item(SegmentedControlItem::new("ga", "GA")),
                            )
                            .child(
                                Button::new("progress-export", "Export status")
                                    .variant(ButtonVariant::Secondary)
                                    .icon(icon(outline::DOWNLOAD).size(IconSize::Sm))
                                    .on_click(|_, window, cx| {
                                        // Demo only: replace this toast with the call that performs the action.
                                        toast(
                                            "Demo: the program status would export here",
                                            "export-status",
                                            window,
                                            cx,
                                        )
                                    }),
                            ),
                    ),
            ));
        let gantt = if milestones.is_empty() {
            phase_empty_state("milestones")
        } else {
            self.gantt(&milestones, t, cx)
        };
        let risks_panel = Stack::vertical()
            .gap(SpacingStep::S4)
            .child(panel_heading(
                "Blockers & risks",
                "Hover or focus a row for detail",
            ))
            .child(if risks.is_empty() {
                EmptyState::new("No open blockers or risks")
                    .description("Nothing flagged for the selected phase. Keep it up.")
                    .icon(
                        icon(outline::SUCCESS)
                            .size(IconSize::Lg)
                            .color(IconColor::Success),
                    )
                    .compact(true)
                    .into_any_element()
            } else {
                List::new("progress-risks")
                    .dividers(true)
                    .children(risks.iter().map(|(i, r)| risk_row(*i, r, window, cx)))
                    .into_any_element()
            });
        let task_count: u32 = TASK_STATUS.iter().map(|s| s.1).sum();
        let task_points: u32 = TASK_STATUS.iter().map(|s| s.2).sum();
        let shown = workstreams.len();
        let workstream_table = if workstreams.is_empty() {
            phase_empty_state("workstreams")
        } else {
            // The table is its stack's last child (CSS `:last-child`), not its section's first.
            provide(
                ContainerChild {
                    first: false,
                    last: true,
                },
                Table::new("progress-workstreams")
                    .data(workstreams)
                    .columns(workstream_columns())
                    .id_key("id")
                    .density(TableDensity::Balanced)
                    .dividers(TableDividers::Rows)
                    .hover(true),
            )
            .into_any_element()
        };
        self.workstreams_shown = format!("{shown} of {}", WORKSTREAMS.len()).into();
        Layout::new()
            .height(LayoutHeight::Fill)
            .header(header)
            .content(
                LayoutContent::new("progress-content")
                    .role(Role::Main)
                    .padding(SpacingStep::S0)
                    .pb(t.spacing.s10)
                    .child(
                        Section::new().padding(SpacingStep::S6).dividers([SectionSide::Bottom]).child(column(
                            Stack::vertical()
                                .gap(SpacingStep::S6)
                                .child(section_heading("Milestone timeline", format!("Project days 0\u{2013}{TIMELINE_DAYS} \u{b7} dashed line marks today")))
                                .child(gantt),
                        )),
                    )
                    .child(
                        Section::new()
                            .padding(SpacingStep::S6)
                            .padding_block(SpacingStep::S10)
                            .dividers([SectionSide::Bottom])
                            .child(column(
                                Grid::new(GridColumns::Responsive { min_width: px(320.), max: Some(3), repeat: GridRepeat::Fill })
                                    .id("progress-summary")
                                    .gap(SpacingStep::S10)
                                    .child(
                                        Stack::vertical()
                                            .gap(SpacingStep::S5)
                                            .child(panel_heading("Overall progress", format!("{task_count} tasks \u{b7} {task_points} story points")))
                                            .child(self.donut(t, cx)),
                                    )
                                    .child(
                                        Stack::vertical()
                                            .gap(SpacingStep::S5)
                                            .child(panel_heading("Scope burndown", format!("Remaining story points \u{b7} {} weeks", BURNDOWN_ACTUAL.len())))
                                            .child(self.burndown_chart(t)),
                                    )
                                    .child(risks_panel),
                            )),
                    )
                    .child(
                        Section::new().padding(SpacingStep::S6).padding_block(SpacingStep::S10).child(column(
                            Stack::vertical()
                                .gap(SpacingStep::S6)
                                .child(section_heading("Workstreams", self.workstreams_shown.clone()))
                                .child(workstream_table),
                        )),
                    ),
            )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-dashboard-progress", cx, |_, _| {
            ProjectStatus::new()
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Upstream `BURNDOWN` (computed under Node: the ideal line rounded per week).
    #[test]
    fn burndown_matches_upstream() {
        let want: [(f64, f64); 13] = [
            (320., 320.),
            (293., 300.),
            (267., 286.),
            (240., 262.),
            (213., 240.),
            (187., 226.),
            (160., 210.),
            (133., 182.),
            (107., 150.),
            (80., 132.),
            (53., 96.),
            (27., 54.),
            (0., 20.),
        ];
        assert_eq!(burndown(), want);
        assert_eq!(program_status(), Rag::Blocked);
    }

    /// Recharts' pie geometry: slices from noon clockwise, a gap between each, the ring
    /// closing on itself.
    #[test]
    fn donut_sectors_fill_the_ring_with_gaps() {
        let sectors = donut_sectors();
        let pad = donut_gap_angle();
        assert_eq!(sectors[0].0, 90.);
        for pair in sectors.windows(2) {
            assert!((pair[0].1 - pair[1].0 - pad).abs() < 1e-9);
        }
        assert!((sectors[4].1 - (-270. + pad)).abs() < 1e-9);
    }
}

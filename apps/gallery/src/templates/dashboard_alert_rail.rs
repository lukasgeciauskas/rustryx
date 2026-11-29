//! Upstream template `dashboard-alert-rail` ("Service Monitoring Dashboard"): a live-ops service
//! health monitor: a header with a live status, a time window (1h, 1d, 7d), environment
//! and region selectors; status-colored KPI tiles with sparklines; latency and regional
//! traffic line charts; a 90-day uptime strip per service; and a triage rail (active
//! alerts over a worst-first service breakdown, with headers that pin while the rail
//! scrolls) that folds into the content as two cards at 1024 px and below.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, ElementId, Hsla, IntoElement, ParentElement, Render, Role,
    SharedString, Styled, Window, div, prelude::*, px,
};
use rustryx::charts::{
    AxisPosition, Chart, ChartTooltip, CurveType, Datum, LineOptions, MarginOverride, YBaseline,
    line,
};
use rustryx::components::containers::{Card, EmptyState};
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::item::ItemDensity;
use rustryx::components::layout::{
    Divider, Grid, GridColumns, GridRepeat, Layout, LayoutContent, LayoutHeader, LayoutHeight,
    LayoutPanel, SpacingStep, Stack, StackAlign, StackItem, StackItemSize, StackWrap,
};
use rustryx::components::list::{List, ListItem};
use rustryx::components::segmented::{SegmentedControl, SegmentedControlItem};
use rustryx::components::selector::Selector;
use rustryx::components::status::{Badge, BadgeVariant, StatusDot, StatusDotVariant};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType, TextWeight};
use rustryx::components::time::{Timestamp, TimestampFormat, TimestampValue};
use rustryx::components::token::{Token, TokenColor};
use rustryx::prelude::ElementSize;
use rustryx::theme::authoring::js::{js_number_to_string, js_round};

use super::icons::{icon, outline, solid24};
use super::kit::{
    TipRow, grid_lines, locale_int, nice_ticks, recharts_axis, selector_options, to_fixed,
    tooltip_card,
};
use super::max_width;

// V8's `Math.sin`, which the rustryx-lab charts carry: upstream's noise multiplies the sine
// by 43,758, so a platform libm's last-place difference would move the series.
#[allow(dead_code)]
#[path = "../../../../crates/rustryx-lab/src/trig.rs"]
mod trig;

/// Upstream `TimeWindow`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TimeWindow {
    Hour,
    Day,
    Week,
}

impl TimeWindow {
    fn key(self) -> &'static str {
        match self {
            TimeWindow::Hour => "1h",
            TimeWindow::Day => "1d",
            TimeWindow::Week => "7d",
        }
    }

    fn from_key(key: &str) -> Self {
        match key {
            "1h" => TimeWindow::Hour,
            "7d" => TimeWindow::Week,
            _ => TimeWindow::Day,
        }
    }

    /// Upstream `SPARK_LEN`: every window stays densely sampled.
    fn spark_len(self) -> usize {
        match self {
            TimeWindow::Hour => 60,
            TimeWindow::Day => 90,
            TimeWindow::Week => 120,
        }
    }
}

/// Upstream `Environment`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Env {
    Production,
    Staging,
    Development,
}

impl Env {
    /// Upstream `ENV_OPTIONS`.
    const OPTIONS: [(&'static str, &'static str); 3] = [
        ("production", "Production"),
        ("staging", "Staging"),
        ("development", "Development"),
    ];

    fn key(self) -> &'static str {
        match self {
            Env::Production => "production",
            Env::Staging => "staging",
            Env::Development => "development",
        }
    }

    fn from_key(key: &str) -> Self {
        match key {
            "staging" => Env::Staging,
            "development" => Env::Development,
            _ => Env::Production,
        }
    }

    fn label(self) -> &'static str {
        Self::OPTIONS
            .iter()
            .find(|(k, _)| *k == self.key())
            .map_or("", |(_, l)| l)
    }

    /// Upstream `ENV_FACTOR`: staging and dev carry a fraction of prod's load.
    fn factor(self) -> f64 {
        match self {
            Env::Production => 1.,
            Env::Staging => 0.16,
            Env::Development => 0.04,
        }
    }

    /// Upstream `ENV_LATENCY_FACTOR`.
    fn latency_factor(self) -> f64 {
        match self {
            Env::Production => 1.,
            Env::Staging => 0.82,
            Env::Development => 0.7,
        }
    }

    /// Upstream `UPTIME_ENV_RISK`.
    fn uptime_risk(self) -> f64 {
        match self {
            Env::Production => 1.,
            Env::Staging => 1.6,
            Env::Development => 3.,
        }
    }
}

/// Upstream `REGION_OPTIONS`.
const REGION_OPTIONS: [(&str, &str); 5] = [
    ("all", "All regions"),
    ("us-east-1", "us-east-1"),
    ("us-west-2", "us-west-2"),
    ("eu-west-1", "eu-west-1"),
    ("ap-southeast-1", "ap-southeast-1"),
];

/// Upstream `HealthStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Health {
    Healthy,
    Warning,
    Critical,
}

impl Health {
    /// Upstream `STATUS_DOT`.
    fn dot(self) -> StatusDotVariant {
        match self {
            Health::Healthy => StatusDotVariant::Success,
            Health::Warning => StatusDotVariant::Warning,
            Health::Critical => StatusDotVariant::Error,
        }
    }

    /// Upstream `STATUS_LABEL`.
    fn label(self) -> &'static str {
        match self {
            Health::Healthy => "Healthy",
            Health::Warning => "Degraded",
            Health::Critical => "Down",
        }
    }

    /// The value upstream stores, which an alert's dot reads as its label.
    fn key(self) -> &'static str {
        match self {
            Health::Healthy => "healthy",
            Health::Warning => "warning",
            Health::Critical => "critical",
        }
    }

    /// Upstream `SEVERITY_RANK`.
    fn rank(self) -> u8 {
        match self {
            Health::Critical => 0,
            Health::Warning => 1,
            Health::Healthy => 2,
        }
    }

    /// Upstream `STATUS_STROKE`.
    fn stroke(self, t: &rustryx::theme::Tokens) -> Hsla {
        match self {
            Health::Healthy => t.color.text_success,
            Health::Warning => t.color.text_warning,
            Health::Critical => t.color.text_error,
        }
    }

    /// Upstream `UPTIME_STATUS_RISK`.
    fn uptime_risk(self) -> f64 {
        match self {
            Health::Healthy => 1.,
            Health::Warning => 3.5,
            Health::Critical => 7.,
        }
    }

    /// Upstream `UPTIME_TODAY`: the strip's last bar agrees with the page.
    fn today(self) -> Uptime {
        match self {
            Health::Healthy => Uptime::Operational,
            Health::Warning => Uptime::Degraded,
            Health::Critical => Uptime::Down,
        }
    }
}

/// Upstream `hashNoise`: pseudo-noise in [0, 1), a hash rather than a PRNG.
fn hash_noise(i: f64, seed: f64) -> f64 {
    let x = trig::js_sin(i * 127.1 + seed * 311.7) * 43_758.545_3;
    x - x.floor()
}

/// Upstream `jitter`: signed wobble in [-1, 1).
fn jitter(i: f64, seed: f64) -> f64 {
    hash_noise(i, seed) * 2. - 1.
}

/// Upstream `burstAt`: a sparse heavy-tail burst, zero most of the time.
fn burst_at(i: f64, seed: f64, rate: f64) -> f64 {
    let gate = hash_noise(i, seed);
    if gate < 1. - rate {
        return 0.;
    }
    let t = (gate - (1. - rate)) / rate;
    t * t
}

/// One sample of upstream's `SeriesPoint`.
#[derive(Clone, Debug, PartialEq)]
struct Point {
    label: String,
    /// p50, p95, p99, us-east-1, us-west-2 and eu-west-1.
    values: [f64; 6],
}

/// Upstream `WindowSeries`.
struct WindowSeries {
    points: Vec<Point>,
    ticks: Vec<usize>,
}

/// Upstream `buildWindow`: a diurnal baseline under jitter, with sparse bursts and a
/// latency spike mid-window to match the SEV2 alert in the rail.
fn build_window(kind: TimeWindow) -> WindowSeries {
    const DAY_LABELS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let (n, step_sec, cycles) = match kind {
        TimeWindow::Hour => (120usize, 30usize, 1.2),
        TimeWindow::Day => (144, 600, 2.),
        TimeWindow::Week => (168, 3600, 7.),
    };
    let spike_center = js_round(n as f64 * 0.62);
    let spike_width = 3f64.max(js_round(n as f64 * 0.05));
    let points: Vec<Point> = (0..n)
        .map(|i| {
            let fi = i as f64;
            let phase = (fi / n as f64) * std::f64::consts::PI * 2. * cycles;
            let diurnal = trig::js_sin(phase);
            let diurnal2 = trig::js_sin(phase + 1.1);
            let diurnal3 = trig::js_sin(phase + 2.3);
            let dist = (fi - spike_center).abs();
            let spike = if dist <= spike_width {
                (1. - dist / (spike_width + 1.)) * 170.
            } else {
                0.
            };
            let burst = burst_at(fi, 3.1, 0.14);
            let p50 = 46. + 9. * diurnal + spike * 0.15 + burst * 11. + jitter(fi, 1.) * 4.;
            let p95 = 158. + 38. * diurnal + spike * 0.6 + burst * 58. + jitter(fi, 2.) * 15.;
            let p99 = 312. + 88. * diurnal + spike * 1.6 + burst * 195. + jitter(fi, 3.) * 38.;
            let pulse = burst_at(fi, 7.3, 0.18) - burst_at(fi, 9.7, 0.12);
            let useast = 9200. + 2600. * diurnal + pulse * 1500. + jitter(fi, 11.) * 520.;
            let uswest = 6100. + 1500. * diurnal2 + pulse * 900. + jitter(fi, 13.) * 380.;
            let euwest = 3900. + 1200. * diurnal3 + pulse * 620. + jitter(fi, 17.) * 260.;
            let total_min = i * step_sec / 60;
            let label = if kind == TimeWindow::Week {
                DAY_LABELS[(total_min / (60 * 24)) % 7].to_string()
            } else {
                format!("{:02}:{:02}", (total_min / 60) % 24, total_min % 60)
            };
            Point {
                label,
                values: [p50, p95, p99, useast, uswest, euwest].map(js_round),
            }
        })
        .collect();
    // A fixed handful of ticks, so dense sampling can't crowd the axis.
    let ticks = if kind == TimeWindow::Week {
        let per_day = js_round((60 * 60 * 24) as f64 / step_sec as f64) as usize;
        (0..7).map(|d| d * per_day).collect()
    } else {
        (0..6)
            .map(|k| js_round(k as f64 / 5. * (n - 1) as f64) as usize)
            .collect()
    };
    WindowSeries { points, ticks }
}

/// Upstream `Kpi`.
struct Kpi {
    key: &'static str,
    label: &'static str,
    value: &'static str,
    status: Health,
    status_label: &'static str,
    delta: &'static str,
    /// Whether the delta's direction is good: the arrow and its color.
    delta_positive: bool,
}

/// Upstream `KPI_BY_ENV`: production, staging, development.
const KPI_BY_ENV: [[Kpi; 4]; 3] = [
    [
        Kpi {
            key: "health",
            label: "Overall health",
            value: "98.6%",
            status: Health::Healthy,
            status_label: "Healthy",
            delta: "+0.3%",
            delta_positive: true,
        },
        Kpi {
            key: "error",
            label: "Error rate",
            value: "1.84%",
            status: Health::Warning,
            status_label: "Elevated",
            delta: "+0.9%",
            delta_positive: false,
        },
        Kpi {
            key: "latency",
            label: "p99 latency",
            value: "512 ms",
            status: Health::Warning,
            status_label: "Above target",
            delta: "+84 ms",
            delta_positive: false,
        },
        Kpi {
            key: "availability",
            label: "Availability",
            value: "99.98%",
            status: Health::Healthy,
            status_label: "Operational",
            delta: "+0.01%",
            delta_positive: true,
        },
    ],
    [
        Kpi {
            key: "health",
            label: "Overall health",
            value: "99.4%",
            status: Health::Healthy,
            status_label: "Healthy",
            delta: "+0.1%",
            delta_positive: true,
        },
        Kpi {
            key: "error",
            label: "Error rate",
            value: "0.42%",
            status: Health::Healthy,
            status_label: "Nominal",
            delta: "-0.2%",
            delta_positive: true,
        },
        Kpi {
            key: "latency",
            label: "p99 latency",
            value: "338 ms",
            status: Health::Healthy,
            status_label: "Within target",
            delta: "-12 ms",
            delta_positive: true,
        },
        Kpi {
            key: "availability",
            label: "Availability",
            value: "99.95%",
            status: Health::Healthy,
            status_label: "Operational",
            delta: "0.00%",
            delta_positive: true,
        },
    ],
    [
        Kpi {
            key: "health",
            label: "Overall health",
            value: "96.1%",
            status: Health::Warning,
            status_label: "Flaky",
            delta: "-1.8%",
            delta_positive: false,
        },
        Kpi {
            key: "error",
            label: "Error rate",
            value: "3.10%",
            status: Health::Critical,
            status_label: "High",
            delta: "+1.4%",
            delta_positive: false,
        },
        Kpi {
            key: "latency",
            label: "p99 latency",
            value: "274 ms",
            status: Health::Healthy,
            status_label: "Within target",
            delta: "-30 ms",
            delta_positive: true,
        },
        Kpi {
            key: "availability",
            label: "Availability",
            value: "99.20%",
            status: Health::Warning,
            status_label: "Degraded",
            delta: "-0.6%",
            delta_positive: false,
        },
    ],
];

/// Upstream `SPARKLINES`: 120 samples per KPI, tail-sliced to the window.
const SPARKLINES: [(&str, [f64; 120]); 4] = [
    (
        "health",
        [
            97.6, 97.6, 97.7, 97.6, 98., 97.4, 96.5, 97.3, 97.3, 97., 97., 97.6, 96.8, 97.2, 91.7,
            92.2, 95., 96.3, 96.5, 96.4, 96.8, 95.9, 96.7, 96.7, 96.4, 97.1, 97., 97., 96.1, 96.7,
            96., 95.7, 96.9, 97.3, 96.1, 95.8, 96.9, 96.2, 96.6, 96.7, 97.2, 92.7, 96.5, 97.2,
            96.5, 95.8, 96., 97.4, 96.8, 96.9, 96.4, 96.9, 97.3, 96.2, 97.3, 96.2, 97., 97.3, 89.5,
            90.1, 91.8, 95.1, 96.4, 97.7, 97.2, 97.8, 97., 97.5, 97.1, 98., 96.8, 96.8, 97.7, 97.7,
            96.8, 97.2, 93.2, 95.3, 97.2, 97.7, 97.3, 98.2, 97.6, 97.3, 97., 97.4, 96.5, 98., 96.9,
            97.1, 96.5, 96.4, 97.6, 87.4, 90., 94.1, 97.1, 97.1, 97.5, 97.6, 96.9, 96.9, 96.8,
            96.5, 95.8, 96.7, 96.7, 97.2, 91.7, 91.5, 92.3, 95.3, 96.9, 97.4, 96.8, 97.9, 97.5,
            98.3, 97.9, 98.6,
        ],
    ),
    (
        "error",
        [
            0.62, 0.64, 0.98, 0.82, 0.86, 0.83, 1.02, 1.29, 1.24, 2.41, 1.57, 0.96, 0.91, 1.43,
            1.36, 1.16, 1.33, 0.95, 1.18, 1.3, 1.48, 1.05, 1.41, 1.06, 1.03, 1.36, 1., 3.71, 2.85,
            1.7, 1.41, 1.29, 1.35, 1.35, 1.19, 1.27, 1.2, 0.91, 0.95, 1.06, 1.26, 1.28, 1.19, 1.09,
            2.21, 1.52, 0.83, 0.94, 1.17, 0.81, 1.11, 1.24, 1.18, 0.76, 1.09, 1.08, 1.22, 1.02, 1.,
            5.18, 4.39, 3.74, 2.23, 1., 1.3, 1.53, 1.42, 1.16, 1.18, 1.52, 1.45, 1.34, 3.13, 2.1,
            1.66, 1.74, 1.69, 1.33, 1.43, 1.73, 1.73, 1.51, 1.63, 1.55, 1.56, 1.74, 2., 1.46, 5.44,
            4.33, 2.3, 1.99, 1.77, 1.82, 1.98, 1.86, 1.88, 1.51, 1.42, 1.82, 1.71, 3.88, 2.22,
            1.72, 1.65, 1.64, 1.42, 1.69, 1.39, 1.81, 1.66, 1.3, 1.32, 1.75, 6.22, 5.03, 2.35,
            1.39, 1.25, 1.84,
        ],
    ),
    (
        "latency",
        [
            322., 371., 287., 357., 313., 353., 320., 617., 421., 363., 377., 399., 350., 401.,
            421., 420., 430., 365., 401., 797., 635., 477., 365., 412., 380., 421., 380., 411.,
            393., 401., 436., 378., 376., 569., 389., 419., 417., 342., 347., 376., 385., 347.,
            393., 328., 328., 367., 304., 871., 812., 707., 411., 317., 316., 367., 331., 320.,
            354., 349., 326., 309., 323., 631., 396., 306., 295., 293., 355., 334., 324., 372.,
            1012., 850., 489., 355., 324., 346., 353., 406., 365., 362., 377., 348., 437., 423.,
            664., 437., 397., 413., 402., 427., 404., 438., 491., 479., 447., 500., 440., 903.,
            776., 555., 476., 506., 439., 461., 502., 496., 485., 474., 470., 503., 1198., 1080.,
            930., 609., 456., 507., 426., 451., 427., 512.,
        ],
    ),
    (
        "availability",
        [
            99.891, 99.956, 99.885, 99.964, 99.882, 99.92, 99.696, 99.897, 99.913, 99.948, 99.918,
            99.942, 99.921, 99.928, 99.94, 99.902, 99.551, 99.853, 99.853, 99.891, 99.887, 99.926,
            99.912, 99.911, 99.739, 99.873, 99.877, 99.85, 99.844, 99.895, 99.854, 99.851, 99.912,
            99.426, 99.593, 99.821, 99.851, 99.928, 99.767, 99.852, 99.854, 99.866, 99.87, 99.929,
            99.856, 99.925, 99.672, 99.882, 99.926, 99.865, 99.944, 99.941, 99.807, 99.91, 99.892,
            99.922, 99.937, 99.338, 99.491, 99.743, 99.925, 99.871, 99.95, 99.909, 99.949, 99.687,
            99.844, 99.911, 99.93, 99.882, 99.894, 99.536, 99.833, 99.867, 99.927, 99.88, 99.883,
            99.926, 99.895, 99.653, 99.827, 99.906, 99.941, 99.893, 99.863, 99.916, 99.781, 99.885,
            99.846, 99.896, 99.876, 99.485, 99.534, 99.738, 99.832, 99.241, 99.321, 99.422, 99.698,
            99.828, 99.824, 99.837, 99.828, 99.61, 99.761, 99.878, 99.843, 99.845, 99.529, 99.75,
            99.838, 99.83, 99.423, 99.728, 99.817, 99.827, 99.811, 99.871, 99.925, 99.98,
        ],
    ),
];

/// Upstream `HostRow`.
#[derive(Clone, Debug)]
struct HostRow {
    id: &'static str,
    service: &'static str,
    environment: Env,
    region: &'static str,
    instances: u32,
    rpm: u32,
    error_rate: f64,
    p99: u32,
    status: Health,
}

/// Upstream `HOST_ROWS`.
const HOST_ROWS: [HostRow; 14] = [
    HostRow {
        id: "1",
        service: "checkout-api",
        environment: Env::Production,
        region: "us-east-1",
        instances: 24,
        rpm: 9240,
        error_rate: 2.1,
        p99: 512,
        status: Health::Warning,
    },
    HostRow {
        id: "2",
        service: "checkout-api",
        environment: Env::Production,
        region: "us-west-2",
        instances: 18,
        rpm: 6110,
        error_rate: 0.3,
        p99: 214,
        status: Health::Healthy,
    },
    HostRow {
        id: "3",
        service: "checkout-api",
        environment: Env::Production,
        region: "eu-west-1",
        instances: 12,
        rpm: 3980,
        error_rate: 0.4,
        p99: 236,
        status: Health::Healthy,
    },
    HostRow {
        id: "4",
        service: "search-indexer",
        environment: Env::Production,
        region: "us-east-1",
        instances: 16,
        rpm: 4120,
        error_rate: 5.8,
        p99: 1180,
        status: Health::Critical,
    },
    HostRow {
        id: "5",
        service: "search-indexer",
        environment: Env::Production,
        region: "ap-southeast-1",
        instances: 8,
        rpm: 2040,
        error_rate: 0.9,
        p99: 342,
        status: Health::Healthy,
    },
    HostRow {
        id: "6",
        service: "payments",
        environment: Env::Production,
        region: "us-east-1",
        instances: 20,
        rpm: 5310,
        error_rate: 0.2,
        p99: 188,
        status: Health::Healthy,
    },
    HostRow {
        id: "7",
        service: "payments",
        environment: Env::Production,
        region: "eu-west-1",
        instances: 10,
        rpm: 2760,
        error_rate: 0.2,
        p99: 205,
        status: Health::Healthy,
    },
    HostRow {
        id: "8",
        service: "edge-cdn",
        environment: Env::Production,
        region: "eu-west-1",
        instances: 30,
        rpm: 14820,
        error_rate: 1.6,
        p99: 402,
        status: Health::Warning,
    },
    HostRow {
        id: "9",
        service: "auth",
        environment: Env::Production,
        region: "us-west-2",
        instances: 14,
        rpm: 4530,
        error_rate: 0.1,
        p99: 96,
        status: Health::Healthy,
    },
    HostRow {
        id: "10",
        service: "notifications",
        environment: Env::Production,
        region: "ap-southeast-1",
        instances: 6,
        rpm: 1210,
        error_rate: 0.5,
        p99: 268,
        status: Health::Healthy,
    },
    HostRow {
        id: "11",
        service: "checkout-api",
        environment: Env::Staging,
        region: "us-east-1",
        instances: 3,
        rpm: 420,
        error_rate: 0.4,
        p99: 198,
        status: Health::Healthy,
    },
    HostRow {
        id: "12",
        service: "search-indexer",
        environment: Env::Staging,
        region: "us-east-1",
        instances: 2,
        rpm: 180,
        error_rate: 1.1,
        p99: 356,
        status: Health::Warning,
    },
    HostRow {
        id: "13",
        service: "checkout-api",
        environment: Env::Development,
        region: "us-west-2",
        instances: 1,
        rpm: 44,
        error_rate: 3.2,
        p99: 274,
        status: Health::Warning,
    },
    HostRow {
        id: "14",
        service: "auth",
        environment: Env::Development,
        region: "us-west-2",
        instances: 1,
        rpm: 38,
        error_rate: 6.4,
        p99: 512,
        status: Health::Critical,
    },
];

/// Upstream `AlertState`, in its rail order (`ALERT_ORDER`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AlertState {
    Firing,
    Acknowledged,
    Resolved,
}

impl AlertState {
    const ORDER: [AlertState; 3] = [
        AlertState::Firing,
        AlertState::Acknowledged,
        AlertState::Resolved,
    ];

    /// Upstream `ALERT_STATE_TOKEN`.
    fn token(self) -> (&'static str, TokenColor) {
        match self {
            AlertState::Firing => ("Firing", TokenColor::Red),
            AlertState::Acknowledged => ("Ack", TokenColor::Yellow),
            AlertState::Resolved => ("Resolved", TokenColor::Green),
        }
    }
}

/// Upstream `Alert`.
struct Alert {
    id: &'static str,
    severity: Health,
    title: &'static str,
    service: &'static str,
    at: &'static str,
    state: AlertState,
}

/// Upstream `ALERTS`.
const ALERTS: [Alert; 6] = [
    Alert {
        id: "AL-8842",
        severity: Health::Critical,
        title: "search-indexer 5xx rate above 5%",
        service: "search-indexer · us-east-1",
        at: "2026-06-30T21:14:00Z",
        state: AlertState::Firing,
    },
    Alert {
        id: "AL-8841",
        severity: Health::Warning,
        title: "checkout-api p99 latency above 500ms",
        service: "checkout-api · us-east-1",
        at: "2026-06-30T21:02:00Z",
        state: AlertState::Firing,
    },
    Alert {
        id: "AL-8840",
        severity: Health::Warning,
        title: "edge-cdn cache hit ratio degraded",
        service: "edge-cdn · eu-west-1",
        at: "2026-06-30T20:41:00Z",
        state: AlertState::Acknowledged,
    },
    Alert {
        id: "AL-8839",
        severity: Health::Critical,
        title: "auth error rate spike in dev cluster",
        service: "auth · us-west-2",
        at: "2026-06-30T20:18:00Z",
        state: AlertState::Acknowledged,
    },
    Alert {
        id: "AL-8838",
        severity: Health::Warning,
        title: "notifications queue depth climbing",
        service: "notifications · ap-southeast-1",
        at: "2026-06-30T19:55:00Z",
        state: AlertState::Firing,
    },
    Alert {
        id: "AL-8837",
        severity: Health::Warning,
        title: "payments settlement job heartbeat missed",
        service: "payments · us-east-1",
        at: "2026-06-30T18:30:00Z",
        state: AlertState::Resolved,
    },
];

/// Upstream's chart line configs (`LATENCY_LINES`, `TRAFFIC_LINES`): the point value's
/// index, the name and the data color.
type ChartLine = (usize, &'static str, fn(&rustryx::theme::Tokens) -> Hsla);

const LATENCY_LINES: [ChartLine; 3] = [
    (0, "p50", |t| t.color.data_categorical_blue),
    (1, "p95", |t| t.color.data_categorical_orange),
    (2, "p99", |t| t.color.data_categorical_purple),
];

const TRAFFIC_LINES: [ChartLine; 3] = [
    (3, "us-east-1", |t| t.color.data_categorical_blue),
    (4, "us-west-2", |t| t.color.data_categorical_teal),
    (5, "eu-west-1", |t| t.color.data_categorical_orange),
];

/// Upstream `CHART_HEIGHT`.
const CHART_HEIGHT: f64 = 280.;
/// Upstream `Y_AXIS_WIDTH`.
const Y_AXIS_WIDTH: f64 = 56.;

/// Upstream `LegendDot`.
fn legend_dot(color: Hsla, label: impl Into<SharedString>) -> AnyElement {
    Stack::horizontal()
        .gap(SpacingStep::S2)
        .v_align(StackAlign::Center)
        .child(icon(solid24::STOP).size(IconSize::Xsm).text_color(color))
        .child(
            Text::new(label)
                .text_type(TextType::Supporting)
                .color(TextColor::Secondary),
        )
        .into_any_element()
}

/// Upstream `MetricChart`: a card with a title, a multi-line plot over the window and its
/// legend; `scale` applies the environment's multiplier.
#[allow(clippy::too_many_arguments)]
fn metric_chart(
    id: &'static str,
    (title, subtitle): (&'static str, &'static str),
    series: &WindowSeries,
    lines: &[ChartLine],
    scale: f64,
    unit: &'static str,
    axis_unit: bool,
    t: &rustryx::theme::Tokens,
) -> AnyElement {
    let rows: Vec<[f64; 6]> = series
        .points
        .iter()
        .map(|p| p.values.map(|v| js_round(v * scale)))
        .collect();
    let data: Rc<[Datum]> = rows
        .iter()
        .enumerate()
        .map(|(i, values)| {
            lines
                .iter()
                .fold(Datum::new().with("t", i as f64), |d, (k, name, _)| {
                    d.with(*name, values[*k])
                })
        })
        .collect();
    let max = rows
        .iter()
        .flat_map(|v| lines.iter().map(|(k, _, _)| v[*k]))
        .fold(0f64, f64::max);
    // Recharts' default `[0, 'auto']` domain on its nice ticks.
    let y_ticks = nice_ticks(0., max, 5, true);
    let y_max = y_ticks.last().copied().unwrap_or(max);
    let n = series.points.len();
    let labels: Rc<[String]> = series.points.iter().map(|p| p.label.clone()).collect();
    let x_ticks: Vec<f64> = series.ticks.iter().map(|t| *t as f64).collect();
    let tick_labels = labels.clone();
    let colors: Vec<(SharedString, Hsla)> = lines
        .iter()
        .map(|(_, name, c)| (SharedString::from(*name), c(t)))
        .collect();
    let tooltip = ChartTooltip::new().render(move |x, values, _, _| {
        let index = x?.to_number() as usize;
        let rows: Vec<TipRow> = values
            .iter()
            .filter_map(|v| {
                let value = v.value.as_ref()?.finite()?;
                let color = colors
                    .iter()
                    .find(|(n, _)| *n == v.label)
                    .map(|(_, c)| *c)?;
                Some((
                    color,
                    v.label.clone(),
                    format!("{}{unit}", locale_int(value as i64)).into(),
                ))
            })
            .collect();
        Some(tooltip_card(
            labels.get(index).cloned().unwrap_or_default(),
            rows,
        ))
    });
    let chart = Chart::new(ElementId::Name(id.into()), data, "t")
        .height(CHART_HEIGHT)
        // Upstream's margin, with the axes inside it.
        .margin(
            MarginOverride::default()
                .top(12.)
                .right(16.)
                .bottom(4. + 30.)
                .left(Y_AXIS_WIDTH),
        )
        .x_domain(0., (n - 1) as f64)
        .y_domain(0., y_max)
        .series(grid_lines(&y_ticks, t.color.border))
        .series(lines.iter().map(|(_, name, color)| {
            line(
                *name,
                LineOptions::new()
                    .color(color(t))
                    .stroke_width(1.5)
                    .curve(CurveType::Linear)
                    .label(*name),
            )
        }))
        .axis(
            recharts_axis(
                AxisPosition::Bottom,
                (0., (n - 1) as f64),
                &x_ticks,
                move |v| {
                    tick_labels
                        .get(v as usize)
                        .cloned()
                        .unwrap_or_default()
                        .into()
                },
            )
            .show_axis_line(false),
        )
        .axis(
            recharts_axis(AxisPosition::Left, (0., y_max), &y_ticks, move |v| {
                format!(
                    "{}{}",
                    js_number_to_string(v),
                    if axis_unit { unit } else { "" }
                )
                .into()
            })
            .show_axis_line(false),
        )
        .tooltip_config(tooltip);
    Card::new()
        .padding(SpacingStep::S6)
        .child(
            Stack::vertical()
                .gap(SpacingStep::S4)
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S1)
                        .child(Heading::new(HeadingLevel::H3, title))
                        .child(
                            Text::new(subtitle)
                                .text_type(TextType::Supporting)
                                .color(TextColor::Secondary),
                        ),
                )
                .child(chart)
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S6)
                        .v_align(StackAlign::Center)
                        .wrap(StackWrap::Wrap)
                        .children(
                            lines
                                .iter()
                                .map(|(_, name, color)| legend_dot(color(t), *name)),
                        ),
                ),
        )
        .into_any_element()
}

/// Upstream `Sparkline`: the scale fitted to the data (`['dataMin', 'dataMax']`).
fn sparkline(id: String, data: &[f64], color: Hsla) -> AnyElement {
    let data: Rc<[Datum]> = data
        .iter()
        .enumerate()
        .map(|(i, v)| Datum::new().with("i", i as f64).with("v", *v))
        .collect();
    Chart::new(ElementId::Name(id.into()), data, "i")
        .height(40.)
        .margin(
            MarginOverride::default()
                .top(4.)
                .right(0.)
                .bottom(2.)
                .left(0.),
        )
        .y_baseline(YBaseline::Data)
        .series([line(
            "v",
            LineOptions::new()
                .color(color)
                .stroke_width(1.25)
                .curve(CurveType::Linear),
        )])
        .into_any_element()
}

/// Upstream `KpiTile`.
fn kpi_tile(kpi: &Kpi, spark: &[f64], t: &rustryx::theme::Tokens) -> AnyElement {
    Card::new()
        .padding(SpacingStep::S4)
        .child(
            Stack::vertical()
                .gap(SpacingStep::S2)
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .v_align(StackAlign::Center)
                        .child(
                            StatusDot::new(
                                ElementId::Name(format!("alert-rail-kpi-dot-{}", kpi.key).into()),
                                kpi.status.dot(),
                                kpi.status_label,
                            )
                            .tooltip(kpi.status_label)
                            .pulsing(kpi.status == Health::Critical),
                        )
                        .child(
                            Text::new(kpi.label)
                                .text_type(TextType::Label)
                                .color(TextColor::Secondary),
                        ),
                )
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .v_align(StackAlign::Center)
                        .child(Heading::new(HeadingLevel::H2, kpi.value))
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S1)
                                .v_align(StackAlign::Center)
                                .child(
                                    icon(if kpi.delta_positive {
                                        outline::ARROW_UP
                                    } else {
                                        outline::ARROW_DOWN
                                    })
                                    .size(IconSize::Xsm)
                                    .color(
                                        if kpi.delta_positive {
                                            IconColor::Success
                                        } else {
                                            IconColor::Error
                                        },
                                    ),
                                )
                                .child(
                                    Text::new(kpi.delta)
                                        .text_type(TextType::Supporting)
                                        .color(TextColor::Secondary),
                                ),
                        ),
                )
                .child(sparkline(
                    format!("alert-rail-spark-{}", kpi.key),
                    spark,
                    kpi.status.stroke(t),
                )),
        )
        .into_any_element()
}

/// Upstream `RailSection`: a labelled region of the rail; in the rail its header pins
/// while the shared scroll region moves under it.
#[allow(clippy::too_many_arguments)]
fn rail_section(
    (glyph, glyph_color): (&'static str, IconColor),
    title: &'static str,
    subtitle: String,
    badge: AnyElement,
    sticky: bool,
    children: AnyElement,
    t: &rustryx::theme::Tokens,
) -> AnyElement {
    let header = Stack::vertical()
        .gap(SpacingStep::S0)
        .when(sticky, |el| {
            el.sticky_top(px(0.)).bg(t.color.background_surface)
        })
        .child(
            Stack::vertical()
                .gap(SpacingStep::S1)
                .padding(SpacingStep::S4)
                .bg(t.color.background_muted)
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .v_align(StackAlign::Center)
                        .child(icon(glyph).size(IconSize::Sm).color(glyph_color))
                        .child(
                            StackItem::new()
                                .size(StackItemSize::Fill)
                                .child(Heading::new(HeadingLevel::H3, title)),
                        )
                        .child(badge),
                )
                .child(
                    Text::new(subtitle)
                        .text_type(TextType::Supporting)
                        .color(TextColor::Secondary),
                ),
        )
        .child(Divider::new());
    Stack::vertical()
        .gap(SpacingStep::S0)
        .child(header)
        .child(children)
        .into_any_element()
}

/// Upstream `AlertsFeed`.
fn alerts_feed(sticky: bool, t: &rustryx::theme::Tokens) -> AnyElement {
    let firing = ALERTS
        .iter()
        .filter(|a| a.state == AlertState::Firing)
        .count();
    let groups: Vec<(AlertState, Vec<&Alert>)> = AlertState::ORDER
        .iter()
        .map(|state| {
            (
                *state,
                ALERTS
                    .iter()
                    .filter(|a| a.state == *state)
                    .collect::<Vec<_>>(),
            )
        })
        .filter(|(_, items)| !items.is_empty())
        .collect();
    let body = if groups.is_empty() {
        EmptyState::new("All clear")
            .description("No active alerts across the selected environment.")
            .icon(
                icon(outline::SUCCESS)
                    .size(IconSize::Lg)
                    .color(IconColor::Success),
            )
            .compact(true)
            .into_any_element()
    } else {
        Stack::vertical()
            .gap(SpacingStep::S0)
            .children(groups.into_iter().map(|(state, items)| {
                List::new(ElementId::Name(
                    format!("alert-rail-alerts-{state:?}-{sticky}").into(),
                ))
                .density(ItemDensity::Compact)
                .dividers(true)
                .children(items.into_iter().map(|alert| {
                    let (label, color) = alert.state.token();
                    ListItem::new(
                        ElementId::Name(format!("alert-rail-alert-{}-{sticky}", alert.id).into()),
                        alert.title,
                    )
                    .description(alert.service)
                    .start_content(
                        StatusDot::new(
                            ElementId::Name(
                                format!("alert-rail-alert-dot-{}-{sticky}", alert.id).into(),
                            ),
                            alert.severity.dot(),
                            alert.severity.key(),
                        )
                        .pulsing(
                            alert.state == AlertState::Firing && alert.severity == Health::Critical,
                        ),
                    )
                    .end_content(
                        Stack::vertical()
                            .gap(SpacingStep::S1)
                            .h_align(StackAlign::End)
                            .child(
                                Token::new(
                                    ElementId::Name(
                                        format!("alert-rail-alert-state-{}-{sticky}", alert.id)
                                            .into(),
                                    ),
                                    label,
                                )
                                .size(ElementSize::Sm)
                                .color(color),
                            )
                            .child(
                                Timestamp::new(
                                    ElementId::Name(
                                        format!("alert-rail-alert-at-{}-{sticky}", alert.id).into(),
                                    ),
                                    TimestampValue::Iso(alert.at.into()),
                                )
                                .format(TimestampFormat::Relative)
                                .color(TextColor::Secondary),
                            ),
                    )
                }))
            }))
            .into_any_element()
    };
    rail_section(
        (
            outline::NOTIFICATION_ACTIVE,
            if firing > 0 {
                IconColor::Error
            } else {
                IconColor::Secondary
            },
        ),
        "Active alerts",
        format!("{} in the last 24h \u{b7} newest first", ALERTS.len()),
        Badge::new(format!("{firing} firing"))
            .variant(if firing > 0 {
                BadgeVariant::Error
            } else {
                BadgeVariant::Neutral
            })
            .into_any_element(),
        sticky,
        body,
        t,
    )
}

/// Upstream `errorColor`.
fn error_color(rate: f64) -> TokenColor {
    if rate >= 5. {
        TokenColor::Red
    } else if rate >= 1.5 {
        TokenColor::Yellow
    } else {
        TokenColor::Green
    }
}

/// Upstream `formatRpm`: abbreviated, as the traffic chart carries the exact figures.
fn format_rpm(rpm: u32) -> String {
    if rpm >= 1000 {
        format!("{}k rpm", to_fixed(f64::from(rpm) / 1000., 1))
    } else {
        format!("{rpm} rpm")
    }
}

/// Upstream `NoServices`.
fn no_services() -> AnyElement {
    EmptyState::new("No services in this view")
        .description("Nothing reports in the selected environment and region. Try widening the region filter.")
        .icon(icon(outline::SERVER).size(IconSize::Lg))
        .compact(true)
        .into_any_element()
}

/// Upstream `ServiceBreakdown`: rail rows, worst first.
fn service_breakdown(
    rows: &[HostRow],
    context: &str,
    sticky: bool,
    t: &rustryx::theme::Tokens,
) -> AnyElement {
    let mut sorted = rows.to_vec();
    sorted.sort_by(|a, b| {
        a.status
            .rank()
            .cmp(&b.status.rank())
            .then_with(|| b.error_rate.total_cmp(&a.error_rate))
    });
    let body = if sorted.is_empty() {
        no_services()
    } else {
        List::new(ElementId::Name(
            format!("alert-rail-services-{sticky}").into(),
        ))
        .density(ItemDensity::Compact)
        .dividers(true)
        .children(sorted.iter().map(|row| {
            ListItem::new(
                ElementId::Name(format!("alert-rail-service-{}-{sticky}", row.id).into()),
                row.service,
            )
            .description(format!(
                "{} \u{b7} {} hosts \u{b7} {}",
                row.region,
                row.instances,
                format_rpm(row.rpm)
            ))
            .start_content(
                StatusDot::new(
                    ElementId::Name(format!("alert-rail-service-dot-{}-{sticky}", row.id).into()),
                    row.status.dot(),
                    row.status.label(),
                )
                .pulsing(row.status == Health::Critical),
            )
            .end_content(
                Stack::vertical()
                    .gap(SpacingStep::S1)
                    .h_align(StackAlign::End)
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S1)
                            .v_align(StackAlign::Center)
                            .child(
                                Text::new("p99")
                                    .text_type(TextType::Supporting)
                                    .color(TextColor::Secondary),
                            )
                            .child(
                                Text::new(format!("{} ms", row.p99))
                                    .text_type(TextType::Body)
                                    .weight(TextWeight::Semibold),
                            ),
                    )
                    .child(
                        Token::new(
                            ElementId::Name(
                                format!("alert-rail-service-err-{}-{sticky}", row.id).into(),
                            ),
                            format!("{}% err", to_fixed(row.error_rate, 1)),
                        )
                        .size(ElementSize::Sm)
                        .color(error_color(row.error_rate)),
                    ),
            )
        }))
        .into_any_element()
    };
    rail_section(
        (outline::SERVER, IconColor::Secondary),
        "Service breakdown",
        context.to_string(),
        Badge::new(rows.len().to_string())
            .variant(BadgeVariant::Neutral)
            .into_any_element(),
        sticky,
        body,
        t,
    )
}

/// Upstream `UPTIME_DAYS`: uptime runs on its own time base.
const UPTIME_DAYS: usize = 90;

/// Upstream `UptimeStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Uptime {
    Operational,
    Degraded,
    Down,
}

impl Uptime {
    const ORDER: [Uptime; 3] = [Uptime::Operational, Uptime::Degraded, Uptime::Down];

    /// Upstream `UPTIME_COLOR`.
    fn color(self, t: &rustryx::theme::Tokens) -> Hsla {
        match self {
            Uptime::Operational => t.color.success,
            Uptime::Degraded => t.color.warning,
            Uptime::Down => t.color.error,
        }
    }

    /// Upstream `UPTIME_LABEL`.
    fn label(self) -> &'static str {
        match self {
            Uptime::Operational => "Operational",
            Uptime::Degraded => "Partial degradation",
            Uptime::Down => "Downtime",
        }
    }

    /// Upstream `DAY_UPTIME`: the percentage of the day served.
    fn served(self) -> f64 {
        match self {
            Uptime::Operational => 100.,
            Uptime::Degraded => 98.4,
            Uptime::Down => 82.,
        }
    }
}

/// Upstream `ServiceUptime`.
struct ServiceUptime {
    service: &'static str,
    status: Health,
    days: Vec<Uptime>,
    uptime: f64,
    degraded_days: usize,
    down_days: usize,
}

/// Upstream `seedForService`: stable per service.
fn seed_for_service(service: &str) -> f64 {
    let mut h = 7u32;
    for unit in service.encode_utf16() {
        h = (h * 31 + u32::from(unit)) % 9973;
    }
    f64::from(h)
}

/// Upstream `buildUptime`: fixed quotas of down and degraded days, placed by the
/// service's noise, today agreeing with the page.
fn build_uptime(service: &'static str, environment: Env, status: Health) -> ServiceUptime {
    let seed = seed_for_service(service);
    let risk = environment.uptime_risk() * status.uptime_risk();
    let down_wobble = 0.6 + 0.8 * hash_noise(seed, 3.7);
    let degraded_wobble = 0.6 + 0.8 * hash_noise(seed, 5.9);
    let down_count =
        js_round(UPTIME_DAYS as f64 * 0.09f64.min(0.005 * risk) * down_wobble) as usize;
    let degraded_count =
        js_round(UPTIME_DAYS as f64 * 0.32f64.min(0.02 * risk) * degraded_wobble) as usize;
    let mut ranked: Vec<usize> = (0..UPTIME_DAYS).collect();
    // A stable sort, as V8's is.
    ranked.sort_by(|a, b| {
        let d = hash_noise(*b as f64, seed) - hash_noise(*a as f64, seed);
        d.partial_cmp(&0.).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut days = vec![Uptime::Operational; UPTIME_DAYS];
    for k in 0..down_count {
        days[ranked[k]] = Uptime::Down;
    }
    for k in down_count..down_count + degraded_count {
        days[ranked[k]] = Uptime::Degraded;
    }
    days[UPTIME_DAYS - 1] = status.today();
    let clean_day = Uptime::Operational.served() - 0.02 - hash_noise(seed, 11.3) * 0.06;
    let (mut served, mut degraded_days, mut down_days) = (0., 0, 0);
    for (i, day) in days.iter().enumerate() {
        if *day == Uptime::Operational {
            served += clean_day - hash_noise(i as f64, seed + 1.) * 0.02;
        } else {
            served += day.served();
            if *day == Uptime::Degraded {
                degraded_days += 1;
            } else {
                down_days += 1;
            }
        }
    }
    ServiceUptime {
        service,
        status,
        days,
        uptime: served / UPTIME_DAYS as f64,
        degraded_days,
        down_days,
    }
}

/// Upstream `UptimeRow` and `UptimeStrip`: the service's 90 days, one image to
/// assistive tech.
fn uptime_row(entry: &ServiceUptime, t: &rustryx::theme::Tokens) -> AnyElement {
    let plural = |n: usize| if n == 1 { "day" } else { "days" };
    let summary = if entry.down_days == 0 && entry.degraded_days == 0 {
        format!(
            "{UPTIME_DAYS}-day uptime for {}: no incidents.",
            entry.service
        )
    } else {
        format!(
            "{UPTIME_DAYS}-day uptime for {}: {} degraded {}, {} with downtime.",
            entry.service,
            entry.degraded_days,
            plural(entry.degraded_days),
            entry.down_days
        )
    };
    Stack::vertical()
        .gap(SpacingStep::S2)
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S3)
                .v_align(StackAlign::Center)
                .h_align(StackAlign::Between)
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .v_align(StackAlign::Center)
                        .child(
                            StatusDot::new(
                                ElementId::Name(
                                    format!("alert-rail-uptime-dot-{}", entry.service).into(),
                                ),
                                entry.status.dot(),
                                entry.status.label(),
                            )
                            .pulsing(entry.status == Health::Critical),
                        )
                        .child(
                            Heading::new(HeadingLevel::H4, entry.service)
                                .accessibility_level(HeadingLevel::H3),
                        ),
                )
                .child(
                    Text::new(format!("{}% uptime", to_fixed(entry.uptime, 2)))
                        .text_type(TextType::Supporting)
                        .color(TextColor::Secondary),
                ),
        )
        // Below the 3 px floor the strip scrolls rather than thinning bars away.
        .child(
            div()
                .id(ElementId::Name(
                    format!("alert-rail-strip-{}", entry.service).into(),
                ))
                .role(Role::Image)
                .aria_label(summary)
                .flex()
                .gap(px(2.))
                .overflow_x_scroll()
                .children(entry.days.iter().map(|day| {
                    div()
                        .flex_basis(px(0.))
                        .flex_grow(1.)
                        .min_w(px(3.))
                        .h(px(30.))
                        .bg(day.color(t))
                })),
        )
        .into_any_element()
}

/// Upstream `AllServicesUptime`: one strip per service, at its worst status across
/// regions, alphabetically.
fn all_services_uptime(
    rows: &[HostRow],
    environment: Env,
    context: &str,
    t: &rustryx::theme::Tokens,
) -> AnyElement {
    let mut worst: Vec<(&'static str, Health)> = Vec::new();
    for row in rows {
        match worst.iter_mut().find(|(s, _)| *s == row.service) {
            Some((_, status)) if row.status.rank() < status.rank() => *status = row.status,
            Some(_) => {}
            None => worst.push((row.service, row.status)),
        }
    }
    worst.sort_by_key(|(service, _)| service.to_lowercase());
    let entries: Vec<ServiceUptime> = worst
        .into_iter()
        .map(|(s, st)| build_uptime(s, environment, st))
        .collect();
    let body = if entries.is_empty() {
        no_services()
    } else {
        Stack::vertical()
            .gap(SpacingStep::S6)
            .children(entries.iter().enumerate().flat_map(|(i, entry)| {
                let divider = (i > 0).then(|| Divider::new().into_any_element());
                divider
                    .into_iter()
                    .chain(std::iter::once(uptime_row(entry, t)))
            }))
            .into_any_element()
    };
    Stack::vertical()
        .gap(SpacingStep::S6)
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S3)
                .v_align(StackAlign::Center)
                .h_align(StackAlign::Between)
                .wrap(StackWrap::Wrap)
                .child(
                    Stack::vertical()
                        .child(Heading::new(HeadingLevel::H2, "All services"))
                        .child(
                            Text::new(format!(
                                "Daily uptime over the last {UPTIME_DAYS} days \u{b7} {context}"
                            ))
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary),
                        ),
                )
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S4)
                        .v_align(StackAlign::Center)
                        .wrap(StackWrap::Wrap)
                        .children(
                            Uptime::ORDER
                                .iter()
                                .map(|u| legend_dot(u.color(t), u.label())),
                        ),
                ),
        )
        .child(Card::new().padding(SpacingStep::S6).child(body))
        .into_any_element()
}

/// The monitor's state.
pub struct Monitor {
    window: TimeWindow,
    environment: Env,
    region: SharedString,
    series: Rc<[WindowSeries; 3]>,
}

impl Render for Monitor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens().clone();
        let narrow = max_width(1024., cx);
        let series = &self.series[match self.window {
            TimeWindow::Hour => 0,
            TimeWindow::Day => 1,
            TimeWindow::Week => 2,
        }];
        let env_index = match self.environment {
            Env::Production => 0,
            Env::Staging => 1,
            Env::Development => 2,
        };
        let kpis = &KPI_BY_ENV[env_index];
        let spark_len = self.window.spark_len();
        let rows: Vec<HostRow> = HOST_ROWS
            .iter()
            .filter(|r| {
                r.environment == self.environment
                    && (self.region == "all" || self.region == r.region)
            })
            .cloned()
            .collect();
        // Restates the active filters, since the rail rows carry no column headers.
        let context = format!(
            "{} \u{b7} {}",
            self.environment.label(),
            REGION_OPTIONS
                .iter()
                .find(|(v, _)| self.region == *v)
                .map_or("", |(_, l)| l)
        );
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
                            .gap(SpacingStep::S0)
                            .v_align(StackAlign::Center)
                            .child(Heading::new(HeadingLevel::H1, "Service Health Monitor"))
                            .child(
                                Stack::horizontal()
                                    .gap(SpacingStep::S2)
                                    .v_align(StackAlign::Center)
                                    .child(
                                        StatusDot::new(
                                            "alert-rail-live",
                                            StatusDotVariant::Success,
                                            "Live",
                                        )
                                        .pulsing(true)
                                        .tooltip("Auto-refreshing every 30s"),
                                    )
                                    .child(
                                        Stack::horizontal()
                                            .gap(SpacingStep::S1)
                                            .child(
                                                Text::new("Updated")
                                                    .text_type(TextType::Supporting)
                                                    .color(TextColor::Secondary),
                                            )
                                            .child(
                                                Timestamp::new(
                                                    "alert-rail-updated",
                                                    TimestampValue::Iso(
                                                        "2026-06-30T21:15:00Z".into(),
                                                    ),
                                                )
                                                .format(TimestampFormat::Relative)
                                                .text_type(TextType::Supporting)
                                                .color(TextColor::Secondary),
                                            ),
                                    ),
                            ),
                    )
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S2)
                            .v_align(StackAlign::Center)
                            .wrap(StackWrap::Wrap)
                            .child(
                                SegmentedControl::new(
                                    "alert-rail-window",
                                    "Time window",
                                    self.window.key(),
                                )
                                .size(ElementSize::Lg)
                                .on_change({
                                    let this = this.clone();
                                    move |v, _, cx| {
                                        this.update(cx, |s, cx| {
                                            s.window = TimeWindow::from_key(&v);
                                            cx.notify();
                                        })
                                    }
                                })
                                .item(SegmentedControlItem::new("1h", "1h"))
                                .item(SegmentedControlItem::new("1d", "1d"))
                                .item(SegmentedControlItem::new("7d", "7d")),
                            )
                            .child(
                                Selector::new(
                                    "alert-rail-environment",
                                    "Environment",
                                    selector_options(&Env::OPTIONS),
                                )
                                .label_hidden(true)
                                .size(ElementSize::Lg)
                                .value(Some(self.environment.key().into()))
                                .on_change({
                                    let this = this.clone();
                                    move |v, _, cx| {
                                        if let Some(v) = v {
                                            this.update(cx, |s, cx| {
                                                s.environment = Env::from_key(&v);
                                                cx.notify();
                                            })
                                        }
                                    }
                                }),
                            )
                            .child(
                                Selector::new(
                                    "alert-rail-region",
                                    "Region",
                                    selector_options(&REGION_OPTIONS),
                                )
                                .label_hidden(true)
                                .size(ElementSize::Lg)
                                .value(Some(self.region.clone()))
                                .on_change({
                                    let this = this.clone();
                                    move |v, _, cx| {
                                        if let Some(v) = v {
                                            this.update(cx, |s, cx| {
                                                s.region = v;
                                                cx.notify();
                                            })
                                        }
                                    }
                                }),
                            ),
                    ),
            );
        let tiles = Grid::new(GridColumns::Responsive {
            min_width: px(240.),
            max: Some(4),
            repeat: GridRepeat::Fit,
        })
        .id("alert-rail-kpis")
        .gap(SpacingStep::S3)
        .children(kpis.iter().map(|kpi| {
            let spark = SPARKLINES
                .iter()
                .find(|(k, _)| *k == kpi.key)
                .map_or(&[][..], |(_, s)| &s[..]);
            kpi_tile(kpi, &spark[spark.len().saturating_sub(spark_len)..], &t)
        }));
        let charts = Grid::new(GridColumns::Responsive {
            min_width: px(320.),
            max: Some(2),
            repeat: GridRepeat::Fit,
        })
        .id("alert-rail-charts")
        .gap(SpacingStep::S3)
        .child(metric_chart(
            "alert-rail-latency",
            (
                "Response latency",
                "Percentile latency across all services (ms)",
            ),
            series,
            &LATENCY_LINES,
            self.environment.latency_factor(),
            " ms",
            true,
            &t,
        ))
        .child(metric_chart(
            "alert-rail-traffic",
            ("Request volume by region", "Requests per minute (rpm)"),
            series,
            &TRAFFIC_LINES,
            self.environment.factor(),
            " rpm",
            false,
            &t,
        ));
        let content = LayoutContent::new("alert-rail-content")
            .role(Role::Main)
            .padding(SpacingStep::S6)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S10)
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S6)
                            .child(tiles)
                            .child(charts),
                    )
                    .child(Divider::new())
                    .child(all_services_uptime(&rows, self.environment, &context, &t))
                    // At 1024 px and below the rail folds in here, a card per section.
                    .when(narrow, |el| {
                        el.child(
                            Stack::vertical()
                                .gap(SpacingStep::S4)
                                .child(
                                    Card::new()
                                        .padding(SpacingStep::S0)
                                        .child(alerts_feed(false, &t)),
                                )
                                .child(
                                    Card::new()
                                        .padding(SpacingStep::S0)
                                        .child(service_breakdown(&rows, &context, false, &t)),
                                ),
                        )
                    }),
            );
        let mut layout = Layout::new()
            .height(LayoutHeight::Fill)
            .header(header)
            .content(content);
        if !narrow {
            layout = layout.end(
                LayoutPanel::new("alert-rail-panel")
                    .width(px(400.))
                    .padding(SpacingStep::S0)
                    .has_divider(true)
                    .role(Role::Complementary)
                    .label("Alerts and service breakdown")
                    // One scroll region for the whole rail; the section headers pin.
                    .scrollable(true)
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S0)
                            .child(alerts_feed(true, &t))
                            .child(Divider::new())
                            .child(service_breakdown(&rows, &context, true, &t)),
                    ),
            );
        }
        layout
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-dashboard-alert-rail", cx, |_, _| Monitor {
            window: TimeWindow::Day,
            environment: Env::Production,
            region: "all".into(),
            series: Rc::new([
                build_window(TimeWindow::Hour),
                build_window(TimeWindow::Day),
                build_window(TimeWindow::Week),
            ]),
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    type WindowCase = (
        &'static str,
        &'static [usize],
        &'static [(&'static str, f64, f64, f64, f64, f64, f64)],
    );
    type UptimeCase = (
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        usize,
        usize,
    );

    /// Upstream's series and uptime histories, from its own functions under Node
    /// (`fixtures/dashboard_alert_rail.rs`: every point of the three windows, and the 90
    /// days of all six services in every environment and status).
    #[test]
    fn series_and_uptime_match_upstream() {
        let (windows, uptimes): (&[WindowCase], &[UptimeCase]) =
            include!("fixtures/dashboard_alert_rail.rs");
        for (key, ticks, points) in windows {
            let built = build_window(TimeWindow::from_key(key));
            assert_eq!(built.ticks, *ticks, "{key}");
            assert_eq!(built.points.len(), points.len(), "{key}");
            for (got, (label, a, b, c, d, e, f)) in built.points.iter().zip(points.iter()) {
                assert_eq!(got.label, *label, "{key}");
                assert_eq!(got.values, [*a, *b, *c, *d, *e, *f], "{key} {label}");
            }
        }
        for (service, env, status, days, uptime, degraded, down) in uptimes {
            let status = match *status {
                "healthy" => Health::Healthy,
                "warning" => Health::Warning,
                _ => Health::Critical,
            };
            let service: &'static str = HOST_ROWS
                .iter()
                .find(|r| r.service == *service)
                .map(|r| r.service)
                .expect(service);
            let u = build_uptime(service, Env::from_key(env), status);
            let got: String = u
                .days
                .iter()
                .map(|d| match d {
                    Uptime::Operational => 'o',
                    Uptime::Degraded => 'g',
                    Uptime::Down => 'x',
                })
                .collect();
            assert_eq!(got, *days, "{service} {env}");
            assert_eq!(to_fixed(u.uptime, 2), *uptime, "{service} {env}");
            assert_eq!(
                (u.degraded_days, u.down_days),
                (*degraded, *down),
                "{service} {env}"
            );
        }
        assert_eq!(format_rpm(9240), "9.2k rpm");
        assert_eq!(format_rpm(420), "420 rpm");
    }
}

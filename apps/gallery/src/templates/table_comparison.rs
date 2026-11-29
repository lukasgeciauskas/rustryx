//! Upstream template `table-comparison` ("Comparison Table"): a transposed matrix comparing
//! language models: models across the columns (each heading a Selector that swaps the
//! model, clears to remove the column, and "Add model" adds one), criteria down grouped,
//! collapsible rows (overview, pricing, performance, availability, benchmarks, limits)
//! with a pinned label column, best-in-row washes you can switch off, modality rails,
//! score bars and a 30-day uptime strip per model.

use std::collections::{HashMap, HashSet};

use gpui::{
    AnyElement, App, Context, ElementId, Entity, Hsla, IntoElement, ParentElement, Render, Role,
    SharedString, Styled, Window, div, prelude::*, px,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::choice::Switch;
use rustryx::components::containers::Card;
use rustryx::components::feedback::{ProgressBar, ProgressVariant};
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::layout::{
    Layout, LayoutContent, LayoutHeader, LayoutHeight, SpacingStep, Stack, StackAlign, StackItem,
    StackItemSize, StackWrap, VisuallyHidden,
};
use rustryx::components::overlay::Tooltip;
use rustryx::components::selector::{Selector, SelectorOptionData};
use rustryx::components::table::{
    GroupedRowsConfig, Table, TableColumn, TableColumnAlign, TableDensity, TableDividers,
    TableRecord, TableValue, pixel, proportional_min, use_table_grouped_rows,
    use_table_sticky_columns,
};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType, TextWeight};
use rustryx::prelude::ElementSize;

use super::icons::{icon, lucide, source};
use super::kit::{intl_compact, intl_decimal, intl_usd};
use super::{container_width, scrolling_page};

/// Upstream `Modality`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Modality {
    Text,
    Image,
    Audio,
    Video,
    Document,
}

impl Modality {
    /// Upstream `MODALITY_ORDER`.
    const ORDER: [Modality; 5] = [
        Modality::Text,
        Modality::Image,
        Modality::Audio,
        Modality::Video,
        Modality::Document,
    ];

    /// Upstream `MODALITY_ICON`.
    fn icon(self) -> &'static str {
        match self {
            Modality::Text => lucide::TEXT,
            Modality::Image => lucide::IMAGE,
            Modality::Audio => lucide::AUDIO,
            Modality::Video => lucide::VIDEO,
            Modality::Document => lucide::DOCUMENT,
        }
    }

    /// Upstream `MODALITY_LABEL`.
    fn label(self) -> &'static str {
        match self {
            Modality::Text => "Text",
            Modality::Image => "Image",
            Modality::Audio => "Audio",
            Modality::Video => "Video",
            Modality::Document => "Document",
        }
    }
}

/// Upstream `Model`: one model's specs, stated once.
#[derive(Debug)]
struct Model {
    id: &'static str,
    name: &'static str,
    provider: &'static str,
    context: f64,
    max_output: f64,
    cutoff: &'static str,
    input_modalities: &'static [Modality],
    output_modalities: &'static [Modality],
    open_weights: bool,
    input_price: f64,
    output_price: f64,
    cached_price: f64,
    speed: f64,
    latency: f64,
    mmlu: f64,
    human_eval: f64,
    math: f64,
    rate_limit: f64,
    streaming: bool,
    tools: bool,
    fine_tuning: bool,
}

/// Upstream `MODELS`.
const MODELS: [Model; 8] = [
    Model {
        id: "atlas-4-flash",
        name: "Atlas 4 Flash",
        provider: "Northwind",
        context: 1000000.,
        max_output: 65536.,
        cutoff: "Mar 2026",
        input_modalities: &[Modality::Text, Modality::Image],
        output_modalities: &[Modality::Text],
        open_weights: false,
        input_price: 0.1,
        output_price: 0.4,
        cached_price: 0.025,
        speed: 186.,
        latency: 0.28,
        mmlu: 78.4,
        human_eval: 84.1,
        math: 71.2,
        rate_limit: 4000.,
        streaming: true,
        tools: true,
        fine_tuning: true,
    },
    Model {
        id: "atlas-4-pro",
        name: "Atlas 4 Pro",
        provider: "Northwind",
        context: 2000000.,
        max_output: 131072.,
        cutoff: "Mar 2026",
        input_modalities: &[
            Modality::Text,
            Modality::Image,
            Modality::Audio,
            Modality::Document,
        ],
        output_modalities: &[Modality::Text, Modality::Audio],
        open_weights: false,
        input_price: 1.25,
        output_price: 5.,
        cached_price: 0.31,
        speed: 74.,
        latency: 0.62,
        mmlu: 88.7,
        human_eval: 93.4,
        math: 89.1,
        rate_limit: 1000.,
        streaming: true,
        tools: true,
        fine_tuning: false,
    },
    Model {
        id: "meridian-2-5-flash",
        name: "Meridian 2.5 Flash",
        provider: "Calder Labs",
        context: 1048576.,
        max_output: 8192.,
        cutoff: "Jan 2026",
        input_modalities: &[Modality::Text, Modality::Image, Modality::Video],
        output_modalities: &[Modality::Text],
        open_weights: false,
        input_price: 0.075,
        output_price: 0.3,
        cached_price: 0.019,
        speed: 214.,
        latency: 0.24,
        mmlu: 76.9,
        human_eval: 81.7,
        math: 68.4,
        rate_limit: 2000.,
        streaming: true,
        tools: true,
        fine_tuning: true,
    },
    Model {
        id: "meridian-2-5-pro",
        name: "Meridian 2.5 Pro",
        provider: "Calder Labs",
        context: 2097152.,
        max_output: 65536.,
        cutoff: "Jan 2026",
        input_modalities: &[
            Modality::Text,
            Modality::Image,
            Modality::Audio,
            Modality::Video,
            Modality::Document,
        ],
        output_modalities: &[Modality::Text, Modality::Image, Modality::Audio],
        open_weights: false,
        input_price: 1.25,
        output_price: 10.,
        cached_price: 0.31,
        speed: 62.,
        latency: 0.71,
        mmlu: 89.3,
        human_eval: 92.8,
        math: 91.6,
        rate_limit: 360.,
        streaming: true,
        tools: true,
        fine_tuning: false,
    },
    Model {
        id: "orion-mini-3",
        name: "Orion Mini 3",
        provider: "Halcyon",
        context: 262144.,
        max_output: 32768.,
        cutoff: "Nov 2025",
        input_modalities: &[Modality::Text],
        output_modalities: &[Modality::Text],
        open_weights: true,
        input_price: 0.05,
        output_price: 0.2,
        cached_price: 0.012,
        speed: 248.,
        latency: 0.19,
        mmlu: 71.2,
        human_eval: 74.6,
        math: 58.9,
        rate_limit: 8000.,
        streaming: true,
        tools: true,
        fine_tuning: true,
    },
    Model {
        id: "orion-3-ultra",
        name: "Orion 3 Ultra",
        provider: "Halcyon",
        context: 524288.,
        max_output: 65536.,
        cutoff: "Nov 2025",
        input_modalities: &[Modality::Text, Modality::Image, Modality::Document],
        output_modalities: &[Modality::Text, Modality::Image],
        open_weights: true,
        input_price: 0.9,
        output_price: 2.7,
        cached_price: 0.22,
        speed: 96.,
        latency: 0.48,
        mmlu: 85.1,
        human_eval: 89.2,
        math: 82.3,
        rate_limit: 1200.,
        streaming: true,
        tools: true,
        fine_tuning: true,
    },
    Model {
        id: "kestrel-v4-turbo",
        name: "Kestrel V4 Turbo",
        provider: "Sable AI",
        context: 400000.,
        max_output: 16384.,
        cutoff: "Feb 2026",
        input_modalities: &[Modality::Text, Modality::Image, Modality::Document],
        output_modalities: &[Modality::Text],
        open_weights: false,
        input_price: 0.3,
        output_price: 1.2,
        cached_price: 0.075,
        speed: 142.,
        latency: 0.33,
        mmlu: 82.6,
        human_eval: 87.3,
        math: 77.8,
        rate_limit: 3000.,
        streaming: true,
        tools: true,
        fine_tuning: false,
    },
    Model {
        id: "kestrel-v4-lite",
        name: "Kestrel V4 Lite",
        provider: "Sable AI",
        context: 128000.,
        max_output: 8192.,
        cutoff: "Feb 2026",
        input_modalities: &[Modality::Text],
        output_modalities: &[Modality::Text],
        open_weights: false,
        input_price: 0.04,
        output_price: 0.16,
        cached_price: 0.01,
        speed: 265.,
        latency: 0.17,
        mmlu: 68.4,
        human_eval: 70.1,
        math: 54.2,
        rate_limit: 10000.,
        streaming: true,
        tools: false,
        fine_tuning: false,
    },
];

fn model_by_id(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}

/// Upstream `PROVIDER_ICON`.
fn provider_icon(provider: &str) -> &'static str {
    match provider {
        "Northwind" => lucide::CPU,
        "Calder Labs" => lucide::SPARKLES,
        "Halcyon" => lucide::BOLT,
        _ => lucide::PACKAGE,
    }
}

/// Upstream `DEFAULT_SLOTS`.
const DEFAULT_SLOTS: [&str; 3] = ["atlas-4-flash", "meridian-2-5-flash", "kestrel-v4-turbo"];

/// Upstream `MIN_SLOTS`.
const MIN_SLOTS: usize = 2;

/// Upstream `decimal`: `maximumFractionDigits: 1`.
fn decimal(v: f64) -> String {
    intl_decimal(v, 0, 1)
}

/// Upstream `whole`: `maximumFractionDigits: 0`.
fn whole(v: f64) -> String {
    intl_decimal(v, 0, 0)
}

/// Upstream `compact`: compact notation, `maximumFractionDigits: 2`.
fn compact(v: f64) -> String {
    intl_compact(v, 2)
}

/// Upstream `price`: USD, two to three decimals.
fn price(v: f64) -> String {
    intl_usd(v, 2, 3)
}

/// Upstream `GROUP_ORDER`.
const GROUP_ORDER: [&str; 6] = [
    "Overview",
    "Pricing",
    "Performance",
    "Availability",
    "Benchmarks",
    "Limits",
];

/// Upstream `CellValue`.
#[derive(Clone, Debug, PartialEq)]
enum CellValue {
    Number(f64),
    Text(String),
    Bool(bool),
}

/// Upstream `better`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Better {
    Higher,
    Lower,
}

/// Upstream `renderValue`: a row that draws itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Draw {
    InputModalities,
    OutputModalities,
    Uptime,
}

/// Upstream `SpecRow`.
#[derive(Clone)]
struct SpecRow {
    id: &'static str,
    label: &'static str,
    group: &'static str,
    better: Option<Better>,
    get: fn(&Model) -> CellValue,
    format: Option<fn(f64) -> String>,
    unit: Option<&'static str>,
    score: bool,
    draw: Option<Draw>,
}

impl TableRecord for SpecRow {
    fn value(&self, key: &str) -> TableValue {
        match key {
            "id" => self.id.into(),
            "label" => self.label.into(),
            "group" => self.group.into(),
            _ => TableValue::Null,
        }
    }
}

const fn spec(
    id: &'static str,
    group: &'static str,
    label: &'static str,
    get: fn(&Model) -> CellValue,
) -> SpecRow {
    SpecRow {
        id,
        label,
        group,
        better: None,
        get,
        format: None,
        unit: None,
        score: false,
        draw: None,
    }
}

const fn ranked(
    row: SpecRow,
    better: Better,
    format: fn(f64) -> String,
    unit: Option<&'static str>,
) -> SpecRow {
    SpecRow {
        better: Some(better),
        format: Some(format),
        unit,
        ..row
    }
}

const fn score(row: SpecRow) -> SpecRow {
    SpecRow { score: true, ..row }
}

const fn drawn(row: SpecRow, draw: Draw) -> SpecRow {
    SpecRow {
        draw: Some(draw),
        ..row
    }
}

fn joined(modalities: &[Modality]) -> CellValue {
    CellValue::Text(
        modalities
            .iter()
            .map(|m| m.label().to_lowercase())
            .collect::<Vec<_>>()
            .join(", "),
    )
}

/// Upstream `SPEC_ROWS`.
const SPEC_ROWS: [SpecRow; 21] = [
    spec("provider", "Overview", "Provider", |m| {
        CellValue::Text(m.provider.into())
    }),
    ranked(
        spec("context", "Overview", "Context window", |m| {
            CellValue::Number(m.context)
        }),
        Better::Higher,
        compact,
        Some("tokens"),
    ),
    ranked(
        spec("max-output", "Overview", "Max output", |m| {
            CellValue::Number(m.max_output)
        }),
        Better::Higher,
        compact,
        Some("tokens"),
    ),
    spec("cutoff", "Overview", "Knowledge cutoff", |m| {
        CellValue::Text(m.cutoff.into())
    }),
    // Drawn in `Modality::ORDER`, so the glyphs line up slot for slot across columns.
    drawn(
        spec("input-modalities", "Overview", "Input modalities", |m| {
            joined(m.input_modalities)
        }),
        Draw::InputModalities,
    ),
    drawn(
        spec("output-modalities", "Overview", "Output modalities", |m| {
            joined(m.output_modalities)
        }),
        Draw::OutputModalities,
    ),
    spec("open-weights", "Overview", "Open weights", |m| {
        CellValue::Bool(m.open_weights)
    }),
    ranked(
        spec("input-price", "Pricing", "Input", |m| {
            CellValue::Number(m.input_price)
        }),
        Better::Lower,
        price,
        Some("/1M"),
    ),
    ranked(
        spec("output-price", "Pricing", "Output", |m| {
            CellValue::Number(m.output_price)
        }),
        Better::Lower,
        price,
        Some("/1M"),
    ),
    ranked(
        spec("cached-price", "Pricing", "Cached input", |m| {
            CellValue::Number(m.cached_price)
        }),
        Better::Lower,
        price,
        Some("/1M"),
    ),
    // Derived from the two prices on the 3:1 read-to-write split of chat traffic.
    ranked(
        spec("blended-price", "Pricing", "Blended (3:1)", |m| {
            CellValue::Number((m.input_price * 3. + m.output_price) / 4.)
        }),
        Better::Lower,
        price,
        Some("/1M"),
    ),
    ranked(
        spec("speed", "Performance", "Output speed", |m| {
            CellValue::Number(m.speed)
        }),
        Better::Higher,
        whole,
        Some("tok/s"),
    ),
    ranked(
        spec("latency", "Performance", "Time to first token", |m| {
            CellValue::Number(m.latency)
        }),
        Better::Lower,
        decimal,
        Some("sec"),
    ),
    score(ranked(
        spec("mmlu", "Benchmarks", "MMLU-Pro", |m| {
            CellValue::Number(m.mmlu)
        }),
        Better::Higher,
        decimal,
        None,
    )),
    score(ranked(
        spec("human-eval", "Benchmarks", "HumanEval", |m| {
            CellValue::Number(m.human_eval)
        }),
        Better::Higher,
        decimal,
        None,
    )),
    score(ranked(
        spec("math", "Benchmarks", "MATH", |m| CellValue::Number(m.math)),
        Better::Higher,
        decimal,
        None,
    )),
    ranked(
        spec("rate-limit", "Limits", "Rate limit", |m| {
            CellValue::Number(m.rate_limit)
        }),
        Better::Higher,
        whole,
        Some("/min"),
    ),
    spec("streaming", "Limits", "Streaming", |m| {
        CellValue::Bool(m.streaming)
    }),
    spec("tools", "Limits", "Function calling", |m| {
        CellValue::Bool(m.tools)
    }),
    spec("fine-tuning", "Limits", "Fine-tuning", |m| {
        CellValue::Bool(m.fine_tuning)
    }),
    drawn(
        spec("usage", "Availability", "Uptime (30d)", |m| {
            CellValue::Text(m.name.into())
        }),
        Draw::Uptime,
    ),
];

/// Upstream `SPEC_COLUMN_WIDTH`.
const SPEC_COLUMN_WIDTH: f32 = 220.;
/// Upstream `MODEL_COLUMN_MIN_WIDTH`: the floor a model column may not shrink past.
const MODEL_COLUMN_MIN_WIDTH: f32 = 236.;
/// Upstream `CELL_CONTENT_HEIGHT`: one line of `large` text, which every cell reserves.
const CELL_CONTENT_HEIGHT: f32 = 24.;

/// Upstream `UPTIME_DAYS`.
const UPTIME_DAYS: usize = 30;
/// Upstream `BAR_GAP`.
const BAR_GAP: f32 = 2.;
/// Upstream `BAR_HEIGHT`.
const BAR_HEIGHT: f32 = 28.;
/// Upstream `MIN_BAR`.
const MIN_BAR: f32 = 2.;
/// Upstream `UPTIME_READING_HEIGHT`.
const UPTIME_READING_HEIGHT: f32 = 24.;

/// JavaScript's `ToInt32`.
fn to_int32(v: f64) -> i32 {
    if !v.is_finite() {
        return 0;
    }
    let m = v.trunc().rem_euclid(4_294_967_296.);
    (m as u32) as i32
}

/// Upstream `dailyUptime`: a deterministic xorshift keyed on the model, with JavaScript's
/// 32-bit integer arithmetic.
fn daily_uptime(seed: f64, days: usize) -> Vec<f64> {
    let mut state: i32 = if seed == 0. || seed.is_nan() {
        1
    } else {
        to_int32(seed)
    };
    let mut next = || {
        state ^= state.wrapping_shl(13);
        state ^= ((state as u32) >> 17) as i32;
        state ^= state.wrapping_shl(5);
        f64::from((state % 1000).unsigned_abs()) / 1000.
    };
    let rough = next();
    let outage_odds = 0.01 + rough * 0.05;
    let degraded_odds = outage_odds + 0.03 + rough * 0.09;
    (0..days)
        .map(|_| {
            let roll = next();
            if roll < outage_odds {
                96.5 + next() * 2.4
            } else if roll < degraded_odds {
                99.0 + next() * 0.9
            } else {
                99.95 + next() * 0.05
            }
        })
        .collect()
}

/// Upstream `hashId`: `h = (h << 5) - h + code`, where only the shift is 32-bit.
fn hash_id(id: &str) -> f64 {
    let mut h = 0f64;
    for unit in id.encode_utf16() {
        h = f64::from(to_int32(h).wrapping_shl(5)) - h + f64::from(unit);
    }
    h
}

/// Upstream `dayFormat.format(dayDate(i))`: the day `29 - i` days before Sep 7, 2026.
fn day_label(index: usize) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    const LENGTHS: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let (mut month, mut day) = (8usize, 7i64);
    day -= (UPTIME_DAYS - 1 - index) as i64;
    while day < 1 {
        month -= 1;
        day += i64::from(LENGTHS[month]);
    }
    format!("{} {day}", MONTHS[month])
}

/// Upstream `uptimeStatus`: three verdicts, not a gradient.
fn uptime_status(value: f64, t: &rustryx::theme::Tokens) -> (Hsla, &'static str) {
    if value >= 99.95 {
        (t.color.text_success, "Operational")
    } else if value >= 99. {
        (t.color.text_warning, "Degraded")
    } else {
        (t.color.text_error, "Outage")
    }
}

/// Upstream `uptimeFormat`: two decimals.
fn uptime_text(v: f64) -> String {
    intl_decimal(v, 2, 2)
}

/// One model's month: the daily figures, the average's reading and the spoken tally.
fn uptime_month(model: &Model) -> (Vec<f64>, String, String) {
    let days = daily_uptime(hash_id(model.id), UPTIME_DAYS);
    let average = days.iter().fold(0., |total, d| total + d) / days.len() as f64;
    let status = |v: f64| {
        if v >= 99.95 {
            "Operational"
        } else if v >= 99. {
            "Degraded"
        } else {
            "Outage"
        }
    };
    let tally = ["Operational", "Degraded", "Outage"]
        .iter()
        .filter_map(|s| {
            let n = days.iter().filter(|d| status(**d) == *s).count();
            (n > 0).then(|| format!("{n} {}", s.to_lowercase()))
        })
        .collect::<Vec<_>>()
        .join(", ");
    (
        days,
        format!("{}% average", uptime_text(average)),
        format!("Last {UPTIME_DAYS} days: {tally}."),
    )
}

/// The comparison's state.
pub struct Comparison {
    slots: Vec<&'static str>,
    highlight: bool,
    collapsed: HashSet<SharedString>,
    /// The heading whose selector shows its clear control (pointer or focus on it).
    active_header: Option<usize>,
    /// The day under the pointer in each model's uptime strip.
    hovered_day: HashMap<&'static str, usize>,
}

impl Comparison {
    /// Upstream `bestByRow`: the extreme value per ranked row across the selected models.
    fn best_by_row(&self) -> HashMap<&'static str, f64> {
        let selected: Vec<&Model> = self.slots.iter().filter_map(|id| model_by_id(id)).collect();
        let mut best = HashMap::new();
        for row in &SPEC_ROWS {
            let Some(better) = row.better else { continue };
            let values: Vec<f64> = selected
                .iter()
                .filter_map(|m| match (row.get)(m) {
                    CellValue::Number(v) => Some(v),
                    _ => None,
                })
                .collect();
            if values.is_empty() {
                continue;
            }
            let extreme = match better {
                Better::Higher => values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                Better::Lower => values.iter().copied().fold(f64::INFINITY, f64::min),
            };
            best.insert(row.id, extreme);
        }
        best
    }

    fn columns(&self, this: &Entity<Self>) -> Vec<TableColumn<SpecRow>> {
        let best = self.best_by_row();
        let mut columns = vec![
            TableColumn::new("spec")
                // Names the header row it sits in: that row holds the model selectors.
                .header("Models")
                .width(pixel(SPEC_COLUMN_WIDTH))
                .render_cell(|row: &SpecRow, _, _| {
                    Stack::horizontal()
                        .v_align(StackAlign::Center)
                        .h(px(CELL_CONTENT_HEIGHT))
                        .child(
                            Text::new(row.label)
                                .text_type(TextType::Label)
                                .color(TextColor::Secondary),
                        )
                        .into_any_element()
                }),
        ];
        for (index, model_id) in self.slots.iter().copied().enumerate() {
            let model = model_by_id(model_id);
            let header = {
                let this = this.clone();
                let taken = self.slots.clone();
                let active = self.active_header == Some(index);
                let can_remove = self.slots.len() > MIN_SLOTS;
                move |_: &mut Window, _: &mut App| {
                    model_header(&this, index, model_id, &taken, active && can_remove)
                }
            };
            let best = best.clone();
            let highlight = self.highlight;
            let this = this.clone();
            columns.push(
                // Keyed by slot: the column is a position that holds whichever model the
                // reader picked, so it survives a swap.
                TableColumn::new(SharedString::from(format!("slot-{index}")))
                    .width(proportional_min(1., MODEL_COLUMN_MIN_WIDTH))
                    .align(TableColumnAlign::End)
                    .header_element(header)
                    .render_cell(move |row: &SpecRow, window, cx| {
                        let Some(model) = model else {
                            return Text::new("\u{2014}")
                                .text_type(TextType::Supporting)
                                .into_any_element();
                        };
                        cell(&this, row, model, &best, highlight, window, cx)
                    }),
            );
        }
        columns
    }
}

/// Upstream `ModelHeader`: the model picker; its clear control removes the column and
/// shows while the pointer or focus is on the heading (never for the last two columns).
fn model_header(
    this: &Entity<Comparison>,
    index: usize,
    model_id: &'static str,
    taken: &[&'static str],
    clearable: bool,
) -> AnyElement {
    let options: Vec<SelectorOptionData> = MODELS
        .iter()
        .map(|option| {
            SelectorOptionData::new(option.id)
                .label(option.name)
                .description(option.provider)
                .icon(source(provider_icon(option.provider)))
                // Taken elsewhere: shown, but not selectable twice.
                .disabled(option.id != model_id && taken.contains(&option.id))
        })
        .collect();
    let set_active = |active: bool| {
        let this = this.clone();
        move |window: &mut Window, cx: &mut App| {
            this.update(cx, |s, cx| {
                let next = if active { Some(index) } else { None };
                if s.active_header != next && (active || s.active_header == Some(index)) {
                    s.active_header = next;
                    cx.notify();
                }
            });
            window.refresh();
        }
    };
    let on_hover = {
        let (enter, leave) = (set_active(true), set_active(false));
        move |hovered: &bool, window: &mut Window, cx: &mut App| {
            if *hovered {
                enter(window, cx)
            } else {
                leave(window, cx)
            }
        }
    };
    let on_change = {
        let this = this.clone();
        move |next: Option<SharedString>, _: &mut Window, cx: &mut App| {
            this.update(cx, |s, cx| {
                match next {
                    None => {
                        s.slots.remove(index);
                        s.active_header = None;
                    }
                    Some(id) => {
                        if let Some(model) = model_by_id(&id) {
                            s.slots[index] = model.id;
                        }
                    }
                }
                cx.notify();
            })
        }
    };
    div()
        .id(ElementId::Name(
            format!("table-comparison-header-{index}").into(),
        ))
        .flex()
        .items_center()
        .w_full()
        .on_hover(on_hover)
        // Focus anywhere in the heading (the trigger or its clear control) shows the
        // control, and focus leaving the heading hides it, as upstream's `onFocus` and
        // `onBlur` on the row do.
        .child(
            Stack::horizontal()
                .v_align(StackAlign::Center)
                .w_full()
                .on_focus(set_active(true))
                .on_blur(set_active(false))
                .child(
                    StackItem::new().size(StackItemSize::Fill).child(
                        Selector::new(
                            ElementId::Name(format!("table-comparison-model-{index}").into()),
                            format!("Model {}", index + 1),
                            options,
                        )
                        .label_hidden(true)
                        .size(ElementSize::Lg)
                        .value(Some(model_id.into()))
                        .clear(clearable)
                        .on_change(on_change),
                    ),
                ),
        )
        .into_any_element()
}

/// One model's cell in a criterion's row.
fn cell(
    this: &Entity<Comparison>,
    row: &SpecRow,
    model: &'static Model,
    best: &HashMap<&'static str, f64>,
    highlight: bool,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = rustryx::theme::current(window, cx);
    let t = theme.tokens();
    let rem = window.rem_size();
    // Upstream `styles.best`: the winner's blue wash, filling the whole cell (upstream
    // undoes the cell's spacious padding with negative margins; here the wash is a layer
    // reaching out by that padding, behind the line).
    let (block, inline) = (t.spacing.s3.to_pixels(rem), t.spacing.s4.to_pixels(rem));
    let wash_color = t.color.background_blue;
    let line = move |best: bool| {
        Stack::horizontal()
            .gap(SpacingStep::S1)
            .v_align(StackAlign::Center)
            .h_align(StackAlign::End)
            .h(px(CELL_CONTENT_HEIGHT))
            .w_full()
            .relative()
            .when(best, |el| {
                el.child(
                    div()
                        .absolute()
                        .top(-block)
                        .bottom(-block)
                        .left(-inline)
                        .right(-inline)
                        .bg(wash_color),
                )
            })
    };
    match row.draw {
        Some(Draw::InputModalities) => {
            return modality_rail(row.id, model, model.input_modalities, window, cx);
        }
        Some(Draw::OutputModalities) => {
            return modality_rail(row.id, model, model.output_modalities, window, cx);
        }
        Some(Draw::Uptime) => return uptime_strip(this, model, window, cx),
        None => {}
    }
    match (row.get)(model) {
        // Both states drawn, in opposing colours: a dash for "no" would read as
        // missing data.
        CellValue::Bool(value) => line(false)
            .child(
                icon(if value {
                    lucide::SUCCESS
                } else {
                    lucide::ERROR
                })
                .size(IconSize::Md)
                .color(if value {
                    IconColor::Success
                } else {
                    IconColor::Error
                })
                .label(if value { "Supported" } else { "Not supported" }),
            )
            .into_any_element(),
        CellValue::Text(value) => line(false)
            .child(
                Text::new(value)
                    .text_type(TextType::Large)
                    .weight(TextWeight::Normal),
            )
            .into_any_element(),
        CellValue::Number(value) => {
            let is_best = highlight && best.get(row.id) == Some(&value);
            if row.score {
                return score_bar(row.id, model.id, value, is_best, line(is_best));
            }
            let formatted = row.format.map_or_else(|| whole(value), |f| f(value));
            line(is_best)
                .child(
                    Text::new(formatted)
                        .text_type(TextType::Large)
                        .tabular_numbers(true)
                        .weight(if is_best {
                            TextWeight::Semibold
                        } else {
                            TextWeight::Normal
                        }),
                )
                .children(row.unit.map(|unit| {
                    Text::new(unit)
                        .text_type(TextType::Large)
                        .weight(TextWeight::Normal)
                        .color(if is_best {
                            TextColor::Primary
                        } else {
                            TextColor::Secondary
                        })
                }))
                .into_any_element()
        }
    }
}

/// Upstream `ScoreBar`: the score out of 100, and the number beside it.
fn score_bar(row: &str, model: &str, value: f64, is_best: bool, line: Stack) -> AnyElement {
    line.child(
        Stack::horizontal()
            .w(px(56.))
            .v_align(StackAlign::Center)
            .child(
                ProgressBar::new(
                    ElementId::Name(format!("table-comparison-{row}-{model}").into()),
                    format!("Score {} out of 100", decimal(value)),
                )
                .label_hidden(true)
                .value(value)
                .variant(ProgressVariant::Accent),
            ),
    )
    .child(
        Text::new(decimal(value))
            .text_type(TextType::Large)
            .tabular_numbers(true)
            .weight(if is_best {
                TextWeight::Semibold
            } else {
                TextWeight::Normal
            }),
    )
    .into_any_element()
}

/// Upstream `ModalityRail`: the five slots lit or dimmed, explained in one tooltip on a
/// single focusable trigger.
fn modality_rail(
    row: &str,
    model: &Model,
    supported: &[Modality],
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let explanation = Modality::ORDER
        .iter()
        .map(|m| {
            format!(
                "{}: {}",
                m.label(),
                if supported.contains(m) {
                    "supported"
                } else {
                    "not supported"
                }
            )
        })
        .collect::<Vec<_>>()
        .join("; ");
    let id = format!("table-comparison-{row}-{}", model.id);
    let focus = window
        .use_keyed_state(
            ElementId::Name(format!("{id}-focus").into()),
            cx,
            |_, cx| cx.focus_handle(),
        )
        .read(cx)
        .clone();
    Tooltip::new(ElementId::Name(format!("{id}-tooltip").into()), explanation)
        .child(
            div()
                .id(ElementId::Name(id.into()))
                .track_focus(&focus)
                .role(Role::Group)
                .aria_label("Model modalities")
                .flex()
                .gap(px(12.))
                .items_center()
                .justify_end()
                .h(px(CELL_CONTENT_HEIGHT))
                .children(Modality::ORDER.iter().map(|m| {
                    div()
                        .size(px(20.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            icon(m.icon())
                                .size(IconSize::Md)
                                .color(if supported.contains(m) {
                                    IconColor::Primary
                                } else {
                                    IconColor::Disabled
                                }),
                        )
                })),
        )
        .into_any_element()
}

/// Upstream `UptimeStrip`: the month's 30 daily bars under a reading of the month, or of
/// the day under the pointer.
fn uptime_strip(
    this: &Entity<Comparison>,
    model: &'static Model,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = rustryx::theme::current(window, cx);
    let t = theme.tokens();
    let (days, average, spoken) = uptime_month(model);
    let (width, probe) = container_width(
        ElementId::Name(format!("table-comparison-uptime-{}", model.id).into()),
        window,
        cx,
    );
    let pitch = width.unwrap_or(0.) / UPTIME_DAYS as f32;
    let bar = MIN_BAR.max(pitch - BAR_GAP);
    let slot = bar + BAR_GAP;
    let hovered = this.read(cx).hovered_day.get(model.id).copied();
    let reading = match hovered {
        Some(i) => {
            let (_, status) = uptime_status(days[i], t);
            format!(
                "{} \u{b7} {}% \u{b7} {status}",
                day_label(i),
                uptime_text(days[i])
            )
        }
        None => average,
    };
    let leave = {
        let this = this.clone();
        let id = model.id;
        move |hovered: &bool, _: &mut Window, cx: &mut App| {
            if !*hovered {
                this.update(cx, |s, cx| {
                    if s.hovered_day.remove(id).is_some() {
                        cx.notify();
                    }
                })
            }
        }
    };
    Stack::vertical()
        .gap(SpacingStep::S1)
        .h_align(StackAlign::End)
        .w_full()
        .child(div().relative().w_full().h(px(0.)).child(probe))
        .child(VisuallyHidden::new().child(spoken))
        // Fixed height, so swapping the month's figure for a day's does not move the strip.
        .child(
            Stack::horizontal()
                .h(px(UPTIME_READING_HEIGHT))
                .v_align(StackAlign::Center)
                .child(
                    Text::new(reading)
                        .text_type(TextType::Body)
                        .color(TextColor::Primary),
                ),
        )
        .child(
            div()
                .id(ElementId::Name(
                    format!("table-comparison-strip-{}", model.id).into(),
                ))
                .flex()
                .h(px(BAR_HEIGHT))
                .on_hover(leave)
                .children(days.iter().enumerate().map(|(i, uptime)| {
                    let (color, _) = uptime_status(*uptime, t);
                    let this = this.clone();
                    let id = model.id;
                    // The pointer target is the whole slot, gap included, so the reading
                    // does not flicker back to the average between bars.
                    div()
                        .id(ElementId::Name(
                            format!("table-comparison-day-{id}-{i}").into(),
                        ))
                        .w(px(slot))
                        .h_full()
                        .flex()
                        .justify_center()
                        .on_hover(move |hovered: &bool, _, cx| {
                            if *hovered {
                                this.update(cx, |s, cx| {
                                    if s.hovered_day.insert(id, i) != Some(i) {
                                        cx.notify();
                                    }
                                })
                            }
                        })
                        .child(div().w(px(bar)).h_full().rounded(px(2.)).bg(color))
                })),
        )
        .into_any_element()
}

impl Render for Comparison {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let columns = self.columns(&this);
        let grouped = use_table_grouped_rows(
            GroupedRowsConfig::new(
                SPEC_ROWS.to_vec(),
                |row: &SpecRow| row.group.into(),
                self.collapsed.iter().cloned(),
                {
                    let this = this.clone();
                    move |key, _, cx| {
                        this.update(cx, |s, cx| {
                            if !s.collapsed.remove(&key) {
                                s.collapsed.insert(key);
                            }
                            cx.notify();
                        })
                    }
                },
            )
            .group_order(GROUP_ORDER)
            .row_key(|row: &SpecRow| row.id.into())
            // Level 3 sizing, level 2 in the outline: only the page heading is above them.
            .render_group_header(|key, _, _| {
                Stack::horizontal()
                    .gap(SpacingStep::S2)
                    .v_align(StackAlign::Center)
                    .child(
                        Heading::new(HeadingLevel::H3, key.clone())
                            .accessibility_level(HeadingLevel::H2),
                    )
                    .into_any_element()
            }),
        );
        let sticky = use_table_sticky_columns(["spec"], Vec::<SharedString>::new());
        let next_model = MODELS.iter().find(|m| !self.slots.contains(&m.id));
        let header = LayoutHeader::new().padding(SpacingStep::S4).child(
            Stack::horizontal()
                .gap(SpacingStep::S3)
                .v_align(StackAlign::Center)
                .wrap(StackWrap::Wrap)
                .child(
                    StackItem::new()
                        .size(StackItemSize::Fill)
                        .child(Heading::new(HeadingLevel::H1, "Compare models")),
                )
                .child(
                    Switch::new(
                        "table-comparison-highlight",
                        "Highlight best",
                        self.highlight,
                    )
                    .size(rustryx::components::indicator::ChoiceSize::Sm)
                    .on_change({
                        let this = this.clone();
                        move |v, _, cx| {
                            this.update(cx, |s, cx| {
                                s.highlight = v;
                                cx.notify();
                            })
                        }
                    }),
                )
                .child(
                    Button::new("table-comparison-add", "Add model")
                        .variant(ButtonVariant::Secondary)
                        .icon(icon(lucide::ADD).size(IconSize::Sm))
                        .disabled(next_model.is_none())
                        .on_click({
                            let next = next_model.map(|m| m.id);
                            move |_, _, cx| {
                                if let Some(id) = next {
                                    this.update(cx, |s, cx| {
                                        s.slots.push(id);
                                        cx.notify();
                                    })
                                }
                            }
                        }),
                ),
        );
        let layout = Layout::new()
            .height(LayoutHeight::Auto)
            // Past roughly this width the columns stop being scannable as a group.
            .content_width(px(1440.))
            .header(header)
            .content(
                LayoutContent::new("table-comparison-content")
                    .role(Role::Main)
                    .padding(SpacingStep::S4)
                    .child(
                        // The card gives the border, radius and clip; the cells carry the
                        // inset, read from the card's padding.
                        Card::new()
                            .padding(SpacingStep::S5)
                            .w_full()
                            .max_w_full()
                            .min_w_0()
                            .child(
                                Table::new("table-comparison-matrix")
                                    .data(grouped.data.clone())
                                    .columns(columns)
                                    .id_key_with(grouped.id_key)
                                    .density(TableDensity::Spacious)
                                    .dividers(TableDividers::Grid)
                                    .plugin("grouped", grouped.plugin)
                                    .plugin("sticky", sticky),
                            ),
                    ),
            );
        scrolling_page("table-comparison", layout, window, cx)
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-table-comparison", cx, |_, _| Comparison {
            slots: DEFAULT_SLOTS.to_vec(),
            highlight: true,
            collapsed: HashSet::new(),
            active_header: None,
            hovered_day: HashMap::new(),
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    type UptimeCase = (&'static str, [f64; 30], &'static str, &'static str);
    type CellCase = (&'static str, &'static str, &'static str);

    /// Upstream's uptime months and formatted cells, from its own functions under Node
    /// (`fixtures/table_comparison.rs`: every model's 30 days, reading and tally, and its
    /// 12 numeric cells).
    #[test]
    fn uptime_and_cells_match_upstream() {
        let (months, cells): (&[UptimeCase], &[CellCase]) =
            include!("fixtures/table_comparison.rs");
        for (id, days, average, spoken) in months {
            let model = model_by_id(id).expect(id);
            let (got, got_average, got_spoken) = uptime_month(model);
            assert_eq!(got.as_slice(), days.as_slice(), "{id}");
            assert_eq!(got_average, *average, "{id}");
            assert_eq!(got_spoken, *spoken, "{id}");
        }
        for (id, row, want) in cells {
            let model = model_by_id(id).expect(id);
            let row = SPEC_ROWS.iter().find(|r| r.id == *row).expect(row);
            let CellValue::Number(v) = (row.get)(model) else {
                panic!("{id} {}", row.id)
            };
            assert_eq!(
                row.format.map_or_else(|| whole(v), |f| f(v)),
                *want,
                "{id} {}",
                row.id
            );
        }
        assert_eq!(day_label(0), "Aug 9");
        assert_eq!(day_label(29), "Sep 7");
        assert_eq!(hash_id("atlas-4-flash"), 5018778069.);
    }

    /// Winners are scoped to the visible models, and ties all win.
    #[test]
    fn best_is_scoped_to_the_selected_models() {
        let mut c = Comparison {
            slots: DEFAULT_SLOTS.to_vec(),
            highlight: true,
            collapsed: HashSet::new(),
            active_header: None,
            hovered_day: HashMap::new(),
        };
        let best = c.best_by_row();
        assert_eq!(best["speed"], 214.);
        assert_eq!(best["input-price"], 0.075);
        assert!(!best.contains_key("provider"));
        c.slots = vec!["kestrel-v4-lite", "orion-mini-3"];
        assert_eq!(c.best_by_row()["speed"], 265.);
    }
}

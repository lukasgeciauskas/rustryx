//! Upstream template `dashboard-composition` ("Portfolio Dashboard"): an investment
//! portfolio: a time-range menu, four KPI cards, a year of portfolio value as a gradient
//! area chart beside the top holdings, the market's indices and stocks as cards with 24-hour
//! sparklines, and a trending-stocks table with colored change badges and trend lines.

use std::f64::consts::PI;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, ElementId, Hsla, IntoElement, ParentElement, Render, Role,
    SharedString, Window, px,
};
use rustryx::charts::{
    AreaOptions, AxisPosition, Chart, ChartAxis, ChartTooltip, Datum, LineOptions, MarginOverride,
    YBaseline, area, line,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::Card;
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::item::ItemDensity;
use rustryx::components::layout::{
    Divider, Grid, GridColumns, GridRepeat, GridSpan, Layout, LayoutContent, LayoutHeight,
    SpacingStep, Stack, StackAlign, StackItem,
};
use rustryx::components::link::Link;
use rustryx::components::list::{List, ListItem};
use rustryx::components::overlay::{DropdownMenu, MenuEntry, MenuItem};
use rustryx::components::people::{Avatar, AvatarSize};
use rustryx::components::status::{Badge, BadgeVariant};
use rustryx::components::table::{
    Table, TableColumn, TableDividers, TableRecord, TableValue, proportional,
};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType, TextWeight};
use rustryx::prelude::ElementSize;
use rustryx::theme::authoring::js::js_round;

use super::icons::{icon, outline};
use super::kit::{grid_lines, locale_int, to_fixed, toast};

/// Upstream's `portfolioData` anchors: (day, value) points the year's values follow.
const ANCHORS: [(u32, f64); 30] = [
    (0, 230000.),
    (14, 238000.),
    (28, 245000.),
    (42, 250000.),
    (56, 245000.),
    (70, 258000.),
    (84, 252000.),
    (98, 260000.),
    (112, 255000.),
    (126, 245000.),
    (140, 222000.),
    (154, 218000.),
    (168, 225000.),
    (182, 232000.),
    (196, 225000.),
    (210, 235000.),
    (224, 240000.),
    (238, 245000.),
    (252, 235000.),
    (266, 248000.),
    (280, 255000.),
    (294, 260000.),
    (308, 268000.),
    (322, 275000.),
    (336, 278000.),
    (350, 285000.),
    (364, 288000.),
    (378, 290000.),
    (392, 292000.),
    (406, 294200.),
];

/// Upstream `portfolioData`: a value a day for the 407 days, each at its month (`day * 12 /
/// 406`), following the anchors with deterministic noise.
fn portfolio_data() -> Vec<(f64, f64)> {
    let total_days = ANCHORS[ANCHORS.len() - 1].0;
    let month_per_day = 12. / f64::from(total_days);
    let mut ai = 0;
    (0..=total_days)
        .map(|day| {
            while ai < ANCHORS.len() - 2 && day >= ANCHORS[ai + 1].0 {
                ai += 1;
            }
            let (d0, v0) = ANCHORS[ai];
            let (d1, v1) = ANCHORS[ai + 1];
            let t = f64::from(day - d0) / f64::from(d1 - d0);
            let base = v0 + (v1 - v0) * t;
            let seed = (f64::from(day) * 12.9898 + 78.233).sin() * 43758.5453;
            let noise = (seed - seed.floor() - 0.5) * 3600.;
            (f64::from(day) * month_per_day, js_round(base + noise))
        })
        .collect()
}

/// A `genSpark` call: seed, start, end, volatility and point count.
type SparkSeed = (u32, f64, f64, f64, usize);

/// Upstream `genSpark`: a trend with layered waves, a damped random walk from a
/// deterministic LCG, and occasional spikes.
fn gen_spark((seed, start, end, volatility, n): SparkSeed) -> Vec<f64> {
    let mut s = seed;
    let mut rand = move || {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(s) / 4_294_967_296.
    };
    let seed = f64::from(seed);
    let mut drift = 0.;
    (0..n)
        .map(|i| {
            let t = i as f64 / (n - 1) as f64;
            let trend = start + (end - start) * t;
            let wave = (t * PI * 2.3 + seed * 0.13).sin() * volatility * 1.4
                + (t * PI * 5.7 + seed * 0.41).sin() * volatility * 0.9
                + (t * PI * 13.1 + seed * 0.07).sin() * volatility * 0.5;
            drift = drift * 0.55 + (rand() - 0.5) * volatility * 2.2;
            let spike = if rand() < 0.04 {
                (rand() - 0.5) * volatility * 4.
            } else {
                0.
            };
            trend + wave + drift + spike
        })
        .collect()
}

/// Upstream's x axis `ticks` and their `xAxisLabels`.
const X_LABELS: [(f64, &str); 5] = [
    (0., "Oct"),
    (3., "Jan"),
    (6., "Apr"),
    (9., "Jul"),
    (12., "Oct"),
];

/// Upstream's y axis `ticks`.
const Y_TICKS: [f64; 4] = [200_000., 240_000., 280_000., 320_000.];

/// Upstream `metrics`: value, change and label.
const METRICS: [(&str, &str, &str); 4] = [
    ("$294,200", "+14.8%", "Total value"),
    ("14.8%", "+2.1%", "Annual return"),
    ("2.8%", "$2,060/qtr", "Dividend yield"),
    ("23", "+4 YTD", "Total asset holdings"),
];

/// Upstream `topAssets`: ticker, name, value and change.
const TOP_ASSETS: [(&str, &str, &str, &str); 5] = [
    ("AAPL", "Apple Inc.", "$87,200", "+18.4%"),
    ("MSFT", "Microsoft Corp.", "$72,500", "+14.7%"),
    ("NVDA", "NVIDIA Corp.", "$63,800", "+31.2%"),
    ("VTI", "Vanguard Total Stock", "$58,400", "+11.3%"),
    ("BND", "Vanguard Total Bond", "$45,600", "+4.2%"),
];

/// Upstream's `marketIndices` entries.
struct MarketIndex {
    name: &'static str,
    ticker: &'static str,
    price: &'static str,
    change: &'static str,
    positive: bool,
    spark: SparkSeed,
}

/// Upstream `marketIndices`.
const MARKET_INDICES: [MarketIndex; 8] = [
    MarketIndex {
        name: "Dow Jones",
        ticker: "DJI",
        price: "43,821.67",
        change: "+0.42%",
        positive: true,
        spark: (1337, 78., 84., 3.2, 96),
    },
    MarketIndex {
        name: "NASDAQ",
        ticker: "IXIC",
        price: "18,942.18",
        change: "-0.50%",
        positive: false,
        spark: (2042, 86., 78., 3.8, 96),
    },
    MarketIndex {
        name: "S&P 500",
        ticker: "SPX",
        price: "5,918.33",
        change: "+0.21%",
        positive: true,
        spark: (3155, 71., 75., 2.8, 96),
    },
    MarketIndex {
        name: "NYSE Composite",
        ticker: "NYA",
        price: "19,752.41",
        change: "-0.20%",
        positive: false,
        spark: (4287, 70., 65., 3., 96),
    },
    MarketIndex {
        name: "NVIDIA Corp.",
        ticker: "NVDA",
        price: "$177.39",
        change: "+0.93%",
        positive: true,
        spark: (5519, 60., 67., 3.6, 96),
    },
    MarketIndex {
        name: "Intel Corp.",
        ticker: "INTC",
        price: "$50.38",
        change: "+4.89%",
        positive: true,
        spark: (6701, 40., 51., 2.6, 96),
    },
    MarketIndex {
        name: "Nokia Corp.",
        ticker: "NOK",
        price: "$8.82",
        change: "+6.65%",
        positive: true,
        spark: (7823, 30., 41., 2.4, 96),
    },
    MarketIndex {
        name: "Tesla, Inc.",
        ticker: "TSLA",
        price: "$360.59",
        change: "-5.42%",
        positive: false,
        spark: (8945, 90., 76., 4.2, 96),
    },
];

/// Upstream's `trendingStocks` entries, before their sparklines are drawn.
struct StockSeed {
    id: &'static str,
    ticker: &'static str,
    price: &'static str,
    daily_pts: f64,
    daily_pct: f64,
    week_chg: f64,
    spark: SparkSeed,
}

/// Upstream `trendingStocks`.
const TRENDING_STOCKS: [StockSeed; 10] = [
    StockSeed {
        id: "1",
        ticker: "AAPL",
        price: "$188.72",
        daily_pts: 1.35,
        daily_pct: 0.72,
        week_chg: 22.4,
        spark: (11023, 60., 70., 2.6, 48),
    },
    StockSeed {
        id: "2",
        ticker: "MSFT",
        price: "$415.6",
        daily_pts: 3.2,
        daily_pct: 0.78,
        week_chg: 18.6,
        spark: (12591, 55., 65., 2.4, 48),
    },
    StockSeed {
        id: "3",
        ticker: "NVDA",
        price: "$177.39",
        daily_pts: 1.65,
        daily_pct: 0.93,
        week_chg: 45.2,
        spark: (13744, 40., 68., 3.8, 48),
    },
    StockSeed {
        id: "4",
        ticker: "AMZN",
        price: "$186.5",
        daily_pts: -0.8,
        daily_pct: -0.43,
        week_chg: 15.3,
        spark: (14882, 70., 63., 2.5, 48),
    },
    StockSeed {
        id: "5",
        ticker: "GOOGL",
        price: "$155.72",
        daily_pts: 2.1,
        daily_pct: 1.37,
        week_chg: 12.8,
        spark: (15967, 50., 60., 2.7, 48),
    },
    StockSeed {
        id: "6",
        ticker: "META",
        price: "$505.3",
        daily_pts: 4.5,
        daily_pct: 0.9,
        week_chg: 35.1,
        spark: (17105, 45., 61., 3., 48),
    },
    StockSeed {
        id: "7",
        ticker: "TSLA",
        price: "$360.59",
        daily_pts: -20.67,
        daily_pct: -5.42,
        week_chg: -8.3,
        spark: (18249, 90., 64., 4.4, 48),
    },
    StockSeed {
        id: "8",
        ticker: "INTC",
        price: "$50.38",
        daily_pts: 2.35,
        daily_pct: 4.89,
        week_chg: -12.5,
        spark: (19388, 65., 57., 2.8, 48),
    },
    StockSeed {
        id: "9",
        ticker: "AMD",
        price: "$162.45",
        daily_pts: -1.2,
        daily_pct: -0.73,
        week_chg: 28.7,
        spark: (20471, 50., 63., 2.9, 48),
    },
    StockSeed {
        id: "10",
        ticker: "NFLX",
        price: "$628.9",
        daily_pts: 5.4,
        daily_pct: 0.87,
        week_chg: 42.1,
        spark: (21556, 42., 58., 2.6, 48),
    },
];

/// Upstream `StockRow`, its sparkline as chart data.
#[derive(Clone)]
struct StockRow {
    id: &'static str,
    ticker: &'static str,
    price: &'static str,
    daily_pts: f64,
    daily_pct: f64,
    week_chg: f64,
    spark: Rc<[Datum]>,
}

impl TableRecord for StockRow {
    fn value(&self, key: &str) -> TableValue {
        match key {
            "id" => self.id.into(),
            "ticker" => self.ticker.into(),
            "price" => self.price.into(),
            "dailyPts" => self.daily_pts.into(),
            "dailyPct" => self.daily_pct.into(),
            "weekChg" => self.week_chg.into(),
            _ => TableValue::Null,
        }
    }
}

/// Points as chart rows `{i, v}`.
fn spark_data(points: Vec<f64>) -> Rc<[Datum]> {
    points
        .into_iter()
        .enumerate()
        .map(|(i, v)| Datum::new().with("i", i).with("v", v))
        .collect()
}

/// The sparklines' green or red.
fn trend_color(positive: bool, t: &rustryx::theme::Tokens) -> Hsla {
    if positive {
        t.color.data_categorical_green
    } else {
        t.color.data_categorical_red
    }
}

/// Upstream `Sparkline` and `TrendSparkline`: a bare line fitted to its data
/// (`domain={['dataMin', 'dataMax']}`), 2 px from the top and bottom.
fn sparkline(id: ElementId, data: Rc<[Datum]>, color: Hsla, height: f64, stroke: f64) -> Chart {
    Chart::new(id, data, "i")
        .height(height)
        .margin(
            MarginOverride::default()
                .top(2.)
                .right(0.)
                .bottom(2.)
                .left(0.),
        )
        .y_baseline(YBaseline::Data)
        .series([line(
            "v",
            LineOptions::new().color(color).stroke_width(stroke),
        )])
}

/// Upstream `ColoredValue`.
fn colored_value(value: String, positive: bool) -> AnyElement {
    Badge::new(value)
        .variant(if positive {
            BadgeVariant::Green
        } else {
            BadgeVariant::Red
        })
        .into_any_element()
}

/// `(isPos ? '+' : '') + value.toFixed(digits) + suffix`.
fn signed(value: f64, digits: usize, suffix: &str) -> (String, bool) {
    let positive = value >= 0.;
    (
        format!(
            "{}{}{suffix}",
            if positive { "+" } else { "" },
            to_fixed(value, digits)
        ),
        positive,
    )
}

/// Upstream `trendingColumns`.
fn trending_columns(t: &rustryx::theme::Tokens) -> Vec<TableColumn<StockRow>> {
    let (green, red) = (trend_color(true, t), trend_color(false, t));
    let change = |key: &'static str,
                  header: &'static str,
                  digits: usize,
                  suffix: &'static str,
                  read: fn(&StockRow) -> f64| {
        TableColumn::new(key)
            .header(header)
            .width(proportional(1.))
            .render_cell(move |row: &StockRow, _, _| {
                let (text, positive) = signed(read(row), digits, suffix);
                colored_value(text, positive)
            })
    };
    vec![
        TableColumn::new("ticker")
            .header("Ticker")
            .width(proportional(1.))
            .render_cell(|row: &StockRow, _, _| {
                Text::new(row.ticker)
                    .text_type(TextType::Body)
                    .weight(TextWeight::Bold)
                    .into_any_element()
            }),
        TableColumn::new("price")
            .header("Price")
            .width(proportional(1.)),
        change("dailyPts", "Daily Chg (pts)", 2, "", |r| r.daily_pts),
        change("dailyPct", "Daily Chg (%)", 2, "%", |r| r.daily_pct),
        change("weekChg", "52W Chg (%)", 1, "%", |r| r.week_chg),
        TableColumn::new("spark")
            .header("24h Trend")
            .width(proportional(1.))
            .render_cell(move |row: &StockRow, _, _| {
                let color = if row.daily_pct >= 0. { green } else { red };
                sparkline(
                    ElementId::Name(format!("dashboard-composition-trend-{}", row.id).into()),
                    row.spark.clone(),
                    color,
                    24.,
                    1.,
                )
                .into_any_element()
            }),
    ]
}

/// The up or down arrow and the change beside a figure.
fn change_label(change: &'static str, positive: bool) -> Stack {
    Stack::horizontal()
        .gap(SpacingStep::S1)
        .v_align(StackAlign::Center)
        .child(if positive {
            icon(outline::ARROW_UP)
                .size(IconSize::Xsm)
                .color(IconColor::Success)
        } else {
            icon(outline::ARROW_DOWN)
                .size(IconSize::Xsm)
                .color(IconColor::Error)
        })
        .child(
            Text::new(change)
                .text_type(TextType::Body)
                .color(TextColor::Secondary),
        )
}

/// Upstream `MetricCard`.
fn metric_card((value, change, label): (&'static str, &'static str, &'static str)) -> AnyElement {
    let positive = !change.starts_with('-');
    Card::new()
        .child(
            Stack::vertical()
                .gap(SpacingStep::S1)
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S3)
                        .v_align(StackAlign::Center)
                        .child(
                            Text::new(value)
                                .text_type(TextType::Display3)
                                .weight(TextWeight::Bold),
                        )
                        .child(change_label(change, positive)),
                )
                .child(
                    Text::new(label)
                        .text_type(TextType::Body)
                        .color(TextColor::Secondary),
                ),
        )
        .into_any_element()
}

/// Upstream `MarketCard`.
fn market_card(index: &MarketIndex, spark: Rc<[Datum]>, t: &rustryx::theme::Tokens) -> AnyElement {
    Card::new()
        .child(
            Stack::vertical()
                .gap(SpacingStep::S4)
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S0)
                        .child(Heading::new(HeadingLevel::H3, index.name))
                        .child(
                            Text::new(index.ticker)
                                .text_type(TextType::Supporting)
                                .color(TextColor::Secondary),
                        ),
                )
                .child(sparkline(
                    ElementId::Name(
                        format!("dashboard-composition-market-{}", index.ticker).into(),
                    ),
                    spark,
                    trend_color(index.positive, t),
                    40.,
                    1.5,
                ))
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S3)
                        .v_align(StackAlign::Center)
                        .child(
                            Text::new(index.price)
                                .text_type(TextType::Display3)
                                .weight(TextWeight::Bold),
                        )
                        .child(change_label(index.change, index.positive)),
                ),
        )
        .into_any_element()
}

/// Upstream `AssetRow`.
fn asset_row(
    (ticker, name, value, change): (&'static str, &'static str, &'static str, &'static str),
) -> ListItem {
    ListItem::new_element(
        ElementId::Name(format!("dashboard-composition-asset-{ticker}").into()),
        Text::new(ticker).weight(TextWeight::Bold),
    )
    .description(name)
    .href("#")
    .start_content(
        Avatar::new(ElementId::Name(
            format!("dashboard-composition-avatar-{ticker}").into(),
        ))
        .name(ticker)
        .size(AvatarSize::Md),
    )
    .end_content(
        Stack::vertical()
            .gap(SpacingStep::S0)
            .h_align(StackAlign::End)
            .child(Text::new(value).text_type(TextType::Body))
            .child(Badge::new(change).variant(if change.starts_with('-') {
                BadgeVariant::Red
            } else {
                BadgeVariant::Green
            })),
    )
}

/// Upstream's `{minWidth, max, repeat}` columns.
fn columns(min_width: f32, max: u16, repeat: GridRepeat) -> GridColumns {
    GridColumns::Responsive {
        min_width: px(min_width),
        max: Some(max),
        repeat,
    }
}

/// The portfolio's data and state.
pub struct PortfolioDashboard {
    time_range: SharedString,
    portfolio: Rc<[Datum]>,
    market: Vec<Rc<[Datum]>>,
    stocks: Rc<[StockRow]>,
}

impl PortfolioDashboard {
    fn new() -> Self {
        PortfolioDashboard {
            time_range: "1 year".into(),
            portfolio: portfolio_data()
                .into_iter()
                .enumerate()
                .map(|(day, (month, value))| {
                    Datum::new()
                        .with("month", month)
                        .with("label", format!("Day {}", day + 1))
                        .with("value", value)
                })
                .collect(),
            market: MARKET_INDICES
                .iter()
                .map(|m| spark_data(gen_spark(m.spark)))
                .collect(),
            stocks: TRENDING_STOCKS
                .iter()
                .map(|s| StockRow {
                    id: s.id,
                    ticker: s.ticker,
                    price: s.price,
                    daily_pts: s.daily_pts,
                    daily_pct: s.daily_pct,
                    week_chg: s.week_chg,
                    spark: spark_data(gen_spark(s.spark)),
                })
                .collect(),
        }
    }

    /// Upstream `PortfolioChart`: the value as a green gradient area on a 200k to 320k scale.
    fn portfolio_chart(&self, t: &rustryx::theme::Tokens) -> AnyElement {
        let green = t.color.data_categorical_green;
        let tooltip = ChartTooltip::new().render(|_, rows, _, _| {
            let value = rows.first()?.value.as_ref()?.finite()?;
            // Upstream's Card is the chart's tooltip surface here.
            Some(
                Text::new(format!("${}", locale_int(js_round(value) as i64)))
                    .text_type(TextType::Supporting)
                    .into_any_element(),
            )
        });
        Chart::new(
            "dashboard-composition-portfolio",
            self.portfolio.clone(),
            "month",
        )
        .height(340.)
        // Recharts' margin with the 50 px y axis and the 30 px x axis inside it.
        .margin(
            MarginOverride::default()
                .top(10.)
                .right(10.)
                .bottom(35.)
                .left(50.),
        )
        .x_domain(0., 12.)
        .y_domain(200_000., 320_000.)
        .series(grid_lines(&Y_TICKS, t.color.border))
        .series([area(
            "value",
            AreaOptions::new()
                .color(green)
                .stroke_width(1.5)
                .gradient(true)
                .gradient_opacity(0.3, 0.05)
                .label("Value"),
        )])
        .axis(
            ChartAxis::new(AxisPosition::Bottom)
                .show_axis_line(false)
                // A tick a month; only upstream's quarters carry a label.
                .tick_count(12.)
                .max_ticks(13)
                .tick_format(|v| {
                    let v = v.to_number();
                    Some(
                        X_LABELS
                            .iter()
                            .find(|(at, _)| *at == v)
                            .map_or_else(SharedString::default, |(_, l)| (*l).into()),
                    )
                }),
        )
        .axis(
            ChartAxis::new(AxisPosition::Left)
                .tick_count(12.)
                .max_ticks(13)
                .tick_format(|v| {
                    let v = v.to_number();
                    Some(if Y_TICKS.contains(&v) {
                        format!("${}k", to_fixed(v / 1000., 0)).into()
                    } else {
                        SharedString::default()
                    })
                }),
        )
        .tooltip_config(tooltip)
        .into_any_element()
    }
}

impl Render for PortfolioDashboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        let this = cx.entity();
        let range_item = |label: &'static str| -> MenuEntry {
            let this = this.clone();
            MenuItem::new(label, label)
                .on_click(move |_, cx| {
                    this.update(cx, |s, cx| {
                        s.time_range = label.into();
                        cx.notify();
                    })
                })
                .into()
        };
        let header = Stack::horizontal()
            .h_align(StackAlign::Between)
            .v_align(StackAlign::Center)
            .child(Heading::new(HeadingLevel::H1, "My Portfolio"))
            .child(
                DropdownMenu::new("dashboard-composition-range")
                    .button_label(self.time_range.clone())
                    .button_variant(ButtonVariant::Secondary)
                    .button_size(ElementSize::Lg)
                    .chevron(true)
                    .items(
                        [
                            "1 month", "3 months", "6 months", "1 year", "5 years", "All time",
                        ]
                        .map(range_item),
                    ),
            );
        let kpis = Grid::new(columns(280., 2, GridRepeat::Fit))
            .id("dashboard-composition-kpis")
            .gap(SpacingStep::S4)
            .children((0..METRICS.len().div_ceil(2)).map(|i| {
                Grid::new(columns(280., 2, GridRepeat::Fit))
                    .id(("dashboard-composition-kpi-pair", i))
                    .gap(SpacingStep::S4)
                    .children(
                        METRICS[i * 2..(i * 2 + 2).min(METRICS.len())]
                            .iter()
                            .map(|m| metric_card(*m)),
                    )
            }));
        let card_header = |title: &'static str, id: &'static str, link: &'static str| {
            Stack::horizontal()
                .h_align(StackAlign::Between)
                .v_align(StackAlign::Center)
                .child(Heading::new(HeadingLevel::H3, title).accessibility_level(HeadingLevel::H2))
                .child(Link::new(id, link).href("#"))
        };
        let overview = Grid::new(columns(280., 4, GridRepeat::Fill))
            .id("dashboard-composition-overview")
            .gap(SpacingStep::S4)
            .span(
                GridSpan::new().columns(3).child(
                    Card::new().child(
                        Stack::vertical()
                            .gap(SpacingStep::S4)
                            .child(card_header(
                                "Portfolio Value",
                                "dashboard-composition-details",
                                "View details",
                            ))
                            .child(self.portfolio_chart(t)),
                    ),
                ),
            )
            .span(
                GridSpan::new().columns(1).child(
                    Card::new().child(
                        Stack::vertical()
                            .gap(SpacingStep::S4)
                            .child(card_header(
                                "Top Assets",
                                "dashboard-composition-all-assets",
                                "View all",
                            ))
                            .child(
                                List::new("dashboard-composition-assets")
                                    .density(ItemDensity::Spacious)
                                    .children(TOP_ASSETS.iter().map(|a| asset_row(*a))),
                            ),
                    ),
                ),
            );
        let market_header = Stack::horizontal()
            .h_align(StackAlign::Between)
            .v_align(StackAlign::Start)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S1)
                    .child(
                        Heading::new(HeadingLevel::H1, "Market Today")
                            .accessibility_level(HeadingLevel::H2),
                    )
                    .child(
                        Text::new("Past 24 hours")
                            .text_type(TextType::Body)
                            .color(TextColor::Secondary),
                    ),
            )
            .child(
                StackItem::new().child(
                    Button::new("dashboard-composition-more-market", "View more")
                        .variant(ButtonVariant::Secondary)
                        .size(ElementSize::Lg)
                        .on_click(|_, window, cx| {
                            // Demo only: replace this toast with the call that performs the action.
                            toast(
                                "Demo: the full market overview would open here",
                                "more-market",
                                window,
                                cx,
                            )
                        }),
                ),
            );
        let market = Grid::new(columns(320., 8, GridRepeat::Fit))
            .id("dashboard-composition-market")
            .gap(SpacingStep::S4)
            .children(
                MARKET_INDICES
                    .iter()
                    .zip(&self.market)
                    .map(|(m, spark)| market_card(m, spark.clone(), t)),
            );
        let trending = Card::new()
            .child(
                Stack::vertical()
                    .padding_block_end(SpacingStep::S4)
                    .child(Heading::new(HeadingLevel::H3, "Trending Stocks")),
            )
            .child(
                Table::new("dashboard-composition-trending")
                    .data(self.stocks.clone())
                    .columns(trending_columns(t))
                    .id_key("id")
                    .hover(true)
                    .dividers(TableDividers::Rows),
            );
        Layout::new().height(LayoutHeight::Fill).content(
            LayoutContent::new("dashboard-composition-content")
                .role(Role::Main)
                .padding(SpacingStep::S6)
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S6)
                        .child(header)
                        .child(kpis)
                        .child(overview)
                        .child(Divider::new())
                        .child(market_header)
                        .child(market)
                        .child(trending),
                ),
        )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-dashboard-composition", cx, |_, _| {
            PortfolioDashboard::new()
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The generated data against upstream's own generators under Node
    /// (`fixtures/dashboard_composition.rs`): every portfolio value exactly, and each
    /// sparkline's points to within the last bits of the platform's sine.
    #[test]
    fn data_matches_upstreams_generators() {
        type Golden = (&'static [f64], &'static [(SparkSeed, &'static [f64])]);
        let (values, sparks): Golden = include!("fixtures/dashboard_composition.rs");
        let ours: Vec<f64> = portfolio_data().into_iter().map(|(_, v)| v).collect();
        assert_eq!(ours, values);
        for (seed, want) in sparks {
            let got = gen_spark(*seed);
            assert_eq!(got.len(), want.len());
            for (a, b) in got.iter().zip(want.iter()) {
                assert!((a - b).abs() < 1e-9, "{seed:?}: {a} against {b}");
            }
        }
    }
}

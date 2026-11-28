//! Upstream template `dashboard` ("Analytics Dashboard"): three analytics bands under one
//! page: an active-users line chart (all users, desktop, mobile over 24 hours) with a
//! reload action, four headline metric cards with sparklines, the demographics (region and
//! role as stacked bars with their shares) and the engagement tables (top pages and top
//! events with inline progress bars).

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, ElementId, Hsla, IntoElement, ParentElement, Render, Role,
    SharedString, Styled, Window, px,
};
use rustryx::charts::{
    AxisPosition, Chart, ChartAxis, ChartTooltip, ChartValue, Datum, LineOptions, MarginOverride,
    line,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::Card;
use rustryx::components::feedback::ProgressBar;
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::layout::{
    Divider, Grid, GridColumns, GridRepeat, Layout, LayoutContent, LayoutHeight, SpacingStep,
    Stack, StackAlign, StackWrap, VisuallyHidden,
};
use rustryx::components::link::Link;
use rustryx::components::table::{
    Table, TableColumn, TableDensity, TableDividers, TableRecord, TableValue, pixel, proportional,
};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextElement, TextType};
use rustryx::prelude::ElementSize;

use super::icons::{icon, outline};
use super::kit::{
    DataColor, TipRow, auto_domain, grid_lines, legend_item, locale_int, stacked_bar, swatch,
    to_fixed, toast, tooltip_card,
};

/// Upstream `activeUsersData`: 96 points at 15-minute intervals, Apr 1 14:00 to Apr 2
/// 14:00: each point's label, then all users, desktop and mobile.
const ACTIVE_USERS: &[(&str, u32, u32, u32)] = include!("fixtures/dashboard_active_users.rs");

/// Upstream `xAxisTicks`: the points whose labels the time axis shows.
const X_AXIS_TICKS: [usize; 4] = [0, 32, 64, 95];

/// Upstream's y axis `ticks`, where its grid draws.
const Y_TICKS: [f64; 7] = [0., 20., 40., 60., 80., 100., 120.];

/// Upstream `metrics`: label, value, change and whether the change is good.
const METRICS: [(&str, &str, &str, bool); 4] = [
    ("Monthly Visitors", "27.3 k", "+18.2%", true),
    ("Monthly Page Views", "48.2 k", "+12.5%", true),
    ("Avg. Session", "4.5 min", "-14.3%", false),
    ("Bounce Rate", "42.3%", "-8.7%", false),
];

/// Upstream `sparklines`: 30 days per metric card.
const SPARKLINES: [[u32; 30]; 4] = [
    [
        48, 46, 44, 42, 40, 18, 16, 38, 36, 34, 32, 30, 12, 10, 28, 26, 28, 32, 36, 14, 12, 40, 44,
        48, 52, 56, 28, 24, 58, 62,
    ],
    [
        36, 38, 35, 37, 36, 14, 12, 38, 36, 34, 37, 35, 12, 10, 36, 34, 36, 35, 38, 14, 12, 40, 44,
        50, 54, 56, 26, 22, 58, 60,
    ],
    [
        58, 56, 60, 58, 62, 30, 26, 60, 58, 62, 60, 58, 28, 24, 56, 54, 50, 46, 42, 18, 14, 38, 36,
        34, 32, 30, 10, 8, 28, 26,
    ],
    [
        52, 56, 50, 54, 58, 62, 60, 54, 52, 56, 50, 54, 60, 58, 50, 48, 46, 44, 40, 46, 44, 38, 36,
        34, 36, 32, 38, 36, 30, 28,
    ],
];

/// A stacked bar's segment: label, value and color.
type Segment = (&'static str, u32, DataColor);

/// Upstream `regionData`.
const REGION_DATA: [Segment; 5] = [
    ("NORAM", 38, DataColor::Blue),
    ("EMEA", 28, DataColor::Orange),
    ("APAC", 22, DataColor::Green),
    ("LATAM", 8, DataColor::Purple),
    ("Other", 4, DataColor::Neutral),
];

/// Upstream `roleData`.
const ROLE_DATA: [Segment; 5] = [
    ("Engineer", 45, DataColor::Blue),
    ("Manager", 20, DataColor::Orange),
    ("Designer", 15, DataColor::Green),
    ("Data Scientist", 12, DataColor::Purple),
    ("Other", 8, DataColor::Neutral),
];

/// Upstream `PageRow`.
#[derive(Clone, Debug)]
struct PageRow {
    id: &'static str,
    page: &'static str,
    views: u32,
    new_users: &'static str,
    avg_time: &'static str,
    exits: &'static str,
}

impl TableRecord for PageRow {
    fn value(&self, key: &str) -> TableValue {
        match key {
            "id" => self.id.into(),
            "page" => self.page.into(),
            "views" => self.views.into(),
            "newUsers" => self.new_users.into(),
            "avgTime" => self.avg_time.into(),
            "exits" => self.exits.into(),
            _ => TableValue::Null,
        }
    }
}

/// Upstream `topPagesData`.
const TOP_PAGES: [PageRow; 10] = [
    PageRow {
        id: "1",
        page: "/home",
        views: 8420,
        new_users: "62.3%",
        avg_time: "3:42",
        exits: "18.5%",
    },
    PageRow {
        id: "2",
        page: "/products",
        views: 6150,
        new_users: "45.1%",
        avg_time: "4:15",
        exits: "22.8%",
    },
    PageRow {
        id: "3",
        page: "/pricing",
        views: 4830,
        new_users: "38.7%",
        avg_time: "2:58",
        exits: "35.2%",
    },
    PageRow {
        id: "4",
        page: "/blog",
        views: 3920,
        new_users: "71.4%",
        avg_time: "5:30",
        exits: "12.1%",
    },
    PageRow {
        id: "5",
        page: "/docs",
        views: 3410,
        new_users: "29.8%",
        avg_time: "6:12",
        exits: "8.4%",
    },
    PageRow {
        id: "6",
        page: "/about",
        views: 2980,
        new_users: "55.6%",
        avg_time: "2:15",
        exits: "28.3%",
    },
    PageRow {
        id: "7",
        page: "/contact",
        views: 2540,
        new_users: "48.2%",
        avg_time: "1:48",
        exits: "41.7%",
    },
    PageRow {
        id: "8",
        page: "/changelog",
        views: 2210,
        new_users: "22.1%",
        avg_time: "4:55",
        exits: "15.6%",
    },
    PageRow {
        id: "9",
        page: "/support",
        views: 1870,
        new_users: "59.3%",
        avg_time: "3:22",
        exits: "30.9%",
    },
    PageRow {
        id: "10",
        page: "/careers",
        views: 1520,
        new_users: "83.1%",
        avg_time: "2:34",
        exits: "45.2%",
    },
];

/// Upstream `EventRow`.
#[derive(Clone, Debug)]
struct EventRow {
    id: &'static str,
    event: &'static str,
    count: u32,
    users: u32,
    new_users: u32,
}

impl TableRecord for EventRow {
    fn value(&self, key: &str) -> TableValue {
        match key {
            "id" => self.id.into(),
            "event" => self.event.into(),
            "count" => self.count.into(),
            "users" => self.users.into(),
            "newUsers" => self.new_users.into(),
            _ => TableValue::Null,
        }
    }
}

/// Upstream `topEventsData`.
const TOP_EVENTS: [EventRow; 10] = [
    EventRow {
        id: "1",
        event: "page_view",
        count: 18420,
        users: 12300,
        new_users: 4920,
    },
    EventRow {
        id: "2",
        event: "session_start",
        count: 14850,
        users: 9870,
        new_users: 3950,
    },
    EventRow {
        id: "3",
        event: "first_visit",
        count: 8230,
        users: 8230,
        new_users: 8230,
    },
    EventRow {
        id: "4",
        event: "user_engagement",
        count: 6120,
        users: 4510,
        new_users: 1580,
    },
    EventRow {
        id: "5",
        event: "click",
        count: 3540,
        users: 2680,
        new_users: 940,
    },
    EventRow {
        id: "6",
        event: "scroll",
        count: 2910,
        users: 2140,
        new_users: 750,
    },
    EventRow {
        id: "7",
        event: "form_submit",
        count: 1870,
        users: 1350,
        new_users: 540,
    },
    EventRow {
        id: "8",
        event: "video_play",
        count: 1240,
        users: 980,
        new_users: 390,
    },
    EventRow {
        id: "9",
        event: "search",
        count: 960,
        users: 720,
        new_users: 290,
    },
    EventRow {
        id: "10",
        event: "share",
        count: 580,
        users: 410,
        new_users: 160,
    },
];

/// Upstream `topPagesColumns`.
fn top_pages_columns() -> Vec<TableColumn<PageRow>> {
    let max_views = TOP_PAGES.iter().map(|d| d.views).max().unwrap_or(0);
    vec![
        TableColumn::new("page").header("Page").width(pixel(160.)),
        TableColumn::new("views")
            .header("Views")
            .width(proportional(1.))
            .render_cell(move |item: &PageRow, _, _| {
                Stack::vertical()
                    .gap(SpacingStep::S1)
                    .w_full()
                    .child(
                        ProgressBar::new(
                            ElementId::Name(format!("dashboard-page-views-{}", item.id).into()),
                            format!("{} views", item.page),
                        )
                        .value(f64::from(item.views))
                        .max(f64::from(max_views))
                        .label_hidden(true),
                    )
                    .child(
                        Text::new(format!("{} views", locale_int(i64::from(item.views))))
                            .text_type(TextType::Supporting),
                    )
                    .into_any_element()
            }),
        TableColumn::new("newUsers")
            .header("New Users")
            .width(pixel(120.)),
        TableColumn::new("avgTime")
            .header("Avg. Time")
            .width(pixel(120.)),
    ]
}

/// Upstream `topEventsColumns`.
fn top_events_columns() -> Vec<TableColumn<EventRow>> {
    let max_count = TOP_EVENTS.iter().map(|d| d.count).max().unwrap_or(0);
    vec![
        TableColumn::new("event").header("Event").width(pixel(160.)),
        TableColumn::new("count")
            .header("Count")
            .width(proportional(1.))
            .render_cell(move |item: &EventRow, _, _| {
                Stack::vertical()
                    .gap(SpacingStep::S1)
                    .w_full()
                    .child(
                        ProgressBar::new(
                            ElementId::Name(format!("dashboard-event-count-{}", item.id).into()),
                            item.count.to_string(),
                        )
                        .value(f64::from(item.count))
                        .max(f64::from(max_count))
                        .label_hidden(true),
                    )
                    .child(
                        Text::new(locale_int(i64::from(item.count)))
                            .text_type(TextType::Supporting),
                    )
                    .into_any_element()
            }),
        TableColumn::new("users")
            .header("Users")
            .width(pixel(120.))
            .render_cell(|item: &EventRow, _, _| {
                locale_int(i64::from(item.users)).into_any_element()
            }),
        TableColumn::new("newUsers")
            .header("New Users")
            .width(pixel(120.))
            .render_cell(|item: &EventRow, _, _| {
                locale_int(i64::from(item.new_users)).into_any_element()
            }),
    ]
}

/// Upstream's `{minWidth, max: 2, repeat: 'fit'}` columns.
fn fit_columns(min_width: f32) -> GridColumns {
    GridColumns::Responsive {
        min_width: px(min_width),
        max: Some(2),
        repeat: GridRepeat::Fit,
    }
}

/// Upstream `chartColors`.
fn chart_colors(t: &rustryx::theme::Tokens) -> [Hsla; 3] {
    [
        t.color.data_categorical_blue,
        t.color.data_categorical_orange,
        t.color.data_categorical_purple,
    ]
}

/// Upstream `ActiveUsersChart`: three lines on a 0 to 120 scale, the time axis labelled at
/// `X_AXIS_TICKS`, a tooltip card and a legend below.
fn active_users_chart(data: Rc<[Datum]>, t: &rustryx::theme::Tokens) -> AnyElement {
    let [all, desktop, mobile] = chart_colors(t);
    let labels: Rc<[&'static str]> = X_AXIS_TICKS.iter().map(|i| ACTIVE_USERS[*i].0).collect();
    let tooltip = ChartTooltip::new().render(|x, rows, _, _| {
        let rows: Vec<TipRow> = rows
            .iter()
            .map(|row| {
                (
                    row.color,
                    row.label.clone(),
                    row.value
                        .as_ref()
                        .map_or_else(SharedString::default, ChartValue::to_js_string),
                )
            })
            .collect();
        let title = x.map_or_else(SharedString::default, ChartValue::to_js_string);
        Some(tooltip_card(title, rows))
    });
    Stack::vertical()
        .gap(SpacingStep::S3)
        .child(
            Chart::new("dashboard-active-users", data, "label")
                .height(300.)
                // Recharts' margin with the 40 px y axis and the 30 px x axis inside it.
                .margin(
                    MarginOverride::default()
                        .top(5.)
                        .right(10.)
                        .bottom(35.)
                        .left(40.),
                )
                .y_domain(0., 120.)
                .series(grid_lines(&Y_TICKS, t.color.border))
                .series([
                    line(
                        "allUsers",
                        LineOptions::new()
                            .label("All Users")
                            .color(all)
                            .stroke_width(2.),
                    ),
                    line(
                        "desktop",
                        LineOptions::new()
                            .label("Desktop")
                            .color(desktop)
                            .stroke_width(2.),
                    ),
                    line(
                        "mobile",
                        LineOptions::new()
                            .label("Mobile")
                            .color(mobile)
                            .stroke_width(2.),
                    ),
                ])
                .axis(
                    ChartAxis::new(AxisPosition::Bottom)
                        .show_axis_line(false)
                        // Every point is a tick; only upstream's four carry a label.
                        .max_ticks(ACTIVE_USERS.len())
                        .tick_format(move |v| {
                            let label = v.to_js_string();
                            Some(if labels.iter().any(|l| *l == label.as_ref()) {
                                label
                            } else {
                                SharedString::default()
                            })
                        }),
                )
                .axis(ChartAxis::new(AxisPosition::Left).tick_count(6.))
                .tooltip_config(tooltip),
        )
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S6)
                .v_align(StackAlign::Center)
                .child(legend_item(all, "All Users"))
                .child(legend_item(desktop, "Desktop"))
                .child(legend_item(mobile, "Mobile")),
        )
        .into_any_element()
}

/// Upstream `Sparkline`: a bare 40 px line on recharts' default `[0, 'auto']` y domain.
fn sparkline(id: usize, data: Rc<[Datum]>, color: Hsla) -> AnyElement {
    let (lo, hi) = auto_domain(f64::from(SPARKLINES[id].iter().copied().max().unwrap_or(0)));
    Chart::new(("dashboard-sparkline", id), data, "i")
        .height(40.)
        .y_domain(lo, hi)
        // Recharts' default chart margin.
        .margin(
            MarginOverride::default()
                .top(5.)
                .right(5.)
                .bottom(5.)
                .left(5.),
        )
        .series([line("v", LineOptions::new().color(color).stroke_width(1.5))])
        .into_any_element()
}

/// Upstream `MetricCard`.
fn metric_card(index: usize, spark: Rc<[Datum]>, t: &rustryx::theme::Tokens) -> AnyElement {
    let (label, value, change, positive) = METRICS[index];
    Card::new()
        .child(
            Stack::vertical()
                .gap(SpacingStep::S2)
                .child(Heading::new(HeadingLevel::H4, label).accessibility_level(HeadingLevel::H3))
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .v_align(StackAlign::Center)
                        .child(
                            Heading::new(HeadingLevel::H2, value)
                                .accessibility_level(HeadingLevel::H4),
                        )
                        .child(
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
                                ),
                        ),
                )
                .child(
                    Text::new("Last 30 days vs. Previous")
                        .text_type(TextType::Supporting)
                        .color(TextColor::Secondary),
                )
                .child(sparkline(index, spark, t.color.data_categorical_blue)),
        )
        .into_any_element()
}

/// Upstream `StackedBarCard`: the segments as one 24 px bar with rounded ends, and a
/// legend of each segment's value and share.
fn stacked_bar_card(
    title: &'static str,
    data: &[Segment],
    t: &rustryx::theme::Tokens,
) -> AnyElement {
    let total: u32 = data.iter().map(|d| d.1).sum();
    let bar = stacked_bar(
        &data
            .iter()
            .map(|(_, value, color)| (f64::from(*value), color.token(t)))
            .collect::<Vec<_>>(),
    );
    Card::new()
        .child(
            Stack::vertical()
                .gap(SpacingStep::S4)
                .child(Heading::new(HeadingLevel::H4, title).accessibility_level(HeadingLevel::H3))
                .child(bar)
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S4)
                        .wrap(StackWrap::Wrap)
                        .children(data.iter().map(|(label, value, color)| {
                            Stack::vertical()
                                .gap(SpacingStep::S0)
                                .child(
                                    Stack::horizontal()
                                        .gap(SpacingStep::S2)
                                        .v_align(StackAlign::Center)
                                        .child(swatch(color.token(t)))
                                        .child(Text::new(*label).text_type(TextType::Supporting)),
                                )
                                .child(
                                    Text::new(format!(
                                        "{value} - {}%",
                                        to_fixed(f64::from(*value) / f64::from(total) * 100., 2)
                                    ))
                                    .text_type(TextType::Supporting)
                                    .color(TextColor::Secondary),
                                )
                        })),
                ),
        )
        .into_any_element()
}

/// Upstream `TableCard`.
fn table_card<T: TableRecord + Clone>(
    id: &'static str,
    title: &'static str,
    link_label: &'static str,
    data: Rc<[T]>,
    columns: Vec<TableColumn<T>>,
) -> AnyElement {
    Card::new()
        .child(
            Stack::horizontal()
                .h_align(StackAlign::Between)
                .v_align(StackAlign::Center)
                .padding_block_end(SpacingStep::S6)
                .child(Heading::new(HeadingLevel::H4, title).accessibility_level(HeadingLevel::H3))
                .child(
                    Link::new(ElementId::Name(format!("{id}-link").into()), link_label).href("#"),
                ),
        )
        .child(
            Table::new(id)
                .data(data)
                .columns(columns)
                .id_key("id")
                .density(TableDensity::Compact)
                .dividers(TableDividers::Rows)
                .hover(true),
        )
        .into_any_element()
}

/// A section's heading and its secondary action.
fn section_header(
    id: &'static str,
    title: &'static str,
    action: &'static str,
    toast_body: &'static str,
    toast_id: &'static str,
    reload: bool,
) -> AnyElement {
    let mut button = Button::new(id, action)
        .variant(ButtonVariant::Secondary)
        .size(ElementSize::Md)
        .on_click(move |_, window, cx| {
            // Demo only: replace this toast with the call that performs the action.
            toast(toast_body, toast_id, window, cx)
        });
    if reload {
        button = button.icon(icon(outline::REFRESH).size(IconSize::Sm));
    }
    Stack::horizontal()
        .h_align(StackAlign::Between)
        .v_align(StackAlign::Center)
        .child(Heading::new(HeadingLevel::H3, title).accessibility_level(HeadingLevel::H2))
        .child(button)
        .into_any_element()
}

/// The dashboard's data, made once so the charts and tables keep their identity.
pub struct Dashboard {
    active_users: Rc<[Datum]>,
    sparklines: Vec<Rc<[Datum]>>,
    top_pages: Rc<[PageRow]>,
    top_events: Rc<[EventRow]>,
}

impl Dashboard {
    fn new() -> Self {
        Dashboard {
            active_users: ACTIVE_USERS
                .iter()
                .map(|(label, all, desktop, mobile)| {
                    Datum::new()
                        .with("label", *label)
                        .with("allUsers", *all)
                        .with("desktop", *desktop)
                        .with("mobile", *mobile)
                })
                .collect(),
            sparklines: SPARKLINES
                .iter()
                .map(|series| {
                    series
                        .iter()
                        .enumerate()
                        .map(|(i, v)| Datum::new().with("i", i).with("v", *v))
                        .collect()
                })
                .collect(),
            top_pages: TOP_PAGES.to_vec().into(),
            top_events: TOP_EVENTS.to_vec().into(),
        }
    }
}

impl Render for Dashboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        let metric_grids = [0usize, 2].map(|start| {
            Grid::new(fit_columns(240.))
                .id(("dashboard-metrics", start))
                .gap(SpacingStep::S4)
                .children((start..start + 2).map(|i| metric_card(i, self.sparklines[i].clone(), t)))
        });
        Layout::new().height(LayoutHeight::Fill).content(
            LayoutContent::new("dashboard-content")
                .role(Role::Main)
                .padding(SpacingStep::S6)
                .child(VisuallyHidden::new().child(Text::new("Dashboard").element(TextElement::H1)))
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S6)
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S6)
                                .child(section_header(
                                    "dashboard-reload",
                                    "Active users",
                                    "Reload",
                                    "Demo: the active-users data would reload here",
                                    "reload-active-users",
                                    true,
                                ))
                                .child(active_users_chart(self.active_users.clone(), t)),
                        )
                        .child(
                            Grid::new(fit_columns(320.))
                                .id("dashboard-metric-rows")
                                .gap(SpacingStep::S4)
                                .children(metric_grids),
                        )
                        .child(Divider::new())
                        .child(section_header(
                            "dashboard-more-demographics",
                            "Demographics",
                            "View more",
                            "Demo: the full demographics breakdown would open here",
                            "more-demographics",
                            false,
                        ))
                        .child(
                            Grid::new(fit_columns(320.))
                                .id("dashboard-demographics")
                                .gap(SpacingStep::S4)
                                .child(stacked_bar_card("Region", &REGION_DATA, t))
                                .child(stacked_bar_card("Role", &ROLE_DATA, t)),
                        )
                        .child(Divider::new())
                        .child(section_header(
                            "dashboard-more-engagement",
                            "Engagement",
                            "View more",
                            "Demo: the full engagement report would open here",
                            "more-engagement",
                            false,
                        ))
                        .child(
                            Grid::new(fit_columns(320.))
                                .id("dashboard-engagement")
                                .gap(SpacingStep::S4)
                                .child(table_card(
                                    "dashboard-top-pages",
                                    "Top pages",
                                    "All pages",
                                    self.top_pages.clone(),
                                    top_pages_columns(),
                                ))
                                .child(table_card(
                                    "dashboard-top-events",
                                    "Top events",
                                    "All events",
                                    self.top_events.clone(),
                                    top_events_columns(),
                                )),
                        ),
                ),
        )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-dashboard", cx, |_, _| Dashboard::new())
        .into_any_element()
}

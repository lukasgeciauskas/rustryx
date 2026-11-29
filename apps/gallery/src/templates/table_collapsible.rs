//! Upstream template `table-collapsible` ("Collapsible Table"): connected financial accounts in
//! four collapsible cards (bank accounts, credit cards, payment processors, investments),
//! each with its own sortable table and columns, a group count and running total in its
//! trigger, rows that expand into a history chart, one time range driving every Change
//! figure and chart, Expand all / Collapse all, and a compact layout below 720 px.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, ElementId, Entity, Hsla, IntoElement, ParentElement, Render, Role,
    SharedString, Styled, Window, div, px,
};
use rustryx::charts::{
    AreaOptions, AxisPosition, Chart, ChartTooltip, CurveType, Datum, MarginOverride,
    ReferenceLineOptions, area, reference_line,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::collapsible::Collapsible;
use rustryx::components::containers::Card;
use rustryx::components::feedback::{ProgressBar, ProgressVariant};
use rustryx::components::icon::{Icon, IconColor, IconSize};
use rustryx::components::layout::{
    Layout, LayoutContent, LayoutHeader, LayoutHeight, SpacingStep, Stack, StackAlign, StackItem,
    StackItemSize, StackWrap,
};
use rustryx::components::segmented::{SegmentedControl, SegmentedControlItem};
use rustryx::components::status::{Badge, BadgeVariant};
use rustryx::components::table::{
    SortableStateConfig, Table, TableColumn, TableColumnAlign, TableDensity, TableDividers,
    TableRecord, TableRowExpansion, TableValue, pixel, proportional, use_table_sortable_state,
};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType, TextWeight};
use rustryx::components::token::{Token, TokenColor};
use rustryx::prelude::ElementSize;
use rustryx::theme::authoring::js::js_round;

use super::icons::{icon, outline};
use super::kit::{intl_decimal, intl_usd, recharts_axis};
use super::{container_width, scrolling_page};

/// Upstream's four groups (`GROUP_IDS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Group {
    Bank,
    Cards,
    Processors,
    Investments,
}

impl Group {
    const ALL: [Group; 4] = [
        Group::Bank,
        Group::Cards,
        Group::Processors,
        Group::Investments,
    ];

    fn key(self) -> &'static str {
        match self {
            Group::Bank => "bank",
            Group::Cards => "cards",
            Group::Processors => "processors",
            Group::Investments => "investments",
        }
    }

    /// The volatility `historyFor` gives the group's accounts.
    fn volatility(self) -> f64 {
        match self {
            Group::Bank => 0.014,
            Group::Cards => 0.016,
            Group::Processors => 0.04,
            Group::Investments => 0.008,
        }
    }
}

/// One account, whatever its group: upstream's `BankAccount`, `CreditCardAccount`,
/// `ProcessorAccount` and `InvestmentAccount` in one shape, money in cents.
#[derive(Clone, Debug)]
struct Account {
    id: &'static str,
    group: Group,
    name: &'static str,
    /// The supporting line under the name: institution and mask, issuer and mask,
    /// merchant id or custodian.
    detail: &'static str,
    /// A bank account's type.
    kind: &'static str,
    /// The figure the group is headlined by: available, balance, pending payout or
    /// market value.
    primary_cents: i64,
    /// The card's limit, the processor's fees (MTD) or the investment's cost basis.
    secondary_cents: i64,
    trend: f64,
}

impl TableRecord for Account {
    fn value(&self, key: &str) -> TableValue {
        match key {
            "id" => self.id.into(),
            "name" => self.name.into(),
            "kind" => self.kind.into(),
            _ => TableValue::Null,
        }
    }
}

/// Upstream `BANK_ACCOUNTS`, `CREDIT_CARDS`, `PROCESSORS` and `INVESTMENTS`.
const ACCOUNTS: [Account; 13] = [
    Account {
        id: "bank-1",
        group: Group::Bank,
        name: "Operating",
        detail: "First Meridian Bank · ••4417",
        kind: "Checking",
        primary_cents: 84215600,
        secondary_cents: 0,
        trend: 0.00022,
    },
    Account {
        id: "bank-2",
        group: Group::Bank,
        name: "Payroll",
        detail: "First Meridian Bank · ••8830",
        kind: "Checking",
        primary_cents: 21940800,
        secondary_cents: 0,
        trend: 0.00004,
    },
    Account {
        id: "bank-3",
        group: Group::Bank,
        name: "Tax reserve",
        detail: "Harborline Credit Union · ••1265",
        kind: "Savings",
        primary_cents: 47500000,
        secondary_cents: 0,
        trend: 0.00009,
    },
    Account {
        id: "bank-4",
        group: Group::Bank,
        name: "Treasury sweep",
        detail: "Northgate Financial · ••7702",
        kind: "Money market",
        primary_cents: 132800000,
        secondary_cents: 0,
        trend: 0.00033,
    },
    Account {
        id: "card-1",
        group: Group::Cards,
        name: "Corporate — Engineering",
        detail: "Meridian Business Card · ••2041",
        kind: "",
        primary_cents: 4182300,
        secondary_cents: 15000000,
        trend: 0.00042,
    },
    Account {
        id: "card-2",
        group: Group::Cards,
        name: "Corporate — Travel",
        detail: "Meridian Business Card · ••6688",
        kind: "",
        primary_cents: 9640500,
        secondary_cents: 12000000,
        trend: 0.00071,
    },
    Account {
        id: "card-3",
        group: Group::Cards,
        name: "Vendor payments",
        detail: "Northgate Commercial · ••3319",
        kind: "",
        primary_cents: 1205000,
        secondary_cents: 25000000,
        trend: -0.00018,
    },
    Account {
        id: "proc-1",
        group: Group::Processors,
        name: "Stripe",
        detail: "acct_1Qf82LmR",
        kind: "",
        primary_cents: 18442900,
        secondary_cents: 612400,
        trend: 0.00058,
    },
    Account {
        id: "proc-2",
        group: Group::Processors,
        name: "PayPal Commerce",
        detail: "MRC-88214-XT",
        kind: "",
        primary_cents: 3218650,
        secondary_cents: 148900,
        trend: -0.00024,
    },
    Account {
        id: "proc-3",
        group: Group::Processors,
        name: "Adyen",
        detail: "AD-NORTHWIND-01",
        kind: "",
        primary_cents: 7905100,
        secondary_cents: 233050,
        trend: 0.00031,
    },
    Account {
        id: "inv-1",
        group: Group::Investments,
        name: "Short-duration treasuries",
        detail: "Northgate Asset Management",
        kind: "",
        primary_cents: 245180000,
        secondary_cents: 240000000,
        trend: 0.00012,
    },
    Account {
        id: "inv-2",
        group: Group::Investments,
        name: "Corporate bond ladder",
        detail: "Northgate Asset Management",
        kind: "",
        primary_cents: 98420000,
        secondary_cents: 100000000,
        trend: -0.00006,
    },
    Account {
        id: "inv-3",
        group: Group::Investments,
        name: "Money market fund",
        detail: "Harborline Capital",
        kind: "",
        primary_cents: 61050000,
        secondary_cents: 61000000,
        trend: 0.00003,
    },
];

fn accounts(group: Group) -> Vec<Account> {
    ACCOUNTS
        .iter()
        .filter(|a| a.group == group)
        .cloned()
        .collect()
}

/// Upstream `money`: cents as US dollars.
fn money(cents: i64) -> String {
    intl_usd(cents as f64 / 100., 2, 2)
}

/// Upstream `RANGE_IDS` and `RANGE_DAYS`.
const RANGES: [(&str, usize); 5] = [("1W", 7), ("1M", 30), ("3M", 90), ("YTD", 273), ("1Y", 365)];

fn range_days(range: &str) -> usize {
    RANGES
        .iter()
        .find(|(id, _)| *id == range)
        .map_or(273, |(_, d)| *d)
}

/// Upstream `SERIES_DAYS`.
const SERIES_DAYS: usize = 365;

/// Days since 1970-01-01 of a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil month and day of a day count since 1970-01-01.
fn month_day(days: i64) -> (usize, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (m as usize, d)
}

/// Upstream `dayLabel`: the date `days_ago` days before Sep 30, 2025.
fn day_label(days_ago: usize) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (m, d) = month_day(days_from_civil(2025, 9, 30) - days_ago as i64);
    format!("{} {d}", MONTHS[m - 1])
}

/// Upstream `seedFrom`: FNV-1a over the id's UTF-16 units.
fn seed_from(id: &str) -> u32 {
    let mut hash: u32 = 2_166_136_261;
    for unit in id.encode_utf16() {
        hash ^= u32::from(unit);
        hash = hash.wrapping_mul(16_777_619);
    }
    hash
}

/// Upstream `historyFor`: a year of daily values ending at the account's figure, walked
/// back by a xorshift with JavaScript's 32-bit arithmetic.
fn history_for(account: &Account) -> Vec<f64> {
    let seed = seed_from(account.id);
    let mut state: i32 = if seed == 0 { 1 } else { seed as i32 };
    let mut random = || {
        state ^= state.wrapping_shl(13);
        state ^= ((state as u32) >> 17) as i32;
        state ^= state.wrapping_shl(5);
        f64::from((state as u32) % 10_000) / 10_000. - 0.5
    };
    let volatility = account.group.volatility();
    let mut series = vec![0.; SERIES_DAYS];
    let mut value = account.primary_cents as f64;
    series[SERIES_DAYS - 1] = value;
    for day in (0..SERIES_DAYS - 1).rev() {
        value /= 1. + account.trend + random() * volatility;
        series[day] = js_round(value).max(1.);
    }
    series
}

/// Every account's year (upstream `HISTORY`), built once.
struct History(Vec<(&'static str, Vec<f64>)>);

impl History {
    fn new() -> Self {
        History(ACCOUNTS.iter().map(|a| (a.id, history_for(a))).collect())
    }

    /// Upstream `windowOf`.
    fn window(&self, id: &str, range: &str) -> &[f64] {
        let series = self
            .0
            .iter()
            .find(|(i, _)| *i == id)
            .map_or(&[][..], |(_, s)| s);
        &series[series.len().saturating_sub(range_days(range))..]
    }

    /// Upstream `changePercentOf`.
    fn change_percent(&self, id: &str, range: &str) -> f64 {
        let points = self.window(id, range);
        let (Some(start), Some(end)) = (points.first(), points.last()) else {
            return 0.;
        };
        if *start == 0. {
            return 0.;
        }
        (end - start) / start.abs() * 100.
    }
}

/// Upstream `percentFormat`: one decimal.
fn percent(v: f64) -> String {
    intl_decimal(v, 1, 1)
}

/// Upstream `axisTicks`: five evenly spaced dates, whatever the window.
fn axis_ticks(count: usize) -> Vec<usize> {
    let stops = count.min(5);
    if stops < 2 {
        return vec![0];
    }
    (0..stops)
        .map(|stop| js_round((stop * (count - 1)) as f64 / (stops - 1) as f64) as usize)
        .collect()
}

/// Upstream `COMPACT_BELOW_PX`.
const COMPACT_BELOW_PX: f32 = 720.;
/// Upstream `CHART_HEIGHT`.
const CHART_HEIGHT: f64 = 132.;
/// Upstream `TILE_SIZE`: the category tile, at the rows' chevron column.
const TILE_SIZE: f32 = 24.;

/// The page's state.
pub struct Accounts {
    open_groups: HashSet<Group>,
    range: SharedString,
    expanded_rows: HashSet<SharedString>,
    history: Rc<History>,
}

/// Upstream `Figure`: a tabular figure.
fn figure(text: String) -> AnyElement {
    Text::new(text).tabular_numbers(true).into_any_element()
}

/// The name column every table opens with: the name over its supporting line.
fn name_cell(account: &Account) -> AnyElement {
    Stack::vertical()
        .gap(SpacingStep::S0)
        .child(Text::new(account.name))
        .child(Text::new(account.detail).text_type(TextType::Supporting))
        .into_any_element()
}

/// Up when the change is up, good when it is up (for a liability, when it is down).
fn direction(history: &History, id: &str, range: &str, liability: bool) -> (f64, bool, bool) {
    let p = history.change_percent(id, range);
    let up = p >= 0.;
    (p, up, if liability { !up } else { up })
}

/// Upstream `ChangeCell`.
fn change_cell(history: &History, account: &Account, range: &str) -> AnyElement {
    let (p, up, good) = direction(history, account.id, range, account.group == Group::Cards);
    Stack::horizontal()
        .h_align(StackAlign::End)
        .child(
            Token::new(
                ElementId::Name(format!("table-collapsible-change-{}", account.id).into()),
                format!("{}{}%", if up { "+" } else { "\u{2212}" }, percent(p.abs())),
            )
            .size(ElementSize::Sm)
            .color(if good {
                TokenColor::Green
            } else {
                TokenColor::Red
            }),
        )
        .into_any_element()
}

/// Upstream `CompactValueCell`: the headline figure, and under it the direction and size
/// of its move.
fn compact_value_cell(
    history: &History,
    account: &Account,
    range: &str,
    t: &rustryx::theme::Tokens,
) -> AnyElement {
    let (p, up, good) = direction(history, account.id, range, account.group == Group::Cards);
    let color = if good {
        t.color.text_green
    } else {
        t.color.text_red
    };
    Stack::vertical()
        .gap(SpacingStep::S0)
        .h_align(StackAlign::End)
        .child(figure(money(account.primary_cents)))
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S0_5)
                .v_align(StackAlign::Center)
                .text_color(color)
                .child(
                    Icon::new(if up { "arrowUp" } else { "arrowDown" })
                        .size(IconSize::Xsm)
                        .color(IconColor::Inherit),
                )
                .child(
                    Text::new(format!("{}%", percent(p.abs())))
                        .text_type(TextType::Supporting)
                        .color(TextColor::Inherit),
                ),
        )
        .into_any_element()
}

/// Upstream `UtilizationCell`: bar and reading on one line.
fn utilization_cell(card: &Account) -> AnyElement {
    let pct = js_round(card.primary_cents as f64 / card.secondary_cents as f64 * 100.);
    Stack::horizontal()
        .gap(SpacingStep::S2)
        .v_align(StackAlign::Center)
        .w_full()
        .child(
            StackItem::new().size(StackItemSize::Fill).child(
                ProgressBar::new(
                    ElementId::Name(format!("table-collapsible-utilization-{}", card.id).into()),
                    format!("{} utilization", card.name),
                )
                .label_hidden(true)
                .value(pct)
                .variant(ProgressVariant::Neutral),
            ),
        )
        .child(Text::new(format!("{pct}%")).tabular_numbers(true))
        .into_any_element()
}

type Cell = Rc<dyn Fn(&Account, &mut Window, &mut App) -> AnyElement>;

fn column(
    key: &'static str,
    header: &'static str,
    width: rustryx::components::table::ColumnWidth,
    end: bool,
    cell: Cell,
) -> TableColumn<Account> {
    let mut c = TableColumn::new(key)
        .header(header)
        .sortable(true)
        .width(width)
        .render_cell(move |a: &Account, window, cx| cell(a, window, cx));
    if end {
        c = c.align(TableColumnAlign::End);
    }
    c
}

impl Accounts {
    /// A group's columns, full or compact (upstream `bankColumns`, `bankCompactColumns`
    /// and the rest).
    fn columns(&self, group: Group, compact: bool) -> Vec<TableColumn<Account>> {
        let history = self.history.clone();
        let range: SharedString = self.range.clone();
        let change = {
            let (history, range) = (history.clone(), range.clone());
            column(
                "change",
                "Change",
                pixel(110.),
                true,
                Rc::new(move |a, _, _| change_cell(&history, a, &range)),
            )
        };
        let name_header = match group {
            Group::Bank | Group::Investments => "Account",
            Group::Cards => "Card",
            Group::Processors => "Processor",
        };
        let name = column(
            "name",
            name_header,
            proportional(2.),
            false,
            Rc::new(|a, _, _| name_cell(a)),
        );
        let (primary_key, primary_header) = match group {
            Group::Bank => ("available", "Available"),
            Group::Cards => ("balance", "Balance"),
            Group::Processors => ("pendingPayout", "Pending payout"),
            Group::Investments => ("marketValue", "Market value"),
        };
        if compact {
            let (history, range) = (history.clone(), range.clone());
            return vec![
                name,
                column(
                    primary_key,
                    primary_header,
                    pixel(150.),
                    true,
                    Rc::new(move |a, window, cx| {
                        let theme = rustryx::theme::current(window, cx);
                        compact_value_cell(&history, a, &range, theme.tokens())
                    }),
                ),
            ];
        }
        let primary = column(
            primary_key,
            primary_header,
            pixel(150.),
            true,
            Rc::new(|a, _, _| figure(money(a.primary_cents))),
        );
        let secondary = |key: &'static str, header: &'static str| {
            column(
                key,
                header,
                pixel(150.),
                true,
                Rc::new(|a, _, _| figure(money(a.secondary_cents))),
            )
        };
        match group {
            Group::Bank => vec![
                name,
                column(
                    "kind",
                    "Type",
                    pixel(150.),
                    false,
                    Rc::new(|a, _, _| Text::new(a.kind).into_any_element()),
                ),
                primary,
                change,
            ],
            // Utilization sits where every other group puts its qualifier, so the money
            // columns start at the same place in all four tables.
            Group::Cards => vec![
                name,
                column(
                    "utilization",
                    "Utilization",
                    pixel(150.),
                    false,
                    Rc::new(|a, _, _| utilization_cell(a)),
                ),
                primary,
                secondary("limit", "Limit"),
                change,
            ],
            Group::Processors => vec![name, primary, secondary("feesMtd", "Fees (MTD)"), change],
            Group::Investments => vec![name, primary, secondary("costBasis", "Cost basis"), change],
        }
    }

    /// Upstream `GroupTable`: sorted by any column (Change by the page's range), rows
    /// expanding into their chart.
    fn group_table(
        &self,
        group: Group,
        compact: bool,
        this: &Entity<Self>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let history = self.history.clone();
        let range = self.range.clone();
        let rows = accounts(group);
        let change = {
            let (history, range) = (history.clone(), range.clone());
            move |a: &Account, b: &Account| {
                history
                    .change_percent(a.id, &range)
                    .total_cmp(&history.change_percent(b.id, &range))
            }
        };
        let by_cents = |f: fn(&Account) -> i64| move |a: &Account, b: &Account| f(a).cmp(&f(b));
        let mut config = SortableStateConfig::new(rows)
            .comparator("name", |a: &Account, b: &Account| {
                a.name.to_lowercase().cmp(&b.name.to_lowercase())
            })
            .comparator("change", change);
        config = match group {
            Group::Bank => config
                .comparator("kind", |a: &Account, b: &Account| a.kind.cmp(b.kind))
                .comparator("available", by_cents(|a| a.primary_cents)),
            // Utilization is a ratio: sorting it by balance would rank a maxed-out small
            // card below a barely touched large one.
            Group::Cards => config
                .comparator("utilization", |a: &Account, b: &Account| {
                    let r = |x: &Account| x.primary_cents as f64 / x.secondary_cents as f64;
                    r(a).total_cmp(&r(b))
                })
                .comparator("balance", by_cents(|a| a.primary_cents))
                .comparator("limit", by_cents(|a| a.secondary_cents)),
            Group::Processors => config
                .comparator("pendingPayout", by_cents(|a| a.primary_cents))
                .comparator("feesMtd", by_cents(|a| a.secondary_cents)),
            Group::Investments => config
                .comparator("marketValue", by_cents(|a| a.primary_cents))
                .comparator("costBasis", by_cents(|a| a.secondary_cents)),
        };
        let sorted = use_table_sortable_state(
            ElementId::Name(format!("table-collapsible-sort-{}-{range}", group.key()).into()),
            config,
            window,
            cx,
        );
        let expansion = TableRowExpansion::new(
            self.expanded_rows.clone(),
            {
                let this = this.clone();
                move |key, _, cx| {
                    this.update(cx, |s, cx| {
                        if !s.expanded_rows.remove(&key) {
                            s.expanded_rows.insert(key);
                        }
                        cx.notify();
                    })
                }
            },
            |a: &Account| a.id.into(),
            move |a, window, cx| detail_chart(&history, a, &range, window, cx),
        )
        .row_label(|a: &Account| a.name.into());
        Table::new(ElementId::Name(
            format!("table-collapsible-{}", group.key()).into(),
        ))
        .data(sorted.sorted_data.clone())
        .columns(self.columns(group, compact))
        .id_key("id")
        .density(TableDensity::Compact)
        .dividers(TableDividers::Rows)
        .plugin("sort", sorted.plugin.clone())
        .plugin("expansion", expansion)
        .into_any_element()
    }
}

/// Upstream `DetailChart`: the account over the selected window, with the window's
/// opening value as a dashed rule and a reading of the day under the pointer.
fn detail_chart(
    history: &History,
    account: &Account,
    range: &str,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = rustryx::theme::current(window, cx);
    let t = theme.tokens();
    let points = history.window(account.id, range).to_vec();
    let (first, last) = (
        points.first().copied().unwrap_or(0.),
        points.last().copied().unwrap_or(0.),
    );
    let delta = last - first;
    let good = if account.group == Group::Cards {
        delta <= 0.
    } else {
        delta >= 0.
    };
    let color: Hsla = if good {
        t.color.data_categorical_green
    } else {
        t.color.data_categorical_red
    };
    let n = points.len();
    let labels: Rc<[String]> = (0..n).map(|day| day_label(n - 1 - day)).collect();
    let data: Rc<[Datum]> = points
        .iter()
        .enumerate()
        .map(|(day, v)| Datum::new().with("day", day as f64).with("value", v / 100.))
        .collect();
    let (lo, hi) = points
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v / 100.), hi.max(v / 100.))
        });
    let ticks: Vec<f64> = axis_ticks(n).into_iter().map(|t| t as f64).collect();
    let tick_labels = labels.clone();
    let tip_labels = labels.clone();
    let tooltip = ChartTooltip::new().render(move |x, rows, window, cx| {
        let day = x?.to_number();
        let value = rows.first()?.value.as_ref()?.finite()?;
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        Some(
            Stack::vertical()
                .gap(SpacingStep::S1)
                .child(
                    Text::new(tip_labels.get(day as usize).cloned().unwrap_or_default())
                        .text_type(TextType::Supporting)
                        .color(TextColor::Secondary),
                )
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .v_align(StackAlign::Center)
                        .child(div().size(px(8.)).rounded_full().flex_shrink_0().bg(color))
                        .child(
                            Text::new(intl_usd(value, 0, 0))
                                .weight(TextWeight::Semibold)
                                .tabular_numbers(true),
                        ),
                )
                .text_color(t.color.text_primary)
                .into_any_element(),
        )
    });
    Chart::new(
        ElementId::Name(format!("table-collapsible-chart-{}", account.id).into()),
        data,
        "day",
    )
    .height(CHART_HEIGHT)
    // Upstream `syncId={group}`: the group's charts share their hover position.
    .sync_id(account.group.key())
    // Recharts' default margin with upstream's top and right of 4, and the x axis's
    // 30 px inside the bottom.
    .margin(
        MarginOverride::default()
            .top(4.)
            .right(4.)
            .bottom(35.)
            .left(5.),
    )
    .x_domain(0., (n.max(2) - 1) as f64)
    .y_domain(lo, hi)
    .series([reference_line(
        ReferenceLineOptions::y(first / 100.)
            .color(t.color.border)
            .stroke_width(1.)
            .stroke_dasharray(vec![3., 3.]),
    )])
    .series([area(
        "value",
        AreaOptions::new()
            .color(color)
            .stroke_width(1.5)
            .gradient(true)
            .gradient_opacity(0.2, 0.)
            .curve(CurveType::Linear),
    )])
    .axis(
        recharts_axis(
            AxisPosition::Bottom,
            (0., (n.max(2) - 1) as f64),
            &ticks,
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
    .tooltip_config(tooltip)
    .into_any_element()
}

/// Upstream `AccountGroup`: a card whose trigger carries the group's tile, name, count and
/// headline total; the table opens beneath it.
#[allow(clippy::too_many_arguments)]
fn account_group(
    this: &Entity<Accounts>,
    group: Group,
    glyph: &'static str,
    title: &'static str,
    (summary_label, summary_value): (&'static str, String),
    open: bool,
    table: AnyElement,
    t: &rustryx::theme::Tokens,
) -> AnyElement {
    let this = this.clone();
    let trigger = Stack::horizontal()
        .gap(SpacingStep::S2)
        .v_align(StackAlign::Center)
        .h_align(StackAlign::Between)
        .padding_block(SpacingStep::S2)
        .padding_inline(SpacingStep::S2)
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S2)
                .v_align(StackAlign::Center)
                .child(
                    div()
                        .size(px(TILE_SIZE))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(t.radius.inner)
                        .bg(t.color.background_muted)
                        .child(icon(glyph).size(IconSize::Sm)),
                )
                .child(Text::new(title).weight(TextWeight::Semibold))
                .child(
                    Badge::new(accounts(group).len().to_string()).variant(BadgeVariant::Neutral),
                ),
        )
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S2)
                .v_align(StackAlign::Center)
                .child(Text::new(summary_label).color(TextColor::Secondary))
                .child(
                    Text::new(summary_value)
                        .weight(TextWeight::Semibold)
                        .tabular_numbers(true),
                ),
        );
    Card::new()
        .padding(SpacingStep::S2)
        .child(
            Collapsible::new(
                ElementId::Name(format!("table-collapsible-group-{}", group.key()).into()),
                trigger,
            )
            .open(open)
            .on_open_change(move |open, _, cx| {
                this.update(cx, |s, cx| {
                    if open {
                        s.open_groups.insert(group);
                    } else {
                        s.open_groups.remove(&group);
                    }
                    cx.notify();
                })
            })
            .child(
                Stack::vertical()
                    .padding_block_start(SpacingStep::S3)
                    .child(table),
            ),
        )
        .into_any_element()
}

impl Render for Accounts {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens().clone();
        let sum = |group: Group| accounts(group).iter().map(|a| a.primary_cents).sum::<i64>();
        let (banks, cards, pending, investments) = (
            sum(Group::Bank),
            sum(Group::Cards),
            sum(Group::Processors),
            sum(Group::Investments),
        );
        // Outstanding card balances are a liability, so they come off the top.
        let net = banks + pending + investments - cards;
        let (width, probe) = container_width("table-collapsible-surface", window, cx);
        // Zero is the width before the first measurement, not a narrow box.
        let compact = width.is_some_and(|w| w > 0. && w < COMPACT_BELOW_PX);
        let everything_open = self.open_groups.len() == Group::ALL.len()
            && self.expanded_rows.len() == ACCOUNTS.len();
        let header = LayoutHeader::new().padding(SpacingStep::S4).child(
            Stack::horizontal()
                .gap(SpacingStep::S3)
                .v_align(StackAlign::Center)
                .wrap(StackWrap::Wrap)
                .child(
                    StackItem::new().size(StackItemSize::Fill).child(
                        Stack::vertical()
                            .gap(SpacingStep::S0_5)
                            .child(Heading::new(HeadingLevel::H1, "Connected accounts"))
                            .child(
                                Text::new(format!(
                                    "Net position {} across 13 accounts",
                                    money(net)
                                ))
                                .text_type(TextType::Supporting),
                            ),
                    ),
                )
                .child(
                    Button::new(
                        "table-collapsible-toggle-all",
                        if everything_open {
                            "Collapse all"
                        } else {
                            "Expand all"
                        },
                    )
                    .variant(ButtonVariant::Ghost)
                    .on_click({
                        let this = this.clone();
                        move |_, _, cx| {
                            this.update(cx, |s, cx| {
                                if everything_open {
                                    s.open_groups.clear();
                                    s.expanded_rows.clear();
                                } else {
                                    s.open_groups = Group::ALL.into_iter().collect();
                                    s.expanded_rows =
                                        ACCOUNTS.iter().map(|a| a.id.into()).collect();
                                }
                                cx.notify();
                            })
                        }
                    }),
                )
                // The range belongs to the page, so it sits with the page title.
                .child(
                    RANGES.iter().fold(
                        SegmentedControl::new(
                            "table-collapsible-range",
                            "Time range",
                            self.range.clone(),
                        )
                        .on_change({
                            let this = this.clone();
                            move |v, _, cx| {
                                this.update(cx, |s, cx| {
                                    s.range = v;
                                    cx.notify();
                                })
                            }
                        }),
                        |control, (id, _)| control.item(SegmentedControlItem::new(*id, *id)),
                    ),
                ),
        );
        let groups: [(Group, &str, &str, (&str, i64)); 4] = [
            (
                Group::Bank,
                outline::BANK,
                "Bank accounts",
                ("Available", banks),
            ),
            (
                Group::Cards,
                outline::CREDIT_CARD,
                "Credit cards",
                ("Outstanding", cards),
            ),
            (
                Group::Processors,
                outline::TRANSFER,
                "Payment processors",
                ("Pending payout", pending),
            ),
            (
                Group::Investments,
                outline::ACTIVITY,
                "Investment accounts",
                ("Market value", investments),
            ),
        ];
        let cards_el: Vec<AnyElement> = groups
            .into_iter()
            .map(|(group, glyph, title, (label, total))| {
                let table = self.group_table(group, compact, &this, window, cx);
                account_group(
                    &this,
                    group,
                    glyph,
                    title,
                    (label, money(total)),
                    self.open_groups.contains(&group),
                    table,
                    &t,
                )
            })
            .collect();
        let layout = Layout::new()
            .height(LayoutHeight::Auto)
            .content_width(px(1200.))
            // The page is a wash, so the group cards read as surfaces on it.
            .bg(t.color.background_body)
            .header(header)
            .content(
                LayoutContent::new("table-collapsible-content")
                    .role(Role::Main)
                    .padding(SpacingStep::S4)
                    .child(
                        div()
                            .relative()
                            .child(probe)
                            .child(Stack::vertical().gap(SpacingStep::S4).children(cards_el)),
                    ),
            );
        scrolling_page("table-collapsible", layout, window, cx)
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-table-collapsible", cx, |_, _| Accounts {
            open_groups: Group::ALL.into_iter().collect(),
            range: "YTD".into(),
            expanded_rows: HashSet::new(),
            history: Rc::new(History::new()),
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    type HistoryCase = (
        &'static str,
        u32,
        [f64; 4],
        [f64; 4],
        f64,
        [&'static str; 5],
    );
    type Golden = (
        &'static [HistoryCase],
        &'static [(usize, &'static str)],
        &'static [(usize, &'static [usize])],
    );

    /// Upstream's generated histories, Change figures, dates and ticks, from its own
    /// functions under Node (`fixtures/table_collapsible.rs`: all 13 accounts, every range).
    #[test]
    fn history_matches_upstream() {
        let (cases, labels, ticks): Golden = include!("fixtures/table_collapsible.rs");
        let history = History::new();
        for (id, seed, head, tail, sum, changes) in cases {
            assert_eq!(seed_from(id), *seed, "{id}");
            let (_, series) = history.0.iter().find(|(i, _)| i == id).expect(id);
            assert_eq!(&series[..4], head, "{id}");
            assert_eq!(&series[series.len() - 4..], tail, "{id}");
            assert_eq!(series.iter().sum::<f64>(), *sum, "{id}");
            for ((range, _), want) in RANGES.iter().zip(changes) {
                let p = history.change_percent(id, range);
                let got = format!("{}{}", percent(p.abs()), if p >= 0. { '+' } else { '-' });
                assert_eq!(got, *want, "{id} {range}");
            }
        }
        for (days_ago, want) in labels {
            assert_eq!(day_label(*days_ago), *want);
        }
        for (count, want) in ticks {
            assert_eq!(axis_ticks(*count), *want);
        }
        assert_eq!(money(84_215_600), "$842,156.00");
    }
}

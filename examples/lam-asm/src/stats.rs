//! Home and MT5 Account Stats (`frontend/src/apps/mt-stats`): the fleet's P/L tiles and
//! sortable accounts table, and an account's page with its tabs: the overview (tiles,
//! balance and equity, daily P/L, the account's details), the trades (a candlestick chart
//! and the day's closed trades) and the profit calendar (the month as a heatmap).

use gpui::{
    AnyElement, Context, ElementId, Hsla, IntoElement, ParentElement, Role, SharedString, Styled,
    Window, div, prelude::*, px,
};
use rustryx::charts::{
    AxisPosition, BarOptions, CandlestickOptions, Chart, ChartAxis, ChartGrid, LineOptions,
    YBaseline, bar, candlestick, line,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::Card;
use rustryx::components::feedback::{Banner, BannerStatus};
use rustryx::components::layout::{
    Grid, GridColumns, GridRepeat, Layout, LayoutContent, LayoutHeader, LayoutHeight, SpacingStep,
    Stack, StackAlign,
};
use rustryx::components::metadata::{MetadataList, MetadataListItem};
use rustryx::components::status::{Badge, BadgeVariant, StatusDot, StatusDotVariant};
use rustryx::components::table::{
    KeptRows, RowKey, SortEntry, SortableStateConfig, Table, TableActivation, TableColumn,
    TableColumnAlign, TableRecord, TableValue, pixel, proportional, use_table_rows_virtualization,
    use_table_sortable_state,
};
use rustryx::components::tabs::{Tab, TabList};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextType};
use rustryx::lab::{Stat, StatDelta, StatDeltaDirection, StatDeltaSentiment};
use rustryx::primitives::route::{self, Route};
use rustryx::primitives::value_text;
use rustryx::theme::current;

use crate::data::{self, Account, Status, money};
use crate::{LamAsm, page_header};

impl TableRecord for Account {
    fn value(&self, key: &str) -> TableValue {
        match key {
            "name" => self.name.into(),
            "status" => self.status.label().into(),
            "balance" => self.balance.into(),
            "equity" => self.equity.into(),
            "livePnl" => self.live_pnl.into(),
            "dailyPnl" => self.daily_pnl.into(),
            "trades" => self.trades.into(),
            _ => TableValue::Null,
        }
    }
}

fn status_dot(id: impl Into<ElementId>, status: Status) -> StatusDot {
    let variant = match status {
        Status::Online => StatusDotVariant::Success,
        Status::Stale => StatusDotVariant::Warning,
        Status::Offline => StatusDotVariant::Error,
    };
    StatusDot::new(id, variant, status.label())
}

/// The profit, loss or neither color of a P/L.
fn pnl_color(value: f64, window: &Window, cx: &gpui::App) -> Hsla {
    let t = current(window, cx);
    let t = t.tokens();
    if value > 0. {
        t.color.success
    } else if value < 0. {
        t.color.error
    } else {
        t.color.text_secondary
    }
}

/// P/L in the profit or loss color, with its sign (color is never the only signal).
fn pnl_text(value: f64, window: &Window, cx: &gpui::App) -> AnyElement {
    div()
        .text_color(pnl_color(value, window, cx))
        .child(money(value, true))
        .into_any_element()
}

fn tile(label: &'static str, value: String, delta: Option<(String, f64)>) -> Stat {
    let mut stat = Stat::new(label, value);
    if let Some((text, v)) = delta {
        let (direction, sentiment) = if v > 0. {
            (StatDeltaDirection::Up, StatDeltaSentiment::Positive)
        } else if v < 0. {
            (StatDeltaDirection::Down, StatDeltaSentiment::Negative)
        } else {
            (StatDeltaDirection::Flat, StatDeltaSentiment::Neutral)
        };
        stat = stat.delta(StatDelta::new(text, direction).sentiment(sentiment));
    }
    stat
}

fn tiles(stats: Vec<Stat>) -> AnyElement {
    Grid::new(GridColumns::Responsive {
        min_width: px(180.),
        max: Some(4),
        repeat: GridRepeat::Fit,
    })
    .gap(SpacingStep::S4)
    .children(stats.into_iter().map(|s| Card::new().child(s)))
    .into_any_element()
}

fn screen(id: &'static str, header: AnyElement, body: impl IntoElement) -> AnyElement {
    Layout::new()
        .height(LayoutHeight::Auto)
        .header(
            LayoutHeader::new()
                .px(gpui::px(24.))
                .pt(gpui::px(16.))
                .child(header),
        )
        .content(LayoutContent::new(id).padding(SpacingStep::S6).child(body))
        .into_any_element()
}

/// Home: the fleet's day, and what needs attention.
pub(crate) fn home(
    app: &mut LamAsm,
    _window: &mut Window,
    _cx: &mut Context<LamAsm>,
) -> AnyElement {
    let accounts = app.accounts.clone();
    let balance: f64 = accounts.iter().map(|a| a.balance).sum();
    let equity: f64 = accounts.iter().map(|a| a.equity).sum();
    let today: f64 = accounts.iter().map(|a| a.daily_pnl).sum();
    let online = accounts
        .iter()
        .filter(|a| a.status == Status::Online)
        .count();
    let body = Stack::vertical()
        .gap(SpacingStep::S6)
        .child(tiles(vec![
            tile(
                "Today's P/L",
                money(today, true),
                Some((format!("{:+.2}%", today / balance * 100.), today)),
            ),
            tile("Balance", money(balance, false), None),
            tile("Equity", money(equity, false), None),
            tile(
                "Accounts reporting",
                format!("{online} of {}", accounts.len()),
                None,
            ),
        ]))
        .child(Heading::new(HeadingLevel::H2, "Needs attention"))
        .child(
            Banner::new(
                "attention-stale",
                BannerStatus::Warning,
                "Darwinex-01 stopped reporting 4 minutes ago",
            )
            .description(
                "Its EA's last account file is from 13:58. The terminal may be busy or offline.",
            ),
        )
        .child(
            Banner::new(
                "attention-offline",
                BannerStatus::Error,
                "Pepper-Demo has no heartbeat",
            )
            .description("No report for 15 minutes. Open its PC to check the terminal."),
        )
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S2)
                .child(
                    Button::new("home-open-stats", "Open MT5 Account Stats")
                        .href(crate::href("/mt-stats")),
                )
                .child(
                    Button::new("home-open-console", "Open the console")
                        .variant(ButtonVariant::Secondary)
                        .href(crate::href("/console")),
                ),
        );
    screen(
        "home",
        page_header(
            "Home",
            "The fleet at a glance · times in Europe/London",
            None,
        ),
        body,
    )
}

/// MT5 Account Stats: the fleet at `/mt-stats`, an account at `/mt-stats/<name>[/<tab>]`.
pub(crate) fn page(
    app: &mut LamAsm,
    route: &Route,
    window: &mut Window,
    cx: &mut Context<LamAsm>,
) -> AnyElement {
    match route
        .segment(1)
        .and_then(|name| app.accounts.iter().find(|a| a.name == name).cloned())
    {
        Some(account) => account_page(&account, route.segment(2).unwrap_or("overview"), window, cx),
        None => fleet(app, window, cx),
    }
}

fn fleet(app: &mut LamAsm, window: &mut Window, cx: &mut Context<LamAsm>) -> AnyElement {
    let accounts = app.accounts.clone();
    let today: f64 = accounts.iter().map(|a| a.daily_pnl).sum();
    let live: f64 = accounts.iter().map(|a| a.live_pnl).sum();
    let balance: f64 = accounts.iter().map(|a| a.balance).sum();
    let sorted = use_table_sortable_state(
        "fleet-sort",
        SortableStateConfig::new(accounts.to_vec())
            .default_sort(vec![SortEntry::descending("balance")]),
        window,
        cx,
    );
    let open = TableActivation::new(None::<RowKey>, |account: &Account, _, _, cx| {
        route::navigate(Route::from_segments(["mt-stats", account.name]), cx);
    });
    // The numbers that move every second are values in boxes: a new one is painted in the
    // place the old one had, and its row is not laid out again.
    let boxed = crate::live::feed(cx).is_none_or(|feed| feed.boxed);
    // The columns that rarely change keep their cells: a row drawn again for its moving
    // numbers replays its name, status and balance (fork patch R71).
    let keep_cells = crate::live::feed(cx).is_none_or(|feed| feed.keep_cells);
    let keep = |column: TableColumn<Account>, same: fn(&Account, &Account) -> bool| {
        if keep_cells {
            column.keep_cells(same)
        } else {
            column
        }
    };
    let money_column = |key: &'static str, header: &'static str, signed: bool| {
        TableColumn::new(key)
            .header(header)
            .width(pixel(130.))
            .align(TableColumnAlign::End)
            .sortable(true)
            .fixed_height()
            .render_cell(move |a: &Account, window, cx| {
                let v = match key {
                    "balance" => a.balance,
                    "equity" => a.equity,
                    "livePnl" => a.live_pnl,
                    _ => a.daily_pnl,
                };
                match (boxed, signed) {
                    (true, true) => div()
                        .w_full()
                        .text_color(pnl_color(v, window, cx))
                        .child(value_text(money(v, true)))
                        .into_any_element(),
                    (true, false) => value_text(money(v, false)).into_any_element(),
                    (false, true) => pnl_text(v, window, cx),
                    (false, false) => money(v, false).into_any_element(),
                }
            })
    };
    let table = Table::new("fleet")
        .label("Accounts")
        .data(sorted.sorted_data.clone())
        .columns(vec![
            keep(
                TableColumn::new("name")
                    .header("Account")
                    .width(proportional(2.))
                    .sortable(true)
                    .fixed_height()
                    .render_cell(|a: &Account, _, _| {
                        Stack::horizontal()
                            .gap(SpacingStep::S2)
                            .v_align(StackAlign::Center)
                            .child(a.name)
                            .child(if a.live {
                                Badge::new("LIVE").variant(BadgeVariant::Purple)
                            } else {
                                Badge::new("Demo")
                            })
                            .into_any_element()
                    }),
                |a, b| a.name == b.name && a.live == b.live,
            ),
            keep(
                TableColumn::new("status")
                    .header("Status")
                    .width(pixel(110.))
                    .sortable(true)
                    .fixed_height()
                    .render_cell(|a: &Account, _, _| {
                        Stack::horizontal()
                            .gap(SpacingStep::S2)
                            .v_align(StackAlign::Center)
                            .child(status_dot(
                                ElementId::Name(format!("fleet-status-{}", a.name).into()),
                                a.status,
                            ))
                            .child(a.status.label())
                            .into_any_element()
                    }),
                |a, b| a.name == b.name && a.status == b.status,
            ),
            keep(money_column("balance", "Balance", false), |a, b| {
                a.balance == b.balance
            }),
            money_column("equity", "Equity", false),
            money_column("livePnl", "Live P/L", true),
            money_column("dailyPnl", "Daily P/L", true),
            TableColumn::new("trades")
                .header("Trades")
                .width(pixel(80.))
                .align(TableColumnAlign::End)
                .sortable(true),
        ])
        .id_key("name")
        .hover(true)
        .plugin("sort", sorted.plugin.clone())
        .plugin("activation", open)
        // Only the rows in view are built: a fleet of forty costs what the screen shows.
        .virtualization(use_table_rows_virtualization(FLEET_ROW_HEIGHT, 560.))
        // The column names stay while the rows scroll, on the page's own surface.
        .pin_header_on(current(window, cx).tokens().color.background_surface);
    // A row is drawn again when its account's numbers change, and not when another's do.
    let table = if crate::live::feed(cx).is_none_or(|feed| feed.keep_rows) {
        table.keep_rows(KeptRows::by_eq())
    } else {
        table
    };
    let top = Stack::vertical().gap(SpacingStep::S6).child(tiles(vec![
        tile(
            "Daily P/L",
            money(today, true),
            Some((format!("{:+.2}%", today / balance * 100.), today)),
        ),
        tile(
            "Live P/L",
            money(live, true),
            Some((String::from("floating"), live)),
        ),
        tile("Balance", money(balance, false), None),
        tile("Accounts", accounts.len().to_string(), None),
    ]));
    // The table scrolls inside the page, in the height the window leaves under the tiles:
    // a windowed table takes its height from its parent.
    let table_height = (window.viewport_size().height - px(FLEET_ABOVE_TABLE)).max(px(240.));
    let body = Stack::vertical()
        .gap(SpacingStep::S6)
        .child(top)
        .child(div().h(table_height).child(table));
    screen(
        "fleet",
        page_header(
            "MT5 Account Stats",
            "Every account this PC monitors · press a row to open it",
            Some(
                Button::new("export-excel", "Export Excel")
                    .variant(ButtonVariant::Secondary)
                    .into_any_element(),
            ),
        ),
        body,
    )
}

/// What the window shows above the fleet's table and below it: the top bar, the page's
/// header, the tiles and the page's padding.
const FLEET_ABOVE_TABLE: f32 = 300.;

/// A fleet row's height: the name's badge in a row of the default density.
const FLEET_ROW_HEIGHT: f32 = 37.;

fn account_page(
    account: &Account,
    tab: &str,
    window: &mut Window,
    cx: &mut Context<LamAsm>,
) -> AnyElement {
    let name = account.name;
    let tabs = TabList::new("account-tabs", tab.to_string())
        .tab(Tab::new("overview", "Overview"))
        .tab(Tab::new("trades", "Trades"))
        .tab(Tab::new("history", "History"))
        .tab(Tab::new("calendar", "Profit calendar"))
        .on_change(move |tab, _, cx| {
            route::navigate(Route::from_segments(["mt-stats", name, tab.as_ref()]), cx)
        });
    let body = match tab {
        "trades" => trades_tab(account, window, cx),
        "history" => history_tab(account, window, cx),
        "calendar" => calendar_tab(account, window, cx),
        _ => overview_tab(account, window, cx),
    };
    let header = Stack::vertical()
        .gap(SpacingStep::S3)
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S3)
                .v_align(StackAlign::Center)
                .child(Heading::new(HeadingLevel::H1, name))
                .child(if account.live {
                    Badge::new("LIVE").variant(BadgeVariant::Purple)
                } else {
                    Badge::new("Demo")
                })
                .child(status_dot("account-status", account.status))
                .child(
                    Text::new(format!("{} · login {}", account.server, account.login))
                        .text_type(TextType::Supporting),
                ),
        )
        .child(tabs)
        .into_any_element();
    screen("account", header, body)
}

fn chart_card(title: &'static str, chart: impl IntoElement) -> AnyElement {
    Card::new()
        .child(
            Stack::vertical()
                .gap(SpacingStep::S3)
                .child(Heading::new(HeadingLevel::H3, title))
                .child(chart),
        )
        .into_any_element()
}

fn axes() -> [ChartAxis; 2] {
    [
        ChartAxis::new(AxisPosition::Bottom).max_ticks(7),
        ChartAxis::new(AxisPosition::Left).tick_count(5.),
    ]
}

fn overview_tab(account: &Account, window: &mut Window, cx: &mut Context<LamAsm>) -> AnyElement {
    let t = current(window, cx);
    let t = t.tokens();
    let (profit, loss, balance_color, equity_color): (Hsla, Hsla, Hsla, Hsla) = (
        t.color.data_shamrock_3,
        t.color.data_red_3,
        t.color.data_categorical_blue,
        t.color.data_categorical_teal,
    );
    let history = data::balance_history(account);
    let first = history
        .first()
        .and_then(|d| d.finite("balance"))
        .unwrap_or(account.balance);
    let change = account.balance - first;
    let balance_chart = Chart::new("balance-chart", history, "day")
        .height(240.)
        .y_baseline(YBaseline::Data)
        .grid(ChartGrid::new())
        .axes(axes())
        .series([
            line(
                "balance",
                LineOptions::new()
                    .label("Balance")
                    .color(balance_color)
                    .stroke_width(2.),
            ),
            line(
                "equity",
                LineOptions::new()
                    .label("Equity")
                    .color(equity_color)
                    .stroke_width(1.5),
            ),
        ])
        .legend(true)
        .tooltip(true);
    let daily = Chart::new("daily-pnl-chart", data::daily_pnl(account), "day")
        .height(200.)
        .grid(ChartGrid::new())
        .axes(axes())
        .series([
            bar(
                "profit",
                BarOptions::new().stack("pnl").label("Profit").color(profit),
            ),
            bar(
                "loss",
                BarOptions::new().stack("pnl").label("Loss").color(loss),
            ),
        ])
        .tooltip(true);
    let details = MetadataList::new("account-details")
        .title("Account")
        .child(MetadataListItem::new("Login", account.login.to_string()))
        .child(MetadataListItem::new("Server", account.server))
        .child(MetadataListItem::new(
            "Leverage",
            format!("1:{}", account.leverage),
        ))
        .child(MetadataListItem::new("Currency", "USD"))
        .child(MetadataListItem::new("Margin level", "1,842%"))
        .child(MetadataListItem::new(
            "Algo Trading",
            if account.algo_on { "On" } else { "Off" },
        ));
    Stack::vertical()
        .gap(SpacingStep::S6)
        .child(tiles(vec![
            tile(
                "Balance",
                money(account.balance, false),
                Some((format!("{} in 90 days", money(change, true)), change)),
            ),
            tile("Equity", money(account.equity, false), None),
            tile(
                "Live P/L",
                money(account.live_pnl, true),
                Some((String::from("floating"), account.live_pnl)),
            ),
            tile(
                "Daily P/L",
                money(account.daily_pnl, true),
                Some((
                    format!("{:+.2}%", account.daily_pnl / account.balance * 100.),
                    account.daily_pnl,
                )),
            ),
        ]))
        .child(chart_card("Balance and equity", balance_chart))
        .child(
            Grid::new(GridColumns::Responsive {
                min_width: px(320.),
                max: Some(2),
                repeat: GridRepeat::Fit,
            })
            .gap(SpacingStep::S6)
            .child(chart_card("Daily P/L, last 30 days", daily))
            .child(Card::new().child(details)),
        )
        .into_any_element()
}

#[derive(Clone)]
struct TradeRow(data::Trade);

impl TableRecord for TradeRow {
    fn value(&self, key: &str) -> TableValue {
        let t = &self.0;
        match key {
            "id" => t.id.into(),
            "symbol" => t.symbol.into(),
            "side" => t.side.into(),
            "lots" => t.lots.into(),
            "open" => t.open.into(),
            "close" => t.close.into(),
            "profit" => t.profit.into(),
            _ => TableValue::Null,
        }
    }
}

fn trades_tab(_account: &Account, window: &mut Window, cx: &mut Context<LamAsm>) -> AnyElement {
    let t = current(window, cx);
    let t = t.tokens();
    let candles = Chart::new("trade-chart", data::candles(), "time")
        .height(300.)
        .y_baseline(YBaseline::Data)
        .grid(ChartGrid::new())
        .axes(axes())
        .series([candlestick(
            CandlestickOptions::new("open", "high", "low", "close")
                .up_color(t.color.data_shamrock_3)
                .down_color(t.color.data_red_3),
        )])
        .tooltip(true);
    let rows: Vec<TradeRow> = data::trades().into_iter().map(TradeRow).collect();
    let table = Table::new("closed-trades")
        .label("Closed trades")
        .data(rows)
        .columns(vec![
            TableColumn::new("id").header("Ticket").width(pixel(110.)),
            TableColumn::new("symbol").header("Symbol"),
            TableColumn::new("side").header("Side").width(pixel(70.)),
            TableColumn::new("lots")
                .header("Lots")
                .width(pixel(70.))
                .align(TableColumnAlign::End),
            TableColumn::new("open").header("Opened").width(pixel(80.)),
            TableColumn::new("close").header("Closed").width(pixel(80.)),
            TableColumn::new("profit")
                .header("Profit")
                .width(pixel(110.))
                .align(TableColumnAlign::End)
                .render_cell(|row: &TradeRow, window, cx| pnl_text(row.0.profit, window, cx)),
        ])
        .id_key("id");
    Stack::vertical()
        .gap(SpacingStep::S6)
        .child(chart_card("EURUSD · H1", candles))
        .child(chart_card("Closed today", table))
        .into_any_element()
}

impl TableRecord for data::HistoryTrade {
    fn value(&self, key: &str) -> TableValue {
        match key {
            "id" => self.id.into(),
            "symbol" => self.symbol.into(),
            "side" => self.side.into(),
            "lots" => self.lots.into(),
            "opened" => self.opened.as_str().into(),
            "closed" => self.closed.as_str().into(),
            "profit" => self.profit.into(),
            _ => TableValue::Null,
        }
    }
}

/// The trade history: every closed trade, five thousand rows of which the table builds
/// the screenful in view. Its header stays put while they scroll.
fn history_tab(account: &Account, window: &mut Window, cx: &mut Context<LamAsm>) -> AnyElement {
    // Built once for the account and kept while the tab is shown.
    let trades = window.use_keyed_state(
        ElementId::Name(format!("history-{}", account.name).into()),
        cx,
        |_, _| data::history(account),
    );
    let trades = trades.read(cx).clone();
    let net: f64 = trades.iter().map(|trade| trade.profit).sum();
    let surface = current(window, cx).tokens().color.background_surface;
    let table = Table::new("history")
        .label("Trade history")
        .data(trades.clone())
        .columns(vec![
            TableColumn::new("id").header("Ticket").width(pixel(120.)),
            TableColumn::new("symbol").header("Symbol"),
            TableColumn::new("side").header("Side").width(pixel(80.)),
            TableColumn::new("lots")
                .header("Lots")
                .width(pixel(80.))
                .align(TableColumnAlign::End),
            TableColumn::new("opened")
                .header("Opened")
                .width(pixel(150.)),
            TableColumn::new("closed")
                .header("Closed")
                .width(pixel(150.)),
            TableColumn::new("profit")
                .header("Profit")
                .width(pixel(130.))
                .align(TableColumnAlign::End)
                .fixed_height()
                .render_cell(|trade: &data::HistoryTrade, window, cx| {
                    pnl_text(trade.profit, window, cx)
                }),
        ])
        .id_key("id")
        .hover(true)
        .virtualization(use_table_rows_virtualization(HISTORY_ROW_HEIGHT, 520.))
        .pin_header_on(surface);
    let table_height = (window.viewport_size().height - px(HISTORY_ABOVE_TABLE)).max(px(240.));
    // The count with its thousands grouped, as the amounts are.
    let count = money(data::HISTORY_TRADES as f64, false);
    let count = count.trim_end_matches(".00");
    Stack::vertical()
        .gap(SpacingStep::S6)
        .child(
            Text::new(format!("{count} closed trades · net {}", money(net, true)))
                .text_type(TextType::Supporting),
        )
        .child(div().h(table_height).child(table))
        .into_any_element()
}

/// A history row's height, and what the window shows above and below the table.
const HISTORY_ROW_HEIGHT: f32 = 37.;
const HISTORY_ABOVE_TABLE: f32 = 300.;

/// The profit calendar: November as a month heatmap, a cell's fill as strong as its day's
/// result, green for a profit and red for a loss, with the amount and sign in the cell.
fn calendar_tab(account: &Account, window: &mut Window, cx: &mut Context<LamAsm>) -> AnyElement {
    let theme = current(window, cx);
    let t = theme.tokens();
    let days = data::november(account);
    let results: Vec<f64> = days.iter().filter_map(|(_, p)| *p).collect();
    let period: f64 = results.iter().sum();
    let best = results.iter().cloned().fold(f64::MIN, f64::max);
    let worst = results.iter().cloned().fold(f64::MAX, f64::min);
    let wins = results.iter().filter(|p| **p > 0.).count();
    let peak = results.iter().map(|p| p.abs()).fold(1., f64::max);
    let weekdays = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    // November 1, 2026 is a Sunday: six blank cells lead.
    let lead = 6;
    let mut cells: Vec<AnyElement> = (0..lead)
        .map(|i: usize| {
            div()
                .id(("calendar-blank", i))
                .h(px(64.))
                .into_any_element()
        })
        .collect();
    for (day, pnl) in &days {
        let (fill, text, label): (Hsla, SharedString, SharedString) = match pnl {
            Some(p) => {
                let strength = (p.abs() / peak).clamp(0.15, 1.) as f32;
                let base = if *p >= 0. {
                    t.color.data_shamrock_3
                } else {
                    t.color.data_red_3
                };
                (
                    base.opacity(0.18 + 0.62 * strength),
                    money(*p, true).into(),
                    format!("November {day}: {}", money(*p, true)).into(),
                )
            }
            None => (
                t.color.background_muted,
                "".into(),
                format!("November {day}: no trading").into(),
            ),
        };
        cells.push(
            div()
                .id(("calendar-day", *day as usize))
                .h(px(64.))
                .p(px(6.))
                .rounded(t.radius.inner)
                .bg(fill)
                .flex()
                .flex_col()
                .justify_between()
                .role(Role::GridCell)
                .aria_label(label)
                .child(Text::new(day.to_string()).text_type(TextType::Supporting))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(t.color.text_primary)
                        .child(text),
                )
                .into_any_element(),
        );
    }
    let mut rows: Vec<AnyElement> = vec![
        div()
            .id("calendar-weekdays")
            .flex()
            .gap(px(6.))
            .role(Role::Row)
            .children(weekdays.iter().map(|d| {
                div()
                    .id(ElementId::Name(format!("calendar-weekday-{d}").into()))
                    .flex_1()
                    .role(Role::ColumnHeader)
                    .child(Text::new(*d).text_type(TextType::Supporting))
            }))
            .into_any_element(),
    ];
    let mut cells = cells.into_iter().peekable();
    let mut week = 0usize;
    while cells.peek().is_some() {
        let mut row: Vec<AnyElement> = cells.by_ref().take(7).collect();
        while row.len() < 7 {
            row.push(div().into_any_element());
        }
        rows.push(
            div()
                .id(("calendar-week", week))
                .flex()
                .gap(px(6.))
                .role(Role::Row)
                .children(row.into_iter().map(|c| div().flex_1().child(c)))
                .into_any_element(),
        );
        week += 1;
    }
    let calendar = div()
        .id("profit-calendar")
        .flex()
        .flex_col()
        .gap(px(6.))
        .role(Role::Grid)
        .aria_label("Profit calendar, November 2026")
        .children(rows);
    Stack::vertical()
        .gap(SpacingStep::S6)
        .child(tiles(vec![
            tile(
                "Period P/L",
                money(period, true),
                Some((format!("{:+.2}%", period / account.balance * 100.), period)),
            ),
            tile("Best day", money(best, true), None),
            tile("Worst day", money(worst, true), None),
            tile("Win days", format!("{wins}/{}", results.len()), None),
        ]))
        .child(chart_card("November 2026", calendar))
        .into_any_element()
}

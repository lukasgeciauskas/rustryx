//! The example's fake data: a fleet of MT5 accounts with their history, a trade chart, a
//! month of daily results, the console's log and an AI review. Generated from fixed seeds,
//! so every run (and every snapshot) shows the same numbers.

use std::rc::Rc;

use rustryx::charts::{Datum, datum};

/// An MT5 account as Account Stats lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Account {
    /// The account's name in LAM ASM ("FTMO-01").
    pub name: &'static str,
    /// Real money: the LIVE cue everywhere it shows.
    pub live: bool,
    /// The broker's server.
    pub server: &'static str,
    /// The MT5 login.
    pub login: u32,
    /// Balance, equity, the floating P/L and today's P/L, in USD.
    pub balance: f64,
    pub equity: f64,
    pub live_pnl: f64,
    pub daily_pnl: f64,
    /// Its open trades (LAM ASM's backend sends them as the row's `trades`).
    pub trades: u32,
    /// Whether its EA reports.
    pub status: Status,
    /// The terminal's Algo Trading button.
    pub algo_on: bool,
    /// Leverage, 1:N.
    pub leverage: u32,
}

/// Whether an account's EA reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Online,
    Stale,
    Offline,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Online => "Online",
            Status::Stale => "Stale",
            Status::Offline => "Offline",
        }
    }
}

/// The fleet.
pub fn accounts() -> Rc<[Account]> {
    use Status::*;
    let row = |name,
               live,
               server,
               login,
               balance: f64,
               live_pnl: f64,
               daily_pnl,
               trades,
               status,
               algo_on,
               leverage| Account {
        name,
        live,
        server,
        login,
        balance,
        equity: balance + live_pnl,
        live_pnl,
        daily_pnl,
        trades,
        status,
        algo_on,
        leverage,
    };
    Rc::from(vec![
        row(
            "FTMO-01",
            false,
            "FTMO-Server3",
            5_210_442,
            102_480.25,
            312.4,
            845.1,
            14,
            Online,
            true,
            100,
        ),
        row(
            "IC-Live",
            true,
            "ICMarketsSC-Live07",
            11_403_829,
            48_902.7,
            -126.85,
            -310.55,
            9,
            Online,
            true,
            500,
        ),
        row(
            "Vantage-Live",
            true,
            "VantageInternational-Live 3",
            7_720_190,
            25_118.0,
            58.2,
            122.9,
            4,
            Online,
            true,
            500,
        ),
        row(
            "Darwinex-01",
            true,
            "Darwinex-Live",
            3_908_771,
            61_330.45,
            0.0,
            0.0,
            0,
            Stale,
            false,
            30,
        ),
        row(
            "FTMO-02",
            false,
            "FTMO-Server2",
            5_210_918,
            99_120.6,
            -45.1,
            -402.3,
            6,
            Online,
            true,
            100,
        ),
        row(
            "Pepper-Demo",
            false,
            "Pepperstone-Demo",
            61_288_004,
            10_000.0,
            0.0,
            0.0,
            0,
            Offline,
            false,
            200,
        ),
    ])
}

/// Upstream's seeded generator (mulberry32), as the charts' examples use it.
pub fn seeded(seed: u32) -> impl FnMut() -> f64 {
    let mut state = seed;
    move || {
        state = state.wrapping_add(0x6d2b_79f5);
        let mut t = state;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.
    }
}

fn seed_of(name: &str) -> u32 {
    name.bytes().fold(2_166_136_261u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(16_777_619)
    })
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Days of a non-leap year's months.
const MONTH_DAYS: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

/// "Sep 2" for day `index` counted back from Nov 30, 2026 (index 0 is Nov 30).
pub fn day_label(days_back: u32) -> String {
    let mut month = 10usize;
    let mut day = 30i64 - i64::from(days_back);
    while day < 1 {
        month = (month + 11) % 12;
        day += i64::from(MONTH_DAYS[month]);
    }
    format!("{} {day}", MONTHS[month])
}

/// Ninety days of balance and equity, ending at the account's balance today.
pub fn balance_history(account: &Account) -> Rc<[Datum]> {
    let mut random = seeded(seed_of(account.name));
    let days = 90u32;
    let mut steps: Vec<f64> = (0..days)
        .map(|_| (random() - 0.44) * account.balance * 0.006)
        .collect();
    steps[0] = 0.;
    let total: f64 = steps.iter().sum();
    let mut balance = account.balance - total;
    let mut rows = Vec::with_capacity(days as usize);
    for (i, step) in steps.iter().enumerate() {
        balance += step;
        let equity = balance + (random() - 0.5) * account.balance * 0.004;
        let back = days - 1 - i as u32;
        rows.push(datum! { "day" => day_label(back), "balance" => round2(balance), "equity" => round2(equity) });
    }
    rows.into()
}

/// The last 30 days' P/L, a profit and a loss series so each bar takes its color.
pub fn daily_pnl(account: &Account) -> Rc<[Datum]> {
    let mut random = seeded(seed_of(account.name) ^ 0x9e37);
    (0..30u32)
        .rev()
        .map(|back| {
            let pnl = round2((random() - 0.42) * account.balance * 0.01);
            datum! {
                "day" => day_label(back),
                "profit" => if pnl >= 0. { pnl } else { 0. },
                "loss" => if pnl < 0. { pnl } else { 0. },
            }
        })
        .collect()
}

/// Sixty hourly EURUSD candles.
pub fn candles() -> Rc<[Datum]> {
    let mut random = seeded(7);
    let mut close: f64 = 1.0842;
    (0..60)
        .map(|i| {
            let open = close;
            close = open + (random() - 0.48) * 0.0018;
            let high = open.max(close) + random() * 0.0007;
            let low = open.min(close) - random() * 0.0007;
            datum! {
                "time" => format!("{:02}:00", (6 + i) % 24),
                "open" => round5(open),
                "high" => round5(high),
                "low" => round5(low),
                "close" => round5(close),
            }
        })
        .collect()
}

/// A closed trade.
#[derive(Clone, Debug)]
pub struct Trade {
    pub id: u32,
    pub symbol: &'static str,
    pub side: &'static str,
    pub lots: f64,
    pub open: &'static str,
    pub close: &'static str,
    pub profit: f64,
}

/// Today's closed trades.
pub fn trades() -> Vec<Trade> {
    let t = |id, symbol, side, lots, open, close, profit| Trade {
        id,
        symbol,
        side,
        lots,
        open,
        close,
        profit,
    };
    vec![
        t(88_412_301, "EURUSD", "Buy", 1.20, "08:14", "09:02", 312.40),
        t(
            88_412_355, "XAUUSD", "Sell", 0.40, "09:30", "10:11", -128.80,
        ),
        t(88_412_402, "GBPUSD", "Buy", 0.80, "10:45", "12:20", 204.10),
        t(88_412_517, "US30", "Sell", 0.10, "13:05", "13:48", -61.25),
        t(88_412_633, "EURUSD", "Sell", 1.00, "14:30", "15:55", 518.65),
    ]
}

/// A closed trade in an account's history.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryTrade {
    pub id: u32,
    pub symbol: &'static str,
    pub side: &'static str,
    pub lots: f64,
    /// When it opened and closed, "Nov 30 14:05".
    pub opened: String,
    pub closed: String,
    pub profit: f64,
}

/// How many trades [`history`] holds: what a busy account closes in a year.
pub const HISTORY_TRADES: usize = 5000;

/// An account's closed trades, newest first.
pub fn history(account: &Account) -> Rc<[HistoryTrade]> {
    const SYMBOLS: [&str; 8] = [
        "EURUSD", "GBPUSD", "USDJPY", "XAUUSD", "US30", "NAS100", "GER40", "AUDUSD",
    ];
    let mut random = seeded(seed_of(account.name) ^ 0x7ade);
    (0..HISTORY_TRADES)
        .map(|index| {
            // About fourteen trades a day, going back.
            let day = (index / 14) as u32;
            let minute = 23 * 60 - (index % 14) * 95 - (random() * 40.) as usize;
            let held = 5 + (random() * 180.) as usize;
            let stamp = |minute: usize| {
                format!(
                    "{} {:02}:{:02}",
                    day_label(day),
                    minute / 60 % 24,
                    minute % 60
                )
            };
            HistoryTrade {
                id: 88_412_633 - index as u32 * 37,
                symbol: SYMBOLS[(random() * SYMBOLS.len() as f64) as usize % SYMBOLS.len()],
                side: if random() < 0.5 { "Buy" } else { "Sell" },
                lots: ((0.1 + random() * 1.9) * 100.).round() / 100.,
                opened: stamp(minute.saturating_sub(held)),
                closed: stamp(minute),
                profit: round2((random() - 0.46) * account.balance * 0.004),
            }
        })
        .collect()
}

/// November 2026's daily P/L by day of the month (no trading at weekends).
pub fn november(account: &Account) -> Vec<(u32, Option<f64>)> {
    let mut random = seeded(seed_of(account.name) ^ 0x51ed);
    // November 1, 2026 is a Sunday.
    (1..=30u32)
        .map(|day| {
            let weekday = (day + 5) % 7; // 0 = Monday
            let pnl = (weekday < 5).then(|| round2((random() - 0.4) * account.balance * 0.012));
            (day, pnl)
        })
        .collect()
}

/// Where a log line came from.
pub const SOURCES: [&str; 5] = ["hub", "connector", "scheduler", "mmm", "tunnel"];

/// A log line: time, level (0 info, 1 warn, 2 error, 3 debug), source and message.
pub type LogLine = (String, u8, &'static str, String);

/// The console's last hour.
pub fn log_lines() -> Vec<LogLine> {
    let mut random = seeded(42);
    let messages: [(&str, u8, &str); 14] = [
        ("hub", 0, "Read 6 account files from Common\\Files in 18 ms"),
        (
            "connector",
            0,
            "FTMO-01 heartbeat ok (terminal 4.00 build 4755)",
        ),
        (
            "scheduler",
            0,
            "IC-Live: Algo Trading stays on until Fri 22:00",
        ),
        ("mmm", 0, "FTMO-02 equity guard armed at 96,000.00"),
        ("tunnel", 3, "ngrok session renewed, 3 connections"),
        ("connector", 1, "Darwinex-01 last report 4 min ago"),
        ("hub", 0, "Excel export written: Trading_Statistics.xlsx"),
        (
            "scheduler",
            0,
            "Vantage-Live: switched Algo Trading on (London session)",
        ),
        ("mmm", 1, "IC-Live daily loss at 62% of its limit"),
        (
            "connector",
            2,
            "Pepper-Demo: no heartbeat for 15 min; the terminal may be closed",
        ),
        ("hub", 3, "GET /api/accounts 200 in 4 ms"),
        ("tunnel", 0, "Remote PC office-2 online, 38 ms"),
        (
            "scheduler",
            0,
            "News pause: NFP at 13:30, EAs on 3 accounts pause 13:15 to 13:45",
        ),
        ("connector", 0, "FTMO-02 closed 1 trade, +204.10"),
    ];
    let mut seconds = 13 * 3600 + 2 * 60;
    (0..42)
        .map(|i| {
            let (source, level, text) = messages[i % messages.len()];
            seconds += 20 + (random() * 70.) as u32;
            let time = format!(
                "{:02}:{:02}:{:02}.{:03}",
                seconds / 3600,
                seconds / 60 % 60,
                seconds % 60,
                (random() * 1000.) as u32
            );
            (time, level, source, text.to_string())
        })
        .collect()
}

/// The AI review of FTMO-01's last month, as Markdown.
pub const REVIEW: &str = "## Summary

FTMO-01 made **+3.4%** over 21 trading days with a profit factor of **1.62**. Most of it came
from the London session on EURUSD; gold gave back a third of it.

## What worked

- **EURUSD breakout (London):** 38 trades, 61% won, +2,910.40. The edge held in every week.
- **GBPUSD mean reversion:** small but steady, +640.15 over 12 trades.

## What to look at

1. **XAUUSD at the New York open** lost -1,104.20 over 9 trades. Spreads at 13:30 were
   three times the London average; the strategy's stop sits inside that noise.
2. The **worst streak** was 5 losses in a row (Nov 12 to Nov 14), all on gold.
3. Friday trades after 20:00 made nothing in four weeks.

## Suggestions

| Change | Expected effect |
|---|---|
| Pause XAUUSD from 13:15 to 14:00 | Removes most of gold's losses |
| Stop new trades on Fridays at 20:00 | Fewer weekend gaps, same P/L |
| Keep the EURUSD settings | The sample (38 trades) is large enough to trust |

> These numbers come from closed trades only. Open positions and swaps after
> Nov 28 are not in the review.
";

/// A CSV of the review's trades, as the export writes it.
pub fn review_csv() -> String {
    let mut out = String::from("ticket,symbol,side,lots,open,close,profit\n");
    for t in trades() {
        out.push_str(&format!(
            "{},{},{},{:.2},{},{},{:.2}\n",
            t.id, t.symbol, t.side, t.lots, t.open, t.close, t.profit
        ));
    }
    out
}

fn round2(v: f64) -> f64 {
    (v * 100.).round() / 100.
}

fn round5(v: f64) -> f64 {
    (v * 100_000.).round() / 100_000.
}

/// `12,345.67` with a sign when asked, as LAM ASM writes money.
pub fn money(v: f64, signed: bool) -> String {
    let cents = (v.abs() * 100.).round() as u64;
    let whole = cents / 100;
    let mut digits = whole.to_string();
    let mut grouped = String::new();
    while digits.len() > 3 {
        let tail = digits.split_off(digits.len() - 3);
        grouped = format!(",{tail}{grouped}");
    }
    let sign = if v < 0. && cents > 0 {
        "-"
    } else if signed && cents > 0 {
        "+"
    } else {
        ""
    };
    format!("{sign}{digits}{grouped}.{:02}", cents % 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_groups_and_signs() {
        assert_eq!(money(102_480.25, false), "102,480.25");
        assert_eq!(money(-310.55, true), "-310.55");
        assert_eq!(money(845.1, true), "+845.10");
        assert_eq!(money(0., true), "0.00");
    }

    #[test]
    fn days_count_back_across_months() {
        assert_eq!(day_label(0), "Nov 30");
        assert_eq!(day_label(30), "Oct 31");
        assert_eq!(day_label(89), "Sep 2");
    }

    #[test]
    fn history_ends_at_the_balance() {
        let account = accounts()[0].clone();
        let history = balance_history(&account);
        let last = history.last().unwrap().finite("balance").unwrap();
        assert!((last - account.balance).abs() < 0.02, "{last}");
        assert_eq!(history.len(), 90);
    }
}

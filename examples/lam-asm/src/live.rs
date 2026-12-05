//! The fleet as live data: the accounts read through `rustryx::primitives::live`, the way
//! LAM ASM's dashboard reads its backend, from a simulated source whose numbers move on
//! every poll.
//!
//! It is how an update's cost is measured (`docs/HANDOFF.md`, "Performance"): start the app
//! with `LAM_ASM_LIVE=40` (the web build: `?live=40` in the address) and forty accounts
//! report once a second; `LAM_ASM_LIVE_MS` (`&live_ms=`) sets another interval.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Global};
use rustryx::primitives::live::{self, Poll, Resource};
use rustryx::primitives::net;

use crate::data::{self, Account, Status};

/// The simulated backend: how many accounts report, and how often the app asks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feed {
    pub rows: usize,
    pub every: Duration,
    /// How many accounts' numbers move with each answer, in turn; all of them when `None`.
    pub moving: Option<usize>,
    /// Whether the fleet's table keeps its rows between frames (`Table::keep_rows`); off
    /// only to measure what that saves.
    pub keep_rows: bool,
    /// Whether the fleet's numbers are values in boxes (`value_text`), which change
    /// without laying their rows out again; off only to measure what that saves.
    pub boxed: bool,
    /// Whether the fleet's columns that rarely change keep their cells
    /// (`TableColumn::keep_cells`); off only to measure what that saves.
    pub keep_cells: bool,
}

impl Feed {
    /// `rows` accounts polled every `millis` (a second when `None`).
    pub fn new(rows: usize, millis: Option<u64>) -> Self {
        Self {
            rows: rows.clamp(1, 1000),
            every: Duration::from_millis(millis.unwrap_or(1000).max(50)),
            moving: None,
            keep_rows: true,
            boxed: true,
            keep_cells: true,
        }
    }

    /// Only `moving` accounts' numbers move with each answer, each account in its turn.
    #[must_use]
    pub fn moving(mut self, moving: Option<usize>) -> Self {
        self.moving = moving.map(|moving| moving.clamp(1, self.rows));
        self
    }

    /// Whether the fleet's table keeps its rows between frames.
    #[must_use]
    pub fn keep_rows(mut self, keep: bool) -> Self {
        self.keep_rows = keep;
        self
    }

    /// Whether the fleet's numbers are values in boxes.
    #[must_use]
    pub fn boxed(mut self, boxed: bool) -> Self {
        self.boxed = boxed;
        self
    }

    /// Whether the fleet's columns that rarely change keep their cells.
    pub fn keep_cells(mut self, keep: bool) -> Self {
        self.keep_cells = keep;
        self
    }

    /// How a reader polls this feed.
    pub fn poll(&self) -> Poll {
        Poll::every(self.every)
    }
}

struct Simulation {
    feed: Feed,
    /// A backend's address, when the fleet comes from one and not from the simulation:
    /// `GET {api}/api/data` answers the accounts as JSON, as LAM ASM's Worker does.
    api: Option<&'static str>,
    /// The `Cookie` header a native client sends with it (a session's), when it needs one;
    /// a browser sends the page's own cookies.
    cookie: Option<&'static str>,
    /// The accounts' names. They live as long as the app: an account's name is a
    /// `&'static str` in this example, and the simulation makes its names once.
    names: Rc<[&'static str]>,
    /// How many times the backend was asked: the simulation's clock.
    polls: Rc<Cell<u64>>,
}

impl Global for Simulation {}

/// Makes the fleet live: call before the app's view is made.
pub fn start(feed: Feed, cx: &mut App) {
    let names = (1..=feed.rows)
        .map(|n| &*format!("ACC-{n:02}").leak())
        .collect();
    cx.set_global(Simulation {
        feed,
        api: None,
        cookie: None,
        names,
        polls: Rc::new(Cell::new(0)),
    });
}

/// Makes the fleet live from a backend: `GET {api}/api/data` (LAM ASM's) is asked as often as
/// `feed` says, through the app's HTTP client (`rustryx::primitives::net`). With a tape
/// replaying (`net::tape`) the answers are the tape's, and no backend is needed: that is
/// how this page is tested. Call before the app's view is made.
pub fn start_from_api(api: &str, cookie: Option<&str>, feed: Feed, cx: &mut App) {
    cx.set_global(Simulation {
        feed,
        api: Some(api.trim_end_matches('/').to_string().leak()),
        cookie: cookie.map(|cookie| &*cookie.to_string().leak()),
        names: Rc::from([]),
        polls: Rc::new(Cell::new(0)),
    });
}

/// An account as LAM ASM's backend sends it: a row of `GET /api/data`, every value a
/// string, as the connector on the PC reports it (the names are the MT5 report's). Only what
/// the fleet shows is read; the rest (`trades`' details, `strategies`, the PC's link) is
/// left. Recorded from LAM ASM's Worker in `tests/tapes/fleet.json`.
#[derive(serde::Deserialize)]
struct ApiAccount {
    #[serde(rename = "Account Name")]
    name: String,
    #[serde(rename = "Account Mode", default)]
    mode: String,
    #[serde(rename = "Server", default)]
    server: String,
    #[serde(rename = "Account Login", default)]
    login: String,
    #[serde(rename = "Current Balance", default)]
    balance: String,
    #[serde(rename = "Equity", default)]
    equity: String,
    #[serde(rename = "Starting Balance for the Day", default)]
    day_start: String,
    #[serde(rename = "Daily Deposits", default)]
    day_deposits: String,
    #[serde(rename = "Daily Withdrawals", default)]
    day_withdrawals: String,
    #[serde(rename = "Leverage", default)]
    leverage: String,
    #[serde(rename = "AlgoStatus", default)]
    algo: String,
    /// "live", "stale" or "offline".
    #[serde(rename = "Status", default)]
    status: String,
    /// The open trades.
    #[serde(default)]
    trades: Vec<serde::de::IgnoredAny>,
}

/// A number the backend sends as text (`"20005.00"`); 0 when there is none.
fn number(text: &str) -> f64 {
    text.trim().parse().unwrap_or(0.0)
}

/// A name that lives as long as the app, one copy of each: an account's name and server
/// are `&'static str` in this example.
fn interned(text: String) -> &'static str {
    thread_local! {
        static NAMES: std::cell::RefCell<std::collections::HashSet<&'static str>> =
            std::cell::RefCell::default();
    }
    NAMES.with(|names| {
        let mut names = names.borrow_mut();
        match names.get(text.as_str()) {
            Some(name) => name,
            None => {
                let name: &'static str = text.leak();
                names.insert(name);
                name
            }
        }
    })
}

impl From<ApiAccount> for Account {
    fn from(account: ApiAccount) -> Self {
        let (balance, equity) = (number(&account.balance), number(&account.equity));
        // Today's change: the equity against the day's start, less what was paid in or out.
        let daily_pnl = equity - number(&account.day_start) - number(&account.day_deposits)
            + number(&account.day_withdrawals);
        Account {
            name: interned(account.name),
            live: account.mode == "Live",
            server: interned(account.server),
            login: account.login.trim().parse().unwrap_or(0),
            balance,
            equity,
            // The open trades' profit: what the equity holds beyond the balance.
            live_pnl: equity - balance,
            daily_pnl,
            trades: u32::try_from(account.trades.len()).unwrap_or(u32::MAX),
            status: match account.status.as_str() {
                "offline" => Status::Offline,
                "stale" => Status::Stale,
                _ => Status::Online,
            },
            algo_on: account.algo.trim() != "0",
            leverage: account.leverage.trim().parse().unwrap_or(100),
        }
    }
}

/// The feed, when the fleet is live.
pub fn feed(cx: &App) -> Option<Feed> {
    cx.try_global::<Simulation>().map(|s| s.feed)
}

/// The fleet's resource (`accounts`, as LAM ASM's), when the fleet is live. Rows that did
/// not change keep their pointers from one answer to the next.
pub fn fleet(cx: &App) -> Option<Resource<Vec<Rc<Account>>>> {
    let simulation = cx.try_global::<Simulation>()?;
    let share = |previous: Option<&Vec<Rc<Account>>>, next| {
        live::share_rows(
            previous.map_or(&[][..], Vec::as_slice),
            next,
            |a: &Account| a.name,
        )
    };
    if let Some(api) = simulation.api {
        let cookie = simulation.cookie;
        return Some(
            Resource::new("accounts", move |cx| {
                let client = cx.update(|cx| cx.http_client());
                async move {
                    let headers: &[(&str, &str)] = match cookie {
                        Some(cookie) => &[("Cookie", cookie)],
                        None => &[],
                    };
                    let rows: Vec<ApiAccount> =
                        net::get_json_with(&client, &format!("{api}/api/data"), headers).await?;
                    Ok(rows.into_iter().map(|row| Rc::new(row.into())).collect())
                }
            })
            .share(share),
        );
    }
    let names = simulation.names.clone();
    let polls = simulation.polls.clone();
    let moving = simulation.feed.moving;
    Some(
        Resource::new("accounts", move |_cx| {
            polls.set(polls.get() + 1);
            let rows = accounts_moving(&names, polls.get(), moving);
            async move { Ok(rows.into_iter().map(Rc::new).collect()) }
        })
        .share(|previous: Option<&Vec<Rc<Account>>>, next| {
            live::share_rows(previous.map_or(&[][..], Vec::as_slice), next, |a| a.name)
        }),
    )
}

/// The fleet at the backend's `poll`th answer when only `moving` accounts move with each
/// answer: each account shows the numbers of the last answer that was its turn.
pub fn accounts_moving(names: &[&'static str], poll: u64, moving: Option<usize>) -> Vec<Account> {
    let Some(moving) = moving.filter(|moving| *moving < names.len()) else {
        return accounts_at(names, poll);
    };
    // Accounts take turns in groups: with 40 accounts and 4 moving, every tenth answer is
    // an account's own.
    let period = names.len().div_ceil(moving.max(1)) as u64;
    names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let turn = index as u64 % period;
            let behind = (poll + period - turn) % period;
            account_at(index, name, poll.saturating_sub(behind).max(1))
        })
        .collect()
}

/// The fleet at the backend's `poll`th answer. Every online account's floating and daily
/// P/L move with each answer; one in ten accounts is offline and stays as it is.
pub fn accounts_at(names: &[&'static str], poll: u64) -> Vec<Account> {
    names
        .iter()
        .enumerate()
        .map(|(index, name)| account_at(index, name, poll))
        .collect()
}

/// The account at `index` of the fleet, as the backend's `poll`th answer has it.
fn account_at(index: usize, name: &'static str, poll: u64) -> Account {
    let mut fixed = data::seeded(0x51ed_270b ^ (index as u32).wrapping_mul(2_654_435_761));
    let balance = ((10_000. + fixed() * 190_000.) * 100.).round() / 100.;
    let live = index % 3 == 1;
    let offline = index % 10 == 9;
    let mut moving =
        data::seeded((index as u32).wrapping_mul(40_503) ^ (poll as u32).wrapping_mul(97));
    let (live_pnl, daily_pnl, trades) = if offline {
        (0., 0., 0)
    } else {
        (
            ((moving() - 0.5) * balance * 0.004 * 100.).round() / 100.,
            ((moving() - 0.45) * balance * 0.01 * 100.).round() / 100.,
            (poll / 20) as u32 + index as u32 % 7,
        )
    };
    Account {
        name,
        live,
        server: if live {
            "ICMarketsSC-Live07"
        } else {
            "FTMO-Server3"
        },
        login: 5_000_000 + index as u32 * 7_919,
        balance,
        equity: balance + live_pnl,
        live_pnl,
        daily_pnl,
        trades,
        status: if offline {
            Status::Offline
        } else {
            Status::Online
        },
        algo_on: !offline,
        leverage: if live { 500 } else { 100 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reporting_account_moves_between_answers_and_an_offline_one_stays() {
        let names: Vec<&'static str> = vec!["A", "B", "C", "D", "E", "F", "G", "H", "I", "J"];
        let first = accounts_at(&names, 1);
        let second = accounts_at(&names, 2);
        assert_eq!(first.len(), 10);
        for (a, b) in first.iter().zip(&second).take(9) {
            assert_eq!(
                a.balance, b.balance,
                "{}: the balance is the account's",
                a.name
            );
            assert_ne!(a.live_pnl, b.live_pnl, "{}: the floating P/L moves", a.name);
            assert_eq!(b.equity, b.balance + b.live_pnl);
        }
        assert_eq!(first[9], second[9], "the offline account does not change");
        assert_eq!(first[9].status, Status::Offline);
    }

    #[test]
    fn with_a_few_accounts_moving_the_rest_keep_their_numbers() {
        let names: Vec<&'static str> = vec!["A", "B", "C", "D", "E", "F", "G", "H"];
        let before = accounts_moving(&names, 20, Some(2));
        let after = accounts_moving(&names, 21, Some(2));
        let moved = before.iter().zip(&after).filter(|(a, b)| a != b).count();
        assert_eq!(moved, 2, "two of eight move with an answer");
        // Every account has its turn within four answers.
        let later = accounts_moving(&names, 24, Some(2));
        assert!(before.iter().zip(&later).all(|(a, b)| a != b));
        // Without a limit it is the whole fleet's answer.
        assert_eq!(accounts_moving(&names, 5, None), accounts_at(&names, 5));
    }
}

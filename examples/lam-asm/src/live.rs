//! The fleet as live data: the accounts read through `rustryx::primitives::live`, the way
//! LAM ASM's dashboard reads its backend, from a simulated source whose numbers move on
//! every poll.
//!
//! It is how an update's cost is measured (`docs/HANDOFF.md`, "Performance"): start the app
//! with `LAM_ASM_LIVE=40` (the web build: `?live=40` in the address) and forty accounts
//! report once a second; `LAM_ASM_LIVE_MS` (`&live_ms=`) sets another interval.
//!
//! From LAM ASM's backend ([`start_from_api`]) the fleet is `GET /api/data`, polled, and each
//! account's live frames: one `/ws/view/<account>` socket an account the last answer listed
//! (the Worker's `AccountActor`), whose `live` frames move the row's balance, equity, open
//! trades and Algo Trading button about once a second between polls. Polling stays for the
//! rest (the status, the day's figures) and as the fallback when a socket is down.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::time::Duration;

use gpui::{App, Global, Subscription, Task};
use rustryx::primitives::live::{self, Poll, Resource};
use rustryx::primitives::net::{self, SocketEvent};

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
    /// Whether a backend's live frames are read too ([`start_from_api`]: LAM ASM's
    /// `/ws/view/<account>`, a socket an account). On by default; off, the fleet is polled only.
    pub frames: bool,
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
            frames: true,
        }
    }

    /// Whether a backend's live frames are read too.
    #[must_use]
    pub fn frames(mut self, frames: bool) -> Self {
        self.frames = frames;
        self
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
    /// The backend's live frames, when the feed reads them.
    frames: Option<Rc<Frames>>,
}

impl Global for Simulation {}

/// The live channel of a backend's fleet: a `/ws/view/<account>` socket for each account the
/// last `/api/data` answer listed (LAM ASM's `AccountActor`: a `welcome` holding the last
/// summary, then a `live` frame each time the account's PC reports, and `deals` when its
/// closed trades change). A viewer is what makes the account's PC report each second.
struct Frames {
    /// `ws://` or `wss://` and the backend's host.
    base: String,
    /// What a native client sends on each handshake: the session's cookie, and the origin the
    /// Worker checks against its host. A browser sends its own.
    headers: Vec<(String, String)>,
    /// Each account the last answer listed, by the engine's name for it (what a frame names).
    rows: RefCell<BTreeMap<String, DayRow>>,
    /// A socket for each of them; dropping its task closes it.
    sockets: RefCell<BTreeMap<String, Task<()>>>,
    /// Opens and closes the sockets as the fleet's answers list accounts.
    watch: RefCell<Option<Subscription>>,
}

/// What a frame needs beside itself to update its row: the row's name, and the day's figures
/// today's change is measured from (frames carry the equity, not these).
#[derive(Clone, Debug, PartialEq)]
struct DayRow {
    name: &'static str,
    day_start: f64,
    deposits: f64,
    withdrawals: f64,
}

/// A frame of `/ws/view/<account>`.
#[derive(serde::Deserialize)]
struct ViewFrame {
    t: String,
    /// `welcome`: the last summary, as JSON in a string (`"{}"` before the account reported).
    #[serde(default)]
    live: Option<String>,
    /// `live`: the summary; `deals`: `[fields, strategies]`.
    #[serde(default)]
    d: Option<serde_json::Value>,
}

/// A `live` frame's summary: the EA's values as text, but `open`, a count.
#[derive(serde::Deserialize)]
struct Summary {
    #[serde(default)]
    equity: String,
    #[serde(default)]
    balance: String,
    #[serde(default)]
    algo: String,
    #[serde(default)]
    open: Option<u32>,
}

impl Frames {
    /// Notes the accounts an answer listed.
    fn note(&self, rows: BTreeMap<String, DayRow>) {
        *self.rows.borrow_mut() = rows;
    }

    /// A socket for every account the last answer listed, and none for the others.
    fn sync(self: &Rc<Self>, cx: &mut App) {
        let wanted: Vec<String> = self.rows.borrow().keys().cloned().collect();
        let mut sockets = self.sockets.borrow_mut();
        sockets.retain(|account, _| wanted.contains(account));
        for account in wanted {
            if sockets.contains_key(&account) {
                continue;
            }
            let url = format!("{}/ws/view/{}", self.base, path_segment(&account));
            let frames: Weak<Frames> = Rc::downgrade(self);
            let name = account.clone();
            let task = net::listen_with(url, self.headers.clone(), cx, move |event, cx| {
                if let Some(frames) = frames.upgrade() {
                    frames.apply(&name, event, cx);
                }
            });
            sockets.insert(account, task);
        }
    }

    /// A frame of `account`'s socket, applied to its row.
    fn apply(&self, account: &str, event: &SocketEvent, cx: &mut App) {
        let SocketEvent::Frame(net::Frame::Text(text)) = event else {
            return;
        };
        let Ok(frame) = serde_json::from_str::<ViewFrame>(text) else {
            return;
        };
        let summary = match frame.t.as_str() {
            "welcome" => frame
                .live
                .and_then(|live| serde_json::from_str::<Summary>(&live).ok()),
            "live" => frame
                .d
                .and_then(|d| serde_json::from_value::<Summary>(d).ok()),
            "deals" => {
                // The day's deposits and withdrawals, which today's change leaves out.
                let fields = frame.d.as_ref().and_then(|d| d.get(0));
                let figure = |key: &str| {
                    fields
                        .and_then(|fields| fields.get(key))
                        .and_then(|value| value.as_str())
                        .map(number)
                };
                if let Some(row) = self.rows.borrow_mut().get_mut(account) {
                    if let Some(deposits) = figure("Daily Deposits") {
                        row.deposits = deposits;
                    }
                    if let Some(withdrawals) = figure("Daily Withdrawals") {
                        row.withdrawals = withdrawals;
                    }
                }
                None
            }
            _ => return,
        };
        let Some(day) = self.rows.borrow().get(account).cloned() else {
            return;
        };
        let Some(resource) = fleet(cx) else {
            return;
        };
        live::set_data(
            &resource,
            |current| {
                let mut rows = current.cloned().unwrap_or_default();
                if let Some(row) = rows.iter_mut().find(|row| row.name == day.name) {
                    let next = updated(row, summary.as_ref(), &day);
                    if next != **row {
                        *row = Rc::new(next);
                    }
                }
                rows
            },
            cx,
        );
    }
}

/// `row` after a frame: its summary's balance, equity, open trades and Algo Trading button,
/// and today's change measured from the day's figures again.
fn updated(row: &Account, summary: Option<&Summary>, day: &DayRow) -> Account {
    let mut next = row.clone();
    if let Some(summary) = summary.filter(|summary| !summary.equity.trim().is_empty()) {
        next.balance = number(&summary.balance);
        next.equity = number(&summary.equity);
        next.live_pnl = next.equity - next.balance;
        if let Some(open) = summary.open {
            next.trades = open;
        }
        if !summary.algo.trim().is_empty() {
            next.algo_on = summary.algo.trim() != "0";
        }
    }
    next.daily_pnl = next.equity - day.day_start - day.deposits + day.withdrawals;
    next
}

/// `name` as one segment of a path, as JavaScript's `encodeURIComponent` writes it.
fn path_segment(name: &str) -> String {
    name.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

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
        frames: None,
    });
}

/// Makes the fleet live from a backend: `GET {api}/api/data` (LAM ASM's) is asked as often as
/// `feed` says, through the app's HTTP client (`rustryx::primitives::net`). With a tape
/// replaying (`net::tape`) the answers are the tape's, and no backend is needed: that is
/// how this page is tested. With `feed.frames` each account's live frames are read too
/// (`/ws/view/<account>`, `Origin` and `cookie` sent natively). Call before the app's view is
/// made.
pub fn start_from_api(api: &str, cookie: Option<&str>, feed: Feed, cx: &mut App) {
    let api = api.trim_end_matches('/');
    let frames = feed.frames.then(|| {
        let mut headers = vec![("Origin".to_string(), api.to_string())];
        if let Some(cookie) = cookie {
            headers.push(("Cookie".to_string(), cookie.to_string()));
        }
        Rc::new(Frames {
            base: api.replacen("http", "ws", 1),
            headers,
            rows: RefCell::default(),
            sockets: RefCell::default(),
            watch: RefCell::default(),
        })
    });
    cx.set_global(Simulation {
        feed,
        api: Some(api.to_string().leak()),
        cookie: cookie.map(|cookie| &*cookie.to_string().leak()),
        names: Rc::from([]),
        polls: Rc::new(Cell::new(0)),
        frames: frames.clone(),
    });
    // Each answer lists the accounts: a socket opens for a new one and closes for one gone.
    if let Some(frames) = frames
        && let Some(resource) = fleet(cx)
    {
        let watch = live::listen(&resource, cx, {
            let frames = frames.clone();
            move |_, cx| frames.sync(cx)
        });
        *frames.watch.borrow_mut() = Some(watch);
    }
}

/// An account as LAM ASM's backend sends it: a row of `GET /api/data`, every value a
/// string, as the connector on the PC reports it (the names are the MT5 report's). Only what
/// the fleet shows is read; the rest (`trades`' details, `strategies`, the PC's link) is
/// left. Recorded from LAM ASM's Worker in `tests/tapes/fleet.json`.
#[derive(serde::Deserialize)]
struct ApiAccount {
    #[serde(rename = "Account Name")]
    name: String,
    /// The engine's name for the account, which its live frames go by.
    #[serde(rename = "account_name", default)]
    engine: String,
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
        let frames = simulation.frames.clone();
        return Some(
            Resource::new("accounts", move |cx| {
                let client = cx.update(|cx| cx.http_client());
                let frames = frames.clone();
                async move {
                    let headers: &[(&str, &str)] = match cookie {
                        Some(cookie) => &[("Cookie", cookie)],
                        None => &[],
                    };
                    let rows: Vec<ApiAccount> =
                        net::get_json_with(&client, &format!("{api}/api/data"), headers).await?;
                    if let Some(frames) = frames {
                        frames.note(
                            rows.iter()
                                .filter(|row| !row.engine.is_empty())
                                .map(|row| {
                                    let day = DayRow {
                                        name: interned(row.name.clone()),
                                        day_start: number(&row.day_start),
                                        deposits: number(&row.day_deposits),
                                        withdrawals: number(&row.day_withdrawals),
                                    };
                                    (row.engine.clone(), day)
                                })
                                .collect(),
                        );
                    }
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

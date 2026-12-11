//! Recorded traffic: a tape of an app's HTTP exchanges and WebSocket sessions, taken against
//! a real backend once and replayed with no backend at all.
//!
//! - **Record** in the real app: [`record`] wraps the app's HTTP client and every
//!   [`Socket`](super::Socket), and writes the tape to a file after each exchange.
//! - **Replay** in a headless script, a test or the app itself: [`replay`] answers every
//!   request and every connection from the tape. A headless run takes
//!   `--net-replay tape.json` (`rustryx docs headless`); a test calls [`replay`] and asks
//!   the handle what was missed.
//!
//! A tape is JSON a person can read and edit: JSON bodies are kept as JSON.
//!
//! ```json
//! {
//!   "http": [
//!     { "method": "GET", "url": "https://example.com/api/accounts", "status": 200,
//!       "response": { "json": [{ "name": "FTMO-01", "equity": 102792.65 }] } }
//!   ],
//!   "sockets": [
//!     { "url": "wss://example.com/ws", "events": [
//!       { "at_ms": 0, "event": "open" },
//!       { "at_ms": 1200, "event": { "text": "{\"equity\":102801.10}" } }
//!     ] }
//!   ]
//! }
//! ```
//!
//! How a replay answers:
//!
//! - **HTTP**: a request takes the next recorded exchange with its method and address, in
//!   the order they were recorded; when one is left it answers every further request, so a
//!   polled endpoint keeps answering. An address is matched whole, or else by its path and
//!   query (a tape recorded against one host replays against another). A request with no
//!   exchange fails, and is listed by [`Replay::misses`]. The bodies are not compared,
//!   unless the replay matches them ([`Replay::match_request_bodies`]; a headless run
//!   whose tape has `"match_request_bodies": true` at its top): then an exchange that
//!   names a `request` body takes only a request that sends that body (JSON compared as
//!   values, so the order of its keys does not matter; text exactly), and one that names
//!   none takes any, so the requests that send one body take their exchanges in order.
//! - **WebSocket**: each connection to an address plays its next recorded session: its
//!   events at the times they arrived, on the app's clock (a headless run's virtual one).
//!   What the app sends is kept ([`Replay::sent`]), not checked. A connection with no
//!   session left closes saying so.
//!
//! Both are for the thread that started them (the app's main thread), and one at a time.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::channel::mpsc;
use futures::future::BoxFuture;
use futures::{AsyncReadExt as _, FutureExt as _, StreamExt as _};
use gpui::http_client::{AsyncBody, HttpClient, Request, Response, http};
use gpui::{App, BackgroundExecutor};
use serde::{Deserialize, Serialize};

use super::{Frame, SocketEvent};

/// Recorded traffic.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tape {
    /// The HTTP exchanges, in the order they finished.
    #[serde(default)]
    pub http: Vec<Exchange>,
    /// The WebSocket sessions, in the order they were opened.
    #[serde(default)]
    pub sockets: Vec<Session>,
}

/// A body: JSON is kept as JSON, so a tape reads and edits well; anything else is text.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Body {
    /// Nothing.
    #[default]
    Empty,
    /// A JSON body.
    Json(serde_json::Value),
    /// Any other body, as text.
    Text(String),
}

impl Body {
    /// What `bytes` are: nothing, JSON, or text.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        if bytes.iter().all(u8::is_ascii_whitespace) {
            Body::Empty
        } else if let Ok(json) = serde_json::from_slice(bytes) {
            Body::Json(json)
        } else {
            Body::Text(String::from_utf8_lossy(bytes).into_owned())
        }
    }

    /// The body's bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        match self {
            Body::Empty => Vec::new(),
            Body::Json(json) => serde_json::to_vec(json).unwrap_or_default(),
            Body::Text(text) => text.clone().into_bytes(),
        }
    }

    fn is_empty(&self) -> bool {
        *self == Body::Empty
    }
}

/// One HTTP request and its answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Exchange {
    /// The request's method (`GET`).
    pub method: String,
    /// The request's whole address.
    pub url: String,
    /// What the request sent. Kept for the reader; a replay compares it only when it
    /// matches bodies ([`Replay::match_request_bodies`]).
    #[serde(default, skip_serializing_if = "Body::is_empty")]
    pub request: Body,
    /// The answer's status.
    pub status: u16,
    /// The answer's body.
    #[serde(default, skip_serializing_if = "Body::is_empty")]
    pub response: Body,
}

/// One WebSocket connection, from its opening to its end.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    /// The address connected to.
    pub url: String,
    /// What happened, in order.
    pub events: Vec<Timed>,
}

/// Something that happened on a connection, and when.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Timed {
    /// Milliseconds since the connection was asked for.
    pub at_ms: u64,
    /// What happened.
    pub event: Recorded,
}

/// What happened on a connection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Recorded {
    /// The connection opened.
    Open,
    /// A text frame arrived.
    Text(String),
    /// A binary frame arrived.
    Binary(Vec<u8>),
    /// The connection ended, with the reason given.
    Closed(Option<String>),
    /// The app sent a text frame. A replay skips it.
    Sent(String),
    /// The app sent a binary frame. A replay skips it.
    SentBinary(Vec<u8>),
}

impl Recorded {
    fn arrived(event: &SocketEvent) -> Self {
        match event {
            SocketEvent::Open => Recorded::Open,
            SocketEvent::Frame(Frame::Text(text)) => Recorded::Text(text.clone()),
            SocketEvent::Frame(Frame::Binary(bytes)) => Recorded::Binary(bytes.clone()),
            SocketEvent::Closed(reason) => Recorded::Closed(reason.clone()),
        }
    }

    fn sent(frame: &Frame) -> Self {
        match frame {
            Frame::Text(text) => Recorded::Sent(text.clone()),
            Frame::Binary(bytes) => Recorded::SentBinary(bytes.clone()),
        }
    }

    /// The event a reader of the socket gets, or `None` for what the app itself sent.
    fn replayed(&self) -> Option<SocketEvent> {
        Some(match self {
            Recorded::Open => SocketEvent::Open,
            Recorded::Text(text) => SocketEvent::Frame(Frame::Text(text.clone())),
            Recorded::Binary(bytes) => SocketEvent::Frame(Frame::Binary(bytes.clone())),
            Recorded::Closed(reason) => SocketEvent::Closed(reason.clone()),
            Recorded::Sent(_) | Recorded::SentBinary(_) => return None,
        })
    }
}

impl Tape {
    /// Reads a tape from its JSON.
    pub fn from_json(json: &str) -> anyhow::Result<Self> {
        Ok(serde_json::from_str(json)?)
    }

    /// The tape as JSON, indented.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Reads a tape from a file.
    pub fn load(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let path = path.as_ref();
        let json = std::fs::read_to_string(path)
            .map_err(|error| anyhow::anyhow!("reading the tape {}: {error}", path.display()))?;
        Self::from_json(&json)
            .map_err(|error| anyhow::anyhow!("the tape {}: {error}", path.display()))
    }

    /// Writes the tape to a file.
    pub fn save(&self, path: impl AsRef<Path>) -> anyhow::Result<()> {
        let path = path.as_ref();
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, self.to_json())?;
        Ok(())
    }
}

/// What is replaying or recording on this thread.
#[derive(Clone)]
enum Active {
    Replay(Arc<Player>),
    Record(Arc<Recorder>),
}

thread_local! {
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
}

/// Ends a replay or a recording begun on this thread. The app's HTTP client stays the one
/// that was put there; install the platform's again to go back to the network.
pub fn stop() {
    ACTIVE.with(|active| active.borrow_mut().take());
}

/// Whether a tape is replaying on this thread.
pub fn is_replaying() -> bool {
    ACTIVE.with(|active| matches!(*active.borrow(), Some(Active::Replay(_))))
}

/// The client an app should have, given the one it made: the tape's while one replays, a
/// recording one around it while one records, and itself otherwise.
/// [`install_http_client`](super::install_http_client) passes the platform's client
/// through this; an app that installs a client of its own does the same.
pub fn client_for(client: Arc<dyn HttpClient>) -> Arc<dyn HttpClient> {
    match ACTIVE.with(|active| active.borrow().clone()) {
        Some(Active::Replay(player)) => Arc::new(ReplayClient(player)),
        Some(Active::Record(recorder)) => Arc::new(RecordingClient {
            inner: client,
            recorder,
        }),
        None => client,
    }
}

/// What a [`Socket`](super::Socket) is while a tape replays or records.
pub(super) enum Taped {
    /// The tape plays this connection: what the app sends is kept.
    Replayed {
        player: Arc<Player>,
        url: String,
        open: Arc<AtomicBool>,
    },
    /// The real connection, with what the app sends recorded.
    Recorded {
        recorder: Arc<Recorder>,
        session: usize,
    },
}

impl Taped {
    /// Notes a frame the app sends. Returns whether a replayed connection took it, or
    /// `None` when the real connection is to send it.
    pub(super) fn send(&self, frame: &Frame) -> Option<bool> {
        match self {
            Taped::Replayed { player, url, open } => {
                let open = open.load(Ordering::SeqCst);
                if open {
                    player.log().sent.push((url.clone(), frame.clone()));
                }
                Some(open)
            }
            Taped::Recorded { recorder, session } => {
                recorder.note(*session, Recorded::sent(frame));
                None
            }
        }
    }
}

/// How a connection asked for now is to be made: by the tape, or really and recorded.
pub(super) enum Connecting {
    /// The tape answers; nothing real is opened.
    Replayed(Taped),
    /// Open the real connection with `events` as its sender, and keep `taped` with it.
    Recorded {
        /// Where the real connection sends its events: they are recorded and passed on.
        events: mpsc::UnboundedSender<SocketEvent>,
        /// The recording's side of the connection.
        taped: Taped,
    },
}

/// What a connection to `url` is while a tape replays or records, or `None` when none
/// does. `events` is where the socket's reader listens.
pub(super) fn connecting(
    url: &str,
    events: &mpsc::UnboundedSender<SocketEvent>,
) -> Option<Connecting> {
    match ACTIVE.with(|active| active.borrow().clone())? {
        Active::Replay(player) => Some(Connecting::Replayed(player.connect(url, events.clone()))),
        Active::Record(recorder) => {
            let (raw, taped) = recorder.tee(url, events.clone());
            Some(Connecting::Recorded { events: raw, taped })
        }
    }
}

// ---- Replay -----------------------------------------------------------------------

#[derive(Default)]
struct ReplayLog {
    /// Each request answered, `GET https://…`, in order.
    requests: Vec<String>,
    /// Each request and connection the tape had nothing for.
    misses: Vec<String>,
    /// Each frame the app sent, with the address it went to.
    sent: Vec<(String, Frame)>,
    /// How many exchanges of each method and address have been played.
    played: HashMap<(String, String), usize>,
    /// How many sessions of each address have been played.
    sessions: HashMap<String, usize>,
}

/// A tape being replayed.
pub(super) struct Player {
    tape: Tape,
    executor: BackgroundExecutor,
    log: Mutex<ReplayLog>,
    /// An exchange that names a request body takes only a request that sends it.
    match_bodies: AtomicBool,
}

/// A body as a key: JSON with its objects' keys sorted, so two bodies equal as values are
/// one key.
fn body_key(body: &Body) -> String {
    fn sorted(value: &serde_json::Value) -> serde_json::Value {
        match value {
            serde_json::Value::Object(map) => {
                let mut keys: Vec<&String> = map.keys().collect();
                keys.sort();
                serde_json::Value::Object(
                    keys.into_iter()
                        .map(|key| (key.clone(), sorted(&map[key])))
                        .collect(),
                )
            }
            serde_json::Value::Array(items) => {
                serde_json::Value::Array(items.iter().map(sorted).collect())
            }
            other => other.clone(),
        }
    }
    match body {
        Body::Empty => String::new(),
        Body::Json(json) => sorted(json).to_string(),
        Body::Text(text) => text.clone(),
    }
}

/// Whether an exchange that names `expected` takes a request that sent `sent`: one that
/// names nothing takes any body.
fn body_matches(expected: &Body, sent: &Body) -> bool {
    match (expected, sent) {
        (Body::Empty, _) => true,
        (Body::Json(a), Body::Json(b)) => a == b,
        (Body::Text(a), Body::Text(b)) => a == b,
        _ => false,
    }
}

/// An address without its scheme and host: what a tape recorded against one host is matched
/// by on another.
fn path_and_query(url: &str) -> &str {
    let after_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    after_scheme
        .find('/')
        .map_or("/", |start| &after_scheme[start..])
}

impl Player {
    fn log(&self) -> std::sync::MutexGuard<'_, ReplayLog> {
        self.log
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The exchange that answers a request: the next one recorded for its method and
    /// address (and, matching bodies, for the body it `sent`), the last of them again once
    /// they are used up.
    fn answer(&self, method: &str, url: &str, sent: Option<&Body>) -> Option<Exchange> {
        let matching = |whole: bool| -> Vec<&Exchange> {
            self.tape
                .http
                .iter()
                .filter(|exchange| {
                    exchange.method.eq_ignore_ascii_case(method)
                        && if whole {
                            exchange.url == url
                        } else {
                            path_and_query(&exchange.url) == path_and_query(url)
                        }
                        && sent.is_none_or(|sent| body_matches(&exchange.request, sent))
                })
                .collect()
        };
        let mut candidates = matching(true);
        if candidates.is_empty() {
            candidates = matching(false);
        }
        let mut log = self.log();
        let Some(last) = candidates.len().checked_sub(1) else {
            log.misses.push(match sent {
                Some(sent) if *sent != Body::Empty => {
                    format!("{method} {url} with the body {}", body_key(sent))
                }
                _ => format!("{method} {url}"),
            });
            return None;
        };
        let mut address = path_and_query(url).to_string();
        if let Some(sent) = sent {
            address = format!("{address} {}", body_key(sent));
        }
        let played = log
            .played
            .entry((method.to_ascii_uppercase(), address))
            .or_default();
        let exchange = candidates[(*played).min(last)].clone();
        *played += 1;
        log.requests.push(format!("{method} {url}"));
        Some(exchange)
    }

    /// Plays the next session recorded for `url` into `events`.
    fn connect(self: &Arc<Self>, url: &str, events: mpsc::UnboundedSender<SocketEvent>) -> Taped {
        let open = Arc::new(AtomicBool::new(false));
        let session = {
            let mut log = self.log();
            let played = log.sessions.entry(url.to_string()).or_default();
            let session = self
                .tape
                .sockets
                .iter()
                .filter(|session| {
                    session.url == url || path_and_query(&session.url) == path_and_query(url)
                })
                .nth(*played)
                .cloned();
            *played += 1;
            if session.is_none() {
                log.misses.push(format!("WebSocket {url}"));
            }
            session
        };
        let Some(session) = session else {
            events
                .unbounded_send(SocketEvent::Closed(Some(format!(
                    "the tape has no session left for {url}"
                ))))
                .ok();
            return Taped::Replayed {
                player: self.clone(),
                url: url.to_string(),
                open,
            };
        };
        let (timer, is_open) = (self.executor.clone(), open.clone());
        self.executor
            .spawn(async move {
                let mut now = 0;
                for timed in session.events {
                    let Some(event) = timed.event.replayed() else {
                        continue;
                    };
                    if timed.at_ms > now {
                        timer.timer(Duration::from_millis(timed.at_ms - now)).await;
                        now = timed.at_ms;
                    }
                    match &event {
                        SocketEvent::Open => is_open.store(true, Ordering::SeqCst),
                        SocketEvent::Closed(_) => is_open.store(false, Ordering::SeqCst),
                        SocketEvent::Frame(_) => {}
                    }
                    if events.unbounded_send(event).is_err() {
                        return;
                    }
                }
                // A session that was cut off while open stays open: nothing more arrives.
                if is_open.load(Ordering::SeqCst) {
                    futures::future::pending::<()>().await;
                }
                drop(events);
            })
            .detach();
        Taped::Replayed {
            player: self.clone(),
            url: url.to_string(),
            open,
        }
    }
}

struct ReplayClient(Arc<Player>);

impl HttpClient for ReplayClient {
    fn user_agent(&self) -> Option<&http::HeaderValue> {
        None
    }

    fn proxy(&self) -> Option<&gpui::http_client::Url> {
        None
    }

    fn send(
        &self,
        request: Request<AsyncBody>,
    ) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let (method, url) = (request.method().to_string(), request.uri().to_string());
        let player = self.0.clone();
        // Without body matching the answer is taken now, as the request is made, so a
        // request's place in the tape's order is the order the app sent them in.
        let answer = (!player.match_bodies.load(Ordering::SeqCst))
            .then(|| player.answer(&method, &url, None));
        async move {
            let answer = match answer {
                Some(answer) => answer,
                None => {
                    let mut body = request.into_body();
                    let mut sent = Vec::new();
                    body.read_to_end(&mut sent).await?;
                    player.answer(&method, &url, Some(&Body::from_bytes(&sent)))
                }
            };
            let Some(exchange) = answer else {
                anyhow::bail!("the tape has no answer for {method} {url}");
            };
            let mut response = Response::builder().status(exchange.status);
            if matches!(exchange.response, Body::Json(_)) {
                response = response.header("Content-Type", "application/json");
            }
            Ok(response.body(AsyncBody::from(exchange.response.to_bytes()))?)
        }
        .boxed()
    }
}

/// A replay in progress: what the app asked of the tape.
#[derive(Clone)]
pub struct Replay(Arc<Player>);

impl Replay {
    /// Matches request bodies from now on (`false` stops): an exchange that names a
    /// `request` body takes only a request that sends an equal body (JSON as values, text
    /// exactly), one that names none takes any, and a request no exchange takes is a miss
    /// that says the body it sent. Off by default: a tape replays by method and address.
    pub fn match_request_bodies(&self, on: bool) -> &Self {
        self.0.match_bodies.store(on, Ordering::SeqCst);
        self
    }

    /// Every request the tape answered, as `GET https://…`, in order.
    pub fn requests(&self) -> Vec<String> {
        self.0.log().requests.clone()
    }

    /// Every request and connection the tape had nothing for: `POST https://…`,
    /// `WebSocket wss://…`. A test of a screen against a tape wants this empty.
    pub fn misses(&self) -> Vec<String> {
        self.0.log().misses.clone()
    }

    /// Every frame the app sent over a replayed socket, with the address it went to.
    pub fn sent(&self) -> Vec<(String, Frame)> {
        self.0.log().sent.clone()
    }
}

/// Answers the app's requests and connections from `tape` from now on: its HTTP client
/// (`cx.http_client()`) becomes the tape's, [`install_http_client`](super::install_http_client)
/// leaves it there, and each [`Socket`](super::Socket) plays a recorded session on the
/// app's clock. [`stop`] ends it.
pub fn replay(tape: Tape, cx: &mut App) -> Replay {
    let player = Arc::new(Player {
        tape,
        executor: cx.background_executor().clone(),
        log: Mutex::default(),
        match_bodies: AtomicBool::new(false),
    });
    ACTIVE.with(|active| *active.borrow_mut() = Some(Active::Replay(player.clone())));
    cx.set_http_client(Arc::new(ReplayClient(player.clone())));
    Replay(player)
}

// ---- Record -----------------------------------------------------------------------

struct RecorderState {
    tape: Tape,
    /// When each session was asked for.
    started: Vec<web_time::Instant>,
}

/// A tape being recorded.
pub(super) struct Recorder {
    path: Option<PathBuf>,
    executor: BackgroundExecutor,
    state: Mutex<RecorderState>,
}

impl Recorder {
    fn state(&self) -> std::sync::MutexGuard<'_, RecorderState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Writes the tape out, where it has a file.
    fn save(&self, tape: &Tape) {
        if let Some(path) = &self.path
            && let Err(error) = tape.save(path)
        {
            eprintln!("rustryx: the tape was not written: {error:#}");
        }
    }

    fn exchange(&self, exchange: Exchange) {
        let mut state = self.state();
        state.tape.http.push(exchange);
        self.save(&state.tape);
    }

    /// Adds what happened on a session, now.
    fn note(&self, session: usize, event: Recorded) {
        let mut state = self.state();
        let Some(started) = state.started.get(session).copied() else {
            return;
        };
        let at_ms = started.elapsed().as_millis() as u64;
        if let Some(recorded) = state.tape.sockets.get_mut(session) {
            recorded.events.push(Timed { at_ms, event });
        }
        self.save(&state.tape);
    }

    /// Starts a session for a connection to `url`: the sender the real connection reports
    /// to, whose events are recorded and passed on to `events`.
    fn tee(
        self: &Arc<Self>,
        url: &str,
        events: mpsc::UnboundedSender<SocketEvent>,
    ) -> (mpsc::UnboundedSender<SocketEvent>, Taped) {
        let session = {
            let mut state = self.state();
            state.tape.sockets.push(Session {
                url: url.to_string(),
                events: Vec::new(),
            });
            state.started.push(web_time::Instant::now());
            state.tape.sockets.len() - 1
        };
        let (raw, mut arriving) = mpsc::unbounded::<SocketEvent>();
        let recorder = self.clone();
        self.executor
            .spawn(async move {
                while let Some(event) = arriving.next().await {
                    recorder.note(session, Recorded::arrived(&event));
                    if events.unbounded_send(event).is_err() {
                        break;
                    }
                }
            })
            .detach();
        (
            raw,
            Taped::Recorded {
                recorder: self.clone(),
                session,
            },
        )
    }
}

struct RecordingClient {
    inner: Arc<dyn HttpClient>,
    recorder: Arc<Recorder>,
}

impl HttpClient for RecordingClient {
    fn user_agent(&self) -> Option<&http::HeaderValue> {
        self.inner.user_agent()
    }

    fn proxy(&self) -> Option<&gpui::http_client::Url> {
        self.inner.proxy()
    }

    fn send(
        &self,
        request: Request<AsyncBody>,
    ) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let (inner, recorder) = (self.inner.clone(), self.recorder.clone());
        async move {
            // Both bodies are read whole, to be kept: a streamed answer arrives at once.
            let (parts, mut body) = request.into_parts();
            let mut sent = Vec::new();
            body.read_to_end(&mut sent).await?;
            let (method, url) = (parts.method.to_string(), parts.uri.to_string());
            let request = Request::from_parts(parts, AsyncBody::from(sent.clone()));
            let response = inner.send(request).await?;
            let (parts, mut body) = response.into_parts();
            let mut received = Vec::new();
            body.read_to_end(&mut received).await?;
            recorder.exchange(Exchange {
                method,
                url,
                request: Body::from_bytes(&sent),
                status: parts.status.as_u16(),
                response: Body::from_bytes(&received),
            });
            Ok(Response::from_parts(parts, AsyncBody::from(received)))
        }
        .boxed()
    }
}

/// A recording in progress.
#[derive(Clone)]
pub struct Recording(Arc<Recorder>);

impl Recording {
    /// The tape so far.
    pub fn tape(&self) -> Tape {
        self.0.state().tape.clone()
    }
}

/// Records the app's traffic from now on: every exchange of its HTTP client (the one it
/// has, and the one [`install_http_client`](super::install_http_client) puts there later)
/// and every [`Socket`](super::Socket)'s events and sent frames. With a `path` the tape is
/// written there after each exchange and event, so it is whole whenever the app ends;
/// without one it is kept in memory ([`Recording::tape`]). [`stop`] ends it.
pub fn record(path: Option<PathBuf>, cx: &mut App) -> Recording {
    let recorder = Arc::new(Recorder {
        path,
        executor: cx.background_executor().clone(),
        state: Mutex::new(RecorderState {
            tape: Tape::default(),
            started: Vec::new(),
        }),
    });
    ACTIVE.with(|active| *active.borrow_mut() = Some(Active::Record(recorder.clone())));
    let current = cx.http_client();
    cx.set_http_client(Arc::new(RecordingClient {
        inner: current,
        recorder: recorder.clone(),
    }));
    Recording(recorder)
}

#[cfg(test)]
mod tests;

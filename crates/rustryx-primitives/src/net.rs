//! The network, the same natively and in a browser: JSON over the app's HTTP client and a
//! WebSocket, for the live-data cache ([`crate::live`]) to be fed from.
//!
//! - **HTTP** goes through GPUI's `cx.http_client()`. [`install_http_client`] puts the
//!   platform's client there: the browser's `fetch` on the web; natively, with the `net`
//!   feature, reqwest on rustls (the client Zed ships, from the GPUI fork). [`get_json`]
//!   and [`send_json`] are what a [`crate::live::Resource`]'s fetch usually is.
//! - **WebSocket**: [`Socket`] is the browser's `WebSocket` on the web and
//!   async-tungstenite on rustls natively (the `net` feature). [`listen`] keeps one
//!   open, connecting again after a loss, and hands each event to a handler that has the
//!   app: a frame becomes a [`crate::live::set_data`]. [`listen_with`] sends a session's
//!   cookie and an origin on the handshake natively, where a browser sends its own.
//!
//! Without the `net` feature a native build has the same functions and no client: the
//! HTTP client stays whatever the app installed, and a socket closes at once saying so.
//!
//! [`tape`] records all of it against a real backend and replays it with none: a screen
//! is then tested against recorded answers, in a headless script or a test.
//!
//! ```no_run
//! # use gpui::App;
//! # use rustryx_primitives::{live, net};
//! # #[derive(PartialEq, serde::Deserialize)] struct Health { ok: bool }
//! # fn start(cx: &mut App) {
//! net::install_http_client("lam-asm/2.2", cx);
//! let health = live::Resource::new("health", |cx| {
//!     let client = cx.update(|cx| cx.http_client());
//!     async move { net::get_json::<Health>(&client, "https://example.com/api/health").await }
//! });
//! let frames = net::listen("wss://example.com/ws", cx, move |event, cx| {
//!     if let net::SocketEvent::Frame(net::Frame::Text(text)) = event
//!         && let Ok(update) = serde_json::from_str::<Health>(text)
//!     {
//!         live::set_data(&health, |_| update, cx);
//!     }
//! });
//! # drop(frames);
//! # }
//! ```

pub mod tape;

use std::sync::Arc;
use std::time::Duration;

use futures::channel::mpsc;
use futures::{AsyncReadExt as _, StreamExt as _};
use gpui::http_client::{AsyncBody, HttpClient, Method, Request};
use gpui::{App, Task};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// A response that is not a success: its status and what the server said, for the caller
/// to act on (a 401 signs the user out, a 409 shows the body).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpError {
    /// The status code.
    pub status: u16,
    /// The response's body, as text (cut at 4 KB).
    pub body: String,
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HTTP {}", self.status)?;
        if !self.body.is_empty() {
            write!(f, ": {}", self.body)?;
        }
        Ok(())
    }
}

impl std::error::Error for HttpError {}

/// Puts the platform's HTTP client in the app (`cx.http_client()`), which remote images,
/// captions and [`get_json`] use: the browser's `fetch` on the web; natively reqwest on
/// rustls when built with the `net` feature, and nothing new without it. `user_agent`
/// names the app to the server natively (a browser sends its own). Returns whether a client
/// was installed.
///
/// Natively this loads the system's certificates and starts the client's threads, about
/// 15 ms: call it once the window has drawn (from a `Window::on_next_frame` callback), not
/// before it opens.
pub fn install_http_client(user_agent: &str, cx: &mut App) -> bool {
    // A tape that replays is the app's network: its client stays.
    if tape::is_replaying() {
        return true;
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = user_agent;
        let client = gpui_web::FetchHttpClient::new(cx.foreground_executor().to_send());
        cx.set_http_client(tape::client_for(Arc::new(client)));
        true
    }
    #[cfg(all(not(target_family = "wasm"), feature = "net"))]
    {
        match reqwest_client::ReqwestClient::user_agent(user_agent) {
            Ok(client) => {
                cx.set_http_client(tape::client_for(Arc::new(client)));
                true
            }
            Err(error) => {
                eprintln!("rustryx: no HTTP client: {error:#}");
                false
            }
        }
    }
    #[cfg(all(not(target_family = "wasm"), not(feature = "net")))]
    {
        let _ = (user_agent, cx);
        false
    }
}

/// `GET url`, its JSON body read as `T`. A status outside 200 to 299 is an [`HttpError`].
pub async fn get_json<T: DeserializeOwned>(
    client: &Arc<dyn HttpClient>,
    url: &str,
) -> anyhow::Result<T> {
    get_json_with(client, url, &[]).await
}

/// [`get_json`] with more request headers: a native client's session cookie, a signed
/// request's signature. In a browser the page's own cookies go with a same-origin request
/// already, and a browser refuses to let a page set `Cookie` itself.
pub async fn get_json_with<T: DeserializeOwned>(
    client: &Arc<dyn HttpClient>,
    url: &str,
    headers: &[(&str, &str)],
) -> anyhow::Result<T> {
    let mut request = Request::builder()
        .method(Method::GET)
        .uri(url)
        .header("Accept", "application/json");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    read_json(client, request.body(AsyncBody::empty())?).await
}

/// Sends `body` as JSON with `method` (`POST`, `PUT`, `PATCH`, `DELETE`) and reads the JSON
/// answer as `T` (use `serde_json::Value` for an answer nobody reads; an empty body
/// reads as `null`). A status outside 200 to 299 is an [`HttpError`].
pub async fn send_json<B: Serialize, T: DeserializeOwned>(
    client: &Arc<dyn HttpClient>,
    method: Method,
    url: &str,
    body: &B,
) -> anyhow::Result<T> {
    let request = Request::builder()
        .method(method)
        .uri(url)
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .body(AsyncBody::from(serde_json::to_vec(body)?))?;
    read_json(client, request).await
}

async fn read_json<T: DeserializeOwned>(
    client: &Arc<dyn HttpClient>,
    request: Request<AsyncBody>,
) -> anyhow::Result<T> {
    let mut response = client.send(request).await?;
    let mut bytes = Vec::new();
    response.body_mut().read_to_end(&mut bytes).await?;
    let status = response.status();
    if !status.is_success() {
        let mut body = String::from_utf8_lossy(&bytes).into_owned();
        if body.len() > 4096 {
            let cut = (0..=4096)
                .rev()
                .find(|&i| body.is_char_boundary(i))
                .unwrap_or(0);
            body.truncate(cut);
        }
        return Err(HttpError {
            status: status.as_u16(),
            body,
        }
        .into());
    }
    if bytes.iter().all(u8::is_ascii_whitespace) {
        bytes = b"null".to_vec();
    }
    Ok(serde_json::from_slice(&bytes)?)
}

/// What travels over a [`Socket`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    /// A text frame.
    Text(String),
    /// A binary frame.
    Binary(Vec<u8>),
}

/// What a [`Socket`] tells its reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SocketEvent {
    /// The connection is open: frames can be sent.
    Open,
    /// A frame arrived.
    Frame(Frame),
    /// The connection ended, or never opened: why, when anything said so. Nothing follows.
    Closed(Option<String>),
}

/// A WebSocket: the browser's on the web, async-tungstenite on rustls natively (the `net`
/// feature). It connects in the background: [`SocketEvent::Open`] arrives first, or
/// [`SocketEvent::Closed`] with the reason. Dropping it closes the connection.
///
/// While a [`tape`] replays, a socket plays a recorded session and opens nothing; while one
/// records, the real connection's events and sent frames are kept.
pub struct Socket {
    incoming: mpsc::UnboundedReceiver<SocketEvent>,
    /// The real connection; none while a tape plays this socket.
    imp: Option<imp::Connection>,
    /// The tape's side of it, while one replays or records.
    taped: Option<tape::Taped>,
}

impl Socket {
    /// Starts connecting to `url` (`ws://` or `wss://`).
    pub fn connect(url: &str) -> Self {
        Self::connect_with(url, &[])
    }

    /// Starts connecting to `url` with `headers` on the opening handshake: natively a
    /// session's `Cookie` and the `Origin` a server checks, as a browser would send them. A
    /// browser sends its own (the page's cookies and origin) and lets a page set none, so there
    /// `headers` are not sent. A tape keeps no header, so a recorded session holds no cookie.
    pub fn connect_with(url: &str, headers: &[(&str, &str)]) -> Self {
        let (events, incoming) = mpsc::unbounded();
        match tape::connecting(url, &events) {
            Some(tape::Connecting::Replayed(taped)) => Self {
                incoming,
                imp: None,
                taped: Some(taped),
            },
            Some(tape::Connecting::Recorded { events, taped }) => Self {
                incoming,
                imp: Some(imp::connect(url, headers, events)),
                taped: Some(taped),
            },
            None => Self {
                incoming,
                imp: Some(imp::connect(url, headers, events)),
                taped: None,
            },
        }
    }

    /// Sends a frame; `false` when the connection is not open.
    pub fn send(&self, frame: Frame) -> bool {
        if let Some(taken) = self.taped.as_ref().and_then(|taped| taped.send(&frame)) {
            return taken;
        }
        self.imp.as_ref().is_some_and(|imp| imp.send(frame))
    }

    /// The next event; `None` after [`SocketEvent::Closed`].
    pub async fn next(&mut self) -> Option<SocketEvent> {
        self.incoming.next().await
    }
}

/// A socket's events as a stream, ending after [`SocketEvent::Closed`].
impl futures::Stream for Socket {
    type Item = SocketEvent;

    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<SocketEvent>> {
        self.incoming.poll_next_unpin(cx)
    }
}

/// How long [`listen`] waits before connecting again after its `attempt`th loss in a row:
/// 1 s, 2 s, 4 s and so on, 30 s at most.
pub fn backoff(attempt: u32) -> Duration {
    Duration::from_secs(1u64.checked_shl(attempt).unwrap_or(u64::MAX).min(30))
}

/// Keeps a WebSocket to `url` open for as long as the returned task lives: every event goes
/// to `on_event` with the app (a frame becomes a [`crate::live::set_data`]; `Open` is the
/// moment to refetch what may have changed meanwhile), and after a loss it connects again,
/// waiting as [`backoff`] says, from 1 s after a connection that had opened.
pub fn listen(
    url: impl Into<String>,
    cx: &mut App,
    on_event: impl FnMut(&SocketEvent, &mut App) + 'static,
) -> Task<()> {
    listen_with(url, Vec::new(), cx, on_event)
}

/// [`listen`] with `headers` on each opening handshake ([`Socket::connect_with`]: natively a
/// session's `Cookie` and the `Origin` a server checks; a browser sends its own).
pub fn listen_with(
    url: impl Into<String>,
    headers: Vec<(String, String)>,
    cx: &mut App,
    on_event: impl FnMut(&SocketEvent, &mut App) + 'static,
) -> Task<()> {
    let url = url.into();
    keep_open(
        move || {
            let headers: Vec<(&str, &str)> = headers
                .iter()
                .map(|(name, value)| (name.as_str(), value.as_str()))
                .collect();
            Socket::connect_with(&url, &headers)
        },
        cx,
        on_event,
    )
}

/// [`listen`] over any source of connections: reads each one's events to its end, then
/// waits and asks for the next.
fn keep_open<S>(
    mut connect: impl FnMut() -> S + 'static,
    cx: &mut App,
    mut on_event: impl FnMut(&SocketEvent, &mut App) + 'static,
) -> Task<()>
where
    S: futures::Stream<Item = SocketEvent> + Unpin + 'static,
{
    let timer = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        // Losses in a row since a connection last opened.
        let mut attempt = 0;
        loop {
            let mut connection = connect();
            while let Some(event) = connection.next().await {
                if event == SocketEvent::Open {
                    attempt = 0;
                }
                cx.update(|cx| on_event(&event, cx));
                if matches!(event, SocketEvent::Closed(_)) {
                    break;
                }
            }
            drop(connection);
            timer.timer(backoff(attempt)).await;
            attempt = attempt.saturating_add(1);
        }
    })
}

#[cfg(all(not(target_family = "wasm"), feature = "net"))]
mod imp {
    use async_tungstenite::tungstenite::Message;
    use futures::StreamExt as _;
    use futures::channel::mpsc;

    use super::{Frame, SocketEvent};

    pub(super) struct Connection {
        outgoing: mpsc::UnboundedSender<Frame>,
    }

    impl Connection {
        pub(super) fn send(&self, frame: Frame) -> bool {
            self.outgoing.unbounded_send(frame).is_ok()
        }
    }

    /// The handshake's request: `url` with `headers`, or why there is none.
    fn request(
        url: &str,
        headers: &[(&str, &str)],
    ) -> Result<async_tungstenite::tungstenite::handshake::client::Request, String> {
        use async_tungstenite::tungstenite::client::IntoClientRequest as _;
        use async_tungstenite::tungstenite::http::{HeaderName, HeaderValue};
        let mut request = url
            .into_client_request()
            .map_err(|error| error.to_string())?;
        for (name, value) in headers {
            let header = HeaderName::from_bytes(name.as_bytes())
                .map_err(|_| format!("{name:?} is no header name"))?;
            let value = HeaderValue::from_str(value)
                .map_err(|_| format!("{name}'s value cannot be sent"))?;
            request.headers_mut().append(header, value);
        }
        Ok(request)
    }

    pub(super) fn connect(
        url: &str,
        headers: &[(&str, &str)],
        events: mpsc::UnboundedSender<SocketEvent>,
    ) -> Connection {
        let (outgoing, mut to_send) = mpsc::unbounded::<Frame>();
        let request = request(url, headers);
        // On the HTTP client's runtime: one set of network threads for the app.
        reqwest_client::runtime().spawn(async move {
            let request = match request {
                Ok(request) => request,
                Err(error) => {
                    events.unbounded_send(SocketEvent::Closed(Some(error))).ok();
                    return;
                }
            };
            // The TLS configuration the HTTP client uses: the system's certificate store.
            let tls = std::sync::Arc::new(http_client_tls::tls_config());
            let stream =
                match async_tungstenite::tokio::connect_async_with_tls_connector(request, Some(tls.into()))
                    .await
                {
                    Ok((stream, _)) => stream,
                    Err(error) => {
                        events
                            .unbounded_send(SocketEvent::Closed(Some(error.to_string())))
                            .ok();
                        return;
                    }
                };
            let (mut sink, mut stream) = stream.split();
            if events.unbounded_send(SocketEvent::Open).is_err() {
                return;
            }
            let reason = loop {
                futures::select_biased! {
                    frame = to_send.next() => match frame {
                        Some(frame) => {
                            let message = match frame {
                                Frame::Text(text) => Message::text(text),
                                Frame::Binary(bytes) => Message::binary(bytes),
                            };
                            if let Err(error) = sink.send(message).await {
                                break Some(error.to_string());
                            }
                        }
                        // The socket was dropped: say goodbye.
                        None => {
                            sink.close(None).await.ok();
                            break None;
                        }
                    },
                    message = stream.next() => match message {
                        Some(Ok(Message::Text(text))) => {
                            if events.unbounded_send(SocketEvent::Frame(Frame::Text(text.to_string()))).is_err() {
                                break None;
                            }
                        }
                        Some(Ok(Message::Binary(bytes))) => {
                            if events.unbounded_send(SocketEvent::Frame(Frame::Binary(bytes.to_vec()))).is_err() {
                                break None;
                            }
                        }
                        // Pings are answered by the library; pongs need nothing.
                        Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_))) => {}
                        Some(Ok(Message::Close(frame))) => {
                            break frame.map(|frame| frame.reason.to_string()).filter(|r| !r.is_empty());
                        }
                        Some(Err(error)) => break Some(error.to_string()),
                        None => break None,
                    },
                }
            };
            events.unbounded_send(SocketEvent::Closed(reason)).ok();
        });
        Connection { outgoing }
    }
}

#[cfg(all(not(target_family = "wasm"), not(feature = "net")))]
mod imp {
    use futures::channel::mpsc;

    use super::{Frame, SocketEvent};

    pub(super) struct Connection;

    impl Connection {
        pub(super) fn send(&self, _frame: Frame) -> bool {
            false
        }
    }

    pub(super) fn connect(
        _url: &str,
        _headers: &[(&str, &str)],
        events: mpsc::UnboundedSender<SocketEvent>,
    ) -> Connection {
        events
            .unbounded_send(SocketEvent::Closed(Some(
                "built without the net feature: no WebSocket client".into(),
            )))
            .ok();
        Connection
    }
}

#[cfg(target_family = "wasm")]
mod imp {
    use futures::channel::mpsc;
    use wasm_bindgen::JsCast as _;
    use wasm_bindgen::closure::Closure;

    use super::{Frame, SocketEvent};

    pub(super) struct Connection {
        socket: Option<web_sys::WebSocket>,
        // The browser calls these for as long as the socket lives.
        _open: Closure<dyn FnMut()>,
        _message: Closure<dyn FnMut(web_sys::MessageEvent)>,
        _close: Closure<dyn FnMut(web_sys::CloseEvent)>,
    }

    impl Connection {
        pub(super) fn send(&self, frame: Frame) -> bool {
            let Some(socket) = &self.socket else {
                return false;
            };
            if socket.ready_state() != web_sys::WebSocket::OPEN {
                return false;
            }
            match frame {
                Frame::Text(text) => socket.send_with_str(&text).is_ok(),
                Frame::Binary(bytes) => socket.send_with_u8_array(&bytes).is_ok(),
            }
        }
    }

    impl Drop for Connection {
        fn drop(&mut self) {
            if let Some(socket) = &self.socket {
                socket.set_onopen(None);
                socket.set_onmessage(None);
                socket.set_onclose(None);
                let _ = socket.close();
            }
        }
    }

    /// A browser's handshake carries the page's own cookies and origin, and a page can add no
    /// header, so `_headers` are not sent.
    pub(super) fn connect(
        url: &str,
        _headers: &[(&str, &str)],
        events: mpsc::UnboundedSender<SocketEvent>,
    ) -> Connection {
        let open = Closure::<dyn FnMut()>::new({
            let events = events.clone();
            move || {
                events.unbounded_send(SocketEvent::Open).ok();
            }
        });
        let message = Closure::<dyn FnMut(web_sys::MessageEvent)>::new({
            let events = events.clone();
            move |event: web_sys::MessageEvent| {
                let data = event.data();
                let frame = if let Some(text) = data.as_string() {
                    Frame::Text(text)
                } else if let Ok(buffer) = data.dyn_into::<js_sys::ArrayBuffer>() {
                    Frame::Binary(js_sys::Uint8Array::new(&buffer).to_vec())
                } else {
                    return;
                };
                events.unbounded_send(SocketEvent::Frame(frame)).ok();
            }
        });
        let close = Closure::<dyn FnMut(web_sys::CloseEvent)>::new({
            let events = events.clone();
            move |event: web_sys::CloseEvent| {
                let reason = Some(event.reason()).filter(|reason| !reason.is_empty());
                events.unbounded_send(SocketEvent::Closed(reason)).ok();
            }
        });
        let socket = match web_sys::WebSocket::new(url) {
            Ok(socket) => {
                socket.set_binary_type(web_sys::BinaryType::Arraybuffer);
                socket.set_onopen(Some(open.as_ref().unchecked_ref()));
                socket.set_onmessage(Some(message.as_ref().unchecked_ref()));
                socket.set_onclose(Some(close.as_ref().unchecked_ref()));
                Some(socket)
            }
            Err(error) => {
                events
                    .unbounded_send(SocketEvent::Closed(Some(
                        error
                            .as_string()
                            .unwrap_or_else(|| "the address was refused".into()),
                    )))
                    .ok();
                None
            }
        };
        Connection {
            socket,
            _open: open,
            _message: message,
            _close: close,
        }
    }
}

#[cfg(test)]
mod tests;

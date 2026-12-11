//! Tapes: reading and writing them, replaying HTTP and sockets on a test's clock, and
//! recording through a client that stands in for the network.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use futures::executor::block_on;
use futures::future::BoxFuture;
use gpui::http_client::{AsyncBody, HttpClient, Method, Request, Response, http};
use serde_json::json;

use super::*;
use crate::net::{HttpError, get_json, listen, send_json};

fn accounts_tape() -> Tape {
    Tape::from_json(
        r#"{
          "http": [
            { "method": "GET", "url": "https://lam.test/api/accounts", "status": 200,
              "response": { "json": [{ "name": "FTMO-01", "equity": 102792.65 }] } },
            { "method": "PUT", "url": "https://lam.test/api/scheduler/FTMO-01",
              "request": { "json": { "enabled": true } }, "status": 200 },
            { "method": "GET", "url": "https://lam.test/api/accounts", "status": 200,
              "response": { "json": [{ "name": "FTMO-01", "equity": 102801.10 }] } },
            { "method": "POST", "url": "https://lam.test/api/scheduler", "status": 409,
              "response": { "text": "the schedule changed" } }
          ],
          "sockets": [
            { "url": "wss://lam.test/ws", "events": [
              { "at_ms": 0, "event": "open" },
              { "at_ms": 40, "event": { "sent": "subscribe" } },
              { "at_ms": 100, "event": { "text": "tick 1" } },
              { "at_ms": 250, "event": { "binary": [1, 2, 3] } },
              { "at_ms": 400, "event": { "closed": "bye" } }
            ] }
          ]
        }"#,
    )
    .expect("the tape parses")
}

#[test]
fn a_tape_is_json_a_person_can_read() {
    let tape = accounts_tape();
    assert_eq!(tape.http.len(), 4);
    assert_eq!(tape.http[1].request, Body::Json(json!({ "enabled": true })));
    assert_eq!(tape.http[1].response, Body::Empty);
    assert_eq!(
        tape.http[3].response,
        Body::Text("the schedule changed".into())
    );
    assert_eq!(
        tape.sockets[0].events[1].event,
        Recorded::Sent("subscribe".into())
    );
    assert_eq!(
        tape.sockets[0].events[4].event,
        Recorded::Closed(Some("bye".into()))
    );
    // It writes what it read.
    assert_eq!(Tape::from_json(&tape.to_json()).unwrap(), tape);
    // JSON stays JSON, anything else is text, nothing is nothing.
    assert_eq!(
        Body::from_bytes(b" {\"a\":1} "),
        Body::Json(json!({ "a": 1 }))
    );
    assert_eq!(Body::from_bytes(b"plain"), Body::Text("plain".into()));
    assert_eq!(Body::from_bytes(b"  "), Body::Empty);
    assert_eq!(Body::Json(json!([1])).to_bytes(), b"[1]");
    assert!(Tape::from_json("{}").unwrap().http.is_empty());
    assert_eq!(path_and_query("https://lam.test/api/a?b=1"), "/api/a?b=1");
    assert_eq!(path_and_query("https://lam.test"), "/");
}

#[gpui::test]
fn a_replay_answers_in_order_and_keeps_answering_with_the_last(cx: &mut gpui::TestAppContext) {
    let replay = cx.update(|cx| replay(accounts_tape(), cx));
    let client = cx.update(|cx| cx.http_client());
    let equity = |client: &Arc<dyn HttpClient>, url: &str| {
        let fleet: serde_json::Value = block_on(get_json(client, url)).unwrap();
        fleet[0]["equity"].as_f64().unwrap()
    };
    // The first answer, then the second, then the second for as long as it is asked.
    assert_eq!(equity(&client, "https://lam.test/api/accounts"), 102_792.65);
    assert_eq!(equity(&client, "https://lam.test/api/accounts"), 102_801.10);
    assert_eq!(equity(&client, "https://lam.test/api/accounts"), 102_801.10);
    // Another host, the same path: the tape still answers.
    assert_eq!(
        equity(&client, "http://127.0.0.1:8787/api/accounts"),
        102_801.10
    );

    // A save whose answer is empty reads as null; a refusal keeps its status and body.
    let saved: serde_json::Value = block_on(send_json(
        &client,
        Method::PUT,
        "https://lam.test/api/scheduler/FTMO-01",
        &json!({ "enabled": false }),
    ))
    .unwrap();
    assert!(saved.is_null());
    let refused = block_on(send_json::<_, serde_json::Value>(
        &client,
        Method::POST,
        "https://lam.test/api/scheduler",
        &json!({}),
    ))
    .unwrap_err();
    let refused = refused.downcast::<HttpError>().expect("an HTTP error");
    assert_eq!(
        (refused.status, refused.body.as_str()),
        (409, "the schedule changed")
    );

    // What the tape has nothing for fails and is listed.
    assert!(replay.misses().is_empty());
    let missing = block_on(get_json::<serde_json::Value>(
        &client,
        "https://lam.test/api/trades",
    ));
    assert!(
        missing
            .unwrap_err()
            .to_string()
            .contains("no answer for GET")
    );
    assert_eq!(replay.misses(), ["GET https://lam.test/api/trades"]);
    assert_eq!(replay.requests().len(), 6);
    assert_eq!(replay.requests()[0], "GET https://lam.test/api/accounts");

    // The platform's client does not take the tape's place while it plays.
    assert!(cx.update(|cx| crate::net::install_http_client("test", cx)));
    let client = cx.update(|cx| cx.http_client());
    assert_eq!(equity(&client, "https://lam.test/api/accounts"), 102_801.10);
    stop();
    assert!(!is_replaying());
}

#[gpui::test]
fn a_replay_plays_a_socket_session_on_the_apps_clock(cx: &mut gpui::TestAppContext) {
    let replay = cx.update(|cx| replay(accounts_tape(), cx));
    let heard: Rc<RefCell<Vec<SocketEvent>>> = Rc::default();
    let task = cx.update(|cx| {
        let heard = heard.clone();
        listen("wss://lam.test/ws", cx, move |event, _| {
            heard.borrow_mut().push(event.clone())
        })
    });
    let advance = |cx: &mut gpui::TestAppContext, ms: u64| {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
    };
    cx.run_until_parked();
    assert_eq!(*heard.borrow(), [SocketEvent::Open]);
    advance(cx, 99);
    assert_eq!(
        heard.borrow().len(),
        1,
        "a frame arrives when it was recorded to"
    );
    advance(cx, 1);
    assert_eq!(
        heard.borrow()[1],
        SocketEvent::Frame(Frame::Text("tick 1".into()))
    );
    advance(cx, 150);
    assert_eq!(
        heard.borrow()[2],
        SocketEvent::Frame(Frame::Binary(vec![1, 2, 3]))
    );
    advance(cx, 150);
    assert_eq!(heard.borrow()[3], SocketEvent::Closed(Some("bye".into())));
    assert!(replay.misses().is_empty());

    // The listener connects again after a second; the tape has no second session.
    advance(cx, 1000);
    assert!(
        matches!(heard.borrow().last(), Some(SocketEvent::Closed(Some(reason))) if reason.contains("no session left")),
        "{:?}",
        heard.borrow()
    );
    assert_eq!(replay.misses(), ["WebSocket wss://lam.test/ws"]);
    drop(task);
    stop();
}

#[gpui::test]
fn a_replayed_socket_keeps_what_the_app_sends(cx: &mut gpui::TestAppContext) {
    let replay = cx.update(|cx| replay(accounts_tape(), cx));
    let mut socket = crate::net::Socket::connect("wss://lam.test/ws");
    // Not open yet: nothing is sent.
    assert!(!socket.send(Frame::Text("too early".into())));
    cx.run_until_parked();
    assert_eq!(block_on(socket.next()), Some(SocketEvent::Open));
    assert!(socket.send(Frame::Text("subscribe".into())));
    assert_eq!(
        replay.sent(),
        [(
            "wss://lam.test/ws".to_string(),
            Frame::Text("subscribe".into())
        )]
    );
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    // Closed: nothing more is sent.
    assert!(!socket.send(Frame::Text("too late".into())));
    assert_eq!(replay.sent().len(), 1);
    stop();
}

/// A client that answers from a list, as a backend would: what a recording wraps.
struct Backend {
    answers: std::sync::Mutex<Vec<(u16, &'static str)>>,
    seen: Arc<std::sync::Mutex<Vec<(String, String)>>>,
}

impl HttpClient for Backend {
    fn user_agent(&self) -> Option<&http::HeaderValue> {
        None
    }

    fn proxy(&self) -> Option<&gpui::http_client::Url> {
        None
    }

    fn send(
        &self,
        mut request: Request<AsyncBody>,
    ) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let (status, answer) = self.answers.lock().unwrap().remove(0);
        let line = format!("{} {}", request.method(), request.uri());
        let seen = self.seen.clone();
        async move {
            let mut body = String::new();
            request.body_mut().read_to_string(&mut body).await?;
            seen.lock().unwrap().push((line, body));
            Ok(Response::builder()
                .status(status)
                .body(AsyncBody::from(answer.as_bytes().to_vec()))?)
        }
        .boxed()
    }
}

#[gpui::test]
fn a_recording_keeps_what_passed_and_replays_the_same(cx: &mut gpui::TestAppContext) {
    let backend = Arc::new(Backend {
        answers: std::sync::Mutex::new(vec![
            (200, r#"[{"name":"FTMO-01","equity":102792.65}]"#),
            (200, ""),
            (409, "the schedule changed"),
        ]),
        seen: Arc::default(),
    });
    let path = std::env::temp_dir().join(format!("rustryx-tape-{}.json", std::process::id()));
    let recording = cx.update(|cx| {
        cx.set_http_client(backend.clone());
        record(Some(path.clone()), cx)
    });
    let ask = |client: &Arc<dyn HttpClient>| {
        let fleet: serde_json::Value =
            block_on(get_json(client, "https://lam.test/api/accounts")).unwrap();
        let saved: serde_json::Value = block_on(send_json(
            client,
            Method::PUT,
            "https://lam.test/api/scheduler/FTMO-01",
            &json!({ "enabled": true }),
        ))
        .unwrap();
        let refused = block_on(send_json::<_, serde_json::Value>(
            client,
            Method::POST,
            "https://lam.test/api/scheduler",
            &json!({}),
        ))
        .unwrap_err()
        .downcast::<HttpError>()
        .expect("an HTTP error");
        (fleet, saved, refused)
    };
    let client = cx.update(|cx| cx.http_client());
    let live = ask(&client);
    // The backend saw the requests whole, bodies and all.
    assert_eq!(
        backend.seen.lock().unwrap()[1],
        (
            "PUT https://lam.test/api/scheduler/FTMO-01".to_string(),
            r#"{"enabled":true}"#.to_string()
        )
    );

    let tape = recording.tape();
    assert_eq!(tape.http.len(), 3);
    assert_eq!(tape.http[0].method, "GET");
    assert_eq!(
        tape.http[0].response,
        Body::Json(json!([{ "name": "FTMO-01", "equity": 102_792.65 }]))
    );
    assert_eq!(tape.http[1].request, Body::Json(json!({ "enabled": true })));
    assert_eq!(tape.http[1].response, Body::Empty);
    assert_eq!(
        (tape.http[2].status, &tape.http[2].response),
        (409, &Body::Text("the schedule changed".into()))
    );
    // The file holds the same tape.
    assert_eq!(Tape::load(&path).unwrap(), tape);
    std::fs::remove_file(&path).ok();
    stop();

    // Replayed, the app hears what it heard.
    let replay = cx.update(|cx| replay(tape, cx));
    let client = cx.update(|cx| cx.http_client());
    let replayed = ask(&client);
    assert_eq!(replayed.0, live.0);
    assert_eq!(replayed.1, live.1);
    assert_eq!(replayed.2, live.2);
    assert!(replay.misses().is_empty());
    stop();
}

#[gpui::test]
fn a_client_installed_while_recording_is_recorded_too(cx: &mut gpui::TestAppContext) {
    let recording = cx.update(|cx| record(None, cx));
    // The app makes its client after the recording began, and passes it through.
    let backend = Arc::new(Backend {
        answers: std::sync::Mutex::new(vec![(200, r#"{"ok":true}"#)]),
        seen: Arc::default(),
    });
    cx.update(|cx| cx.set_http_client(client_for(backend)));
    let client = cx.update(|cx| cx.http_client());
    let health: serde_json::Value =
        block_on(get_json(&client, "https://lam.test/api/health")).unwrap();
    assert_eq!(health["ok"], true);
    assert_eq!(recording.tape().http.len(), 1);
    stop();
    // With nothing active a client passes through as it is.
    let plain: Arc<dyn HttpClient> = Arc::new(Backend {
        answers: std::sync::Mutex::default(),
        seen: Arc::default(),
    });
    assert!(Arc::ptr_eq(&client_for(plain.clone()), &plain));
}

fn flags_tape() -> Tape {
    Tape::from_json(
        r#"{
          "http": [
            { "method": "POST", "url": "https://lam.test/api/replay", "status": 409,
              "request": { "json": { "id": 7 } },
              "response": { "json": { "error": "open trades" } } },
            { "method": "POST", "url": "https://lam.test/api/replay", "status": 200,
              "request": { "json": { "id": 7, "confirm_restart": true, "allow_open_trades": true } },
              "response": { "json": { "ok": true } } },
            { "method": "POST", "url": "https://lam.test/api/note", "status": 200,
              "response": { "text": "noted" } }
          ]
        }"#,
    )
    .expect("the tape parses")
}

fn post(
    client: &Arc<dyn HttpClient>,
    url: &str,
    body: serde_json::Value,
) -> Result<serde_json::Value, u16> {
    block_on(send_json::<_, serde_json::Value>(
        client,
        Method::POST,
        url,
        &body,
    ))
    .map_err(|error| {
        error
            .downcast::<HttpError>()
            .map(|refused| refused.status)
            .unwrap_or(0)
    })
}

#[gpui::test]
fn a_replay_that_matches_bodies_answers_each_body_its_own(cx: &mut gpui::TestAppContext) {
    let replay = cx.update(|cx| replay(flags_tape(), cx));
    replay.match_request_bodies(true);
    let client = cx.update(|cx| cx.http_client());
    let url = "https://lam.test/api/replay";
    // The flags' request first: it takes its own exchange, not the first in order. Key
    // order does not matter, JSON is compared as values.
    assert_eq!(
        post(
            &client,
            url,
            json!({ "allow_open_trades": true, "confirm_restart": true, "id": 7 })
        ),
        Ok(json!({ "ok": true }))
    );
    assert_eq!(post(&client, url, json!({ "id": 7 })), Err(409));
    // An exchange that names no body takes any (its text answer is not JSON: an error
    // here, but an answer, not a miss).
    let _ = block_on(send_json::<_, serde_json::Value>(
        &client,
        Method::POST,
        "https://lam.test/api/note",
        &json!({ "anything": [1, 2] }),
    ));
    assert_eq!(
        replay.requests().last().map(String::as_str),
        Some("POST https://lam.test/api/note")
    );
    assert!(replay.misses().is_empty(), "{:?}", replay.misses());
    // A body no exchange names is a miss, and the miss says what it sent.
    assert_eq!(
        post(&client, url, json!({ "id": 7, "confirm_restart": true })),
        Err(0)
    );
    assert_eq!(
        replay.misses(),
        [r#"POST https://lam.test/api/replay with the body {"confirm_restart":true,"id":7}"#]
    );
    stop();
}

#[gpui::test]
fn a_replay_that_does_not_match_bodies_answers_in_order(cx: &mut gpui::TestAppContext) {
    let replay = cx.update(|cx| replay(flags_tape(), cx));
    let client = cx.update(|cx| cx.http_client());
    let url = "https://lam.test/api/replay";
    // Off (the default): the bodies are not compared, the exchanges come in order.
    assert_eq!(
        post(
            &client,
            url,
            json!({ "id": 7, "confirm_restart": true, "allow_open_trades": true })
        ),
        Err(409)
    );
    assert_eq!(
        post(&client, url, json!({ "anything": "else" })),
        Ok(json!({ "ok": true }))
    );
    assert!(replay.misses().is_empty());
    stop();
}

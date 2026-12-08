//! The transport against servers on this machine: JSON through the native HTTP client and
//! frames through the native WebSocket (both the `net` feature).

use std::time::Duration;

use super::*;

#[test]
fn the_wait_before_connecting_again_doubles_to_thirty_seconds() {
    let seconds: Vec<u64> = (0..8).map(|attempt| backoff(attempt).as_secs()).collect();
    assert_eq!(seconds, [1, 2, 4, 8, 16, 30, 30, 30]);
    assert_eq!(backoff(u32::MAX), Duration::from_secs(30));
}

#[test]
fn a_failed_response_says_its_status_and_body() {
    let error = HttpError {
        status: 409,
        body: "the schedule changed".into(),
    };
    assert_eq!(error.to_string(), "HTTP 409: the schedule changed");
    assert_eq!(
        HttpError {
            status: 401,
            body: String::new()
        }
        .to_string(),
        "HTTP 401"
    );
}

/// What a kept-open socket did: each connection it asked for and each event it handed on.
#[derive(Default)]
struct Kept {
    connections: usize,
    events: Vec<SocketEvent>,
}

#[gpui::test]
fn a_kept_socket_hands_on_its_events_and_connects_again_after_a_loss(
    cx: &mut gpui::TestAppContext,
) {
    use std::cell::RefCell;
    use std::rc::Rc;

    let kept = Rc::new(RefCell::new(Kept::default()));
    // Each connection is a channel the test holds the other end of.
    let servers: Rc<RefCell<Vec<mpsc::UnboundedSender<SocketEvent>>>> = Rc::default();
    let task = cx.update(|cx| {
        keep_open(
            {
                let (kept, servers) = (kept.clone(), servers.clone());
                move || {
                    kept.borrow_mut().connections += 1;
                    let (server, events) = mpsc::unbounded();
                    servers.borrow_mut().push(server);
                    events
                }
            },
            cx,
            {
                let kept = kept.clone();
                move |event, _| kept.borrow_mut().events.push(event.clone())
            },
        )
    });
    cx.run_until_parked();
    assert_eq!(kept.borrow().connections, 1);

    let send = |index: usize, event: SocketEvent| {
        servers.borrow()[index].unbounded_send(event).unwrap();
    };
    send(0, SocketEvent::Open);
    send(0, SocketEvent::Frame(Frame::Text("tick".into())));
    send(0, SocketEvent::Closed(Some("the server restarted".into())));
    cx.run_until_parked();
    assert_eq!(
        kept.borrow().events,
        [
            SocketEvent::Open,
            SocketEvent::Frame(Frame::Text("tick".into())),
            SocketEvent::Closed(Some("the server restarted".into())),
        ]
    );
    assert_eq!(
        kept.borrow().connections,
        1,
        "it waits before it connects again"
    );

    // A second after a connection that had opened, it connects again.
    cx.executor().advance_clock(Duration::from_millis(1100));
    cx.run_until_parked();
    assert_eq!(kept.borrow().connections, 2);

    // Connections that never open wait longer each time: 2 s, then 4 s, then 8 s.
    for (index, wait) in [(1, 2), (2, 4), (3, 8)] {
        send(index, SocketEvent::Closed(None));
        cx.run_until_parked();
        cx.executor()
            .advance_clock(Duration::from_millis(wait * 1000 - 100));
        cx.run_until_parked();
        assert_eq!(kept.borrow().connections, index + 1, "not before {wait} s");
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        assert_eq!(kept.borrow().connections, index + 2, "after {wait} s");
    }

    // One that opens starts the count again.
    send(4, SocketEvent::Open);
    send(4, SocketEvent::Closed(None));
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(1100));
    cx.run_until_parked();
    assert_eq!(kept.borrow().connections, 6);

    // Dropping the task ends it.
    drop(task);
    send(5, SocketEvent::Closed(None));
    cx.executor().advance_clock(Duration::from_secs(60));
    cx.run_until_parked();
    assert_eq!(kept.borrow().connections, 6);
}

#[cfg(all(not(target_family = "wasm"), not(feature = "net")))]
#[test]
fn without_the_feature_a_socket_closes_saying_so() {
    let mut socket = Socket::connect("ws://127.0.0.1:1");
    assert!(!socket.send(Frame::Text("hello".into())));
    let event = futures::executor::block_on(socket.next());
    assert!(matches!(event, Some(SocketEvent::Closed(Some(reason))) if reason.contains("net")));
}

#[cfg(all(not(target_family = "wasm"), feature = "net"))]
mod native {
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::thread::JoinHandle;

    use async_tungstenite::tungstenite;
    use futures::executor::block_on;
    use gpui::http_client::{HttpClient, Method};

    use super::super::*;

    /// A server that answers one request with each of \`answers\` (a status and a body) and
    /// hands back what it was sent: each request's first line and its body.
    fn http_server(
        answers: Vec<(u16, &'static str)>,
    ) -> (String, JoinHandle<Vec<(String, String)>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for (status, answer) in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let mut bytes = Vec::new();
                let mut chunk = [0u8; 4096];
                let (head, body_start) = loop {
                    let read = stream.read(&mut chunk).unwrap();
                    bytes.extend_from_slice(&chunk[..read]);
                    if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                        break (String::from_utf8_lossy(&bytes[..end]).into_owned(), end + 4);
                    }
                    assert!(read > 0, "the request ended before its headers");
                };
                let length: usize = head
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse().ok())?
                    })
                    .unwrap_or(0);
                while bytes.len() < body_start + length {
                    let read = stream.read(&mut chunk).unwrap();
                    bytes.extend_from_slice(&chunk[..read]);
                }
                let body =
                    String::from_utf8_lossy(&bytes[body_start..body_start + length]).into_owned();
                requests.push((head.lines().next().unwrap_or("").to_string(), body));
                write!(
                    stream,
                    "HTTP/1.1 {status} Answer\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                    answer.len()
                )
                .unwrap();
            }
            requests
        });
        (address, served)
    }

    #[test]
    fn json_travels_both_ways_and_a_failure_keeps_its_status_and_body() {
        let (address, served) = http_server(vec![
            (
                200,
                r#"{"accounts":[{"name":"FTMO-01","equity":102792.65}]}"#,
            ),
            (200, ""),
            (409, r#"{"error":"the schedule changed"}"#),
        ]);
        let client: Arc<dyn HttpClient> = Arc::new(reqwest_client::ReqwestClient::new());

        let fleet: serde_json::Value =
            block_on(get_json(&client, &format!("{address}/api/data"))).unwrap();
        assert_eq!(fleet["accounts"][0]["name"], "FTMO-01");
        assert_eq!(fleet["accounts"][0]["equity"], 102_792.65);

        // A save whose answer is empty reads as null.
        let saved: serde_json::Value = block_on(send_json(
            &client,
            Method::PUT,
            &format!("{address}/api/scheduler/FTMO-01"),
            &serde_json::json!({ "enabled": true }),
        ))
        .unwrap();
        assert!(saved.is_null());

        let refused = block_on(send_json::<_, serde_json::Value>(
            &client,
            Method::POST,
            &format!("{address}/api/scheduler"),
            &serde_json::json!({}),
        ))
        .unwrap_err();
        let refused = refused.downcast::<HttpError>().expect("an HTTP error");
        assert_eq!(refused.status, 409);
        assert!(refused.body.contains("the schedule changed"));

        let requests = served.join().unwrap();
        assert!(
            requests[0].0.starts_with("GET /api/data "),
            "{:?}",
            requests[0]
        );
        assert!(requests[1].0.starts_with("PUT /api/scheduler/FTMO-01 "));
        assert_eq!(requests[1].1, r#"{"enabled":true}"#);
    }

    /// A WebSocket server for one connection: it echoes every frame, and closes with a
    /// reason when told "bye".
    fn echo_server() -> (String, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("ws://{}", listener.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut socket = tungstenite::accept(stream).unwrap();
            loop {
                match socket.read() {
                    Ok(tungstenite::Message::Text(text)) if text.as_str() == "bye" => {
                        socket
                            .close(Some(tungstenite::protocol::CloseFrame {
                                code: tungstenite::protocol::frame::coding::CloseCode::Normal,
                                reason: "the market closed".into(),
                            }))
                            .ok();
                    }
                    Ok(
                        message @ (tungstenite::Message::Text(_) | tungstenite::Message::Binary(_)),
                    ) => {
                        socket.send(message).unwrap();
                    }
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
        });
        (address, served)
    }

    #[test]
    fn a_socket_opens_echoes_text_and_binary_and_closes_with_the_servers_reason() {
        let (address, served) = echo_server();
        let mut socket = Socket::connect(&address);
        assert_eq!(block_on(socket.next()), Some(SocketEvent::Open));

        assert!(socket.send(Frame::Text(r#"{"equity":102792.65}"#.into())));
        assert_eq!(
            block_on(socket.next()),
            Some(SocketEvent::Frame(Frame::Text(
                r#"{"equity":102792.65}"#.into()
            )))
        );
        assert!(socket.send(Frame::Binary(vec![0, 1, 2, 255])));
        assert_eq!(
            block_on(socket.next()),
            Some(SocketEvent::Frame(Frame::Binary(vec![0, 1, 2, 255])))
        );

        assert!(socket.send(Frame::Text("bye".into())));
        assert_eq!(
            block_on(socket.next()),
            Some(SocketEvent::Closed(Some("the market closed".into())))
        );
        assert_eq!(block_on(socket.next()), None, "nothing follows the close");
        drop(socket);
        served.join().unwrap();
    }

    /// A recording around the real client and a real socket keeps both, and the tape it
    /// makes replays the session with no server.
    #[gpui::test]
    fn a_recording_keeps_real_traffic_and_its_tape_replays_it(cx: &mut gpui::TestAppContext) {
        use crate::net::tape::{self, Body, Recorded};

        // The servers answer in real time: the test's executor may wait for them.
        cx.executor().allow_parking();
        let (http, served_http) = http_server(vec![(200, r#"{"accounts":3}"#)]);
        let (ws, served_ws) = echo_server();
        let recording = cx.update(|cx| {
            cx.set_http_client(Arc::new(reqwest_client::ReqwestClient::new()));
            tape::record(None, cx)
        });
        let client = cx.update(|cx| cx.http_client());
        let fleet: serde_json::Value = cx
            .foreground_executor()
            .block_test(get_json(&client, &format!("{http}/api/data")))
            .unwrap();
        assert_eq!(fleet["accounts"], 3);
        served_http.join().unwrap();

        let mut socket = Socket::connect(&ws);
        let next = |socket: &mut Socket, cx: &mut gpui::TestAppContext| {
            cx.foreground_executor().block_test(socket.next())
        };
        assert_eq!(next(&mut socket, cx), Some(SocketEvent::Open));
        assert!(socket.send(Frame::Text("tick".into())));
        assert_eq!(
            next(&mut socket, cx),
            Some(SocketEvent::Frame(Frame::Text("tick".into())))
        );
        assert!(socket.send(Frame::Text("bye".into())));
        assert_eq!(
            next(&mut socket, cx),
            Some(SocketEvent::Closed(Some("the market closed".into())))
        );
        drop(socket);
        served_ws.join().unwrap();
        tape::stop();

        let taped = recording.tape();
        assert_eq!(taped.http.len(), 1);
        assert_eq!(taped.http[0].url, format!("{http}/api/data"));
        assert_eq!(
            taped.http[0].response,
            Body::Json(serde_json::json!({ "accounts": 3 }))
        );
        let events: Vec<&Recorded> = taped.sockets[0]
            .events
            .iter()
            .map(|timed| &timed.event)
            .collect();
        assert_eq!(
            events,
            [
                &Recorded::Open,
                &Recorded::Sent("tick".into()),
                &Recorded::Text("tick".into()),
                &Recorded::Sent("bye".into()),
                &Recorded::Closed(Some("the market closed".into())),
            ]
        );
        assert!(
            taped.sockets[0]
                .events
                .windows(2)
                .all(|pair| pair[0].at_ms <= pair[1].at_ms)
        );

        // The servers are gone; the tape answers.
        let replay = cx.update(|cx| tape::replay(taped, cx));
        let client = cx.update(|cx| cx.http_client());
        let again: serde_json::Value = cx
            .foreground_executor()
            .block_test(get_json(&client, &format!("{http}/api/data")))
            .unwrap();
        assert_eq!(again, fleet);
        let mut socket = Socket::connect(&ws);
        let mut heard = Vec::new();
        for _ in 0..3 {
            cx.executor().advance_clock(Duration::from_secs(5));
            cx.run_until_parked();
        }
        while let Ok(event) = socket.incoming.try_recv() {
            heard.push(event);
        }
        assert_eq!(
            heard,
            [
                SocketEvent::Open,
                SocketEvent::Frame(Frame::Text("tick".into())),
                SocketEvent::Closed(Some("the market closed".into())),
            ]
        );
        assert!(replay.misses().is_empty());
        tape::stop();
    }

    /// A native client sends the handshake headers it was given (a session's cookie and the
    /// origin a server checks); one that cannot be sent closes the socket saying why.
    #[test]
    // tungstenite's handshake callback returns its own error response, a large type.
    #[allow(clippy::result_large_err)]
    fn a_socket_sends_the_headers_it_was_given() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("ws://{}", listener.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut heard = Vec::new();
            let mut socket = tungstenite::accept_hdr(
                stream,
                |request: &tungstenite::handshake::server::Request,
                 response: tungstenite::handshake::server::Response| {
                    for name in ["cookie", "origin"] {
                        heard.push(
                            request
                                .headers()
                                .get(name)
                                .and_then(|value| value.to_str().ok())
                                .unwrap_or_default()
                                .to_string(),
                        );
                    }
                    Ok(response)
                },
            )
            .unwrap();
            socket
                .send(tungstenite::Message::text(heard.join(" | ")))
                .unwrap();
            socket.read().ok();
        });
        let mut socket = Socket::connect_with(
            &address,
            &[
                ("Cookie", "lamasm_session=abc"),
                ("Origin", "http://127.0.0.1:8799"),
            ],
        );
        assert_eq!(block_on(socket.next()), Some(SocketEvent::Open));
        assert_eq!(
            block_on(socket.next()),
            Some(SocketEvent::Frame(Frame::Text(
                "lamasm_session=abc | http://127.0.0.1:8799".into()
            )))
        );
        drop(socket);
        served.join().unwrap();

        let mut refused = Socket::connect_with("ws://127.0.0.1:0", &[("Cookie", "line\nbreak")]);
        match block_on(refused.next()) {
            Some(SocketEvent::Closed(Some(reason))) => {
                assert!(reason.contains("Cookie"), "{reason}")
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn a_socket_that_cannot_connect_closes_with_the_reason() {
        // Port 0, where no connection can be made. A port bound and let go is not safe here:
        // tests run in parallel, and on Windows another test's server took that very port
        // (CI, 2026-12-08), so each test reached the other's server.
        let mut socket = Socket::connect("ws://127.0.0.1:0");
        match block_on(socket.next()) {
            Some(SocketEvent::Closed(Some(reason))) => assert!(!reason.is_empty()),
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn dropping_a_socket_closes_the_connection() {
        let (address, served) = echo_server();
        let mut socket = Socket::connect(&address);
        assert_eq!(block_on(socket.next()), Some(SocketEvent::Open));
        drop(socket);
        // The server's read ends, and with it the thread.
        served.join().unwrap();
    }
}

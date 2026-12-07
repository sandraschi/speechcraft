use serde_json::{json, Value};
use speechcraft_core::live::proto::{LiveTool, ToolCall};
use speechcraft_core::live::relay::{answer_tool_call, relay_call, RelayOutcome, DENIED};
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

const T: Duration = Duration::from_secs(5);

/// Fake control port: accepts one connection, records the request line,
/// optionally sleeps, then writes the canned reply line.
fn fake(reply: &'static str, delay: Duration) -> (u16, mpsc::Receiver<String>) {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = l.local_addr().expect("addr").port();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        if let Ok((s, _)) = l.accept() {
            let mut r = BufReader::new(s.try_clone().expect("clone"));
            let mut line = String::new();
            let _ = r.read_line(&mut line);
            let _ = tx.send(line);
            thread::sleep(delay);
            let mut s = s;
            let _ = s.write_all(reply.as_bytes());
            let _ = s.write_all(b"\n");
        }
    });
    (port, rx)
}

fn tools() -> Vec<LiveTool> {
    vec![
        LiveTool {
            name: "organ_console".into(),
            command: "organ.console".into(),
            description: "console".into(),
            parameters: json!({"type": "object"}),
            non_blocking: false,
        },
        LiveTool {
            name: "midi_play".into(),
            command: "midi.play".into(),
            description: "play".into(),
            parameters: json!({"type": "object"}),
            non_blocking: false,
        },
    ]
}

fn call(name: &str) -> ToolCall {
    ToolCall {
        id: "c1".into(),
        name: name.into(),
        args: json!({}),
    }
}

fn allowed(names: &[&str]) -> HashSet<String> {
    names.iter().map(|s| s.to_string()).collect()
}

#[test]
fn allowed_call_goes_out_as_one_json_line_with_the_catalog_id() {
    let (port, rx) = fake(r#"{"ok":true,"result":{"organ":"Pitea"}}"#, Duration::ZERO);
    let (resp, outcome) = answer_tool_call(
        &call("organ_console"),
        &tools(),
        &allowed(&["organ_console"]),
        port,
        T,
    );
    let line = rx.recv_timeout(Duration::from_secs(2)).expect("line");
    assert!(line.ends_with('\n'));
    let got: Value = serde_json::from_str(line.trim()).expect("json");
    assert_eq!(got, json!({"command": "organ.console", "params": {}}));
    assert_eq!(resp, json!({"result": {"organ": "Pitea"}}));
    assert_eq!(outcome, RelayOutcome::Done);
}

#[test]
fn app_error_reply_becomes_error_response() {
    let (port, _rx) = fake(r#"{"ok":false,"error":"no organ loaded"}"#, Duration::ZERO);
    let (resp, outcome) = answer_tool_call(
        &call("organ_console"),
        &tools(),
        &allowed(&["organ_console"]),
        port,
        T,
    );
    assert_eq!(resp, json!({"error": "no organ loaded"}));
    assert_eq!(outcome, RelayOutcome::Done);
}

#[test]
fn disallowed_call_never_reaches_the_app() {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = l.local_addr().expect("addr").port();
    l.set_nonblocking(true).expect("nb");
    let (resp, outcome) = answer_tool_call(
        &call("midi_play"),
        &tools(),
        &allowed(&["organ_console"]),
        port,
        T,
    );
    assert_eq!(resp, json!({"error": DENIED}));
    assert_eq!(outcome, RelayOutcome::Denied);
    assert!(l.accept().is_err(), "listener must see zero connections");
}

#[test]
fn unknown_tool_name_is_refused() {
    let (resp, outcome) = answer_tool_call(
        &call("bogus_tool"),
        &tools(),
        &allowed(&["organ_console"]),
        1,
        T,
    );
    assert_eq!(outcome, RelayOutcome::Unknown);
    let msg = resp["error"].as_str().expect("error string");
    assert!(msg.contains("bogus_tool"));
}

#[test]
fn closed_port_is_app_gone() {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = l.local_addr().expect("addr").port();
    drop(l);
    let (resp, outcome) = answer_tool_call(
        &call("organ_console"),
        &tools(),
        &allowed(&["organ_console"]),
        port,
        T,
    );
    assert_eq!(outcome, RelayOutcome::AppGone);
    assert!(resp.get("error").is_some());
}

#[test]
fn slow_app_times_out() {
    let (port, _rx) = fake(r#"{"ok":true,"result":1}"#, Duration::from_millis(500));
    let err = relay_call(
        port,
        "organ.console",
        &json!({}),
        Duration::from_millis(100),
    )
    .expect_err("should time out");
    assert!(err.contains("timed out"), "{err}");
}

/// Fake control port that answers with raw bytes (one connection).
fn fake_bytes(reply: &'static [u8]) -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = l.local_addr().expect("addr").port();
    thread::spawn(move || {
        if let Ok((s, _)) = l.accept() {
            let mut r = BufReader::new(s.try_clone().expect("clone"));
            let mut line = String::new();
            let _ = r.read_line(&mut line);
            let mut s = s;
            let _ = s.write_all(reply);
            // Keep the socket open a little so the client reads the reply.
            thread::sleep(Duration::from_millis(500));
        }
    });
    port
}

#[test]
fn non_utf8_reply_is_a_failed_call_not_app_gone() {
    let port = fake_bytes(b"{\"ok\":true,\"result\":\"\xff\xfe\"}\n");
    let (resp, outcome) = answer_tool_call(
        &call("organ_console"),
        &tools(),
        &allowed(&["organ_console"]),
        port,
        T,
    );
    assert_eq!(outcome, RelayOutcome::Done, "{resp}");
    assert!(resp["error"].is_string(), "{resp}");
}

#[test]
fn write_timeout_is_a_failed_call_not_app_gone() {
    // An app that accepts but never reads: a request bigger than the socket
    // buffers cannot be written before the timeout.
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = l.local_addr().expect("addr").port();
    let (done_tx, done_rx) = mpsc::channel::<()>();
    thread::spawn(move || {
        if let Ok((s, _)) = l.accept() {
            let _ = done_rx.recv_timeout(Duration::from_secs(20));
            drop(s);
        }
    });
    let big = json!({ "blob": "x".repeat(64 * 1024 * 1024) });
    let c = ToolCall {
        id: "c1".into(),
        name: "organ_console".into(),
        args: big,
    };
    let (resp, outcome) = answer_tool_call(
        &c,
        &tools(),
        &allowed(&["organ_console"]),
        port,
        Duration::from_millis(300),
    );
    let _ = done_tx.send(());
    assert_eq!(outcome, RelayOutcome::Done, "{resp}");
    assert!(resp["error"].is_string(), "{resp}");
}

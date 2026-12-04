//! HTTP route tests for /api/v1/live/*: the real server on an ephemeral port,
//! a fake Gemini Live server (SPEECHCRAFT_LIVE_ENDPOINT, debug builds only,
//! which also switches to a device-free audio). No real key, no devices.
//! The endpoint override exists only in debug builds, so these tests too.
#![cfg(debug_assertions)]

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;
use tungstenite::Message;

const SETUP_COMPLETE: &str =
    include_str!("../../speechcraft-core/tests/fixtures/live/setup_complete.json");

/// Minimal HTTP/1.1 client: returns (status, JSON body).
fn http(port: u16, method: &str, path: &str, body: Option<&str>) -> (u16, Value) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    s.set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    let body = body.unwrap_or("");
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).expect("write");
    let mut raw = String::new();
    s.read_to_string(&mut raw).expect("read");
    let status = raw
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .expect("status line");
    let json_body = raw.split("\r\n\r\n").nth(1).unwrap_or("");
    let v = serde_json::from_str(json_body).unwrap_or(Value::Null);
    (status, v)
}

/// Fake Live server: every connection answers setup, then reads until closed.
fn fake_live() -> String {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = l.local_addr().expect("addr").port();
    thread::spawn(move || {
        while let Ok((s, _)) = l.accept() {
            thread::spawn(move || {
                let Ok(mut ws) = tungstenite::accept(s) else {
                    return;
                };
                if ws.read().is_err() {
                    return;
                }
                let _ = ws.send(Message::text(SETUP_COMPLETE.to_string()));
                while ws.read().is_ok() {}
            });
        }
    });
    format!("ws://127.0.0.1:{port}")
}

/// Poll events from `since` until a `session` event with `event` for
/// `session_id` shows up; returns every event seen.
fn wait_for_session_event(port: u16, since: u64, event: &str, session_id: &str) -> Vec<Value> {
    let mut seen = Vec::new();
    let mut cursor = since;
    for _ in 0..200 {
        let (code, v) = http(
            port,
            "GET",
            &format!("/api/v1/live/events?since={cursor}"),
            None,
        );
        assert_eq!(code, 200, "{v}");
        cursor = v["next"].as_u64().unwrap_or(cursor);
        if let Some(a) = v["events"].as_array() {
            seen.extend(a.iter().cloned());
        }
        if seen.iter().any(|e| {
            e["kind"] == "session"
                && e["data"]["event"] == event
                && e["data"]["session_id"] == session_id
        }) {
            return seen;
        }
        thread::sleep(Duration::from_millis(25));
    }
    panic!("no session {event} for {session_id}: {seen:?}");
}

fn start_body(app: &str) -> String {
    json!({
        "app": app, "system_instruction": "Du bist Johann Sebastian Bach.",
        "tools": [], "tool_port": 1, "allowed_tools": [], "audio_mode": "headphones"
    })
    .to_string()
}

#[test]
fn health_lists_all_live_paths() {
    let port = speechcraft_mcp::serve::serve_on(0).expect("serve");
    let (code, v) = http(port, "GET", "/api/v1/health", None);
    assert_eq!(code, 200);
    let listed = v["endpoints"].to_string();
    for p in [
        "start", "stop", "update", "talk", "gate", "events", "status",
    ] {
        assert!(
            listed.contains(&format!("/api/v1/live/{p}")),
            "health misses /api/v1/live/{p}: {listed}"
        );
    }
}

#[test]
fn live_session_through_the_routes() {
    std::env::set_var("SPEECHCRAFT_LIVE_ENDPOINT", fake_live());
    let port = speechcraft_mcp::serve::serve_on(0).expect("serve");

    // No session yet.
    let (code, v) = http(port, "POST", "/api/v1/live/update", Some(r#"{"note":"x"}"#));
    assert_eq!(code, 409, "{v}");
    assert_eq!(v["success"], false);
    let (code, v) = http(port, "GET", "/api/v1/live/status", None);
    assert_eq!((code, &v["active"]), (200, &json!(false)));

    // Bad body.
    let (code, v) = http(port, "POST", "/api/v1/live/start", Some("not json"));
    assert_eq!(code, 400, "{v}");

    // Start answers at once with 202, then the session comes up.
    let (code, v) = http(
        port,
        "POST",
        "/api/v1/live/start",
        Some(&start_body("organcraft")),
    );
    assert_eq!(code, 202, "{v}");
    assert_eq!(v["success"], true);
    let id1 = v["session_id"].as_str().unwrap_or_default().to_owned();
    assert!(!id1.is_empty(), "{v}");
    let since1 = v["since"].as_u64().expect("since");
    let seen = wait_for_session_event(port, since1, "started", &id1);
    assert!(seen.iter().all(|e| e["seq"].as_u64().unwrap_or(0) > since1));

    // A second app is refused and the owner is named.
    let (code, v) = http(
        port,
        "POST",
        "/api/v1/live/start",
        Some(&start_body("other")),
    );
    assert_eq!(code, 409, "{v}");
    assert_eq!(v["success"], false);
    assert_eq!(v["owner"], "organcraft");

    // Events.
    let (code, v) = http(
        port,
        "GET",
        &format!("/api/v1/live/events?since={since1}"),
        None,
    );
    assert_eq!(code, 200, "{v}");
    assert!(v["next"].as_u64().is_some_and(|n| n > since1), "{v}");
    assert_eq!(v["status"]["active"], true);
    assert_eq!(v["status"]["session_id"], id1.as_str());
    let next = v["next"].as_u64().unwrap_or(0);
    let (_, later) = http(
        port,
        "GET",
        &format!("/api/v1/live/events?since={next}"),
        None,
    );
    assert!(later["events"]
        .as_array()
        .is_some_and(|a| a.iter().all(|e| e["seq"].as_u64().unwrap_or(0) > next)));

    // Controls.
    let (code, _) = http(port, "POST", "/api/v1/live/talk", Some(r#"{"down":true}"#));
    assert_eq!(code, 200);
    let (code, _) = http(
        port,
        "POST",
        "/api/v1/live/gate",
        Some(r#"{"external_sound":true}"#),
    );
    assert_eq!(code, 200);
    let (code, _) = http(port, "POST", "/api/v1/live/talk", Some("{}"));
    assert_eq!(code, 400);
    let (code, _) = http(
        port,
        "POST",
        "/api/v1/live/update",
        Some(r#"{"allowed_tools":["organ_console"],"audio_mode":"speaker"}"#),
    );
    assert_eq!(code, 200);
    let (_, st) = http(port, "GET", "/api/v1/live/status", None);
    assert_eq!(st["audio_mode"], "speaker");
    assert_eq!(st["allowed_tools"], json!(["organ_console"]));

    // Stop answers at once and leaves no session.
    let (code, v) = http(port, "POST", "/api/v1/live/stop", None);
    assert_eq!((code, &v["success"]), (200, &json!(true)));
    let (_, st) = http(port, "GET", "/api/v1/live/status", None);
    assert_eq!(st["active"], false);
    // Stopping again is harmless.
    let (code, _) = http(port, "POST", "/api/v1/live/stop", None);
    assert_eq!(code, 200);
    wait_for_session_event(port, since1, "ended", &id1);

    // A second conversation in the same run is not ended by the first's events.
    let (code, v) = http(
        port,
        "POST",
        "/api/v1/live/start",
        Some(&start_body("organcraft")),
    );
    assert_eq!(code, 202, "{v}");
    let id2 = v["session_id"].as_str().unwrap_or_default().to_owned();
    assert_ne!(id1, id2);
    let since2 = v["since"].as_u64().expect("since");
    assert!(since2 >= next, "the cursor never goes back");
    let seen = wait_for_session_event(port, since2, "started", &id2);
    assert!(
        !seen
            .iter()
            .any(|e| e["kind"] == "session" && e["data"]["event"] == "ended"),
        "the second session saw an end: {seen:?}"
    );
    let (_, st) = http(port, "GET", "/api/v1/live/status", None);
    assert_eq!(st["active"], true);
    assert_eq!(st["session_id"], id2.as_str());
    let (code, _) = http(port, "POST", "/api/v1/live/stop", None);
    assert_eq!(code, 200);
}

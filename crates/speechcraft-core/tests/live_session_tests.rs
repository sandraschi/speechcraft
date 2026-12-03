//! Session engine tests against a fake Gemini Live server (plain ws:// on
//! 127.0.0.1) and a fake app control port. No audio devices, no real key.

use serde_json::{json, Value};
use speechcraft_core::live::audio::AudioIo;
use speechcraft_core::live::proto::{AudioMode, LiveTool};
use speechcraft_core::live::relay::DENIED;
use speechcraft_core::live::session::{LiveStart, LiveUpdate, Manager, StartError};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

const WAIT: Duration = Duration::from_secs(10);

fn fixture(name: &str) -> String {
    let p = format!(
        "{}/tests/fixtures/live/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(p).expect("fixture")
}

#[derive(Default)]
struct Rec {
    plays: usize,
    flushes: usize,
    /// Microphone chunks waiting to be read; tests push into it.
    mic: VecDeque<Vec<i16>>,
}

/// Microphone chunks come from `Rec::mic` (empty by default); records play/flush.
struct NullAudio {
    rec: Arc<Mutex<Rec>>,
}

impl NullAudio {
    fn boxed() -> (Box<dyn AudioIo>, Arc<Mutex<Rec>>) {
        let rec = Arc::new(Mutex::new(Rec::default()));
        (
            Box::new(NullAudio {
                rec: Arc::clone(&rec),
            }),
            rec,
        )
    }
}

impl AudioIo for NullAudio {
    fn mic_chunk(&mut self) -> Option<Vec<i16>> {
        self.rec.lock().expect("rec").mic.pop_front()
    }
    fn play(&mut self, _pcm24k: &[i16]) {
        self.rec.lock().expect("rec").plays += 1;
    }
    fn flush(&mut self) {
        self.rec.lock().expect("rec").flushes += 1;
    }
    fn queued_ms(&self) -> u64 {
        0
    }
}

type Ws = WebSocket<TcpStream>;

/// Fake Live server: accepts `conns` WebSocket connections one after the
/// other and runs `handler(index, socket)` for each on the server thread.
fn fake_live<F>(conns: usize, handler: F) -> String
where
    F: Fn(usize, Ws) + Send + 'static,
{
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = l.local_addr().expect("addr").port();
    thread::spawn(move || {
        for i in 0..conns {
            let Ok((s, _)) = l.accept() else { return };
            let Ok(ws) = tungstenite::accept(s) else {
                return;
            };
            handler(i, ws);
        }
    });
    format!("ws://127.0.0.1:{port}")
}

fn read_json(ws: &mut Ws) -> Option<Value> {
    loop {
        match ws.read() {
            Ok(Message::Text(t)) => return serde_json::from_str(t.as_str()).ok(),
            Ok(Message::Binary(b)) => return serde_json::from_slice(&b).ok(),
            Ok(_) => continue,
            Err(_) => return None,
        }
    }
}

fn send(ws: &mut Ws, text: &str) {
    ws.send(Message::text(text.to_string())).expect("send");
}

/// Reads the setup frame, checks it, answers setupComplete; returns setup.
fn handshake(ws: &mut Ws) -> Value {
    let setup = read_json(ws).expect("setup frame");
    assert!(
        setup.get("setup").is_some(),
        "first frame must be setup: {setup}"
    );
    send(ws, &fixture("setup_complete"));
    setup
}

/// Keep reading until the client goes away.
fn drain(ws: &mut Ws) {
    while read_json(ws).is_some() {}
}

/// Fake control port answering every connection with `reply`; reports each
/// request line.
fn fake_port(reply: &'static str) -> (u16, mpsc::Receiver<String>) {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = l.local_addr().expect("addr").port();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        while let Ok((s, _)) = l.accept() {
            let mut r = BufReader::new(s.try_clone().expect("clone"));
            let mut line = String::new();
            let _ = r.read_line(&mut line);
            let _ = tx.send(line);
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
        },
        LiveTool {
            name: "midi_play".into(),
            command: "midi.play".into(),
            description: "play".into(),
            parameters: json!({"type": "object"}),
        },
    ]
}

fn req(app: &str, endpoint: String, port: u16, allowed: &[&str]) -> LiveStart {
    LiveStart {
        app: app.into(),
        system_instruction: "Du bist Johann Sebastian Bach.".into(),
        voice: None,
        model: None,
        tools: tools(),
        tool_port: port,
        allowed_tools: allowed.iter().map(|s| s.to_string()).collect(),
        audio_mode: AudioMode::Headphones,
        endpoint: Some(endpoint),
    }
}

fn wait_until(mut cond: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + WAIT;
    while Instant::now() < end {
        if cond() {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    false
}

fn has_event(m: &Manager, kind: &str, pred: impl Fn(&Value) -> bool) -> bool {
    m.events(0)
        .0
        .iter()
        .any(|e| e.kind == kind && pred(&e.data))
}

#[test]
fn sends_setup_then_audio_and_logs_transcripts() {
    let (tx, rx) = mpsc::channel::<Value>();
    let ep = fake_live(1, move |_, mut ws| {
        let setup = handshake(&mut ws);
        let _ = tx.send(setup);
        send(&mut ws, &fixture("audio_and_transcript"));
        while let Some(v) = read_json(&mut ws) {
            if v["realtimeInput"]["audio"].is_object() {
                let _ = tx.send(v);
            }
        }
    });
    let m = Manager::new();
    let (audio, rec) = NullAudio::boxed();
    m.start(req("organcraft", ep, 1, &["organ_console"]), audio)
        .expect("start");
    // The worker drops stale mic audio first; its first state event marks
    // that it is past that point, so this chunk is fresh.
    assert!(wait_until(|| has_event(&m, "state", |_| true)));
    rec.lock().expect("rec").mic.push_back(vec![0; 1600]);
    let setup = rx.recv_timeout(WAIT).expect("setup");
    assert_eq!(setup["setup"]["model"], "models/gemini-4-live");
    let audio_frame = rx.recv_timeout(WAIT).expect("audio frame");
    assert_eq!(
        audio_frame["realtimeInput"]["audio"]["mimeType"],
        "audio/pcm;rate=16000"
    );
    assert!(wait_until(|| rec.lock().expect("rec").plays >= 1));
    assert!(wait_until(|| has_event(&m, "transcript", |d| d["role"]
        == "model"
        && d["text"].as_str().is_some_and(|t| t.contains("Orgelbau")))));
    assert!(has_event(&m, "session", |d| d["event"] == "started"));
    assert_eq!(m.status()["active"], true);
    assert_eq!(m.status()["app"], "organcraft");
    m.stop();
    assert_eq!(m.status()["active"], false);
    assert!(has_event(&m, "session", |d| d["event"] == "ended"));
}

#[test]
fn tool_call_is_relayed_and_answered() {
    let (port, lines) = fake_port(r#"{"ok":true,"result":{"organ":"Pitea"}}"#);
    let (tx, rx) = mpsc::channel::<Value>();
    let ep = fake_live(1, move |_, mut ws| {
        handshake(&mut ws);
        send(&mut ws, &fixture("tool_call"));
        while let Some(v) = read_json(&mut ws) {
            if v.get("toolResponse").is_some() {
                let _ = tx.send(v);
            }
        }
    });
    let m = Manager::new();
    let (audio, _rec) = NullAudio::boxed();
    m.start(req("organcraft", ep, port, &["organ_console"]), audio)
        .expect("start");
    let line = lines.recv_timeout(WAIT).expect("control port request");
    let got: Value = serde_json::from_str(line.trim()).expect("json");
    assert_eq!(got, json!({"command": "organ.console", "params": {}}));
    let resp = rx.recv_timeout(WAIT).expect("toolResponse");
    let fr = &resp["toolResponse"]["functionResponses"][0];
    assert_eq!(fr["id"], "call_479184293083331438");
    assert_eq!(fr["name"], "organ_console");
    assert_eq!(fr["response"], json!({"result": {"organ": "Pitea"}}));
    assert!(wait_until(|| has_event(&m, "tool", |d| d["name"]
        == "organ_console"
        && d["command"] == "organ.console"
        && d["outcome"] == "done")));
    m.stop();
}

#[test]
fn mode_switch_denies_late_play_call() {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = l.local_addr().expect("addr").port();
    l.set_nonblocking(true).expect("nb");
    let (go_tx, go_rx) = mpsc::channel::<()>();
    let (tx, rx) = mpsc::channel::<Value>();
    let ep = fake_live(1, move |_, mut ws| {
        handshake(&mut ws);
        let _ = go_rx.recv_timeout(WAIT);
        let call = fixture("tool_call").replace("organ_console", "midi_play");
        send(&mut ws, &call);
        while let Some(v) = read_json(&mut ws) {
            if v.get("toolResponse").is_some() {
                let _ = tx.send(v);
            }
        }
    });
    let m = Manager::new();
    let (audio, _rec) = NullAudio::boxed();
    m.start(
        req("organcraft", ep, port, &["organ_console", "midi_play"]),
        audio,
    )
    .expect("start");
    m.update(LiveUpdate {
        allowed_tools: Some(vec!["organ_console".into()]),
        ..LiveUpdate::default()
    })
    .expect("update");
    go_tx.send(()).expect("go");
    let resp = rx.recv_timeout(WAIT).expect("toolResponse");
    let fr = &resp["toolResponse"]["functionResponses"][0];
    assert_eq!(fr["response"]["error"], DENIED);
    assert!(l.accept().is_err(), "control port must see no connection");
    assert!(wait_until(
        || has_event(&m, "tool", |d| d["outcome"] == "denied")
    ));
    assert_eq!(m.status()["allowed_tools"], json!(["organ_console"]));
    m.stop();
}

#[test]
fn interrupted_flushes_playback() {
    let ep = fake_live(1, move |_, mut ws| {
        handshake(&mut ws);
        send(&mut ws, &fixture("interrupted"));
        drain(&mut ws);
    });
    let m = Manager::new();
    let (audio, rec) = NullAudio::boxed();
    m.start(req("organcraft", ep, 1, &[]), audio)
        .expect("start");
    assert!(wait_until(|| rec.lock().expect("rec").flushes >= 1));
    m.stop();
}

#[test]
fn go_away_reconnects_with_resumption_handle() {
    let (tx, rx) = mpsc::channel::<Value>();
    let ep = fake_live(2, move |i, mut ws| {
        let setup = handshake(&mut ws);
        if i == 0 {
            let upd =
                fixture("resumption_update").replace("835098be-da9a-467c-bebc-c86065783d74", "H1");
            send(&mut ws, &upd);
            send(&mut ws, &fixture("go_away"));
            // Read what the client sent before closing: closing a socket with
            // unread data resets it, and the client would lose the frames above.
            let _ = ws
                .get_ref()
                .set_read_timeout(Some(Duration::from_millis(500)));
            drain(&mut ws);
            let _ = ws.close(None);
            let _ = ws.flush();
        } else {
            let _ = tx.send(setup);
            drain(&mut ws);
        }
    });
    let m = Manager::new();
    let (audio, _rec) = NullAudio::boxed();
    m.start(req("organcraft", ep, 1, &["organ_console"]), audio)
        .expect("start");
    let second = rx.recv_timeout(WAIT).expect("second setup");
    assert_eq!(second["setup"]["sessionResumption"]["handle"], "H1");
    assert!(wait_until(
        || has_event(&m, "session", |d| d["event"] == "resumed")
    ));
    let st = m.status();
    assert_eq!(st["active"], true);
    assert_eq!(st["allowed_tools"], json!(["organ_console"]));
    assert_eq!(st["audio_mode"], "headphones");
    m.stop();
}

#[test]
fn dead_control_port_ends_the_session() {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = l.local_addr().expect("addr").port();
    drop(l);
    let ep = fake_live(1, move |_, mut ws| {
        handshake(&mut ws);
        send(&mut ws, &fixture("tool_call"));
        drain(&mut ws);
    });
    let m = Manager::new();
    let (audio, _rec) = NullAudio::boxed();
    m.start(req("organcraft", ep, port, &["organ_console"]), audio)
        .expect("start");
    assert!(wait_until(|| m.status()["active"] == false));
    let (events, _) = m.events(0);
    let err = events.iter().position(|e| e.kind == "error");
    let ended = events
        .iter()
        .position(|e| e.kind == "session" && e.data["event"] == "ended");
    let (Some(err), Some(ended)) = (err, ended) else {
        panic!("missing error or ended event: {events:?}");
    };
    assert!(err < ended);
    assert_eq!(events[ended].data["reason"], "app_gone");
}

#[test]
fn second_start_is_busy_with_owner() {
    let ep = fake_live(1, move |_, mut ws| {
        handshake(&mut ws);
        drain(&mut ws);
    });
    let m = Manager::new();
    let (audio, _rec) = NullAudio::boxed();
    m.start(req("organcraft", ep.clone(), 1, &[]), audio)
        .expect("start");
    let (audio2, _rec2) = NullAudio::boxed();
    match m.start(req("other", ep, 1, &[]), audio2) {
        Err(StartError::Busy { owner }) => assert_eq!(owner, "organcraft"),
        other => panic!(
            "expected Busy, got {:?}",
            other.map_err(|e| format!("{e:?}"))
        ),
    }
    assert_eq!(m.status()["app"], "organcraft");
    assert_eq!(m.status()["active"], true);
    m.stop();
}

#[test]
fn stale_mic_audio_is_dropped_after_connect_and_reconnect() {
    use base64::Engine;
    let b64 = |v: i16| {
        base64::engine::general_purpose::STANDARD.encode(vec![v.to_le_bytes(); 1600].concat())
    };
    let (fresh1, fresh2) = (b64(2), b64(3));
    let (tx, rx) = mpsc::channel::<String>();
    let ep = fake_live(2, move |i, mut ws| {
        if i == 1 {
            // Slow setup: the client sits in reconnect while mic audio piles up.
            thread::sleep(Duration::from_millis(400));
        }
        handshake(&mut ws);
        let mut away = i != 0;
        while let Some(v) = read_json(&mut ws) {
            if let Some(d) = v["realtimeInput"]["audio"]["data"].as_str() {
                let _ = tx.send(d.to_string());
                if !away {
                    // After the first frame: end the connection with goAway.
                    away = true;
                    send(&mut ws, &fixture("go_away"));
                    let _ = ws
                        .get_ref()
                        .set_read_timeout(Some(Duration::from_millis(500)));
                }
            }
        }
        if i == 0 {
            let _ = ws.close(None);
            let _ = ws.flush();
        }
    });
    let m = Manager::new();
    let (audio, rec) = NullAudio::boxed();
    // Audio that piled up before the session was ready (e.g. his own voice).
    rec.lock().expect("rec").mic.push_back(vec![1; 1600]);
    rec.lock().expect("rec").mic.push_back(vec![1; 1600]);
    m.start(req("organcraft", ep, 1, &[]), audio)
        .expect("start");
    assert!(wait_until(|| has_event(&m, "state", |_| true)));
    rec.lock().expect("rec").mic.push_back(vec![2; 1600]);
    let first = rx.recv_timeout(WAIT).expect("first audio frame");
    assert!(first == fresh1, "stale chunk was sent after connect");
    // The goAway makes the worker reconnect; chunks queued meanwhile are stale.
    assert!(wait_until(
        || has_event(&m, "state", |d| d["state"] == "reconnecting")
    ));
    rec.lock().expect("rec").mic.push_back(vec![1; 1600]);
    assert!(wait_until(
        || has_event(&m, "session", |d| d["event"] == "resumed")
    ));
    rec.lock().expect("rec").mic.push_back(vec![3; 1600]);
    let second = rx.recv_timeout(WAIT).expect("audio after reconnect");
    assert!(second == fresh2, "stale chunk was sent after reconnect");
    m.stop();
}

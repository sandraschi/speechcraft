//! Session engine tests against a fake Gemini Live server (plain ws:// on
//! 127.0.0.1) and a fake app control port. No audio devices, no real key.

use serde_json::{json, Value};
use speechcraft_core::live::audio::AudioFailure;
use speechcraft_core::live::audio::AudioIo;
use speechcraft_core::live::proto::{AudioMode, LiveProvider, LiveTool};
use speechcraft_core::live::relay::DENIED;
use speechcraft_core::live::session::{LiveStart, LiveUpdate, Manager, OpenedAudio, StartError};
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
    /// A device failure the fake reports (tests inject it).
    failure: Option<AudioFailure>,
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
    fn failed(&self) -> Option<AudioFailure> {
        self.rec.lock().expect("rec").failure.clone()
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
        provider: LiveProvider::Gemini,
        input_device: None,
        thinking_level: None,
        translation: None,
        endpoint: Some(endpoint),
        lease: None,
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

#[test]
fn started_and_ended_events_carry_the_session_id() {
    let ep = fake_live(1, move |_, mut ws| {
        handshake(&mut ws);
        drain(&mut ws);
    });
    let m = Manager::new();
    let (audio, _rec) = NullAudio::boxed();
    let id = m
        .start(req("organcraft", ep, 1, &[]), audio)
        .expect("start");
    assert!(has_event(&m, "session", |d| d["event"] == "started"
        && d["session_id"] == id.as_str()));
    m.stop();
    assert!(has_event(&m, "session", |d| d["event"] == "ended"
        && d["session_id"] == id.as_str()));
}

#[test]
fn a_new_reservation_hides_the_previous_sessions_events() {
    let ep = fake_live(2, move |_, mut ws| {
        handshake(&mut ws);
        drain(&mut ws);
    });
    let m = Manager::new();
    let (audio, _rec) = NullAudio::boxed();
    m.start(req("organcraft", ep.clone(), 1, &[]), audio)
        .expect("start");
    m.stop();
    let (_, first_next) = m.events(0);
    let r = m.reserve(req("organcraft", ep, 1, &[])).expect("reserve");
    assert!(r.since >= first_next, "since must not go back");
    assert!(
        m.events(0).0.is_empty(),
        "the old session's events must be gone"
    );
    assert_eq!(m.status()["active"], true);
    assert_eq!(m.status()["connecting"], true);
    let id = r.session_id.clone();
    let since = r.since;
    let (audio, _rec) = NullAudio::boxed();
    m.launch(
        r,
        Ok(OpenedAudio {
            io: audio,
            input_device: Some("Mic X".into()),
        }),
    )
    .expect("launch");
    let (events, _) = m.events(since);
    assert!(
        events.iter().all(|e| e.seq > since),
        "cursor from the reply skips nothing old"
    );
    assert!(
        !events
            .iter()
            .any(|e| e.kind == "session" && e.data["event"] == "ended"),
        "the second session must not see an end: {events:?}"
    );
    assert!(events.iter().any(|e| e.kind == "session"
        && e.data["event"] == "started"
        && e.data["session_id"] == id.as_str()
        && e.data["input_device"] == "Mic X"));
    assert_eq!(m.status()["input_device"], "Mic X");
    assert_eq!(m.status()["connecting"], false);
    m.stop();
}

#[test]
fn audio_failure_logs_error_and_end_and_frees_the_slot() {
    let m = Manager::new();
    let r = m
        .reserve(req("organcraft", "ws://127.0.0.1:1".into(), 1, &[]))
        .expect("reserve");
    let since = r.since;
    let e = m
        .launch(
            r,
            Err(AudioFailure {
                reason: "mic",
                message: "Mikrofon X \u{f6}ffnet nicht".into(),
            }),
        )
        .expect_err("must fail");
    assert!(matches!(e, StartError::Audio(_)), "{e:?}");
    let (events, _) = m.events(since);
    let err = events.iter().position(|e| e.kind == "error");
    let ended = events
        .iter()
        .position(|e| e.kind == "session" && e.data["event"] == "ended");
    let (Some(err), Some(ended)) = (err, ended) else {
        panic!("missing error or ended: {events:?}");
    };
    assert!(err < ended);
    assert_eq!(events[ended].data["reason"], "mic");
    assert_eq!(m.status()["active"], false);
}

#[test]
fn stop_while_connecting_ends_without_starting() {
    let m = Manager::new();
    let r = m
        .reserve(req("organcraft", "ws://127.0.0.1:1".into(), 1, &[]))
        .expect("reserve");
    m.request_stop();
    let (audio, _rec) = NullAudio::boxed();
    let e = m
        .launch(
            r,
            Ok(OpenedAudio {
                io: audio,
                input_device: None,
            }),
        )
        .expect_err("stopped");
    assert!(matches!(e, StartError::Stopped), "{e:?}");
    assert!(has_event(&m, "session", |d| d["event"] == "ended"
        && d["reason"] == "stopped"));
    assert_eq!(m.status()["active"], false);
}

#[test]
fn no_poll_within_the_lease_ends_the_session() {
    let ep = fake_live(1, move |_, mut ws| {
        handshake(&mut ws);
        drain(&mut ws);
    });
    let m = Manager::new();
    let (audio, _rec) = NullAudio::boxed();
    let mut r = req("organcraft", ep, 1, &[]);
    r.lease = Some(Duration::from_millis(300));
    m.start(r, audio).expect("start");
    assert!(wait_until(|| m.status()["active"] == false));
    assert!(has_event(&m, "session", |d| d["event"] == "ended"
        && d["reason"] == "app_gone"));
    assert!(has_event(&m, "error", |_| true));
}

#[test]
fn polling_keeps_the_lease_alive() {
    let ep = fake_live(1, move |_, mut ws| {
        handshake(&mut ws);
        drain(&mut ws);
    });
    let m = Manager::new();
    let (audio, _rec) = NullAudio::boxed();
    let mut r = req("organcraft", ep, 1, &[]);
    r.lease = Some(Duration::from_millis(300));
    m.start(r, audio).expect("start");
    let end = Instant::now() + Duration::from_millis(1200);
    while Instant::now() < end {
        m.touch();
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(m.status()["active"], true, "a polled session must live on");
    m.stop();
}

#[test]
fn speaker_mode_sends_audio_stream_end_when_the_gate_closes() {
    let (tx, rx) = mpsc::channel::<Value>();
    let ep = fake_live(1, move |_, mut ws| {
        handshake(&mut ws);
        while let Some(v) = read_json(&mut ws) {
            if v["realtimeInput"]["audioStreamEnd"] == true {
                let _ = tx.send(v);
            }
        }
    });
    let m = Manager::new();
    let (audio, _rec) = NullAudio::boxed();
    let mut r = req("organcraft", ep, 1, &[]);
    r.audio_mode = AudioMode::Speaker;
    m.start(r, audio).expect("start");
    // Talk held while the organ sounds: the gate stays open.
    m.talk(true);
    m.gate(true);
    assert!(wait_until(|| has_event(&m, "state", |_| true)));
    thread::sleep(Duration::from_millis(100));
    assert!(
        rx.try_recv().is_err(),
        "no stream end while the talk key is held"
    );
    // Releasing the key closes the gate (organ still sounding).
    m.talk(false);
    rx.recv_timeout(WAIT).expect("audioStreamEnd after release");
    thread::sleep(Duration::from_millis(200));
    assert!(rx.try_recv().is_err(), "audioStreamEnd is sent once");
    m.stop();
}

#[test]
fn headphones_mode_never_sends_audio_stream_end() {
    let (tx, rx) = mpsc::channel::<Value>();
    let ep = fake_live(1, move |_, mut ws| {
        handshake(&mut ws);
        while let Some(v) = read_json(&mut ws) {
            if v["realtimeInput"]["audioStreamEnd"] == true {
                let _ = tx.send(v);
            }
        }
    });
    let m = Manager::new();
    let (audio, _rec) = NullAudio::boxed();
    m.start(req("organcraft", ep, 1, &[]), audio)
        .expect("start");
    m.talk(true);
    m.gate(true);
    assert!(wait_until(|| has_event(&m, "state", |_| true)));
    m.talk(false);
    assert!(rx.recv_timeout(Duration::from_millis(400)).is_err());
    m.stop();
}

#[test]
fn talk_key_drops_the_rest_of_his_turn_until_it_ends() {
    let (go_tx, go_rx) = mpsc::channel::<u8>();
    let ep = fake_live(1, move |_, mut ws| {
        handshake(&mut ws);
        send(&mut ws, &fixture("audio_and_transcript"));
        if go_rx.recv_timeout(WAIT).is_err() {
            return;
        }
        // His turn goes on after she pressed the talk key.
        send(&mut ws, &fixture("audio_and_transcript"));
        if go_rx.recv_timeout(WAIT).is_err() {
            return;
        }
        send(&mut ws, &fixture("turn_complete"));
        send(&mut ws, &fixture("audio_and_transcript"));
        drain(&mut ws);
    });
    let m = Manager::new();
    let (audio, rec) = NullAudio::boxed();
    let mut r = req("organcraft", ep, 1, &[]);
    r.audio_mode = AudioMode::Speaker;
    m.start(r, audio).expect("start");
    assert!(wait_until(|| rec.lock().expect("rec").plays >= 1));
    m.talk(true);
    assert!(wait_until(|| rec.lock().expect("rec").flushes >= 1));
    let pieces = |m: &Manager| {
        m.events(0)
            .0
            .iter()
            .filter(|e| e.kind == "transcript" && e.data["final"] == false)
            .count()
    };
    go_tx.send(1).expect("go");
    assert!(wait_until(|| pieces(&m) >= 2));
    assert_eq!(
        rec.lock().expect("rec").plays,
        1,
        "his audio after the barge-in must not play"
    );
    go_tx.send(2).expect("go");
    assert!(wait_until(|| rec.lock().expect("rec").plays >= 2));
    m.stop();
}

/// Server side of a goAway: send it, read what the client still sends, close.
fn go_away_and_close(ws: &mut Ws) {
    send(ws, &fixture("go_away"));
    let _ = ws
        .get_ref()
        .set_read_timeout(Some(Duration::from_millis(500)));
    drain(ws);
    let _ = ws.close(None);
    let _ = ws.flush();
}

#[test]
fn a_reconnect_ends_the_barge_in_so_his_next_answer_plays() {
    let (go_tx, go_rx) = mpsc::channel::<()>();
    let ep = fake_live(2, move |i, mut ws| {
        handshake(&mut ws);
        if i == 0 {
            send(&mut ws, &fixture("audio_and_transcript"));
            if go_rx.recv_timeout(WAIT).is_err() {
                return;
            }
            go_away_and_close(&mut ws);
        } else {
            if go_rx.recv_timeout(WAIT).is_err() {
                return;
            }
            send(&mut ws, &fixture("audio_and_transcript"));
            drain(&mut ws);
        }
    });
    let m = Manager::new();
    let (audio, rec) = NullAudio::boxed();
    m.start(req("organcraft", ep, 1, &[]), audio)
        .expect("start");
    assert!(wait_until(|| rec.lock().expect("rec").plays >= 1));
    // She cuts into his turn; then the connection is replaced mid-turn.
    m.talk(true);
    assert!(wait_until(|| rec.lock().expect("rec").flushes >= 1));
    m.talk(false);
    go_tx.send(()).expect("go");
    assert!(wait_until(
        || has_event(&m, "session", |d| d["event"] == "resumed")
    ));
    let before = rec.lock().expect("rec").plays;
    go_tx.send(()).expect("go");
    assert!(
        wait_until(|| rec.lock().expect("rec").plays > before),
        "his first answer after the reconnect must play"
    );
    m.stop();
}

#[test]
fn endless_reconnects_end_the_session_as_connection_lost() {
    // Every connection completes setup and is closed at once.
    let ep = fake_live(30, move |_, mut ws| {
        handshake(&mut ws);
        let _ = ws.close(None);
        let _ = ws.flush();
    });
    let m = Manager::new();
    let (audio, _rec) = NullAudio::boxed();
    m.start(req("organcraft", ep, 1, &[]), audio)
        .expect("start");
    assert!(wait_until(|| m.status()["active"] == false));
    let (events, _) = m.events(0);
    let resumed = events
        .iter()
        .filter(|e| e.kind == "session" && e.data["event"] == "resumed")
        .count();
    assert!(
        (1..=5).contains(&resumed),
        "at most 5 reconnects, got {resumed}"
    );
    let err = events.iter().position(|e| e.kind == "error");
    let ended = events
        .iter()
        .position(|e| e.kind == "session" && e.data["event"] == "ended");
    let (Some(err), Some(ended)) = (err, ended) else {
        panic!("missing error or ended: {events:?}");
    };
    assert!(err < ended);
    assert_eq!(events[ended].data["reason"], "connection_lost");
}

#[test]
fn a_lost_device_ends_the_session_with_its_reason() {
    for (reason, message) in [
        ("mic", "Mikrofon getrennt"),
        ("speaker", "Lautsprecher getrennt"),
    ] {
        let ep = fake_live(1, move |_, mut ws| {
            handshake(&mut ws);
            drain(&mut ws);
        });
        let m = Manager::new();
        let (audio, rec) = NullAudio::boxed();
        m.start(req("organcraft", ep, 1, &[]), audio)
            .expect("start");
        assert!(wait_until(|| has_event(&m, "state", |_| true)));
        rec.lock().expect("rec").failure = Some(AudioFailure {
            reason,
            message: message.into(),
        });
        assert!(wait_until(|| m.status()["active"] == false), "{reason}");
        let (events, _) = m.events(0);
        let err = events
            .iter()
            .position(|e| e.kind == "error" && e.data["message"] == message);
        let ended = events
            .iter()
            .position(|e| e.kind == "session" && e.data["event"] == "ended");
        let (Some(err), Some(ended)) = (err, ended) else {
            panic!("missing error or ended: {events:?}");
        };
        assert!(err < ended);
        assert_eq!(events[ended].data["reason"], reason);
    }
}

#[test]
fn a_tool_answer_that_outlives_its_connection_is_reported_lost() {
    // The app answers only after the connection was replaced.
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = l.local_addr().expect("addr").port();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    thread::spawn(move || {
        if let Ok((s, _)) = l.accept() {
            let mut r = BufReader::new(s.try_clone().expect("clone"));
            let mut line = String::new();
            let _ = r.read_line(&mut line);
            let _ = release_rx.recv_timeout(WAIT);
            let mut s = s;
            let _ = s.write_all(b"{\"ok\":true,\"result\":1}\n");
            thread::sleep(Duration::from_millis(500));
        }
    });
    let (resp_tx, resp_rx) = mpsc::channel::<Value>();
    let ep = fake_live(2, move |i, mut ws| {
        handshake(&mut ws);
        if i == 0 {
            send(&mut ws, &fixture("tool_call"));
            go_away_and_close(&mut ws);
        } else {
            while let Some(v) = read_json(&mut ws) {
                if v.get("toolResponse").is_some() {
                    let _ = resp_tx.send(v);
                }
            }
        }
    });
    let m = Manager::new();
    let (audio, _rec) = NullAudio::boxed();
    m.start(req("organcraft", ep, port, &["organ_console"]), audio)
        .expect("start");
    assert!(wait_until(
        || has_event(&m, "session", |d| d["event"] == "resumed")
    ));
    release_tx.send(()).expect("release");
    assert!(wait_until(|| has_event(&m, "error", |d| d["message"]
        .as_str()
        .is_some_and(|s| s.contains("Werkzeug organ_console")))));
    assert!(
        resp_rx.recv_timeout(Duration::from_millis(300)).is_err(),
        "the new connection never issued that call"
    );
    assert_eq!(m.status()["active"], true);
    m.stop();
}

#[test]
fn video_frame_and_context_update_reach_live_socket() {
    let (vid_tx, vid_rx) = mpsc::channel::<Value>();
    let (ctx_tx, ctx_rx) = mpsc::channel::<Value>();
    let ep = fake_live(1, move |_, mut ws| {
        handshake(&mut ws);
        while let Some(v) = read_json(&mut ws) {
            if v["realtimeInput"].get("video").is_some() {
                let _ = vid_tx.send(v);
            } else if v.get("clientContent").is_some() {
                let _ = ctx_tx.send(v);
            }
        }
    });
    let m = Manager::new();
    let (audio, _rec) = NullAudio::boxed();
    m.start(req("speechcraft-studio", ep, 1, &[]), audio)
        .expect("start");
    m.send_video_frame(vec![0xFF, 0xD8, 0xFF]).expect("video");
    m.send_context_update(speechcraft_core::live::session::LiveContextUpdate {
        text: "focus on the choir organ".into(),
        role: "user".into(),
        turn_complete: false,
    })
    .expect("context");

    let vid = vid_rx.recv_timeout(WAIT).expect("video frame sent");
    assert_eq!(vid["realtimeInput"]["video"]["mimeType"], "image/jpeg");
    assert_eq!(vid["realtimeInput"]["video"]["data"], "/9j/");

    let ctx = ctx_rx.recv_timeout(WAIT).expect("context update sent");
    assert_eq!(ctx["clientContent"]["turns"][0]["role"], "user");
    assert_eq!(
        ctx["clientContent"]["turns"][0]["parts"][0]["text"],
        "focus on the choir organ"
    );
    assert_eq!(ctx["clientContent"]["turnComplete"], false);
    m.stop();
}

/// Real Google Gemini 4 Live round-trip verifying `thinkingLevel`,
/// `clientContent` silent context injection, `realtimeInput.video` JPEG frame,
/// and `realtimeInput.text` -> real output transcript. Run manually with:
/// `cargo test -p speechcraft-core --test live_session_tests live_google_ -- --ignored --nocapture`
#[test]
#[ignore]
fn live_google_thinking_context_video_roundtrip() {
    use speechcraft_core::live::proto::ThinkingLevel;
    use speechcraft_core::live::session::LiveContextUpdate;

    // Tiny valid 1x1 JPEG
    let tiny_jpeg: Vec<u8> = vec![
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x01, 0x00,
        0x48, 0x00, 0x48, 0x00, 0x00, 0xFF, 0xDB, 0x00, 0x43, 0x00, 0x03, 0x02, 0x02, 0x03, 0x02,
        0x02, 0x03, 0x03, 0x03, 0x03, 0x04, 0x03, 0x03, 0x04, 0x05, 0x08, 0x05, 0x05, 0x04, 0x04,
        0x05, 0x0A, 0x07, 0x07, 0x06, 0x08, 0x0C, 0x0A, 0x0C, 0x0C, 0x0B, 0x0A, 0x0B, 0x0B, 0x0D,
        0x0E, 0x12, 0x10, 0x0D, 0x0E, 0x11, 0x0E, 0x0B, 0x0B, 0x10, 0x16, 0x10, 0x11, 0x13, 0x14,
        0x15, 0x15, 0x15, 0x0C, 0x0F, 0x17, 0x18, 0x16, 0x14, 0x18, 0x12, 0x14, 0x15, 0x14, 0xFF,
        0xC0, 0x00, 0x0B, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11, 0x00, 0xFF, 0xC4, 0x00,
        0x14, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x09, 0xFF, 0xC4, 0x00, 0x14, 0x10, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xDA, 0x00, 0x08,
        0x01, 0x01, 0x00, 0x00, 0x3F, 0x00, 0xD2, 0xCF, 0x20, 0xFF, 0xD9,
    ];

    let start = LiveStart {
        app: "live-verify".into(),
        system_instruction: "Reply in at most 8 English words.".into(),
        voice: None,
        model: None, // gemini-4-live
        tools: Vec::new(),
        tool_port: 0,
        allowed_tools: Vec::new(),
        audio_mode: AudioMode::Headphones,
        provider: LiveProvider::Gemini,
        input_device: None,
        thinking_level: Some(ThinkingLevel::Low),
        translation: None,
        endpoint: None,
        lease: None,
    };
    let m = Manager::new();
    let (audio, rec) = NullAudio::boxed();
    let id = m
        .start(start, audio)
        .expect("connect to gemini-4-live with thinkingLevel=LOW");
    eprintln!("[live-verify] connected: {id}");

    m.send_context_update(LiveContextUpdate {
        text: "The project name is VIENNA42.".into(),
        role: "user".into(),
        turn_complete: false,
    })
    .expect("send clientContent");
    m.send_video_frame(tiny_jpeg).expect("send video frame");
    m.update(LiveUpdate {
        note: Some("What is the project name?".into()),
        ..Default::default()
    })
    .expect("send realtime text");

    let deadline = Instant::now() + Duration::from_secs(15);
    let mut got_final = false;
    let mut seq = 0;
    while Instant::now() < deadline && !got_final {
        let (evs, next) = m.events(seq);
        seq = next;
        for e in evs {
            eprintln!("[live-verify] {} {}", e.kind, e.data);
            if e.kind == "transcript" && e.data["role"] == "model" && e.data["final"] == true {
                got_final = true;
            }
            if e.kind == "error" {
                panic!("live error: {}", e.data);
            }
        }
        thread::sleep(Duration::from_millis(100));
    }
    let plays = rec.lock().expect("rec").plays;
    m.stop();
    assert!(
        got_final,
        "expected final model transcript from gemini-4-live"
    );
    assert!(
        plays > 0,
        "expected 24kHz PCM audio chunks from gemini-4-live"
    );
}

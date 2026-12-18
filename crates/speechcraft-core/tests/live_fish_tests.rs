//! Fish Audio Realtime1-Mini (OpenAI Realtime GA protocol) tests: builders,
//! parser, and a full session against a fake ws server on 127.0.0.1. No
//! network, no key, no audio devices.

use base64::Engine;
use serde_json::{json, Value};
use speechcraft_core::live::audio::AudioIo;
use speechcraft_core::live::proto::{
    AudioMode, LiveConfig, LiveProvider, LiveTool, ServerEvent, ToolCall,
};
use speechcraft_core::live::proto_openai::{
    audio_message, context_update_message, is_voice_id, parse_server, session_update_message,
    text_message, tool_response_message,
};
use speechcraft_core::live::session::{LiveStart, Manager, StartError};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

const WAIT: Duration = Duration::from_secs(10);
const VOICE: &str = "2321552f1b0d4120b89e59a108bfa9d7";

fn cfg() -> LiveConfig {
    LiveConfig {
        app: "organcraft".into(),
        model: "realtime-1-mini".into(),
        voice: VOICE.into(),
        system_instruction: "Du bist Johann Sebastian Bach.".into(),
        tools: tools(),
        thinking_level: None,
        translation: None,
    }
}

fn tools() -> Vec<LiveTool> {
    vec![LiveTool {
        name: "organ_console".into(),
        command: "organ.console".into(),
        description: "console".into(),
        parameters: json!({"type": "object"}),
        non_blocking: false,
    }]
}

#[test]
fn session_update_carries_instructions_tools_and_pcm_formats() {
    let v = session_update_message(&cfg(), Some(VOICE));
    assert_eq!(v["type"], "session.update");
    let s = &v["session"];
    assert_eq!(s["type"], "realtime");
    assert_eq!(s["instructions"], "Du bist Johann Sebastian Bach.");
    assert_eq!(s["audio"]["input"]["format"]["type"], "audio/pcm");
    assert_eq!(s["audio"]["input"]["format"]["rate"], 16_000);
    assert_eq!(s["audio"]["output"]["format"]["rate"], 24_000);
    assert_eq!(s["audio"]["output"]["voice"], VOICE);
    assert_eq!(
        s["audio"]["input"]["turn_detection"]["type"],
        "semantic_vad"
    );
    assert!(s["audio"]["input"]["transcription"].is_object());
    assert_eq!(s["tools"][0]["type"], "function");
    assert_eq!(s["tools"][0]["name"], "organ_console");
}

#[test]
fn a_gemini_voice_name_is_not_sent_to_fish() {
    for bad in ["Algenib", "", "alloy", "2321552f1b0d4120b89e59a108bfa9dX"] {
        let v = session_update_message(&cfg(), Some(bad));
        assert!(
            v["session"]["audio"]["output"].get("voice").is_none(),
            "{bad}: {v}"
        );
    }
    assert!(is_voice_id(VOICE));
}

#[test]
fn builders_match_the_openai_realtime_protocol() {
    let a = audio_message(&[1, -2, 3]);
    assert_eq!(a["type"], "input_audio_buffer.append");
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(a["audio"].as_str().expect("audio"))
        .expect("base64");
    assert_eq!(bytes, vec![1, 0, 0xfe, 0xff, 3, 0]);

    let t = text_message("focus on the choir organ");
    assert_eq!(t["type"], "conversation.item.create");
    assert_eq!(t["item"]["type"], "message");
    assert_eq!(t["item"]["role"], "user");
    assert_eq!(t["item"]["content"][0]["type"], "input_text");

    let c = context_update_message("model", "we are in Pitea", false);
    assert_eq!(c["item"]["role"], "assistant");
    assert_eq!(c["item"]["content"][0]["type"], "output_text");

    let tr = tool_response_message("call_1", &json!({"result": {"organ": "Pitea"}}));
    assert_eq!(tr["type"], "conversation.item.create");
    assert_eq!(tr["item"]["type"], "function_call_output");
    assert_eq!(tr["item"]["call_id"], "call_1");
    let output: Value =
        serde_json::from_str(tr["item"]["output"].as_str().expect("output")).expect("json");
    assert_eq!(output["result"]["organ"], "Pitea");
}

#[test]
fn parses_the_openai_realtime_events() {
    let b64 = base64::engine::general_purpose::STANDARD.encode([1u8, 0, 2, 0, 255, 255]);
    let ev =
        parse_server(&json!({"type": "response.output_audio.delta", "delta": b64}).to_string());
    assert_eq!(ev, vec![ServerEvent::Audio(vec![1, 2, -1])]);

    let ev = parse_server(
        &json!({"type": "response.output_audio_transcript.delta", "delta": "Hallo"}).to_string(),
    );
    assert_eq!(ev, vec![ServerEvent::OutputTranscript("Hallo".into())]);

    let ev = parse_server(
        &json!({"type": "conversation.item.input_audio_transcription.completed",
                "transcript": "Wo ist die Orgel?"})
        .to_string(),
    );
    assert_eq!(
        ev,
        vec![ServerEvent::InputTranscript("Wo ist die Orgel?".into())]
    );

    let ev = parse_server(&json!({"type": "input_audio_buffer.speech_started"}).to_string());
    assert_eq!(ev, vec![ServerEvent::Interrupted]);

    let ev = parse_server(
        &json!({"type": "response.function_call_arguments.done",
                "call_id": "call_1", "name": "organ_console", "arguments": "{\"q\":1}"})
        .to_string(),
    );
    assert_eq!(
        ev,
        vec![ServerEvent::ToolCalls(vec![ToolCall {
            id: "call_1".into(),
            name: "organ_console".into(),
            args: json!({"q": 1}),
        }])]
    );

    let ev = parse_server(
        &json!({"type": "response.done", "response": {"status": "completed"}}).to_string(),
    );
    assert_eq!(ev, vec![ServerEvent::TurnComplete]);

    let ev = parse_server(
        &json!({"type": "error", "error": {"code": "no_free_session", "message": "busy"}})
            .to_string(),
    );
    assert!(matches!(&ev[..], [ServerEvent::Error(m)] if m.contains("no_free_session")));

    let ev = parse_server(&json!({"type": "session.created"}).to_string());
    assert_eq!(ev, vec![ServerEvent::SetupComplete]);

    assert!(parse_server("not json").is_empty());
}

#[derive(Default)]
struct Rec {
    plays: usize,
    mic: VecDeque<Vec<i16>>,
}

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
    fn flush(&mut self) {}
    fn queued_ms(&self) -> u64 {
        0
    }
}

type Ws = WebSocket<TcpStream>;

fn fake_fish<F>(conns: usize, handler: F) -> String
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

fn send(ws: &mut Ws, v: &Value) {
    ws.send(Message::text(v.to_string())).expect("send");
}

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

fn fish_req(endpoint: String, port: u16) -> LiveStart {
    LiveStart {
        app: "organcraft".into(),
        system_instruction: "Du bist Johann Sebastian Bach.".into(),
        voice: Some(VOICE.into()),
        model: None,
        tools: tools(),
        tool_port: port,
        allowed_tools: vec!["organ_console".into()],
        audio_mode: AudioMode::Headphones,
        provider: LiveProvider::Fish,
        input_device: None,
        thinking_level: None,
        translation: None,
        endpoint: Some(endpoint),
        lease: None,
    }
}

#[test]
fn fish_session_streams_audio_relays_tools_and_logs_transcripts() {
    let (port, lines) = fake_port(r#"{"ok":true,"result":{"organ":"Pitea"}}"#);
    let (tx_update, rx_update) = mpsc::channel::<Value>();
    let (tx_audio, rx_audio) = mpsc::channel::<Value>();
    let (tx_tool, rx_tool) = mpsc::channel::<Value>();
    let ep = fake_fish(1, move |_, mut ws| {
        send(
            &mut ws,
            &json!({"type": "session.created", "session": {"type": "realtime"}}),
        );
        let update = read_json(&mut ws).expect("session.update");
        let _ = tx_update.send(update);
        send(
            &mut ws,
            &json!({"type": "session.updated", "session": {"type": "realtime"}}),
        );
        send(
            &mut ws,
            &json!({"type": "response.output_audio_transcript.delta", "delta": "Pitea ist"}),
        );
        let pcm: Vec<u8> = 1000i16
            .to_le_bytes()
            .into_iter()
            .chain((-1000i16).to_le_bytes())
            .collect();
        let b64 = base64::engine::general_purpose::STANDARD.encode(pcm);
        send(
            &mut ws,
            &json!({"type": "response.output_audio.delta", "delta": b64}),
        );
        send(
            &mut ws,
            &json!({"type": "response.function_call_arguments.done",
                    "call_id": "call_1", "name": "organ_console", "arguments": "{\"q\":1}"}),
        );
        send(
            &mut ws,
            &json!({"type": "input_audio_buffer.speech_started"}),
        );
        send(
            &mut ws,
            &json!({"type": "response.done", "response": {"status": "completed"}}),
        );
        while let Some(v) = read_json(&mut ws) {
            match v["type"].as_str() {
                Some("input_audio_buffer.append") => {
                    let _ = tx_audio.send(v);
                }
                Some("conversation.item.create") if v["item"]["type"] == "function_call_output" => {
                    let _ = tx_tool.send(v);
                }
                _ => {}
            }
        }
    });
    let m = Manager::new();
    let (audio, rec) = NullAudio::boxed();
    m.start(fish_req(ep, port), audio).expect("start");

    let update = rx_update.recv_timeout(WAIT).expect("session.update");
    assert_eq!(update["type"], "session.update");
    assert_eq!(
        update["session"]["instructions"],
        "Du bist Johann Sebastian Bach."
    );
    assert_eq!(
        update["session"]["audio"]["input"]["format"]["rate"],
        16_000
    );
    assert_eq!(
        update["session"]["audio"]["output"]["format"]["rate"],
        24_000
    );
    assert_eq!(update["session"]["audio"]["output"]["voice"], VOICE);
    assert_eq!(update["session"]["tools"][0]["name"], "organ_console");
    assert_eq!(update["session"]["tools"][0]["type"], "function");

    // Past the stale-audio drop, so this chunk is fresh.
    assert!(wait_until(|| has_event(&m, "state", |_| true)));
    rec.lock().expect("rec").mic.push_back(vec![0; 1600]);
    let frame = rx_audio.recv_timeout(WAIT).expect("appended audio");
    assert_eq!(frame["type"], "input_audio_buffer.append");
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(frame["audio"].as_str().expect("audio"))
        .expect("base64");
    assert_eq!(bytes.len(), 3200, "1600 i16 samples");

    let tool = rx_tool.recv_timeout(WAIT).expect("tool result");
    assert_eq!(tool["item"]["call_id"], "call_1");
    let output: Value =
        serde_json::from_str(tool["item"]["output"].as_str().expect("output")).expect("json");
    assert_eq!(output["result"]["organ"], "Pitea");
    let line = lines.recv_timeout(WAIT).expect("relay line");
    assert!(line.contains("organ.console"), "{line}");

    assert!(wait_until(|| rec.lock().expect("rec").plays >= 1));
    assert!(wait_until(|| has_event(&m, "transcript", |d| d["role"]
        == "model"
        && d["text"].as_str().is_some_and(|t| t.contains("Pitea")))));
    assert!(has_event(&m, "session", |d| d["event"] == "started"
        && d["provider"] == "fish"));
    assert_eq!(m.status()["provider"], "fish");
    assert_eq!(m.status()["active"], true);

    m.stop();
    assert_eq!(m.status()["active"], false);
    assert!(has_event(&m, "session", |d| d["event"] == "ended"));
}

#[test]
fn fish_handshake_error_fails_the_start() {
    let ep = fake_fish(1, |_, mut ws| {
        send(
            &mut ws,
            &json!({"type": "error",
                    "error": {"code": "no_free_session", "message": "every session busy"}}),
        );
    });
    let m = Manager::new();
    let (audio, _) = NullAudio::boxed();
    let r = m.start(fish_req(ep, 1), audio);
    assert!(
        matches!(&r, Err(StartError::Connect(msg)) if msg.contains("no_free_session")),
        "{r:?}"
    );
    assert_eq!(m.status()["active"], false);
    assert!(has_event(&m, "error", |d| d["message"]
        .as_str()
        .is_some_and(|t| t.contains("no_free_session"))));
}

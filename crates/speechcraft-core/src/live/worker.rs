//! The session worker: owns the Live WebSocket and the audio device, and
//! runs the send/receive loop for one session.

use super::audio::AudioIo;
use super::gate::Gate;
use super::proto::{
    audio_message, audio_stream_end_message, context_update_message, parse_server, setup_message,
    text_message, tool_response_message, video_message, AudioMode, LiveConfig, LiveProvider,
    ServerEvent, ToolCall,
};
use super::proto_openai;
use super::relay::{answer_tool_call, RelayOutcome, RELAY_TIMEOUT};
use super::session::{lock, Shared};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::client::IntoClientRequest;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// Read timeout of the running socket: the loop's tick.
const READ_TICK: Duration = Duration::from_millis(20);
const RECONNECT_ATTEMPTS: usize = 3;
const RECONNECT_BACKOFF_MS: [u64; RECONNECT_ATTEMPTS] = [0, 500, 1500];
/// More reconnects than this within `RECONNECT_WINDOW` end the session: a
/// server that accepts and closes at once would otherwise cycle forever.
const RECONNECT_LIMIT: usize = 5;
const RECONNECT_WINDOW: Duration = Duration::from_secs(120);
/// Playback queue limit; beyond it the device is assumed stuck.
const MAX_QUEUED_MS: u64 = 30_000;

/// Install the rustls `ring` provider once, before the first wss connect.
/// Without an explicit default, rustls panics when more than one provider
/// is compiled into the process (or none is picked), and it only worked so
/// far because ureq happens to enable ring.
fn install_crypto_provider() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // Err means another provider is already installed; that is fine.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// Replace every occurrence of the key so it never reaches a log or reply.
pub(crate) fn redact(msg: &str, key: &str) -> String {
    if key.is_empty() {
        msg.to_string()
    } else {
        msg.replace(key, "***")
    }
}

pub(crate) enum Read {
    Text(String),
    Idle,
    Lost(String),
}

/// The server parser for a provider.
fn event_parser(provider: LiveProvider) -> fn(&str) -> Vec<ServerEvent> {
    match provider {
        LiveProvider::Gemini => parse_server,
        LiveProvider::Fish => proto_openai::parse_server,
    }
}

/// One frame during a handshake: `Ok(true)` when the setup answer arrived,
/// `Err` when the server reported an error instead.
fn setup_answer(provider: LiveProvider, text: &str) -> Result<bool, String> {
    for ev in event_parser(provider)(text) {
        match ev {
            ServerEvent::SetupComplete => return Ok(true),
            ServerEvent::Error(msg) => return Err(format!("server error: {msg}")),
            _ => {}
        }
    }
    Ok(false)
}

/// One WebSocket connection to the Live endpoint, set up and ready.
pub(crate) struct Conn {
    ws: WebSocket<MaybeTlsStream<TcpStream>>,
}

/// The TCP socket under the WebSocket (plain or TLS).
fn tcp_of(ws: &WebSocket<MaybeTlsStream<TcpStream>>) -> Option<&TcpStream> {
    match ws.get_ref() {
        MaybeTlsStream::Plain(s) => Some(s),
        MaybeTlsStream::Rustls(s) => Some(s.get_ref()),
        _ => None,
    }
}

impl Conn {
    /// Connect and finish the provider's setup handshake. Gemini sends `setup`
    /// (with the resumption handle, if any) and waits for `setupComplete`.
    /// Fish waits for `session.created`, sends `session.update` and waits for
    /// `session.updated` (the key goes in an `Authorization: Bearer` header).
    /// Errors never contain the key.
    pub(crate) fn open(
        url: &str,
        cfg: &LiveConfig,
        handle: Option<&str>,
        key: &str,
        provider: LiveProvider,
    ) -> Result<Conn, String> {
        Self::open_inner(url, cfg, handle, key, provider).map_err(|e| redact(&e, key))
    }

    fn open_inner(
        url: &str,
        cfg: &LiveConfig,
        handle: Option<&str>,
        key: &str,
        provider: LiveProvider,
    ) -> Result<Conn, String> {
        install_crypto_provider();
        let mut req = url
            .into_client_request()
            .map_err(|e| format!("bad endpoint: {e}"))?;
        if provider == LiveProvider::Fish && !key.is_empty() {
            let bearer = format!("Bearer {key}");
            let value = tungstenite::http::HeaderValue::from_str(&bearer)
                .map_err(|e| format!("bad key header: {e}"))?;
            req.headers_mut().insert("authorization", value);
        }
        let host = req
            .uri()
            .host()
            .ok_or_else(|| "endpoint has no host".to_string())?
            .to_string();
        let port = req
            .uri()
            .port_u16()
            .unwrap_or(if req.uri().scheme_str() == Some("wss") {
                443
            } else {
                80
            });
        let addrs: Vec<SocketAddr> = (host.as_str(), port)
            .to_socket_addrs()
            .map_err(|e| format!("cannot resolve {host}: {e}"))?
            .collect();
        let mut last = format!("no address for {host}");
        let mut tcp = None;
        for a in addrs {
            match TcpStream::connect_timeout(&a, CONNECT_TIMEOUT) {
                Ok(s) => {
                    tcp = Some(s);
                    break;
                }
                Err(e) => last = format!("cannot reach {host}: {e}"),
            }
        }
        let tcp = tcp.ok_or(last)?;
        let setup_err = |e: std::io::Error| format!("socket setup failed: {e}");
        tcp.set_read_timeout(Some(HANDSHAKE_TIMEOUT))
            .map_err(setup_err)?;
        tcp.set_write_timeout(Some(HANDSHAKE_TIMEOUT))
            .map_err(setup_err)?;
        let _ = tcp.set_nodelay(true);
        let (ws, _resp) =
            tungstenite::client_tls(req, tcp).map_err(|e| format!("handshake failed: {e}"))?;
        let mut conn = Conn { ws };
        let deadline = Instant::now() + HANDSHAKE_TIMEOUT;
        match provider {
            LiveProvider::Gemini => {
                conn.send(&setup_message(cfg, handle))?;
                conn.await_setup(deadline, provider)?;
            }
            LiveProvider::Fish => {
                // session.created comes by itself; the config follows in
                // session.update and is confirmed by session.updated.
                conn.await_setup(deadline, provider)?;
                conn.send(&proto_openai::session_update_message(
                    cfg,
                    Some(cfg.voice.as_str()),
                ))?;
                conn.await_setup(deadline, provider)?;
            }
        }
        tcp_of(&conn.ws)
            .ok_or_else(|| "unexpected stream type".to_string())?
            .set_read_timeout(Some(READ_TICK))
            .map_err(setup_err)?;
        Ok(conn)
    }

    /// Read frames until the provider's next setup answer arrives.
    fn await_setup(&mut self, deadline: Instant, provider: LiveProvider) -> Result<(), String> {
        loop {
            match self.ws.read() {
                Ok(Message::Text(t)) => {
                    if setup_answer(provider, t.as_str())? {
                        return Ok(());
                    }
                }
                Ok(Message::Binary(b)) => {
                    let text = String::from_utf8_lossy(&b);
                    if setup_answer(provider, &text)? {
                        return Ok(());
                    }
                }
                Ok(Message::Close(frame)) => {
                    let why = frame
                        .map(|f| format!(" ({} {})", u16::from(f.code), f.reason))
                        .unwrap_or_default();
                    return Err(format!("server closed the connection{why}"));
                }
                Ok(_) => {}
                Err(e) => return Err(format!("no setup reply: {e}")),
            }
            if Instant::now() > deadline {
                return Err("no setup reply in time".into());
            }
        }
    }

    fn send(&mut self, v: &Value) -> Result<(), String> {
        self.ws
            .send(Message::text(v.to_string()))
            .map_err(|e| format!("send failed: {e}"))
    }

    fn read(&mut self) -> Read {
        match self.ws.read() {
            Ok(Message::Text(t)) => Read::Text(t.as_str().to_owned()),
            Ok(Message::Binary(b)) => match String::from_utf8(b.to_vec()) {
                Ok(s) => Read::Text(s),
                Err(_) => Read::Idle,
            },
            Ok(Message::Close(_)) => Read::Lost("server closed the connection".into()),
            Ok(_) => Read::Idle,
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                Read::Idle
            }
            Err(e) => Read::Lost(e.to_string()),
        }
    }

    fn close(mut self) {
        if let Some(tcp) = tcp_of(&self.ws) {
            let _ = tcp.set_write_timeout(Some(Duration::from_secs(1)));
        }
        let _ = self.ws.close(None);
        let _ = self.ws.flush();
    }
}

pub(crate) struct WorkerInit {
    pub(crate) shared: Arc<Mutex<Shared>>,
    pub(crate) generation: u64,
    pub(crate) session_id: String,
    pub(crate) url: String,
    pub(crate) key: String,
    pub(crate) cfg: LiveConfig,
    pub(crate) provider: LiveProvider,
    pub(crate) tool_port: u16,
    pub(crate) audio_mode: AudioMode,
    pub(crate) audio: Box<dyn AudioIo>,
    pub(crate) conn: Conn,
}

struct ToolDone {
    call: ToolCall,
    response: Value,
    outcome: RelayOutcome,
    /// The connection the call came in on (`Worker::conn_epoch` then).
    epoch: u64,
}

pub(crate) struct Worker {
    shared: Arc<Mutex<Shared>>,
    generation: u64,
    session_id: String,
    url: String,
    key: String,
    cfg: Arc<LiveConfig>,
    provider: LiveProvider,
    tool_port: u16,
    audio: Box<dyn AudioIo>,
    conn: Option<Conn>,
    gate: Gate,
    resume: Option<String>,
    clock: Instant,
    pending_tools: usize,
    model_turn: bool,
    user_text: String,
    model_text: String,
    state: Option<(&'static str, Option<&'static str>)>,
    /// The gate was open at the last check (speaker mode sends
    /// `audioStreamEnd` when it closes).
    gate_open: Option<bool>,
    /// The talk key cut into his turn: drop his remaining audio of that turn
    /// until the server says `interrupted` or `turnComplete`.
    barge_in: bool,
    /// Counts connections: a tool answer for an older one cannot be delivered.
    conn_epoch: u64,
    /// When the recent reconnects happened (within `RECONNECT_WINDOW`).
    reconnects: VecDeque<Instant>,
    tx: mpsc::Sender<ToolDone>,
    rx: mpsc::Receiver<ToolDone>,
}

/// Worker thread entry: run the session, then release devices and report.
pub(crate) fn run(mut w: Worker) {
    // The microphone has been buffering while we connected.
    w.drop_buffered_mic();
    let reason = w.main_loop();
    let Worker {
        shared,
        generation,
        session_id,
        audio,
        conn,
        ..
    } = w;
    drop(audio);
    if let Some(c) = conn {
        c.close();
    }
    let mut s = lock(&shared);
    if s.generation == generation {
        s.log.push(
            "session",
            json!({"event": "ended", "reason": reason, "session_id": session_id}),
        );
        s.active = false;
        s.connecting = false;
        s.app.clear();
        s.session_id.clear();
        s.started = None;
        s.stop = false;
        s.input_device = None;
        s.provider = None;
    }
}

impl Worker {
    pub(crate) fn new(init: WorkerInit) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            shared: init.shared,
            generation: init.generation,
            session_id: init.session_id,
            url: init.url,
            key: init.key,
            cfg: Arc::new(init.cfg),
            provider: init.provider,
            tool_port: init.tool_port,
            audio: init.audio,
            conn: Some(init.conn),
            gate: Gate::new(init.audio_mode),
            resume: None,
            clock: Instant::now(),
            pending_tools: 0,
            model_turn: false,
            user_text: String::new(),
            model_text: String::new(),
            state: None,
            gate_open: None,
            barge_in: false,
            conn_epoch: 0,
            reconnects: VecDeque::new(),
            tx,
            rx,
        }
    }

    /// Session clock in ms; starts at 1 because the gate reads 0 as "no audio yet".
    fn now(&self) -> u64 {
        u64::try_from(self.clock.elapsed().as_millis())
            .unwrap_or(u64::MAX)
            .saturating_add(1)
    }

    fn log(&self, kind: &'static str, data: Value) {
        lock(&self.shared).log.push(kind, data);
    }

    fn send(&mut self, v: &Value) -> Result<(), String> {
        match self.conn.as_mut() {
            Some(c) => c.send(v),
            None => Err("not connected".into()),
        }
    }

    fn parse(&self, text: &str) -> Vec<ServerEvent> {
        event_parser(self.provider)(text)
    }

    fn audio_msg(&self, chunk: &[i16]) -> Value {
        match self.provider {
            LiveProvider::Gemini => audio_message(chunk),
            LiveProvider::Fish => proto_openai::audio_message(chunk),
        }
    }

    /// Gemini ends the caller's turn when the speaking gate closes; the
    /// OpenAI Realtime protocol has no such event.
    fn stream_end_msg(&self) -> Option<Value> {
        match self.provider {
            LiveProvider::Gemini => Some(audio_stream_end_message()),
            LiveProvider::Fish => None,
        }
    }

    fn text_msg(&self, text: &str) -> Value {
        match self.provider {
            LiveProvider::Gemini => text_message(text),
            LiveProvider::Fish => proto_openai::text_message(text),
        }
    }

    /// Only Gemini takes video frames.
    fn video_msg(&self, jpeg: &[u8]) -> Option<Value> {
        match self.provider {
            LiveProvider::Gemini => Some(video_message(jpeg)),
            LiveProvider::Fish => None,
        }
    }

    fn context_msg(&self, role: &str, text: &str, turn_complete: bool) -> Value {
        match self.provider {
            LiveProvider::Gemini => context_update_message(role, text, turn_complete),
            LiveProvider::Fish => proto_openai::context_update_message(role, text, turn_complete),
        }
    }

    fn tool_response_msg(&self, call: &ToolCall, response: Value) -> Value {
        match self.provider {
            LiveProvider::Gemini => tool_response_message(&call.id, &call.name, response),
            LiveProvider::Fish => proto_openai::tool_response_message(&call.id, &response),
        }
    }

    /// Discard microphone audio that piled up while we were not sending
    /// (connecting, reconnecting): it is stale and may be the model's own
    /// voice coming back from the speakers.
    fn drop_buffered_mic(&mut self) {
        while self.audio.mic_chunk().is_some() {}
    }

    /// Runs until the session ends; returns the end reason.
    fn main_loop(&mut self) -> &'static str {
        loop {
            // Controls from the HTTP side.
            let (notes, context_updates, video_frames) = {
                let mut s = lock(&self.shared);
                if s.stop || s.generation != self.generation {
                    return "stopped";
                }
                if let (Some(lease), Some(last)) = (s.lease, s.last_poll) {
                    if last.elapsed() > lease {
                        let msg = format!(
                            "{} hat sich {} s nicht gemeldet; Gespr\u{e4}ch beendet, Mikrofon und Lautsprecher freigegeben",
                            s.app,
                            lease.as_secs()
                        );
                        s.log.push("error", json!({ "message": msg }));
                        return "app_gone";
                    }
                }
                // A microphone or speaker that died mid-session (unplugged,
                // driver error) ends it instead of going on deaf or mute.
                if let Some(f) = self.audio.failed() {
                    s.log.push("error", json!({ "message": f.message }));
                    return f.reason;
                }
                if let Some(mode) = s.audio_mode {
                    self.gate.mode = mode;
                }
                self.gate.talk_down = s.talk_down;
                self.gate.external_sound = s.external_sound;
                if std::mem::take(&mut s.flush) {
                    drop(s);
                    // Cutting into his turn: the rest of it must not play on.
                    if self.model_turn {
                        self.barge_in = true;
                    }
                    self.flush_playback();
                    s = lock(&self.shared);
                }
                (
                    std::mem::take(&mut s.notes),
                    std::mem::take(&mut s.context_updates),
                    std::mem::take(&mut s.video_frames),
                )
            };
            // A failed send does not reconnect at once: frames the server
            // sent before closing (resumption handle, goAway) are read first.
            // Send context updates and video frames before realtime text notes
            // so a question queued in the same tick sees the context and image.
            let mut send_err: Option<String> = None;
            for ctx in context_updates {
                if send_err.is_none() {
                    let msg = self.context_msg(&ctx.role, &ctx.text, ctx.turn_complete);
                    if let Err(e) = self.send(&msg) {
                        send_err = Some(e);
                    }
                }
            }
            if !video_frames.is_empty() && self.provider == LiveProvider::Fish {
                self.log(
                    "error",
                    json!({"message": "video frames are only supported by Gemini Live; ignored"}),
                );
            }
            for frame in video_frames {
                if send_err.is_none() {
                    if let Some(msg) = self.video_msg(&frame) {
                        if let Err(e) = self.send(&msg) {
                            send_err = Some(e);
                        }
                    }
                }
            }
            for note in notes {
                if send_err.is_none() {
                    let msg = self.text_msg(&note);
                    if let Err(e) = self.send(&msg) {
                        send_err = Some(e);
                    }
                }
            }

            // Speaker mode: when the gate closes, tell the server her audio
            // stopped, so it ends her turn instead of waiting for more.
            let t = self.now();
            let open = self.gate.should_send(t);
            if self.gate_open == Some(true)
                && !open
                && self.gate.mode == AudioMode::Speaker
                && send_err.is_none()
            {
                if let Some(msg) = self.stream_end_msg() {
                    if let Err(e) = self.send(&msg) {
                        send_err = Some(e);
                    }
                }
            }
            self.gate_open = Some(open);

            // Microphone: drain all ready chunks; drop them while gated.
            while let Some(chunk) = self.audio.mic_chunk() {
                if send_err.is_none() && self.gate.should_send(t) {
                    let msg = self.audio_msg(&chunk);
                    if let Err(e) = self.send(&msg) {
                        send_err = Some(e);
                    }
                }
            }

            // Finished tool calls.
            while let Ok(done) = self.rx.try_recv() {
                self.pending_tools = self.pending_tools.saturating_sub(1);
                if self.tool_done(done, &mut send_err) {
                    return "app_gone";
                }
            }

            // One server frame (or a 20 ms tick).
            let mut lost: Option<String> = None;
            match self.conn.as_mut().map(Conn::read) {
                Some(Read::Text(text)) => {
                    if self.handle_frame(&text) {
                        lost = Some("server sent goAway".into());
                    }
                }
                Some(Read::Idle) => lost = send_err,
                Some(Read::Lost(e)) => lost = Some(e),
                None => lost = Some("not connected".into()),
            }

            if let Some(why) = lost {
                if let Err(reason) = self.reconnect(&why) {
                    return reason;
                }
            }
            self.update_state();
        }
    }

    /// Log a finished tool call and answer the model. Returns true when the
    /// app is gone and the session must end.
    fn tool_done(&mut self, done: ToolDone, send_err: &mut Option<String>) -> bool {
        let command = self
            .cfg
            .tools
            .iter()
            .find(|t| t.name == done.call.name)
            .map(|t| t.command.clone())
            .unwrap_or_default();
        let outcome = match done.outcome {
            RelayOutcome::Done => "done",
            RelayOutcome::Denied => "denied",
            RelayOutcome::Unknown => "unknown",
            RelayOutcome::AppGone => "app_gone",
        };
        self.log(
            "tool",
            json!({"name": done.call.name, "command": command, "outcome": outcome}),
        );
        if done.outcome == RelayOutcome::AppGone {
            let why = done.response["error"]
                .as_str()
                .unwrap_or("app not reachable");
            self.log(
                "error",
                json!({"message": format!("{} is not reachable, ending the session: {why}", self.cfg.app)}),
            );
            return true;
        }
        // A call from a replaced connection is unknown to the new one: a
        // resumption handle is only issued while no call is pending, so the
        // resumed session predates it. Say so instead of losing it silently.
        let mut delivered = false;
        if done.epoch == self.conn_epoch && send_err.is_none() {
            let msg = self.tool_response_msg(&done.call, done.response);
            match self.send(&msg) {
                Ok(()) => delivered = true,
                Err(e) => *send_err = Some(e),
            }
        }
        if !delivered {
            self.log(
                "error",
                json!({"message": format!(
                    "Antwort auf Werkzeug {} ging bei der Neuverbindung verloren",
                    done.call.name
                )}),
            );
        }
        false
    }

    /// Act on one server frame. Returns true on `goAway`.
    fn handle_frame(&mut self, text: &str) -> bool {
        let mut go_away = false;
        let events = self.parse(text);
        let looks_like_tool_call = text.contains("function_call") || text.contains("toolCall");
        for ev in events {
            match ev {
                ServerEvent::SetupComplete => {}
                ServerEvent::Audio(pcm) => {
                    if !self.barge_in {
                        self.play(&pcm);
                    }
                }
                ServerEvent::InputTranscript(t) => {
                    self.user_text.push_str(&t);
                    self.log(
                        "transcript",
                        json!({"role": "user", "text": t, "final": false}),
                    );
                }
                ServerEvent::OutputTranscript(t) => {
                    self.model_text.push_str(&t);
                    self.log(
                        "transcript",
                        json!({"role": "model", "text": t, "final": false}),
                    );
                }
                ServerEvent::Interrupted => {
                    self.barge_in = false;
                    self.flush_playback();
                    self.finish_turn();
                }
                ServerEvent::TurnComplete => {
                    self.barge_in = false;
                    self.finish_turn();
                }
                ServerEvent::ToolCalls(calls) => {
                    for call in calls {
                        self.spawn_relay(call);
                    }
                }
                ServerEvent::Resumption(h) => self.resume = Some(h),
                ServerEvent::GoAway => go_away = true,
                ServerEvent::InteractionStatus(status) => {
                    self.log("interaction_status", json!({"status": status}));
                }
                ServerEvent::Error(msg) => {
                    self.log("error", json!({"message": msg}));
                }
                ServerEvent::Other => {
                    let has_tool_call = looks_like_tool_call
                        && serde_json::from_str::<Value>(text)
                            .map(|v| {
                                v.get("toolCall").is_some()
                                    || v["type"] == "response.function_call_arguments.done"
                            })
                            .unwrap_or(false);
                    if has_tool_call {
                        self.log("error", json!({"message": "tool call without id or name"}));
                    }
                }
            }
        }
        go_away
    }

    fn play(&mut self, pcm: &[i16]) {
        self.model_turn = true;
        self.audio.play(pcm);
        let queued = self.audio.queued_ms();
        if queued > MAX_QUEUED_MS {
            self.flush_playback();
            self.log(
                "error",
                json!({"message": "playback queue over 30 s, flushed (speaker stuck?)"}),
            );
        } else {
            let end = self.now().saturating_add(queued);
            self.gate.model_audio_ends_at(end);
        }
    }

    /// Drop queued playback and reopen the speaking gate (keeps mode and flags).
    fn flush_playback(&mut self) {
        self.audio.flush();
        let mut fresh = Gate::new(self.gate.mode);
        fresh.external_sound = self.gate.external_sound;
        fresh.talk_down = self.gate.talk_down;
        self.gate = fresh;
    }

    /// Emit final transcripts for the turn that just ended.
    fn finish_turn(&mut self) {
        self.model_turn = false;
        let user = std::mem::take(&mut self.user_text);
        let model = std::mem::take(&mut self.model_text);
        if !user.is_empty() {
            self.log(
                "transcript",
                json!({"role": "user", "text": user, "final": true}),
            );
        }
        if !model.is_empty() {
            self.log(
                "transcript",
                json!({"role": "model", "text": model, "final": true}),
            );
        }
    }

    /// Answer a tool call on a helper thread with the allowed set as it is now.
    fn spawn_relay(&mut self, call: ToolCall) {
        let allowed = lock(&self.shared).allowed.clone();
        let cfg = Arc::clone(&self.cfg);
        let port = self.tool_port;
        let tx = self.tx.clone();
        let epoch = self.conn_epoch;
        let fallback = call.clone();
        let spawned = thread::Builder::new()
            .name("speechcraft-live-relay".into())
            .spawn(move || {
                let (response, outcome) =
                    answer_tool_call(&call, &cfg.tools, &allowed, port, RELAY_TIMEOUT);
                let _ = tx.send(ToolDone {
                    call,
                    response,
                    outcome,
                    epoch,
                });
            });
        match spawned {
            Ok(_) => self.pending_tools += 1,
            Err(e) => {
                // Answer anyway so the model is not left waiting.
                let msg = self
                    .tool_response_msg(&fallback, json!({"error": format!("relay thread: {e}")}));
                let _ = self.send(&msg);
                self.log("error", json!({"message": format!("relay thread: {e}")}));
            }
        }
    }

    fn set_state(&mut self, state: &'static str, reason: Option<&'static str>) {
        if self.state == Some((state, reason)) {
            return;
        }
        self.state = Some((state, reason));
        let data = match reason {
            Some(r) => json!({"state": state, "reason": r}),
            None => json!({"state": state}),
        };
        self.log("state", data);
    }

    fn update_state(&mut self) {
        let t = self.now();
        if self.pending_tools > 0 {
            self.set_state("thinking", None);
        } else if self.model_turn || self.audio.queued_ms() > 0 {
            self.set_state("speaking", None);
        } else if let Some(r) = self.gate.reason(t) {
            self.set_state("gated", Some(r));
        } else {
            self.set_state("listening", None);
        }
    }

    /// Reconnect with the latest resumption handle, up to 3 attempts. Gate,
    /// tools, allowed set and audio mode are untouched; the turn in progress
    /// ends. More than `RECONNECT_LIMIT` reconnects within `RECONNECT_WINDOW`
    /// end the session. Err carries the end reason.
    fn reconnect(&mut self, why: &str) -> Result<(), &'static str> {
        self.set_state("reconnecting", None);
        if let Some(old) = self.conn.take() {
            old.close();
        }
        let now = Instant::now();
        while self
            .reconnects
            .front()
            .is_some_and(|t| now.duration_since(*t) >= RECONNECT_WINDOW)
        {
            self.reconnects.pop_front();
        }
        if self.reconnects.len() >= RECONNECT_LIMIT {
            self.log(
                "error",
                json!({"message": format!(
                    "Die Verbindung zu {} bricht immer wieder ab (mehr als {RECONNECT_LIMIT} Neuverbindungen in {} s); Gespr\u{e4}ch beendet: {}",
                    self.provider.label(),
                    RECONNECT_WINDOW.as_secs(),
                    redact(why, &self.key)
                )}),
            );
            return Err("connection_lost");
        }
        self.reconnects.push_back(now);
        let mut last = redact(why, &self.key);
        for backoff in RECONNECT_BACKOFF_MS {
            thread::sleep(Duration::from_millis(backoff));
            {
                let s = lock(&self.shared);
                if s.stop || s.generation != self.generation {
                    return Err("stopped");
                }
            }
            match Conn::open(
                &self.url,
                &self.cfg,
                self.resume.as_deref(),
                &self.key,
                self.provider,
            ) {
                Ok(c) => {
                    self.conn = Some(c);
                    self.conn_epoch += 1;
                    self.drop_buffered_mic();
                    // The turn in progress died with the old connection: a
                    // barge-in must not silence his next answer.
                    self.barge_in = false;
                    self.finish_turn();
                    let data = if self.resume.is_some() {
                        json!({"event": "resumed", "session_id": self.session_id})
                    } else {
                        json!({"event": "resumed", "reason": "no_handle", "session_id": self.session_id})
                    };
                    self.log("session", data);
                    return Ok(());
                }
                Err(e) => last = e,
            }
        }
        self.log(
            "error",
            json!({"message": format!("connection lost: {last}")}),
        );
        Err("connection_lost")
    }
}

#[cfg(test)]
mod tests {
    use super::redact;

    #[test]
    fn redact_hides_the_key() {
        let msg = redact("GET /ws?key=SECRET123 failed: SECRET123", "SECRET123");
        assert!(!msg.contains("SECRET123"), "{msg}");
        assert_eq!(redact("plain", ""), "plain");
    }
}

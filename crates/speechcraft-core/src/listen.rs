//! Always-on listener, the Rust successor of speech-mcp's wake loop.
//!
//! wake phrase -> optional greeting -> command cut at the speaker's pause (Silero VAD) -> local
//! speech to text -> `POST` to the fleet voice bus (fleet-agent, 10996) -> spoken reply.
//!
//! Emergency phrases ("stop all robots") need no wake phrase, are heard in every state (also
//! asleep and mid-command) and go to the bus at once. A false trigger only ever stops something.
//!
//! [`Listener`] is the decision logic: audio in, [`Action`]s out, no devices and no network,
//! so tests drive it with recorded clips. [`run`] connects it to the microphone, the bus and
//! the speaker.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
pub use speechcraft_local::models::{
    inventory as model_inventory, model_root, Inventory as ModelInventory,
};
use speechcraft_local::stream::PartialTranscriber;
use speechcraft_local::stt::Engine;
pub use speechcraft_local::stt::{Engine as SttEngine, Transcriber, Transcript};
use speechcraft_local::vad::Endpointer;
use speechcraft_local::wake::{WakePhrase, WakeSpotter};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const DEFAULT_ROUTER_URL: &str = "http://127.0.0.1:10996/api/voice/intent";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ListenConfig {
    /// Phrases that start a command, plain text.
    pub wake: Vec<String>,
    /// Phrases that go to the bus without a wake phrase, in every state.
    pub emergency: Vec<String>,
    /// Phrases that end sleep. Asleep, the normal wake phrases are ignored.
    pub resume: Vec<String>,
    /// A command containing one of these (spaces ignored) puts the listener to sleep.
    pub sleep_markers: Vec<String>,
    pub router_url: String,
    pub speaker: String,
    /// Said after the wake phrase; empty for silence.
    pub greeting: String,
    pub speak_replies: bool,
    pub engine: Engine,
    /// Language of the text shown while a command is spoken ("en" or "de"; empty for
    /// none). Needs a streaming model; without it only the final text appears.
    pub partial: String,
    /// Pause that ends a command.
    pub silence_s: f32,
    /// No speech this long after the wake phrase: give up.
    pub command_timeout_s: f32,
    /// Longest command.
    pub max_command_s: f32,
    pub threads: i32,
    pub models: PathBuf,
    /// Microphone name part; `None` picks like a live session does (never a loopback input).
    pub mic: Option<String>,
}

impl Default for ListenConfig {
    fn default() -> Self {
        Self {
            wake: vec!["hey jarvis".into()],
            emergency: vec!["stop all robots".into()],
            resume: vec!["wakey wakey".into()],
            sleep_markers: vec!["sleepsleep".into(), "gotosleep".into()],
            router_url: DEFAULT_ROUTER_URL.into(),
            speaker: String::new(),
            greeting: "Yes?".into(),
            speak_replies: true,
            engine: Engine::Parakeet,
            partial: "en".into(),
            silence_s: 0.8,
            command_timeout_s: 6.0,
            max_command_s: 15.0,
            threads: 2,
            models: speechcraft_local::models::model_root(),
            mic: None,
        }
    }
}

/// The body fleet-agent expects on `POST /api/voice/intent` (VOICE_COMMAND_BUS.md section 3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BusIntent {
    pub wake: String,
    pub transcript: String,
    pub speaker: String,
    pub timestamp: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Speak(String),
    Route(BusIntent),
    /// For the log: what happened, as JSON.
    Event(Value),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Waiting,
    Capturing,
    Asleep,
}

pub struct Listener {
    cfg: ListenConfig,
    spotter: WakeSpotter,
    endpointer: Endpointer,
    stt: Transcriber,
    state: State,
    wake_label: String,
    since_wake_s: f32,
    command_started: bool,
    /// Text while the command is spoken; `None` when off or its model is missing.
    partial: Option<PartialTranscriber>,
    /// Enrolled voices a command is compared with; empty names nobody.
    pub voices: Vec<crate::models::VoiceprintProfile>,
}

fn label(text: &str) -> String {
    WakePhrase::new(text).label()
}

fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339()
}

impl Listener {
    pub fn open(cfg: ListenConfig) -> Result<Self, String> {
        let mut phrases: Vec<WakePhrase> = Vec::new();
        for p in cfg.wake.iter().chain(&cfg.resume) {
            if !phrases.iter().any(|q| q.label() == label(p)) {
                phrases.push(WakePhrase::new(p));
            }
        }
        for p in &cfg.emergency {
            // Emergency phrases are spotted a little more eagerly than wake phrases.
            let mut w = WakePhrase::new(p);
            w.boost = 2.0;
            w.threshold = 0.25;
            phrases.push(w);
        }
        let spotter =
            WakeSpotter::open(&cfg.models, &phrases, cfg.threads).map_err(|e| e.to_string())?;
        let endpointer = Endpointer::open(&cfg.models, cfg.silence_s, cfg.max_command_s)
            .map_err(|e| e.to_string())?;
        let stt =
            Transcriber::open(&cfg.models, cfg.engine, cfg.threads).map_err(|e| e.to_string())?;
        // Partial text is an extra: a listener without the model still works.
        let partial = PartialTranscriber::open(&cfg.models, &cfg.partial, cfg.threads).ok();
        Ok(Self {
            cfg,
            spotter,
            endpointer,
            stt,
            state: State::Waiting,
            wake_label: String::new(),
            since_wake_s: 0.0,
            command_started: false,
            voices: Vec::new(),
            partial,
        })
    }

    /// The language partial text is shown in, or `None` when there is none.
    #[must_use]
    pub fn partial_language(&self) -> Option<&str> {
        self.partial.as_ref().map(|_| self.cfg.partial.as_str())
    }

    #[must_use]
    pub fn state(&self) -> State {
        self.state
    }

    #[must_use]
    pub fn config(&self) -> &ListenConfig {
        &self.cfg
    }

    fn is(&self, list: &[String], heard: &str) -> bool {
        list.iter().any(|p| label(p) == heard)
    }

    fn intent(&self, wake: &str, transcript: &str) -> BusIntent {
        BusIntent {
            wake: wake.to_string(),
            transcript: transcript.to_string(),
            speaker: self.cfg.speaker.clone(),
            timestamp: now_iso(),
            source: "speechcraft".into(),
        }
    }

    /// Feeds 16 kHz mono samples (any chunk size) and returns what to do.
    pub fn feed(&mut self, samples: &[f32]) -> Vec<Action> {
        let mut out = Vec::new();
        if let Some(heard) = self.spotter.feed(samples) {
            self.on_phrase(&heard, &mut out);
        }
        if self.state == State::Capturing {
            self.since_wake_s += samples.len() as f32 / speechcraft_local::SAMPLE_RATE as f32;
            if let Some(text) = self.partial.as_mut().and_then(|p| p.feed(samples)) {
                out.push(Action::Event(json!({"event": "partial", "text": text})));
            }
            let utterances = self.endpointer.feed(samples);
            if self.endpointer.speaking() {
                self.command_started = true;
            }
            if let Some(u) = utterances.into_iter().next() {
                self.on_command(&u, &mut out);
            } else if !self.command_started && self.since_wake_s > self.cfg.command_timeout_s {
                out.push(Action::Event(
                    json!({"event": "nothing_heard", "wake": self.wake_label}),
                ));
                self.state = State::Waiting;
            }
        }
        out
    }

    /// Ends the input: a command still being spoken is finished (files and tests).
    pub fn finish(&mut self) -> Vec<Action> {
        let mut out = self.feed(&vec![0.0; speechcraft_local::SAMPLE_RATE as usize]);
        if self.state == State::Capturing {
            if let Some(u) = self.endpointer.finish().into_iter().next() {
                self.on_command(&u, &mut out);
            }
        }
        out
    }

    fn on_phrase(&mut self, heard: &str, out: &mut Vec<Action>) {
        if self.is(&self.cfg.emergency, heard) {
            let phrase = heard.replace('_', " ").to_lowercase();
            out.push(Action::Event(
                json!({"event": "emergency", "phrase": phrase}),
            ));
            out.push(Action::Route(self.intent("emergency", &phrase)));
            return;
        }
        match self.state {
            State::Asleep => {
                if self.is(&self.cfg.resume, heard) {
                    self.state = State::Waiting;
                    out.push(Action::Event(json!({"event": "awake", "phrase": heard})));
                    out.push(Action::Speak("I'm listening again.".into()));
                }
            }
            State::Waiting | State::Capturing => {
                if self.is(&self.cfg.wake, heard) {
                    self.wake_label = heard.to_lowercase();
                    self.state = State::Capturing;
                    self.since_wake_s = 0.0;
                    self.command_started = false;
                    self.endpointer.reset();
                    if let Some(p) = self.partial.as_mut() {
                        p.reset();
                    }
                    out.push(Action::Event(json!({"event": "wake", "phrase": heard})));
                    if !self.cfg.greeting.trim().is_empty() {
                        out.push(Action::Speak(self.cfg.greeting.clone()));
                    }
                }
            }
        }
    }

    fn on_command(&mut self, samples: &[f32], out: &mut Vec<Action>) {
        self.state = State::Waiting;
        let started = Instant::now();
        let t = self.stt.transcribe(samples);
        let ms = started.elapsed().as_millis() as u64;
        out.push(Action::Event(json!({
            "event": "heard", "text": t.text, "lang": t.lang, "engine": t.engine,
            "seconds": t.seconds, "stt_ms": ms
        })));
        let text = t.text.trim();
        if text.is_empty() {
            return;
        }
        let squashed: String = text
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect();
        if self
            .cfg
            .sleep_markers
            .iter()
            .any(|m| squashed.contains(m.as_str()))
        {
            self.state = State::Asleep;
            out.push(Action::Event(json!({"event": "asleep"})));
            out.push(Action::Speak("Going to sleep.".into()));
            return;
        }
        let wake = self.wake_label.clone();
        let mut intent = self.intent(&wake, text);
        // An enrolled voice names the speaker; otherwise the configured name stays.
        if let Some((name, score)) = crate::speaker_id::identify(samples, &self.voices) {
            out.push(Action::Event(
                json!({"event": "speaker", "name": name, "score": score}),
            ));
            intent.speaker = name;
        }
        out.push(Action::Route(intent));
    }
}

/// The spoken line for a bus reply, as speech-mcp phrased it.
#[must_use]
pub fn spoken_reply(reply: &Value) -> String {
    let msg = reply
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let ok = reply
        .get("success")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let text = match (ok, msg.is_empty()) {
        (true, true) => "Done.".to_string(),
        (true, false) => format!("OK. {msg}"),
        (false, true) => "Sorry, that failed.".to_string(),
        (false, false) => format!("Sorry. {msg}"),
    };
    if text.chars().count() > 300 {
        let cut: String = text.chars().take(297).collect();
        format!("{}...", cut.trim_end())
    } else {
        text
    }
}

/// Sends one intent to the bus. Never panics; a failure comes back as `{success:false,error}`.
#[must_use]
pub fn post_intent(url: &str, intent: &BusIntent, timeout: Duration) -> Value {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .build()
        .into();
    match agent.post(url).send_json(intent) {
        Ok(mut resp) => {
            let status = resp.status().as_u16();
            match resp.body_mut().read_json::<Value>() {
                Ok(v) => v,
                Err(e) => {
                    json!({"success": status < 300, "error": format!("HTTP {status}, unreadable reply: {e}")})
                }
            }
        }
        Err(e) => json!({"success": false, "error": format!("voice bus not reachable: {e}")}),
    }
}

fn log(v: &Value) {
    println!("{}", json!({"ts": now_iso(), "listen": v}));
}

/// Runs the listener on the microphone until `stop` is set. Blocking.
pub fn run(cfg: ListenConfig, stop: &AtomicBool) -> Result<(), String> {
    run_with_callback(cfg, stop, log)
}

/// Runs the listener on the microphone until `stop` is set, forwarding every
/// structured event to `on_event`. Blocking.
pub fn run_with_callback(
    cfg: ListenConfig,
    stop: &AtomicBool,
    mut on_event: impl FnMut(&Value),
) -> Result<(), String> {
    use crate::live::audio::{AudioIo, CpalAudio};
    use crate::speak::{speaker, SpeakRequest};

    let mut listener = Listener::open(cfg)?;
    listener.voices = crate::storage::load_voiceprints();
    let mut audio =
        CpalAudio::open_with(listener.config().mic.as_deref()).map_err(|f| f.message)?;
    on_event(&json!({
        "event": "started",
        "mic": audio.input_device(),
        "engine": listener.config().engine.name(),
        "partial": listener.partial_language(),
        "wake": listener.config().wake,
        "emergency": listener.config().emergency,
        "router": listener.config().router_url
    }));
    // Heartbeat for `/api/v1/health` and the app: marked stopped when this function
    // ends, whichever way it ends.
    let (mut beat, first_beat) = crate::health::BeatGuard::start(
        audio.input_device(),
        listener.config().engine.name(),
        &listener.config().wake,
    );
    if let Err(e) = first_beat {
        on_event(&json!({"event": "heartbeat_failed", "error": e}));
    }

    let say = |text: &str, audio: &mut CpalAudio, on_event: &mut dyn FnMut(&Value)| {
        let req = SpeakRequest {
            text: text.to_string(),
            voice: None,
            style: None,
            model: None,
            ..Default::default()
        };
        if let Err(e) = speaker().say(&req) {
            on_event(&json!({"event": "speak_failed", "text": text, "error": e}));
        }
        // Drop what the microphone heard while we were talking.
        while audio.mic_chunk().is_some() {}
    };

    while !stop.load(Ordering::SeqCst) {
        beat.tick();
        if let Some(f) = audio.failed() {
            return Err(format!("audio device lost: {}", f.message));
        }
        let Some(chunk) = audio.mic_chunk() else {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        };
        let samples: Vec<f32> = chunk.iter().map(|&s| f32::from(s) / 32768.0).collect();
        for action in listener.feed(&samples) {
            match action {
                Action::Event(v) => on_event(&v),
                Action::Speak(text) => say(&text, &mut audio, &mut on_event),
                Action::Route(intent) => {
                    let emergency = intent.wake == "emergency";
                    let timeout = Duration::from_secs(if emergency { 10 } else { 120 });
                    let reply = post_intent(&listener.config().router_url, &intent, timeout);
                    on_event(&json!({"event": "routed", "intent": intent, "reply": reply}));
                    if listener.config().speak_replies || emergency {
                        say(&spoken_reply(&reply), &mut audio, &mut on_event);
                    }
                }
            }
        }
    }
    on_event(&json!({"event": "stopped"}));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies_are_phrased_like_speech_mcp() {
        assert_eq!(
            spoken_reply(&json!({"success": true, "message": "Robots stopped"})),
            "OK. Robots stopped"
        );
        assert_eq!(spoken_reply(&json!({"success": true})), "Done.");
        assert_eq!(
            spoken_reply(&json!({"success": false, "error": "x"})),
            "Sorry, that failed."
        );
        assert_eq!(
            spoken_reply(&json!({"success": false, "message": "no robot"})),
            "Sorry. no robot"
        );
        let long = "a".repeat(400);
        assert!(
            spoken_reply(&json!({"success": true, "message": long}))
                .chars()
                .count()
                <= 300
        );
    }

    #[test]
    fn bus_intent_has_the_fields_fleet_agent_reads() -> Result<(), serde_json::Error> {
        let i = BusIntent {
            wake: "hey_jarvis".into(),
            transcript: "fritz gpu status".into(),
            speaker: "sandra".into(),
            timestamp: "2026-12-07T12:00:00+00:00".into(),
            source: "speechcraft".into(),
        };
        let v = serde_json::to_value(&i)?;
        for k in ["wake", "transcript", "speaker", "timestamp", "source"] {
            assert!(v.get(k).is_some(), "missing {k}");
        }
        Ok(())
    }

    #[test]
    fn unreachable_bus_is_a_failed_reply_not_a_panic() {
        let v = post_intent(
            "http://127.0.0.1:1/api/voice/intent",
            &BusIntent {
                wake: "w".into(),
                transcript: "t".into(),
                speaker: String::new(),
                timestamp: now_iso(),
                source: "speechcraft".into(),
            },
            Duration::from_secs(2),
        );
        assert_eq!(v["success"], false);
    }
}

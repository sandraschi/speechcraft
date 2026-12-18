//! Live voice sessions: one at a time per `Manager`. A worker thread holds
//! the Gemini Live WebSocket (see `worker`), the HTTP side drives it through
//! the `Manager` methods and reads the event log.
//!
//! Starting has two steps so an HTTP caller never waits for devices or the
//! network: `reserve` checks the slot and the key and returns at once with
//! the session id and the event cursor; `launch` then opens the connection
//! (audio is opened by the caller in between) and logs `session started`, or
//! `error` and `session ended`. `start` does both in one call.

use super::audio::{AudioFailure, AudioIo};
use super::events::{EventLog, LiveEvent};
use super::proto::{
    endpoint_url, AudioMode, LiveConfig, LiveProvider, LiveTool, ThinkingLevel, TranslationConfig,
};
use super::proto_openai;
use super::worker::{self, Conn, Worker, WorkerInit};
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const DEFAULT_MODEL: &str = "gemini-4-live";
pub const TRANSLATE_MODEL: &str = "gemini-4-live-translate";
pub const DEFAULT_VOICE: &str = "Algenib";

/// Body of a session start request.
#[derive(Clone, Debug, Deserialize)]
pub struct LiveStart {
    pub app: String,
    pub system_instruction: String,
    pub voice: Option<String>,
    pub model: Option<String>,
    pub tools: Vec<LiveTool>,
    pub tool_port: u16,
    pub allowed_tools: Vec<String>,
    pub audio_mode: AudioMode,
    /// Real-time service: `gemini` (default, Gemini Live) or `fish`
    /// (Fish Audio Realtime1-Mini / any OpenAI-Realtime endpoint).
    #[serde(default)]
    pub provider: LiveProvider,
    /// Microphone to use (part of its name, case ignored); see `live::mic`.
    #[serde(default)]
    pub input_device: Option<String>,
    /// Reasoning depth for Gemini 4 Live (`None` = ultra-low latency default).
    #[serde(default)]
    pub thinking_level: Option<ThinkingLevel>,
    /// Optional real-time speech-to-speech translation (`gemini-4-live-translate`).
    #[serde(default)]
    pub translation: Option<TranslationConfig>,
    /// Overrides the Gemini endpoint (tests and debug only); no key is used then.
    #[serde(skip)]
    pub endpoint: Option<String>,
    /// End the session (reason `app_gone`) when nobody polled events or status
    /// for this long. `None`: no lease (live-try). Set by the HTTP side.
    #[serde(skip)]
    pub lease: Option<Duration>,
}

/// Mid-session change: new allowed set, audio mode, or a note for the model.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct LiveUpdate {
    pub allowed_tools: Option<Vec<String>>,
    pub audio_mode: Option<AudioMode>,
    pub note: Option<String>,
}

fn default_context_role() -> String {
    "user".to_string()
}

/// Mid-session `clientContent` context turn injected into an active session.
#[derive(Clone, Debug, Deserialize)]
pub struct LiveContextUpdate {
    pub text: String,
    #[serde(default = "default_context_role")]
    pub role: String,
    #[serde(default)]
    pub turn_complete: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("a live session is already running for {owner}")]
    Busy { owner: String },
    #[error("{0}")]
    NoKey(String),
    #[error("could not connect to the live service: {0}")]
    Connect(String),
    #[error("{0}")]
    Audio(String),
    #[error("stopped while connecting")]
    Stopped,
}

/// A reserved session slot, from `Manager::reserve`, waiting for `launch`.
pub struct Reserved {
    generation: u64,
    /// The new session's id.
    pub session_id: String,
    /// Event cursor: every event of this session has a larger sequence number.
    pub since: u64,
    key: String,
    req: LiveStart,
}

/// Audio for `Manager::launch`, with the microphone's name for status and events.
pub struct OpenedAudio {
    pub io: Box<dyn AudioIo>,
    pub input_device: Option<String>,
}

/// State shared by the HTTP side and the worker.
#[derive(Default)]
pub(crate) struct Shared {
    pub(crate) log: EventLog,
    /// Bumped on every start; a worker only acts while it matches.
    pub(crate) generation: u64,
    pub(crate) active: bool,
    pub(crate) app: String,
    pub(crate) session_id: String,
    pub(crate) started: Option<Instant>,
    pub(crate) audio_mode: Option<AudioMode>,
    pub(crate) provider: Option<LiveProvider>,
    pub(crate) allowed: HashSet<String>,
    pub(crate) talk_down: bool,
    pub(crate) external_sound: bool,
    pub(crate) stop: bool,
    pub(crate) flush: bool,
    pub(crate) notes: Vec<String>,
    pub(crate) context_updates: Vec<LiveContextUpdate>,
    pub(crate) video_frames: Vec<Vec<u8>>,
    /// Reserved, but audio or the connection is not up yet.
    pub(crate) connecting: bool,
    pub(crate) input_device: Option<String>,
    pub(crate) lease: Option<Duration>,
    pub(crate) last_poll: Option<Instant>,
}

pub(crate) fn lock(s: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    s.lock().unwrap_or_else(|p| p.into_inner())
}

fn no_key_message(provider: LiveProvider, e: &str) -> String {
    match provider {
        LiveProvider::Gemini => {
            if e.contains("--set-gemini-key") {
                format!("Kein Gemini-Schl\u{fc}ssel in SpeechCraft: {e}")
            } else {
                format!("Kein Gemini-Schl\u{fc}ssel in SpeechCraft: {e}. Setzen mit `speechcraft-mcp --set-gemini-key` (Credential Manager) oder GOOGLE_API_KEY")
            }
        }
        LiveProvider::Fish => {
            if e.contains("--set-fish-key") {
                format!("Kein Fish-Audio-Schl\u{fc}ssel in SpeechCraft: {e}")
            } else {
                format!("Kein Fish-Audio-Schl\u{fc}ssel in SpeechCraft: {e}. Setzen mit FISH_API_KEY oder `speechcraft-mcp --set-fish-key`")
            }
        }
    }
}

fn new_session_id(generation: u64) -> String {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("live-{ms}-{generation}")
}

pub struct Manager {
    shared: Arc<Mutex<Shared>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Default for Manager {
    fn default() -> Self {
        Self::new()
    }
}

impl Manager {
    pub fn new() -> Self {
        Self {
            shared: Arc::new(Mutex::new(Shared::default())),
            worker: Mutex::new(None),
        }
    }

    /// Start a session and wait for the connection: `reserve` plus `launch`.
    /// The key comes from `speak::api_key()`; with `req.endpoint` set no key
    /// is needed.
    pub fn start(&self, req: LiveStart, audio: Box<dyn AudioIo>) -> Result<String, StartError> {
        let r = self.reserve(req)?;
        self.launch(
            r,
            Ok(OpenedAudio {
                io: audio,
                input_device: None,
            }),
        )
    }

    #[cfg(test)]
    pub(crate) fn start_with_key(
        &self,
        req: LiveStart,
        audio: Box<dyn AudioIo>,
        key: Result<String, String>,
    ) -> Result<String, StartError> {
        let r = self.reserve_with_key(req, key)?;
        self.launch(
            r,
            Ok(OpenedAudio {
                io: audio,
                input_device: None,
            }),
        )
    }

    /// Check the slot and the key and reserve the slot; returns at once. The
    /// previous session's events are dropped (the sequence keeps counting).
    pub fn reserve(&self, req: LiveStart) -> Result<Reserved, StartError> {
        let key = if req.endpoint.is_some() {
            Ok(String::new())
        } else {
            match req.provider {
                LiveProvider::Gemini => crate::speak::api_key(),
                LiveProvider::Fish => crate::speak::fish_api_key(),
            }
        };
        self.reserve_with_key(req, key)
    }

    pub(crate) fn reserve_with_key(
        &self,
        req: LiveStart,
        key: Result<String, String>,
    ) -> Result<Reserved, StartError> {
        let mut s = lock(&self.shared);
        if s.active {
            return Err(StartError::Busy {
                owner: s.app.clone(),
            });
        }
        let provider = req.provider;
        let key = key.map_err(|e| StartError::NoKey(no_key_message(provider, &e)))?;
        s.generation += 1;
        let generation = s.generation;
        let session_id = new_session_id(generation);
        s.active = true;
        s.connecting = true;
        s.app = req.app.clone();
        s.session_id = session_id.clone();
        s.started = Some(Instant::now());
        s.audio_mode = Some(req.audio_mode);
        s.provider = Some(provider);
        s.allowed = req.allowed_tools.iter().cloned().collect();
        s.talk_down = false;
        s.external_sound = false;
        s.stop = false;
        s.flush = false;
        s.notes.clear();
        s.context_updates.clear();
        s.video_frames.clear();
        s.input_device = None;
        s.lease = req.lease;
        s.last_poll = Some(Instant::now());
        s.log.clear();
        let since = s.log.last_seq();
        Ok(Reserved {
            generation,
            session_id,
            since,
            key,
            req,
        })
    }

    /// Connect a reserved session and run it on its worker thread. Blocks for
    /// the connect. Logs `session started`, or `error` and `session ended`
    /// (reason `mic`, `speaker`, `connect` or `stopped`) and frees the slot.
    pub fn launch(
        &self,
        r: Reserved,
        audio: Result<OpenedAudio, AudioFailure>,
    ) -> Result<String, StartError> {
        // A previous worker has already released the slot; reap it.
        self.join_worker();
        let Reserved {
            generation,
            session_id,
            key,
            req,
            ..
        } = r;
        let audio = match audio {
            Ok(a) => a,
            Err(f) => {
                self.fail(generation, f.reason, Some(&f.message));
                return Err(StartError::Audio(f.message));
            }
        };
        if self.stop_requested(generation) {
            drop(audio);
            self.fail(generation, "stopped", None);
            return Err(StartError::Stopped);
        }
        let provider = req.provider;
        let model = req.model.clone().unwrap_or_else(|| match provider {
            LiveProvider::Gemini => DEFAULT_MODEL.into(),
            LiveProvider::Fish => proto_openai::DEFAULT_MODEL.into(),
        });
        let voice = match provider {
            LiveProvider::Gemini => req.voice.clone().unwrap_or_else(|| DEFAULT_VOICE.into()),
            LiveProvider::Fish => req.voice.clone().unwrap_or_default(),
        };
        let cfg = LiveConfig {
            app: req.app.clone(),
            model: model.clone(),
            voice,
            system_instruction: req.system_instruction.clone(),
            tools: req.tools.clone(),
            thinking_level: req.thinking_level,
            translation: req.translation.clone(),
        };
        let url = req.endpoint.clone().unwrap_or_else(|| match provider {
            LiveProvider::Gemini => endpoint_url(&key),
            LiveProvider::Fish => proto_openai::endpoint_url(&model),
        });
        let conn = match Conn::open(&url, &cfg, None, &key, provider) {
            Ok(c) => c,
            Err(e) => {
                drop(audio);
                let msg = format!("Keine Verbindung zu {}: {e}", provider.label());
                self.fail(generation, "connect", Some(&msg));
                return Err(StartError::Connect(e));
            }
        };
        {
            let mut s = lock(&self.shared);
            s.connecting = false;
            s.input_device.clone_from(&audio.input_device);
            s.last_poll = Some(Instant::now());
            s.log.push(
                "session",
                json!({
                    "event": "started",
                    "session_id": session_id,
                    "provider": provider,
                    "input_device": audio.input_device,
                }),
            );
        }
        let w = Worker::new(WorkerInit {
            shared: Arc::clone(&self.shared),
            generation,
            session_id: session_id.clone(),
            url,
            key,
            cfg,
            provider,
            tool_port: req.tool_port,
            audio_mode: req.audio_mode,
            audio: audio.io,
            conn,
        });
        match std::thread::Builder::new()
            .name("speechcraft-live-session".into())
            .spawn(move || worker::run(w))
        {
            Ok(h) => {
                *self.worker.lock().unwrap_or_else(|p| p.into_inner()) = Some(h);
                Ok(session_id)
            }
            Err(e) => {
                let msg = format!("Sitzungs-Thread: {e}");
                self.fail(generation, "connect", Some(&msg));
                Err(StartError::Connect(msg))
            }
        }
    }

    fn stop_requested(&self, generation: u64) -> bool {
        let s = lock(&self.shared);
        s.stop || s.generation != generation
    }

    /// End a session that never got going: log the error (if any) and
    /// `ended`, and free the slot.
    fn fail(&self, generation: u64, reason: &str, message: Option<&str>) {
        let mut s = lock(&self.shared);
        if s.generation != generation {
            return;
        }
        if let Some(m) = message {
            s.log.push("error", json!({ "message": m }));
        }
        let id = std::mem::take(&mut s.session_id);
        s.log.push(
            "session",
            json!({"event": "ended", "reason": reason, "session_id": id}),
        );
        s.active = false;
        s.connecting = false;
        s.app.clear();
        s.started = None;
        s.stop = false;
        s.input_device = None;
        s.provider = None;
    }

    fn join_worker(&self) {
        let h = self.worker.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(h) = h {
            let _ = h.join();
        }
    }

    /// Ask the running session (if any) to end, without waiting. The worker
    /// releases mic and speaker, then clears `active`; poll `status()` or
    /// call `stop()` to wait. A worker in a reconnect notices at its next
    /// attempt, so the end can lag by a few seconds.
    pub fn request_stop(&self) {
        let mut s = lock(&self.shared);
        if s.active {
            s.stop = true;
        }
    }

    /// End the running session (if any) and wait until mic and speaker are released.
    pub fn stop(&self) {
        self.request_stop();
        self.join_worker();
    }

    pub fn update(&self, u: LiveUpdate) -> Result<(), String> {
        let mut s = lock(&self.shared);
        if !s.active {
            return Err("no live session".into());
        }
        if let Some(allowed) = u.allowed_tools {
            s.allowed = allowed.into_iter().collect();
        }
        if let Some(mode) = u.audio_mode {
            s.audio_mode = Some(mode);
        }
        if let Some(note) = u.note.filter(|n| !n.trim().is_empty()) {
            s.notes.push(note);
        }
        Ok(())
    }

    /// Queue a JPEG video/screen frame for proactive video analysis.
    /// Keeps at most 4 queued frames so stale frames never pile up.
    pub fn send_video_frame(&self, jpeg_bytes: Vec<u8>) -> Result<(), String> {
        if jpeg_bytes.is_empty() {
            return Err("empty video frame".into());
        }
        let mut s = lock(&self.shared);
        if !s.active {
            return Err("no live session".into());
        }
        if s.video_frames.len() >= 4 {
            s.video_frames.remove(0);
        }
        s.video_frames.push(jpeg_bytes);
        Ok(())
    }

    /// Decode a base64-encoded JPEG frame and queue it for proactive video analysis.
    pub fn send_video_frame_base64(&self, jpeg_b64: &str) -> Result<(), String> {
        let bytes = STANDARD
            .decode(jpeg_b64.trim())
            .map_err(|e| format!("invalid base64 jpeg: {e}"))?;
        self.send_video_frame(bytes)
    }

    /// Inject a mid-session `clientContent` context turn (`role` must be `"user"` or `"model"`).
    pub fn send_context_update(&self, update: LiveContextUpdate) -> Result<(), String> {
        if update.text.trim().is_empty() {
            return Err("empty context text".into());
        }
        if update.role != "user" && update.role != "model" {
            return Err("role must be 'user' or 'model'".into());
        }
        let mut s = lock(&self.shared);
        if !s.active {
            return Err("no live session".into());
        }
        s.context_updates.push(update);
        Ok(())
    }

    /// Hold-to-talk key. Pressing it also flushes the model's playback (barge-in).
    pub fn talk(&self, down: bool) {
        let mut s = lock(&self.shared);
        s.talk_down = down;
        if down && s.active {
            s.flush = true;
        }
    }

    /// The app reports its own sound (the organ) playing or silent.
    pub fn gate(&self, external_sound: bool) {
        lock(&self.shared).external_sound = external_sound;
    }

    pub fn events(&self, since: u64) -> (Vec<LiveEvent>, u64) {
        lock(&self.shared).log.since(since)
    }

    /// The app is still there: renews the session's lease. The HTTP routes
    /// call it on every events and status request.
    pub fn touch(&self) {
        let mut s = lock(&self.shared);
        if s.active {
            s.last_poll = Some(Instant::now());
        }
    }

    pub fn status(&self) -> Value {
        let s = lock(&self.shared);
        if !s.active {
            return json!({
                "active": false, "app": null, "session_id": null,
                "audio_mode": null, "allowed_tools": [], "seconds": 0,
                "connecting": false, "input_device": null, "provider": null
            });
        }
        let mut allowed: Vec<&String> = s.allowed.iter().collect();
        allowed.sort();
        json!({
            "active": true,
            "app": s.app,
            "session_id": s.session_id,
            "audio_mode": s.audio_mode,
            "provider": s.provider,
            "allowed_tools": allowed,
            "seconds": s.started.map(|t| t.elapsed().as_secs()).unwrap_or(0),
            "connecting": s.connecting,
            "input_device": s.input_device,
        })
    }
}

/// The process-wide session manager used by the HTTP routes.
pub fn manager() -> &'static Manager {
    static MANAGER: OnceLock<Manager> = OnceLock::new();
    MANAGER.get_or_init(Manager::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Silent;

    impl AudioIo for Silent {
        fn mic_chunk(&mut self) -> Option<Vec<i16>> {
            None
        }
        fn play(&mut self, _pcm24k: &[i16]) {}
        fn flush(&mut self) {}
        fn queued_ms(&self) -> u64 {
            0
        }
    }

    #[test]
    fn missing_key_is_reported_without_the_key() {
        let req = LiveStart {
            app: "organcraft".into(),
            system_instruction: "x".into(),
            voice: None,
            model: None,
            tools: Vec::new(),
            tool_port: 1,
            allowed_tools: Vec::new(),
            audio_mode: AudioMode::Speaker,
            provider: LiveProvider::Gemini,
            input_device: None,
            thinking_level: None,
            translation: None,
            endpoint: None,
            lease: None,
        };
        let m = Manager::new();
        let r = m.start_with_key(req, Box::new(Silent), Err("no key".into()));
        assert!(
            matches!(&r, Err(StartError::NoKey(msg)) if msg.contains("--set-gemini-key")),
            "{r:?}"
        );
        assert_eq!(
            m.status()["active"],
            false,
            "a failed start must not hold the slot"
        );
    }

    #[test]
    fn live_start_provider_defaults_to_gemini_and_accepts_fish() {
        let base = r#"{"app":"a","system_instruction":"x","tools":[],"tool_port":1,"allowed_tools":[],"audio_mode":"headphones"}"#;
        assert!(serde_json::from_str::<LiveStart>(base)
            .is_ok_and(|s| s.provider == LiveProvider::Gemini));
        let fish = r#"{"app":"a","system_instruction":"x","tools":[],"tool_port":1,"allowed_tools":[],"audio_mode":"headphones","provider":"fish"}"#;
        assert!(
            serde_json::from_str::<LiveStart>(fish).is_ok_and(|s| s.provider == LiveProvider::Fish)
        );
    }
}

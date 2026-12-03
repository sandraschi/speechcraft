//! Live voice sessions: one at a time per `Manager`. A worker thread holds
//! the Gemini Live WebSocket (see `worker`), the HTTP side drives it through
//! the `Manager` methods and reads the event log.

use super::audio::AudioIo;
use super::events::{EventLog, LiveEvent};
use super::proto::{endpoint_url, AudioMode, LiveConfig, LiveTool};
use super::worker::{self, Conn, Worker, WorkerInit};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::JoinHandle;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub const DEFAULT_MODEL: &str = "gemini-4-live";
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
    /// Overrides the Gemini endpoint (tests and debug only); no key is used then.
    #[serde(skip)]
    pub endpoint: Option<String>,
}

/// Mid-session change: new allowed set, audio mode, or a note for the model.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct LiveUpdate {
    pub allowed_tools: Option<Vec<String>>,
    pub audio_mode: Option<AudioMode>,
    pub note: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("a live session is already running for {owner}")]
    Busy { owner: String },
    #[error("{0}")]
    NoKey(String),
    #[error("could not connect to Gemini Live: {0}")]
    Connect(String),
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
    pub(crate) allowed: HashSet<String>,
    pub(crate) talk_down: bool,
    pub(crate) external_sound: bool,
    pub(crate) stop: bool,
    pub(crate) flush: bool,
    pub(crate) notes: Vec<String>,
}

pub(crate) fn lock(s: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    s.lock().unwrap_or_else(|p| p.into_inner())
}

fn no_key_message(e: &str) -> String {
    if e.contains("--set-gemini-key") {
        e.to_string()
    } else {
        format!("{e}; run `speechcraft-mcp --set-gemini-key` (Credential Manager) or set GOOGLE_API_KEY")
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

    /// Start a session. The key comes from `speak::api_key()`; with
    /// `req.endpoint` set no key is needed.
    pub fn start(&self, req: LiveStart, audio: Box<dyn AudioIo>) -> Result<String, StartError> {
        let key = if req.endpoint.is_some() {
            Ok(String::new())
        } else {
            crate::speak::api_key()
        };
        self.start_with_key(req, audio, key)
    }

    pub(crate) fn start_with_key(
        &self,
        req: LiveStart,
        audio: Box<dyn AudioIo>,
        key: Result<String, String>,
    ) -> Result<String, StartError> {
        // Reserve the slot first so a concurrent start is refused while we connect.
        let (generation, session_id, key) = {
            let mut s = lock(&self.shared);
            if s.active {
                return Err(StartError::Busy {
                    owner: s.app.clone(),
                });
            }
            let key = key.map_err(|e| StartError::NoKey(no_key_message(&e)))?;
            s.generation += 1;
            let generation = s.generation;
            let session_id = new_session_id(generation);
            s.active = true;
            s.app = req.app.clone();
            s.session_id = session_id.clone();
            s.started = Some(Instant::now());
            s.audio_mode = Some(req.audio_mode);
            s.allowed = req.allowed_tools.iter().cloned().collect();
            s.talk_down = false;
            s.external_sound = false;
            s.stop = false;
            s.flush = false;
            s.notes.clear();
            (generation, session_id, key)
        };
        // A previous worker has already released the slot; reap it.
        self.join_worker();

        let cfg = LiveConfig {
            app: req.app.clone(),
            model: req.model.clone().unwrap_or_else(|| DEFAULT_MODEL.into()),
            voice: req.voice.clone().unwrap_or_else(|| DEFAULT_VOICE.into()),
            system_instruction: req.system_instruction.clone(),
            tools: req.tools.clone(),
        };
        let url = req.endpoint.clone().unwrap_or_else(|| endpoint_url(&key));
        let conn = match Conn::open(&url, &cfg, None, &key) {
            Ok(c) => c,
            Err(e) => {
                self.release(generation);
                return Err(StartError::Connect(e));
            }
        };
        lock(&self.shared)
            .log
            .push("session", json!({"event": "started"}));
        let w = Worker::new(WorkerInit {
            shared: Arc::clone(&self.shared),
            generation,
            url,
            key,
            cfg,
            tool_port: req.tool_port,
            audio_mode: req.audio_mode,
            audio,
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
                self.release(generation);
                Err(StartError::Connect(format!("session thread: {e}")))
            }
        }
    }

    fn release(&self, generation: u64) {
        let mut s = lock(&self.shared);
        if s.generation == generation {
            s.active = false;
            s.app.clear();
            s.session_id.clear();
            s.started = None;
        }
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

    pub fn status(&self) -> Value {
        let s = lock(&self.shared);
        if !s.active {
            return json!({
                "active": false, "app": null, "session_id": null,
                "audio_mode": null, "allowed_tools": [], "seconds": 0
            });
        }
        let mut allowed: Vec<&String> = s.allowed.iter().collect();
        allowed.sort();
        json!({
            "active": true,
            "app": s.app,
            "session_id": s.session_id,
            "audio_mode": s.audio_mode,
            "allowed_tools": allowed,
            "seconds": s.started.map(|t| t.elapsed().as_secs()).unwrap_or(0),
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
            endpoint: None,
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
}

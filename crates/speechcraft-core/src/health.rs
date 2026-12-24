//! What the speech service can do right now, as one report: `GET /api/v1/health`,
//! `speechcraft-mcp --health`, and the app's status line all read it.
//!
//! Every field is read when the report is made. Nothing is cached and nothing is a
//! constant "ok": a missing model, no microphone or a dead listener shows as such.
//!
//! The always-on listener runs in its own process (`speechcraft-mcp --listen`, or the
//! app's Local page), so it leaves a heartbeat file in the data folder. A heartbeat
//! older than [`BEAT_STALE_SECS`] means the listener died without saying so.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// The listener writes its heartbeat this often.
pub const BEAT_EVERY_SECS: u64 = 5;
/// A heartbeat older than this is a listener that is gone.
pub const BEAT_STALE_SECS: u64 = 15;

const BEAT_FILE: &str = "listener.json";

/// Heartbeat of the always-on listener.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListenerBeat {
    /// Process that listens.
    pub pid: u32,
    /// False once the listener has stopped in an orderly way.
    pub listening: bool,
    pub mic: String,
    pub engine: String,
    pub wake: Vec<String>,
    /// Unix seconds: when it started, and when it last wrote this file.
    pub since: u64,
    pub updated: u64,
}

#[must_use]
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[must_use]
pub fn beat_path() -> PathBuf {
    crate::storage::data_dir().join(BEAT_FILE)
}

/// Writes the heartbeat. A failure is returned, never hidden: a listener that cannot
/// say it is alive is reported as stopped by every reader.
pub fn write_beat_at(path: &Path, beat: &ListenerBeat) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let text = serde_json::to_string(beat).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The listener's state from its heartbeat file, judged at `now`:
/// `listening`, `stopped` (never started, or stopped in order), or `stale`
/// (it said it listens, but the heartbeat is too old).
#[must_use]
pub fn listener_state_at(path: &Path, now: u64) -> Value {
    let Ok(text) = std::fs::read_to_string(path) else {
        return json!({ "state": "stopped", "detail": "no listener has run" });
    };
    let beat: ListenerBeat = match serde_json::from_str(&text) {
        Ok(b) => b,
        Err(e) => {
            return json!({ "state": "stopped", "detail": format!("heartbeat unreadable: {e}") })
        }
    };
    let age = now.saturating_sub(beat.updated);
    let state = if !beat.listening {
        "stopped"
    } else if age > BEAT_STALE_SECS {
        "stale"
    } else {
        "listening"
    };
    json!({
        "state": state,
        "pid": beat.pid,
        "mic": beat.mic,
        "engine": beat.engine,
        "wake": beat.wake,
        "since": beat.since,
        "heartbeat_age_secs": age,
    })
}

#[must_use]
pub fn listener_state() -> Value {
    listener_state_at(&beat_path(), now_secs())
}

/// Keeps the heartbeat fresh while the listener runs and marks it stopped when the
/// listener ends, also when it ends by an error or a panic.
pub struct BeatGuard {
    path: PathBuf,
    beat: ListenerBeat,
}

impl BeatGuard {
    /// Starts the heartbeat. The first write's error is returned so the caller can
    /// report it; the listener itself does not depend on it.
    pub fn start(mic: &str, engine: &str, wake: &[String]) -> (Self, Result<(), String>) {
        let now = now_secs();
        let guard = Self {
            path: beat_path(),
            beat: ListenerBeat {
                pid: std::process::id(),
                listening: true,
                mic: mic.to_string(),
                engine: engine.to_string(),
                wake: wake.to_vec(),
                since: now,
                updated: now,
            },
        };
        let first = write_beat_at(&guard.path, &guard.beat);
        (guard, first)
    }

    /// Call often; writes at most every [`BEAT_EVERY_SECS`].
    pub fn tick(&mut self) {
        let now = now_secs();
        if now.saturating_sub(self.beat.updated) >= BEAT_EVERY_SECS {
            self.beat.updated = now;
            let _ = write_beat_at(&self.path, &self.beat);
        }
    }
}

impl Drop for BeatGuard {
    fn drop(&mut self) {
        self.beat.listening = false;
        self.beat.updated = now_secs();
        let _ = write_beat_at(&self.path, &self.beat);
    }
}

/// Microphones and the speaker as the audio system lists them now.
#[must_use]
pub fn audio() -> Value {
    let inputs = speechcraft_dsp::AudioCaptureManager::new().list_input_devices();
    let default_input = inputs.iter().find(|d| d.is_default).map(|d| d.name.clone());
    json!({
        "inputs": inputs.len(),
        "default_input": default_input,
        "output": speechcraft_dsp::active_output_name(),
        "preferred_output": speechcraft_dsp::preferred_output(),
    })
}

/// What [`problems`] judges.
#[derive(Debug, Clone, Copy)]
pub struct Facts<'a> {
    pub can_speak: bool,
    pub inputs: u64,
    pub has_output: bool,
    pub wake: bool,
    pub vad: bool,
    pub transcriber: bool,
    /// `None` when the bus was not probed.
    pub bus_reachable: Option<bool>,
    pub listener: &'a str,
}

/// Names what stops the service from doing its jobs. Empty means all of them work.
/// Pure, so the rules can be tested.
#[must_use]
pub fn problems(f: &Facts) -> Vec<String> {
    let mut out = Vec::new();
    if !f.can_speak {
        out.push("cannot speak: no Gemini key and no offline voice installed".to_string());
    }
    if !f.has_output {
        out.push("no speaker or headphones found".to_string());
    }
    if f.inputs == 0 {
        out.push("no microphone found".to_string());
    }
    if !f.wake {
        out.push("wake word model not installed".to_string());
    }
    if !f.vad {
        out.push("voice activity model not installed".to_string());
    }
    if !f.transcriber {
        out.push("no offline transcription model installed".to_string());
    }
    if f.bus_reachable == Some(false) {
        out.push("voice bus router not reachable".to_string());
    }
    if f.listener == "stale" {
        out.push("the listener stopped answering without saying so".to_string());
    }
    out
}

/// The full report. `deep` also tries a TCP connect to the voice bus router; without
/// it no connection is opened.
#[must_use]
pub fn report(deep: bool) -> Value {
    let inv = speechcraft_local::models::inventory(&speechcraft_local::models::model_root());
    let settings = crate::storage::load_settings().unwrap_or_default();
    let audio = audio();
    let listener = listener_state();
    let can_speak = crate::speak::can_speak();
    let engine = crate::speak::choose_engine(
        None,
        crate::speak::default_engine(),
        crate::speak::key_source() != "missing",
        !inv.voices.is_empty(),
    )
    .ok();

    let (bus_reachable, bus_detail) = if deep {
        let (ok, detail) = crate::dispatch::probe_router_url(&settings.router_url);
        (Some(ok), detail)
    } else {
        (None, "not probed; ask with ?deep=true".to_string())
    };

    let problems = problems(&Facts {
        can_speak,
        inputs: audio["inputs"].as_u64().unwrap_or(0),
        has_output: !audio["output"].is_null(),
        wake: inv.wake,
        vad: inv.vad,
        transcriber: inv.parakeet || inv.sense_voice || inv.cohere_transcribe,
        bus_reachable,
        listener: listener["state"].as_str().unwrap_or("stopped"),
    });

    json!({
        "ok": problems.is_empty(),
        "problems": problems,
        "name": "speechcraft",
        "version": crate::APP_VERSION,
        "checked_at": chrono::Utc::now().to_rfc3339(),
        "speech": {
            "can_speak": can_speak,
            "engine": engine,
            "key": crate::speak::key_source(),
            "model": crate::speak::DEFAULT_MODEL,
            "offline_voices": inv.voices,
        },
        "models": {
            "root": inv.root,
            "wake": inv.wake,
            "vad": inv.vad,
            "parakeet": inv.parakeet,
            "sense_voice": inv.sense_voice,
            "cohere_transcribe": inv.cohere_transcribe,
            "speaker": inv.speaker,
            "partial": inv.partial,
        },
        "audio": audio,
        "bus": {
            "router_url": settings.router_url,
            "reachable": bus_reachable,
            "detail": bus_detail,
        },
        "listener": listener,
        "live": { "active": crate::live::session::manager().status()["active"] },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn beat(listening: bool, updated: u64) -> ListenerBeat {
        ListenerBeat {
            pid: 4242,
            listening,
            mic: "Desk microphone".to_string(),
            engine: "parakeet".to_string(),
            wake: vec!["hey jarvis".to_string()],
            since: 1_000,
            updated,
        }
    }

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "speechcraft_health_{name}_{}.json",
            std::process::id()
        ))
    }

    #[test]
    fn no_heartbeat_file_is_stopped() {
        let v = listener_state_at(&temp("missing"), 2_000);
        assert_eq!(v["state"], "stopped");
    }

    #[test]
    fn a_fresh_heartbeat_is_listening_and_an_old_one_is_stale() -> Result<(), String> {
        let path = temp("fresh");
        write_beat_at(&path, &beat(true, 2_000))?;
        assert_eq!(listener_state_at(&path, 2_003)["state"], "listening");
        assert_eq!(
            listener_state_at(&path, 2_000 + BEAT_STALE_SECS)["state"],
            "listening"
        );
        let late = listener_state_at(&path, 2_000 + BEAT_STALE_SECS + 1);
        assert_eq!(late["state"], "stale");
        assert_eq!(late["heartbeat_age_secs"], BEAT_STALE_SECS + 1);
        assert_eq!(late["mic"], "Desk microphone");
        let _ = std::fs::remove_file(&path);
        Ok(())
    }

    #[test]
    fn an_orderly_stop_is_stopped_even_when_fresh() -> Result<(), String> {
        let path = temp("stopped");
        write_beat_at(&path, &beat(false, 2_000))?;
        assert_eq!(listener_state_at(&path, 2_001)["state"], "stopped");
        let _ = std::fs::remove_file(&path);
        Ok(())
    }

    #[test]
    fn a_damaged_heartbeat_is_stopped_with_the_reason() -> Result<(), String> {
        let path = temp("damaged");
        std::fs::write(&path, b"{not json").map_err(|e| e.to_string())?;
        let v = listener_state_at(&path, 2_000);
        assert_eq!(v["state"], "stopped");
        assert!(v["detail"]
            .as_str()
            .is_some_and(|d| d.contains("unreadable")));
        let _ = std::fs::remove_file(&path);
        Ok(())
    }

    const GOOD: Facts<'static> = Facts {
        can_speak: true,
        inputs: 2,
        has_output: true,
        wake: true,
        vad: true,
        transcriber: true,
        bus_reachable: Some(true),
        listener: "listening",
    };

    #[test]
    fn everything_there_means_no_problems() {
        assert!(problems(&GOOD).is_empty());
        // A stopped listener and an unprobed bus are states, not faults.
        assert!(problems(&Facts {
            bus_reachable: None,
            listener: "stopped",
            ..GOOD
        })
        .is_empty());
    }

    #[test]
    fn each_missing_thing_is_named() {
        let all = problems(&Facts {
            can_speak: false,
            inputs: 0,
            has_output: false,
            wake: false,
            vad: false,
            transcriber: false,
            bus_reachable: Some(false),
            listener: "stale",
        });
        assert_eq!(all.len(), 8);
        assert!(all[0].contains("cannot speak"));
        assert!(all.iter().any(|p| p.contains("no microphone")));
        assert!(all.iter().any(|p| p.contains("router not reachable")));
        assert!(all.iter().any(|p| p.contains("listener stopped answering")));
    }
}

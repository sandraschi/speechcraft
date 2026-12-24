//! SpeechCraft Universal Command Bus.
//!
//! Exposes typed commands over FastMCP and in-process egui studio,
//! orchestrating wake word detection, voice bus intent dispatch, and neural speech synthesis.
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

use crate::models::{SpeechCraftSettings, SpokenTimelineItem, VocalProsody, VoiceprintProfile};
use crate::voice_bus::VoiceBusManager;
use databasecraft_store::DatabaseStore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use speechcraft_local::speaker::{cosine, METHOD, SAME_SPEAKER_THRESHOLD};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "command", content = "params")]
pub enum Command {
    Status,
    RouteVoiceBus {
        transcript: String,
    },
    CheckTimers {
        current_epoch_sec: u64,
    },
    ListAudioDevices,
    SynthesizeVoice {
        text: String,
        voice_id: Option<String>,
        prosody: Option<VocalProsody>,
        play_audio: Option<bool>,
    },
    ExportWav {
        text: String,
        voice_id: Option<String>,
        prosody: Option<VocalProsody>,
    },
    VerifyVoiceprint {
        profile_id: String,
        samples: Vec<f32>,
    },
    EnrollVoiceprint {
        profile_id: String,
        name: String,
        gender: String,
        accent: String,
        samples: Vec<f32>,
    },
    ListTimelineItems,
    AddTimelineItem {
        text: String,
        speaker_id: String,
    },
    /// Removes the paragraph at this position (0-based).
    RemoveTimelineItem {
        index: usize,
    },
    /// Moves the paragraph at `index` one place up (`up`) or down.
    MoveTimelineItem {
        index: usize,
        up: bool,
    },
    RemoveVoiceprint {
        profile_id: String,
    },
    ListVoiceprints,
    ListOutputDevices,
    GetSettings,
    UpdateSettings {
        settings: SpeechCraftSettings,
    },
    ProbeRouter,
}

pub struct SpeechCraftEngine {
    pub voice_bus: VoiceBusManager,
    pub capture_manager: speechcraft_dsp::AudioCaptureManager,
    pub synth: speechcraft_dsp::AcousticSynthesizer,
    /// Turns a 16 kHz recording into a voice vector; tests put a stand-in here.
    pub embed_voice: fn(&[f32]) -> Result<Vec<f32>, String>,
    pub timeline: Vec<SpokenTimelineItem>,
    pub voiceprints: Vec<VoiceprintProfile>,
    pub settings: SpeechCraftSettings,
    /// When set, timeline and voiceprint changes are written to the data folder.
    pub persist: bool,
}

fn now_epoch_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Reading time of a text at a narrator's pace (about 150 words a minute).
#[must_use]
pub fn estimate_duration_ms(text: &str) -> u64 {
    (text.split_whitespace().count() as u64 * 400).max(400)
}

impl Default for SpeechCraftEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl SpeechCraftEngine {
    #[must_use]
    pub fn new() -> Self {
        let bus = VoiceBusManager::default();
        let capture = speechcraft_dsp::AudioCaptureManager::new();
        let synth = speechcraft_dsp::AcousticSynthesizer::new();

        // No seeded paragraphs and no seeded voiceprints: until 2026-12-24 two made-up
        // profiles ("42 samples, 99% confidence") and a "rendered" paragraph were shown
        // as if a user had created them.
        Self {
            voice_bus: bus,
            capture_manager: capture,
            synth,
            embed_voice: crate::speaker_id::embed_recording,
            timeline: Vec::new(),
            voiceprints: Vec::new(),
            settings: SpeechCraftSettings::default(),
            persist: false,
        }
    }

    /// The engine with what the user saved: settings, timeline and voiceprints from
    /// the data folder. Later timeline and voiceprint changes are written back.
    #[must_use]
    pub fn load() -> Self {
        let mut engine = Self::new();
        if let Some(saved) = crate::storage::load_settings() {
            engine.apply_settings(saved);
        }
        engine.timeline = crate::storage::load_timeline();
        engine.voiceprints = crate::storage::load_voiceprints();
        engine.persist = true;
        engine
    }

    /// Writes the timeline to the data folder when this engine persists. The error, if any.
    pub fn save_timeline(&self) -> Option<String> {
        if !self.persist {
            return None;
        }
        crate::storage::save_timeline(&self.timeline).err()
    }

    fn save_voiceprints(&self) -> Option<String> {
        if !self.persist {
            return None;
        }
        crate::storage::save_voiceprints(&self.voiceprints).err()
    }

    fn renumber_timeline(&mut self) {
        for (i, item) in self.timeline.iter_mut().enumerate() {
            item.paragraph_idx = i;
        }
    }

    pub fn dispatch(&mut self, cmd: Command, _store: &DatabaseStore) -> Value {
        match cmd {
            Command::Status => {
                json!({
                    "app": "speechcraft",
                    "version": crate::APP_VERSION,
                    "control_port": crate::CONTROL_PORT,
                    "status": "ready",
                    "is_capturing": self.capture_manager.is_capturing(),
                    "active_device": self.capture_manager.active_device_name(),
                    "active_timers": self.voice_bus.active_timers.len(),
                    "timeline_paragraphs": self.timeline.len(),
                    "voiceprints_count": self.voiceprints.len(),
                    "success": true
                })
            }
            Command::RouteVoiceBus { transcript } => {
                if transcript.trim().is_empty() {
                    return json!({ "success": false, "error": "transcript is empty" });
                }
                let intent = crate::voice_bus::extract_intent(&transcript, now_epoch_secs());
                let route_res = self.voice_bus.route_intent(intent);
                // Seconds until a timer set by this command is due; null for anything else.
                let timer_seconds = (route_res.handled_by == "local-timer")
                    .then(|| self.voice_bus.active_timers.last())
                    .flatten()
                    .map(|t| t.target_epoch_sec.saturating_sub(now_epoch_secs()));
                json!({
                    "timer_seconds": timer_seconds,
                    "success": route_res.success,
                    "receiver": route_res.receiver,
                    "spoken_reply": route_res.reply_spoken_text,
                    "handled_by": route_res.handled_by,
                    "router_url": self.voice_bus.config.router_url,
                    "error": route_res.error_msg,
                    "bus_reply": route_res.raw_reply
                })
            }
            Command::CheckTimers { current_epoch_sec } => {
                let alerts = self.voice_bus.check_timers(current_epoch_sec);
                json!({
                    "success": true,
                    "alerts": alerts
                })
            }
            Command::ListAudioDevices => {
                let devices = self.capture_manager.list_input_devices();
                json!({
                    "success": true,
                    "devices": devices,
                    "active_device": self.capture_manager.active_device_name(),
                    "is_capturing": self.capture_manager.is_capturing()
                })
            }
            Command::SynthesizeVoice {
                text,
                voice_id,
                prosody,
                play_audio,
            } => {
                let v_id = voice_id.unwrap_or_else(|| "fritz_sovereign".to_string());
                let p = prosody.unwrap_or_default();
                let clip = self.synth.synthesize(
                    &text,
                    &v_id,
                    p.pitch_semitones,
                    p.rate_multiplier,
                    p.warmth,
                    p.breathiness,
                    p.gravity,
                    -16.0,
                );

                let played = if play_audio.unwrap_or(false) {
                    self.synth.play_samples(&clip.pcm_samples).is_ok()
                } else {
                    false
                };

                json!({
                    "success": true,
                    "text": text,
                    "voice_id": v_id,
                    "prosody": p,
                    "duration_ms": clip.duration_ms,
                    "lufs": clip.integrated_lufs,
                    "peak_db": clip.peak_db,
                    "sample_rate": clip.sample_rate,
                    "pcm_sample_count": clip.pcm_samples.len(),
                    "played": played
                })
            }
            Command::ExportWav {
                text,
                voice_id,
                prosody,
            } => {
                let v_id = voice_id.unwrap_or_else(|| "fritz_sovereign".to_string());
                let p = prosody.unwrap_or_default();
                let clip = self.synth.synthesize(
                    &text,
                    &v_id,
                    p.pitch_semitones,
                    p.rate_multiplier,
                    p.warmth,
                    p.breathiness,
                    p.gravity,
                    -16.0,
                );
                let wav_bytes = speechcraft_dsp::AcousticSynthesizer::export_wav_bytes(
                    &clip.pcm_samples,
                    clip.sample_rate,
                );
                json!({
                    "success": true,
                    "duration_ms": clip.duration_ms,
                    "byte_count": wav_bytes.len(),
                    "lufs": clip.integrated_lufs,
                    "peak_db": clip.peak_db,
                    "true_peak_db": speechcraft_dsp::loudness::true_peak_db(&clip.pcm_samples)
                })
            }
            Command::VerifyVoiceprint {
                profile_id,
                samples,
            } => {
                let profile = self.voiceprints.iter().find(|p| p.profile_id == profile_id);
                let Some(prof) = profile else {
                    return json!({
                        "success": false,
                        "error": format!("Profile '{profile_id}' not enrolled")
                    });
                };
                if prof.method != METHOD {
                    return json!({
                        "success": false,
                        "error": format!(
                            "Profile '{profile_id}' was enrolled before the trained speaker model; enroll it again"
                        )
                    });
                }
                match (self.embed_voice)(&samples) {
                    Ok(probe) => {
                        let similarity = cosine(&probe, &prof.embedding);
                        json!({
                            "success": true,
                            "profile_id": profile_id,
                            "similarity": similarity,
                            "is_match": similarity >= SAME_SPEAKER_THRESHOLD,
                            "threshold": SAME_SPEAKER_THRESHOLD,
                            "method": METHOD,
                            "note": "Tells voices apart; a recording of the person matches too. Not authentication."
                        })
                    }
                    Err(e) => json!({ "success": false, "error": e }),
                }
            }
            Command::EnrollVoiceprint {
                profile_id,
                name,
                gender,
                accent,
                samples,
            } => {
                if profile_id.trim().is_empty() {
                    return json!({ "success": false, "error": "profile_id is empty" });
                }
                let embedding = match (self.embed_voice)(&samples) {
                    Ok(v) => v,
                    Err(e) => return json!({ "success": false, "error": e }),
                };
                let prof = VoiceprintProfile {
                    profile_id: profile_id.clone(),
                    name,
                    gender,
                    accent,
                    sample_count: samples.len(),
                    // Not a measured value; kept at 0 so nothing displays a made-up confidence.
                    similarity_confidence: 0.0,
                    method: METHOD.to_string(),
                    embedding,
                };
                self.voiceprints.retain(|p| p.profile_id != profile_id);
                self.voiceprints.push(prof);
                json!({
                    "success": true,
                    "enrolled_profile_id": profile_id,
                    "total_voiceprints": self.voiceprints.len(),
                    "save_error": self.save_voiceprints()
                })
            }
            Command::RemoveVoiceprint { profile_id } => {
                let before = self.voiceprints.len();
                self.voiceprints.retain(|p| p.profile_id != profile_id);
                let removed = before != self.voiceprints.len();
                json!({
                    "success": removed,
                    "error": if removed { Value::Null } else { json!(format!("Profile '{profile_id}' not enrolled")) },
                    "total_voiceprints": self.voiceprints.len(),
                    "save_error": if removed { json!(self.save_voiceprints()) } else { Value::Null }
                })
            }
            Command::ListTimelineItems => {
                json!({
                    "success": true,
                    "timeline": self.timeline
                })
            }
            Command::AddTimelineItem { text, speaker_id } => {
                let text = text.trim().to_string();
                if text.is_empty() {
                    return json!({ "success": false, "error": "text is empty" });
                }
                let idx = self.timeline.len();
                let item = SpokenTimelineItem {
                    id: format!("ITEM-{}-{idx}", now_epoch_secs()),
                    paragraph_idx: idx,
                    audio_duration_ms: estimate_duration_ms(&text),
                    raw_text: text,
                    phonetic_override: None,
                    speaker_voice_id: speaker_id,
                    prosody: VocalProsody::default(),
                    target_lufs: -16.0,
                    // Nothing is rendered until the timeline is exported.
                    is_rendered: false,
                };
                self.timeline.push(item.clone());
                json!({
                    "success": true,
                    "item": item,
                    "duration_is_estimate": true,
                    "save_error": self.save_timeline()
                })
            }
            Command::RemoveTimelineItem { index } => {
                if index >= self.timeline.len() {
                    return json!({
                        "success": false,
                        "error": format!("no paragraph {index}; the timeline has {}", self.timeline.len())
                    });
                }
                let removed = self.timeline.remove(index);
                self.renumber_timeline();
                json!({
                    "success": true,
                    "removed": removed,
                    "remaining": self.timeline.len(),
                    "save_error": self.save_timeline()
                })
            }
            Command::MoveTimelineItem { index, up } => {
                let len = self.timeline.len();
                let target = if up {
                    index.checked_sub(1)
                } else {
                    index.checked_add(1).filter(|t| *t < len)
                };
                match target {
                    Some(t) if index < len => {
                        self.timeline.swap(index, t);
                        self.renumber_timeline();
                        json!({ "success": true, "index": t, "save_error": self.save_timeline() })
                    }
                    _ => {
                        json!({ "success": false, "error": "cannot move past the end of the timeline" })
                    }
                }
            }
            Command::ListVoiceprints => {
                // Without the vectors: they are biometric data and hundreds of numbers each.
                let list: Vec<Value> = self
                    .voiceprints
                    .iter()
                    .map(|p| {
                        json!({
                            "profile_id": p.profile_id,
                            "name": p.name,
                            "gender": p.gender,
                            "accent": p.accent,
                            "sample_count": p.sample_count,
                            "method": p.method,
                            "usable": p.method == METHOD
                        })
                    })
                    .collect();
                json!({
                    "success": true,
                    "voiceprints": list
                })
            }
            Command::ListOutputDevices => {
                let devices = self.synth.list_output_devices();
                json!({
                    "success": true,
                    "devices": devices,
                    "count": devices.len(),
                    "note": "Host speaker / output interfaces via CPAL. Empty list means no OS output device visible."
                })
            }
            Command::GetSettings => {
                json!({
                    "success": true,
                    "settings": self.settings,
                    "settings_path": crate::storage::settings_path(),
                    "stt_note": "Speech to text is local and in process (sherpa-onnx: Parakeet TDT v3, SenseVoice, Cohere Transcribe); see speechcraft_transcribe and speechcraft_models.",
                    "tts_note": "speechcraft_speak uses the engine in settings.speech_engine unless the call names one: gemini (cloud, needs a key) or local (offline voice, needs the voice model). speechcraft_synthesize makes shaped tones, not words."
                })
            }
            Command::UpdateSettings { settings } => {
                self.apply_settings(settings.clone());
                json!({
                    "success": true,
                    "settings": self.settings
                })
            }
            Command::ProbeRouter => {
                let (reachable, detail) = probe_router_url(&self.voice_bus.config.router_url);
                json!({
                    "success": true,
                    "router_url": self.voice_bus.config.router_url,
                    "reachable": reachable,
                    "detail": detail,
                    "mode": if reachable { "live-router" } else { "unreachable" },
                    "note": "A TCP connect only. When the router is unreachable, speechcraft_route_intent fails; nothing is simulated."
                })
            }
        }
    }

    /// Applies persisted settings to live engine sub-systems.
    pub fn apply_settings(&mut self, s: SpeechCraftSettings) {
        self.voice_bus.config.router_url = s.router_url.clone();
        self.voice_bus.config.speak_reply = s.speak_reply;
        // Process-wide: every player and every speak call in this process follows them.
        speechcraft_dsp::set_preferred_output(s.output_device_name.clone());
        crate::speak::set_default_engine(s.speech_engine);
        crate::speak::set_default_local_voice(s.local_voice.clone());
        self.settings = s;
    }
}

/// Best-effort TCP reachability probe for the fleet voice-bus router.
/// Parses `http(s)://host:port/...`; returns (reachable, human detail). Never panics.
pub(crate) fn probe_router_url(url: &str) -> (bool, String) {
    use std::net::{SocketAddr, TcpStream};
    use std::time::Duration;
    let without_scheme = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
        .unwrap_or(url);
    let host_port = without_scheme.split('/').next().unwrap_or("");
    if host_port.is_empty() {
        return (false, "Router URL has no host:port".to_string());
    }
    let addr_str = if host_port.contains(':') {
        host_port.to_string()
    } else {
        format!("{host_port}:80")
    };
    let parsed: Result<SocketAddr, _> = addr_str.parse().or_else(|_| {
        // Fall back to localhost DNS for names like `localhost:10996`.
        use std::net::ToSocketAddrs;
        addr_str
            .to_socket_addrs()
            .ok()
            .and_then(|mut it| it.next())
            .ok_or(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "unresolvable",
            ))
    });
    match parsed {
        Ok(addr) => match TcpStream::connect_timeout(&addr, Duration::from_millis(600)) {
            Ok(_) => (true, format!("TCP connect OK to {addr}")),
            Err(e) => (false, format!("TCP connect failed to {addr}: {e}")),
        },
        Err(e) => (
            false,
            format!("Cannot parse router host:port '{host_port}': {e}"),
        ),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn test_engine_dispatch_lifecycle() {
        let store = DatabaseStore::open_in_memory().unwrap();
        let mut engine = SpeechCraftEngine::new();

        let status = engine.dispatch(Command::Status, &store);
        assert_eq!(status["status"], "ready");
        assert_eq!(status["control_port"], crate::CONTROL_PORT);

        // Nothing listens on the discard port: routing must fail, not invent a reply.
        engine.voice_bus.config.router_url = "http://127.0.0.1:9/api/voice/intent".to_string();
        let route_res = engine.dispatch(
            Command::RouteVoiceBus {
                transcript: "robotcraft rotate 90".to_string(),
            },
            &store,
        );
        assert_eq!(route_res["receiver"], "robotcraft");
        assert_eq!(route_res["success"], false);
        assert_eq!(route_res["handled_by"], "unreachable");
    }

    #[test]
    fn a_new_engine_holds_nothing_the_user_did_not_create() {
        let engine = SpeechCraftEngine::new();
        assert!(engine.timeline.is_empty());
        assert!(engine.voiceprints.is_empty());
        assert!(!engine.persist);
    }

    #[test]
    fn timeline_add_move_remove() {
        let store = DatabaseStore::open_in_memory().unwrap();
        let mut engine = SpeechCraftEngine::new();
        let add = |e: &mut SpeechCraftEngine, t: &str| {
            e.dispatch(
                Command::AddTimelineItem {
                    text: t.to_string(),
                    speaker_id: "Kore".to_string(),
                },
                &store,
            )
        };
        assert_eq!(add(&mut engine, "   ")["success"], false);
        let first = add(&mut engine, "one two three");
        assert_eq!(first["item"]["is_rendered"], false);
        assert_eq!(first["item"]["audio_duration_ms"], 1200);
        add(&mut engine, "second");

        let moved = engine.dispatch(Command::MoveTimelineItem { index: 1, up: true }, &store);
        assert_eq!(moved["success"], true);
        assert_eq!(engine.timeline[0].raw_text, "second");
        assert_eq!(engine.timeline[0].paragraph_idx, 0);
        let stuck = engine.dispatch(Command::MoveTimelineItem { index: 0, up: true }, &store);
        assert_eq!(stuck["success"], false);

        let gone = engine.dispatch(Command::RemoveTimelineItem { index: 0 }, &store);
        assert_eq!(gone["remaining"], 1);
        assert_eq!(engine.timeline[0].paragraph_idx, 0);
        let none = engine.dispatch(Command::RemoveTimelineItem { index: 5 }, &store);
        assert_eq!(none["success"], false);
    }

    #[test]
    fn voiceprint_enrollment_needs_real_audio_and_replaces_by_id() {
        let store = DatabaseStore::open_in_memory().unwrap();
        let mut engine = SpeechCraftEngine::new();
        // A stand-in for the model, which CI does not have: the first sample decides the voice.
        engine.embed_voice = |s| match s {
            [first, _, _, _, ..] if *first < 0.5 => Ok(vec![1.0, 0.0]),
            [_, _, _, _, ..] => Ok(vec![0.0, 1.0]),
            _ => Err("not enough speech".to_string()),
        };
        let enroll = |e: &mut SpeechCraftEngine, n: usize| {
            e.dispatch(
                Command::EnrollVoiceprint {
                    profile_id: "me".to_string(),
                    name: "Me".to_string(),
                    gender: String::new(),
                    accent: String::new(),
                    samples: (0..n).map(|i| (i as f32 * 0.05).sin() * 0.3).collect(),
                },
                &store,
            )
        };
        assert_eq!(enroll(&mut engine, 3)["success"], false);
        assert_eq!(enroll(&mut engine, 16_000)["success"], true);
        assert_eq!(enroll(&mut engine, 16_000)["total_voiceprints"], 1);
        let verify = |e: &mut SpeechCraftEngine, first: f32| {
            e.dispatch(
                Command::VerifyVoiceprint {
                    profile_id: "me".to_string(),
                    samples: vec![first; 16_000],
                },
                &store,
            )
        };
        assert_eq!(verify(&mut engine, 0.1)["is_match"], true);
        assert_eq!(verify(&mut engine, 0.9)["is_match"], false);
        let listed = engine.dispatch(Command::ListVoiceprints, &store);
        assert_eq!(listed["voiceprints"][0]["usable"], true);
        assert!(listed["voiceprints"][0].get("embedding").is_none());
        // A profile from the old method is refused, not compared.
        engine.voiceprints[0].method.clear();
        assert_eq!(verify(&mut engine, 0.1)["success"], false);
        let missing = engine.dispatch(
            Command::VerifyVoiceprint {
                profile_id: "nobody".to_string(),
                samples: vec![0.1; 16_000],
            },
            &store,
        );
        assert_eq!(missing["success"], false);
        let removed = engine.dispatch(
            Command::RemoveVoiceprint {
                profile_id: "me".to_string(),
            },
            &store,
        );
        assert_eq!(removed["success"], true);
        assert!(engine.voiceprints.is_empty());
    }
}
